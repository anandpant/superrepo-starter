use foundry_ai::{InputType, Model, Provider};
use mallard_agent_loop::{
    ModelError,
    model::{AssistantMessage, Block, Request, Role, StopReason},
};
use mallard_model_http::{Decoder, response_error};
use serde_json::{Value, json};

use super::{complete, event, interrupted, tool_call};

pub fn body(model: &Model, request: Request) -> Value {
    let reasoning = model.input_types.contains(&InputType::OpenAiReasoning);
    let role = if reasoning { "developer" } else { "system" };
    let mut input =
        vec![json!({"role":role,"content":[{"type":"input_text","text":request.system}]})];
    for message in request.messages {
        for block in &message.content {
            match block {
                Block::Text { text } if message.role == Role::User => {
                    input
                        .push(json!({"role":"user","content":[{"type":"input_text","text":text}]}));
                }
                Block::Replay { items } => input.extend_from_slice(items),
                Block::ToolResult {
                    tool_use_id,
                    content,
                    ..
                } => {
                    input.push(json!({"type":"function_call_output","call_id":tool_use_id,"output":content}));
                }
                _ => {}
            }
        }
    }
    let mut body = json!({"model":model.rid,"input":input,"stream":true,"store":false});
    if reasoning || model.provider == Provider::Xai {
        body["include"] = json!(["reasoning.encrypted_content"]);
    }
    if !request.tools.is_empty() {
        body["tools"] = request
            .tools
            .iter()
            .map(|t| {
                json!({
                    "type":"function","name":t.name,"description":t.description,
                    "parameters":t.input_schema,"strict":false
                })
            })
            .collect();
    }
    body
}

#[derive(Default)]
pub struct Responses {
    reply: AssistantMessage,
    items: Vec<Value>,
    stopped: bool,
    text: String,
}

impl Decoder for Responses {
    fn event(&mut self, name: &str, data: &str) -> Result<Option<String>, ModelError> {
        if data == "[DONE]" {
            return Ok(None);
        }
        let mut value = event(data)?;
        let response = &value["response"];
        let kind = value["type"].as_str().unwrap_or(name);
        match kind {
            "response.output_text.delta" => {
                if let Some(delta) = value["delta"].as_str() {
                    self.text.push_str(delta);
                    return Ok(Some(delta.into()));
                }
            }
            "response.output_item.done" => self.items.push(value["item"].take()),
            "response.failed" => return Err(response_error(None, response)),
            "response.refusal.done" => {
                return Err(ModelError::new("The model declined this request."));
            }
            "response.completed" | "response.incomplete" => {
                if response["status"] == "failed" || !response["error"].is_null() {
                    return Err(response_error(None, response));
                }
                if kind == "response.incomplete" || response["status"] == "incomplete" {
                    self.reply.stop_reason = StopReason::Length;
                }
                let usage = &response["usage"];
                self.reply.usage.input_tokens = usage["input_tokens"].as_u64().unwrap_or_default();
                self.reply.usage.output_tokens =
                    usage["output_tokens"].as_u64().unwrap_or_default();
                self.reply.usage.cache_read_input_tokens =
                    usage["input_tokens_details"]["cached_tokens"]
                        .as_u64()
                        .unwrap_or_default();
                if let Some(items) = response["output"].as_array().filter(|a| !a.is_empty()) {
                    self.items.clone_from(items);
                }
                self.stopped = true;
                if self.text.is_empty() {
                    for item in &self.items {
                        if item["type"] == "message" {
                            for part in item["content"].as_array().into_iter().flatten() {
                                if let Some(text) = part["text"].as_str() {
                                    self.text.push_str(text);
                                }
                            }
                        }
                    }
                    return Ok((!self.text.is_empty()).then(|| self.text.clone()));
                }
            }
            _ => {}
        }
        Ok(None)
    }

    fn stopped(&self) -> bool {
        self.stopped
    }

    fn finish(self) -> Result<AssistantMessage, ModelError> {
        if !self.stopped {
            return Err(interrupted());
        }
        let mut reply = self.reply;
        if !self.text.is_empty() {
            reply.content.push(Block::Text { text: self.text });
        }
        let mut items = vec![];
        for mut item in self.items {
            match item["type"].as_str() {
                Some("message") => {
                    let content: Vec<_> = item["content"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(|part| part["text"].as_str())
                        .map(|text| json!({"type":"output_text","text":text,"annotations":[]}))
                        .collect();
                    if !content.is_empty() {
                        let mut message = json!({"type":"message","role":"assistant","content":content,"status":"completed"});
                        if item["phase"].is_string() {
                            message["phase"] = item["phase"].take();
                        }
                        items.push(message);
                    }
                }
                Some("function_call") => {
                    let arguments = item["arguments"].as_str().unwrap_or_default();
                    tool_call(
                        &mut reply,
                        item["call_id"].as_str().unwrap_or_default(),
                        item["name"].as_str().unwrap_or_default(),
                        serde_json::from_str(arguments).unwrap_or(Value::Null),
                    )?;
                    item.as_object_mut().unwrap().retain(|key, value| {
                        !value.is_null()
                            && matches!(
                                key.as_str(),
                                "type" | "id" | "call_id" | "name" | "arguments"
                            )
                    });
                    items.push(item);
                }
                Some("reasoning") => {
                    item.as_object_mut().unwrap().retain(|key, value| {
                        !value.is_null()
                            && matches!(
                                key.as_str(),
                                "type" | "id" | "summary" | "encrypted_content"
                            )
                    });
                    items.push(item);
                }
                _ => {}
            }
        }
        reply.content.push(Block::Replay { items });
        complete(reply)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partial_tool_items_require_a_successful_response() {
        let item = json!({"type":"response.output_item.done","item":{
            "type":"function_call","name":"query","call_id":"q","arguments":"{}"
        }});
        let mut stream = Responses::default();
        stream.event("", &item.to_string()).unwrap();
        assert!(stream.finish().is_err());

        let mut stream = Responses::default();
        stream.event("", &item.to_string()).unwrap();
        stream
            .event("response.incomplete", r#"{"response":{}}"#)
            .unwrap();
        assert_eq!(stream.finish().unwrap().stop_reason, StopReason::Length);
    }
}
