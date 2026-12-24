use std::collections::HashMap;

use mallard_agent_loop::{
    ModelError,
    model::{AssistantMessage, Block, Request, Role, StopReason},
};
use mallard_model_http::Decoder;
use serde_json::{Value, json};

use super::{complete, event, interrupted, tool_call};

pub const NEON: &str = "gemini-4-neon";

pub fn body(model: &str, request: Request) -> Result<Value, ModelError> {
    let mut contents = vec![];
    let mut calls: HashMap<&String, &Value> = HashMap::new();
    for message in request.messages {
        let mut results = vec![];
        for block in &message.content {
            match block {
                Block::Replay { items } => {
                    contents.push(json!({"role":"model","parts":items}));
                    let ids = message.content.iter().filter_map(|block| match block {
                        Block::ToolUse { id, .. } => Some(id),
                        _ => None,
                    });
                    calls = ids
                        .zip(items.iter().filter_map(|p| p.get("functionCall")))
                        .collect();
                }
                Block::ToolResult {
                    tool_use_id,
                    content,
                    is_error,
                } => {
                    let call = calls.get(tool_use_id).ok_or_else(|| {
                        ModelError::new("Gemini’s tool call is missing. Start a new question.")
                    })?;
                    let mut response = json!({"name":call["name"],"response":{
                        (if *is_error {"error"} else {"output"}):content
                    }});
                    if call["id"].is_string() {
                        response["id"] = call["id"].clone();
                    }
                    results.push(json!({"functionResponse":response}));
                }
                Block::Text { text } if message.role == Role::User => {
                    if !results.is_empty() {
                        contents.push(json!({"role":"user","parts":std::mem::take(&mut results)}));
                    }
                    contents.push(json!({"role":"user","parts":[{"text":text}]}));
                }
                _ => {}
            }
        }
        if !results.is_empty() {
            contents.push(json!({"role":"user","parts":results}));
        }
    }
    let mut body =
        json!({"systemInstruction":{"parts":[{"text":request.system}]},"contents":contents});
    if model == NEON {
        body["generationConfig"] = json!({"thinkingConfig":{"thinkingLevel":"XHIGH"}});
    }
    if !request.tools.is_empty() {
        let declarations: Vec<_> = request
            .tools
            .iter()
            .map(|t| {
                json!({
                    "name":t.name,"description":t.description,"parametersJsonSchema":t.input_schema
                })
            })
            .collect();
        body["tools"] = json!([{"functionDeclarations":declarations}]);
    }
    Ok(body)
}

#[derive(Default)]
pub struct Google {
    reply: AssistantMessage,
    parts: Vec<Value>,
    stopped: bool,
}

impl Decoder for Google {
    fn event(&mut self, _: &str, data: &str) -> Result<Option<String>, ModelError> {
        let value = event(data)?;
        let candidate = &value["candidates"][0];
        if value["promptFeedback"]["blockReason"].is_string() {
            return Err(ModelError::new("The model declined this request."));
        }
        let mut shown = String::new();
        for part in candidate["content"]["parts"]
            .as_array()
            .into_iter()
            .flatten()
        {
            if let Some(call) = part.get("functionCall") {
                let id = call["id"]
                    .as_str()
                    .map(str::to_owned)
                    .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
                tool_call(
                    &mut self.reply,
                    &id,
                    call["name"].as_str().unwrap_or_default(),
                    call.get("args").cloned().unwrap_or_else(|| json!({})),
                )?;
            } else if part["thought"] != true
                && let Some(text) = part["text"].as_str()
            {
                shown.push_str(text);
            }
            if part["functionCall"].is_object()
                || part["text"].as_str().is_some_and(|text| !text.is_empty())
                || part["thoughtSignature"].is_string()
            {
                self.parts.push(part.clone());
            }
        }
        if !shown.is_empty() {
            self.reply.content.push(Block::Text {
                text: shown.clone(),
            });
        }
        if let Some(reason) = candidate["finishReason"].as_str() {
            match reason {
                "STOP" => {}
                "MAX_TOKENS" => self.reply.stop_reason = StopReason::Length,
                _ => {
                    return Err(ModelError::new(format!(
                        "Gemini stopped before answering ({reason})."
                    )));
                }
            }
            self.stopped = true;
        }
        let usage = &value["usageMetadata"];
        if !usage.is_null() {
            self.reply.usage.input_tokens = usage["promptTokenCount"].as_u64().unwrap_or_default();
            self.reply.usage.output_tokens =
                usage["candidatesTokenCount"].as_u64().unwrap_or_default()
                    + usage["thoughtsTokenCount"].as_u64().unwrap_or_default();
            self.reply.usage.cache_read_input_tokens = usage["cachedContentTokenCount"]
                .as_u64()
                .unwrap_or_default();
        }
        Ok((!shown.is_empty()).then_some(shown))
    }

    fn stopped(&self) -> bool {
        self.stopped
    }

    fn finish(mut self) -> Result<AssistantMessage, ModelError> {
        if !self.stopped {
            return Err(interrupted());
        }
        self.reply.content.push(Block::Replay { items: self.parts });
        complete(self.reply)
    }
}
