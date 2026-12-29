use std::{
    net::IpAddr,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use homepanel_protocol::{
    AgentError, AuditAction, AuditResult, Password, Request, RequestEnvelope, Response,
    SessionInfo, SessionToken, Settings, SettingsChange,
};
use rusqlite::Connection;
use sha2::{Digest, Sha256};

use crate::{
    accounts::{Accounts, PasswordCheck},
    areas::Areas,
    audit::{self, Actor, NewEntry},
    database::{Database, DatabaseError},
    sessions::{self, Session},
    settings,
    sign_in_limits::{self, Attempt},
};

/// Every failed sign-in takes this long, so its duration does not say why it failed.
const FAILED_SIGN_IN_DURATION: Duration = Duration::from_secs(2);
/// Sign-ins are slow on purpose and need no session, so they may only use a part of the
/// connections of the agent.
const MAX_SIGN_INS_AT_ONCE: usize = 32;
const BUSY_RETRY_SECONDS: i64 = 5;
const MAX_USERNAME_BYTES: usize = 256;
const TOKEN_BYTES: usize = 32;

type Clock = Box<dyn Fn() -> i64 + Send + Sync>;

pub struct Service {
    database: Arc<Database>,
    accounts: Box<dyn Accounts>,
    areas: Areas,
    clock: Clock,
    failed_sign_in_duration: Duration,
    sign_ins: AtomicUsize,
}

/// One place among the sign-ins that run at the same time.
struct SignInPlace<'a>(&'a AtomicUsize);

impl<'a> SignInPlace<'a> {
    fn take(sign_ins: &'a AtomicUsize) -> Result<Self, AgentError> {
        let place = Self(sign_ins);
        if sign_ins.fetch_add(1, Ordering::Relaxed) >= MAX_SIGN_INS_AT_ONCE {
            return Err(AgentError::TooManyAttempts {
                retry_after_seconds: BUSY_RETRY_SECONDS,
            });
        }

        Ok(place)
    }
}

impl Drop for SignInPlace<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Relaxed);
    }
}

impl From<DatabaseError> for AgentError {
    fn from(error: DatabaseError) -> Self {
        tracing::error!("database error: {error}");
        Self::Internal
    }
}

fn sqlite_error(error: rusqlite::Error) -> AgentError {
    DatabaseError::from(error).into()
}

impl Service {
    pub fn new(database: Arc<Database>, accounts: Box<dyn Accounts>, areas: Areas) -> Self {
        Self {
            database,
            accounts,
            areas,
            clock: Box::new(unix_time),
            failed_sign_in_duration: FAILED_SIGN_IN_DURATION,
            sign_ins: AtomicUsize::new(0),
        }
    }

    pub fn with_clock(mut self, clock: Clock) -> Self {
        self.clock = clock;
        self
    }

    pub fn with_failed_sign_in_duration(mut self, duration: Duration) -> Self {
        self.failed_sign_in_duration = duration;
        self
    }

    /// Blocks while it reads the database and checks passwords.
    pub fn handle(&self, envelope: RequestEnvelope) -> Result<Response, AgentError> {
        let RequestEnvelope {
            session: token,
            client_address,
            is_background,
            request,
        } = envelope;

        if let Request::SignIn { username, password } = request {
            return self.sign_in(&username, &password, client_address);
        }

        let session = self.authorize(token.as_ref(), is_background)?;
        let actor = Actor {
            username: Some(session.username.clone()),
            client_address: client_address.to_string(),
        };

        match request {
            Request::SignIn { .. } | Request::OpenStream(_) => Err(AgentError::Internal),
            Request::SignOut => self.sign_out(&session, &actor),
            Request::CurrentSession => self.current_session(&session.username),
            Request::ListSessions => {
                let sessions = sessions::list(&self.database.lock(), session.id)?;
                Ok(Response::Sessions(sessions))
            }
            Request::EndSession { id } => self.end_session(id, &actor),
            Request::GetSettings => Ok(Response::Settings(self.load_settings()?)),
            Request::ChangeSettings(change) => self.change_settings(&change, &actor),
            Request::ListAudit { before } => {
                let page = audit::list(&self.database.lock(), before, self.now())?;
                Ok(Response::Audit(page))
            }
            Request::Area(request) => self
                .areas
                .handle(&actor, &session, request)
                .map(Response::Area),
        }
    }

