use mallard_agent_loop::Secret;
use mallard_bill::ask::{AskEvent, TurnEnd};
use mallard_desktop_shell::{
    ask::{bill_agent::BillAsk, conversation::Update},
    sources::accounts::Kind,
};
use serde_json::{Value, json};

use super::{SQL, stack};

pub fn respond(request: &str) -> (u16, String, Vec<u8>) {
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
            assert_eq!(result["name"], "query");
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
                assert_eq!(call["function"]["name"], "query");
                &last("messages")["content"]
            }
            "openai/v1/chat/completions" => &Value::Null,
            _ => panic!("Unexpected path {path}"),
        }
    };
    let (name, input) = if let Some(data) = output.as_str() {
        let read: Value = serde_json::from_str(data).unwrap();
        assert_eq!(read["rows"], json!([[0], [1], [2], [3]]));
        (
            "answer",
            json!({"answer":"Four rows","stepIds":[read["stepId"]]}),
        )
    } else {
        ("query", json!({"sql":SQL}))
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
    let sse: String = events
        .iter()
        .map(|event| format!("data: {event}\n\n"))
        .collect();
    (200, "text/event-stream".into(), sse.into_bytes())
}

fn local_stack() -> String {
    stack::serve(|request| {
        if request.starts_with("POST /api/v2/sqlQueries/execute") && request.contains(SQL) {
            stack::json(200, r#"{"type":"succeeded","queryId":"numbers"}"#)
        } else if request.starts_with("GET /api/v2/sqlQueries/numbers/getResults") {
            (200, "application/octet-stream".into(), stack::arrow(4))
        } else {
            respond(request)
        }
    })
    .0
}

fn ask(url: &str, token: &str, model: &str, data: &str) {
    let app = mallard_foundry::composition();
    let provider = &app.models[0];
    let account = provider.account(Some(url)).unwrap();
    let source = app.connectors[0]
        .open(data, Some(&Secret::new(stack::TOKEN)))
        .unwrap();
    let ask = BillAsk {
        model: provider
            .connect(&account, Secret::new(token), model)
            .unwrap(),
        kind: Kind::FoundryToken,
        agent: format!("Bill (Foundry, {model})"),
        question: format!(
            "Run this query exactly once, then record the answer with its step ID. How many rows were returned? {SQL}"
        ),
    };
    let (host, events) = ask.local(source);
    let mut questions = vec![];
    for turn in 0..2 {
        let mut text = String::new();
        loop {
            match events.recv_blocking().unwrap() {
                Update::Ask(AskEvent::Text(chunk)) => text.push_str(&chunk),
                Update::Ask(AskEvent::TurnEnded { reason, detail }) => {
                    assert_eq!(reason, TurnEnd::Done, "{model}");
                    let detail = detail.unwrap();
                    let answer = detail
                        .journey
                        .answer
                        .unwrap_or_else(|| panic!("{model} didn't record an answer"));
                    if url == data {
                        assert_eq!(text, "Four rows", "{model}");
                        assert_eq!(answer, text);
                    } else {
                        assert!(!text.is_empty() && !answer.is_empty(), "{model}");
                    }
                    assert_eq!(detail.steps.len(), 1, "{model}");
                    assert_eq!(detail.journey.step_ids, [detail.steps[0].started.id]);
                    assert_eq!(detail.steps[0].outcome.row_count, Some(4));
                    questions.push(detail.journey.id);
                    break;
                }
                Update::Rejected(_) | Update::Ask(AskEvent::Stopped(_)) => {
                    panic!("{model} stopped before answering")
                }
                _ => {}
            }
        }
        if turn == 0 {
            host.prompts
                .send_blocking(
                    "Repeat the same query once and record a fresh answer with the new step ID."
                        .into(),
                )
                .unwrap();
        }
    }
    assert_ne!(questions[0], questions[1]);
}

#[test]
fn every_model_answers_and_follows_up_through_the_proxy() {
    let url = local_stack();
    for model in mallard_foundry::composition().models[0].models() {
        ask(&url, stack::TOKEN, model.id, &url);
    }
}

#[test]
#[ignore = "calls the live Foundry model proxy with a synthetic source"]
fn live_bill_with_synthetic_data() {
    let url = std::env::var("FOUNDRY_URL").unwrap();
    let token = std::env::var("FOUNDRY_TOKEN").unwrap();
    let model = std::env::var("MALLARD_ASK_MODEL").unwrap_or_else(|_| {
        mallard_foundry::composition().models[0].models()[0]
            .id
            .to_owned()
    });
    ask(&url, &token, &model, &local_stack());
}
