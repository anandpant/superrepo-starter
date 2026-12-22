use gpui_kit::{
    TestSupportExt as _, base::TestTextExt as _, component::v_flex, prelude::FluentBuilder as _, *,
};

pub fn problem(
    id: &'static str,
    message: SharedString,
    cx: &App,
) -> impl ParentElement + IntoElement + use<> {
    v_flex()
        .id(id)
        .test_support()
        .w_full()
        .min_w_0()
        .flex_shrink_0()
        .gap_1()
        .px_2()
        .py_1p5()
        .bg(tokens(cx).danger_surface())
        .text_sm()
        .child(
            div()
                .id("message")
                .max_h(px(150.))
                .overflow_y_scroll()
                .text_color(tokens(cx).danger())
                .when(message.contains('\n'), |el| {
                    el.font_family(tokens(cx).mono_font())
                })
                .child(message.clone())
                .test_text(message),
        )
}

use crate::{app::Command, app::theme::tokens};

pub fn action(
    id: &'static str,
    label: &'static str,
    command: Command,
) -> gpui_kit::component::button::Button {
    use crate::app::theme::Controls as _;
    use gpui_kit::component::button::Button;
    Button::new(id)
        .recovery_button()
        .label(label)
        .on_click(command.on_click())
}

#[derive(Clone, Debug)]
pub struct Problem {
    pub message: SharedString,
    pub(crate) label: &'static str,
    pub(crate) command: Command,
}

impl Problem {
    pub fn new(message: impl Into<SharedString>, label: &'static str, command: Command) -> Self {
        Self {
            message: message.into(),
            label,
            command,
        }
    }

    pub fn render(&self, id: &'static str, cx: &App) -> impl IntoElement + use<> {
        let buttons = gpui_kit::component::h_flex()
            .gap_1()
            .child(action("recover", self.label, self.command.clone()))
            .when(self.command == Command::Sources, |buttons| {
                buttons.child(action("retry-query", "Retry", Command::Run))
            });
        problem(id, self.message.clone(), cx).child(buttons)
    }
}
impl std::fmt::Display for Problem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}
