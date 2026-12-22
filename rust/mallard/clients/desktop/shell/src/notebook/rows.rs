use gpui_kit::{
    component::{h_flex, scroll::ScrollableElement as _, v_flex},
    prelude::FluentBuilder as _,
    *,
};
use mallard_source::ResultRows;

use super::view::text;
use crate::app::theme::tokens;

pub(crate) fn first_rows(number: usize, result: &ResultRows, cx: &App) -> impl IntoElement + use<> {
    let theme = tokens(cx);
    let columns: Vec<_> = result
        .columns
        .iter()
        .enumerate()
        .map(|(index, column)| {
            let name = &column.name;
            let cells: Vec<_> = result
                .rows
                .iter()
                .map(|row| match row.get(index) {
                    Some(v) if v.get().starts_with('"') => {
                        serde_json::from_str::<String>(v.get()).expect("valid JSON string")
                    }
                    Some(v) => v.get().to_owned(),
                    None => String::from("—"),
                })
                .collect();
            let width = cells
                .iter()
                .map(|s| s.chars().count())
                .max()
                .unwrap_or(0)
                .max(name.chars().count())
                .max(
                    column
                        .data_type
                        .as_deref()
                        .unwrap_or_default()
                        .chars()
                        .count(),
                );
            v_flex()
                .min_w(px(72.))
                .w(px((width as f32 * 7.5 + 20.).clamp(72., 320.)))
                .flex_shrink_0()
                .child(
                    v_flex()
                        .bg(theme.raised())
                        .px_2()
                        .py_1()
                        .font_weight(FontWeight::MEDIUM)
                        .child(div().truncate().child(text(name.clone())))
                        .when_some(column.data_type.clone(), |el, ty| {
                            el.child(
                                div()
                                    .truncate()
                                    .text_color(theme.text_muted())
                                    .child(text(ty)),
                            )
                        }),
                )
                .children(
                    cells
                        .into_iter()
                        .map(|s| div().px_2().py_0p5().truncate().child(text(s))),
                )
        })
        .collect();
    div()
        .id(("first-rows", number))
        .test_support()
        .self_start()
        .max_w_full()
        .border_1()
        .border_color(theme.border())
        .rounded(theme.radius_small())
        .overflow_hidden()
        .text_xs()
        .font_family(theme.mono_font())
        .child(
            h_flex()
                .items_start()
                .pb_2()
                .children(columns)
                .overflow_x_scrollbar()
                .id(("first-rows-scroll", number)),
        )
}
