use std::fmt;

use futures::future::BoxFuture;
use mallard_tools::ToolSpec;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio_util::sync::CancellationToken;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    User,
    Assistant,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Message {
    pub role: Role,
    pub content: Vec<Block>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Block {
    Text {
        text: String,
    },
    #[serde(skip)]
    Replay {
        items: Vec<Value>,
    },
    Thinking {
        thinking: String,
        signature: String,
    },
    RedactedThinking {
        data: String,
    },
    ToolUse {
        id: String,
        name: String,
        input: Value,
    },
    ToolResult {
        tool_use_id: String,
        content: String,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        is_error: bool,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StopReason {
    Stop,
    Length,
    ToolUse,
    Error,
    Aborted,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Usage {
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cache_creation_input_tokens: u64,
    pub cache_read_input_tokens: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AssistantMessage {
    pub content: Vec<Block>,
    pub stop_reason: StopReason,
    pub error: Option<ModelError>,
    pub invalid_input: Vec<String>,
    pub usage: Usage,
}

impl Default for AssistantMessage {
    fn default() -> Self {
        Self {
            content: vec![],
            stop_reason: StopReason::Stop,
            error: None,
            invalid_input: vec![],
            usage: Usage::default(),
        }
    }
}

impl From<ModelError> for AssistantMessage {
    fn from(error: ModelError) -> Self {
        Self {
            stop_reason: StopReason::Error,
            error: Some(error),
            ..Default::default()
        }
    }
}

impl AssistantMessage {
    pub fn tool_calls(&self) -> impl Iterator<Item = (&str, &str, &Value)> {
        self.content.iter().filter_map(|block| match block {
            Block::ToolUse { id, name, input } => Some((id.as_str(), name.as_str(), input)),
            _ => None,
        })
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ModelError {
    pub status: Option<u16>,
    pub kind: String,
    pub code: String,
    pub message: String,
}

impl ModelError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            ..Self::default()
        }
    }

    pub fn spend_limit(&self) -> bool {
        if self.code == "enforced_spend_limit_reached" {
            return true;
        }
        let message = self.message.to_ascii_lowercase();
        matches!(self.status, Some(400 | 429) | None)
            && (message.contains("spend limit")
                || message.contains("spending limit")
                || message.contains("spend cap")
                || (message.contains("api usage limit") && message.contains("reached")))
    }
}

#[derive(Clone)]
pub struct Secret(String);

impl Secret {
    pub fn new(secret: impl Into<String>) -> Self {
        Self(secret.into())
    }

    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret(…)")
    }
}

pub struct Request<'a> {
    pub system: &'a str,
    pub messages: &'a [Message],
    pub tools: &'a [ToolSpec],
}

pub type ModelRef = Box<dyn Model>;
pub type Response<'a> = BoxFuture<'a, AssistantMessage>;

pub trait Model: Send + Sync {
    fn stream<'a>(
        &'a self,
        request: Request<'a>,
        on_text: &'a mut (dyn FnMut(&str) + Send),
        cancel: &'a CancellationToken,
    ) -> Response<'a>;
}
