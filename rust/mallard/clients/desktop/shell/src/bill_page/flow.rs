use gpui_kit::{
    base::Button as Plain,
    component::{Icon, Sizable as _, tooltip::Tooltip, v_flex},
    prelude::FluentBuilder as _,
    *,
};
use mallard_journey::Journey;
use uuid::Uuid;

use super::BillPage;
use crate::{
    app::theme::tokens,
    art::bill::Head,
    ask::answer,
    notebook::{ShownStep, journeys, query_graph::TableKey},
};

const PAD: Pixels = px(16.);
const TABLE_H: f32 = 40.;
const STEP_H: f32 = 56.;
const ANSWER_H: f32 = 48.;
const GAP: f32 = 14.;

struct Layout {
    width: f32,
    height: f32,
    table_w: f32,
    step_x: f32,
    step_w: f32,
    answer_x: f32,
    answer_w: f32,
}

impl Layout {
    fn new(width: f32, tables: usize, steps: usize) -> Self {
        let column = |n: usize, h: f32| n as f32 * h + n.saturating_sub(1) as f32 * GAP;
        let height = column(tables, TABLE_H)
            .max(column(steps, STEP_H))
            .max(ANSWER_H);
        let gap = (width * 0.06).min(64.);
        let answer_w = if tables == 0 {
            128.
        } else {
            (width * 0.25).clamp(82., 128.)
        };
        let answer_x = width - answer_w;
        let (table_w, step_x) = if tables == 0 {
            (0., 0.)
        } else {
            let table_w = (answer_x - gap * 2.) * 0.5;
            (table_w, table_w + gap)
        };
        Self {
            width,
            height,
            table_w,
            step_x,
            step_w: answer_x - gap - step_x,
            answer_x,
            answer_w,
        }
    }

    fn top(&self, ix: usize, count: usize, h: f32) -> f32 {
        let total = count as f32 * h + count.saturating_sub(1) as f32 * GAP;
        (self.height - total) / 2. + ix as f32 * (h + GAP)
    }
}

pub(super) fn shown_step(steps: &[ShownStep], picked: Option<Uuid>) -> Option<&ShownStep> {
    picked
        .and_then(|id| steps.iter().find(|s| s.started.id == id))
        .or_else(|| steps.iter().rev().find(|s| s.outcome.row_count.is_some()))
        .or(steps.last())
}

fn step_line(step: &ShownStep) -> String {
    let outcome = &step.outcome;
    if outcome.error.is_some() {
        return "Failed".into();
    }
    if outcome.row_count.is_none() {
        return "running…".into();
    }
    let summary = journeys::summary(outcome);
    match step.reads.join_columns().first() {
        Some(column) => format!("join on {column} · {summary}"),
        None => summary,
    }
}

