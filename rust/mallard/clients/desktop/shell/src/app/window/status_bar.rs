use super::*;

impl MallardWindow {
    pub(super) fn render_status(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let tab = self.active_tab().read(cx);
        let (text, tone) = tab.status_line(cx);
        let theme = tokens(cx);
        let color = match tone {
            Tone::Plain => theme.text_muted(),
            Tone::Warning => theme.warning(),
        };
        h_flex()
            .flex_none()
            .h(crate::app::layout::STATUS_HEIGHT)
            .px_2()
            .gap_2()
            .text_sm()
            .bg(theme.panel())
            .border_t_1()
            .border_color(theme.edge())
            .child(self.source_picker.clone())
            .children(self.source_picker.read(cx).other_source().map(|other| {
                let label = format!("Switch to {}", composition(cx).name(other));
                Button::new("switch-other")
                    .inline_button()
                    .icon(IconName::ArrowRight)
                    .accessibility_label(label.clone())
                    .tooltip(Command::OtherSource.hint_for(&label))
                    .on_click(Command::OtherSource.on_click())
            }))
            .child(
                div()
                    .id("run-status")
                    .test_support()
                    .min_w_0()
                    .truncate()
                    .tooltip(crate::app::layout::full_text(text.clone()))
                    .flex_1()
                    .text_color(color)
                    .child(text.clone().test_text(text)),
            )
            .when(self.ask_panel != Some(AskView::Ask), |el| {
                let bill = self.status_bill.clone();
                let label = Command::OpenAsk.control_label();
                el.child(
                    div()
                        .id("open-ask-hover")
                        .on_hover(move |hovered, _, cx| {
                            bill.update(cx, |bill, cx| bill.hover(*hovered, cx))
                        })
                        .child(
                            Button::new("open-ask")
                                .secondary_button()
                                .track_focus(&self.ask_button_focus)
                                .child(self.status_bill.clone())
                                .child(label)
                                .child(Kbd::label(Command::OpenAsk.shortcut_label()))
                                .accessibility_label(label)
                                .tooltip(Command::OpenAsk.hint())
                                .on_click(Command::OpenAsk.on_click()),
                        ),
                )
            })
    }
}
