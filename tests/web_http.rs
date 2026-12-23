#![allow(clippy::unwrap_used)]

use std::{
    net::{IpAddr, SocketAddr},
    path::Path,
    sync::Arc,
    time::Duration,
};

use axum::{
    Router,
    body::{Body, to_bytes},
    extract::ConnectInfo,
    http::{HeaderMap, Request, StatusCode, header},
};
use homepanel_agent::{
    accounts::{Accounts, PasswordCheck},
    areas::{Areas, Dependencies},
    database::Database,
    service::Service,
    socket,
};
use homepanel_protocol::Password;
use homepanel_web::{AgentClient, Config, ConfigError, router};
use nix::unistd::Uid;
use serde_json::{Value, json};
use tempfile::TempDir;
use tower::ServiceExt;

const ORIGIN: &str = "https://panel.example.com";
const LOOPBACK: [u8; 4] = [127, 0, 0, 1];

struct OneAdmin;

impl Accounts for OneAdmin {
    fn exists(&self, username: &str) -> bool {
        username == "alice"
    }

    fn check_password(&self, _: &str, password: &Password, _: IpAddr) -> PasswordCheck {
        if password.expose() == "correct" {
            return PasswordCheck::Accepted;
        }

        PasswordCheck::WrongPassword
    }

    fn is_admin(&self, username: &str) -> bool {
        username == "alice"
    }
}

struct Panel {
    app: Router,
    _folder: TempDir,
}

struct Answer {
    status: StatusCode,
    headers: HeaderMap,
    body: Value,
}

impl Panel {
    fn start() -> Self {
        let folder = TempDir::new().unwrap();
        let socket_path = folder.path().join("agent.sock");
        let database = Arc::new(Database::open(&folder.path().join("test.db")).unwrap());
        let areas = Areas::new(Dependencies::new(Arc::clone(&database), folder.path()));
        let service = Service::new(Arc::clone(&database), Box::new(OneAdmin), areas)
            .with_failed_sign_in_duration(Duration::ZERO);
        let listener = socket::listen(&socket_path, Uid::current()).unwrap();
        tokio::spawn(socket::serve(listener, Arc::new(service), Uid::current()));

        Self {
            app: router(AgentClient::new(&socket_path), ORIGIN),
            _folder: folder,
        }
    }

    async fn send(&self, request: Request<Body>) -> Answer {
        self.send_from(LOOPBACK, request).await
    }

    async fn send_from(&self, peer: [u8; 4], mut request: Request<Body>) -> Answer {
        let peer = SocketAddr::from((peer, 5000));
        request.extensions_mut().insert(ConnectInfo(peer));
        let response = self.app.clone().oneshot(request).await.unwrap();
        let (parts, body) = response.into_parts();
        let bytes = to_bytes(body, usize::MAX).await.unwrap();

        Answer {
            status: parts.status,
            headers: parts.headers,
            body: serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        }
    }

    async fn sign_in(&self) -> String {
        let answer = self.send(sign_in_request("correct", Some(ORIGIN))).await;
        assert_eq!(answer.status, StatusCode::OK);

        cookie_of(&answer).split(';').next().unwrap().to_owned()
    }
}

fn cookie_of(answer: &Answer) -> &str {
    answer.headers[header::SET_COOKIE].to_str().unwrap()
}

fn sign_in_request(password: &str, origin: Option<&str>) -> Request<Body> {
    let body = json!({ "username": "alice", "password": password }).to_string();
    let mut request =
        Request::post("/api/sign-in").header(header::CONTENT_TYPE, "application/json");
    if let Some(origin) = origin {
        request = request.header(header::ORIGIN, origin);
    }

    request.body(Body::from(body)).unwrap()
}

fn get(path: &str, cookie: &str) -> Request<Body> {
    Request::get(path)
        .header(header::COOKIE, cookie)
        .body(Body::empty())
        .unwrap()
}

