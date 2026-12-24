use std::mem;

use gpui_kit::{Focusable as _, *};
use mallard_bill::ask::{AskEvent, TurnEnd};
use mallard_journey::{Journey, JourneyDetail, JourneyEvent};
use mallard_source::{Location, SourceRef};
use uuid::Uuid;

use super::{
    agents::{AgentChoice, Readiness},
    bill_agent::BillAsk,
    chat::{Chat, Message},
    conversation::{Host, Update},
};
use crate::{
    composition::composition,
    notebook::StepChange,
    sources::accounts::{Account, Kind},
};

pub(crate) enum AskPanelEvent {
    Changed,
    Reveal { focus_question: bool },
    Journey(Journey),
    Unfollow,
    Detail(JourneyDetail),
    ShowStep { journey: Uuid, step: Uuid },
    Recorded(Location, JourneyEvent),
}

impl EventEmitter<AskPanelEvent> for AskPanel {}

pub struct AskPanel {
    pub(crate) agent: AgentChoice,
    saved_agent: Option<AgentChoice>,
    pub(crate) accounts: Vec<Account>,
    draft: SharedString,
    location: Location,
    source: Option<SourceRef>,
    pub(super) chat: Option<Chat>,
    pub(super) wide: bool,
}

impl AskPanel {
    pub(crate) fn new(
        agent: AgentChoice,
        accounts: Vec<Account>,
        location: Location,
        source: Option<SourceRef>,
        cx: &App,
    ) -> Self {
        let usable = available(&agent, cx);
        Self {
            saved_agent: (usable != agent).then_some(agent),
            agent: usable,
            accounts,
            draft: SharedString::default(),
            location,
            source,
            chat: None,
            wide: false,
        }
    }

    pub(crate) fn set_wide(&mut self, wide: bool, cx: &mut Context<Self>) {
        if self.wide != wide {
            self.wide = wide;
            cx.notify();
        }
    }

    pub(crate) fn working_on(&self, id: Uuid) -> bool {
        self.chat
            .as_ref()
            .is_some_and(|chat| chat.busy && chat.journey == Some(id))
    }

    pub(crate) fn has_journey(&self, id: Uuid) -> bool {
        self.chat.as_ref().is_some_and(|chat| {
            chat.messages
                .iter()
                .any(|m| matches!(m, Message::Tool { journey: Some(j), .. } if *j == id))
        })
    }

    pub(crate) fn is_open(&self) -> bool {
        self.chat.is_some()
    }

    pub(crate) fn is_busy(&self) -> bool {
        self.chat.as_ref().is_some_and(|chat| chat.busy)
    }

    pub(crate) fn can_send(&self, cx: &App) -> bool {
        self.chat
            .as_ref()
            .is_some_and(|chat| !chat.busy && !chat.input.read(cx).value().trim().is_empty())
    }

    fn start_chat(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let draft = mem::take(&mut self.draft);
        self.chat = Some(Chat::new(&self.agent, draft, window, cx));
    }

