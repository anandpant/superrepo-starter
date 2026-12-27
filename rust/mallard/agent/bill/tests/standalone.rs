#[path = "../test-support/foundry.rs"]
mod fixture;

use std::sync::Arc;

use fixture::{SQL, local_stack, stack};
use mallard_agent_loop::{CancellationToken, Secret};
use mallard_bill::Bill;
use mallard_source_foundry::Foundry;

fn session(url: &str) -> Bill {
    let source = Foundry::new(url, stack::TOKEN).unwrap();
    let model =
        mallard_model_foundry::connect(url, Secret::new(stack::TOKEN), "gemini-4-neon").unwrap();
    Bill::new(model, Arc::new(source))
}

#[test]
fn addresses_with_credentials_are_rejected_before_connecting() {
    for address in ["https://name:password@stack.example", "name@stack.example"] {
        assert!(Foundry::new(address, stack::TOKEN).is_err());
        assert!(
            mallard_model_foundry::connect(address, Secret::new(stack::TOKEN), "gemini-4-neon")
                .is_err()
        );
    }
}

#[tokio::test]
async fn follow_ups_share_schema_and_history_but_cite_new_reads() {
    let (url, requests) = local_stack();
    let mut bill = session(&format!("{url}/workspace/dataset?view=preview#data"));
    let mut steps = Vec::new();
    for question in [
        format!("How many rows were returned? {SQL}"),
        "Repeat the same query once and cite the new read.".to_owned(),
    ] {
        let answer = bill.ask(question, &CancellationToken::new()).await.unwrap();
        assert_eq!(answer.text, "Four rows");
        let detail = answer.detail;
        assert_eq!(detail.steps.len(), 1);
        let step = &detail.steps[0];
        assert_eq!(step.started.sql, SQL);
        assert_eq!(step.outcome.row_count, Some(4));
        assert_eq!(detail.journey.step_ids, [step.started.id]);
        steps.push(step.started.id);
    }
    assert_ne!(steps[0], steps[1]);
    let requests = requests.lock().unwrap();
    let count = |prefix: &str| requests.iter().filter(|r| r.starts_with(prefix)).count();
    assert_eq!(count("GET /api/v2/datasets/"), 1);
    assert_eq!(count("POST /api/v2/sqlQueries/execute"), 2);
}

#[tokio::test]
async fn a_cancelled_question_does_not_leak_into_the_next_turn() {
    let (url, requests) = local_stack();
    let mut bill = session(&url);
    let stop = CancellationToken::new();
    stop.cancel();
    assert!(bill.ask("Withdraw this question", &stop).await.is_err());
    assert!(requests.lock().unwrap().is_empty());
    bill.ask(
        format!("How many rows were returned? {SQL}"),
        &CancellationToken::new(),
    )
    .await
    .unwrap();
    assert!(
        !requests
            .lock()
            .unwrap()
            .iter()
            .any(|r| r.contains("Withdraw this question"))
    );
}

struct Paused(mallard_agent_loop::ModelRef);

impl mallard_agent_loop::Model for Paused {
    fn stream<'a>(
        &'a self,
        request: mallard_agent_loop::model::Request<'a>,
        on_text: &'a mut (dyn FnMut(&str) + Send),
        cancel: &'a CancellationToken,
    ) -> mallard_agent_loop::model::Response<'a> {
        use mallard_agent_loop::model::Block;
        if let Some(Block::Text { text }) = request.messages.last().and_then(|m| m.content.last())
            && text == "Abandon this read"
        {
            return Box::pin(std::future::pending());
        }
        self.0.stream(request, on_text, cancel)
    }
}

#[tokio::test]
async fn dropping_a_turn_preserves_only_completed_history() {
    let (url, requests) = local_stack();
    let source = Foundry::new(&url, stack::TOKEN).unwrap();
    let model =
        mallard_model_foundry::connect(&url, Secret::new(stack::TOKEN), "gemini-4-neon").unwrap();
    let mut bill = Bill::new(Box::new(Paused(model)), Arc::new(source));
    let cancel = CancellationToken::new();
    bill.ask(format!("How many rows were returned? {SQL}"), &cancel)
        .await
        .unwrap();
    tokio::select! {
        biased;
        _ = bill.ask("Abandon this read", &cancel) => panic!("the stream was never resumed"),
        _ = std::future::ready(()) => {}
    }
    let reply = bill.ask("Repeat the same query.", &cancel).await.unwrap();
    assert_eq!(reply.text, "Four rows");
    assert!(
        !requests
            .lock()
            .unwrap()
            .iter()
            .any(|r| r.contains("Abandon this read"))
    );
}
