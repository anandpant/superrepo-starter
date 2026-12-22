use gpui_kit::{
    TestSupportExt as _,
    base::TestTextExt as _,
    component::{
        Disableable as _, IconName, Sizable as _,
        button::Button,
        h_flex,
        input::{Input, Textarea},
        menu::{DropdownMenu as _, PopupMenuItem},
        message_scroller::MessageScroller,
        v_flex,
    },
    prelude::FluentBuilder as _,
    *,
};
use mallard_bill::ask::ToolState;

use super::{
    agents::{AgentChoice, Readiness},
    answer,
    chat::{Chat, Message},
    conversation::{Permission, Progress},
    models,
    panel::{AskPanel, AskPanelEvent},
    rejection::Recovery,
};
use crate::{
    app::{
        Command,
        theme::{Controls as _, tokens},
    },
    art::{
        dabble::Dabble,
        duck::{Duck, DuckArt},
        lab::Lab,
    },
    composition::composition,
    notebook::journeys,
    sources::accounts::Kind,
};

impl Render for AskPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        match &self.chat {
            Some(chat) => self.render_chat(chat, cx),
            None => div().into_any_element(),
        }
    }
}

impl AskPanel {
    fn permission_controls(
        view: &Entity<Self>,
        ix: usize,
        p: &Permission,
        window: &Window,
        cx: &App,
    ) -> impl IntoElement + use<> {
        let theme = tokens(cx);
        let can_deny = p.choices.iter().any(|choice| choice.rejects);
        v_flex()
            .id(("ask-permission", ix))
            .test_support()
            .gap_2()
            .border_l_2()
            .border_color(theme.warning())
            .pl_3()
            .child(
                div()
                    .text_xs()
                    .text_color(theme.text_muted())
                    .child("Permission requested"),
            )
            .child(div().text_sm().child(observed(&p.title)))
            .when_some(p.detail.as_ref(), |el, detail| {
                el.child(
                    div()
                        .id(("permission-input", ix))
                        .max_h(px(120.))
                        .overflow_y_scroll()
                        .text_xs()
                        .font_family(theme.mono_font())
                        .child(observed(detail)),
                )
            })
            .child(
                h_flex()
                    .flex_wrap()
                    .gap_2()
                    .children(p.choices.iter().enumerate().map(|(j, o)| {
                        Button::new(("decision", j))
                            .secondary_button()
                            .label(o.name.clone())
                            .on_click(window.listener_for(view, move |this, _, w, cx| {
                                this.permit(ix, Some(j), w, cx)
                            }))
                    }))
                    .when(!can_deny, |el| {
                        el.child(
                            Button::new("deny")
                                .secondary_button()
                                .label("Deny")
                                .on_click(window.listener_for(view, move |this, _, w, cx| {
                                    this.permit(ix, None, w, cx)
                                })),
                        )
                    }),
            )
    }