    pub(crate) fn open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.chat.is_none() {
            self.start_chat(window, cx);
        }
        self.focus_question(window, cx);
        cx.notify();
    }

    pub(crate) fn focus_question(&self, window: &mut Window, cx: &mut App) {
        if let Some(chat) = &self.chat {
            chat.input.focus_handle(cx).focus(window, cx);
        }
    }

    pub(super) fn reveal(
        &mut self,
        focus_question: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.chat.is_none() {
            self.start_chat(window, cx);
        }
        cx.emit(AskPanelEvent::Reveal { focus_question });
    }

    pub(crate) fn set_location(
        &mut self,
        location: Location,
        source: Option<SourceRef>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if location == self.location {
            self.source = source;
            return false;
        }
        self.location = location;
        self.source = source;
        let ended = self.close(cx);
        if ended {
            self.start_chat(window, cx);
        }
        ended
    }

    pub(crate) fn close(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(chat) = self.chat.take() else {
            return false;
        };
        self.draft = chat.input.read(cx).value();
        cx.notify();
        true
    }

    pub(crate) fn end(&mut self) {
        self.chat = None;
    }

    pub(crate) fn record(&mut self, change: &StepChange, cx: &mut Context<Self>) {
        if let Some(chat) = &mut self.chat
            && chat.record(change)
        {
            chat.sync(0, cx);
            cx.notify();
        }
    }

    pub(crate) fn choose_agent(
        &mut self,
        choice: AgentChoice,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(ask) = &mut self.chat else {
            return;
        };
        if ask.busy {
            return;
        }
        let choice = match choice {
            AgentChoice::Custom(_) => AgentChoice::Custom(ask.command.read(cx).value().to_string()),
            known => known,
        };
        if self.agent != choice || matches!(choice, AgentChoice::Custom(_)) {
            ask.stop(cx);
            ask.notice = None;
            ask.key = None;
            cx.emit(AskPanelEvent::Unfollow);
            self.agent = choice;
            self.saved_agent = None;
        }
        let focus = if matches!(self.agent, AgentChoice::Custom(_)) {
            ask.command.focus_handle(cx)
        } else {
            ask.input.focus_handle(cx)
        };
        focus.focus(window, cx);
        cx.emit(AskPanelEvent::Changed);
        cx.notify();
    }

    pub(crate) fn send_question(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let external_only = self.external_only(cx);
        let Some(ask) = &mut self.chat else {
            return;
        };
        let question = ask.input.read(cx).value().trim().to_owned();
        if ask.busy || ask.starting.is_some() || question.is_empty() {
            return;
        }
        if question.chars().count() > 4096 || question.contains('\0') {
            ask.notice = Some("Use at most 4,096 characters and remove any NUL characters.".into());
            cx.notify();
            return;
        }
        let followup = ask
            .host
            .as_ref()
            .is_some_and(|h| h.prompts.try_send(question.clone()).is_ok());
        let bill = self
            .agent
            .bill()
            .map(|(kind, model)| (kind, model.to_owned()));
        if !followup && let Some((kind, model)) = bill {
            if let Some(form) = &ask.key {
                form.input.focus_handle(cx).focus(window, cx);
                return;
            }
            let Some((account, secret)) = self
                .accounts
                .iter()
                .find(|a| a.kind() == kind)
                .and_then(|a| ask.secrets.get(a).map(|secret| (a, secret.clone())))
            else {
                self.load_key(kind, window, cx);
                return;
            };
            match self.start_bill(account.clone(), secret, &model, question.clone(), cx) {
                Ok((host, rx)) => self.listen(host, rx, window, cx),
                Err(e) => {
                    if let Some(ask) = &mut self.chat {
                        ask.notice = Some(e.to_string());
                    }
                    cx.notify();
                    return;
                }
            }
        } else if !followup
            && let Some(agents) = composition(cx).agents.clone()
            && !agents.ready()
        {
            ask.starting = Some(cx.spawn_in(window, async move |this, cx| {
                cx.background_spawn(async move { agents.wait() }).await;
                _ = this.update_in(cx, |this, window, cx| {
                    if let Some(ask) = &mut this.chat {
                        ask.starting = None;
                    }
                    this.send_question(window, cx);
                });
            }));
            return;
        } else if !followup && let Some(message) = external_only {
            ask.notice = Some(message);
            cx.notify();
            return;
        } else if !followup {
            let Some(agents) = composition(cx).agents.clone() else {
                return;
            };
            match agents.start(&self.agent, &self.location, question.clone()) {
                Ok((host, rx)) => self.listen(host, rx, window, cx),
                Err(e) => {
                    ask.notice = Some(e.to_string());
                    cx.notify();
                    return;
                }
            }
        }
        let Some(ask) = &mut self.chat else {
            return;
        };
        ask.notice = None;
        ask.rejection = None;
        ask.journey = None;
        ask.busy = true;
        ask.messages.push(Message::User(question));
        ask.input
            .update(cx, |input, cx| input.set_value("", window, cx));
        ask.input.focus_handle(cx).focus(window, cx);
        ask.sync(0, cx);
        ask.follow(cx);
        cx.notify();
    }

    pub(super) fn listen(
        &mut self,
        host: Host,
        rx: async_channel::Receiver<Update>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(ask) = &mut self.chat else {
            return;
        };
        ask.messages.clear();
        ask.recorded.clear();
        cx.emit(AskPanelEvent::Unfollow);
        ask.host = Some(host);
        ask.updates = Some(cx.spawn_in(window, async move |view, cx| {
            while let Ok(update) = rx.recv().await {
                if view
                    .update_in(cx, |this, window, cx| this.on_update(update, window, cx))
                    .is_err()
                {
                    break;
                }
            }
        }));
    }

    fn external_only(&self, cx: &App) -> Option<String> {
        let composition = composition(cx);
        let handles = composition
            .agents
            .as_ref()
            .is_some_and(|agents| agents.handles(&self.location));
        (!handles).then(|| {
            format!(
                "{} can’t read {}. Choose Bill to ask about it.",
                self.agent.label(),
                composition.name(&self.location)
            )
        })
    }

    fn start_bill(
        &self,
        account: Account,
        secret: mallard_agent_loop::Secret,
        model: &str,
        question: String,
        cx: &App,
    ) -> anyhow::Result<(Host, async_channel::Receiver<Update>)> {
        let composition = composition(cx);
        let kind = account.kind();
        let provider = composition
            .model(kind)
            .ok_or_else(|| anyhow::anyhow!("This build of Mallard can’t use {}.", kind.label()))?;
        let ask = BillAsk {
            kind,
            model: provider.connect(&account, secret, model)?,
            agent: match kind {
                Kind::AnthropicApiKey => format!("Bill ({model})"),
                Kind::FoundryToken => format!("Bill (Foundry, {model})"),
            },
            question,
        };
        let mut ask = ask;
        for feature in &composition.features {
            match feature.ask_bill(&self.location, ask) {
                Ok(started) => return Ok(started),
                Err(unclaimed) => ask = unclaimed,
            }
        }
        let source = self.source.clone().ok_or_else(|| {
            anyhow::anyhow!(
                "Connect {} before asking about it.",
                composition.name(&self.location)
            )
        })?;
        Ok(ask.local(source))
    }

    pub(crate) fn agent_to_save(&self) -> AgentChoice {
        self.saved_agent
            .clone()
            .unwrap_or_else(|| self.agent.clone())
    }

    pub(crate) fn account(&self, kind: Kind) -> Option<Account> {
        self.accounts.iter().find(|a| a.kind() == kind).cloned()
    }

    pub(crate) fn set_account(&mut self, account: Account, cx: &mut Context<Self>) {
        if let Some(chat) = &mut self.chat {
            chat.secrets.remove(&account);
        }
        self.accounts.retain(|a| a.kind() != account.kind());
        self.accounts.push(account);
        cx.emit(AskPanelEvent::Changed);
        cx.notify();
    }

    pub(super) fn uses(&self, kind: Kind) -> bool {
        self.agent.bill().is_some_and(|(k, _)| k == kind)
    }

    pub(crate) fn has_key(&self, kind: Kind) -> bool {
        self.accounts.iter().any(|a| a.kind() == kind)
    }

    pub(crate) fn cancel(&mut self, cx: &mut Context<Self>) {
        if let Some(ask) = &mut self.chat
            && let Some(host) = &mut ask.host
        {
            ask.permissions.clear();
            host.cancel();
            ask.notice = Some("Cancelling…".into());
            ask.sync(usize::MAX, cx);
            cx.notify();
        }
    }

    fn on_update(&mut self, update: Update, window: &mut Window, cx: &mut Context<Self>) {
        let Some(ask) = &mut self.chat else {
            return;
        };
        let mut changed = usize::MAX;
        match update {
            Update::Installing(progress) => ask.installing = Some(progress),
            Update::Installed => {
                ask.installing = None;
                ask.readiness.insert(self.agent.clone(), Readiness::Ready);
            }
            Update::Permission(permission) => {
                if !ask.host.as_ref().is_some_and(Host::cancelling) {
                    ask.permissions.push(permission);
                    ask.follow(cx);
                }
            }
            Update::Ask(AskEvent::Recorded(event)) => {
                cx.emit(AskPanelEvent::Recorded(self.location.clone(), event));
                return;
            }
            Update::Ask(AskEvent::Journey(journey)) => {
                ask.journey = Some(journey.id);
                ask.recorded.entry(journey.id).or_default();
                cx.emit(AskPanelEvent::Journey(journey));
            }
            Update::Ask(AskEvent::Text(chunk)) => match ask.messages.last_mut() {
                Some(Message::Agent(text)) => text.push_str(&chunk),
                _ => ask.messages.push(Message::Agent(chunk)),
            },
            Update::Ask(AskEvent::Tool {
                id,
                title,
                input,
                state,
            }) => changed = ask.tool(id, title, input, state),
            Update::Ask(AskEvent::TurnEnded { reason, detail }) => {
                if ask.host.as_ref().is_some_and(Host::cancelling) {
                    return;
                }
                ask.busy = false;
                ask.permissions.clear();
                ask.notice = match reason {
                    TurnEnd::Done => None,
                    TurnEnd::Cancelled => Some("Turn cancelled.".into()),
                    TurnEnd::OutputLimit | TurnEnd::TurnLimit => {
                        Some("The agent reached its turn limit.".into())
                    }
                    TurnEnd::Refused => Some("The agent declined this request.".into()),
                    TurnEnd::Other => Some("The agent stopped.".into()),
                };
                ask.sync(changed, cx);
                if let Some(detail) = detail {
                    cx.emit(AskPanelEvent::Detail(detail));
                }
                cx.notify();
                return;
            }
            Update::Ask(AskEvent::Stopped(result)) => {
                if ask.busy {
                    ask.notice = Some("Turn cancelled.".into());
                }
                if let Err(error) = result {
                    ask.notice = Some(error.to_string());
                }
                ask.stopped();
            }
            Update::Rejected(rejection) => {
                ask.stopped();
                ask.rejection = Some(rejection);
                if ask.input.read(cx).value().is_empty()
                    && let Some(question) = ask.messages.iter().rev().find_map(|m| match m {
                        Message::User(text) => Some(text.clone()),
                        _ => None,
                    })
                {
                    ask.input
                        .update(cx, |input, cx| input.set_value(question, window, cx));
                }
            }
        }
        ask.sync(changed, cx);
        cx.notify();
    }

    pub(super) fn permit(
        &mut self,
        request: usize,
        option: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(ask) = &mut self.chat else {
            return;
        };
        if request >= ask.permissions.len() {
            return;
        }
        let permission = ask.permissions.remove(request);
        if let Some(ix) = option.filter(|ix| *ix < permission.choices.len()) {
            _ = permission.reply.send(ix);
        }
        ask.sync(usize::MAX, cx);
        ask.input.focus_handle(cx).focus(window, cx);
        cx.notify();
    }

    pub(super) fn toggle_tool(&mut self, ix: usize, cx: &mut Context<Self>) {
        if let Some(ask) = &mut self.chat
            && let Some(Message::Tool { open, .. }) = ask.messages.get_mut(ix)
        {
            *open = !*open;
            ask.sync(ix, cx);
            cx.notify();
        }
    }
}

