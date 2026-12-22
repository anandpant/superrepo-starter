use super::*;

pub struct Inspected {
    pub column: SharedString,
    pub ty: SharedString,
    pub row: usize,
    pub value: Option<SharedString>,
    from: Entity<TableState<ResultGrid>>,
    revision: u64,
}

const INSPECT_BYTES: usize = 1_000_000;

impl QueryTab {
    pub(super) fn on_table_event(
        &mut self,
        grid: &Entity<TableState<ResultGrid>>,
        event: &TableEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match *event {
            TableEvent::ColumnWidthsChanged(ref widths) => {
                grid.update(cx, |table, _| {
                    table.delegate_mut().widths.clone_from(widths)
                });
            }
            TableEvent::RightClickedCell(row, col) => {
                let source = grid.focus_handle(cx);
                let menu = crate::workbench::results::GridMenu {
                    item: crate::workbench::results::GridItem::Cell(row, col),
                    at: window.mouse_position(),
                };
                window.defer(cx, move |window, cx| {
                    source.dispatch_action(&menu, window, cx)
                });
            }
            TableEvent::SelectCell(row, col) => self.inspect(grid, row, col, window, cx),
            _ => {}
        }
    }

    pub fn inspect(
        &mut self,
        grid: &Entity<TableState<ResultGrid>>,
        row: usize,
        col: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let delegate = grid.read(cx).delegate();
        let Some(result) = &delegate.result else {
            return;
        };
        if col >= result.schema.fields().len() || row >= result.rows() {
            return;
        }
        let field = result.schema.field(col);
        let value = result.text(row, col);
        let (language, shown) = match &value {
            None => ("text", "NULL".to_owned()),
            Some(value) if value.len() <= INSPECT_BYTES => match pretty_json(value) {
                Some(json) => ("json", json),
                None => ("text", value.clone()),
            },
            Some(value) => {
                let end = value.floor_char_boundary(INSPECT_BYTES);
                ("text", format!("{}\n…", &value[..end]))
            }
        };
        let inspected = Inspected {
            column: field.name().clone().into(),
            ty: crate::workbench::types::display_type(field).into(),
            row,
            value: value.map(SharedString::from),
            from: grid.clone(),
            revision: delegate.revision,
        };
        self.inspector.update(cx, |editor, cx| {
            editor.set_highlighter(language, cx);
            editor.set_value(shown, window, cx);
        });
        self.inspected = Some(inspected);
        cx.notify();
    }

    pub(super) fn on_grid_changed(
        &mut self,
        grid: Entity<TableState<ResultGrid>>,
        cx: &mut Context<Self>,
    ) {
        if let Some(inspected) = &self.inspected
            && inspected.from == grid
            && inspected.revision != grid.read(cx).delegate().revision
        {
            self.inspected = None;
        }
        cx.notify();
    }

    pub fn inspector_text(&self, cx: &App) -> String {
        self.inspector.read(cx).value().to_string()
    }

    pub(crate) fn close_inspector(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.inspected = None;
        window.focus(&self.shown_grid().focus_handle(cx), cx);
        cx.notify();
    }

    pub(crate) fn copy_value(&self, cx: &mut App) {
        if let Some(value) = self.inspected.as_ref().and_then(|cell| cell.value.as_ref()) {
            cx.write_to_clipboard(ClipboardItem::new_string(value.to_string()));
        }
    }

    pub(super) fn render_inspector(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let inspected = self.inspected.as_ref()?;
        let row_info = SharedString::from(format!(
            "{} · row {}",
            inspected.ty,
            grouped(inspected.row + 1)
        ));
        let theme = tokens(cx);
        Some(
            v_flex()
                .id("inspector")
                .test_support()
                .size_full()
                .border_l_1()
                .border_color(theme.border())
                .child(
                    h_flex()
                        .px_3()
                        .py_1p5()
                        .gap_2()
                        .text_sm()
                        .border_b_1()
                        .border_color(theme.border())
                        .child(
                            div()
                                .id("inspected-column")
                                .min_w_0()
                                .truncate()
                                .tooltip(crate::app::layout::full_text(inspected.column.clone()))
                                .child(inspected.column.clone()),
                        )
                        .child(
                            div()
                                .id("inspected-type")
                                .max_w(relative(0.5))
                                .truncate()
                                .text_xs()
                                .text_color(theme.text_muted())
                                .tooltip(crate::app::layout::full_text(row_info.clone()))
                                .child(row_info),
                        )
                        .child(div().flex_1())
                        .child(
                            Button::new("close-inspector")
                                .inline_button()
                                .icon(IconName::Close)
                                .tooltip(Command::CloseInspector.hint())
                                .on_click(Command::CloseInspector.on_click()),
                        ),
                )
                .child(
                    div().flex_1().min_h_0().child(
                        Editor::new(&self.inspector)
                            .bordered(false)
                            .h_full()
                            .font_family(theme.mono_font())
                            .text_size(theme.mono_size()),
                    ),
                )
                .child(
                    h_flex()
                        .px_2()
                        .py_1p5()
                        .gap_2()
                        .border_t_1()
                        .border_color(theme.border())
                        .child(
                            Button::new("copy-value")
                                .secondary_button()
                                .icon(IconName::Copy)
                                .label("Copy")
                                .disabled(inspected.value.is_none())
                                .tooltip(Command::CopyValue.shortcut_label())
                                .on_click(Command::CopyValue.on_click()),
                        ),
                )
                .into_any_element(),
        )
    }
}

fn pretty_json(value: &str) -> Option<String> {
    let trimmed = value.trim_start();
    if !trimmed.starts_with(['{', '[']) {
        return None;
    }
    let raw: &serde_json::value::RawValue = serde_json::from_str(value).ok()?;
    let mut bytes = vec![0; INSPECT_BYTES];
    let mut output = std::io::Cursor::new(bytes.as_mut_slice());
    jsonxf::Formatter::pretty_printer()
        .format_buf(raw.get().as_bytes(), &mut output)
        .ok()?;
    let len = output.position() as usize;
    bytes.truncate(len);
    String::from_utf8(bytes).ok()
}
