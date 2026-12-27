use std::rc::Rc;

use gpui_kit::{
    base::{ElementExt as _, TestTextExt as _},
    component::{IconName, button::Button, h_flex, list::ListItem, tooltip::Tooltip, v_flex},
    prelude::FluentBuilder as _,
    *,
};
use mallard_journey::Journey;
use uuid::Uuid;

use super::{
    journeys::{self, ShownStep},
    panel::{Hovered, Notebook, NotebookEvent},
};
use crate::{
    app::{
        Command,
        theme::{Controls as _, tokens},
    },
    ask::answer,
};

const STEP_LINK: &str = "mallard-step:";

impl Render for Notebook {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.render_detail(cx)
            .unwrap_or_else(|| self.render_list(cx))
    }
}

impl Notebook {
    fn render_list(&self, cx: &Context<Self>) -> AnyElement {
        let theme = tokens(cx);
        let rows = self.rows.iter().enumerate().map(|(ix, journey)| {
            let id = journey.id;
            let cursor = self.keys.cursor == ix;
            let selected = self.selected() == Some(id);
            let item = ListItem::new(("journey", ix))
                .py_2()
                .accessibility_label(journey.question.clone())
                .selected(selected || cursor)
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.open_journey(id, window, cx);
                }))
                .child(
                    v_flex()
                        .w_full()
                        .min_w_0()
                        .gap_1()
                        .child(
                            div()
                                .text_sm()
                                .font_weight(FontWeight::MEDIUM)
                                .child(text(journey.question.clone())),
                        )
                        .child(
                            div()
                                .truncate()
                                .text_xs()
                                .text_color(theme.text_muted())
                                .child(text(journeys::author(journey))),
                        )
                        .child(
                            h_flex()
                                .flex_wrap()
                                .gap_2()
                                .text_xs()
                                .child(status(journey, self.local_source(journey.id).is_some(), cx))
                                .child(
                                    div()
                                        .text_color(theme.text_muted())
                                        .child(text(journeys::when(journey))),
                                ),
                        ),
                );
            let anchor = self.anchor.clone();
            item.when(cursor, |el| {
                el.on_prepaint(move |bounds, _, _| anchor.set(bounds.bottom_left()))
            })
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |_, event: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    cx.emit(NotebookEvent::JourneyMenu {
                        ix,
                        at: event.position,
                    });
                }),
            )
        });
        v_flex()
            .size_full()
            .when_some(self.connection_error.clone(), |el, error| {
                el.child(
                    v_flex()
                        .p_2()
                        .gap_1()
                        .text_xs()
                        .text_color(theme.warning())
                        .child(concat!("Reconnecting to ", notebook!(), "…"))
                        .child(text(error)),
                )
            })
            .when(
                self.rows.is_empty() && self.connection_error.is_none(),
                |el| {
                    el.child(
                        div()
                            .p_3()
                            .text_sm()
                            .text_color(theme.text_muted())
                            .child(text(if self.remote_location().is_none() {
                                "Bill’s questions are saved on this device."
                            } else if self.loaded {
                                concat!("Nothing in ", notebook!(), " yet.")
                            } else {
                                concat!("Loading ", notebook!(), "…")
                            })),
                    )
                },
            )
            .child(
                div()
                    .id("journeys")
                    .test_support()
                    .key_context("JourneyList")
                    .track_focus(&self.keys.focus)
                    .track_scroll(&self.keys.scroll)
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .py_1()
                    .children(rows),
            )
            .into_any_element()
    }

    fn render_detail(&self, cx: &Context<Self>) -> Option<AnyElement> {
        if !self.open {
            return None;
        }
        let journey = self.journey(self.selected()?)?;
        let theme = tokens(cx);
        let steps = self.steps.as_deref().unwrap_or(&[]);
        let id = journey.id;
        let graph = self.graph(journey);
        Some(
            v_flex()
                .id("journey-detail")
                .test_support()
                .key_context("JourneyDetail")
                .track_focus(&self.keys.focus)
                .track_scroll(&self.scroll)
                .size_full()
                .overflow_y_scroll()
                .p_3()
                .gap_4()
                .when(self.connection_error.is_some(), |el| {
                    el.child(div().text_sm().text_color(theme.warning()).child(concat!(
                        "Reconnecting to ",
                        notebook!(),
                        "…"
                    )))
                })
                .child(
                    v_flex()
                        .gap_2()
                        .child(
                            h_flex()
                                .justify_between()
                                .child(status(journey, self.local_source(journey.id).is_some(), cx))
                                .child(
                                    Command::CloseJourney
                                        .button("back-to-journeys")
                                        .quiet_button()
                                        .icon(IconName::ArrowLeft)
                                        .tooltip(Command::CloseJourney.hint()),
                                ),
                        )
                        .child(
                            div()
                                .text_lg()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(text(journey.question.clone())),
                        )
                        .child(
                            div()
                                .text_sm()
                                .text_color(theme.text_muted())
                                .child(format!(
                                    "{}   ·   {}",
                                    journeys::author(journey),
                                    journeys::when(journey)
                                )),
                        ),
                )
                .when_some(journey.answer.as_ref(), |el, answer| {
                    el.child(
                        v_flex()
                            .id("journey-answer")
                            .test_support()
                            .gap_2()
                            .border_l_2()
                            .border_color(theme.link())
                            .pl_3()
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child("Answer"),
                            )
                            .child(self.answer_citations(journey, answer, cx)),
                    )
                })
                .when_some(graph, |el, graph| {
                    el.child(self.query_graph(&graph, self.catalog(id), cx))
                })
                .child(
                    v_flex()
                        .gap_2()
                        .child(
                            div()
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child("Steps"),
                        )
                        .when_some(self.detail_error.clone(), |el, error| {
                            el.child(
                                h_flex()
                                    .gap_2()
                                    .child(
                                        div()
                                            .text_sm()
                                            .text_color(theme.danger())
                                            .child(text(error)),
                                    )
                                    .child(
                                        Button::new("retry-journey")
                                            .secondary_button()
                                            .label("Retry")
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.retry(id, cx);
                                            })),
                                    ),
                            )
                        })
                        .when(steps.is_empty() && self.detail_error.is_none(), |el| {
                            el.child(div().text_sm().text_color(theme.text_muted()).child(text(
                                if self.steps.is_none() {
                                    "Loading steps…"
                                } else {
                                    "No steps recorded yet."
                                },
                            )))
                        }),
                )
                .children(steps.iter().map(|step| self.step_card(step, cx)))
                .into_any_element(),
        )
    }

    fn answer_citations(
        &self,
        journey: &Journey,
        answer: &str,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let cited: Vec<_> = journey
            .step_ids
            .iter()
            .filter_map(|id| self.step(*id))
            .collect();
        let mut prose = String::new();
        let mut targets = Vec::new();
        for part in answer.split_inclusive(']') {
            let reference = part
                .strip_suffix(']')
                .and_then(|s| s.rsplit_once('['))
                .and_then(|(prefix, marker)| {
                    let id = Uuid::parse_str(marker).ok();
                    let number = marker
                        .strip_prefix("Step ")
                        .unwrap_or(marker)
                        .parse::<i32>()
                        .ok();
                    cited
                        .iter()
                        .find(|s| Some(s.started.id) == id || Some(s.started.step) == number)
                        .map(|s| (prefix, *s))
                });
            if let Some((prefix, step)) = reference {
                prose.push_str(prefix);
                prose.push_str(&format!(
                    r"[\[{}\]]({STEP_LINK}{})",
                    step.started.step, step.started.id
                ));
                targets.push(step.started.id);
            } else {
                prose.push_str(part);
            }
        }
        let missing: Vec<_> = cited
            .into_iter()
            .filter(|step| !targets.contains(&step.started.id))
            .map(|s| (s.started.id, s.started.step as usize))
            .collect();
        let view = cx.entity().downgrade();
        v_flex()
            .gap_1()
            .child(div().id("answer-text").test_support().child(
                answer::answer("answer-links", prose).on_link_click(move |url, _, _, cx| {
                    match url
                        .strip_prefix(STEP_LINK)
                        .and_then(|id| Uuid::parse_str(id).ok())
                    {
                        Some(id) => {
                            _ = view.update(cx, |_, cx| cx.emit(NotebookEvent::OpenStep(id)));
                        }
                        None => answer::open_web_link(url, cx),
                    }
                }),
            ))
            .when(!missing.is_empty(), |el| {
                el.child(
                    h_flex()
                        .flex_wrap()
                        .gap_2()
                        .children(missing.into_iter().map(|(id, number)| {
                            Button::new(("citation", number))
                                .link_button()
                                .label(format!("Step {number}"))
                                .tooltip(Command::OpenStep.control_label())
                                .on_click(cx.listener(move |_, _, _, cx| {
                                    cx.emit(NotebookEvent::OpenStep(id))
                                }))
                        })),
                )
            })
    }

    fn step_card(&self, step: &ShownStep, cx: &Context<Self>) -> impl IntoElement + use<> {
        let theme = tokens(cx);
        let (id, number) = (step.started.id, step.started.step as usize);
        let meta = &step.outcome;
        let anchor = Rc::new(std::cell::Cell::new(Point::default()));
        let measured = anchor.clone();
        let started = step.started.started_at.to_offset(time::UtcOffset::UTC);
        let started = format!(
            "Started {:02}:{:02}:{:02} UTC",
            started.hour(),
            started.minute(),
            started.second()
        );
        let summary = match (meta.row_count, meta.snapshot_id) {
            (Some(_), Some(snapshot)) if meta.error.is_none() => {
                format!("{} · snapshot {snapshot}", journeys::summary(meta))
            }
            _ => journeys::summary(meta),
        };
        let focused = self.focus_step == Some(id)
            || matches!(&self.hovered, Some(Hovered::Table(key)) if step.reads.reads(key));
        v_flex()
            .gap_2()
            .p_3()
            .border_1()
            .border_color(theme.border())
            .rounded(theme.radius())
            .when(focused, |el| el.border_color(theme.link()))
            .id(("journey-step", number))
            .test_support()
            .key_context("JourneyStep")
            .on_prepaint(move |bounds, _, _| measured.set(bounds.origin))
            .on_action(
                cx.listener(move |this, action: &Command, window, cx| match action {
                    Command::ItemMenu => {
                        let focus = window
                            .focused(cx)
                            .unwrap_or_else(|| this.keys.focus.clone());
                        cx.emit(NotebookEvent::StepMenu {
                            step: id,
                            focus,
                            at: anchor.get(),
                        });
                    }
                    Command::CopySql => {
                        if let Some(step) = this.step(id) {
                            cx.write_to_clipboard(ClipboardItem::new_string(
                                step.started.sql.clone(),
                            ));
                        }
                    }
                    _ => cx.propagate(),
                }),
            )
            .cursor_pointer()
            .hover(|el| el.border_color(theme.border_hover()))
            .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                this.hover(Hovered::Step(id), *hovered, cx)
            }))
            .on_click(cx.listener(move |_, _, _, cx| cx.emit(NotebookEvent::OpenStep(id))))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    cx.emit(NotebookEvent::StepMenu {
                        step: id,
                        focus: this.keys.focus.clone(),
                        at: event.position,
                    });
                }),
            )
            .child(
                h_flex()
                    .justify_between()
                    .child(
                        Button::new(("open-step", number))
                            .link_button()
                            .label(format!("Step {number}"))
                            .tooltip(Command::OpenStep.control_label())
                            .on_click(cx.listener(move |_, _, _, cx| {
                                cx.stop_propagation();
                                cx.emit(NotebookEvent::OpenStep(id));
                            })),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme.text_muted())
                            .id(("step-time", number))
                            .tooltip(move |window, cx| {
                                Tooltip::new(started.clone()).build(window, cx)
                            })
                            .child(text(summary)),
                    ),
            )
            .child(
                div()
                    .text_sm()
                    .font_family(theme.mono_font())
                    .child(text(step.shown_sql.clone())),
            )
            .when_some(step.cache_hint(), |el, hint| {
                el.child(
                    div()
                        .text_xs()
                        .text_color(theme.text_muted())
                        .child(text(hint)),
                )
            })
            .when(!step.started.params.is_empty(), |el| {
                el.child(
                    div().text_xs().text_color(theme.text_muted()).child(
                        step.started
                            .params
                            .iter()
                            .enumerate()
                            .map(|(i, v)| format!("${} = {v}", i + 1))
                            .collect::<Vec<_>>()
                            .join("  ·  "),
                    ),
                )
            })
            .when_some(meta.error.clone(), |el, error| {
                el.child(
                    div()
                        .text_sm()
                        .text_color(theme.danger())
                        .child(text(error)),
                )
            })
            .when_some(
                step.first_rows
                    .as_ref()
                    .filter(|result| !result.columns.is_empty()),
                |el, result| el.child(super::rows::first_rows(number, result, cx)),
            )
    }
}

fn status(journey: &Journey, local: bool, cx: &App) -> impl IntoElement + use<> {
    let muted = tokens(cx).text_muted();
    let (label, color) = if journey.answer.is_some() {
        ("Answered", tokens(cx).success())
    } else {
        ("Unanswered", muted)
    };
    h_flex()
        .gap_1p5()
        .text_xs()
        .child(div().size(px(6.)).rounded_full().bg(color))
        .child(text(label))
        .when(local, |row| {
            row.child(div().text_color(muted).child(text("· Local")))
        })
}

pub(crate) fn text(value: impl Into<SharedString>) -> impl IntoElement {
    let value = value.into();
    value.clone().test_text(value)
}
