//! Local stand-ins for Discord and a mail server.

use std::{
    io::{BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    sync::{Arc, Mutex},
    thread,
};

use rustls::{
    ServerConfig, ServerConnection, StreamOwned,
    pki_types::{PrivateKeyDer, PrivatePkcs8KeyDer},
};
use serde_json::Value;

#[derive(Clone)]
pub struct DiscordRequest {
    pub path: String,
    pub authorization: String,
    pub body: Value,
}

pub struct FakeDiscord {
    pub address: String,
    requests: Arc<Mutex<Vec<DiscordRequest>>>,
    answer: Arc<Mutex<(u16, String)>>,
}

impl FakeDiscord {
    pub fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let requests = Arc::new(Mutex::new(Vec::new()));
        let answer = Arc::new(Mutex::new((200, "{}".to_owned())));

        let (received, answers) = (Arc::clone(&requests), Arc::clone(&answer));
        thread::spawn(move || {
            for stream in listener.incoming() {
                answer_request(stream.unwrap(), &received, &answers);
            }
        });

        Self {
            address,
            requests,
            answer,
        }
    }

    pub fn answer_with(&self, status: u16, body: &str) {
        *self.answer.lock().unwrap() = (status, body.to_owned());
    }

    pub fn requests(&self) -> Vec<DiscordRequest> {
        self.requests.lock().unwrap().clone()
    }

    /// The first text of every message, without the formatting.
    pub fn headlines(&self) -> Vec<String> {
        let first_line = |request: &DiscordRequest| {
            let text = &request.body["components"][0]["components"][0]["content"];
            text.as_str()
                .unwrap()
                .replace(['\\', '#'], "")
                .trim()
                .to_owned()
        };

        self.requests().iter().map(first_line).collect()
    }
}

fn answer_request(
    mut stream: TcpStream,
    requests: &Mutex<Vec<DiscordRequest>>,
    answer: &Mutex<(u16, String)>,
) {
    let mut reader = BufReader::new(stream.try_clone().unwrap());
    let mut first = String::new();
    if reader.read_line(&mut first).unwrap_or(0) == 0 {
        return;
    }
    let mut length = 0;
    let mut authorization = String::new();
    loop {
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        let original = line.trim().to_owned();
        let line = original.to_lowercase();
        if line.is_empty() {
            break;
        }
        if line.starts_with("authorization:") {
            authorization = original["authorization:".len()..].trim().to_owned();
        }
        if let Some(value) = line.strip_prefix("content-length:") {
            length = value.trim().parse().unwrap();
        }
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body).unwrap();

    let (status, mut text) = answer.lock().unwrap().clone();
    let path = first.split(' ').nth(1).unwrap().to_owned();
    if status == 200 {
        text = success_for(&path).to_owned();
    }
    // The sign-in sends a form and reading has no body, so those are kept as text.
    let body = serde_json::from_slice(&body)
        .unwrap_or_else(|_| Value::String(String::from_utf8(body).unwrap()));
    requests.lock().unwrap().push(DiscordRequest {
        path,
        authorization,
        body,
    });
    write!(
        stream,
        "HTTP/1.1 {status} Any\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{text}",
        text.len()
    )
    .unwrap();
}

fn success_for(path: &str) -> &'static str {
    match path {
        "/api/v10/oauth2/token" => r#"{"access_token": "user-access"}"#,
        "/api/v10/users/@me" => r#"{"id": "42", "username": "alice.example"}"#,
        "/api/v10/users/@me/channels" => r#"{"id": "77"}"#,
        _ => "{}",
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum MailMode {
    Starttls,
    Tls,
    /// Offers no encryption at all.
    Plain,
    /// Repeats the refused sign-in in its error.
    RepeatsSignIn,
}

pub struct FakeMail {
    pub port: u16,
    pub certificate: String,
    lines: Arc<Mutex<Vec<String>>>,
}

trait Connection: Read + Write {}
impl<T: Read + Write> Connection for T {}

impl FakeMail {
    pub fn start(mode: MailMode) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let key = rcgen::generate_simple_self_signed(["localhost".to_owned()]).unwrap();
        let private = PrivatePkcs8KeyDer::from(key.signing_key.serialize_der());
        let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
        let config = ServerConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(vec![key.cert.der().clone()], PrivateKeyDer::from(private))
            .unwrap();
        let config = Arc::new(config);
        let lines = Arc::new(Mutex::new(Vec::new()));

        let received = Arc::clone(&lines);
        thread::spawn(move || {
            for stream in listener.incoming() {
                let (config, received) = (Arc::clone(&config), Arc::clone(&received));
                // A client that refuses the certificate ends the conversation early.
                thread::spawn(move || converse(stream.unwrap(), mode, config, &received));
            }
        });

        Self {
            port,
            certificate: key.cert.pem(),
            lines,
        }
    }

    /// Everything clients sent, one entry per line.
    pub fn lines(&self) -> Vec<String> {
        self.lines.lock().unwrap().clone()
    }
}

fn converse(
    stream: TcpStream,
    mode: MailMode,
    config: Arc<ServerConfig>,
    lines: &Mutex<Vec<String>>,
) -> std::io::Result<()> {
    let encrypt = |stream: TcpStream| {
        StreamOwned::new(ServerConnection::new(Arc::clone(&config)).unwrap(), stream)
    };
    let mut connection: BufReader<Box<dyn Connection>> = match mode {
        MailMode::Tls => BufReader::new(Box::new(encrypt(stream.try_clone()?))),
        _ => BufReader::new(Box::new(stream.try_clone()?)),
    };
    let mut is_encrypted = mode == MailMode::Tls;
    let mut is_data = false;
    say(&mut connection, "220 ready")?;

    loop {
        let mut line = String::new();
        if connection.read_line(&mut line)? == 0 {
            return Ok(());
        }
        let line = line.trim_end().to_owned();
        lines.lock().unwrap().push(line.clone());
        if is_data {
            if line == "." {
                is_data = false;
                say(&mut connection, "250 stored")?;
            }
            continue;
        }

        let command = line.split(' ').next().unwrap_or_default().to_uppercase();
        match command.as_str() {
            "EHLO" if is_encrypted => say(&mut connection, "250-hi\r\n250 AUTH PLAIN")?,
            "EHLO" if mode == MailMode::Plain => say(&mut connection, "250 hi")?,
            "EHLO" => say(&mut connection, "250-hi\r\n250 STARTTLS")?,
            "STARTTLS" => {
                say(&mut connection, "220 go")?;
                connection = BufReader::new(Box::new(encrypt(stream.try_clone()?)));
                is_encrypted = true;
            }
            "AUTH" if mode == MailMode::RepeatsSignIn => {
                say(&mut connection, &format!("535 refused: {line}"))?;
            }
            "AUTH" => say(&mut connection, "235 welcome")?,
            "DATA" => {
                is_data = true;
                say(&mut connection, "354 go on")?;
            }
            "QUIT" => return say(&mut connection, "221 bye"),
            _ => say(&mut connection, "250 fine")?,
        }
    }
}

fn say(connection: &mut BufReader<Box<dyn Connection>>, answer: &str) -> std::io::Result<()> {
    let stream = connection.get_mut();
    stream.write_all(format!("{answer}\r\n").as_bytes())?;
    stream.flush()
}
