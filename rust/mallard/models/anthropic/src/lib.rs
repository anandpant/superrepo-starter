mod sse;

use mallard_agent_loop::{
    CancellationToken, Model,
    model::{Request, Response},
};
use mallard_model_http::Client;
use serde_json::{Value, json};

pub struct Anthropic {
    client: Client,
    model: String,
}

impl Anthropic {
    pub fn new(client: Client, model: &str) -> Self {
        Self {
            client,
            model: model.into(),
        }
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
            "model": self.model,
            "max_tokens": 16_384,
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
}

impl Model for Anthropic {
    fn stream<'a>(
        &'a self,
        request: Request<'a>,
        on_text: &'a mut (dyn FnMut(&str) + Send),
        cancel: &'a CancellationToken,
    ) -> Response<'a> {
        let post = self
            .client
            .post("v1/messages", &self.body(&request))
            .header("anthropic-version", "2023-06-01");
        Box::pin(
            self.client
                .stream(post, sse::Accumulator::default(), on_text, cancel),
        )
    }
}
