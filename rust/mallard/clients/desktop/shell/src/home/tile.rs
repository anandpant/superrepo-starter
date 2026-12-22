use gpui_kit::{
    base::{Button, TestTextExt as _},
    component::{h_flex, v_flex},
    prelude::FluentBuilder as _,
    *,
};

use super::{Home, status::Line};
use crate::composition::HomeTile;
use crate::{
    app::{Command, theme::tokens},
    art::duck::DuckArt,
};

pub(super) fn tile(
    HomeTile {
        duck,
        title,
        line,
        page,
    }: HomeTile,
    art: Pixels,
    hovered: bool,
    play: usize,
    cx: &Context<Home>,
) -> impl IntoElement + use<> {
    let theme = tokens(cx);
    let (text, trouble, pending) = match line {
        Line::Pending(text) => (text, false, true),
        Line::Plain(text) => (text, false, false),
        Line::Trouble(text) => (text, true, false),
    };
    let label: SharedString = format!("{title}, {text}").into();
    let command = Command::ShowPage(page);
    div()
        .id(("home-tile-hover", duck as usize))
        .flex_1()
        .min_w_0()
        .on_hover(cx.listener(move |this, hovered: &bool, _, cx| this.hover(duck, *hovered, cx)))
        .child(
            Button::new(("home-tile", duck as usize))
                .accessibility_label(label)
                .w_full()
                .flex()
                .flex_col()
                .items_center()
                .pt_7()
                .px_6()
                .pb_9()
                .rounded(px(24.))
                .bg(theme.panel())
                .hover(|style| style.bg(theme.hover()))
                .on_click(command.on_click())
                .child(DuckArt::new(duck, art, hovered, play))
                .child(
                    v_flex()
                        .mt(px(18.))
                        .items_center()
                        .child(
                            div()
                                .text_size(px(24.))
                                .font_weight(FontWeight::BOLD)
                                .text_color(theme.text())
                                .child(title),
                        )
                        .child(
                            h_flex()
                                .mt_1p5()
                                .min_h(px(20.))
                                .gap_2()
                                .text_size(px(14.))
                                .line_height(px(20.))
                                .text_color(if trouble {
                                    theme.text()
                                } else if pending {
                                    theme.text_faint()
                                } else {
                                    theme.text_muted()
                                })
                                .when(trouble, |el| {
                                    el.child(
                                        div()
                                            .size(px(8.))
                                            .flex_none()
                                            .rounded_full()
                                            .bg(theme.danger()),
                                    )
                                })
                                .child(div().truncate().child(text.clone().test_text(text))),
                        ),
                ),
        )
}
