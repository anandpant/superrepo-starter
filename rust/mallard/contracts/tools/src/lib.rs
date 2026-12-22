use std::future::Future;

use serde_json::Value;

#[derive(Debug, Clone)]
pub struct ToolSpec {
    pub name: &'static str,
    pub description: &'static str,
    pub input_schema: Value,
}

pub struct ToolOutput {
    pub content: String,
    pub is_error: bool,
    pub finish: bool,
}

impl ToolOutput {
    pub fn ok(content: impl Into<String>) -> Self {
        Self {
            content: content.into(),
            is_error: false,
            finish: false,
        }
    }

    pub fn error(content: impl Into<String>) -> Self {
        Self {
            content: content.into(),
            is_error: true,
            finish: false,
        }
    }
}

pub trait Tools {
    fn specs(&self) -> Vec<ToolSpec>;

    fn title(&self, name: &str, input: &Value) -> String {
        let _ = input;
        name.to_owned()
    }

    fn call(&self, name: &str, input: Value) -> impl Future<Output = ToolOutput>;
}
