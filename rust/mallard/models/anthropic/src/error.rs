use mallard_agent_loop::ModelError;
use serde_json::Value;

pub fn response_error(status: Option<u16>, body: &Value) -> ModelError {
    let error = &body["error"];
    let text = |value: &Value| value.as_str().unwrap_or_default().to_owned();
    if body["errorName"].is_string() {
        return ModelError {
            status,
            kind: text(&body["errorName"]),
            code: text(&body["errorCode"]),
            message: text(&body["parameters"]["message"]),
        };
    }
    ModelError {
        status,
        kind: text(&error["type"]),
        code: text(&error["details"]["error_code"]),
        message: text(&error["message"]),
    }
}
