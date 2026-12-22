use super::*;

impl MallardWindow {
    pub(super) fn render_title_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let dark = cx.theme().is_dark();
        let switch = if dark {
            "Switch to light appearance"
        } else {
            "Switch to dark appearance"
        };
        let control = |el: AnyElement| {
            div()
                .flex_none()
                .h_full()
                .flex()
                .items_center()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(el)
        };
        let run = if self.active_tab().read(cx).is_running() {
            Command::CancelRun
                .button("cancel")
                .secondary_button()
                .icon(IconName::Square)
                .tooltip(Command::CancelRun.shortcut_label())
        } else {
            Command::Run
                .button("run")
                .primary_button()
                .icon(IconName::Play)
                .tooltip(Command::Run.hint_for("Run the selection, or everything"))
        };
        let explore = self.page == Page::Explore;
        let connected = self.source_picker.read(cx).has_current();
        let pages: Vec<_> = composition(cx)
            .features
            .iter()
            .flat_map(|f| f.pages())
            .filter(|page| self.features.iter().any(|f| f.page_available(page.id, cx)))
            .collect();
        let nav = |id: &str| SharedString::from(format!("nav-{id}"));
        let primary = pages
            .iter()
            .filter(|page| matches!(page.nav, crate::composition::Nav::Primary))
            .map(|page| (nav(page.id), Page::Feature(page.id)));
        let links = [(nav("explore"), Page::Explore)]
            .into_iter()
            .chain(primary)
            .chain([(nav("bill"), Page::Bill)])
            .map(|(id, page)| {
                control(
                    nav_link(id, Command::ShowPage(page), self.page == page, cx).into_any_element(),
                )
            });
        let theme = tokens(cx);
        let quiet: Vec<_> = pages
            .iter()
            .filter(|page| matches!(page.nav, crate::composition::Nav::Quiet))
            .map(|page| {
                let dot = self
                    .features
                    .iter()
                    .find_map(|f| f.page_dot(page.id, cx))
                    .unwrap_or(theme.text_faint());
                let here = self.page == Page::Feature(page.id);
                control(
                    quiet_link(nav(page.id), Page::Feature(page.id), here, dot, cx)
                        .into_any_element(),
                )
            })
            .collect();
        TitleBar::new()
            .h(crate::app::layout::TITLE_BAR_HEIGHT)
            .when(!cfg!(target_os = "macos"), |bar| bar.pl_3())
            .child(
                h_flex()
                    .id("title")
                    .test_support()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .gap_1()
                    .child(control(
                        home_link(self.page == Page::Home, cx).into_any_element(),
                    ))
                    .when(connected, |el| el.children(links)),
            )
            .child(
                h_flex()
                    .flex_none()
                    .h_full()
                    .gap_2()
                    .pr_3()
                    .when(explore, |el| {
                        el.child(control(self.render_history_button(cx.entity().downgrade())))
                            .child(control(run.into_any_element()))
                            .child(control(
                                Button::new("command-palette")
                                    .inline_button()
                                    .child(Kbd::label(Command::OpenPalette.shortcut_label()))
                                    .accessibility_label(Command::OpenPalette.control_label())
                                    .tooltip(Command::OpenPalette.control_label())
                                    .on_click(Command::OpenPalette.on_click())
                                    .into_any_element(),
                            ))
                    })
                    .children(quiet)
                    .child(control(
                        Button::new("appearance")
                            .quiet_button()
                            .icon(if dark {
                                gpui_kit::assets::IconName::Sun
                            } else {
                                gpui_kit::assets::IconName::Moon
                            })
                            .accessibility_label(switch)
                            .tooltip(switch)
                            .on_click(Command::ToggleAppearance.on_click())
                            .into_any_element(),
                    )),
            )
    }
}

fn home_link(here: bool, cx: &App) -> impl IntoElement {
    let theme = tokens(cx);
    let command = Command::ShowPage(Page::Home);
    gpui_kit::base::Button::new("nav-home")
        .accessibility_label(command.control_label())
        .flex()
        .items_center()
        .gap_2()
        .h(px(34.))
        .pl_1p5()
        .pr_2p5()
        .mr_2()
        .rounded(px(8.))
        .when(here, |el| el.bg(theme.hover()))
        .hover(|style| style.bg(theme.hover()))
        .tooltip(crate::app::layout::full_text(command.control_label()))
        .on_click(command.on_click())
        .child(crate::art::icon::Mark(px(24.)))
        .child(
            div()
                .text_base()
                .font_weight(FontWeight::SEMIBOLD)
                .child("Mallard"),
        )
}

fn nav_link(id: SharedString, command: Command, here: bool, cx: &App) -> impl IntoElement {
    let theme = tokens(cx);
    let label = command.control_label();
    gpui_kit::base::Button::new(id)
        .accessibility_label(label)
        .h_full()
        .flex()
        .items_center()
        .px(px(13.))
        .border_b_2()
        .border_color(if here {
            theme.accent()
        } else {
            gpui_kit::transparent_black()
        })
        .text_size(px(14.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(if here {
            theme.text()
        } else {
            theme.text_muted()
        })
        .hover(|style| style.text_color(theme.text()))
        .on_click(command.on_click())
        .child(label)
}

fn quiet_link(id: SharedString, page: Page, here: bool, dot: Hsla, cx: &App) -> impl IntoElement {
    let theme = tokens(cx);
    let command = Command::ShowPage(page);
    let label = command.control_label();
    gpui_kit::base::Button::new(id)
        .accessibility_label(label)
        .flex()
        .items_center()
        .gap_1p5()
        .h(px(26.))
        .px_2p5()
        .rounded(px(6.))
        .text_size(px(12.5))
        .text_color(if here {
            theme.text()
        } else {
            theme.text_muted()
        })
        .when(here, |el| el.bg(theme.panel()))
        .hover(|style| style.text_color(theme.text()))
        .on_click(command.on_click())
        .child(div().size(px(6.)).rounded_full().bg(dot))
        .child(label)
}
