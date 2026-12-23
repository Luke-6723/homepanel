#![allow(clippy::unwrap_used)]

use std::{
    os::unix::fs::PermissionsExt,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicI64, AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};

use homepanel_agent::{
    accounts::{Accounts, PasswordCheck},
    areas::{Areas, Dependencies},
    database::Database,
    service::Service,
};
use homepanel_protocol::{
    AgentError, AuditAction, AuditPage, AuditResult, Password, Request, RequestEnvelope, Response,
    SessionSummary, SessionToken, SettingsChange, Theme,
};
use tempfile::TempDir;

const MINUTE: i64 = 60;
const HOUR: i64 = 60 * MINUTE;
const HOME: &str = "192.0.2.1";
const ELSEWHERE: &str = "192.0.2.2";

#[derive(Clone, Default)]
struct FakeAccounts {
    alice_lost_admin: Arc<AtomicBool>,
    password_checks: Arc<AtomicUsize>,
    check_duration: Duration,
}

impl Accounts for FakeAccounts {
    fn exists(&self, username: &str) -> bool {
        ["alice", "bob"].contains(&username)
    }

    fn check_password(
        &self,
        username: &str,
        password: &Password,
        _client_address: std::net::IpAddr,
    ) -> PasswordCheck {
        self.password_checks.fetch_add(1, Ordering::Relaxed);
        std::thread::sleep(self.check_duration);
        if self.exists(username) && password.expose() == "correct" {
            return PasswordCheck::Accepted;
        }

        PasswordCheck::WrongPassword
    }

    fn is_admin(&self, username: &str) -> bool {
        username == "alice" && !self.alice_lost_admin.load(Ordering::Relaxed)
    }
}

struct Panel {
    service: Service,
    accounts: FakeAccounts,
    now: Arc<AtomicI64>,
    folder: TempDir,
}

impl Panel {
    fn new() -> Self {
        Self::with(FakeAccounts::default(), Duration::ZERO)
    }

    fn with(accounts: FakeAccounts, failed_sign_in_duration: Duration) -> Self {
        let folder = TempDir::new().unwrap();
        let database = Arc::new(Database::open(&folder.path().join("test.db")).unwrap());
        let now = Arc::new(AtomicI64::new(1_000_000));
        let clock = Arc::clone(&now);
        let areas = Areas::new(Dependencies::new(Arc::clone(&database), folder.path()));
        let service = Service::new(database, Box::new(accounts.clone()), areas)
            .with_clock(Box::new(move || clock.load(Ordering::Relaxed)))
            .with_failed_sign_in_duration(failed_sign_in_duration);

        Self {
            service,
            accounts,
            now,
            folder,
        }
    }

    fn wait(&self, seconds: i64) {
        self.now.fetch_add(seconds, Ordering::Relaxed);
    }

    fn sign_in(
        &self,
        username: &str,
        password: &str,
        from: &str,
    ) -> Result<SessionToken, AgentError> {
        let response = self.service.handle(RequestEnvelope {
            session: None,
            client_address: from.parse().unwrap(),
            is_background: false,
            request: Request::SignIn {
                username: username.to_owned(),
                password: Password::new(password.to_owned()),
            },
        })?;
        let Response::SignedIn { token, .. } = response else {
            panic!("expected a session, got {response:?}");
        };

        Ok(token)
    }

    fn send(&self, token: &SessionToken, request: Request) -> Result<Response, AgentError> {
        self.service.handle(RequestEnvelope {
            session: Some(token.clone()),
            client_address: HOME.parse().unwrap(),
            is_background: false,
            request,
        })
    }

    fn sessions(&self, token: &SessionToken) -> Vec<SessionSummary> {
        let Response::Sessions(sessions) = self.send(token, Request::ListSessions).unwrap() else {
            panic!("expected sessions");
        };

        sessions
    }

    fn audit(&self, token: &SessionToken, before: Option<i64>) -> AuditPage {
        let Response::Audit(page) = self.send(token, Request::ListAudit { before }).unwrap() else {
            panic!("expected an audit page");
        };

        page
    }
}

