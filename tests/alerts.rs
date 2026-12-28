#![allow(clippy::unwrap_used)]

#[path = "support/fake_servers.rs"]
mod fake_servers;

use std::{
    net::IpAddr,
    path::Path,
    sync::Arc,
    time::{Duration, Instant},
};

use fake_servers::{FakeDiscord, FakeMail, MailMode};
use homepanel_agent::{
    accounts::{Accounts, PasswordCheck},
    areas::{Areas, Dependencies, alerts::Endpoints},
    audit::Actor,
    database::Database,
    problems::ProblemBoard,
    service::{Service, unix_time},
    sessions::Session,
    thresholds,
};
use homepanel_protocol::{
    AgentError, Password, Problem, ProblemKind, RequestEnvelope, SecretText, Severity,
    areas::{
        AreaRequest, AreaResponse,
        alerts::{
            Alert, AlertEvent, Channel, DeliveryStatus, DiscordAppChange, EmailChange,
            EmailSettings, MailSecurity, Request, Response, Rules, RulesChange, Setup, Thresholds,
        },
    },
};
use rusqlite::Connection;
use tempfile::TempDir;
use tokio::{task, time};

const WEBHOOK: &str = "https://discord.com/api/webhooks/123/secret-Token_1";
const TOKEN: &str = "secret-Token_1";
const PASSWORD: &str = "mail-pass-phrase";

struct OneAdmin;

impl Accounts for OneAdmin {
    fn exists(&self, _: &str) -> bool {
        true
    }

    fn check_password(&self, _: &str, _: &Password, _: IpAddr) -> PasswordCheck {
        PasswordCheck::Accepted
    }

    fn is_admin(&self, _: &str) -> bool {
        true
    }
}

/// One run of the agent. Another one in the same folder is the agent after a restart.
struct Panel {
    service: Arc<Service>,
    problems: Arc<ProblemBoard>,
}

impl Panel {
    fn start(folder: &Path, endpoints: Endpoints) -> Self {
        let database = Arc::new(Database::open(&folder.join("test.db")).unwrap());
        let mut dependencies = Dependencies::new(Arc::clone(&database), folder);
        dependencies.alert_endpoints = endpoints;
        let problems = Arc::clone(&dependencies.problems);
        let areas = Areas::new(dependencies);
        areas.alerts().start();

        Self {
            service: Arc::new(Service::new(database, Box::new(OneAdmin), areas)),
            problems,
        }
    }

    fn with_discord(folder: &Path, discord: &FakeDiscord) -> Self {
        Self::start(folder, endpoints(discord, None))
    }

    async fn ask(&self, request: Request) -> Result<Response, AgentError> {
        let service = Arc::clone(&self.service);
        let response = task::spawn_blocking(move || {
            let actor = Actor {
                username: Some("alice".to_owned()),
                client_address: "192.0.2.1".to_owned(),
            };
            let session = Session {
                id: 1,
                username: "alice".to_owned(),
            };
            service
                .areas()
                .handle(&actor, &session, AreaRequest::Alerts(request))
        })
        .await
        .unwrap()?;
        let AreaResponse::Alerts(response) = response else {
            panic!("expected an answer about alerts, got {response:?}");
        };

        Ok(response)
    }

    async fn setup(&self) -> Setup {
        let Response::Setup(setup) = self.ask(Request::Setup).await.unwrap() else {
            panic!("expected the setup");
        };

        *setup
    }

    async fn set_webhook(&self) {
        self.ask(Request::SaveDiscord {
            webhook: SecretText::new(WEBHOOK.to_owned()),
        })
        .await
        .unwrap();
    }

    async fn test(&self, channel: Channel) -> Option<String> {
        let Response::Tested(error) = self.ask(Request::Test(channel)).await.unwrap() else {
            panic!("expected a test result");
        };

        error
    }

    async fn history(&self) -> Vec<Alert> {
        let request = Request::History { before: None };
        let Response::History(page) = self.ask(request).await.unwrap() else {
            panic!("expected the history");
        };

        page.alerts
    }

    async fn history_when(&self, is_ready: impl Fn(&[Alert]) -> bool) -> Vec<Alert> {
        let started = Instant::now();
        loop {
            let alerts = self.history().await;
            if is_ready(&alerts) {
                return alerts;
            }
            assert!(started.elapsed() < Duration::from_secs(10), "{alerts:?}");
            time::sleep(Duration::from_millis(20)).await;
        }
    }

