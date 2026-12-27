#[path = "../../../sources/foundry/test-support/stack.rs"]
pub mod stack;

use serde_json::{Value, json};

pub const SQL: &str = "SELECT * FROM `/Demo/numbers` LIMIT 4";

fn respond(request: &str, sql: &str) -> (u16, String, Vec<u8>) {
    let mut parts = request.splitn(3, ' ');
    assert_eq!(parts.next(), Some("POST"));
    let path = parts
        .next()
        .unwrap()
        .strip_prefix("/api/v2/llm/proxy/")
        .unwrap();
    let body: Value = serde_json::from_str(parts.next().unwrap()).unwrap();
    let last = |field: &str| body[field].as_array().unwrap().last().unwrap();
    if request.contains("Repeat the same query") {
        assert!(request.contains("How many rows were returned?"));
        assert!(request.contains("Four rows"));
    }
    let tools = body["tools"].as_array().unwrap();
    let google = path.starts_with("google/v1/models/ri.language-model-service..language-model.");
    let instructions = match path {
        "anthropic/v1/messages" => &body["system"][0]["text"],
        "openai/v1/responses" | "xai/v1/responses" => &body["input"][0]["content"][0]["text"],
        "openai/v1/chat/completions" => &body["messages"][0]["content"],
        _ if google => &body["systemInstruction"]["parts"][0]["text"],
        _ => panic!("Unexpected path {path}"),
    };
    let instructions = instructions.as_str().unwrap();
    assert!(
        instructions.contains("DATE '"),
        "No calendar date for {path}"
    );
    let output = if google {
        assert!(path.ends_with(":streamGenerateContent?alt=sse"));
        if path.ends_with(".gemini-4-neon:streamGenerateContent?alt=sse") {
            assert_eq!(
                body["generationConfig"]["thinkingConfig"]["thinkingLevel"],
                "XHIGH"
            );
        } else {
            assert!(body["generationConfig"]["thinkingConfig"].is_null());
        }
        assert_eq!(
            tools[0]["functionDeclarations"].as_array().unwrap().len(),
            4
        );
        let result = &last("contents")["parts"][0]["functionResponse"];
        if !result.is_null() {
            let contents = body["contents"].as_array().unwrap();
            assert_eq!(
                contents[contents.len() - 2]["parts"][0]["thoughtSignature"],
                "signed"
            );
            assert!(matches!(result["name"].as_str(), Some("context" | "query")));
            assert!(result.get("id").is_none());
        }
        &result["response"]["output"]
    } else {
        assert_eq!(tools.len(), 4);
        assert!(
            body["model"]
                .as_str()
                .unwrap()
                .starts_with("ri.language-model-service..language-model.")
        );
        assert_eq!(body["stream"], true);
        match path {
            "anthropic/v1/messages" => {
                let content = last("messages")["content"]
                    .as_array()
                    .unwrap()
                    .last()
                    .unwrap();
                &content["content"]
            }
            "openai/v1/responses" | "xai/v1/responses" => {
                assert_eq!(body["store"], false);
                assert_eq!(tools[0]["strict"], false);
                let input = body["input"].as_array().unwrap();
                if last("input")["type"] == "function_call_output" {
                    assert_eq!(input[input.len() - 2]["call_id"], last("input")["call_id"]);
                    assert_eq!(input[input.len() - 3]["encrypted_content"], "opaque");
                }
                &last("input")["output"]
            }
            "openai/v1/chat/completions" if last("messages")["role"] == "tool" => {
                let messages = body["messages"].as_array().unwrap();
                let call = &messages[messages.len() - 2]["tool_calls"][0];
                assert_eq!(call["id"], last("messages")["tool_call_id"]);
                assert!(matches!(
                    call["function"]["name"].as_str(),
                    Some("context" | "query")
                ));
                &last("messages")["content"]
            }
            "openai/v1/chat/completions" => &Value::Null,
            _ => panic!("Unexpected path {path}"),
        }
    };
    let (name, input) = if let Some(data) = output.as_str() {
        let read: Value = serde_json::from_str(data).unwrap();
        if read["table"].is_string() {
            assert_eq!(read["table"], "`/Demo/numbers`");
            assert_eq!(read["columns"][0]["name"], "n");
            ("query", json!({"sql":sql}))
        } else {
            assert_eq!(read["rows"], json!([[0], [1], [2], [3]]));
            (
                "answer",
                json!({"answer":"Four rows","stepIds":[read["stepId"]]}),
            )
        }
    } else {
        ("context", json!({"path":"/Demo/numbers"}))
    };
    let id = format!("{name}-{}", request.len());
    let args = input.to_string();
    let mut events = match path {
        "anthropic/v1/messages" => vec![
            json!({"type":"content_block_start","index":0,"content_block":{"type":"tool_use","id":id,"name":name}}),
            json!({"type":"content_block_delta","index":0,"delta":{"type":"input_json_delta","partial_json":args}}),
            json!({"type":"content_block_stop","index":0}),
            json!({"type":"message_delta","delta":{"stop_reason":"tool_use"}}),
            json!({"type":"message_stop"}),
        ],
        "openai/v1/responses" | "xai/v1/responses" => vec![
            json!({"type":"response.completed","response":{"status":"completed","output":[
                {"type":"reasoning","summary":[],"encrypted_content":"opaque","id":"reason"},
                {"type":"function_call","call_id":id,"name":name,"arguments":args}
            ]}}),
        ],
        "openai/v1/chat/completions" => vec![
            json!({"choices":[{"delta":{"tool_calls":[{"index":0,"id":id,"function":{"name":name,"arguments":&args[..4]}}]}}]}),
            json!({"choices":[{"delta":{"tool_calls":[{"index":0,"function":{"arguments":&args[4..]}}]},"finish_reason":"tool_calls"}]}),
            json!({"choices":[],"usage":{"completion_tokens":20}}),
        ],
        _ => vec![json!({"candidates":[{"content":{"parts":[
            {"thoughtSignature":"signed","functionCall":{"name":name,"args":input}}
        ]},"finishReason":"STOP"}]})],
    };
    if name == "answer" && path.ends_with("/responses") {
        events.insert(
            0,
            json!({"type":"response.output_text.delta","delta":"Four rows"}),
        );
        events.last_mut().unwrap()["response"]["output"].as_array_mut().unwrap().insert(
            0, json!({"type":"message","role":"assistant","content":[{"type":"output_text","text":"Four rows"}]})
        );
    }
    if body["model"]
        .as_str()
        .is_some_and(|rid| rid.ends_with(".deepseek-v3-2"))
    {
        assert!(!request.contains("DSML"));
        events.splice(
            0..0,
            [
                json!({"choices":[{"delta":{"content":"I'll use a tool.\n\n<｜DS"}}]}),
                json!({"choices":[{"delta":{"content":"ML｜function_calls"}}]}),
            ],
        );
    }
    let sse: String = events
        .iter()
        .map(|event| format!("data: {event}\n\n"))
        .collect();
    (200, "text/event-stream".into(), sse.into_bytes())
}

