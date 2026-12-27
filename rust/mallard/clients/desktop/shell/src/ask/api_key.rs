use gpui_kit::{
    TestSupportExt as _,
    component::{
        Disableable as _, Sizable as _,
        button::Button,
        h_flex,
        input::{Input, InputEvent, InputState},
        v_flex,
    },
    prelude::FluentBuilder as _,
    *,
};

use super::panel::{AskPanel, AskPanelEvent};
use crate::{
    app::theme::{Controls as _, tokens},
    composition::composition,
    sources::accounts::Kind,
};

pub(crate) struct KeyForm {
    pub(super) kind: Kind,
    pub(super) url: Option<Entity<InputState>>,
    fixed_stack: bool,
    pub(super) input: Entity<InputState>,
    send_after_save: bool,
    pub(super) saving: Option<Task<()>>,
    _enter: Vec<Subscription>,
}

#[cfg(target_os = "macos")]
const KEY_HOME: &str = "Mallard saves it in your macOS keychain.";
#[cfg(not(target_os = "macos"))]
const KEY_HOME: &str = "Mallard saves it in your keyring.";

impl AskPanel {
    pub(super) fn load_key(&mut self, kind: Kind, window: &mut Window, cx: &mut Context<Self>) {
        let Some(account) = self.account(kind, cx) else {
            self.open_key_form(kind, true, window, cx);
            return;
        };
        let Some(ask) = &mut self.chat else {
            return;
        };
        ask.starting = Some(cx.spawn_in(window, async move |this, cx| {
            let saved = account.clone();
            let loaded = cx.background_spawn(async move { saved.secret() }).await;
            _ = this.update_in(cx, |this, window, cx| {
                let Some(ask) = &mut this.chat else {
                    return;
                };
                ask.starting = None;
                match loaded {
                    Ok(Some(secret)) => {
                        ask.secrets.insert(account, secret);
                        this.send_question(window, cx);
                    }
                    Ok(None) => this.open_key_form(kind, true, window, cx),
                    Err(err) => {
                        ask.notice = Some(err.to_string());
                        cx.notify();
                    }
                }
            });
        }));
    }

    pub(crate) fn ask_for_key(&mut self, kind: Kind, window: &mut Window, cx: &mut Context<Self>) {
        self.open_key_form(kind, false, window, cx);
    }