    fn sign_in(
        &self,
        username: &str,
        password: &Password,
        client_address: IpAddr,
    ) -> Result<Response, AgentError> {
        let started = Instant::now();
        let _place = SignInPlace::take(&self.sign_ins)?;
        let subjects = [
            limit_subject("user", username),
            limit_subject("address", &sign_in_limits::network_of(client_address)),
        ];

        self.begin_attempt(&subjects)?;

        if let Err(reason) = self.check_sign_in(username, password, client_address) {
            self.record_failed_sign_in(username, client_address, &subjects, reason)?;
            thread::sleep(
                self.failed_sign_in_duration
                    .saturating_sub(started.elapsed()),
            );
            return Err(AgentError::SignInFailed);
        }

        let token = self.create_session(username, client_address, &subjects)?;
        let session = self.session_info(username)?;
        self.areas.alerts().signed_in();

        Ok(Response::SignedIn { token, session })
    }

    fn begin_attempt(&self, subjects: &[String]) -> Result<(), AgentError> {
        let mut connection = self.database.lock();
        let transaction = connection.transaction().map_err(sqlite_error)?;
        let attempt = sign_in_limits::begin(&transaction, subjects, self.now())?;
        transaction.commit().map_err(sqlite_error)?;

        match attempt {
            Attempt::Allowed => Ok(()),
            Attempt::Refused {
                retry_after_seconds,
            } => Err(AgentError::TooManyAttempts {
                retry_after_seconds,
            }),
        }
    }

    fn check_sign_in(
        &self,
        username: &str,
        password: &Password,
        client_address: IpAddr,
    ) -> Result<(), &'static str> {
        if username.is_empty() || username.len() > MAX_USERNAME_BYTES {
            return Err("Unknown user");
        }
        if password.expose().is_empty() {
            return Err("Wrong password");
        }

        match self
            .accounts
            .check_password(username, password, client_address)
        {
            PasswordCheck::Accepted => {}
            PasswordCheck::WrongPassword if !self.accounts.exists(username) => {
                return Err("Unknown user");
            }
            PasswordCheck::WrongPassword => return Err("Wrong password"),
            PasswordCheck::AccountUnavailable => return Err("Account is not available"),
        }
        if !self.accounts.is_admin(username) {
            return Err("Not a member of the sudo group");
        }