#[test]
fn only_an_admin_with_the_right_password_can_sign_in() {
    let panel = Panel::new();

    assert!(panel.sign_in("alice", "correct", HOME).is_ok());

    for (username, password) in [
        ("alice", "wrong"),
        ("alice", ""),
        ("bob", "correct"),
        ("nobody", "correct"),
    ] {
        let error = panel.sign_in(username, password, HOME).unwrap_err();
        assert_eq!(error, AgentError::SignInFailed);
    }
}

#[test]
fn a_username_is_blocked_after_five_failures_from_any_address() {
    let panel = Panel::new();
    for index in 0..5 {
        let address = format!("198.51.100.{index}");
        let error = panel.sign_in("alice", "wrong", &address).unwrap_err();
        assert_eq!(error, AgentError::SignInFailed);
    }

    let error = panel.sign_in("alice", "correct", HOME).unwrap_err();
    assert_eq!(
        error,
        AgentError::TooManyAttempts {
            retry_after_seconds: 10 * MINUTE
        }
    );

    panel.wait(10 * MINUTE - 1);
    assert!(panel.sign_in("alice", "correct", HOME).is_err());
    panel.wait(1);
    assert!(panel.sign_in("alice", "correct", HOME).is_ok());
}

#[test]
fn an_address_is_blocked_after_five_failures_for_any_username() {
    let panel = Panel::new();
    for index in 0..5 {
        panel
            .sign_in(&format!("guess{index}"), "wrong", ELSEWHERE)
            .unwrap_err();
    }

    let error = panel.sign_in("alice", "correct", ELSEWHERE).unwrap_err();

    assert!(matches!(error, AgentError::TooManyAttempts { .. }));
    assert!(panel.sign_in("alice", "correct", HOME).is_ok());
}

#[test]
fn a_block_lasts_ten_minutes_from_the_fifth_failure() {
    let panel = Panel::new();
    for _ in 0..5 {
        panel.sign_in("alice", "wrong", HOME).unwrap_err();
        panel.wait(2 * MINUTE);
    }

    panel.wait(7 * MINUTE);

    assert!(matches!(
        panel.sign_in("alice", "correct", HOME),
        Err(AgentError::TooManyAttempts { .. })
    ));
}

#[test]
fn slow_failures_and_failures_before_a_success_do_not_block() {
    let panel = Panel::new();
    for _ in 0..8 {
        panel.sign_in("alice", "wrong", HOME).unwrap_err();
        panel.wait(3 * MINUTE);
    }
    panel.sign_in("alice", "correct", HOME).unwrap();
    for _ in 0..4 {
        panel.sign_in("alice", "wrong", HOME).unwrap_err();
    }

    assert!(panel.sign_in("alice", "correct", HOME).is_ok());
}

#[test]
fn attempts_sent_at_once_cannot_get_past_the_limit() {
    let accounts = FakeAccounts {
        check_duration: Duration::from_millis(200),
        ..FakeAccounts::default()
    };
    let panel = Panel::with(accounts, Duration::ZERO);

    std::thread::scope(|scope| {
        for _ in 0..20 {
            scope.spawn(|| panel.sign_in("alice", "wrong", HOME).unwrap_err());
        }
    });

    assert_eq!(panel.accounts.password_checks.load(Ordering::Relaxed), 5);
}

#[test]
fn every_refused_sign_in_takes_the_same_time() {
    let duration = Duration::from_millis(150);
    let panel = Panel::with(FakeAccounts::default(), duration);

    for (username, password) in [("alice", "wrong"), ("bob", "correct"), ("nobody", "x")] {
        let started = Instant::now();
        panel.sign_in(username, password, HOME).unwrap_err();
        assert!(
            started.elapsed() >= duration,
            "{username} was refused early"
        );
    }
}

#[test]
fn a_password_typed_as_the_username_is_not_stored() {
    let panel = Panel::new();
    panel.sign_in("my-password", "typo", HOME).unwrap_err();

    for file in std::fs::read_dir(panel.folder.path()).unwrap() {
        let contents = std::fs::read(file.unwrap().path()).unwrap();
        assert!(!contents.windows(11).any(|window| window == b"my-password"));
    }
}

