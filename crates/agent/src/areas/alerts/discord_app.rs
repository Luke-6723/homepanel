use homepanel_protocol::{AgentError, SecretText, areas::alerts::DiscordAppChange};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use ureq::http::header::AUTHORIZATION;

use super::{delivery::DeliveryError, discord_api, text::Message};

const MAX_ID_DIGITS: usize = 20;
const MAX_SECRET_BYTES: usize = 256;

/// The user's own Discord app, which sends direct messages.
#[derive(Clone, Deserialize, Serialize)]
pub struct DiscordApp {
    pub application_id: String,
    client_secret: SecretText,
    bot_token: SecretText,
    pub recipient: Option<Recipient>,
}

#[derive(Clone, Deserialize, Serialize)]
pub struct Recipient {
    pub name: String,
    channel_id: String,
}

impl DiscordApp {
    /// Fills in the saved secrets where the user left them out.
    pub fn from_change(change: DiscordAppChange, saved: Option<Self>) -> Result<Self, AgentError> {
        let application_id = change.application_id.trim().to_owned();
        if !is_id(&application_id) {
            return Err(invalid(
                "The application ID is a long number. Copy it from the General Information page \
                 of your app.",
            ));
        }

        let saved = saved.filter(|saved| saved.application_id == application_id);
        let client_secret = choose(
            change.client_secret,
            saved.as_ref().map(|saved| &saved.client_secret),
        )
        .ok_or_else(|| invalid("Enter the client secret from the OAuth2 page of your app."))?;
        let bot_token = choose(
            change.bot_token,
            saved.as_ref().map(|saved| &saved.bot_token),
        )
        .ok_or_else(|| invalid("Enter the token from the Bot page of your app."))?;

        Ok(Self {
            application_id,
            client_secret,
            bot_token,
            recipient: saved.and_then(|saved| saved.recipient),
        })
    }

    pub fn secrets(&self) -> Vec<String> {
        [&self.client_secret, &self.bot_token]
            .map(|secret| secret.expose().to_owned())
            .to_vec()
    }

    /// Where the user allows the app. This also adds the app to their account, so that
    /// it may write to them.
    pub fn sign_in_address(&self, base_address: &str, return_address: &str, state: &str) -> String {
        format!(
            "{base_address}/oauth2/authorize?response_type=code&client_id={}\
             &scope=identify%20applications.commands&integration_type=1&state={state}\
             &redirect_uri={}",
            self.application_id,
            encode(return_address)
        )
    }

    /// Finds out who signed in, and opens the conversation with them.
    pub fn find_recipient(
        &self,
        base_address: &str,
        code: &SecretText,
        return_address: &str,
    ) -> Result<Recipient, DeliveryError> {
        let client = discord_api::client();
        let token = discord_api::read(
            client
                .post(format!("{base_address}/api/v10/oauth2/token"))
                .send_form([
                    ("client_id", self.application_id.as_str()),
                    ("client_secret", self.client_secret.expose()),
                    ("grant_type", "authorization_code"),
                    ("code", code.expose()),
                    ("redirect_uri", return_address),
                ]),
        )?;
        let access_token = SecretText::new(text_of(&token, "access_token")?);
        let user = discord_api::read(
            client
                .get(format!("{base_address}/api/v10/users/@me"))
                .header(AUTHORIZATION, format!("Bearer {}", access_token.expose()))
                .call(),
        )?;
        let channel = discord_api::read(
            client
                .post(format!("{base_address}/api/v10/users/@me/channels"))
                .header(AUTHORIZATION, self.bot_authorization())
                .send_json(json!({ "recipient_id": text_of(&user, "id")? })),
        )?;
        let channel_id = text_of(&channel, "id")?;
        if !is_id(&channel_id) {
            return Err(unreadable());
        }

        Ok(Recipient {
            name: text_of(&user, "username")?,
            channel_id,
        })
    }

    pub fn send(&self, base_address: &str, message: &Message) -> Result<(), DeliveryError> {
        let Some(recipient) = &self.recipient else {
            return Err(DeliveryError::new(
                "Nobody has signed in with Discord yet.".to_owned(),
            ));
        };
        let address = format!(
            "{base_address}/api/v10/channels/{}/messages",
            recipient.channel_id
        );
        let request = discord_api::client()
            .post(&address)
            .header(AUTHORIZATION, self.bot_authorization());
        discord_api::read(request.send_json(message.for_discord()))?;

        Ok(())
    }

    fn bot_authorization(&self) -> String {
        format!("Bot {}", self.bot_token.expose())
    }
}

fn choose(entered: Option<SecretText>, saved: Option<&SecretText>) -> Option<SecretText> {
    let entered = entered
        .map(|secret| SecretText::new(secret.expose().trim().to_owned()))
        .filter(|secret| !secret.expose().is_empty());

    entered
        .or_else(|| saved.cloned())
        .filter(|secret| is_secret(secret.expose()))
}

/// Nothing that could end a header early.
fn is_secret(text: &str) -> bool {
    text.len() <= MAX_SECRET_BYTES && text.bytes().all(|byte| byte.is_ascii_graphic())
}

fn is_id(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= MAX_ID_DIGITS
        && text.bytes().all(|byte| byte.is_ascii_digit())
}

fn invalid(message: &str) -> AgentError {
    AgentError::InvalidInput(message.to_owned())
}

fn text_of(answer: &Value, name: &str) -> Result<String, DeliveryError> {
    answer[name]
        .as_str()
        .map(str::to_owned)
        .ok_or_else(unreadable)
}

fn unreadable() -> DeliveryError {
    DeliveryError::new("Discord sent an answer that homepanel cannot read.".to_owned())
}

fn encode(text: &str) -> String {
    let mut encoded = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            encoded.push(char::from(byte));
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }

    encoded
}