    async fn sign_in(&self, address: &str) {
        let service = Arc::clone(&self.service);
        let envelope = RequestEnvelope {
            session: None,
            client_address: address.parse().unwrap(),
            is_background: false,
            request: homepanel_protocol::Request::SignIn {
                username: "alice".to_owned(),
                password: Password::new("any".to_owned()),
            },
        };
        task::spawn_blocking(move || service.handle(envelope))
            .await
            .unwrap()
            .unwrap();
    }

    fn own_problems(&self) -> Vec<Problem> {
        self.problems.by_area().remove("alerts").unwrap_or_default()
    }
}

fn endpoints(discord: &FakeDiscord, mail: Option<&FakeMail>) -> Endpoints {
    Endpoints {
        discord: discord.address.clone(),
        trusted_certificate: mail.map(|mail| mail.certificate.clone()),
    }
}

fn failed_unit(name: &str) -> Problem {
    Problem {
        kind: ProblemKind::FailedUnit,
        subject: name.to_owned(),
        severity: Severity::Failed,
        title: format!("{name} failed"),
        detail: "Exit code 1".to_owned(),
    }
}

fn mail_change(mail: &FakeMail, security: MailSecurity, password: Option<&str>) -> EmailChange {
    EmailChange {
        settings: EmailSettings {
            host: "localhost".to_owned(),
            port: mail.port,
            security,
            username: "panel".to_owned(),
            sender: "panel@example.com".to_owned(),
            recipients: vec!["one@example.com".to_owned(), "two@example.com".to_owned()],
        },
        password: password.map(|password| Password::new(password.to_owned())),
    }
}

fn is_sent(alert: &Alert) -> bool {
    !alert.deliveries.is_empty()
        && alert
            .deliveries
            .iter()
            .all(|delivery| delivery.status == DeliveryStatus::Sent)
}

fn all_sent(count: usize) -> impl Fn(&[Alert]) -> bool {
    move |alerts| alerts.len() == count && alerts.iter().all(is_sent)
}

fn edit_database(folder: &Path, sql: &str) {
    let connection = Connection::open(folder.join("test.db")).unwrap();
    connection.busy_timeout(Duration::from_secs(5)).unwrap();
    connection.execute_batch(sql).unwrap();
}

/// The database for a panel that starts again. It is a copy, because the background work
/// of the old panel goes on in this process and would send the same messages.
fn copy_database(folder: &Path, changes: &str) -> TempDir {
    let copy = TempDir::new().unwrap();
    let connection = Connection::open(folder.join("test.db")).unwrap();
    connection.busy_timeout(Duration::from_secs(5)).unwrap();
    connection
        .execute(
            "VACUUM INTO ?1",
            [copy.path().join("test.db").to_str().unwrap()],
        )
        .unwrap();
    edit_database(copy.path(), changes);

    copy
}

/// Long enough for work that should not happen to happen anyway.
async fn settle() {
    time::sleep(Duration::from_millis(300)).await;
}

#[tokio::test]
async fn a_problem_is_told_once_when_it_starts_and_once_when_it_ends() {
    let folder = TempDir::new().unwrap();
    let discord = FakeDiscord::start();
    let panel = Panel::with_discord(folder.path(), &discord);
    panel.set_webhook().await;

    panel
        .problems
        .publish("services", vec![failed_unit("example.service")]);
    panel.history_when(all_sent(1)).await;
    let mut changed = failed_unit("example.service");
    changed.title = "example.service failed again".to_owned();
    changed.severity = Severity::Warning;
    panel.problems.publish("services", vec![changed]);
    settle().await;
    panel.problems.publish("services", vec![]);
    panel.history_when(all_sent(2)).await;

    assert_eq!(
        discord.headlines(),
        [
            "Problem: example.service failed",
            "Ended: example.service failed"
        ]
    );
}

#[tokio::test]
async fn storage_that_is_not_mounted_follows_the_disk_health_rule() {
    let folder = TempDir::new().unwrap();
    let discord = FakeDiscord::start();
    let panel = Panel::with_discord(folder.path(), &discord);
    panel.set_webhook().await;

    let mut problem = failed_unit("/mnt/pool");
    problem.kind = ProblemKind::StorageMissing;
    panel.problems.publish("storage", vec![problem]);
    panel.history_when(all_sent(1)).await;

    assert_eq!(discord.headlines(), ["Problem: /mnt/pool failed"]);
}