impl BillPage {
    pub(super) fn render_graph(
        &self,
        journey: &Journey,
        column: Pixels,
        cx: &Context<Self>,
    ) -> AnyElement {
        let theme = tokens(cx);
        let notebook = self.notebook.read(cx);
        let loaded = notebook.shown_steps();
        let steps = loaded.unwrap_or_default();
        let ask = self.ask.read(cx);
        let active = ask.working_on(journey.id);
        let empty = match (loaded, journey.answer.is_some(), active) {
            (None, _, _) => "Loading steps…",
            (_, true, _) => "No queries recorded.",
            (_, false, true) => "Waiting for the first query…",
            _ => "No answer or queries recorded.",
        };
        let shown = shown_step(steps, self.step).map(|s| s.started.id);
        let show_question = ask.has_messages() && !ask.showing(journey.id);
        let diagram = match steps {
            [] => false,
            [step] => journey.answer.is_none() || step.reads.tables().next().is_some(),
            _ => true,
        };
        let overview = v_flex()
            .id(journey.id)
            .flex_none()
            .max_h(relative(0.55))
            .overflow_y_scroll()
            .when(show_question, |el| {
                el.child(
                    v_flex()
                        .flex_none()
                        .gap_1p5()
                        .px(PAD)
                        .pt_5()
                        .when(!diagram, |el| el.pb_5())
                        .child(
                            div()
                                .text_size(px(15.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme.text())
                                .child(journey.question.clone()),
                        )
                        .when_some(journey.answer.clone(), |el, text| {
                            el.child(
                                div()
                                    .text_sm()
                                    .child(answer::answer("bill-past-answer-text", text)),
                            )
                        }),
                )
            })
            .when(diagram, |el| {
                el.child(self.flow(journey, steps, shown, column, cx))
            });
        v_flex()
            .size_full()
            .when(show_question || diagram, |el| el.child(overview))
            .child(self.render_step(steps, shown, empty, cx))
            .into_any_element()
    }

    fn flow(
        &self,
        journey: &Journey,
        steps: &[ShownStep],
        shown: Option<Uuid>,
        column: Pixels,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let theme = tokens(cx);
        let mut tables: Vec<(TableKey, String, String)> = vec![];
        for (key, title, label) in steps.iter().flat_map(|s| s.reads.tables()) {
            if !tables.iter().any(|(k, _, _)| *k == key) {
                tables.push((key, title, label));
            }
        }
        let width = f32::from(column - PAD * 2.);
        let layout = Layout::new(width, tables.len(), steps.len().max(1));
        let hot = steps.iter().find(|s| Some(s.started.id) == shown);
        let mut edges: Vec<(Point<f32>, Point<f32>, bool, bool)> = vec![];
        for (k, step) in steps.iter().enumerate() {
            let is_hot = Some(step.started.id) == shown;
            let pending = step.outcome.row_count.is_none() && step.outcome.error.is_none();
            let sy = layout.top(k, steps.len(), STEP_H) + STEP_H / 2.;
            for (key, _, _) in step.reads.tables() {
                if let Some(t) = tables.iter().position(|(k, _, _)| *k == key) {
                    let ty = layout.top(t, tables.len(), TABLE_H) + TABLE_H / 2.;
                    edges.push((
                        point(layout.table_w, ty),
                        point(layout.step_x, sy),
                        is_hot,
                        pending,
                    ));
                }
            }
            let ay = layout.top(0, 1, ANSWER_H) + ANSWER_H / 2.;
            edges.push((
                point(layout.step_x + layout.step_w, sy),
                point(layout.answer_x, ay),
                is_hot,
                pending,
            ));
        }
        let (edge, accent) = (theme.border_hover().opacity(0.7), theme.accent());
        let lines = canvas(
            |_, _, _| (),
            move |bounds, _, window, _| {
                for (from, to, is_hot, pending) in edges {
                    let at = |p: Point<f32>| bounds.origin + point(px(p.x), px(p.y));
                    let (a, b) = (at(from), at(to));
                    let mid = (a.x + b.x) / 2.;
                    let mut path = PathBuilder::stroke(px(if is_hot { 1.8 } else { 1.3 }));
                    if pending {
                        path = path.dash_array(&[px(4.), px(4.)]);
                    }
                    path.move_to(a);
                    path.cubic_bezier_to(b, point(mid, a.y), point(mid, b.y));
                    if let Ok(path) = path.build() {
                        window.paint_path(path, if is_hot { accent } else { edge });
                    }
                }
            },
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full();
        let node = |x: f32, y: f32, w: f32, h: f32| {
            div()
                .absolute()
                .left(px(x))
                .top(px(y))
                .w(px(w))
                .h(px(h))
                .flex()
                .items_center()
                .gap_1p5()
                .px_2()
                .rounded(px(10.))
                .border_1()
                .border_color(theme.border())
                .bg(theme.surface())
                .overflow_hidden()
                .text_size(px(12.5))
                .text_color(theme.text())
        };
        let table_nodes = tables.iter().enumerate().map(|(i, (key, title, label))| {
            let lit = hot.is_some_and(|s| s.reads.reads(key));
            let label = SharedString::from(label.clone());
            node(
                0.,
                layout.top(i, tables.len(), TABLE_H),
                layout.table_w,
                TABLE_H,
            )
            .id(("bill-table", i))
            .when(lit, |el| el.border_color(accent))
            .tooltip(move |window, cx| Tooltip::new(label.clone()).build(window, cx))
            .when(layout.table_w >= 120., |el| {
                el.child(
                    Icon::new(gpui_kit::assets::IconName::Table)
                        .small()
                        .text_color(theme.text_muted()),
                )
            })
            .child(
                div()
                    .truncate()
                    .text_ellipsis_middle()
                    .font_family(theme.mono_font())
                    .child(title.clone()),
            )
        });
        let step_nodes = steps.iter().enumerate().map(|(k, step)| {
            let id = step.started.id;
            let is_hot = Some(id) == shown;
            let pending = step.outcome.row_count.is_none() && step.outcome.error.is_none();
            let y = layout.top(k, steps.len(), STEP_H);
            let summary = step_line(step);
            Plain::new(("bill-step", k))
                .accessibility_label(format!("Step {}", step.started.step))
                .tooltip(crate::app::layout::full_text(summary.clone()))
                .absolute()
                .left(px(layout.step_x))
                .top(px(y))
                .w(px(layout.step_w))
                .h(px(STEP_H))
                .flex()
                .flex_col()
                .items_start()
                .justify_center()
                .gap_0p5()
                .px_2()
                .rounded(px(10.))
                .border_1()
                .border_color(if is_hot { accent } else { theme.border() })
                .bg(theme.surface())
                .hover(|style| style.border_color(theme.border_hover()))
                .text_size(px(12.5))
                .on_click(cx.listener(move |this, _, _, cx| this.pick_step(Some(id), cx)))
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.text())
                        .child(format!("Step {}", step.started.step)),
                )
                .child(
                    div()
                        .truncate()
                        .text_xs()
                        .text_color(if step.outcome.error.is_some() {
                            theme.danger()
                        } else {
                            theme.text_muted()
                        })
                        .when(pending, |el| el.opacity(0.8))
                        .child(summary),
                )
        });
        let answered = journey.answer.is_some();
        let label = if answered {
            "Answer"
        } else if self.ask.read(cx).working_on(journey.id) {
            "Writing…"
        } else {
            "No answer"
        };
        let answer = node(
            layout.answer_x,
            layout.top(0, 1, ANSWER_H),
            layout.answer_w,
            ANSWER_H,
        )
        .id("bill-answer")
        .test_support()
        .justify_center()
        .font_weight(FontWeight::SEMIBOLD)
        .when(!answered, |el| el.text_color(theme.text_muted()))
        .when(layout.answer_w >= 124., |el| el.child(Head(px(16.))))
        .child(crate::notebook::text(label));
        div().flex_none().p(PAD).child(
            div()
                .relative()
                .w(px(layout.width))
                .h(px(layout.height))
                .child(lines)
                .children(table_nodes)
                .children(step_nodes)
                .child(answer),
        )
    }
}