#[tokio::test]
async fn signing_in_sets_a_strict_cookie_that_opens_the_api() {
    let panel = Panel::start();

    let answer = panel.send(sign_in_request("correct", Some(ORIGIN))).await;

    assert_eq!(answer.body["username"], "alice");
    let cookie = cookie_of(&answer);
    for attribute in ["__Host-", "HttpOnly", "Secure", "SameSite=Strict", "Path=/"] {
        assert!(cookie.contains(attribute), "{cookie} lacks {attribute}");
    }
    let session = panel
        .send(get("/api/session", cookie.split(';').next().unwrap()))
        .await;
    assert_eq!(session.status, StatusCode::OK);
    assert_eq!(session.headers[header::CACHE_CONTROL], "no-store");
}

#[tokio::test]
async fn a_wrong_password_is_refused() {
    let panel = Panel::start();

    let answer = panel.send(sign_in_request("wrong", Some(ORIGIN))).await;

    assert_eq!(answer.status, StatusCode::UNAUTHORIZED);
    assert_eq!(answer.body["code"], "sign_in_failed");
    assert!(!answer.headers.contains_key(header::SET_COOKIE));
}

#[tokio::test]
async fn too_many_attempts_say_when_to_try_again() {
    let panel = Panel::start();
    for _ in 0..5 {
        panel.send(sign_in_request("wrong", Some(ORIGIN))).await;
    }

    let answer = panel.send(sign_in_request("correct", Some(ORIGIN))).await;

    assert_eq!(answer.status, StatusCode::TOO_MANY_REQUESTS);
    let wait: i64 = answer.headers[header::RETRY_AFTER]
        .to_str()
        .unwrap()
        .parse()
        .unwrap();
    assert!((570..=600).contains(&wait), "{wait}");
    assert_eq!(
        answer.body["message"],
        "Too many failed attempts. Try again in 10 minutes."
    );
}

#[tokio::test]
async fn changes_and_websockets_need_the_panels_own_origin() {
    let panel = Panel::start();
    let cookie = panel.sign_in().await;

    for origin in [
        None,
        Some("null"),
        Some("https://evil.example"),
        Some("http://panel.example.com"),
        Some("https://panel.example.com.evil.example"),
    ] {
        let sign_in = panel.send(sign_in_request("correct", origin)).await;
        assert_eq!(sign_in.status, StatusCode::FORBIDDEN, "{origin:?}");

        for (method, path, upgrade) in [
            ("PATCH", "/api/settings", None),
            ("DELETE", "/api/sessions/1", None),
            ("POST", "/api/sign-out", None),
            ("GET", "/api/session", Some("websocket")),
        ] {
            let mut request = Request::builder()
                .method(method)
                .uri(path)
                .header(header::COOKIE, &cookie);
            if let Some(origin) = origin {
                request = request.header(header::ORIGIN, origin);
            }
            if let Some(protocol) = upgrade {
                request = request.header(header::UPGRADE, protocol);
            }
            let answer = panel.send(request.body(Body::empty()).unwrap()).await;
            assert_eq!(answer.status, StatusCode::FORBIDDEN, "{method} {origin:?}");
        }
    }

    let session = panel.send(get("/api/session", &cookie)).await;
    assert_eq!(session.status, StatusCode::OK);
}

#[tokio::test]
async fn the_api_needs_a_session() {
    let panel = Panel::start();

    for path in [
        "/api/session",
        "/api/sessions",
        "/api/settings",
        "/api/audit",
    ] {
        let answer = panel.send(get(path, "__Host-homepanel=forged")).await;
        assert_eq!(answer.status, StatusCode::UNAUTHORIZED);
        assert_eq!(answer.body["code"], "session_required");
        assert!(cookie_of(&answer).contains("Max-Age=0"));
    }
}

