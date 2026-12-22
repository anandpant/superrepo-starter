mod error;
mod retry;
mod sse;

pub use error::response_error;

use std::time::Duration;

use mallard_agent_loop::{
    CancellationToken, Model, ModelError, Secret,
    model::{AssistantMessage, Request, Response},
};
use reqwest::{Client, RequestBuilder};
use serde_json::{Value, json};

use sse::{Accumulator, Frames};

const VERSION: &str = "2023-06-01";

#[derive(Debug, Clone)]
pub struct Config {
    pub service: &'static str,
    pub base_url: String,
    pub token: Secret,
    pub model: String,
    pub max_tokens: u32,
    pub headers: Vec<(String, String)>,
}

#[derive(Clone)]
pub struct Anthropic {
    config: Config,
    http: Client,
}

impl Anthropic {
    pub fn new(config: Config) -> anyhow::Result<Self> {
        let http = Client::builder()
            .https_only(true)
            .connect_timeout(Duration::from_secs(10))
            .read_timeout(Duration::from_secs(120))
            .redirect(reqwest::redirect::Policy::none())
            .build()?;
        Ok(Self { config, http })
    }

    pub fn model(&self) -> &str {
        &self.config.model
    }

    fn request(&self, body: &Value) -> RequestBuilder {
        let url = format!("{}/v1/messages", self.config.base_url.trim_end_matches('/'));
        let mut request = self
            .http
            .post(url)
            .header("anthropic-version", VERSION)
            .bearer_auth(self.config.token.expose())
            .json(body);
        for (name, value) in &self.config.headers {
            request = request.header(name, value);
        }
        request
    }

    fn body(&self, request: &Request) -> Value {
        let cache = json!({"type": "ephemeral"});
        let mut messages = serde_json::to_value(request.messages).expect("messages serialize");
        if let Some(block) = messages
            .as_array_mut()
            .and_then(|m| m.iter_mut().rev().find(|m| m["role"] == "user"))
            .and_then(|m| m["content"].as_array_mut())
            .and_then(|c| c.last_mut())
        {
            block["cache_control"] = cache.clone();
        }
        let mut body = json!({
            "model": self.config.model,
            "max_tokens": self.config.max_tokens,
            "stream": true,
            "system": [{"type": "text", "text": request.system, "cache_control": cache}],
            "messages": messages,
        });
        if !request.tools.is_empty() {
            let tools: Vec<Value> = request
                .tools
                .iter()
                .map(|t| {
                    json!({"name": t.name, "description": t.description, "input_schema": t.input_schema})
                })
                .collect();
            body["tools"] = tools.into();
        }
        body
    }

    async fn respond(
        &self,
        request: Request<'_>,
        on_text: &mut (dyn FnMut(&str) + Send),
        cancel: &CancellationToken,
    ) -> AssistantMessage {
        let body = self.body(&request);
        let acc = Accumulator::default();
        let mut attempt = 0;
        let mut response = loop {
            let sent = tokio::select! {
                biased;
                _ = cancel.cancelled() => return acc.abort(),
                sent = self.request(&body).send() => sent,
            };
            let wait = match sent {
                Ok(response) if response.status().is_success() => break response,
                Ok(response) => {
                    let status = response.status().as_u16();
                    let headers = response.headers().clone();
                    let text = tokio::select! {
                        biased;
                        _ = cancel.cancelled() => return acc.abort(),
                        text = response.text() => text.unwrap_or_default(),
                    };
                    let body = serde_json::from_str(&text).unwrap_or(Value::Null);
                    let error = response_error(Some(status), &body);
                    match retry::after_status(&error, &headers, attempt) {
                        Some(wait) => wait,
                        _ => return acc.fail(error),
                    }
                }
                Err(error) => {
                    match retry::after_network_error(attempt).filter(|_| error.is_connect()) {
                        Some(wait) => wait,
                        None => {
                            return acc.fail(ModelError::new(format!(
                                "Couldn’t reach {}: {}",
                                self.config.service,
                                plain(&error)
                            )));
                        }
                    }
                }
            };
            attempt += 1;
            tokio::select! {
                biased;
                _ = cancel.cancelled() => return acc.abort(),
                () = tokio::time::sleep(wait) => {}
            }
        };

        let mut acc = acc;
        let mut frames = Frames::default();
        loop {
            let chunk = tokio::select! {
                biased;
                _ = cancel.cancelled() => return acc.abort(),
                chunk = response.chunk() => chunk,
            };
            match chunk {
                Ok(Some(bytes)) => {
                    let mut failed = None;
                    frames.push(&bytes, |event, data| {
                        if failed.is_some() {
                            return;
                        }
                        match acc.event(event, data) {
                            Ok(Some(text)) => on_text(&text),
                            Ok(None) => {}
                            Err(error) => failed = Some(error),
                        }
                    });
                    if let Some(error) = failed {
                        return acc.fail(error);
                    }
                    if acc.stopped() {
                        break;
                    }
                }
                Ok(None) => break,
                Err(error) => {
                    return acc.fail(ModelError::new(format!(
                        "The connection to {} dropped: {}",
                        self.config.service,
                        plain(&error)
                    )));
                }
            }
        }
        acc.finish()
    }
}

impl Model for Anthropic {
    fn stream<'a>(
        &'a self,
        request: Request<'a>,
        on_text: &'a mut (dyn FnMut(&str) + Send),
        cancel: &'a CancellationToken,
    ) -> Response<'a> {
        Box::pin(self.respond(request, on_text, cancel))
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

    fn client(base_url: &str) -> Anthropic {
        Anthropic::new(Config {
            base_url: base_url.into(),
            token: Secret::new("synthetic"),
            service: "Foundry",
            model: "model".into(),
            max_tokens: 128,
            headers: vec![("x-session-id".into(), "example".into())],
        })
        .unwrap()
    }

    #[test]
    fn bill_uses_the_stack_proxy_and_its_bearer_token() {
        let request = client("https://stack.example/proxy/")
            .request(&json!({}))
            .build()
            .unwrap();
        assert_eq!(
            request.url().as_str(),
            "https://stack.example/proxy/v1/messages"
        );
        let headers = request.headers();
        assert_eq!(headers["authorization"], "Bearer synthetic");
        assert!(headers["authorization"].is_sensitive());
        assert_eq!(headers["x-session-id"], "example");
        assert!(!headers.contains_key("x-api-key"));
    }

    #[tokio::test]
    async fn refuses_http_before_connecting() {
        let client = client("http://127.0.0.1:1");
        let error = client.request(&json!({})).send().await.unwrap_err();
        assert!(error.is_builder(), "{error}");
    }
}
