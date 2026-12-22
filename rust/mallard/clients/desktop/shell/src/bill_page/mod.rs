mod flow;
mod questions;
mod step;

use gpui_kit::{
    component::{h_flex, v_flex},
    *,
};
use uuid::Uuid;

use crate::{app::theme::tokens, ask::AskPanel, notebook::Notebook};

const QUESTIONS_WIDTH: Pixels = px(240.);

pub(crate) enum BillPageEvent {
    OpenStep(Uuid),
}

impl EventEmitter<BillPageEvent> for BillPage {}

pub struct BillPage {
    ask: Entity<AskPanel>,
    notebook: Entity<Notebook>,
    step: Option<Uuid>,
    visible: bool,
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
        }
    }

    pub(crate) fn set_visible(&mut self, visible: bool, cx: &mut Context<Self>) {
        self.visible = visible;
        self.select_latest(cx);
    }

    fn select_latest(&mut self, cx: &mut Context<Self>) {
        let notebook = self.notebook.read(cx);
        if !self.visible || notebook.selected().is_some() {
            return;
        }
        if let Some(latest) = notebook.rows.first().map(|j| j.id) {
            self.notebook
                .update(cx, |notebook, cx| notebook.select(Some(latest), cx));
        }
    }

    pub(crate) fn follow_live(&mut self, cx: &mut Context<Self>) {
        self.step = None;
        cx.notify();
    }

    pub(crate) fn show_step(&mut self, journey: Uuid, step: Uuid, cx: &mut Context<Self>) {
        self.pick(journey, cx);
        self.step = Some(step);
    }

    fn pick(&mut self, journey: Uuid, cx: &mut Context<Self>) {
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
        self.follow_live(cx);
    }
}

impl Render for BillPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = tokens(cx);
        let rest = window.viewport_size().width - QUESTIONS_WIDTH;
        let chat_width = (rest * 0.5).clamp(px(440.), px(760.));
        let graph_width = rest - chat_width;
        h_flex()
            .id("bill-page")
            .test_support()
            .size_full()
            .items_stretch()
            .child(
                div()
                    .w(QUESTIONS_WIDTH)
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
                    .border_r_1()
                    .border_color(theme.border())
                    .child(self.ask.clone()),
            )
            .child(
                v_flex()
                    .id("bill-graph")
                    .test_support()
                    .flex_1()
                    .min_w_0()
                    .min_h_0()
                    .bg(theme.sidebar())
                    .child(self.render_graph(graph_width, cx)),
            )
    }
}
