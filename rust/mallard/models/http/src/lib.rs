mod error;
mod retry;

pub use error::response_error;
use mallard_sse::Frames;

use std::time::Duration;

use mallard_agent_loop::{
    CancellationToken, ModelError,
    model::{AssistantMessage, StopReason},
};
use reqwest::{
    RequestBuilder,
    header::{HeaderMap, HeaderValue},
};
use serde_json::Value;

pub const DEFAULT_READ_TIMEOUT: Duration = Duration::from_secs(120);

pub trait Decoder: Send {
    fn event(&mut self, name: &str, data: &str) -> Result<Option<String>, ModelError>;
    fn stopped(&self) -> bool;
    fn finish(self) -> Result<AssistantMessage, ModelError>;
}

pub struct Client {
    service: &'static str,
    base: String,
    http: reqwest::Client,
}

impl Client {
    pub fn new<'a>(
        service: &'static str,
        base: &str,
        auth_header: &'static str,
        credential: &str,
        headers: impl IntoIterator<Item = (&'static str, &'a str)>,
        read_timeout: Duration,
    ) -> anyhow::Result<Self> {
        let mut defaults = HeaderMap::new();
        for (name, value) in headers {
            defaults.insert(name, value.parse()?);
        }
        let mut auth = HeaderValue::from_str(credential)?;
        auth.set_sensitive(true);
        defaults.insert(auth_header, auth);
        let mut builder = reqwest::Client::builder()
            .default_headers(defaults)
            .connect_timeout(Duration::from_secs(10))
            .read_timeout(read_timeout)
            .redirect(reqwest::redirect::Policy::none());
        if cfg!(feature = "test-support")
            && service == "Foundry"
            && reqwest::Url::parse(base)?.host_str() == Some("127.0.0.1")
        {
            builder = builder.no_proxy();
        } else {
            builder = builder.https_only(true);
        }
        Ok(Self {
            service,
            base: base.trim_end_matches('/').to_owned(),
            http: builder.build()?,
        })
    }

    pub fn post(&self, path: &str, body: &Value) -> RequestBuilder {
        self.http.post(format!("{}/{path}", self.base)).json(body)
    }

    pub async fn stream(
        &self,
        request: RequestBuilder,
        decoder: impl Decoder,
        on_text: &mut (dyn FnMut(&str) + Send),
        cancel: &CancellationToken,
    ) -> AssistantMessage {
        tokio::select! {
            biased;
            _ = cancel.cancelled() => AssistantMessage {
                stop_reason: StopReason::Aborted,
                ..Default::default()
            },
            result = self.receive(request, decoder, on_text) => result.unwrap_or_else(Into::into),
        }
    }

    async fn receive(
        &self,
        request: RequestBuilder,
        mut decoder: impl Decoder,
        on_text: &mut (dyn FnMut(&str) + Send),
    ) -> Result<AssistantMessage, ModelError> {
        let mut attempt = 0;
        let mut response = loop {
            let post = request
                .try_clone()
                .ok_or_else(|| ModelError::new("Invalid model request."))?;
            let wait = match post.send().await {
                Ok(response) if response.status().is_success() => break response,
                Ok(response) => {
                    let status = response.status().as_u16();
                    let headers = response.headers().clone();
                    let body = error::body(response).await.unwrap_or(Value::Null);
                    let error = response_error(Some(status), &body);
                    retry::after_status(&error, &headers, attempt).ok_or(error)?
                }
                Err(error) => retry::after_network_error(attempt)
                    .filter(|_| error.is_connect())
                    .ok_or_else(|| {
                        ModelError::new(format!(
                            "Couldn’t reach {}: {}",
                            self.service,
                            plain(&error)
                        ))
                    })?,
            };
            attempt += 1;
            tokio::time::sleep(wait).await;
        };
        let mut frames = Frames::default();
        while !decoder.stopped() {
            let chunk = response.chunk().await.map_err(|error| {
                ModelError::new(format!(
                    "The connection to {} dropped: {}",
                    self.service,
                    plain(&error)
                ))
            })?;
            let Some(bytes) = chunk else { break };
            let mut result = Ok(());
            frames
                .push(&bytes, |event, data| {
                    if result.is_ok() && !decoder.stopped() {
                        result = decoder.event(event, data).map(|text| {
                            if let Some(text) = text {
                                on_text(&text);
                            }
                        });
                    }
                })
                .map_err(|error| {
                    ModelError::new(format!("Invalid event from {}. {error}", self.service))
                })?;
            result?;
        }
        decoder.finish()
    }
}

fn plain(error: &reqwest::Error) -> String {
    let mut text = error.to_string();
    let mut source = std::error::Error::source(error);
    while let Some(cause) = source {
        text.push_str(": ");
        text.push_str(&cause.to_string());
        source = cause.source();
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn refuses_http_before_connecting() {
        for (service, host) in [("Anthropic", "127.0.0.1"), ("Foundry", "stack.example")] {
            let url = format!("http://{host}:1");
            let client = Client::new(
                service,
                &url,
                "authorization",
                "synthetic",
                [],
                DEFAULT_READ_TIMEOUT,
            )
            .unwrap();
            let error = client.post("test", &Value::Null).send().await.unwrap_err();
            assert!(error.is_builder(), "{error}");
        }
    }
}
