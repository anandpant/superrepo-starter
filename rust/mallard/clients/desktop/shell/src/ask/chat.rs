use std::collections::HashMap;

use gpui_kit::{
    component::{
        input::{InputEvent, InputState, TextareaState},
        message_scroller::MessageScrollerState,
    },
    *,
};
use mallard_agent_loop::Secret;
use mallard_bill::ask::ToolState;
use mallard_journey::{StartedStep, StepOutcome};
use serde_json::Value;
use uuid::Uuid;

use super::{
    agents::{AgentChoice, Readiness},
    api_key::KeyForm,
    conversation::{Host, Permission, Progress},
    panel::{AskPanel, AskPanelEvent},
    rejection::Rejection,
};
use crate::{
    composition::composition, notebook::StepChange, sources::accounts::Account,
    workbench::sql_display::Sql,
};

pub(super) enum Message {
    User(String),
    Agent(String),
    Tool {
        id: String,
        title: String,
        state: ToolState,
        journey: Option<Uuid>,
        reads: Vec<Sql>,
        open: bool,
    },
}

pub(super) struct Recorded {
    pub(super) id: Uuid,
    pub(super) number: i32,
    pub(super) sql: String,
    pub(super) outcome: StepOutcome,
}

impl Recorded {
    fn new(step: &StartedStep, outcome: StepOutcome) -> Self {
        Self {
            id: step.id,
            number: step.step,
            sql: step.sql.clone(),
            outcome,
        }
    }
}

fn reads(input: &Value) -> Vec<Sql> {
    [input, &input["arguments"], &input["input"]]
        .into_iter()
        .map(|args| match (&args["sql"], args["queries"].as_array()) {
            (Value::String(sql), _) => vec![Sql::new(sql.clone())],
            (_, Some(queries)) => queries
                .iter()
                .filter_map(|q| q["sql"].as_str())
                .map(|sql| Sql::new(sql.to_owned()))
                .collect(),
            _ => vec![],
        })
        .find(|reads| !reads.is_empty())
        .unwrap_or_default()
}

pub(crate) struct Chat {
    pub(super) input: Entity<TextareaState>,
    pub(super) command: Entity<InputState>,
    pub(super) messages: Vec<Message>,
    pub(super) permissions: Vec<Permission>,
    pub(super) rejection: Option<Rejection>,
    pub(super) notice: Option<String>,
    pub(super) installing: Option<Progress>,
    pub(super) secrets: HashMap<Account, Secret>,
    pub(super) key: Option<KeyForm>,
    pub(super) readiness: HashMap<AgentChoice, Readiness>,
    _check: Task<()>,
    pub(super) host: Option<Host>,
    pub(super) updates: Option<Task<()>>,
    pub(super) starting: Option<Task<()>>,
    pub(super) busy: bool,
    pub(super) journey: Option<Uuid>,
    pub(super) recorded: HashMap<Uuid, Vec<Recorded>>,
    pub(super) transcript: Entity<MessageScrollerState>,
    _inputs: [Subscription; 2],
}