    fn render_chat(&self, ask: &Chat, cx: &Context<Self>) -> AnyElement {
        let theme = tokens(cx);
        let choice = self.agent.clone();
        let readiness = ask.readiness.clone();
        let bill = choice.bill().map(|(kind, model)| (kind, model.to_owned()));
        let composition = composition(cx);
        let external: &'static [AgentChoice] = composition
            .agents
            .as_ref()
            .map_or(&[], |agents| agents.choices());
        let custom = composition
            .agents
            .is_some()
            .then(|| (AgentChoice::Custom(String::new()), None));
        let bills: Vec<_> = composition
            .models
            .iter()
            .map(|provider| {
                let kind = provider.kind();
                let model = match &bill {
                    Some((current, model)) if *current == kind => model.clone(),
                    _ => models::default_model(kind, cx),
                };
                let agent = AgentChoice::Bill {
                    account: kind,
                    model,
                };
                let status = (!self.has_key(kind)).then(|| match kind {
                    Kind::AnthropicApiKey => "Needs an Anthropic API key".to_owned(),
                    Kind::FoundryToken => "Needs a Foundry token".to_owned(),
                });
                (agent, status)
            })
            .collect();
        let picked = match &choice {
            AgentChoice::Bill {
                account: Kind::AnthropicApiKey,
                ..
            } => "Bill",
            other => other.label(),
        };
        let picker = Button::new("agent-picker")
            .secondary_button()
            .accessibility_label(picked)
            .child(choice.lab())
            .child(picked)
            .dropdown_caret(true)
            .disabled(ask.busy)
            .tooltip("Choose an agent")
            .dropdown_menu(move |menu, _, _| {
                let agents = external.iter().map(|agent| {
                    let status = match readiness.get(agent) {
                        Some(Readiness::InstallsOnFirstUse) => {
                            Some("Installs on first use".to_owned())
                        }
                        Some(Readiness::Missing(install)) => {
                            Some(format!("Install with {install}"))
                        }
                        Some(Readiness::Ready) | None => None,
                    };
                    (agent.clone(), status)
                });
                agents.chain(bills.clone()).chain(custom.clone()).fold(
                    menu,
                    |menu, (agent, status)| {
                        let label = agent.label();
                        let lab = agent.lab();
                        menu.item(
                            PopupMenuItem::element(move |window, cx| {
                                h_flex()
                                    .items_start()
                                    .gap_2()
                                    .child(h_flex().h(window.line_height()).child(lab))
                                    .child(v_flex().child(label).when_some(
                                        status.clone(),
                                        |el, status| {
                                            el.child(
                                                div()
                                                    .text_xs()
                                                    .text_color(tokens(cx).text_muted())
                                                    .child(observed(&status)),
                                            )
                                        },
                                    ))
                            })
                            .accessibility_label(label)
                            .checked(choice.same_agent(&agent))
                            .action(Box::new(Command::ChooseAgent(agent))),
                        )
                    },
                )
            });
        let model_picker = bill.map(|(kind, current)| {
            let model = SharedString::from(models::name(kind, &current, cx));
            let choices = models::for_account(kind, cx);
            let replace = Command::ReplaceKey(kind);
            let key_label = if self.has_key(kind) {
                replace.control_label().to_owned()
            } else {
                format!("Add {}…", kind.label())
            };
            Button::new("bill-model")
                .secondary_button()
                .accessibility_label(model.clone())
                .child(Lab::Claude)
                .child(model)
                .dropdown_caret(true)
                .disabled(ask.busy)
                .tooltip("Choose Bill’s model")
                .dropdown_menu(move |menu, _, _| {
                    choices
                        .iter()
                        .copied()
                        .fold(menu, |menu, (id, name)| {
                            menu.item(
                                PopupMenuItem::element(move |_, _| {
                                    h_flex().gap_2().child(Lab::Claude).child(name)
                                })
                                .accessibility_label(name)
                                .checked(id == current)
                                .action(Box::new(
                                    Command::ChooseAgent(AgentChoice::Bill {
                                        account: kind,
                                        model: id.to_owned(),
                                    }),
                                )),
                            )
                        })
                        .menu(key_label.clone(), Box::new(replace.clone()))
                })
        });
        let key_form = ask.key.as_ref().map(|form| Self::render_key_form(form, cx));
        let empty = ask.messages.is_empty();
        let send_label = if ask.host.is_some() { "Reply" } else { "Send" };
        let composer = v_flex()
            .gap_2()
            .w_full()
            .when(
                matches!(self.agent, AgentChoice::Custom(_)) && empty,
                |el| {
                    el.child(
                        v_flex()
                            .gap_1()
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme.text_muted())
                                    .child("Agent command"),
                            )
                            .child(
                                Input::new(&ask.command)
                                    .id("agent-command")
                                    .aria_label("Agent command")
                                    .small(),
                            ),
                    )
                },
            )
            .when_some(ask.installing, |el, progress| {
                let name = self.agent.label();
                let text = match progress {
                    Progress::Downloading(Some(percent)) => {
                        format!("Installing {name}’s ACP adapter… {percent}%")
                    }
                    Progress::Downloading(None) => format!("Installing {name}’s ACP adapter…"),
                    Progress::Unpacking => format!("Unpacking {name}’s ACP adapter…"),
                };
                el.child(
                    div()
                        .id("ask-installing")
                        .test_support()
                        .text_sm()
                        .text_color(theme.text_muted())
                        .child(observed(&text)),
                )
            })
            .when_some(
                ask.rejection
                    .as_ref()
                    .filter(|_| ask.key.is_none() && ask.notice.is_none()),
                |el, rejection| {
                    el.child(
                        v_flex()
                            .id("ask-notice")
                            .test_support()
                            .gap_1()
                            .items_start()
                            .child(
                                div()
                                    .w_full()
                                    .max_h(px(120.))
                                    .id("rejection-detail")
                                    .overflow_y_scroll()
                                    .text_sm()
                                    .text_color(theme.warning())
                                    .child(observed(&rejection.message)),
                            )
                            .when_some(rejection.recovery, |el, recovery| {
                                el.child(match recovery {
                                    Recovery::Replace(kind) => Button::new("replace-rejected-key")
                                        .secondary_button()
                                        .label(match kind {
                                            Kind::AnthropicApiKey => "Replace API key",
                                            Kind::FoundryToken => "Replace Foundry token",
                                        })
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            this.ask_for_key(kind, window, cx)
                                        })),
                                    Recovery::SpendLimits => Button::new("open-spend-limits")
                                        .secondary_button()
                                        .label("View spend limits")
                                        .icon(IconName::ExternalLink)
                                        .on_click(|_, _, cx| {
                                            cx.open_url(
                                                "https://platform.claude.com/spending/spend-limits",
                                            )
                                        }),
                                    Recovery::Billing => Button::new("open-billing")
                                        .secondary_button()
                                        .label("View billing")
                                        .icon(IconName::ExternalLink)
                                        .on_click(|_, _, cx| {
                                            cx.open_url(
                                                "https://platform.claude.com/spending/billing",
                                            )
                                        }),
                                })
                            }),
                    )
                },
            )
            .children(key_form)
            .when_some(ask.notice.as_ref(), |el, msg| {
                el.child(
                    div()
                        .id("ask-notice")
                        .test_support()
                        .text_sm()
                        .text_color(theme.warning())
                        .child(observed(msg)),
                )
            })
            .child(Textarea::new(&ask.input).aria_label("Question").w_full())
            .child(
                h_flex()
                    .gap_2()
                    .child(picker)
                    .children(model_picker)
                    .child(div().flex_1())
                    .when(ask.busy, |el| {
                        el.child(
                            Command::CancelAsk
                                .button("cancel-ask")
                                .secondary_button()
                                .tooltip("Cancel turn (Esc)"),
                        )
                    })
                    .when(!ask.busy, |el| {
                        el.child(
                            Command::SendAsk
                                .button("send-ask")
                                .label(send_label)
                                .primary_button()
                                .tooltip(format!("{send_label} (Enter)"))
                                .disabled(ask.input.read(cx).value().trim().is_empty()),
                        )
                    }),
            );
        let hint = "Your agent can explore the catalog and run queries on this server.";
        let view = cx.entity().downgrade();
        let conversation = (!empty).then(|| {
            div()
                .id("conversation")
                .test_support()
                .flex_1()
                .min_h_0()
                .w_full()
                .child(
                    MessageScroller::new(
                        "transcript",
                        ask.transcript.clone(),
                        move |ix, window, cx| match view.upgrade() {
                            Some(view) => Self::transcript_row(&view, ix, window, cx),
                            None => div().into_any_element(),
                        },
                    )
                    .with_list_style(if self.wide {
                        StyleRefinement::default().pt_6().pb_2().px_6()
                    } else {
                        StyleRefinement::default().py_3()
                    })
                    .with_row_style(StyleRefinement::default().pb_3()),
                )
        });
        if self.wide {
            return v_flex()
                .key_context("Ask")
                .size_full()
                .when(empty, |el| {
                    el.child(
                        v_flex()
                            .flex_1()
                            .items_center()
                            .justify_center()
                            .gap_4()
                            .px_6()
                            .text_center()
                            .text_color(theme.text_muted())
                            .child(DuckArt::new(Duck::Bill, px(200.), false, 0))
                            .child(hint),
                    )
                })
                .children(conversation)
                .child(div().px_6().pt_2().pb_4().child(composer))
                .into_any_element();
        }
        v_flex()
            .key_context("Ask")
            .size_full()
            .child(
                v_flex()
                    .p_3()
                    .gap_2()
                    .border_b_1()
                    .border_color(theme.border())
                    .child(composer),
            )
            .when(empty, |el| {
                el.child(
                    div()
                        .p_3()
                        .text_sm()
                        .text_color(theme.text_muted())
                        .child(hint),
                )
            })
            .children(conversation)
            .into_any_element()
    }

    fn transcript_row(view: &Entity<Self>, ix: usize, window: &Window, cx: &App) -> AnyElement {
        let Some(ask) = &view.read(cx).chat else {
            return div().into_any_element();
        };
        if let Some(message) = ask.messages.get(ix) {
            return match message {
                Message::Tool { .. } => Self::tool_row(view, ask, ix, window, cx),
                _ => message.render(ix, cx),
            };
        }
        let ix = ix - ask.messages.len();
        if let Some(permission) = ask.permissions.get(ix) {
            return Self::permission_controls(view, ix, permission, window, cx).into_any_element();
        }
        match ask.working() {
            Some(label) => h_flex()
                .id("ask-working")
                .test_support()
                .gap_2()
                .text_sm()
                .text_color(tokens(cx).text_muted())
                .child(Dabble::new("dabble", px(24.)))
                .child(div().min_w_0().truncate().child(observed(&label)))
                .into_any_element(),
            None => div().into_any_element(),
        }
    }
}