pub fn local_stack() -> (String, stack::Seen) {
    stack::serve(|request| numbers(request, SQL))
}

pub fn numbers(request: &str, sql: &str) -> (u16, String, Vec<u8>) {
    if request.starts_with("GET /api/v2/filesystem/resources/getByPath?path=%2FDemo%2Fnumbers") {
        stack::json(
            200,
            r#"{"rid":"numbers","type":"FOUNDRY_DATASET","displayName":"numbers","path":"/Demo/numbers"}"#,
        )
    } else if request.starts_with("GET /api/v2/datasets/numbers/getSchema") {
        stack::json(
            200,
            r#"{"schema":{"fieldSchemaList":[{"name":"n","type":"LONG"}]}}"#,
        )
    } else if request.starts_with("POST /api/v2/sqlQueries/execute") && request.contains(sql) {
        stack::json(200, r#"{"type":"succeeded","queryId":"numbers"}"#)
    } else if request.starts_with("GET /api/v2/sqlQueries/numbers/getResults") {
        (
            200,
            "application/octet-stream".into(),
            stack::arrow([("n", 0..4)]),
        )
    } else if request.starts_with("POST /api/v2/llm/proxy/") {
        respond(request, sql)
    } else {
        stack::json(404, r#"{"errorName":"NotFound"}"#)
    }
}