#[tokio::test]
async fn a_restart_neither_repeats_nor_ends_a_problem_before_its_area_reports() {
    let folder = TempDir::new().unwrap();
    let discord = FakeDiscord::start();
    let before = Panel::with_discord(folder.path(), &discord);
    before.set_webhook().await;
    before.problems.publish(
        "services",
        vec![failed_unit("a.service"), failed_unit("b.service")],
    );
    before.history_when(all_sent(2)).await;
    drop(before);

    let after = Panel::with_discord(folder.path(), &discord);
    after.problems.publish("storage", vec![]);
    settle().await;
    assert_eq!(discord.requests().len(), 2);

    after
        .problems
        .publish("services", vec![failed_unit("a.service")]);
    let alerts = after.history_when(all_sent(3)).await;
    assert_eq!(alerts[0].event, AlertEvent::Ended);
    assert_eq!(alerts[0].title, "b.service failed");
}

#[tokio::test]
async fn a_failed_delivery_is_kept_retried_in_order_and_hides_the_webhook() {
    let folder = TempDir::new().unwrap();
    let discord = FakeDiscord::start();
    let error = format!(r#"{{"message": "Unknown Webhook {TOKEN}", "code": 10015}}"#);
    discord.answer_with(404, &error);
    let panel = Panel::with_discord(folder.path(), &discord);
    panel.set_webhook().await;
    panel
        .problems
        .publish("services", vec![failed_unit("a.service")]);

    let failed_once = |alerts: &[Alert]| {
        alerts
            .first()
            .is_some_and(|alert| alert.deliveries[0].attempts == 1)
    };
    let alerts = panel.history_when(failed_once).await;
    let delivery = &alerts[0].deliveries[0];
    assert_eq!(delivery.status, DeliveryStatus::Waiting);
    assert_eq!(
        delivery.error.as_deref(),
        Some("Discord answered with status 404: Unknown Webhook (hidden)")
    );
    let wait = delivery.next_attempt_at.unwrap() - unix_time();
    assert!((25..=30).contains(&wait), "{wait}");

    let own = panel.own_problems();
    assert_eq!(own.len(), 1);
    assert_eq!(own[0].kind, ProblemKind::AlertDelivery);
    assert!(!own[0].detail.contains(TOKEN));

    panel.problems.publish("services", vec![]);
    panel.history_when(|alerts| alerts.len() == 2).await;
    settle().await;
    assert_eq!(discord.requests().len(), 1, "the later message has to wait");
    drop(panel);

    // The wait grows with every failure, also across a restart.
    let folder = copy_database(
        folder.path(),
        "UPDATE alert_deliveries SET next_attempt_at = 0",
    );
    let panel = Panel::with_discord(folder.path(), &discord);
    let failed_twice = |alerts: &[Alert]| alerts[1].deliveries[0].attempts == 2;
    let alerts = panel.history_when(failed_twice).await;
    let wait = alerts[1].deliveries[0].next_attempt_at.unwrap() - unix_time();
    assert!((55..=60).contains(&wait), "{wait}");
    assert_eq!(panel.own_problems().len(), 1);
    drop(panel);

    discord.answer_with(200, "{}");
    let folder = copy_database(
        folder.path(),
        "UPDATE alert_deliveries SET next_attempt_at = 0",
    );
    let panel = Panel::with_discord(folder.path(), &discord);
    panel.history_when(all_sent(2)).await;
    assert_eq!(
        discord.headlines()[2..],
        ["Problem: a.service failed", "Ended: a.service failed"]
    );
    settle().await;
    assert_eq!(panel.own_problems(), []);
    assert_eq!(
        panel.history().await.len(),
        2,
        "no alert about the deliveries"
    );
}

#[tokio::test]
async fn a_message_is_given_up_after_a_day() {
    let folder = TempDir::new().unwrap();
    let discord = FakeDiscord::start();
    discord.answer_with(500, "not json");
    let panel = Panel::with_discord(folder.path(), &discord);
    panel.set_webhook().await;
    panel
        .problems
        .publish("services", vec![failed_unit("a.service")]);
    panel
        .history_when(|alerts| alerts.first().is_some_and(|a| a.deliveries[0].attempts > 0))
        .await;
    drop(panel);
    let folder = copy_database(
        folder.path(),
        "UPDATE alerts SET at = at - 86400; UPDATE alert_deliveries SET next_attempt_at = 0",
    );

    let panel = Panel::with_discord(folder.path(), &discord);
    let alerts = panel
        .history_when(|alerts| alerts[0].deliveries[0].status == DeliveryStatus::Failed)
        .await;

    assert_eq!(alerts[0].deliveries[0].next_attempt_at, None);
    assert_eq!(panel.own_problems().len(), 1);
}

#[tokio::test]
async fn a_request_to_slow_down_is_followed_and_is_not_a_failure() {
    let folder = TempDir::new().unwrap();
    let discord = FakeDiscord::start();
    discord.answer_with(429, r#"{"message": "Slow down", "retry_after": 1.2}"#);
    let panel = Panel::with_discord(folder.path(), &discord);
    panel.set_webhook().await;
    panel
        .problems
        .publish("services", vec![failed_unit("a.service")]);
    panel
        .history_when(|alerts| {
            alerts
                .first()
                .is_some_and(|a| a.deliveries[0].error.is_some())
        })
        .await;
    assert_eq!(panel.own_problems(), []);

    discord.answer_with(200, "{}");
    panel.history_when(all_sent(1)).await;
}

#[tokio::test]
async fn system_text_can_neither_mention_nor_format_on_discord() {
    let folder = TempDir::new().unwrap();
    let discord = FakeDiscord::start();
    let panel = Panel::with_discord(folder.path(), &discord);
    panel.set_webhook().await;
    let mut problem = failed_unit("a.service");
    problem.title = "@everyone [x](https://example.com)\n# big".to_owned();
    problem.detail = "*".repeat(10_000);
    panel.problems.publish("services", vec![problem]);
    panel.history_when(all_sent(1)).await;

    let request = &discord.requests()[0];
    assert_eq!(
        request.path,
        format!("/api/webhooks/123/{TOKEN}?wait=true&with_components=true")
    );
    assert_eq!(
        request.body["allowed_mentions"]["parse"],
        serde_json::json!([])
    );
    assert_eq!(request.body["flags"], 1 << 15);
    assert!(request.body["content"].is_null());
    let container = &request.body["components"][0];
    assert_eq!(container["type"], 17);
    let texts: Vec<_> = container["components"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|part| part["content"].as_str())
        .collect();
    assert!(texts[0].contains(r"\@everyone \[x\]\(https\://example.com\) \# big"));
    let length: usize = texts.iter().map(|text| text.chars().count()).sum();
    assert!(length <= 4000);
}

const APP_SECRET: &str = "app-secret-value";
const BOT_TOKEN: &str = "bot-token.value";

fn app_change(application_id: &str, secrets: Option<(&str, &str)>) -> Request {
    let secret = |text: &str| SecretText::new(text.to_owned());
    Request::SaveDiscordApp(DiscordAppChange {
        application_id: application_id.to_owned(),
        client_secret: secrets.map(|(client_secret, _)| secret(client_secret)),
        bot_token: secrets.map(|(_, bot_token)| secret(bot_token)),
    })
}

fn finish(state: &str) -> Request {
    Request::FinishDiscordSignIn {
        code: SecretText::new("one-time-code".to_owned()),
        state: state.to_owned(),
    }
}

async fn begin_sign_in(panel: &Panel) -> String {
    let request = Request::BeginDiscordSignIn {
        return_address: "https://panel.example.com/alerts/discord".to_owned(),
    };
    let Response::SignInAddress(address) = panel.ask(request).await.unwrap() else {
        panic!("expected an address");
    };

    address
}

fn state_of(address: &str) -> &str {
    let (_, rest) = address.split_once("&state=").unwrap();

    rest.split('&').next().unwrap()
}

#[tokio::test]
async fn signing_in_with_discord_sends_alerts_as_direct_messages() {
    let folder = TempDir::new().unwrap();
    let discord = FakeDiscord::start();
    let panel = Panel::with_discord(folder.path(), &discord);
    panel
        .ask(app_change("123456", Some((APP_SECRET, BOT_TOKEN))))
        .await
        .unwrap();
    settle().await;
    assert_eq!(panel.own_problems()[0].kind, ProblemKind::NoAlertChannel);

    let address = begin_sign_in(&panel).await;
    assert!(address.contains("client_id=123456&scope=identify%20applications.commands"));
    assert!(address.contains("integration_type=1"));
    assert!(address.ends_with("redirect_uri=https%3A%2F%2Fpanel.example.com%2Falerts%2Fdiscord"));
    panel.ask(finish(state_of(&address))).await.unwrap();

    let app = panel.setup().await.discord_app.unwrap();
    assert_eq!(app.recipient.as_deref(), Some("alice.example"));
    let requests = discord.requests();
    let form = requests[0].body.as_str().unwrap();
    assert!(form.contains("code=one-time-code") && form.contains("client_secret=app-secret-value"));
    assert_eq!(requests[1].authorization, "Bearer user-access");
    assert_eq!(requests[2].authorization, format!("Bot {BOT_TOKEN}"));
    assert_eq!(requests[2].body["recipient_id"], "42");

    panel
        .problems
        .publish("services", vec![failed_unit("a.service")]);
    panel.history_when(all_sent(1)).await;
    let message = &discord.requests()[3];
    assert_eq!(message.path, "/api/v10/channels/77/messages");
    assert_eq!(message.authorization, format!("Bot {BOT_TOKEN}"));
    assert_eq!(message.body["flags"], 1 << 15);
}

#[tokio::test]
async fn a_discord_sign_in_works_once_and_only_with_its_own_state() {
    let folder = TempDir::new().unwrap();
    let discord = FakeDiscord::start();
    let panel = Panel::with_discord(folder.path(), &discord);
    panel
        .ask(app_change("123456", Some((APP_SECRET, BOT_TOKEN))))
        .await
        .unwrap();

    assert!(panel.ask(finish("")).await.is_err());
    let address = begin_sign_in(&panel).await;
    assert!(panel.ask(finish("other")).await.is_err());
    assert_eq!(discord.requests().len(), 0);
    assert!(panel.ask(finish(state_of(&address))).await.is_ok());
    assert!(panel.ask(finish(state_of(&address))).await.is_err());
}

#[tokio::test]
async fn app_secrets_are_kept_for_the_same_app_and_never_shown() {
    let folder = TempDir::new().unwrap();
    let discord = FakeDiscord::start();
    let panel = Panel::with_discord(folder.path(), &discord);
    assert!(panel.ask(app_change("123456", None)).await.is_err());
    assert!(
        panel
            .ask(app_change("not a number", Some((APP_SECRET, BOT_TOKEN))))
            .await
            .is_err()
    );
    assert!(
        panel
            .ask(app_change("123456", Some((APP_SECRET, "a\r\nX: y"))))
            .await
            .is_err()
    );
    panel
        .ask(app_change("123456", Some((APP_SECRET, BOT_TOKEN))))
        .await
        .unwrap();
    assert!(panel.ask(app_change("123456", None)).await.is_ok());
    assert!(panel.ask(app_change("654321", None)).await.is_err());

    let refusal = format!(
        r#"{{"error": "invalid_client", "error_description": "Bad {APP_SECRET} {BOT_TOKEN}"}}"#
    );
    discord.answer_with(401, &refusal);
    let address = begin_sign_in(&panel).await;
    let error = panel.ask(finish(state_of(&address))).await.unwrap_err();
    let AgentError::ToolFailed { detail, .. } = error else {
        panic!("expected the error of Discord, got {error:?}");
    };
    assert_eq!(
        detail,
        "Discord answered with status 401: Bad (hidden) (hidden)"
    );
    let seen = serde_json::to_string(&panel.setup().await).unwrap();
    assert!(!seen.contains(APP_SECRET) && !seen.contains(BOT_TOKEN));
}

#[tokio::test]
async fn only_discord_webhook_addresses_are_accepted() {
    let folder = TempDir::new().unwrap();
    let discord = FakeDiscord::start();
    let panel = Panel::with_discord(folder.path(), &discord);

    for address in [
        "",
        "http://discord.com/api/webhooks/1/a",
        "https://example.com/api/webhooks/1/a",
        "https://discord.com.example.com/api/webhooks/1/a",
        "https://discord.com@example.com/api/webhooks/1/a",
        "https://discord.com:8443/api/webhooks/1/a",
        "https://discord.com/api/webhooks/1/../../x",
        "https://discord.com/api/webhooks/1/a?b=c",
        "https://discord.com/api/webhooks/x/a",
        "https://discord.com/api/webhooks/1",
    ] {
        let webhook = SecretText::new(address.to_owned());
        let error = panel.ask(Request::SaveDiscord { webhook }).await;
        assert!(
            matches!(error, Err(AgentError::InvalidInput(_))),
            "{address}"
        );
    }
    for address in [
        WEBHOOK,
        "https://discordapp.com/api/v10/webhooks/1/a/",
        " https://canary.discord.com/api/webhooks/1/a ",
    ] {
        let webhook = SecretText::new(address.to_owned());
        assert!(panel.ask(Request::SaveDiscord { webhook }).await.is_ok());
    }
}

#[tokio::test]
async fn mail_is_sent_encrypted_and_cannot_be_given_extra_headers() {
    for (mode, security) in [
        (MailMode::Starttls, MailSecurity::Starttls),
        (MailMode::Tls, MailSecurity::Tls),
    ] {
        let folder = TempDir::new().unwrap();
        let mail = FakeMail::start(mode);
        let endpoints = endpoints(&FakeDiscord::start(), Some(&mail));
        let panel = Panel::start(folder.path(), endpoints);
        let change = mail_change(&mail, security, Some(PASSWORD));
        panel.ask(Request::SaveEmail(change)).await.unwrap();

        let mut problem = failed_unit("a.service");
        problem.title = "a.service\r\nBcc: evil@example.com\r\n\r\nfailed".to_owned();
        problem.detail = "First\n.\nMAIL FROM:<evil@example.com>".to_owned();
        panel.problems.publish("services", vec![problem]);
        panel.history_when(all_sent(1)).await;

        let lines = mail.lines();
        let has = |start: &str| lines.iter().any(|line| line.starts_with(start));
        assert!(has("Subject: Problem: a.service Bcc: evil@example.com"));
        assert!(!has("Bcc:"));
        assert!(has("Auto-Submitted: auto-generated"));
        assert!(has("RCPT TO:<two@example.com>"));
        assert_eq!(lines.iter().filter(|line| *line == ".").count(), 1);
        assert!(lines.contains(&"..".to_owned()));
    }
}

#[tokio::test]
async fn mail_needs_encryption_and_a_trusted_certificate() {
    let discord = FakeDiscord::start();
    for (mode, is_trusted) in [(MailMode::Plain, true), (MailMode::Starttls, false)] {
        let folder = TempDir::new().unwrap();
        let mail = FakeMail::start(mode);
        let endpoints = endpoints(&discord, is_trusted.then_some(&mail));
        let panel = Panel::start(folder.path(), endpoints);
        let change = mail_change(&mail, MailSecurity::Starttls, Some(PASSWORD));
        panel.ask(Request::SaveEmail(change)).await.unwrap();

        let error = panel.test(Channel::Email).await;

        assert!(error.is_some());
        assert!(!mail.lines().iter().any(|line| line.starts_with("AUTH")));
        assert!(!mail.lines().iter().any(|line| line.starts_with("MAIL")));
    }
}

#[tokio::test]
async fn a_test_shows_the_real_error_without_the_password() {
    let folder = TempDir::new().unwrap();
    let mail = FakeMail::start(MailMode::RepeatsSignIn);
    let endpoints = endpoints(&FakeDiscord::start(), Some(&mail));
    let panel = Panel::start(folder.path(), endpoints);
    let change = mail_change(&mail, MailSecurity::Starttls, Some(PASSWORD));
    panel.ask(Request::SaveEmail(change)).await.unwrap();

    let error = panel.test(Channel::Email).await.unwrap();

    let sign_in = mail
        .lines()
        .into_iter()
        .find_map(|line| line.strip_prefix("AUTH PLAIN ").map(str::to_owned))
        .unwrap();
    assert!(error.contains("535"), "{error}");
    assert!(error.contains("refused: AUTH PLAIN (hidden)"), "{error}");
    assert!(!error.contains(&sign_in));
    let failure = panel.setup().await.email.unwrap().failure;
    assert_eq!(failure, Some(error));
}

#[tokio::test]
async fn secrets_are_never_given_out_or_recorded() {
    let folder = TempDir::new().unwrap();
    let mail = FakeMail::start(MailMode::Starttls);
    let endpoints = endpoints(&FakeDiscord::start(), Some(&mail));
    let panel = Panel::start(folder.path(), endpoints);
    panel.set_webhook().await;
    let change = mail_change(&mail, MailSecurity::Starttls, Some(PASSWORD));
    assert!(!format!("{change:?}").contains(PASSWORD));
    panel.ask(Request::SaveEmail(change)).await.unwrap();

    let setup = panel.setup().await;
    assert!(setup.email.as_ref().unwrap().has_password);
    let seen = serde_json::to_string(&setup).unwrap();
    let audit: String = Connection::open(folder.path().join("test.db"))
        .unwrap()
        .query_row(
            "SELECT group_concat(target || detail) FROM audit",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert!(audit.contains("change the Discord webhook"));
    for text in [seen, audit] {
        assert!(!text.contains(TOKEN));
        assert!(!text.contains(PASSWORD));
    }
}

#[tokio::test]
async fn a_saved_password_is_not_used_for_another_server() {
    let folder = TempDir::new().unwrap();
    let mail = FakeMail::start(MailMode::Starttls);
    let endpoints = endpoints(&FakeDiscord::start(), Some(&mail));
    let panel = Panel::start(folder.path(), endpoints);
    let change = mail_change(&mail, MailSecurity::Starttls, Some(PASSWORD));
    panel.ask(Request::SaveEmail(change)).await.unwrap();

    let mut change = mail_change(&mail, MailSecurity::Starttls, None);
    change.settings.recipients = vec!["three@example.com".to_owned()];
    assert!(panel.ask(Request::SaveEmail(change)).await.is_ok());
    assert_eq!(panel.test(Channel::Email).await, None);

    let mut change = mail_change(&mail, MailSecurity::Starttls, None);
    change.settings.host = "other.example.com".to_owned();
    let error = panel.ask(Request::SaveEmail(change)).await;
    assert!(matches!(error, Err(AgentError::InvalidInput(_))));
    let email = panel.setup().await.email.unwrap();
    assert_eq!(email.settings.host, "localhost");
}

#[tokio::test]
async fn bad_mail_settings_are_refused() {
    let folder = TempDir::new().unwrap();
    let mail = FakeMail::start(MailMode::Starttls);
    let panel = Panel::with_discord(folder.path(), &FakeDiscord::start());
    let spoil: [fn(&mut EmailSettings); 6] = [
        |settings| settings.host = "mail example".to_owned(),
        |settings| settings.port = 0,
        |settings| settings.sender = "a@example.com\r\nBcc: b@example.com".to_owned(),
        |settings| settings.recipients = vec!["nobody".to_owned()],
        |settings| settings.recipients.clear(),
        |settings| settings.username = "a\r\nb".to_owned(),
    ];

    for spoil in spoil {
        let mut change = mail_change(&mail, MailSecurity::Starttls, Some(PASSWORD));
        spoil(&mut change.settings);
        let error = panel.ask(Request::SaveEmail(change)).await;
        assert!(matches!(error, Err(AgentError::InvalidInput(_))));
    }
}

#[tokio::test]
async fn a_sign_in_is_told_only_the_first_time_an_address_is_used() {
    let folder = TempDir::new().unwrap();
    let discord = FakeDiscord::start();
    let panel = Panel::with_discord(folder.path(), &discord);
    panel.set_webhook().await;

    panel.sign_in("192.0.2.7").await;
    panel.history_when(all_sent(1)).await;
    panel.sign_in("192.0.2.7").await;
    panel.sign_in("2001:db8:1:2::1").await;
    let alerts = panel.history_when(all_sent(2)).await;
    panel.sign_in("2001:db8:1:2:aaaa::9").await;
    settle().await;

    assert_eq!(panel.history().await.len(), 2);
    assert_eq!(alerts[1].event, AlertEvent::SignIn);
    assert_eq!(
        alerts[1].title,
        "alice signed in from a new address, 192.0.2.7"
    );
}

/// Makes every check of a sign-in fail, but not the sign-in itself.
const BREAK_SIGN_IN_CHECK: &str = "CREATE TRIGGER broken BEFORE INSERT ON alert_known_addresses
     BEGIN SELECT RAISE(ABORT, 'broken for a test'); END";

#[tokio::test]
async fn a_sign_in_is_told_after_the_database_works_again() {
    let folder = TempDir::new().unwrap();
    let discord = FakeDiscord::start();
    let panel = Panel::with_discord(folder.path(), &discord);
    panel.set_webhook().await;
    edit_database(folder.path(), BREAK_SIGN_IN_CHECK);

    panel.sign_in("192.0.2.7").await;
    panel.sign_in("192.0.2.8").await;
    settle().await;
    assert_eq!(panel.history().await, []);

    edit_database(folder.path(), "DROP TRIGGER broken");
    panel.problems.publish("storage", vec![]);
    let alerts = panel.history_when(all_sent(2)).await;
    assert!(alerts[1].title.ends_with("192.0.2.7"));
    assert!(alerts[0].title.ends_with("192.0.2.8"));
}

#[tokio::test]
async fn a_sign_in_just_before_a_restart_is_told_once_after_it() {
    let folder = TempDir::new().unwrap();
    let discord = FakeDiscord::start();
    let before = Panel::with_discord(folder.path(), &discord);
    before.set_webhook().await;
    edit_database(folder.path(), BREAK_SIGN_IN_CHECK);
    before.sign_in("192.0.2.7").await;

    let restarted = copy_database(folder.path(), "DROP TRIGGER broken");
    let after = Panel::with_discord(restarted.path(), &discord);
    let alerts = after.history_when(all_sent(1)).await;
    assert!(alerts[0].title.ends_with("192.0.2.7"));

    let restarted = copy_database(restarted.path(), "");
    let later = Panel::with_discord(restarted.path(), &discord);
    settle().await;
    assert_eq!(later.history().await.len(), 1);
}

#[tokio::test]
async fn addresses_from_before_the_update_are_known() {
    let folder = TempDir::new().unwrap();
    let discord = FakeDiscord::start();
    let path = folder.path().join("test.db");
    drop(Database::open(&path).unwrap());
    edit_database(
        folder.path(),
        "INSERT INTO audit (at, username, client_address, action, target, result, detail)
         VALUES (1, 'alice', '192.0.2.7', 'sign_in', '', 'succeeded', ''),
                (1, 'alice', '192.0.2.8', 'sign_in', '', 'failed', ''),
                (1, 'alice', '2001:db8::1', 'sign_in', '', 'succeeded', '')",
    );
    let panel = Panel::with_discord(folder.path(), &discord);
    panel.set_webhook().await;

    panel.sign_in("192.0.2.7").await;
    panel.sign_in("192.0.2.8").await;
    let alerts = panel.history_when(all_sent(1)).await;

    assert!(alerts[0].title.ends_with("192.0.2.8"));
}

#[tokio::test]
async fn a_rule_that_is_off_sends_nothing_and_turning_it_on_tells_what_is_open() {
    let folder = TempDir::new().unwrap();
    let discord = FakeDiscord::start();
    let panel = Panel::with_discord(folder.path(), &discord);
    panel.set_webhook().await;
    let save = |failed_units: bool| {
        Request::SaveRules(RulesChange {
            rules: Rules {
                failed_units,
                ..Rules::default()
            },
            thresholds: Thresholds::default(),
        })
    };
    panel.ask(save(false)).await.unwrap();

    panel.problems.publish(
        "services",
        vec![failed_unit("a.service"), failed_unit("b.service")],
    );
    settle().await;
    panel
        .problems
        .publish("services", vec![failed_unit("a.service")]);
    settle().await;
    assert_eq!(panel.history().await, []);

    panel.ask(save(true)).await.unwrap();
    panel.history_when(all_sent(1)).await;
    assert_eq!(discord.headlines(), ["Problem: a.service failed"]);
}

#[tokio::test]
async fn problems_wait_for_the_first_channel() {
    let folder = TempDir::new().unwrap();
    let discord = FakeDiscord::start();
    let panel = Panel::with_discord(folder.path(), &discord);
    panel
        .problems
        .publish("services", vec![failed_unit("a.service")]);
    settle().await;
    assert_eq!(panel.own_problems()[0].kind, ProblemKind::NoAlertChannel);

    panel.set_webhook().await;
    panel.history_when(all_sent(1)).await;
    assert_eq!(panel.own_problems(), []);

    panel
        .ask(Request::RemoveChannel(Channel::Discord))
        .await
        .unwrap();
    settle().await;
    assert_eq!(panel.own_problems()[0].kind, ProblemKind::NoAlertChannel);
    assert_eq!(panel.setup().await.discord, None);
}

#[tokio::test]
async fn limits_are_checked_and_reach_the_other_areas() {
    let folder = TempDir::new().unwrap();
    let panel = Panel::with_discord(folder.path(), &FakeDiscord::start());
    let save = |disk_used_percent: u8| {
        Request::SaveRules(RulesChange {
            rules: Rules::default(),
            thresholds: Thresholds {
                disk_used_percent,
                ..Thresholds::default()
            },
        })
    };

    assert!(panel.ask(save(100)).await.is_err());
    panel.ask(save(80)).await.unwrap();

    let connection = Connection::open(folder.path().join("test.db")).unwrap();
    assert_eq!(thresholds::load(&connection).unwrap().disk_used_percent, 80);
}

#[test]
fn limits_saved_before_ssds_had_their_own_are_kept() {
    let saved = r#"{"disk_used_percent":80,"disk_celsius":45,"processor_celsius":90}"#;

    let loaded: Thresholds = serde_json::from_str(saved).unwrap();

    assert_eq!(loaded.disk_celsius, 45);
    assert_eq!(loaded.ssd_celsius, 65);
}
