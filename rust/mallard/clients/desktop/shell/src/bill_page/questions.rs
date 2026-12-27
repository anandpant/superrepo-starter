use chrono::{Local, TimeZone as _};
use gpui_kit::{
    base::Button as Plain,
    component::{Disableable as _, button::Button, v_flex},
    prelude::FluentBuilder as _,
    *,
};
use mallard_journey::Journey;

use super::BillPage;
use crate::app::theme::{Controls as _, tokens};

impl BillPage {
    pub(super) fn render_questions(&self, _: &Window, cx: &Context<Self>) -> impl IntoElement {
        let theme = tokens(cx);
        let notebook = self.notebook.read(cx);
        let selected = notebook.selected();
        let rows = notebook.rows.iter().enumerate().map(|(ix, journey)| {
            let id = journey.id;
            let here = selected == Some(id);
            let meta = match notebook.source_of(id) {
                Some(source) => format!(
                    "{} · {}",
                    crate::composition::composition(cx).name(source),
                    when(journey)
                ),
                None => when(journey),
            };
            Plain::new(("bill-question", ix))
                .accessibility_label(journey.question.clone())
                .tooltip(crate::app::layout::full_text(journey.question.clone()))
                .w_full()
                .flex()
                .flex_col()
                .items_start()
                .gap_0p5()
                .px_2p5()
                .py_2()
                .rounded(px(8.))
                .when(here, |el| el.bg(theme.panel()))
                .hover(|style| style.bg(theme.panel()))
                .on_click(cx.listener(move |this, _, _, cx| this.pick(id, cx)))
                .child(
                    div()
                        .w_full()
                        .line_clamp(2)
                        .text_ellipsis()
                        .text_sm()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme.text())
                        .child(journey.question.clone()),
                )
                .child(
                    div()
                        .w_full()
                        .truncate()
                        .text_xs()
                        .text_color(theme.text_muted())
                        .child(meta),
                )
        });
        v_flex()
            .size_full()
            .px_2p5()
            .pt_4()
            .gap_3()
            .child(
                Button::new("new-question")
                    .secondary_button()
                    .icon(gpui_kit::assets::IconName::SquarePen)
                    .label("New question")
                    .disabled(self.ask.read(cx).is_busy())
                    .on_click(cx.listener(|this, _, window, cx| this.new_question(window, cx))),
            )
            .child(
                v_flex()
                    .id("bill-questions")
                    .test_support()
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .gap_0p5()
                    .pb_4()
                    .children(rows),
            )
    }
}

fn when(journey: &Journey) -> String {
    let Some(at) = Local
        .timestamp_opt(journey.started_at.unix_timestamp(), 0)
        .single()
    else {
        return String::new();
    };
    let today = Local::now().date_naive();
    match (today - at.date_naive()).num_days() {
        0 => at.format("%H:%M").to_string(),
        1 => at.format("yesterday %H:%M").to_string(),
        _ => at.format("%b %-d").to_string(),
    }
}
