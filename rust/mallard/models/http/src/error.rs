use mallard_agent_loop::ModelError;
use serde_json::Value;

const ERROR_LIMIT: usize = 64 << 10;

pub(super) async fn body(mut response: reqwest::Response) -> Option<Value> {
    if response
        .content_length()
        .is_some_and(|n| n > ERROR_LIMIT as u64)
    {
        return None;
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.ok()? {
        if bytes.len() + chunk.len() > ERROR_LIMIT {
            return None;
        }
        bytes.extend_from_slice(&chunk);
    }
    serde_json::from_slice(&bytes).ok()
}

pub fn response_error(status: Option<u16>, body: &Value) -> ModelError {
    let text = |fields: &[&Value]| {
        fields
            .iter()
            .filter_map(|v| v.as_str())
            .find(|value| !value.trim().is_empty())
            .unwrap_or_default()
            .to_owned()
    };
    let mut error = if body["errorName"].is_string() {
        ModelError {
            status,
            kind: text(&[&body["errorName"]]),
            code: text(&[&body["errorCode"]]),
            message: text(&[
                &body["parameters"]["message"],
                &body["parameters"]["errorMessage"],
                &body["errorDescription"],
            ]),
        }
    } else {
        let error = body.get("error").unwrap_or(body);
        ModelError {
            status,
            kind: text(&[&error["type"], &error["status"]]),
            code: text(&[&error["details"]["error_code"], &error["code"]]),
            message: text(&[&error["message"], error]),
        }
    };
    if error.message.is_empty() {
        error.message = match status {
            Some(401) => "The model service rejected the credentials (HTTP 401). Update your token or API key.".into(),
            Some(code) => format!("The model service returned HTTP {code}."),
            None => "The model service reported an error without details.".into(),
        };
    }
    error
}
