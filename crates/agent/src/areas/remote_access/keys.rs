use base64::{Engine, engine::general_purpose::STANDARD};
use homepanel_protocol::SecretText;
use x25519_dalek::{PublicKey, StaticSecret};
use zeroize::Zeroizing;

const KEY_BYTES: usize = 32;

/// Made in memory. `wg genkey` would pass the private key through a pipe or a file.
pub struct KeyPair {
    pub private_key: SecretText,
    pub public_key: String,
}

impl KeyPair {
    pub fn generate() -> Result<Self, getrandom::Error> {
        let mut bytes = Zeroizing::new([0; KEY_BYTES]);
        getrandom::fill(&mut *bytes)?;

        Ok(Self::from_bytes(&bytes))
    }

    /// The key pair of a stored private key, or `None` if the text is not a key.
    pub fn from_private_key(private_key: &SecretText) -> Option<Self> {
        let decoded = Zeroizing::new(STANDARD.decode(private_key.expose()).ok()?);
        let bytes = Zeroizing::new(<[u8; KEY_BYTES]>::try_from(decoded.as_slice()).ok()?);

        Some(Self::from_bytes(&bytes))
    }

    fn from_bytes(bytes: &[u8; KEY_BYTES]) -> Self {
        let secret = StaticSecret::from(*bytes);

        Self {
            private_key: SecretText::new(STANDARD.encode(bytes)),
            public_key: STANDARD.encode(PublicKey::from(&secret).as_bytes()),
        }
    }
}
