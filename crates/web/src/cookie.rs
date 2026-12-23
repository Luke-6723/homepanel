use axum::http::{HeaderMap, HeaderValue, header};
use homepanel_protocol::SessionToken;

/// The `__Host-` prefix makes browsers refuse the cookie unless it is `Secure`
/// and tied to this exact host.
const NAME: &str = "__Host-homepanel";
const ATTRIBUTES: &str = "Path=/; HttpOnly; Secure; SameSite=Strict";

pub fn read(headers: &HeaderMap) -> Option<SessionToken> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .find(|(name, _)| *name == NAME)
        .map(|(_, token)| SessionToken::new(token.to_owned()))
}

pub fn set(token: &SessionToken) -> Option<HeaderValue> {
    let mut value =
        HeaderValue::from_str(&format!("{NAME}={}; {ATTRIBUTES}", token.expose())).ok()?;
    value.set_sensitive(true);

    Some(value)
}

pub fn clear() -> HeaderValue {
    HeaderValue::from_static(
        "__Host-homepanel=; Path=/; HttpOnly; Secure; SameSite=Strict; Max-Age=0",
    )
}
