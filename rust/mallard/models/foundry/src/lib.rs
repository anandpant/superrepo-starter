mod chat;
mod google;
mod responses;

use std::{cmp::Reverse, time::Duration};

use anyhow::{Context as _, Result, bail};
use foundry_ai::{FoundryConfig, Route, SessionId};
use mallard_agent_loop::{
    CancellationToken, Model, ModelError, ModelRef, Secret,
    model::{AssistantMessage, Block, Request, Response, StopReason},
};
use mallard_model_anthropic::Anthropic;
use mallard_model_http::{Client, DEFAULT_READ_TIMEOUT, response_error};
use serde_json::{Value, json};

pub use foundry_ai::{Lifecycle, Provider};

pub fn models() -> Vec<&'static foundry_ai::Model> {
    let mut models: Vec<_> = foundry_ai::models()
        .iter()
        .filter(|m| !matches!(m.route, Route::OpenAiEmbeddings | Route::OpenAiRealtime))
        .collect();
    models.sort_by_cached_key(|m| (m.id != google::NEON, newest_first(m.id)));
    models
}

pub fn connect(stack: &str, token: Secret, model: &str) -> Result<ModelRef> {
    let foundry = FoundryConfig::new(
        mallard_foundry_auth::stack_url(stack)?,
        mallard_foundry_auth::token(token.expose())?,
    )?;
    let model = foundry_ai::model(model).with_context(|| {
        format!("Foundry’s catalog doesn’t list {model}. Choose another model.")
    })?;
    let session = SessionId::new(uuid::Uuid::new_v4().to_string())?;
    let client = Client::new(
        "Foundry",
        &foundry.base_url(model.route),
        "authorization",
        &foundry.authorization(),
        foundry.headers().into_iter().chain([session.header()]),
        if model.id == google::NEON {
            Duration::from_secs(360)
        } else {
            DEFAULT_READ_TIMEOUT
        },
    )?;
    let api = match model.route {
        Route::AnthropicMessages => return Ok(Box::new(Anthropic::new(client, model.rid))),
        Route::OpenAiResponses | Route::XaiResponses => Api::Responses,
        Route::OpenAiChatCompletions => Api::Chat,
        Route::GoogleGenerateContent => Api::Google,
        Route::OpenAiEmbeddings | Route::OpenAiRealtime => {
            bail!("Bill needs a language model. Choose another model.")
        }
    };
    Ok(Box::new(Proxy { client, model, api }))
}

enum Api {
    Responses,
    Chat,
    Google,
}

struct Proxy {
    client: Client,
    model: &'static foundry_ai::Model,
    api: Api,
}

impl Model for Proxy {
    fn stream<'a>(
        &'a self,
        request: Request<'a>,
        on_text: &'a mut (dyn FnMut(&str) + Send),
        cancel: &'a CancellationToken,
    ) -> Response<'a> {
        let client = &self.client;
        let rid = self.model.rid;
        match self.api {
            Api::Responses => {
                let post = client.post("responses", &responses::body(self.model, request));
                Box::pin(client.stream(post, responses::Responses::default(), on_text, cancel))
            }
            Api::Chat => {
                let post = client.post("chat/completions", &chat::body(rid, request));
                Box::pin(client.stream(post, chat::Chat::new(self.model.provider), on_text, cancel))
            }
            Api::Google => {
                let path = format!("models/{rid}:streamGenerateContent?alt=sse");
                let body = match google::body(self.model.id, request) {
                    Ok(body) => body,
                    Err(error) => return Box::pin(async move { error.into() }),
                };
                let post = client.post(&path, &body);
                Box::pin(client.stream(post, google::Google::default(), on_text, cancel))
            }
        }
    }
}

fn event(data: &str) -> Result<Value, ModelError> {
    let value: Value = serde_json::from_str(data)
        .map_err(|_| ModelError::new("Foundry sent an unreadable model event."))?;
    if !value["error"].is_null() || value["errorName"].is_string() || value["type"] == "error" {
        return Err(response_error(None, &value));
    }
    Ok(value)
}

fn tool_call(
    reply: &mut AssistantMessage,
    id: &str,
    name: &str,
    input: Value,
) -> Result<(), ModelError> {
    if id.is_empty() || name.is_empty() || reply.tool_calls().any(|(other, ..)| id == other) {
        return Err(ModelError::new(
            "The model sent an incomplete or duplicate tool call. Try again.",
        ));
    }
    let input = if input.is_object() {
        input
    } else {
        reply.invalid_input.push(id.to_owned());
        json!({})
    };
    reply.content.push(Block::ToolUse {
        id: id.into(),
        name: name.into(),
        input,
    });
    if reply.stop_reason != StopReason::Length {
        reply.stop_reason = StopReason::ToolUse;
    }
    Ok(())
}

fn complete(reply: AssistantMessage) -> Result<AssistantMessage, ModelError> {
    if reply.stop_reason == StopReason::Stop
        && !reply
            .content
            .iter()
            .any(|b| matches!(b, Block::Text { text } if !text.trim().is_empty()))
    {
        return Err(ModelError::new(
            "The model returned no answer or tool call. Try again or choose another model.",
        ));
    }
    Ok(reply)
}

fn interrupted() -> ModelError {
    ModelError::new("The model response ended early. Try again.")
}

fn newest_first(id: &str) -> (usize, Reverse<Vec<u32>>, &str) {
    let (family, version) = id
        .strip_prefix("claude-")
        .and_then(|rest| rest.split_once('-'))
        .unwrap_or((id, ""));
    let rank = ["opus", "sonnet", "haiku"]
        .iter()
        .position(|f| *f == family)
        .unwrap_or(usize::MAX);
    let version = version.split('.').map(|n| n.parse().unwrap_or(0)).collect();
    (rank, Reverse(version), id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bill_offers_every_language_model_and_rejects_other_routes() {
        let choices = models();
        assert_eq!(choices[0].id, "gemini-4-neon");
        for model in foundry_ai::models() {
            let language = !matches!(model.route, Route::OpenAiEmbeddings | Route::OpenAiRealtime);
            assert_eq!(choices.contains(&model), language, "{}", model.id);
            assert_eq!(
                connect("https://stack.example", Secret::new("test"), model.id).is_ok(),
                language,
                "{}",
                model.id
            );
        }
    }
}
