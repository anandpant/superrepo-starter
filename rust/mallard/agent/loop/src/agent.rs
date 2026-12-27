use std::mem::DropGuard;

use serde_json::Value;
use tokio_util::sync::CancellationToken;

use crate::model::{Block, Message, ModelError, ModelRef, Request, Role, StopReason};
use mallard_tools::{ToolOutput, ToolSpec, Tools};

const MAX_TURNS: usize = 24;

pub enum Event {
    Text(String),
    ToolStarted {
        id: String,
        title: String,
        input: Value,
    },
    AnswerRecorded {
        id: String,
    },
    ToolFinished {
        id: String,
        ok: bool,
    },
}

#[derive(Debug, PartialEq)]
pub enum Outcome {
    Finished,
    Replied,
    Length,
    TurnLimit,
    Aborted,
    Failed(ModelError),
}

pub struct Agent<T> {
    model: ModelRef,
    tools: T,
    specs: Vec<ToolSpec>,
    messages: Vec<Message>,
}

impl<T: Tools> Agent<T> {
    pub fn new(model: ModelRef, tools: T) -> Self {
        Self {
            model,
            specs: tools.specs(),
            tools,
            messages: vec![],
        }
    }

    pub fn tools(&self) -> &T {
        &self.tools
    }

    pub fn messages(&self) -> &[Message] {
        &self.messages
    }

    fn push_user(&mut self, mut content: Vec<Block>) {
        match self.messages.last_mut() {
            Some(Message {
                role: Role::User,
                content: last,
            }) => last.append(&mut content),
            _ => self.messages.push(Message {
                role: Role::User,
                content,
            }),
        }
    }

    pub async fn run(
        &mut self,
        system: &str,
        prompt: &str,
        on: &mut (dyn FnMut(Event) + Send),
        cancel: &CancellationToken,
    ) -> Outcome {
        if cancel.is_cancelled() {
            return Outcome::Aborted;
        }
        let count = self.messages.len();
        let tail = self
            .messages
            .last()
            .map_or(0, |message| message.content.len());
        let mut turn = DropGuard::new(self, |agent| {
            agent.messages.truncate(count);
            if let Some(last) = agent.messages.last_mut() {
                last.content.truncate(tail);
            }
        });
        let outcome = turn.respond(system, prompt, on, cancel).await;
        if matches!(outcome, Outcome::Finished | Outcome::Replied) {
            DropGuard::dismiss(turn);
        }
        outcome
    }

    async fn respond(
        &mut self,
        system: &str,
        prompt: &str,
        on: &mut (dyn FnMut(Event) + Send),
        cancel: &CancellationToken,
    ) -> Outcome {
        self.push_user(vec![Block::Text {
            text: prompt.to_owned(),
        }]);
        for _ in 0..MAX_TURNS {
            let mut streamed = String::new();
            let reply = self
                .model
                .stream(
                    Request {
                        system,
                        messages: &self.messages,
                        tools: &self.specs,
                    },
                    &mut |text| {
                        streamed.push_str(text);
                        on(Event::Text(text.to_owned()));
                    },
                    cancel,
                )
                .await;
            match reply.stop_reason {
                StopReason::Aborted => return Outcome::Aborted,
                StopReason::Error => {
                    return Outcome::Failed(reply.error.unwrap_or_default());
                }
                _ => {}
            }
            let calls: Vec<(String, String, Value)> = reply
                .tool_calls()
                .map(|(id, name, input)| (id.to_owned(), name.to_owned(), input.clone()))
                .collect();
            let truncated = reply.stop_reason == StopReason::Length;
            if !reply.content.is_empty() {
                self.messages.push(Message {
                    role: Role::Assistant,
                    content: reply.content,
                });
            }
            if calls.is_empty() {
                return if truncated {
                    Outcome::Length
                } else {
                    Outcome::Replied
                };
            }
            for (id, name, input) in &calls {
                on(Event::ToolStarted {
                    id: id.clone(),
                    title: self.tools.title(name, input),
                    input: input.clone(),
                });
            }
            let tools = &self.tools;
            let run = futures::future::join_all(calls.iter().map(|(id, name, input)| {
                let invalid = reply.invalid_input.contains(id);
                async move {
                    if truncated {
                        ToolOutput::error("Your reply reached the output limit before this call was complete. Issue the call again.")
                    } else if invalid {
                        ToolOutput::error("The arguments weren't valid JSON. Issue the call again.")
                    } else {
                        tools.call(name, input.clone()).await
                    }
                }
            }));
            let outputs = tokio::select! {
                biased;
                _ = cancel.cancelled() => None,
                outputs = run => Some(outputs),
            };
            let Some(outputs) = outputs else {
                return Outcome::Aborted;
            };
            let mut answer = None;
            let mut results = Vec::with_capacity(calls.len());
            for ((id, ..), output) in calls.into_iter().zip(outputs) {
                on(if output.answer.is_some() && !output.is_error {
                    Event::AnswerRecorded { id: id.clone() }
                } else {
                    Event::ToolFinished {
                        id: id.clone(),
                        ok: !output.is_error,
                    }
                });
                answer = answer.or(output.answer);
                results.push(Block::ToolResult {
                    tool_use_id: id,
                    content: output.content,
                    is_error: output.is_error,
                });
            }
            self.push_user(results);
            if let Some(answer) = answer {
                let shown = streamed.trim();
                if shown.is_empty() {
                    on(Event::Text(answer));
                } else if !shown
                    .strip_suffix(answer.trim())
                    .is_some_and(|before| before.is_empty() || before.ends_with('\n'))
                {
                    on(Event::Text(format!("\n\n{answer}")));
                }
                return Outcome::Finished;
            }
        }
        Outcome::TurnLimit
    }
}