        Ok(())
    }

    /// An unknown name is not recorded, because people sometimes type their
    /// password into the username field.
    fn record_failed_sign_in(
        &self,
        username: &str,
        client_address: IpAddr,
        subjects: &[String],
        reason: &str,
    ) -> Result<(), AgentError> {
        let actor = Actor {
            username: self.accounts.exists(username).then(|| username.to_owned()),
            client_address: client_address.to_string(),
        };

        self.in_transaction(|connection, now| {
            let is_blocked = sign_in_limits::fail(connection, subjects, now)?;
            let mut detail = reason.to_owned();
            if is_blocked {
                detail.push_str(". Too many attempts, sign-in paused for 10 minutes");
            }

            audit::record(
                connection,
                &NewEntry {
                    at: now,
                    actor: &actor,
                    action: AuditAction::SignIn,
                    target: "",
                    result: AuditResult::Failed,
                    detail: &detail,
                },
            )
        })
    }

    fn create_session(
        &self,
        username: &str,
        client_address: IpAddr,
        subjects: &[String],
    ) -> Result<SessionToken, AgentError> {
        let token = new_token()?;
        let actor = Actor {
            username: Some(username.to_owned()),
            client_address: client_address.to_string(),
        };

        self.in_transaction(|connection, now| {
            sign_in_limits::succeed(connection, subjects)?;
            sessions::create(connection, &token, username, &actor.client_address, now)?;
            audit::record(
                connection,
                &success(now, &actor, AuditAction::SignIn, "", ""),
            )
        })?;

        Ok(token)
    }

    pub fn areas(&self) -> &Areas {
        &self.areas
    }

    /// Whether a stream may go on. Unlike a request, this is not use of the session.
    pub fn is_session_open(&self, session: &Session) -> bool {
        let is_open = self.in_transaction(|connection, now| {
            let idle_hours = settings::load(connection)?.session_idle_hours;
            sessions::remove_expired(connection, idle_hours, now)?;
            sessions::is_open(connection, session.id)
        });

        is_open.unwrap_or(false) && self.accounts.is_admin(&session.username)
    }

    pub fn authorize(
        &self,
        token: Option<&SessionToken>,
        is_background: bool,
    ) -> Result<Session, AgentError> {
        let token = token.ok_or(AgentError::SessionRequired)?;
        let session = self
            .in_transaction(|connection, now| {
                let idle_hours = settings::load(connection)?.session_idle_hours;
                sessions::remove_expired(connection, idle_hours, now)?;

                let session = sessions::find(connection, token)?;
                if let Some(session) = &session
                    && !is_background
                {
                    sessions::touch(connection, session.id, now)?;
                }
                Ok(session)
            })?
            .ok_or(AgentError::SessionRequired)?;

        if !self.accounts.is_admin(&session.username) {
            sessions::end(&self.database.lock(), session.id)?;
            return Err(AgentError::SessionRequired);
        }

        Ok(session)
    }

    fn sign_out(&self, session: &Session, actor: &Actor) -> Result<Response, AgentError> {
        self.in_transaction(|connection, now| {
            sessions::end(connection, session.id)?;
            audit::record(
                connection,
                &success(now, actor, AuditAction::SignOut, "", ""),
            )
        })?;

        Ok(Response::Done)
    }

    fn end_session(&self, id: i64, actor: &Actor) -> Result<Response, AgentError> {
        let ended = self.in_transaction(|connection, now| {
            let Some(username) = sessions::end(connection, id)? else {
                return Ok(false);
            };
            audit::record(
                connection,
                &success(now, actor, AuditAction::EndSession, &username, ""),
            )?;
            Ok(true)
        })?;
        if !ended {
            return Err(AgentError::NotFound(
                "That session has already ended.".to_owned(),
            ));
        }

        Ok(Response::Done)
    }

    fn change_settings(
        &self,
        change: &SettingsChange,
        actor: &Actor,
    ) -> Result<Response, AgentError> {
        settings::validate(change)?;

        let settings = self.in_transaction(|connection, now| {
            for (name, detail) in settings::save(connection, change)? {
                audit::record(
                    connection,
                    &success(now, actor, AuditAction::ChangeSetting, name, &detail),
                )?;
            }
            settings::load(connection)
        })?;

        Ok(Response::Settings(settings))
    }

    fn current_session(&self, username: &str) -> Result<Response, AgentError> {
        Ok(Response::Session(self.session_info(username)?))
    }

    fn session_info(&self, username: &str) -> Result<SessionInfo, AgentError> {
        Ok(SessionInfo {
            username: username.to_owned(),
            server_name: server_name()?,
            has_graphics_card: self.areas.has_graphics_card(),
            has_lights: self.areas.has_lights(),
            has_runners: self.areas.has_runners(),
            version: env!("CARGO_PKG_VERSION").to_owned(),
            theme: self.load_settings()?.theme,
        })
    }

    fn load_settings(&self) -> Result<Settings, AgentError> {
        Ok(settings::load(&self.database.lock())?)
    }

    fn in_transaction<T>(
        &self,
        work: impl FnOnce(&Connection, i64) -> Result<T, DatabaseError>,
    ) -> Result<T, AgentError> {
        let mut connection = self.database.lock();
        let transaction = connection.transaction().map_err(sqlite_error)?;
        let value = work(&transaction, self.now())?;
        transaction.commit().map_err(sqlite_error)?;

        Ok(value)
    }

    fn now(&self) -> i64 {
        (self.clock)()
    }
}

fn success<'a>(
    at: i64,
    actor: &'a Actor,
    action: AuditAction,
    target: &'a str,
    detail: &'a str,
) -> NewEntry<'a> {
    NewEntry {
        at,
        actor,
        action,
        target,
        result: AuditResult::Succeeded,
        detail,
    }
}

pub(crate) fn new_token() -> Result<SessionToken, AgentError> {
    let mut bytes = [0; TOKEN_BYTES];
    getrandom::fill(&mut bytes).map_err(|error| {
        tracing::error!("could not read random bytes: {error}");
        AgentError::Internal
    })?;

    Ok(SessionToken::new(to_hex(&bytes)))
}

pub(crate) fn server_name() -> Result<String, AgentError> {
    let name = nix::unistd::gethostname().map_err(|error| {
        tracing::error!("could not read the host name: {error}");
        AgentError::Internal
    })?;

    Ok(name.to_string_lossy().into_owned())
}

/// Hashed, because people sometimes type their password into the username field.
fn limit_subject(kind: &str, value: &str) -> String {
    to_hex(&Sha256::digest(format!("{kind}:{value}")))
}

fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub fn unix_time() -> i64 {
    let since_epoch = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();

    i64::try_from(since_epoch.as_secs()).unwrap_or(i64::MAX)
}
