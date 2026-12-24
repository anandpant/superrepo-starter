use mallard_agent_loop::ModelError;
use serde_json::Value;

pub fn response_error(status: Option<u16>, body: &Value) -> ModelError {
    let text = |fields: &[&Value]| {
        fields
            .iter()
            .find_map(|v| v.as_str())
            .unwrap_or_default()
            .to_owned()
    };
    if body["errorName"].is_string() {
        return ModelError {
            status,
            kind: text(&[&body["errorName"]]),
            code: text(&[&body["errorCode"]]),
            message: text(&[
                &body["parameters"]["message"],
                &body["parameters"]["errorMessage"],
                &body["errorDescription"],
            ]),
        };
    }
    let error = body.get("error").unwrap_or(body);
    ModelError {
        status,
        kind: text(&[&error["type"], &error["status"]]),
        code: text(&[&error["details"]["error_code"], &error["code"]]),
        message: text(&[&error["message"], error]),
    }
}
