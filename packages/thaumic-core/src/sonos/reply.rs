//! Reading the body of a speaker's HTTP reply.

use reqwest::Response;
use thiserror::Error;

use crate::protocol_constants::MAX_SPEAKER_REPLY_SIZE;

/// Why a reply could not be read.
#[derive(Debug, Error)]
pub(crate) enum ReplyError {
    /// The reply broke off, or did not come in time.
    #[error(transparent)]
    Http(#[from] reqwest::Error),

    /// The reply is over [`MAX_SPEAKER_REPLY_SIZE`].
    #[error("the reply is over {} bytes", MAX_SPEAKER_REPLY_SIZE)]
    TooLarge,
}

/// Reads a reply's body as text, up to [`MAX_SPEAKER_REPLY_SIZE`].
///
/// Use it in place of [`Response::text`], which holds however much is sent:
/// what answers at a speaker's address may not be a speaker.
pub(crate) async fn read_reply(mut response: Response) -> Result<String, ReplyError> {
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        if body.len() + chunk.len() > MAX_SPEAKER_REPLY_SIZE {
            log::warn!("[HTTP] The reply from {} is too large", response.url());
            return Err(ReplyError::TooLarge);
        }
        body.extend_from_slice(&chunk);
    }
    Ok(String::from_utf8_lossy(&body).into_owned())
}

#[cfg(test)]
mod tests {
    use axum::http::{header, StatusCode};
    use axum::Router;

    use super::*;
    use crate::sonos::gena::GenaError;
    use crate::sonos::gena_client::GenaClient;
    use crate::sonos::services::SonosService;
    use crate::sonos::soap::{soap_request, SoapError};

    /// Reads a reply of `len` bytes.
    async fn read(len: usize) -> Result<String, ReplyError> {
        read_reply(axum::http::Response::new("x".repeat(len)).into()).await
    }

    #[tokio::test]
    async fn a_reply_is_read_up_to_the_limit() {
        let whole = read(MAX_SPEAKER_REPLY_SIZE).await.unwrap();
        assert_eq!(whole.len(), MAX_SPEAKER_REPLY_SIZE);

        let over = read(MAX_SPEAKER_REPLY_SIZE + 1).await;
        assert!(matches!(over, Err(ReplyError::TooLarge)));
    }

    /// Proves: a 403 too large to read is not taken for the empty one that
    /// says UPnP is switched off.
    #[tokio::test]
    async fn a_refusal_too_large_to_read_does_not_say_upnp_is_off() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let refusal = || async {
            (
                StatusCode::FORBIDDEN,
                [(header::SERVER, "Sonos/1.0")],
                "x".repeat(MAX_SPEAKER_REPLY_SIZE + 1),
            )
        };
        let app = Router::new().fallback(refusal);
        tokio::spawn(async move { axum::serve(listener, app).await });
        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        let service = SonosService::RenderingControl;

        let subscribed = GenaClient::with_speaker_port(client.clone(), port)
            .subscribe("127.0.0.1", service, "http://127.0.0.1:1/")
            .await;
        assert!(matches!(
            subscribed,
            Err(GenaError::SubscriptionFailed(403))
        ));

        let asked = soap_request(&client, "127.0.0.1", port, service, "GetVolume", &[]).await;
        assert!(matches!(asked, Err(SoapError::Parse)), "{asked:?}");
    }
}