#[tokio::test]
async fn a_request_without_the_cookie_does_not_sign_the_browser_out() {
    let panel = Panel::start();
    let request = Request::get("/api/session").body(Body::empty()).unwrap();

    let answer = panel.send(request).await;

    assert_eq!(answer.status, StatusCode::UNAUTHORIZED);
    assert!(!answer.headers.contains_key(header::SET_COOKIE));
}

#[tokio::test]
async fn the_proxy_header_counts_only_from_this_machine() {
    let panel = Panel::start();
    let sign_in = || {
        let mut request = sign_in_request("correct", Some(ORIGIN));
        request
            .headers_mut()
            .insert("x-real-ip", "198.51.100.7".parse().unwrap());
        request
    };

    panel.send_from([203, 0, 113, 9], sign_in()).await;
    panel.send_from(LOOPBACK, sign_in()).await;

    let cookie = panel.sign_in().await;
    let sessions = panel.send(get("/api/sessions", &cookie)).await.body;
    let mut addresses: Vec<_> = sessions
        .as_array()
        .unwrap()
        .iter()
        .map(|session| session["client_address"].as_str().unwrap())
        .collect();
    addresses.sort_unstable();
    assert_eq!(addresses, ["127.0.0.1", "198.51.100.7", "203.0.113.9"]);
}

#[tokio::test]
async fn a_change_with_an_unknown_setting_is_refused() {
    let panel = Panel::start();
    let cookie = panel.sign_in().await;
    let request = Request::patch("/api/settings")
        .header(header::COOKIE, cookie)
        .header(header::ORIGIN, ORIGIN)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(r#"{"shell":"/bin/sh"}"#))
        .unwrap();

    let answer = panel.send(request).await;

    assert_eq!(answer.status, StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn every_alert_channel_can_be_removed() {
    let panel = Panel::start();
    let cookie = panel.sign_in().await;

    for channel in ["discord", "discord_app", "email"] {
        let request = Request::delete(format!("/api/alerts/channels/{channel}"))
            .header(header::COOKIE, &cookie)
            .header(header::ORIGIN, ORIGIN)
            .body(Body::empty())
            .unwrap();
        let answer = panel.send(request).await;
        assert!(answer.status.is_success(), "{channel}: {}", answer.status);
    }
}

#[tokio::test]
async fn a_stopped_agent_is_reported() {
    let app = Panel {
        app: router(AgentClient::new(Path::new("/nonexistent.sock")), ORIGIN),
        _folder: TempDir::new().unwrap(),
    };

    let answer = app.send(get("/api/session", "")).await;

    assert_eq!(answer.status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(answer.body["code"], "agent_unavailable");
}

#[tokio::test]
async fn every_answer_carries_the_security_headers() {
    let panel = Panel::start();

    for path in ["/api/session", "/api/nothing", "/missing.js"] {
        let headers = panel.send(get(path, "")).await.headers;
        let policy = headers[header::CONTENT_SECURITY_POLICY].to_str().unwrap();
        assert!(policy.contains("frame-ancestors 'none'"));
        assert_eq!(headers[header::X_CONTENT_TYPE_OPTIONS], "nosniff");
    }
}

#[test]
fn the_service_starts_only_on_loopback_behind_https() {
    let config = Config::parse(
        "https://Panel.Example.com/",
        "127.0.0.1:9180",
        "/run/test.sock",
    )
    .unwrap();
    assert_eq!(config.origin, ORIGIN);

    for listen in ["0.0.0.0:9180", "192.0.2.1:9180", "9180"] {
        assert_eq!(
            Config::parse(ORIGIN, listen, "/run/test.sock").unwrap_err(),
            ConfigError::Listen
        );
    }
    for origin in [
        "http://panel.example.com",
        "panel.example.com",
        "https://a.b/c",
        "",
    ] {
        assert_eq!(
            Config::parse(origin, "127.0.0.1:9180", "/run/test.sock").unwrap_err(),
            ConfigError::Origin
        );
    }
}