impl Chat {
    pub(super) fn new(
        choice: &AgentChoice,
        draft: SharedString,
        window: &mut Window,
        cx: &mut Context<AskPanel>,
    ) -> Self {
        let input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .default_value(draft)
                .auto_grow(2, 6)
                .submit_on_enter(true)
                .placeholder("Ask about your data…")
        });
        let cmd = match choice {
            AgentChoice::Custom(cmd) => cmd.as_str(),
            _ => "",
        };
        let command = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Executable and arguments")
                .default_value(cmd.to_owned())
        });
        let question_events =
            cx.subscribe_in(&input, window, |this, _, event, window, cx| match event {
                InputEvent::PressEnter {
                    shift: false,
                    secondary: false,
                } => this.send_question(window, cx),
                InputEvent::Change => cx.notify(),
                _ => {}
            });
        let command_events = cx.subscribe_in(&command, window, |this, field, event, window, cx| {
            if let AgentChoice::Custom(command) = &mut this.agent {
                match event {
                    InputEvent::Change => {
                        *command = field.read(cx).value().to_string();
                        if let Some(ask) = &mut this.chat {
                            ask.notice = None;
                        }
                        cx.emit(AskPanelEvent::Changed);
                        cx.notify();
                    }
                    InputEvent::PressEnter { .. } => {
                        if let Some(ask) = &this.chat {
                            ask.input.focus_handle(cx).focus(window, cx);
                        }
                    }
                    _ => {}
                }
            }
        });
        let (found, checked) = async_channel::bounded(1);
        if let Some(agents) = composition(cx).agents.clone() {
            std::thread::spawn(move || {
                let readiness: Vec<_> = agents
                    .choices()
                    .iter()
                    .map(|agent| (agent.clone(), agents.readiness(agent)))
                    .collect();
                _ = found.send_blocking(readiness);
            });
        }
        let check = cx.spawn(async move |this, cx| {
            if let Ok(readiness) = checked.recv().await {
                _ = this.update(cx, |this, cx| {
                    if let Some(ask) = &mut this.chat {
                        for (agent, checked) in readiness {
                            ask.readiness.entry(agent).or_insert(checked);
                        }
                        cx.notify();
                    }
                });
            }
        });
        Self {
            input,
            command,
            messages: vec![],
            permissions: vec![],
            notice: None,
            rejection: None,
            installing: None,
            secrets: HashMap::new(),
            key: None,
            readiness: HashMap::new(),
            _check: check,
            host: None,
            updates: None,
            starting: None,
            busy: false,
            journey: None,
            recorded: HashMap::new(),
            transcript: cx.new(|cx| MessageScrollerState::new(0, cx)),
            _inputs: [question_events, command_events],
        }
    }

    pub(super) fn tool_index(&self, id: &str) -> Option<usize> {
        self.messages.iter().rposition(|m| {
            matches!(m, Message::Tool { id: key, journey, .. } if key == id && *journey == self.journey)
        })
    }

    pub(super) fn tool(
        &mut self,
        id: String,
        title: Option<String>,
        input: Option<Value>,
        state: Option<ToolState>,
    ) -> usize {
        let found = input.as_ref().map(reads).unwrap_or_default();
        if let Some(ix) = self.tool_index(&id)
            && let Message::Tool {
                title: name,
                state: known,
                reads,
                ..
            } = &mut self.messages[ix]
        {
            if let Some(title) = title {
                *name = title;
            }
            if let Some(state) = state {
                *known = state;
            }
            if !found.is_empty() {
                *reads = found;
            }
            return ix;
        }
        self.messages.push(Message::Tool {
            title: title.unwrap_or_else(|| id.clone()),
            id,
            state: state.unwrap_or_default(),
            journey: self.journey,
            reads: found,
            open: false,
        });
        self.messages.len() - 1
    }

    pub(super) fn record(&mut self, change: &StepChange) -> bool {
        match change {
            StepChange::Listed(journey, steps) => {
                let Some(recorded) = self.recorded.get_mut(journey) else {
                    return false;
                };
                *recorded = steps
                    .iter()
                    .map(|(started, outcome)| Recorded::new(started, outcome.clone()))
                    .collect();
            }
            StepChange::Started(step) => {
                let Some(steps) = self.recorded.get_mut(&step.journey_id) else {
                    return false;
                };
                if steps.iter().any(|s| s.id == step.id) {
                    return false;
                }
                let at = steps.partition_point(|s| s.number < step.step);
                steps.insert(at, Recorded::new(step, StepOutcome::default()));
            }
            StepChange::Finished {
                journey,
                step,
                outcome,
            } => {
                let Some(recorded) = self
                    .recorded
                    .get_mut(journey)
                    .and_then(|steps| steps.iter_mut().find(|s| s.id == *step))
                else {
                    return false;
                };
                recorded.outcome = outcome.clone();
            }
        }
        true
    }

    pub(super) fn steps(&self, ix: usize) -> Vec<(&Sql, Option<&Recorded>)> {
        let Some(Message::Tool { journey, reads, .. }) = self.messages.get(ix) else {
            return vec![];
        };
        let recorded = journey
            .and_then(|id| self.recorded.get(&id))
            .map(Vec::as_slice)
            .unwrap_or_default();
        let mut seen: HashMap<&str, usize> = HashMap::new();
        for earlier in &self.messages[..ix] {
            if let Message::Tool {
                journey: other,
                reads,
                ..
            } = earlier
                && other == journey
            {
                for read in reads {
                    *seen.entry(read.text.trim()).or_default() += 1;
                }
            }
        }
        reads
            .iter()
            .map(|sql| {
                let text = sql.text.trim();
                let n = seen.entry(text).or_default();
                let step = recorded.iter().filter(|s| s.sql.trim() == text).nth(*n);
                *n += 1;
                (sql, step)
            })
            .collect()
    }

    pub(super) fn working(&self) -> Option<String> {
        if !self.busy
            || self.installing.is_some()
            || !self.permissions.is_empty()
            || self.host.as_ref().is_some_and(Host::cancelling)
        {
            return None;
        }
        let turn = self
            .messages
            .iter()
            .rposition(|m| matches!(m, Message::User(_)))
            .map_or(0, |ix| ix + 1);
        let running: Vec<&str> = self.messages[turn..]
            .iter()
            .filter_map(|m| match m {
                Message::Tool {
                    title,
                    state: ToolState::Running,
                    ..
                } => Some(title.as_str()),
                _ => None,
            })
            .collect();
        Some(match running[..] {
            [] if matches!(self.messages.last(), Some(Message::Agent(_))) => "Writing…".into(),
            [] => "Thinking…".into(),
            [title] => doing(title),
            _ => format!("Running {} tools…", running.len()),
        })
    }

    pub(super) fn rows(&self) -> usize {
        self.messages.len() + self.permissions.len() + usize::from(self.working().is_some())
    }

    pub(super) fn sync(&self, changed: usize, cx: &mut App) {
        let rows = self.rows();
        let from = changed.min(self.messages.len().saturating_sub(1)).min(rows);
        self.transcript.update(cx, |transcript, cx| {
            let before = transcript.item_count();
            if rows != before {
                let kept = rows.min(before);
                transcript.splice(kept..before, rows - kept, cx);
            }
            transcript.remeasure_items(from..rows, cx);
        });
    }

    pub(super) fn stopped(&mut self) {
        self.busy = false;
        self.installing = None;
        self.host.take();
        self.permissions.clear();
    }

    pub(super) fn stop(&mut self, cx: &mut App) {
        self.updates.take();
        self.stopped();
        self.messages.clear();
        self.recorded.clear();
        self.journey = None;
        self.rejection = None;
        self.sync(0, cx);
    }

    pub(super) fn follow(&self, cx: &mut App) {
        self.transcript
            .update(cx, |transcript, cx| transcript.scroll_to_end(cx));
    }
}

pub(super) fn doing(title: &str) -> String {
    let lower = title.to_lowercase();
    if lower.contains("catalog") {
        "Reading the catalog…".into()
    } else if lower.contains("answer") {
        "Recording the answer…".into()
    } else if lower.contains("quer") && lower.contains("reads") {
        "Running queries…".into()
    } else if lower.contains("quer") {
        "Running query…".into()
    } else {
        "Working…".into()
    }
}