fn available(agent: &AgentChoice, cx: &App) -> AgentChoice {
    let composition = composition(cx);
    let usable = match agent {
        AgentChoice::Bill { account, .. } => composition.model(*account).is_some(),
        _ => composition.agents.is_some(),
    };
    if usable {
        return agent.clone();
    }
    composition
        .models
        .first()
        .map(|provider| AgentChoice::Bill {
            account: provider.kind(),
            model: provider
                .models()
                .first()
                .map_or_else(String::new, |model| model.id.to_owned()),
        })
        .unwrap_or_else(|| agent.clone())
}

#[cfg(test)]
mod tests {
    use super::{Account, AgentChoice, AskPanel, Kind, Message, Update};
    use crate::ask::rejection::Rejection;
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{AppContext as _, Bounds, TestAppContext, WindowBounds, px, size};
    use mallard_agent_loop::ModelError;
    use mallard_source::Location;

    #[gpui_kit::test]
    fn rejected_question_offers_the_relevant_recovery(cx: &mut TestAppContext) {
        cx.executor().allow_parking();
        let (handle, panel) = cx.update(|cx| {
            gpui_kit::init(cx);
            crate::app::init(crate::composition::tests::empty(), cx);
            gpui_kit::open_window(
                crate::app::window_options(WindowBounds::Windowed(Bounds {
                    origin: Default::default(),
                    size: size(px(480.), px(720.)),
                })),
                cx,
                |window, cx| {
                    cx.new(|cx| {
                        let mut panel = AskPanel::new(
                            AgentChoice::Bill {
                                account: Kind::AnthropicApiKey,
                                model: "claude-opus-5-5".into(),
                            },
                            vec![Account::AnthropicApiKey],
                            Location::new("lake", "http://127.0.0.1:1"),
                            None,
                            cx,
                        );
                        panel.open(window, cx);
                        panel
                    })
                },
            )
            .unwrap()
        });
        for (status, expected) in [
            (400, "rejected the API key"),
            (401, "rejected the API key"),
            (403, "Check access"),
        ] {
            cx.update_window(handle, |_, window, cx| {
                panel.update(cx, |panel, cx| {
                    let ask = panel.chat.as_mut().unwrap();
                    ask.messages.push(Message::User("Which tables?".into()));
                    ask.busy = true;
                    if status != 400 {
                        ask.input
                            .update(cx, |input, cx| input.set_value("New draft", window, cx));
                    }
                    let error = ModelError {
                        status: Some(status),
                        ..ModelError::new("Invalid API key")
                    };
                    panel.on_update(
                        Update::Rejected(Rejection::new(Kind::AnthropicApiKey, error)),
                        window,
                        cx,
                    );
                });
                window.render_frame(cx);
                let notice = window.find("ask-notice");
                assert!(
                    gpui_kit::base::test_support::texts(window)
                        .iter()
                        .any(|t| t.visible()
                            && t.path().starts_with(notice.path())
                            && t.text().contains(expected))
                );
                window.click("replace-rejected-key", cx);
            })
            .unwrap();
            cx.run_until_parked();
            cx.update_window(handle, |_, window, cx| {
                window.render_frame(cx);
                assert!(window.try_find("api-key-form").is_some());
                let ask = panel.read(cx).chat.as_ref().unwrap();
                assert_eq!(
                    ask.input.read(cx).value().as_ref(),
                    if status == 400 {
                        "Which tables?"
                    } else {
                        "New draft"
                    }
                );
                window.click("cancel-api-key", cx);
            })
            .unwrap();
            cx.run_until_parked();
        }
        for (message, button, destination) in [
            (
                "Workspace spend limit reached",
                "open-spend-limits",
                "https://platform.claude.com/spending/spend-limits",
            ),
            (
                "Insufficient credits",
                "open-billing",
                "https://platform.claude.com/spending/billing",
            ),
        ] {
            cx.update_window(handle, |_, window, cx| {
                panel.update(cx, |panel, cx| {
                    let error = ModelError {
                        status: Some(400),
                        ..ModelError::new(message)
                    };
                    panel.on_update(
                        Update::Rejected(Rejection::new(Kind::AnthropicApiKey, error)),
                        window,
                        cx,
                    );
                });
                window.render_frame(cx);
                assert!(window.try_find("replace-rejected-key").is_none());
                window.click(button, cx);
            })
            .unwrap();
            cx.run_until_parked();
            assert_eq!(cx.opened_url().as_deref(), Some(destination));
        }
    }
}
