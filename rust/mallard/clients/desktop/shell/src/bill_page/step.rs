use gpui_kit::{
    component::{IconName, button::Button, h_flex, v_flex},
    prelude::FluentBuilder as _,
    *,
};
use uuid::Uuid;

use super::{BillPage, BillPageEvent};
use crate::{
    app::theme::{Controls as _, tokens},
    notebook::{ShownStep, journeys, rows::first_rows},
};

impl BillPage {
    pub(super) fn render_step(
        &self,
        steps: &[ShownStep],
        shown: Option<Uuid>,
        empty: &'static str,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let theme = tokens(cx);
        let step = steps.iter().find(|s| Some(s.started.id) == shown);
        let error = self.notebook.read(cx).detail_error().map(str::to_owned);
        v_flex()
            .id("bill-step-detail")
            .test_support()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .border_t_1()
            .border_color(theme.border())
            .bg(theme.surface())
            .when(step.is_none(), |el| {
                el.child(
                    div()
                        .p_4()
                        .text_sm()
                        .text_color(theme.text_muted())
                        .child(crate::notebook::text(error.unwrap_or_else(|| empty.into()))),
                )
            })
            .when_some(step, |el, step| {
                let id = step.started.id;
                let number = step.started.step as usize;
                el.child(
                    h_flex()
                        .gap_2()
                        .flex_none()
                        .px_4()
                        .pt_3()
                        .pb_1()
                        .child(
                            h_flex()
                                .flex_1()
                                .min_w_0()
                                .flex_wrap()
                                .gap_x_2p5()
                                .child(
                                    div()
                                        .text_size(px(15.))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .child(format!("Step {number}")),
                                )
                                .child(
                                    div()
                                        .text_sm()
                                        .text_color(theme.text_muted())
                                        .child(journeys::summary(&step.outcome)),
                                ),
                        )
                        .child(
                            Button::new("bill-open-step")
                                .quiet_button()
                                .icon(IconName::ExternalLink)
                                .label("Open in Explore")
                                .on_click(cx.listener(move |_, _, _, cx| {
                                    cx.emit(BillPageEvent::OpenStep(id))
                                })),
                        ),
                )
                .child(
                    div()
                        .px_4()
                        .py_2()
                        .text_sm()
                        .font_family(theme.mono_font())
                        .child(step.shown_sql.clone()),
                )
                .when_some(step.cache_hint(), |el, hint| {
                    el.child(
                        div()
                            .px_4()
                            .pb_2()
                            .text_sm()
                            .text_color(theme.text_muted())
                            .child(crate::notebook::text(hint)),
                    )
                })
                .when_some(step.outcome.error.clone(), |el, error| {
                    el.child(
                        div()
                            .px_4()
                            .pb_2()
                            .text_sm()
                            .text_color(theme.danger())
                            .child(error),
                    )
                })
                .when_some(
                    step.first_rows
                        .as_ref()
                        .filter(|rows| !rows.columns.is_empty()),
                    |el, rows| el.child(div().px_4().pb_4().child(first_rows(number, rows, cx))),
                )
            })
    }
}
