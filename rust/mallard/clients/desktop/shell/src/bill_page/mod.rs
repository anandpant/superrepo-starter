mod flow;
mod questions;
mod step;

use gpui_kit::{
    component::{h_flex, v_flex},
    prelude::FluentBuilder as _,
    *,
};
use mallard_journey::Journey;
use uuid::Uuid;

use crate::{
    app::theme::tokens,
    art::duck::{Duck, DuckArt},
    ask::{AskPanel, answer},
    notebook::Notebook,
};

pub(crate) enum BillPageEvent {
    OpenStep(Uuid),
}

impl EventEmitter<BillPageEvent> for BillPage {}

pub struct BillPage {
    ask: Entity<AskPanel>,
    notebook: Entity<Notebook>,
    step: Option<Uuid>,
    visible: bool,
    composing: bool,
    _observing: [Subscription; 2],
}

impl BillPage {
    pub(crate) fn new(
        ask: Entity<AskPanel>,
        notebook: Entity<Notebook>,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            _observing: [
                cx.observe(&ask, |_, _, cx| cx.notify()),
                cx.observe(&notebook, |this, _, cx| {
                    this.select_latest(cx);
                    cx.notify();
                }),
            ],
            ask,
            notebook,
            step: None,
            visible: false,
            composing: false,
        }
    }

    pub(crate) fn set_visible(&mut self, visible: bool, cx: &mut Context<Self>) {
        self.visible = visible;
        self.select_latest(cx);
    }

    fn select_latest(&mut self, cx: &mut Context<Self>) {
        let notebook = self.notebook.read(cx);
        if !self.visible || self.composing || notebook.selected().is_some() {
            return;
        }
        if let Some(latest) = notebook.rows.first().map(|j| j.id) {
            self.notebook
                .update(cx, |notebook, cx| notebook.select(Some(latest), cx));
        }
    }

    pub(crate) fn follow_live(&mut self, cx: &mut Context<Self>) {
        self.composing = false;
        self.step = None;
        cx.notify();
    }

    pub(crate) fn show_step(&mut self, journey: Uuid, step: Uuid, cx: &mut Context<Self>) {
        self.pick(journey, cx);
        self.step = Some(step);
    }

    fn pick(&mut self, journey: Uuid, cx: &mut Context<Self>) {
        self.composing = false;
        if self.notebook.read(cx).selected() != Some(journey) {
            self.step = None;
        }
        self.notebook
            .update(cx, |notebook, cx| notebook.select(Some(journey), cx));
        cx.notify();
    }

    fn pick_step(&mut self, step: Option<Uuid>, cx: &mut Context<Self>) {
        self.step = step;
        cx.notify();
    }

    fn new_question(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.ask.update(cx, |ask, cx| {
            ask.close(cx);
            ask.open(window, cx);
        });
        self.composing = true;
        self.step = None;
        self.notebook
            .update(cx, |notebook, cx| notebook.select(None, cx));
        cx.notify();
    }

    fn render_saved(&self, journey: Option<&Journey>, cx: &App) -> AnyElement {
        let theme = tokens(cx);
        let Some(journey) = journey else {
            return v_flex()
                .flex_1()
                .min_h_0()
                .items_center()
                .justify_center()
                .gap_4()
                .px_6()
                .text_center()
                .text_color(theme.text_muted())
                .child(DuckArt::new(Duck::Bill, px(180.), false, 0))
                .child(self.ask.read(cx).hint())
                .into_any_element();
        };
        v_flex()
            .id("bill-saved")
            .test_support()
            .flex_1()
            .min_h_0()
            .child(
                v_flex()
                    .id(journey.id)
                    .size_full()
                    .overflow_y_scroll()
                    .gap_4()
                    .p_6()
                    .child(
                        div()
                            .text_lg()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.text())
                            .child(crate::notebook::text(journey.question.clone())),
                    )
                    .when_some(journey.answer.clone(), |el, text| {
                        el.child(answer::answer("bill-past-answer-text", text))
                    }),
            )
            .into_any_element()
    }
}

impl Render for BillPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = tokens(cx);
        let width = window.viewport_size().width;
        let questions_width = (width * 0.2).min(px(240.));
        let rest = width - questions_width;
        let notebook = self.notebook.read(cx);
        let journey = notebook.selected().and_then(|id| notebook.journey(id));
        let chat_width = if journey.is_some() { rest * 0.5 } else { rest }.min(px(760.));
        let graph_width = rest - chat_width;
        h_flex()
            .id("bill-page")
            .test_support()
            .size_full()
            .items_stretch()
            .child(
                div()
                    .w(questions_width)
                    .flex_none()
                    .border_r_1()
                    .border_color(theme.border())
                    .child(self.render_questions(window, cx)),
            )
            .child(
                v_flex()
                    .w(chat_width)
                    .flex_none()
                    .min_h_0()
                    .when(journey.is_none(), |el| el.mx_auto())
                    .when(journey.is_some(), |el| {
                        el.border_r_1().border_color(theme.border())
                    })
                    .when(!self.ask.read(cx).has_messages(), |el| {
                        el.child(self.render_saved(journey, cx))
                    })
                    .child(self.ask.clone()),
            )
            .when_some(journey, |el, journey| {
                el.child(
                    v_flex()
                        .id("bill-graph")
                        .test_support()
                        .flex_1()
                        .min_w_0()
                        .min_h_0()
                        .bg(theme.sidebar())
                        .child(self.render_graph(journey, graph_width, cx)),
                )
            })
    }
}
