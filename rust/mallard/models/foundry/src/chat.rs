use std::collections::BTreeMap;

use mallard_agent_loop::{
    ModelError,
    model::{AssistantMessage, Block, Request, Role, StopReason},
};
use mallard_model_http::Decoder;
use serde_json::{Value, json};

use super::{Provider, complete, event, interrupted, tool_call};

pub fn body(rid: &str, request: Request) -> Value {
    let mut messages = vec![json!({"role":"system","content":request.system})];
    for message in request.messages {
        let mut assistant = json!({"role":"assistant","content":null});
        let mut calls = vec![];
        for block in &message.content {
            match block {
                Block::Text { text } if message.role == Role::User => {
                    messages.push(json!({"role":"user","content":text}));
                }
                Block::Text { text } => assistant["content"] = json!(text),
                Block::ToolUse { id, name, input } => {
                    calls.push(json!({"id":id,"type":"function","function":{"name":name,"arguments":input.to_string()}}));
                }
                Block::ToolResult {
                    tool_use_id,
                    content,
                    ..
                } => {
                    messages
                        .push(json!({"role":"tool","tool_call_id":tool_use_id,"content":content}));
                }
                _ => {}
            }
        }
        if message.role == Role::Assistant {
            if !calls.is_empty() {
                assistant["tool_calls"] = calls.into();
            }
            messages.push(assistant);
        }
    }
    let mut body = json!({"model":rid,"messages":messages,"stream":true,"stream_options":{"include_usage":true}});
    if !request.tools.is_empty() {
        body["tools"] = request.tools.iter().map(|t| json!({
            "type":"function","function":{"name":t.name,"description":t.description,"parameters":t.input_schema}
        })).collect();
    }
    body
}

#[derive(Default)]
struct Call {
    id: String,
    name: String,
    arguments: String,
}

#[derive(Default)]
pub struct Chat {
    reply: AssistantMessage,
    calls: BTreeMap<u64, Call>,
    text: String,
    defer_text: bool,
    finished: bool,
    done: bool,
}

impl Chat {
    pub fn new(provider: Provider) -> Self {
        Self {
            defer_text: provider == Provider::Deepseek,
            ..Self::default()
        }
    }
}

impl Decoder for Chat {
    fn event(&mut self, _: &str, data: &str) -> Result<Option<String>, ModelError> {
        if data == "[DONE]" {
            self.done = true;
            return Ok(None);
        }
        let value = event(data)?;
        let usage = &value["usage"];
        if !usage.is_null() {
            self.reply.usage.input_tokens = usage["prompt_tokens"].as_u64().unwrap_or_default();
            self.reply.usage.output_tokens =
                usage["completion_tokens"].as_u64().unwrap_or_default();
            self.reply.usage.cache_read_input_tokens =
                usage["prompt_tokens_details"]["cached_tokens"]
                    .as_u64()
                    .unwrap_or_default();
        }
        let choice = &value["choices"][0];
        if let Some(reason) = choice["finish_reason"].as_str() {
            self.finished = true;
            match reason {
                "length" => self.reply.stop_reason = StopReason::Length,
                "tool_calls" | "stop" => {}
                _ => return Err(ModelError::new("The model stopped before answering.")),
            }
        }
        self.done |= self.finished && usage.is_object();
        let delta = &choice["delta"];
        for call in delta["tool_calls"].as_array().into_iter().flatten() {
            let index = call["index"].as_u64().ok_or_else(interrupted)?;
            let partial = self.calls.entry(index).or_default();
            if let Some(id) = call["id"].as_str() {
                id.clone_into(&mut partial.id);
            }
            if let Some(name) = call["function"]["name"].as_str() {
                partial.name.push_str(name);
            }
            if let Some(args) = call["function"]["arguments"].as_str() {
                partial.arguments.push_str(args);
            }
        }
        if let Some(text) = delta["content"].as_str().filter(|s| !s.is_empty()) {
            self.text.push_str(text);
            if !self.defer_text {
                return Ok(Some(text.into()));
            }
        }
        if self.defer_text && self.finished {
            self.defer_text = false;
            if self.calls.is_empty() {
                return Ok((!self.text.is_empty()).then(|| self.text.clone()));
            }
            self.text.clear();
        }
        Ok(None)
    }

    fn stopped(&self) -> bool {
        self.done
    }

    fn finish(self) -> Result<AssistantMessage, ModelError> {
        if !self.finished || !self.done {
            return Err(interrupted());
        }
        let mut reply = self.reply;
        if !self.text.is_empty() {
            reply.content.push(Block::Text { text: self.text });
        }
        for call in self.calls.into_values() {
            tool_call(
                &mut reply,
                &call.id,
                &call.name,
                serde_json::from_str(&call.arguments).unwrap_or(Value::Null),
            )?;
        }
        complete(reply)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deepseek_shows_a_direct_reply_once_and_keeps_it_in_history() {
        let mut stream = Chat::new(Provider::Deepseek);
        let mut shown = String::new();
        for frame in [
            json!({"choices":[{"delta":{"content":"Which "}}]}),
            json!({"choices":[{"delta":{"content":"dataset?"},"finish_reason":"stop"}]}),
            json!({"choices":[],"usage":{"completion_tokens":3}}),
        ] {
            if let Some(text) = stream.event("", &frame.to_string()).unwrap() {
                shown.push_str(&text);
            }
        }
        assert_eq!(shown, "Which dataset?");
        assert_eq!(
            stream.finish().unwrap().content,
            [Block::Text { text: shown }]
        );
    }

    #[test]
    fn a_tool_call_cannot_run_on_a_cut_stream() {
        let mut stream = Chat::default();
        stream
            .event(
                "",
                &json!({"choices":[{"delta":{"tool_calls":[
            {"index":0,"id":"q","function":{"name":"query","arguments":"{}"}}
        ]},"finish_reason":"tool_calls"}]})
                .to_string(),
            )
            .unwrap();
        assert!(stream.finish().is_err());
    }

    #[test]
    fn interleaved_calls_keep_their_arguments_and_reject_bad_json() {
        let mut stream = Chat::default();
        for frame in [
            json!({"choices":[{"delta":{"tool_calls":[
                {"index":0,"id":"a","function":{"name":"query","arguments":"{"}},
                {"index":1,"id":"b","function":{"name":"query","arguments":"{"}}
            ]}}]}),
            json!({"choices":[{"delta":{"tool_calls":[
                {"index":1,"function":{"arguments":"invalid"}},
                {"index":0,"function":{"arguments":"\"sql\":\"SELECT 1\"}"}}
            ]},"finish_reason":"tool_calls"}]}),
            json!({"choices":[],"usage":{"completion_tokens":40}}),
        ] {
            stream.event("", &frame.to_string()).unwrap();
        }
        let reply = stream.finish().unwrap();
        let calls: Vec<_> = reply.tool_calls().collect();
        assert_eq!(calls[0], ("a", "query", &json!({"sql":"SELECT 1"})));
        assert_eq!(reply.invalid_input, ["b"]);
        assert_eq!(reply.usage.output_tokens, 40);
    }
}
