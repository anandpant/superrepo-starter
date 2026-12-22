use super::ModelError;
use serde_json::{Map, Value};

use mallard_agent_loop::model::{AssistantMessage, Block, StopReason, Usage};

fn update_usage(counts: &mut Usage, usage: &Value) {
    for (field, name) in [
        (&mut counts.input_tokens, "input_tokens"),
        (&mut counts.output_tokens, "output_tokens"),
        (
            &mut counts.cache_creation_input_tokens,
            "cache_creation_input_tokens",
        ),
        (
            &mut counts.cache_read_input_tokens,
            "cache_read_input_tokens",
        ),
    ] {
        if let Some(value) = usage[name].as_u64() {
            *field = value;
        }
    }
}

#[derive(Default)]
pub struct Frames {
    buf: Vec<u8>,
    event: String,
    data: String,
}

impl Frames {
    pub fn push(&mut self, bytes: &[u8], mut on: impl FnMut(&str, &str)) {
        self.buf.extend_from_slice(bytes);
        let mut start = 0;
        while let Some(end) = self.buf[start..].iter().position(|&b| b == b'\n') {
            let raw = &self.buf[start..start + end];
            start += end + 1;
            let line = String::from_utf8_lossy(raw);
            let line = line.strip_suffix('\r').unwrap_or(&line);
            if line.is_empty() {
                if !self.data.is_empty() || !self.event.is_empty() {
                    on(&self.event, &self.data);
                }
                self.event.clear();
                self.data.clear();
                continue;
            }
            if line.starts_with(':') {
                continue;
            }
            let (field, value) = line.split_once(':').unwrap_or((line, ""));
            let value = value.strip_prefix(' ').unwrap_or(value);
            match field {
                "event" => value.clone_into(&mut self.event),
                "data" => {
                    if !self.data.is_empty() {
                        self.data.push('\n');
                    }
                    self.data.push_str(value);
                }
                _ => {}
            }
        }
        self.buf.drain(..start);
    }
}

enum Partial {
    Text(String),
    Thinking {
        thinking: String,
        signature: String,
    },
    Redacted(String),
    Tool {
        id: String,
        name: String,
        json: String,
    },
    Done(Block),
    Unknown,
}

#[derive(Default)]
pub struct Accumulator {
    message: AssistantMessage,
    blocks: Vec<Partial>,
    stopped: bool,
}

impl Accumulator {
    pub fn event(&mut self, name: &str, data: &str) -> Result<Option<String>, ModelError> {
        if name == "ping" {
            return Ok(None);
        }
        let Ok(event) = serde_json::from_str::<Value>(data) else {
            return Err(ModelError::new(format!(
                "The model sent an unreadable {name} event."
            )));
        };
        let index = event["index"].as_u64().map(|i| i as usize);
        match event["type"].as_str().unwrap_or(name) {
            "message_start" => update_usage(&mut self.message.usage, &event["message"]["usage"]),
            "content_block_start" => {
                let block = &event["content_block"];
                let text = |field: &str| block[field].as_str().unwrap_or_default().to_owned();
                let partial = match block["type"].as_str() {
                    Some("text") => Partial::Text(text("text")),
                    Some("thinking") => Partial::Thinking {
                        thinking: text("thinking"),
                        signature: text("signature"),
                    },
                    Some("redacted_thinking") => Partial::Redacted(text("data")),
                    Some("tool_use") => Partial::Tool {
                        id: text("id"),
                        name: text("name"),
                        json: String::new(),
                    },
                    _ => Partial::Unknown,
                };
                let index = index.unwrap_or(self.blocks.len());
                if self.blocks.len() <= index {
                    self.blocks.resize_with(index + 1, || Partial::Unknown);
                }
                let shown = match &partial {
                    Partial::Text(text) if !text.is_empty() => Some(text.clone()),
                    _ => None,
                };
                self.blocks[index] = partial;
                return Ok(shown);
            }
            "content_block_delta" => {
                let delta = &event["delta"];
                let piece = |field: &str| delta[field].as_str().unwrap_or_default();
                match (
                    index.and_then(|i| self.blocks.get_mut(i)),
                    delta["type"].as_str(),
                ) {
                    (Some(Partial::Text(text)), Some("text_delta")) => {
                        text.push_str(piece("text"));
                        return Ok(Some(piece("text").to_owned()));
                    }
                    (Some(Partial::Thinking { thinking, .. }), Some("thinking_delta")) => {
                        thinking.push_str(piece("thinking"));
                    }
                    (Some(Partial::Thinking { signature, .. }), Some("signature_delta")) => {
                        signature.push_str(piece("signature"));
                    }
                    (Some(Partial::Tool { json, .. }), Some("input_json_delta")) => {
                        json.push_str(piece("partial_json"));
                    }
                    _ => {}
                }
            }
            "content_block_stop" => {
                if let Some(slot) = index.and_then(|i| self.blocks.get_mut(i)) {
                    let done = match std::mem::replace(slot, Partial::Unknown) {
                        Partial::Text(text) => Partial::Done(Block::Text { text }),
                        Partial::Thinking {
                            thinking,
                            signature,
                        } => Partial::Done(Block::Thinking {
                            thinking,
                            signature,
                        }),
                        Partial::Redacted(data) => Partial::Done(Block::RedactedThinking { data }),
                        Partial::Tool { id, name, json } => {
                            let input = if json.trim().is_empty() {
                                Ok(Value::Object(Map::new()))
                            } else {
                                serde_json::from_str::<Value>(&json)
                            };
                            let input = match input {
                                Ok(input @ Value::Object(_)) => input,
                                _ => {
                                    self.message.invalid_input.push(id.clone());
                                    Value::Object(Map::new())
                                }
                            };
                            Partial::Done(Block::ToolUse { id, name, input })
                        }
                        other => other,
                    };
                    *slot = done;
                }
            }
            "message_delta" => {
                self.message.stop_reason = match event["delta"]["stop_reason"].as_str() {
                    Some("max_tokens" | "model_context_window_exceeded") => StopReason::Length,
                    Some("tool_use") => StopReason::ToolUse,
                    Some("refusal") => {
                        return Err(ModelError::new("The model declined this request."));
                    }
                    _ => StopReason::Stop,
                };
                update_usage(&mut self.message.usage, &event["usage"]);
            }
            "message_stop" => self.stopped = true,
            "error" => return Err(super::response_error(None, &event)),
            _ => {}
        }
        Ok(None)
    }