impl Message {
    fn render(&self, ix: usize, cx: &App) -> AnyElement {
        let theme = tokens(cx);
        match self {
            Message::User(question) => h_flex()
                .justify_end()
                .child(
                    div()
                        .max_w_full()
                        .rounded(theme.radius_large())
                        .bg(theme.raised())
                        .px_3()
                        .py_2()
                        .text_sm()
                        .child(observed(question)),
                )
                .into_any_element(),
            Message::Agent(text) => {
                answer::answer(("agent-message", ix), text.clone()).into_any_element()
            }
            Message::Tool { .. } => div().into_any_element(),
        }
    }
}

impl AskPanel {
    fn tool_row(
        view: &Entity<Self>,
        ask: &Chat,
        ix: usize,
        window: &Window,
        cx: &App,
    ) -> AnyElement {
        let Some(Message::Tool {
            title,
            state,
            journey,
            reads,
            open,
            ..
        }) = ask.messages.get(ix)
        else {
            return div().into_any_element();
        };
        let theme = tokens(cx);
        let steps = ask.steps(ix);
        let single = match &steps[..] {
            [(_, Some(step))] => Some(*step),
            _ => None,
        };
        let (label, color) = match (state, single) {
            (ToolState::Failed, _) => ("Failed".into(), theme.danger()),
            (_, Some(step)) if step.outcome.error.is_some() => ("Failed".into(), theme.danger()),
            (ToolState::Completed, Some(step)) if step.outcome.row_count.is_some() => {
                (journeys::summary(&step.outcome), theme.success())
            }
            (ToolState::Pending, _) => ("Pending".into(), theme.text_muted()),
            (ToolState::Running, _) => ("Running".into(), theme.link()),
            (ToolState::Completed, _) => ("Completed".into(), theme.success()),
        };
        let expandable = !reads.is_empty();
        let open = *open && expandable;
        let preview = match &reads[..] {
            [sql] if !open => Some(sql.text.split_whitespace().collect::<Vec<_>>().join(" ")),
            _ => None,
        };
        let journey = *journey;
        let header = h_flex()
            .id(("tool", ix))
            .test_support()
            .gap_2()
            .items_start()
            .px_3()
            .py_2()
            .when(expandable, |el| {
                el.cursor_pointer()
                    .on_click(
                        window.listener_for(view, move |this, _, _, cx| this.toggle_tool(ix, cx)),
                    )
                    .child(
                        Button::new(("tool-toggle", ix))
                            .inline_button()
                            .icon(if open {
                                IconName::ChevronDown
                            } else {
                                IconName::ChevronRight
                            })
                            .accessibility_label("Query details")
                            .aria_expanded(open)
                            .on_click(window.listener_for(view, move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.toggle_tool(ix, cx)
                            })),
                    )
            })
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_0p5()
                    .child(div().text_sm().child(observed(title)))
                    .when_some(preview, |el, preview| {
                        el.child(
                            div()
                                .truncate()
                                .text_xs()
                                .font_family(theme.mono_font())
                                .text_color(theme.text_muted())
                                .child(observed(&preview)),
                        )
                    }),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .text_xs()
                    .text_color(color)
                    .child(observed(&label)),
            );
        let many = steps.len() > 1;
        v_flex()
            .rounded(theme.radius())
            .border_1()
            .border_color(theme.border())
            .child(header)
            .when(open, |el| {
                el.children(steps.into_iter().enumerate().map(|(j, (sql, step))| {
                    let link = journey.zip(step).map(|(journey, step)| {
                        let id = step.id;
                        Button::new(("tool-step", j))
                            .link_button()
                            .label(format!("Step {}", step.number))
                            .tooltip(concat!("Open in ", notebook!()))
                            .on_click(window.listener_for(view, move |_, _, _, cx| {
                                cx.emit(AskPanelEvent::ShowStep { journey, step: id })
                            }))
                    });
                    let meta = step.filter(|_| many).map(|step| {
                        let failed = step.outcome.error.is_some();
                        div()
                            .text_color(if failed {
                                theme.danger()
                            } else {
                                theme.text_muted()
                            })
                            .child(observed(&journeys::summary(&step.outcome)))
                    });
                    let error = step.and_then(|s| s.outcome.error.clone());
                    v_flex()
                        .id(("tool-read", j))
                        .test_support()
                        .gap_1()
                        .px_3()
                        .py_2()
                        .border_t_1()
                        .border_color(theme.border())
                        .child(
                            div()
                                .text_xs()
                                .font_family(theme.mono_font())
                                .child(observed(&sql.shown)),
                        )
                        .when_some(error, |el, error| {
                            el.child(
                                div()
                                    .text_xs()
                                    .text_color(theme.danger())
                                    .child(observed(&error)),
                            )
                        })
                        .when(link.is_some() || meta.is_some(), |el| {
                            el.child(h_flex().gap_2().text_xs().children(link).children(meta))
                        })
                }))
            })
            .into_any_element()
    }
}

fn observed(value: &str) -> impl IntoElement + use<> {
    let text: SharedString = value.to_owned().into();
    text.clone().test_text(text)
}
