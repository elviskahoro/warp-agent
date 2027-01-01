use std::pin::Pin;

use futures_util::Stream;
use futures_util::StreamExt;
use tokio::sync::oneshot;

use crate::{parse_sse_payload, ChatMessage, Config, Error};

pub type TokenStream = Pin<Box<dyn Stream<Item = Result<String, Error>> + Send + 'static>>;

/// Minimal OpenAI-compatible streaming chat client.
pub struct ChatClient {
    http: reqwest::Client,
    config: Config,
}

impl ChatClient {
    pub fn new(config: Config) -> Self {
        Self { http: reqwest::Client::new(), config }
    }

    pub fn from_env() -> Result<Self, Error> {
        Ok(Self::new(Config::from_env()?))
    }

    pub fn config(&self) -> &Config {
        &self.config
    }

    /// Stream assistant reply tokens for `history`.
    ///
    /// Cancellation: send on `cancel_tx`; the next poll yields `Error::Cancelled`
    /// once and ends. Warp's shim maps its own cancellation receiver onto this.
    pub async fn stream_chat(
        &self,
        history: Vec<ChatMessage>,
        cancel_rx: oneshot::Receiver<()>,
    ) -> Result<TokenStream, Error> {
        let response = self
            .http
            .post(self.config.endpoint())
            .bearer_auth(&self.config.api_key)
            .json(&self.config.request_body(&history))
            .send()
            .await?;
        let status = response.status();
        if !status.is_success() {
            let body = response.text().await.unwrap_or_default();
            return Err(Error::HttpStatus { status: status.as_u16(), body });
        }

        let byte_stream = response.bytes_stream();
        let buffer = String::new();
        let stream = futures_util::stream::unfold(
            (byte_stream, buffer, cancel_rx, false),
            |(mut bytes, mut buf, rx, done)| async move {
                if done {
                    return None;
                }
                let mut rx = rx;
                // The sender owner cancels by sending () or dropping the sender.
                match rx.try_recv() {
                    Ok(()) | Err(oneshot::error::TryRecvError::Closed) => {
                        return Some((Err(Error::Cancelled), (bytes, buf, rx, true)));
                    }
                    Err(oneshot::error::TryRecvError::Empty) => {}
                }
                loop {
                    if let Some(idx) = buf.find('\n') {
                        let line: String = buf.drain(..=idx).collect();
                        let line = line.trim_end_matches(['\r', '\n']);
                        if let Some(data) = line.strip_prefix("data:") {
                            match parse_sse_payload(data) {
                                Ok(Some(text)) if !text.is_empty() => {
                                    return Some((Ok(text), (bytes, buf, rx, false)));
                                }
                                Ok(_) => continue,
                                Err(e) => return Some((Err(e), (bytes, buf, rx, true))),
                            }
                        }
                        continue;
                    }
                    match bytes.next().await {
                        Some(Ok(chunk)) => {
                            buf.push_str(&String::from_utf8_lossy(&chunk));
                        }
                        Some(Err(e)) => {
                            return Some((Err(Error::from(e)), (bytes, buf, rx, true)));
                        }
                        None => return None,
                    }
                }
            },
        );
        Ok(Box::pin(stream))
    }
}
