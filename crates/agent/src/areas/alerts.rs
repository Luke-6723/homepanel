mod delivery;
mod discord;
mod discord_api;
mod discord_app;
mod email;
mod store;
mod text;

use std::{
    net::IpAddr,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

use homepanel_protocol::{
    AgentError, Problem, ProblemKind, SecretText, Severity,
    areas::alerts::{
        AlertEvent, Channel, DiscordAppChange, DiscordAppState, DiscordState, EmailChange,
        EmailState, Request, Response, RulesChange, Setup, StreamRequest, Thresholds,
    },
};
use rusqlite::Connection;
use tokio::{
    runtime::Handle,
    sync::{Notify, mpsc},
    task, time,
};

pub use self::delivery::Endpoints;
use self::{
    delivery::{DeliveryError, Target, hide_secrets},
    discord::Discord,
    discord_app::DiscordApp,
    email::Email,
    store::{NewAlert, Next, OpenProblem, Rules, Waiting},
    text::{Message, Tone},
};
use super::{Context, Dependencies};
use crate::{
    database::{Database, DatabaseError},
    problems::ProblemBoard,
    service::{new_token, server_name, unix_time},
    settings,
    stream::{StreamChannel, StreamError},
    thresholds,
};

const AREA: &str = "alerts";
/// How long somebody may take to sign in with Discord.
const DISCORD_SIGN_IN_LIMIT: Duration = Duration::from_secs(10 * 60);
/// How long to wait after the database could not be used.
const DATABASE_RETRY: Duration = Duration::from_secs(60);

enum Event {
    SetupChanged,
    SignedIn { username: String, address: IpAddr },
}

/// A sign-in with Discord that has begun. Only the session that began it can finish it.
struct DiscordSignIn {
    state: String,
    session_id: i64,
    return_address: String,
    began: Instant,
}

pub struct Alerts {
    database: Arc<Database>,
    problems: Arc<ProblemBoard>,
    endpoints: Endpoints,
    events: mpsc::UnboundedSender<Event>,
    /// Taken by `start`.
    received_events: Mutex<Option<mpsc::UnboundedReceiver<Event>>>,
    discord_sign_in: Mutex<Option<DiscordSignIn>>,
    new_deliveries: [Notify; 3],
    /// Goes up with every change to a channel, so that a result of the old settings is
    /// not held against the new ones.
    channel_revision: AtomicU64,
}

impl Alerts {
    pub fn new(dependencies: &Dependencies) -> Self {
        let (events, received_events) = mpsc::unbounded_channel();
        if let Err(error) = dependencies.database.migrate_area(AREA, store::MIGRATIONS) {
            tracing::error!("could not prepare the alert tables: {error}");
        }

        Self {
            database: Arc::clone(&dependencies.database),
            problems: Arc::clone(&dependencies.problems),
            endpoints: dependencies.alert_endpoints.clone(),
            events,
            received_events: Mutex::new(Some(received_events)),
            discord_sign_in: Mutex::new(None),
            new_deliveries: [Notify::new(), Notify::new(), Notify::new()],
            channel_revision: AtomicU64::new(0),
        }
    }

    /// Starts background work. Called once, inside the async runtime.
    pub fn start(self: &Arc<Self>) {
        let events = self
            .received_events
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        let Some(events) = events else {
            return;
        };

        tokio::spawn(Arc::clone(self).watch(events));
        for channel in store::ALL_CHANNELS {
            tokio::spawn(Arc::clone(self).deliver(channel));
        }
    }

    /// Only passes the sign-in on, so it can neither delay it nor make it fail.
    pub fn signed_in(&self, username: &str, address: IpAddr) {
        self.tell(Event::SignedIn {
            username: username.to_owned(),
            address,
        });
    }

    /// Runs on a thread that may block.
    pub fn handle(&self, context: &Context<'_>, request: Request) -> Result<Response, AgentError> {
        match request {
            Request::Setup => self.setup(),
            Request::SaveRules(change) => {
                let outcome = self.save_rules(&change);
                context.record("change which alerts are sent", &outcome);
                outcome
            }
            Request::SaveDiscord { webhook } => {
                let outcome = self.save_discord(&webhook);
                context.record("change the Discord webhook for alerts", &outcome);
                outcome
            }
            Request::SaveDiscordApp(change) => {
                let outcome = self.save_discord_app(change);
                context.record("change the Discord app for alerts", &outcome);
                outcome
            }
            Request::BeginDiscordSignIn { return_address } => {
                self.begin_discord_sign_in(context, return_address)
            }
            Request::FinishDiscordSignIn { code, state } => {
                let outcome = self.finish_discord_sign_in(context, &code, &state);
                context.record("choose who gets alerts on Discord", &outcome);
                outcome
            }
            Request::SaveEmail(change) => {
                let outcome = self.save_email(change);
                context.record("change the mail server for alerts", &outcome);
                outcome
            }
            Request::RemoveChannel(channel) => {
                let outcome = self.remove_channel(channel);
                context.record(&format!("stop alerts by {}", name(channel)), &outcome);
                outcome
            }
            Request::Test(channel) => self.test(context, channel),
            Request::History { before } => {
                let page = store::history(&self.database.lock(), before)?;
                Ok(Response::History(page))
            }
        }
    }

    /// Dropped as soon as the browser leaves or the session ends.
    pub async fn stream(
        &self,
        _username: &str,
        request: StreamRequest,
        _channel: StreamChannel,
    ) -> Result<(), StreamError> {
        match request {}
    }

    fn setup(&self) -> Result<Response, AgentError> {
        let connection = self.database.lock();
        let discord_app = settings::read::<DiscordApp>(&connection, store::DISCORD_APP)?;
        let discord = settings::read::<Discord>(&connection, store::DISCORD)?;
        let email = settings::read::<Email>(&connection, store::EMAIL)?;
        let discord_app_failure = store::failure(&connection, Channel::DiscordApp)?;
        let discord_failure = store::failure(&connection, Channel::Discord)?;
        let email_failure = store::failure(&connection, Channel::Email)?;

        Ok(Response::Setup(Box::new(Setup {
            rules: store::rules(&connection)?,
            thresholds: thresholds::load(&connection)?,
            discord_app: discord_app.map(|app| DiscordAppState {
                application_id: app.application_id,
                recipient: app.recipient.map(|recipient| recipient.name),
                failure: discord_app_failure,
            }),
            discord: discord.map(|_| DiscordState {
                failure: discord_failure,
            }),
            email: email.map(|email| EmailState {
                settings: email.settings,
                has_password: email.password.is_some(),
                failure: email_failure,
            }),
        })))
    }

    fn save_rules(&self, change: &RulesChange) -> Result<Response, AgentError> {
        validate(&change.thresholds)?;
        self.in_transaction(|connection| {
            store::save_rules(connection, &change.rules)?;
            thresholds::save(connection, &change.thresholds)
        })?;
        self.tell(Event::SetupChanged);

        self.setup()
    }

    fn save_discord(&self, webhook: &SecretText) -> Result<Response, AgentError> {
        let discord = Discord::from_address(webhook)?;

        self.change_channel(Channel::Discord, |connection| {
            settings::write(connection, store::DISCORD, &discord)?;
            store::restart_channel(connection, Channel::Discord, unix_time())
        })
    }

    fn save_discord_app(&self, change: DiscordAppChange) -> Result<Response, AgentError> {
        let saved = settings::read(&self.database.lock(), store::DISCORD_APP)?;
        let app = DiscordApp::from_change(change, saved)?;

        self.store_discord_app(&app)
    }

    fn store_discord_app(&self, app: &DiscordApp) -> Result<Response, AgentError> {
        self.change_channel(Channel::DiscordApp, |connection| {
            settings::write(connection, store::DISCORD_APP, app)?;
            store::restart_channel(connection, Channel::DiscordApp, unix_time())
        })
    }

    fn saved_discord_app(&self) -> Result<(DiscordApp, u64), AgentError> {
        let connection = self.database.lock();
        let app = settings::read(&connection, store::DISCORD_APP)?
            .ok_or_else(|| AgentError::NotFound("Save the Discord app first.".to_owned()))?;

        Ok((app, self.channel_revision.load(Ordering::Relaxed)))
    }

    fn begin_discord_sign_in(
        &self,
        context: &Context<'_>,
        return_address: String,
    ) -> Result<Response, AgentError> {
        let (app, _) = self.saved_discord_app()?;
        let state = new_token()?.expose().to_owned();
        let address = app.sign_in_address(&self.endpoints.discord, &return_address, &state);

        *self.lock_discord_sign_in() = Some(DiscordSignIn {
            state,
            session_id: context.session_id,
            return_address,
            began: Instant::now(),
        });

        Ok(Response::SignInAddress(address))
    }

    fn finish_discord_sign_in(
        &self,
        context: &Context<'_>,
        code: &SecretText,
        state: &str,
    ) -> Result<Response, AgentError> {
        let begun = self.lock_discord_sign_in().take_if(|begun| {
            begun.state == state
                && begun.session_id == context.session_id
                && begun.began.elapsed() < DISCORD_SIGN_IN_LIMIT
        });
        let begun = begun.ok_or_else(|| {
            AgentError::InvalidInput(
                "This sign-in with Discord is no longer valid. Start it again.".to_owned(),
            )
        })?;
        let (mut app, revision) = self.saved_discord_app()?;

        let recipient = app
            .find_recipient(&self.endpoints.discord, code, &begun.return_address)
            .map_err(|error| AgentError::ToolFailed {
                message: "Discord did not accept the sign-in.".to_owned(),
                detail: hide_secrets(&error.message, &app.secrets()),
            })?;
        if self.channel_revision.load(Ordering::Relaxed) != revision {
            return Err(AgentError::InvalidInput(
                "The settings changed in the meantime. Sign in with Discord again.".to_owned(),
            ));
        }
        app.recipient = Some(recipient);

        self.store_discord_app(&app)
    }

    fn lock_discord_sign_in(&self) -> MutexGuard<'_, Option<DiscordSignIn>> {
        self.discord_sign_in
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn save_email(&self, change: EmailChange) -> Result<Response, AgentError> {
        let saved = settings::read(&self.database.lock(), store::EMAIL)?;
        let email = Email::from_change(change, saved)?;

        self.change_channel(Channel::Email, |connection| {
            settings::write(connection, store::EMAIL, &email)?;
            store::restart_channel(connection, Channel::Email, unix_time())
        })
    }

    fn remove_channel(&self, channel: Channel) -> Result<Response, AgentError> {
        self.change_channel(channel, |connection| {
            store::remove_channel(connection, channel)
        })
    }

    fn change_channel(
        &self,
        channel: Channel,
        change: impl FnOnce(&Connection) -> Result<(), DatabaseError>,
    ) -> Result<Response, AgentError> {
        self.in_transaction(|connection| {
            self.channel_revision.fetch_add(1, Ordering::Relaxed);
            change(connection)
        })?;
        self.wake(channel);
        self.tell(Event::SetupChanged);

        self.setup()
    }

    fn test(&self, context: &Context<'_>, channel: Channel) -> Result<Response, AgentError> {
        let (target, revision) = self.target(channel)?;
        let target =
            target.ok_or_else(|| AgentError::NotFound("Save the settings first.".to_owned()))?;
        let message = Message::new(
            unix_time(),
            Tone::Notice,
            "Test alert",
            "Alerts from this server arrive here.",
            &server_name()?,
        );

        let result = Handle::current().block_on(target.send(self.endpoints.clone(), message));
        let outcome = match &result {
            Ok(()) => Ok(()),
            Err(error) => Err(AgentError::InvalidInput(error.message.clone())),
        };
        context.record(&format!("send a test alert by {}", name(channel)), &outcome);

        self.in_transaction(|connection| {
            if self.channel_revision.load(Ordering::Relaxed) != revision {
                return Ok(());
            }
            self.note_result(connection, channel, &result)?;
            if result.is_ok() {
                store::restart_channel(connection, channel, unix_time())?;
            }
            Ok(())
        })?;
        self.wake(channel);

        Ok(Response::Tested(result.err().map(|error| error.message)))
    }

    /// Turns changes of the problem list and sign-ins into alerts.
    async fn watch(self: Arc<Self>, mut events: mpsc::UnboundedReceiver<Event>) {
        let mut updates = self.problems.updates();
        let mut sign_in = None;

        loop {
            let alerts = Arc::clone(&self);
            let is_done = run_blocking(move || alerts.evaluate(sign_in)).await;
            sign_in = None;

            tokio::select! {
                update = updates.next() => {
                    if update.is_none() {
                        return;
                    }
                }
                event = events.recv() => match event {
                    Some(Event::SignedIn { username, address }) => {
                        sign_in = Some((username, address));
                    }
                    Some(Event::SetupChanged) => {}
                    None => return,
                },
                () = time::sleep(DATABASE_RETRY), if is_done.is_none() => {}
            }
        }
    }

    fn evaluate(&self, sign_in: Option<(String, IpAddr)>) -> Result<(), DatabaseError> {
        let reported = self.problems.by_area();
        let now = unix_time();
        self.write(|connection| {
            let rules = store::rules(connection)?;
            let channels = store::channels(connection)?;

            for (area, problems) in &reported {
                compare(connection, area, problems, &rules, &channels, now)?;
            }
            if let Some((username, address)) = &sign_in {
                note_sign_in(connection, username, *address, &rules, &channels, now)?;
            }
            self.publish_own_problems(connection, &rules, &channels)
        })?;
        for channel in store::ALL_CHANNELS {
            self.wake(channel);
        }

        Ok(())
    }

    /// Called with the database locked, so that an older state cannot be published last.
    fn publish_own_problems(
        &self,
        connection: &Connection,
        rules: &Rules,
        channels: &[Channel],
    ) -> Result<(), DatabaseError> {
        let mut problems = Vec::new();
        if channels.is_empty() && has_any(rules) {
            problems.push(Problem {
                kind: ProblemKind::NoAlertChannel,
                subject: AREA.to_owned(),
                severity: Severity::Warning,
                title: "Nobody is told about problems".to_owned(),
                detail: "Set up Discord or email under Alerts.".to_owned(),
            });
        }
        for channel in channels {
            if let Some(error) = store::failure(connection, *channel)? {
                problems.push(Problem {
                    kind: ProblemKind::AlertDelivery,
                    subject: name(*channel).to_owned(),
                    severity: Severity::Failed,
                    title: format!("Alerts by {} do not arrive", name(*channel)),
                    detail: error,
                });
            }
        }
        self.problems.publish(AREA, problems);

        Ok(())
    }

    /// Sends what waits for one channel, and sleeps until there is something to do.
    async fn deliver(self: Arc<Self>, channel: Channel) {
        loop {
            let alerts = Arc::clone(&self);
            let next = run_blocking(move || alerts.next_delivery(channel)).await;
            let wait = match next {
                Some((Next::Due(delivery), Some(target), revision)) => {
                    if self.attempt(channel, delivery, target, revision).await {
                        continue;
                    }
                    Some(DATABASE_RETRY)
                }
                Some((Next::InSeconds(seconds), Some(_), _)) => Some(Duration::from_secs(seconds)),
                Some(_) => None,
                None => Some(DATABASE_RETRY),
            };
            let woken = self.new_deliveries[channel as usize].notified();

            match wait {
                Some(wait) => {
                    let _ = time::timeout(wait, woken).await;
                }
                None => woken.await,
            }
        }
    }

    fn next_delivery(
        &self,
        channel: Channel,
    ) -> Result<(Next, Option<Target>, u64), DatabaseError> {
        let connection = self.database.lock();
        let next = store::next_delivery(&connection, channel, unix_time())?;
        let target = store::target(&connection, channel)?;

        Ok((next, target, self.channel_revision.load(Ordering::Relaxed)))
    }

    /// Returns whether the result could be saved.
    async fn attempt(
        self: &Arc<Self>,
        channel: Channel,
        delivery: Waiting,
        target: Target,
        revision: u64,
    ) -> bool {
        let message = Message::new(
            delivery.at,
            delivery.event.into(),
            &text::headline(delivery.event, &delivery.title),
            &delivery.detail,
            &server_name().unwrap_or_default(),
        );
        let result = target.send(self.endpoints.clone(), message).await;
        if let Err(error) = &result {
            tracing::warn!(
                "alert by {} not delivered: {}",
                name(channel),
                error.message
            );
        }

        let alerts = Arc::clone(self);
        let saved = run_blocking(move || {
            alerts.write(|connection| {
                let is_current = alerts.channel_revision.load(Ordering::Relaxed) == revision;
                if !is_current && result.is_err() {
                    return Ok(());
                }
                store::finish_delivery(connection, &delivery, &result, unix_time())?;
                if is_current {
                    alerts.note_result(connection, channel, &result)?;
                }
                Ok(())
            })
        })
        .await;

        saved.is_some()
    }

    fn note_result(
        &self,
        connection: &Connection,
        channel: Channel,
        result: &Result<(), DeliveryError>,
    ) -> Result<(), DatabaseError> {
        match result {
            Ok(()) => store::clear_failure(connection, channel)?,
            Err(error) if error.retry_after_seconds.is_some() => return Ok(()),
            Err(error) => store::set_failure(connection, channel, &error.message)?,
        }

        self.publish_own_problems(
            connection,
            &store::rules(connection)?,
            &store::channels(connection)?,
        )
    }

    fn target(&self, channel: Channel) -> Result<(Option<Target>, u64), AgentError> {
        let connection = self.database.lock();
        let target = store::target(&connection, channel)?;

        Ok((target, self.channel_revision.load(Ordering::Relaxed)))
    }

    fn write<T>(
        &self,
        work: impl FnOnce(&Connection) -> Result<T, DatabaseError>,
    ) -> Result<T, DatabaseError> {
        let mut connection = self.database.lock();
        let transaction = connection.transaction()?;
        let value = work(&transaction)?;
        transaction.commit()?;

        Ok(value)
    }

    fn in_transaction<T>(
        &self,
        work: impl FnOnce(&Connection) -> Result<T, DatabaseError>,
    ) -> Result<T, AgentError> {
        Ok(self.write(work)?)
    }

    fn wake(&self, channel: Channel) {
        self.new_deliveries[channel as usize].notify_one();
    }

    fn tell(&self, event: Event) {
        // Fails only while the agent stops.
        let _ = self.events.send(event);
    }
}

/// Finds what started and what ended since the area last reported. An area that has not
/// reported since the agent started is not in the list, so its problems stay open.
fn compare(
    connection: &Connection,
    area: &str,
    problems: &[Problem],
    rules: &Rules,
    channels: &[Channel],
    now: i64,
) -> Result<(), DatabaseError> {
    let known = store::open_problems(connection, area)?;
    let mut seen: Vec<&Problem> = Vec::new();

    for problem in problems {
        let Some(is_wanted) = rule_for(rules, problem.kind) else {
            continue;
        };
        if seen
            .iter()
            .any(|other| is_same(problem, other.kind, &other.subject))
        {
            continue;
        }
        seen.push(problem);

        let open = known
            .iter()
            .find(|open| is_same(problem, open.kind, &open.subject));
        // Without a channel it stays unannounced, and is told once there is one.
        let announces =
            is_wanted && !channels.is_empty() && !open.is_some_and(|open| open.is_announced);
        if announces {
            let alert = NewAlert {
                at: now,
                event: AlertEvent::Started,
                kind: Some(problem.kind),
                subject: &problem.subject,
                title: &problem.title,
                detail: &problem.detail,
            };
            store::add_alert(connection, &alert, channels)?;
        }
        if announces || open.is_none() {
            store::save_problem(connection, area, problem, announces)?;
        }
    }

    for open in &known {
        if !seen
            .iter()
            .any(|problem| is_same(problem, open.kind, &open.subject))
        {
            end(connection, area, open, rules, channels, now)?;
        }
    }

    Ok(())
}

fn end(
    connection: &Connection,
    area: &str,
    open: &OpenProblem,
    rules: &Rules,
    channels: &[Channel],
    now: i64,
) -> Result<(), DatabaseError> {
    store::remove_problem(connection, area, open)?;
    if !open.is_announced || rule_for(rules, open.kind) != Some(true) {
        return Ok(());
    }

    let alert = NewAlert {
        at: now,
        event: AlertEvent::Ended,
        kind: Some(open.kind),
        subject: &open.subject,
        title: &open.title,
        detail: "",
    };

    store::add_alert(connection, &alert, channels)
}

fn note_sign_in(
    connection: &Connection,
    username: &str,
    address: IpAddr,
    rules: &Rules,
    channels: &[Channel],
    now: i64,
) -> Result<(), DatabaseError> {
    let is_new = store::remember_address(connection, username, &network_of(address))?;
    if !is_new || !rules.new_address || channels.is_empty() {
        return Ok(());
    }

    let address = address.to_canonical();
    let alert = NewAlert {
        at: now,
        event: AlertEvent::SignIn,
        kind: None,
        subject: username,
        title: &format!("{username} signed in from a new address, {address}"),
        detail: "If this was not you, end the session under Settings and change the password \
                 of the account.",
    };

    store::add_alert(connection, &alert, channels)
}

/// Devices change the second half of their IPv6 address all the time.
fn network_of(address: IpAddr) -> String {
    match address.to_canonical() {
        IpAddr::V4(address) => address.to_string(),
        IpAddr::V6(address) => {
            let [first, second, third, fourth, ..] = address.segments();
            format!("{first:x}:{second:x}:{third:x}:{fourth:x}::/64")
        }
    }
}

fn is_same(problem: &Problem, kind: ProblemKind, subject: &str) -> bool {
    problem.kind == kind && problem.subject == subject
}

/// Whether the rule for this kind is on, or `None` if there is no rule for it. The
/// problems of this area have none, so a failed delivery never leads to an alert.
fn rule_for(rules: &Rules, kind: ProblemKind) -> Option<bool> {
    match kind {
        ProblemKind::DiskHealth => Some(rules.disk_health),
        ProblemKind::DiskSpace => Some(rules.disk_space),
        ProblemKind::Temperature => Some(rules.temperature),
        ProblemKind::FailedUnit => Some(rules.failed_units),
        ProblemKind::StoppedContainer => Some(rules.stopped_containers),
        ProblemKind::SecurityUpdates => Some(rules.security_updates),
        ProblemKind::RebootNeeded
        | ProblemKind::NoRedundancy
        | ProblemKind::NoAlertChannel
        | ProblemKind::AlertDelivery
        | ProblemKind::RemoteAccess => None,
    }
}

fn has_any(rules: &Rules) -> bool {
    rules.disk_health
        || rules.disk_space
        || rules.temperature
        || rules.failed_units
        || rules.stopped_containers
        || rules.security_updates
        || rules.new_address
}

fn validate(thresholds: &Thresholds) -> Result<(), AgentError> {
    let checks = [
        ("disk space", thresholds.disk_used_percent, 50..=99),
        ("disk temperature", thresholds.disk_celsius, 30..=80),
        (
            "processor temperature",
            thresholds.processor_celsius,
            50..=110,
        ),
    ];
    for (what, value, allowed) in checks {
        if !allowed.contains(&value) {
            return Err(AgentError::InvalidInput(format!(
                "Choose a limit for {what} from {} to {}.",
                allowed.start(),
                allowed.end()
            )));
        }
    }

    Ok(())
}

fn name(channel: Channel) -> &'static str {
    match channel {
        Channel::DiscordApp => "Discord message",
        Channel::Discord => "Discord webhook",
        Channel::Email => "email",
    }
}

/// `None` after a failure, which is in the journal.
async fn run_blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, DatabaseError> + Send + 'static,
) -> Option<T> {
    match task::spawn_blocking(work).await {
        Ok(Ok(value)) => Some(value),
        Ok(Err(error)) => {
            tracing::error!("alerts could not use the database: {error}");
            None
        }
        Err(error) => {
            tracing::error!("alerts stopped unexpectedly: {error}");
            None
        }
    }
}
