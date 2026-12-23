use serde::{Serialize, de::DeserializeOwned};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use zeroize::Zeroizing;

const MAX_FRAME_BYTES: u32 = 1024 * 1024;

#[derive(Debug, thiserror::Error)]
pub enum FrameError {
    #[error("the connection failed: {0}")]
    Io(#[from] std::io::Error),
    #[error("the message is not valid: {0}")]
    Json(#[from] serde_json::Error),
    #[error("the message is larger than {MAX_FRAME_BYTES} bytes")]
    TooLarge,
}

pub async fn read_frame<T: DeserializeOwned>(
    reader: &mut (impl AsyncRead + Unpin),
) -> Result<T, FrameError> {
    let length = reader.read_u32().await?;
    if length > MAX_FRAME_BYTES {
        return Err(FrameError::TooLarge);
    }

    let mut body = Zeroizing::new(vec![0; length as usize]);
    reader.read_exact(&mut body).await?;

    Ok(serde_json::from_slice(&body)?)
}

pub async fn write_frame(
    writer: &mut (impl AsyncWrite + Unpin),
    message: &impl Serialize,
) -> Result<(), FrameError> {
    let body = Zeroizing::new(serde_json::to_vec(message)?);
    let length = u32::try_from(body.len()).map_err(|_| FrameError::TooLarge)?;
    if length > MAX_FRAME_BYTES {
        return Err(FrameError::TooLarge);
    }

    writer.write_u32(length).await?;
    writer.write_all(&body).await?;
    writer.flush().await?;

    Ok(())
}
