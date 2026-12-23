use std::{
    net::IpAddr,
    str::FromStr,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use base64::{Engine, engine::general_purpose::STANDARD};
use homepanel_protocol::{
    AgentError, Password,
    areas::alerts::{EmailChange, EmailSettings, MailSecurity},
};
use lettre::{
    Address, SmtpTransport, Transport,
    message::{
        Mailbox,
        header::{ContentType, HeaderName, HeaderValue},
    },
    transport::smtp::{
        authentication::Credentials,
        client::{Certificate, Tls, TlsParameters},
    },
};
use serde::{Deserialize, Serialize};

use super::{delivery::DeliveryError, text::Message};

const STEP_TIMEOUT: Duration = Duration::from_secs(20);
const MAX_RECIPIENTS: usize = 10;
const MAX_HOST_BYTES: usize = 253;
const MAX_SIGN_IN_BYTES: usize = 1024;
const SENDER_NAME: &str = "homepanel";

#[derive(Clone, Deserialize, Serialize)]
pub struct Email {
    pub settings: EmailSettings,
    pub password: Option<Password>,
}

impl Email {
    /// Checks the change and fills in the saved password where the user left it out.
    pub fn from_change(change: EmailChange, saved: Option<Self>) -> Result<Self, AgentError> {
        let EmailChange { settings, password } = change;
        validate(&settings).map_err(AgentError::InvalidInput)?;
        let mut password = password.filter(|password| !password.expose().is_empty());

        if settings.username.is_empty() {
            return Ok(Self {
                settings,
                password: None,
            });
        }
        if password.is_none() {
            password = saved_password(&settings, saved)?;
        }
        let is_valid = password.as_ref().is_some_and(|password| {
            password.expose().len() <= MAX_SIGN_IN_BYTES
                && !password.expose().contains(['\0', '\r', '\n'])
        });
        if !is_valid {
            return Err(AgentError::InvalidInput(
                "Enter the password of the mail account.".to_owned(),
            ));
        }

        Ok(Self { settings, password })
    }

    /// Mail servers sometimes repeat a command that they refuse, so this includes the
    /// forms in which the password is sent.
    pub fn secrets(&self) -> Vec<String> {
        let Some(password) = &self.password else {
            return Vec::new();
        };
        let password = password.expose();
        let sign_in = format!("\0{}\0{password}", self.settings.username);

        vec![
            STANDARD.encode(sign_in),
            STANDARD.encode(password),
            password.to_owned(),
        ]
    }

    pub fn send(
        &self,
        trusted_certificate: Option<&str>,
        message: &Message,
    ) -> Result<(), DeliveryError> {
        let mail = self
            .compose(message)
            .map_err(|error| DeliveryError::new(format!("The mail is not valid: {error}")))?;
        let transport = self
            .transport(trusted_certificate)
            .map_err(|error| DeliveryError::new(error.to_string()))?;

        transport
            .send(&mail)
            .map(|_| ())
            .map_err(|error| DeliveryError::new(format!("The mail server: {error}")))
    }

    fn compose(
        &self,
        message: &Message,
    ) -> Result<lettre::Message, Box<dyn std::error::Error + Send + Sync>> {
        let sender = Address::from_str(&self.settings.sender)?;
        let at = UNIX_EPOCH + Duration::from_secs(u64::try_from(message.at).unwrap_or(0));
        let mut builder = lettre::Message::builder()
            .message_id(Some(message_id(&sender)?))
            .from(Mailbox::new(Some(SENDER_NAME.to_owned()), sender))
            .subject(message.subject())
            .date(at)
            .header(ContentType::TEXT_PLAIN);
        for recipient in &self.settings.recipients {
            builder = builder.to(Mailbox::new(None, Address::from_str(recipient)?));
        }

        let mut mail = builder.body(message.for_email())?;
        mail.headers_mut().insert_raw(HeaderValue::new(
            HeaderName::new_from_ascii_str("Auto-Submitted"),
            "auto-generated".to_owned(),
        ));

        Ok(mail)
    }

    fn transport(
        &self,
        trusted_certificate: Option<&str>,
    ) -> Result<SmtpTransport, lettre::transport::smtp::Error> {
        let settings = &self.settings;
        let mut parameters = TlsParameters::builder(settings.host.clone());
        if let Some(certificate) = trusted_certificate {
            parameters =
                parameters.add_root_certificate(Certificate::from_pem(certificate.as_bytes())?);
        }
        let parameters = parameters.build()?;
        let tls = match settings.security {
            MailSecurity::Starttls => Tls::Required(parameters),
            MailSecurity::Tls => Tls::Wrapper(parameters),
        };
        // "Dangerous" is the name for a builder without TLS, which is set right here.
        let mut transport = SmtpTransport::builder_dangerous(&settings.host)
            .port(settings.port)
            .tls(tls)
            .timeout(Some(STEP_TIMEOUT));
        if let Some(password) = &self.password {
            transport = transport.credentials(Credentials::new(
                settings.username.clone(),
                password.expose().to_owned(),
            ));
        }

        Ok(transport.build())
    }
}

fn message_id(sender: &Address) -> Result<String, getrandom::Error> {
    let random = getrandom::u64()?;
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();

    Ok(format!("<{now}.{random:016x}@{}>", sender.domain()))
}

/// The saved password never goes to another server than the one it was entered for.
/// Otherwise anybody at an open session could have it sent to a server of their own.
fn saved_password(
    settings: &EmailSettings,
    saved: Option<Email>,
) -> Result<Option<Password>, AgentError> {
    let Some(saved) = saved else {
        return Ok(None);
    };
    let is_same_server = saved.settings.host == settings.host
        && saved.settings.port == settings.port
        && saved.settings.security == settings.security
        && saved.settings.username == settings.username;
    if saved.password.is_some() && !is_same_server {
        return Err(AgentError::InvalidInput(
            "Enter the password again, because the mail server or the username changed.".to_owned(),
        ));
    }

    Ok(saved.password)
}

fn validate(settings: &EmailSettings) -> Result<(), String> {
    if !is_host(&settings.host) {
        return Err("Enter the name of the mail server, for example mail.example.com.".to_owned());
    }
    if settings.port == 0 {
        return Err("Enter a port from 1 to 65535.".to_owned());
    }
    if settings.username.len() > MAX_SIGN_IN_BYTES
        || settings.username.chars().any(char::is_control)
    {
        return Err("The username is not valid.".to_owned());
    }
    if settings.recipients.is_empty() || settings.recipients.len() > MAX_RECIPIENTS {
        return Err(format!("Enter from 1 to {MAX_RECIPIENTS} recipients."));
    }
    for address in settings.recipients.iter().chain([&settings.sender]) {
        if address.chars().any(char::is_control) || Address::from_str(address).is_err() {
            return Err(format!("\"{}\" is not a mail address.", address.trim()));
        }
    }

    Ok(())
}

fn is_host(host: &str) -> bool {
    let is_name = !host.is_empty()
        && host.len() <= MAX_HOST_BYTES
        && !host.starts_with(['-', '.'])
        && host
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"-.".contains(&byte));

    is_name || host.parse::<IpAddr>().is_ok()
}
