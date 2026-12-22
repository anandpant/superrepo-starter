use super::{item_menu::Target, *};

impl MallardWindow {
    pub(super) fn run_last(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(last) = self.history.first() {
            let entry = Target::History(last.sql.clone().into(), last.params.clone());
            self.open_entry(&entry, true, window, cx);
        }
    }

    pub(super) fn open_entry(
        &mut self,
        entry: &Target,
        run: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match entry {
            Target::History(sql, params) => {
                self.new_tab(sql, window, cx);
                if run {
                    self.active_tab()
                        .update(cx, |tab, cx| tab.rerun(params, None, window, cx));
                }
            }
            Target::Saved(sql) => self.new_tab(sql, window, cx),
            _ => {}
        }
    }

    pub(super) fn copy_sql(&self, entry: &Target, cx: &mut App) {
        match entry {
            Target::History(sql, _) | Target::Saved(sql) => {
                cx.write_to_clipboard(ClipboardItem::new_string(sql.to_string()))
            }
            Target::Step(id) => self
                .notebook
                .update(cx, |notebook, cx| notebook.copy_step_sql(*id, cx)),
            _ => {}
        }
    }

    pub(super) fn render_history_button(&self, view: WeakEntity<Self>) -> AnyElement {
        Popover::new("history-popover")
            .anchor(Anchor::TopRight)
            .open(self.history_open)
            .track_focus(&self.menus.history.focus)
            .on_open_change({
                let view = view.clone();
                move |open, _, cx| {
                    _ = view.update(cx, |this, cx| {
                        if *open {
                            this.open_history();
                        } else {
                            this.close_history();
                        }
                        cx.notify();
                    });
                }
            })
            .trigger(
                Button::new("history")
                    .quiet_button()
                    .icon(gpui_kit::assets::IconName::Clock)
                    .accessibility_label("History")
                    .tooltip(Command::ShowHistory.hint()),
            )
            .content(move |_, _, cx| match view.upgrade() {
                Some(this) => this.update(cx, |this, cx| this.render_history(cx)),
                None => div().into_any_element(),
            })
            .into_any_element()
    }

    pub fn open_history(&mut self) {
        self.history_open = true;
        self.menus.history.reset();
    }

    pub fn close_history(&mut self) {
        self.history_open = false;
    }

    pub(super) fn render_history(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = tokens(cx);
        let list = v_flex()
            .id("history")
            .test_support()
            .key_context("HistoryList")
            .track_focus(&self.menus.history.focus)
            .w(px(380.))
            .max_h(px(420.))
            .overflow_y_scroll()
            .track_scroll(&self.menus.history.scroll);
        if self.history.is_empty() {
            return list
                .p_2()
                .text_sm()
                .text_color(theme.text_muted())
                .child("Queries you run show up here.")
                .into_any_element();
        }
        let now = saved::now();
        let items = self.history.iter().enumerate().map(|(ix, ran)| {
            let took = seconds(Duration::from_millis(ran.took_ms));
            let (icon, icon_color, meta, color, detail) = match &ran.outcome {
                RanOutcome::Rows { rows, truncated } => (
                    IconName::CircleCheck,
                    theme.success(),
                    format!(
                        "{}{} · {took}",
                        count_rows(*rows),
                        if *truncated { " or more" } else { "" }
                    ),
                    theme.text_muted(),
                    None,
                ),
                RanOutcome::Failed { error } => (
                    IconName::CircleX,
                    theme.danger(),
                    format!("{} · {took}", error.lines().next().unwrap_or_default()),
                    theme.danger(),
                    Some(SharedString::from(error.clone())),
                ),
            };
            let item = ListItem::new(("history", ix)).py_1().child(
                h_flex()
                    .w_full()
                    .min_w_0()
                    .gap_2()
                    .items_start()
                    .child(
                        div()
                            .pt_0p5()
                            .text_color(icon_color)
                            .child(Icon::new(icon).small()),
                    )
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .gap_0p5()
                            .child(
                                div()
                                    .id("history-query")
                                    .tooltip({
                                        let sql = ran.sql.clone();
                                        move |window, cx| {
                                            Tooltip::new(crate::workbench::sql_display::pretty(
                                                &sql,
                                            ))
                                            .build(window, cx)
                                        }
                                    })
                                    .truncate()
                                    .text_sm()
                                    .font_family(theme.mono_font())
                                    .child(ran.first_line().to_owned()),
                            )
                            .child(
                                h_flex()
                                    .gap_2()
                                    .text_xs()
                                    .child(
                                        div()
                                            .id(("history-error", ix))
                                            .flex_1()
                                            .min_w_0()
                                            .truncate()
                                            .text_color(color)
                                            .child(meta)
                                            .when_some(detail, |el, error| {
                                                el.tooltip(move |window, cx| {
                                                    Tooltip::new(error.clone()).build(window, cx)
                                                })
                                            }),
                                    )
                                    .child(
                                        div()
                                            .flex_shrink_0()
                                            .text_color(theme.text_muted())
                                            .child(ago(ran.at, now)),
                                    ),
                            ),
                    ),
            );
            self.sql_menu_row(item, Entries::History, ix, ran.sql.clone().into(), cx)
        });
        list.children(items).into_any_element()
    }
}
