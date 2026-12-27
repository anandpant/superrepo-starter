use super::*;
use crate::app::layout::{GRID_MIN_WIDTH, INSPECTOR_MIN_WIDTH};

impl Render for QueryTab {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.ensure_param_fields(window, cx);
        let params = self.params[..self.param_count]
            .iter()
            .enumerate()
            .map(|(i, input)| {
                h_flex()
                    .id(("parameter", i))
                    .test_support()
                    .flex_none()
                    .gap_1()
                    .text_sm()
                    .child(
                        div()
                            .text_color(tokens(cx).text_muted())
                            .child(format!("${}", i + 1)),
                    )
                    .child(Input::new(input).small().w(px(150.)))
            })
            .collect::<Vec<_>>();
        let check = self.render_check(cx);
        let theme = tokens(cx);
        let reported = !matches!(self.check, None | Some(Outcome::Ok(_)));
        let editor = v_flex()
            .size_full()
            .when(!params.is_empty() || reported, |editor| {
                editor.child(
                    h_flex()
                        .px_2()
                        .py_1p5()
                        .min_h(px(32.))
                        .gap_3()
                        .when(!params.is_empty(), |bar| {
                            bar.child(
                                div()
                                    .relative()
                                    .flex_1()
                                    .min_w_0()
                                    .h(px(32.))
                                    .child(
                                        h_flex()
                                            .id("query-parameters")
                                            .size_full()
                                            .gap_2()
                                            .track_scroll(&self.param_scroll)
                                            .overflow_x_scroll()
                                            .lock_scroll_axis()
                                            .test_support()
                                            .children(params),
                                    )
                                    .child(ScrollableMask::vertical_wheel(&self.param_scroll))
                                    .horizontal_scrollbar(&self.param_scroll),
                            )
                        })
                        .when(reported, |bar| bar.child(check)),
                )
            })
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .border_t_1()
                    .border_color(theme.border())
                    .child(
                        self.editor_view
                            .clone()
                            .cached(StyleRefinement::default().size_full()),
                    ),
            );
        let error = match &self.run_state {
            RunState::Failed(why) => Some(why.render("query-error", cx)),
            _ => None,
        };
        let shown = self.shown_grid();
        let has_rows_to_show = error.is_none() || shown.read(cx).delegate().result.is_some();
        let grid = div()
            .id("results")
            .test_support()
            .size_full()
            .capture_any_mouse_down({
                let shown = shown.clone();
                move |event, window, cx| {
                    if event.button == MouseButton::Right
                        && let Some(item) = crate::workbench::results::GridItem::header_at(
                            shown.read(cx),
                            event.position,
                        )
                    {
                        cx.stop_propagation();
                        shown.focus_handle(cx).dispatch_action(
                            &crate::workbench::results::GridMenu {
                                item,
                                at: event.position,
                            },
                            window,
                            cx,
                        );
                    }
                }
            })
            .when(has_rows_to_show, |el| {
                el.child(DataTable::new(shown).stripe(true))
            })
            .into_any_element();
        let width = self.inspector_layout.read(cx).container_size();
        let width = if width > px(0.) {
            width
        } else {
            window.viewport_size().width - px(270.)
        };
        let grid = match self.render_inspector(cx) {
            Some(inspector) => h_resizable("results-and-inspector")
                .with_state(&self.inspector_layout)
                .child(
                    resizable_panel()
                        .size_range(GRID_MIN_WIDTH..Pixels::MAX)
                        .child(grid),
                )
                .child(
                    resizable_panel()
                        .size(px(380.))
                        .fixed()
                        .size_range(
                            INSPECTOR_MIN_WIDTH
                                ..(width - GRID_MIN_WIDTH).clamp(INSPECTOR_MIN_WIDTH, px(900.)),
                        )
                        .child(inspector),
                )
                .into_any_element(),
            None => grid,
        };
        let bar = self.render_result_bar(cx);
        let theme = tokens(cx);
        let results = v_flex()
            .key_context(if self.inspected.is_some() {
                "Inspecting"
            } else {
                "Results"
            })
            .size_full()
            .border_t_1()
            .border_color(theme.border())
            .children(error)
            .children(bar)
            .children(
                self.export_note
                    .as_ref()
                    .and_then(|note| note.as_ref().err())
                    .map(|e| e.render("export-error", cx)),
            )
            .children(
                shown
                    .read(cx)
                    .delegate()
                    .notice
                    .as_ref()
                    .map(|e| e.render("grid-error", cx)),
            )
            .child(div().flex_1().min_h_0().child(grid))
            .into_any_element();
        let height = self.layout.read(cx).container_size();
        let height = if height > px(0.) {
            height
        } else {
            window.viewport_size().height - crate::app::layout::TITLE_BAR_HEIGHT - px(80.)
        };
        v_resizable("work")
            .with_state(&self.layout)
            .child(
                resizable_panel()
                    .size(px(240.))
                    .fixed()
                    .size_range(
                        px(100.)..(height - crate::app::layout::RESULTS_MIN_HEIGHT).max(px(100.)),
                    )
                    .child(editor),
            )
            .child(
                resizable_panel()
                    .size_range(crate::app::layout::RESULTS_MIN_HEIGHT..Pixels::MAX)
                    .child(results),
            )
    }
}
