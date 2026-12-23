use std::{thread, time::Duration};

use tokio::{sync::oneshot, time};

use super::{
    discord::Discord,
    discord_app::DiscordApp,
    email::Email,
    text::{Message, printable, shorten},
};

/// A mail server that answers slowly at every step must not hold a delivery for ever.
const TIME_LIMIT: Duration = Duration::from_secs(45);
const ERROR_CHARACTERS: usize = 500;

/// Where messages go. Only tests and development builds use anything but the default.
#[derive(Clone)]
pub struct Endpoints {
    pub discord: String,
    /// A certificate in PEM form to trust for mail, besides those of the system.
    pub trusted_certificate: Option<String>,
}

impl Default for Endpoints {
    fn default() -> Self {
        #[cfg(debug_assertions)]
        if let Ok(discord) = std::env::var("HOMEPANEL_FAKE_DISCORD") {
            return Self {
                discord,
                trusted_certificate: std::env::var("HOMEPANEL_FAKE_MAIL_CERTIFICATE").ok(),
            };
        }

        Self {
            discord: "https://discord.com".to_owned(),
            trusted_certificate: None,
        }
    }
}

#[derive(Debug)]
pub struct DeliveryError {
    pub message: String,
    /// Set when the other side is fine and only asks to slow down.
    pub retry_after_seconds: Option<i64>,
}

impl DeliveryError {
    pub fn new(message: String) -> Self {
        Self {
            message,
            retry_after_seconds: None,
        }
    }
}

#[derive(Clone)]
pub enum Target {
    DiscordApp(DiscordApp),
    Discord(Discord),
    Email(Email),
}

impl Target {
    /// Runs on a thread of its own, so that the agent can stop without waiting for it.
    pub async fn send(self, endpoints: Endpoints, message: Message) -> Result<(), DeliveryError> {
        let secrets = self.secrets();
        let (sender, receiver) = oneshot::channel();
        thread::spawn(move || {
            let _ = sender.send(self.send_blocking(&endpoints, &message));
        });

        let result = match time::timeout(TIME_LIMIT, receiver).await {
            Ok(Ok(result)) => result,
            Ok(Err(_)) => Err(DeliveryError::new(
                "Sending stopped unexpectedly.".to_owned(),
            )),
            Err(_) => Err(DeliveryError::new(format!(
                "No answer within {} seconds.",
                TIME_LIMIT.as_secs()
            ))),
        };

        result.map_err(|error| DeliveryError {
            message: hide_secrets(&error.message, &secrets),
            ..error
        })
    }

    fn send_blocking(&self, endpoints: &Endpoints, message: &Message) -> Result<(), DeliveryError> {
        match self {
            Self::DiscordApp(app) => app.send(&endpoints.discord, message),
            Self::Discord(discord) => discord.send(&endpoints.discord, message),
            Self::Email(email) => email.send(endpoints.trusted_certificate.as_deref(), message),
        }
    }

    fn secrets(&self) -> Vec<String> {
        match self {
            Self::DiscordApp(app) => app.secrets(),
            Self::Discord(discord) => discord.secrets(),
            Self::Email(email) => email.secrets(),
        }
    }
}

pub fn hide_secrets(text: &str, secrets: &[String]) -> String {
    let mut text = text.to_owned();
    for secret in secrets {
        text = text.replace(secret, "(hidden)");
    }

    shorten(&printable(&text), ERROR_CHARACTERS)
}