    pub fn stopped(&self) -> bool {
        self.stopped
    }

    pub fn finish(mut self) -> AssistantMessage {
        if !self.stopped {
            return self.fail(ModelError::new(
                "The model response ended early. Try again.",
            ));
        }
        self.message.content = self
            .blocks
            .into_iter()
            .filter_map(|block| match block {
                Partial::Done(block) => Some(block),
                _ => None,
            })
            .collect();
        self.message
    }

    pub fn fail(self, error: ModelError) -> AssistantMessage {
        AssistantMessage {
            stop_reason: StopReason::Error,
            error: Some(error),
            ..self.message
        }
    }

    pub fn abort(self) -> AssistantMessage {
        AssistantMessage {
            stop_reason: StopReason::Aborted,
            ..self.message
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_streamed_tool_call_is_assembled_from_split_chunks() {
        let stream = concat!(
            "event: message_start\n",
            "data: {\"type\":\"message_start\",\"message\":{\"usage\":{\"input_tokens\":12,\"cache_read_input_tokens\":7,\"output_tokens\":1}}}\n\n",
            ": keep-alive comment\n\n",
            "event: ping\ndata: {\"type\":\"ping\"}\n\n",
            "event: content_block_start\n",
            "data: {\"type\":\"content_block_start\",\"index\":0,\"content_block\":{\"type\":\"thinking\",\"thinking\":\"\",\"signature\":\"\"}}\n\n",
            "event: content_block_delta\n",
            "data: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"thinking_delta\",\"thinking\":\"Count rows.\"}}\n\n",
            "event: content_block_delta\n",
            "data: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"signature_delta\",\"signature\":\"c2ln\"}}\n\n",
            "event: content_block_stop\ndata: {\"type\":\"content_block_stop\",\"index\":0}\n\n",
            "event: content_block_start\r\n",
            "data: {\"type\":\"content_block_start\",\"index\":1,\"content_block\":{\"type\":\"text\",\"text\":\"\"}}\r\n\r\n",
            "event: content_block_delta\n",
            "data: {\"type\":\"content_block_delta\",\"index\":1,\"delta\":{\"type\":\"text_delta\",\"text\":\"Checking “calls”\"}}\n\n",
            "event: content_block_stop\ndata: {\"type\":\"content_block_stop\",\"index\":1}\n\n",
            "event: content_block_start\n",
            "data: {\"type\":\"content_block_start\",\"index\":2,\"content_block\":{\"type\":\"tool_use\",\"id\":\"toolu_1\",\"name\":\"query\",\"input\":{}}}\n\n",
            "event: content_block_delta\n",
            "data: {\"type\":\"content_block_delta\",\"index\":2,\"delta\":{\"type\":\"input_json_delta\",\"partial_json\":\"{\\\"sql\\\": \\\"SELECT 6\"}}\n\n",
            "event: content_block_delta\n",
            "data: {\"type\":\"content_block_delta\",\"index\":2,\"delta\":{\"type\":\"input_json_delta\",\"partial_json\":\" * 7\\\", \\\"maxRows\\\": 5}\"}}\n\n",
            "event: content_block_stop\ndata: {\"type\":\"content_block_stop\",\"index\":2}\n\n",
            "event: message_delta\n",
            "data: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"tool_use\"},\"usage\":{\"output_tokens\":40}}\n\n",
            "event: future_event\ndata: {\"type\":\"future_event\"}\n\n",
            "event: message_stop\ndata: {\"type\":\"message_stop\"}\n\n",
        )
        .as_bytes();

        let mut frames = Frames::default();
        let mut acc = Accumulator::default();
        let mut shown = String::new();
        for chunk in stream.chunks(7) {
            frames.push(chunk, |event, data| {
                if let Some(text) = acc.event(event, data).unwrap() {
                    shown.push_str(&text);
                }
            });
        }
        assert!(acc.stopped());
        let message = acc.finish();
        assert_eq!(shown, "Checking “calls”");
        assert_eq!(message.stop_reason, StopReason::ToolUse);
        assert!(message.invalid_input.is_empty());
        assert_eq!(
            message.usage,
            Usage {
                input_tokens: 12,
                output_tokens: 40,
                cache_creation_input_tokens: 0,
                cache_read_input_tokens: 7,
            }
        );
        assert_eq!(
            message.content,
            vec![
                Block::Thinking {
                    thinking: "Count rows.".into(),
                    signature: "c2ln".into()
                },
                Block::Text {
                    text: "Checking “calls”".into()
                },
                Block::ToolUse {
                    id: "toolu_1".into(),
                    name: "query".into(),
                    input: serde_json::json!({"sql": "SELECT 6 * 7", "maxRows": 5}),
                },
            ]
        );

        let mut acc = Accumulator::default();
        let error = acc.event(
            "error",
            r#"{"type":"error","error":{"type":"overloaded_error","message":"Overloaded"}}"#,
        );
        let error = error.unwrap_err();
        assert_eq!(error.kind, "overloaded_error");
        assert_eq!(error.message, "Overloaded");
    }
}