#[test]
fn nothing_but_signing_in_works_without_a_session() {
    let panel = Panel::new();
    let requests = || {
        [
            Request::SignOut,
            Request::CurrentSession,
            Request::ListSessions,
            Request::EndSession { id: 1 },
            Request::GetSettings,
            Request::ChangeSettings(SettingsChange::default()),
            Request::ListAudit { before: None },
        ]
    };

    for request in requests() {
        let result = panel.service.handle(RequestEnvelope {
            session: None,
            client_address: HOME.parse().unwrap(),
            is_background: false,
            request,
        });
        assert_eq!(result.unwrap_err(), AgentError::SessionRequired);
    }
    for request in requests() {
        let result = panel.send(&SessionToken::new("forged".to_owned()), request);
        assert_eq!(result.unwrap_err(), AgentError::SessionRequired);
    }
}

#[test]
fn a_session_ends_after_twelve_hours_without_use() {
    let panel = Panel::new();
    let token = panel.sign_in("alice", "correct", HOME).unwrap();

    panel.wait(11 * HOUR);
    assert!(panel.send(&token, Request::CurrentSession).is_ok());
    panel.wait(11 * HOUR);
    assert!(panel.send(&token, Request::CurrentSession).is_ok());

    panel.wait(12 * HOUR);
    let error = panel.send(&token, Request::CurrentSession).unwrap_err();
    assert_eq!(error, AgentError::SessionRequired);
}

#[test]
fn background_requests_do_not_keep_a_session_alive() {
    let panel = Panel::new();
    let token = panel.sign_in("alice", "correct", HOME).unwrap();
    let refresh = || {
        panel.service.handle(RequestEnvelope {
            session: Some(token.clone()),
            client_address: HOME.parse().unwrap(),
            is_background: true,
            request: Request::CurrentSession,
        })
    };

    panel.wait(11 * HOUR);
    assert!(refresh().is_ok());
    panel.wait(HOUR);
    assert_eq!(refresh().unwrap_err(), AgentError::SessionRequired);
}

#[test]
fn a_shorter_idle_period_applies_to_existing_sessions() {
    let panel = Panel::new();
    let old = panel.sign_in("alice", "correct", HOME).unwrap();
    panel.wait(2 * HOUR);
    let token = panel.sign_in("alice", "correct", HOME).unwrap();

    let change = SettingsChange {
        session_idle_hours: Some(1),
        theme: None,
    };
    panel.send(&token, Request::ChangeSettings(change)).unwrap();

    assert!(panel.send(&token, Request::CurrentSession).is_ok());
    assert!(panel.send(&old, Request::CurrentSession).is_err());
}

#[test]
fn a_user_removed_from_the_sudo_group_loses_access_at_once() {
    let panel = Panel::new();
    let token = panel.sign_in("alice", "correct", HOME).unwrap();

    panel
        .accounts
        .alice_lost_admin
        .store(true, Ordering::Relaxed);

    let error = panel.send(&token, Request::CurrentSession).unwrap_err();
    assert_eq!(error, AgentError::SessionRequired);
}

#[test]
fn any_session_can_be_listed_and_ended() {
    let panel = Panel::new();
    let phone = panel.sign_in("alice", "correct", ELSEWHERE).unwrap();
    let desktop = panel.sign_in("alice", "correct", HOME).unwrap();

    let sessions = panel.sessions(&desktop);
    assert_eq!(sessions.len(), 2);
    assert!(sessions[0].is_current);
    assert_eq!(sessions[1].client_address, ELSEWHERE);

    let end_phone = || Request::EndSession { id: sessions[1].id };
    panel.send(&desktop, end_phone()).unwrap();
    assert!(panel.send(&phone, Request::CurrentSession).is_err());
    assert!(matches!(
        panel.send(&desktop, end_phone()),
        Err(AgentError::NotFound(_))
    ));
}

#[test]
fn signing_out_ends_the_session() {
    let panel = Panel::new();
    let token = panel.sign_in("alice", "correct", HOME).unwrap();

    panel.send(&token, Request::SignOut).unwrap();

    assert!(panel.send(&token, Request::CurrentSession).is_err());
}