    fn open_key_form(
        &mut self,
        kind: Kind,
        send_after_save: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.reveal(false, window, cx);
        let fixed_stack = self.source_account(kind, cx).is_some();
        let stack = self
            .account(kind, cx)
            .and_then(|a| a.address().map(str::to_owned));
        let Some(ask) = &mut self.chat else {
            return;
        };
        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .masked(true)
                .placeholder(match kind {
                    Kind::AnthropicApiKey => "sk-ant-…",
                    Kind::FoundryToken => "Personal access token",
                })
        });
        let mut enter = vec![
            cx.subscribe_in(&input, window, |this, _, event, window, cx| {
                if let InputEvent::PressEnter { .. } = event {
                    this.save_key(window, cx);
                }
            }),
        ];
        let url = (kind == Kind::FoundryToken).then(|| {
            let url = cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder("https://…")
                    .default_value(stack.clone().unwrap_or_default())
            });
            let token = input.clone();
            enter.push(
                cx.subscribe_in(&url, window, move |_, _, event, window, cx| {
                    if let InputEvent::PressEnter { .. } = event {
                        token.focus_handle(cx).focus(window, cx);
                    }
                }),
            );
            url
        });
        match (&url, &stack) {
            (Some(url), None) => url.focus_handle(cx).focus(window, cx),
            _ => input.focus_handle(cx).focus(window, cx),
        }
        ask.key = Some(KeyForm {
            kind,
            url,
            fixed_stack,
            input,
            send_after_save,
            saving: None,
            _enter: enter,
        });
        ask.notice = None;
        cx.notify();
    }

    fn close_key_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(ask) = &mut self.chat {
            ask.key = None;
            ask.notice = None;
            ask.input.focus_handle(cx).focus(window, cx);
            cx.notify();
        }
    }

    pub(crate) fn save_key(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(ask) = &mut self.chat else {
            return;
        };
        let Some(form) = &mut ask.key else {
            return;
        };
        let secret = form.input.read(cx).value().to_string();
        if form.saving.is_some() || secret.trim().is_empty() {
            return;
        }
        let kind = form.kind;
        let send_after_save = form.send_after_save;
        let typed = form
            .url
            .as_ref()
            .map(|url| url.read(cx).value().to_string());
        let account = match composition(cx).model(kind) {
            Some(provider) => provider.account(typed.as_deref()),
            None => Err(anyhow::anyhow!(
                "This build of Mallard can’t use {}.",
                kind.label()
            )),
        };
        let account = match account {
            Ok(account) => account,
            Err(err) => {
                ask.notice = Some(err.to_string());
                cx.notify();
                return;
            }
        };
        let connection = self.sources.read(cx).location_for(&account, cx);
        let save =
            cx.background_spawn(composition(cx).save_key(&account, secret, connection.as_ref()));
        form.saving = Some(cx.spawn_in(window, async move |this, cx| {
            let stored = save.await;
            _ = this.update_in(cx, |this, window, cx| {
                let current = this.uses(kind);
                match stored {
                    Ok((secret, source)) => {
                        this.set_account(account.clone(), cx);
                        if let Some(source) = source {
                            let location = source.location();
                            if location == this.location {
                                this.source = Some(source.clone());
                            }
                            cx.emit(AskPanelEvent::Credentials(location, Some(source)));
                        }
                        let Some(ask) = &mut this.chat else {
                            return;
                        };
                        ask.key = None;
                        ask.notice = None;
                        ask.secrets.insert(account, secret);
                        let waiting = !ask.input.read(cx).value().trim().is_empty();
                        ask.input.focus_handle(cx).focus(window, cx);
                        if send_after_save && waiting && current {
                            this.send_question(window, cx);
                        }
                    }
                    Err(err) => {
                        let Some(ask) = &mut this.chat else {
                            return;
                        };
                        if let Some(form) = &mut ask.key {
                            form.saving = None;
                        }
                        ask.notice = Some(err.to_string());
                    }
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    pub(crate) fn remove_key(&mut self, kind: Kind, window: &mut Window, cx: &mut Context<Self>) {
        let Some(account) = self.account(kind, cx) else {
            return;
        };
        cx.spawn_in(window, async move |this, cx| {
            let saved = account.clone();
            let removed = cx.background_spawn(async move { saved.remove() }).await;
            _ = this.update_in(cx, |this, window, cx| {
                let notice = match removed {
                    Ok(()) => {
                        this.forget_key(&account, cx);
                        this.accounts.retain(|a| *a != account);
                        if let Some(location) = this.sources.read(cx).location_for(&account, cx) {
                            cx.emit(AskPanelEvent::Credentials(location, None));
                        }
                        cx.emit(AskPanelEvent::Changed);
                        format!("Removed the {}.", kind.label())
                    }
                    Err(err) => err.to_string(),
                };
                this.reveal(true, window, cx);
                if let Some(ask) = &mut this.chat {
                    ask.notice = Some(notice);
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn render_key_form(form: &KeyForm, cx: &Context<Self>) -> impl IntoElement + use<> {
        let theme = tokens(cx);
        let saving = form.saving.is_some();
        let empty = form.input.read(cx).value().trim().is_empty()
            || form
                .url
                .as_ref()
                .is_some_and(|url| url.read(cx).value().trim().is_empty());
        let label = form.kind.label();
        let field = |text: &'static str| div().text_xs().text_color(theme.text_muted()).child(text);
        v_flex()
            .id("api-key-form")
            .test_support()
            .gap_1()
            .when_some(form.url.as_ref(), |el, url| {
                el.child(field("Foundry stack URL")).child(
                    Input::new(url)
                        .id("foundry-url")
                        .aria_label("Foundry stack URL")
                        .disabled(form.fixed_stack || saving)
                        .small(),
                )
            })
            .child(field(label))
            .child(
                Input::new(&form.input)
                    .id("api-key")
                    .aria_label(label)
                    .disabled(saving)
                    .small(),
            )
            .child(field(KEY_HOME))
            .child(
                h_flex()
                    .justify_end()
                    .gap_2()
                    .child(
                        Button::new("cancel-api-key")
                            .secondary_button()
                            .label("Cancel")
                            .disabled(saving)
                            .on_click(
                                cx.listener(|this, _, window, cx| this.close_key_form(window, cx)),
                            ),
                    )
                    .child(
                        Button::new("save-api-key")
                            .primary_button()
                            .label(if form.fixed_stack {
                                "Update token"
                            } else {
                                "Save"
                            })
                            .loading(saving)
                            .disabled(saving || empty)
                            .on_click(cx.listener(|this, _, window, cx| this.save_key(window, cx))),
                    ),
            )
    }
}
