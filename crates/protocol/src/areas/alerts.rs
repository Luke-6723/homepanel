use serde::{Deserialize, Serialize};

use crate::{Password, SecretText};

#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum Request {
    Setup,
    SaveRules(RulesChange),
    SaveDiscord {
        webhook: SecretText,
    },
    SaveDiscordApp(DiscordAppChange),
    /// Answers with the address where Discord asks the user to sign in.
    BeginDiscordSignIn {
        return_address: String,
    },
    /// With what Discord added to the return address.
    FinishDiscordSignIn {
        code: SecretText,
        state: String,
    },
    SaveEmail(EmailChange),
    RemoveChannel(Channel),
    /// Sends a message at once with the saved settings.
    Test(Channel),
    History {
        before: Option<i64>,
    },
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum Response {
    Setup(Box<Setup>),
    SignInAddress(String),
    /// `None` when the test arrived, otherwise the error of the other side.
    Tested(Option<String>),
    History(HistoryPage),
}

/// Requests whose answer keeps coming until one side stops.
#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum StreamRequest {}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Channel {
    /// Direct messages from the user's own Discord app.
    DiscordApp,
    /// Messages in a channel, through a webhook.
    Discord,
    Email,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Rules {
    pub disk_health: bool,
    pub disk_space: bool,
    pub temperature: bool,
    pub failed_units: bool,
    pub stopped_containers: bool,
    pub security_updates: bool,
    pub new_address: bool,
}

impl Default for Rules {
    fn default() -> Self {
        Self {
            disk_health: true,
            disk_space: true,
            temperature: true,
            failed_units: true,
            stopped_containers: true,
            security_updates: true,
            new_address: true,
        }
    }
}

/// When a reading becomes a problem. The alerts area lets the user change these, and
/// the areas that take the readings load them for every check.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Thresholds {
    pub disk_used_percent: u8,
    /// For hard disks, which wear out sooner in heat than solid state disks do.
    pub disk_celsius: u8,
    /// Settings from before this limit existed do not have it.
    #[serde(default = "default_ssd_celsius")]
    pub ssd_celsius: u8,
    pub processor_celsius: u8,
}

fn default_ssd_celsius() -> u8 {
    65
}

impl Default for Thresholds {
    fn default() -> Self {
        Self {
            disk_used_percent: 90,
            disk_celsius: 50,
            ssd_celsius: default_ssd_celsius(),
            processor_celsius: 85,
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
pub struct RulesChange {
    pub rules: Rules,
    pub thresholds: Thresholds,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct DiscordAppChange {
    pub application_id: String,
    /// `None` keeps the saved one, which works only for the same application.
    pub client_secret: Option<SecretText>,
    pub bot_token: Option<SecretText>,
}

/// How the connection to the mail server is encrypted. Unencrypted is not offered.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MailSecurity {
    Starttls,
    Tls,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct EmailSettings {
    pub host: String,
    pub port: u16,
    pub security: MailSecurity,
    /// Empty when the mail server needs no sign-in.
    pub username: String,
    pub sender: String,
    pub recipients: Vec<String>,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct EmailChange {
    #[serde(flatten)]
    pub settings: EmailSettings,
    /// `None` keeps the saved one, which works only for the same server and username.
    pub password: Option<Password>,
}

/// Everything the page may know. It never holds a secret, only whether one is set.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Setup {
    pub rules: Rules,
    pub thresholds: Thresholds,
    pub discord_app: Option<DiscordAppState>,
    pub discord: Option<DiscordState>,
    pub email: Option<EmailState>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct DiscordAppState {
    pub application_id: String,
    /// Who gets the messages. Nobody until somebody signed in with Discord.
    pub recipient: Option<String>,
    pub failure: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct DiscordState {
    /// Why the last delivery did not arrive.
    pub failure: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct EmailState {
    pub settings: EmailSettings,
    pub has_password: bool,
    pub failure: Option<String>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AlertEvent {
    Started,
    Ended,
    SignIn,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DeliveryStatus {
    Waiting,
    Sent,
    Failed,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Delivery {
    pub channel: Channel,
    pub status: DeliveryStatus,
    pub attempts: u32,
    /// Only while waiting.
    pub next_attempt_at: Option<i64>,
    pub error: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Alert {
    pub id: i64,
    pub at: i64,
    pub event: AlertEvent,
    pub title: String,
    pub detail: String,
    pub deliveries: Vec<Delivery>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct HistoryPage {
    pub alerts: Vec<Alert>,
    pub has_more: bool,
}
