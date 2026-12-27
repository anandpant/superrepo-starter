use futures::executor::block_on;
use mallard_agent_loop::{
    Agent, CancellationToken, Event, Model, Outcome,
    model::{AssistantMessage, Block, Request, Response, StopReason},
};
use mallard_tools::{ToolOutput, ToolSpec, Tools};
use serde_json::Value;

struct Reply(AssistantMessage);

impl Model for Reply {
    fn stream<'a>(
        &'a self,
        _: Request<'a>,
        emit: &'a mut (dyn FnMut(&str) + Send),
        _: &'a CancellationToken,
    ) -> Response<'a> {
        Box::pin(async move {
            for block in &self.0.content {
                if let Block::Text { text } = block {
                    emit(text);
                }
            }
            self.0.clone()
        })
    }
}

struct Recorder;

impl Tools for Recorder {
    fn specs(&self) -> Vec<ToolSpec> {
        Vec::new()
    }

    async fn call(&self, name: &str, _: Value) -> ToolOutput {
        let mut result = ToolOutput::ok("done");
        if name == "answer" {
            result.answer = Some("42".into());
        }
        result
    }
}

fn tool(name: &str) -> Block {
    Block::ToolUse {
        id: "step".into(),
        name: name.into(),
        input: serde_json::json!({}),
    }
}

fn run(stop_reason: StopReason, content: Vec<Block>) -> (Outcome, String, usize) {
    let model = Reply(AssistantMessage {
        stop_reason,
        content,
        ..Default::default()
    });
    let mut agent = Agent::new(Box::new(model), Recorder);
    let mut shown = String::new();
    let outcome = block_on(agent.run(
        "",
        "Total?",
        &mut |event| {
            if let Event::Text(text) = event {
                shown.push_str(&text);
            }
        },
        &CancellationToken::new(),
    ));
    (outcome, shown, agent.messages().len())
}

#[test]
fn a_progress_message_does_not_hide_the_answer_or_duplicate_it() {
    for (prefix, expected) in [
        ("Checking the result.", "Checking the result.\n\n42"),
        ("42", "42"),
        ("Checking.\n\n42", "Checking.\n\n42"),
        ("142", "142\n\n42"),
    ] {
        let (outcome, shown, _) = run(
            StopReason::ToolUse,
            vec![
                Block::Text {
                    text: prefix.into(),
                },
                tool("answer"),
            ],
        );
        assert_eq!(outcome, Outcome::Finished);
        assert_eq!(shown, expected);
    }
}

#[test]
fn incomplete_turns_are_left_out_of_the_next_request() {
    let (outcome, _, count) = run(
        StopReason::Length,
        vec![Block::Text {
            text: "partial".into(),
        }],
    );
    assert_eq!(outcome, Outcome::Length);
    assert_eq!(count, 0);
    let (outcome, _, count) = run(StopReason::ToolUse, vec![tool("query")]);
    assert_eq!(outcome, Outcome::TurnLimit);
    assert_eq!(count, 0);
}
