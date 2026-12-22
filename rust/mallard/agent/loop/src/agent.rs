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
    system: String,
    messages: Vec<Message>,
}

impl<T: Tools> Agent<T> {
    pub fn new(model: ModelRef, system: impl Into<String>, tools: T) -> Self {
        Self {
            model,
            specs: tools.specs(),
            tools,
            system: system.into(),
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
        prompt: &str,
        on: &mut (dyn FnMut(Event) + Send),
        cancel: &CancellationToken,
    ) -> Outcome {
        self.push_user(vec![Block::Text {
            text: prompt.to_owned(),
        }]);
        for _ in 0..MAX_TURNS {
            let reply = self
                .model
                .stream(
                    Request {
                        system: &self.system,
                        messages: &self.messages,
                        tools: &self.specs,
                    },
                    &mut |text| on(Event::Text(text.to_owned())),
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
                self.push_user(
                    calls
                        .iter()
                        .map(|(id, ..)| Block::ToolResult {
                            tool_use_id: id.clone(),
                            content: "Cancelled by the user.".into(),
                            is_error: true,
                        })
                        .collect(),
                );
                return Outcome::Aborted;
            };
            let mut finished = false;
            let mut results = Vec::with_capacity(calls.len());
            for ((id, ..), output) in calls.into_iter().zip(outputs) {
                on(Event::ToolFinished {
                    id: id.clone(),
                    ok: !output.is_error,
                });
                finished |= output.finish && !output.is_error;
                results.push(Block::ToolResult {
                    tool_use_id: id,
                    content: output.content,
                    is_error: output.is_error,
                });
            }
            self.push_user(results);
            if finished {
                return Outcome::Finished;
            }
        }
        Outcome::TurnLimit
    }
}