#[test]
fn settings_are_checked_saved_and_recorded() {
    let panel = Panel::new();
    let token = panel.sign_in("alice", "correct", HOME).unwrap();
    let change = |hours| {
        Request::ChangeSettings(SettingsChange {
            session_idle_hours: Some(hours),
            theme: Some(Theme::Light),
        })
    };

    for hours in [0, 721] {
        let error = panel.send(&token, change(hours)).unwrap_err();
        assert!(matches!(error, AgentError::InvalidInput(_)));
    }
    panel.send(&token, change(24)).unwrap();
    panel.send(&token, change(24)).unwrap();

    let Response::Settings(settings) = panel.send(&token, Request::GetSettings).unwrap() else {
        panic!("expected settings");
    };
    assert_eq!(settings.session_idle_hours, 24);
    assert_eq!(settings.theme, Theme::Light);
    let entries = panel.audit(&token, None).entries;
    let changes: Vec<_> = entries
        .iter()
        .filter(|entry| entry.action == AuditAction::ChangeSetting)
        .map(|entry| (entry.target.as_str(), entry.detail.as_str()))
        .collect();
    assert_eq!(
        changes,
        [
            ("theme", "dark to light"),
            ("session_idle_hours", "12 to 24")
        ]
    );
}

#[test]
fn the_audit_log_names_known_users_only() {
    let panel = Panel::new();
    panel.sign_in("my-password", "typo", HOME).unwrap_err();
    panel.sign_in("bob", "correct", HOME).unwrap_err();
    let token = panel.sign_in("alice", "correct", HOME).unwrap();

    let page = panel.audit(&token, None);

    assert_eq!(page.failures_last_day, 2);
    assert_eq!(page.entries[0].result, AuditResult::Succeeded);
    assert_eq!(page.entries[1].username.as_deref(), Some("bob"));
    assert_eq!(page.entries[1].detail, "Not a member of the sudo group");
    assert_eq!(page.entries[2].username, None);
    assert_eq!(page.entries[2].detail, "Unknown user");
}

#[test]
fn the_audit_log_is_read_in_pages() {
    let panel = Panel::new();
    for _ in 0..30 {
        let token = panel.sign_in("alice", "correct", HOME).unwrap();
        panel.send(&token, Request::SignOut).unwrap();
    }
    let token = panel.sign_in("alice", "correct", HOME).unwrap();

    let first = panel.audit(&token, None);
    let second = panel.audit(&token, first.entries.last().map(|entry| entry.id));

    assert_eq!((first.entries.len(), first.has_more), (50, true));
    assert_eq!((second.entries.len(), second.has_more), (11, false));
}

#[test]
fn only_a_hash_of_the_token_is_stored_in_a_private_file() {
    let panel = Panel::new();
    let token = panel.sign_in("alice", "correct", HOME).unwrap();

    for file in std::fs::read_dir(panel.folder.path()).unwrap() {
        let path = file.unwrap().path();
        let contents = std::fs::read(&path).unwrap();
        let has_token = contents
            .windows(token.expose().len())
            .any(|window| window == token.expose().as_bytes());
        let mode = path.metadata().unwrap().permissions().mode();

        assert!(!has_token, "{path:?} holds the token");
        assert_eq!(mode & 0o777, 0o600, "{path:?} is readable by others");
    }
}

#[test]
fn addresses_of_one_ipv6_network_share_their_limit() {
    let panel = Panel::new();
    for host in 1..=5 {
        let from = format!("2001:db8:0:1::{host}");
        let refused = panel.sign_in(&format!("user{host}"), "wrong", &from);
        assert!(matches!(refused, Err(AgentError::SignInFailed)));
    }

    assert!(matches!(
        panel.sign_in("alice", "correct", "2001:db8:0:1::ffff"),
        Err(AgentError::TooManyAttempts { .. })
    ));
    assert!(panel.sign_in("alice", "correct", "2001:db8:0:2::1").is_ok());
}

#[test]
fn sign_ins_cannot_use_up_the_agent() {
    let accounts = FakeAccounts {
        check_duration: Duration::from_millis(500),
        ..FakeAccounts::default()
    };
    let panel = Panel::with(accounts, Duration::ZERO);

    let refused = std::thread::scope(|scope| {
        let attempts: Vec<_> = (0..60)
            .map(|host| {
                let panel = &panel;
                scope.spawn(move || {
                    let from = format!("192.0.2.{host}");
                    panel.sign_in(&format!("user{host}"), "wrong", &from)
                })
            })
            .collect();
        attempts
            .into_iter()
            .map(|attempt| attempt.join().unwrap())
            .filter(|result| matches!(result, Err(AgentError::TooManyAttempts { .. })))
            .count()
    });

    assert!(refused >= 28, "{refused}");
    assert!(panel.sign_in("alice", "correct", HOME).is_ok());
}
