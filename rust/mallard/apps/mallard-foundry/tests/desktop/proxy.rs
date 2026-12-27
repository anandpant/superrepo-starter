use mallard_agent_loop::Secret;
use mallard_bill::ask::{AskEvent, TurnEnd};
use mallard_desktop_shell::{
    ask::{bill_agent::BillAsk, conversation::Update},
    sources::accounts::Kind,
};

use super::{
    fixture::{SQL, local_stack},
    stack,
};

fn ask(url: &str, token: &str, model: &str, data: &str) {
    let app = mallard_foundry::composition();
    let provider = &app.models[0];
    let account = provider.account(Some(url)).unwrap();
    let source = app.connectors[0]
        .open(data, Some(&Secret::new(stack::TOKEN)))
        .unwrap();
    let first = format!(
        "Run this query exactly once, then record the answer with its step ID. How many rows were returned? {SQL}"
    );
    let follow_up = "Repeat the same query once and record a fresh answer with the new step ID.";
    let ask = BillAsk {
        model: provider
            .connect(&account, Secret::new(token), model)
            .unwrap(),
        kind: Kind::FoundryToken,
        agent: format!("Bill (Foundry, {model})"),
        question: first.clone(),
    };
    let (host, events) = ask.local(source);
    let mut questions = vec![];
    for question in [first.as_str(), follow_up] {
        let mut text = String::new();
        loop {
            match events.recv_blocking().unwrap() {
                Update::Ask(AskEvent::Text(chunk)) => text.push_str(&chunk),
                Update::Ask(AskEvent::TurnEnded { reason, detail }) => {
                    assert_eq!(reason, TurnEnd::Done, "{model}");
                    let detail = detail.unwrap();
                    assert_eq!(detail.journey.question, question);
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
        if question == first {
            host.prompts.send_blocking(follow_up.into()).unwrap();
        }
    }
    assert_ne!(questions[0], questions[1]);
}

#[test]
fn every_model_answers_and_follows_up_through_the_proxy() {
    let (url, requests) = local_stack();
    for model in mallard_foundry::composition().models[0].models() {
        ask(&url, stack::TOKEN, model.id, &url);
        let calls = std::mem::take(&mut *requests.lock().unwrap());
        let count = |prefix: &str| calls.iter().filter(|call| call.starts_with(prefix)).count();
        assert_eq!(
            count("GET /api/v2/filesystem/resources/"),
            1,
            "{}",
            model.id
        );
        assert_eq!(count("GET /api/v2/datasets/"), 1, "{}", model.id);
        assert_eq!(count("POST /api/v2/sqlQueries/execute"), 2, "{}", model.id);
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
    ask(&url, &token, &model, &local_stack().0);
}
