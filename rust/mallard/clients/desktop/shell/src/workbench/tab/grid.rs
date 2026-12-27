use super::*;
use crate::workbench::results::GridItem;
use gpui_kit::component::table::{ColumnSort, TableDelegate as _};

impl QueryTab {
    fn grid_item(&self, clicked: Option<GridItem>, cx: &App) -> Option<GridItem> {
        clicked.or_else(|| GridItem::selected(self.shown_grid().read(cx)))
    }

    pub(crate) fn select_column(&self, col: usize, window: &mut Window, cx: &mut App) {
        let grid = self.shown_grid();
        window.focus(&grid.focus_handle(cx), cx);
        grid.update(cx, |grid, cx| {
            grid.set_selected_col(col, cx);
            grid.scroll_to_col(col, cx);
        });
    }

    pub(crate) fn select_row(&self, window: &mut Window, cx: &mut App) {
        let grid = self.shown_grid();
        window.focus(&grid.focus_handle(cx), cx);
        grid.update(cx, |grid, cx| {
            if let Some((row, _)) = grid.selected_cell() {
                grid.set_selected_row(row, cx);
            }
        });
    }

    pub(crate) fn inspect_cell(
        &self,
        clicked: Option<GridItem>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let grid = self.shown_grid();
        window.focus(&grid.focus_handle(cx), cx);
        grid.update(cx, |grid, cx| {
            let (row, col) = match clicked.or_else(|| GridItem::selected(grid)) {
                Some(GridItem::Cell(row, col)) => (row, col),
                _ => (
                    grid.selected_row().unwrap_or(0),
                    grid.selected_col().unwrap_or(0),
                ),
            };
            grid.set_selected_cell(row, col, cx);
        });
    }

    pub(crate) fn copy_cell(&self, item: GridItem, cx: &mut App) {
        if let GridItem::Cell(row, col) = item
            && let Some(result) = &self.shown_grid().read(cx).delegate().result
            && let Some(text) = result.text(row, col)
        {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
    }

    pub(crate) fn copy_column_name(&self, clicked: Option<GridItem>, cx: &mut App) {
        if let Some(item) = self.grid_item(clicked, cx)
            && let Some(result) = &self.shown_grid().read(cx).delegate().result
        {
            let name = result.schema.field(item.column()).name().clone();
            cx.write_to_clipboard(ClipboardItem::new_string(name));
        }
    }

    pub(crate) fn copy_row_json(&self, clicked: Option<GridItem>, cx: &mut App) {
        let Some(GridItem::Cell(row, _)) = self.grid_item(clicked, cx) else {
            return;
        };
        let grid = self.shown_grid();
        let Some(result) = &grid.read(cx).delegate().result else {
            return;
        };
        match result.row_json(row) {
            Ok(text) => cx.write_to_clipboard(ClipboardItem::new_string(text)),
            Err(e) => grid.update(cx, |grid, cx| {
                let (label, command) = if grid.delegate().stored().is_some() {
                    ("Save CSV as…", Command::SaveAs(Export::Csv))
                } else {
                    ("Inspect cell", Command::Inspect)
                };
                grid.delegate_mut().notice = Some(Problem::new(
                    format!("Couldn’t copy this row as JSON. {e}"),
                    label,
                    command,
                ));
                cx.notify();
            }),
        }
    }

    pub(crate) fn sort_column(
        &self,
        clicked: Option<GridItem>,
        sort: ColumnSort,
        window: &mut Window,
        cx: &mut App,
    ) {
        let col = self.grid_item(clicked, cx).map_or(0, GridItem::column);
        self.shown_grid().update(cx, |grid, cx| {
            if col < grid.delegate().columns_count(cx) {
                grid.delegate_mut().perform_sort(col, sort, window, cx);
                grid.refresh(cx);
            }
        });
    }

    pub(crate) fn resize_column(&self, clicked: Option<GridItem>, delta: i32, cx: &mut App) {
        let Some(item) = self.grid_item(clicked, cx) else {
            return;
        };
        let col = item.column();
        self.shown_grid().update(cx, |grid, cx| {
            let mut widths: Vec<_> = (0..grid.delegate().columns_count(cx))
                .filter_map(|i| grid.col_width(i))
                .collect();
            if let Some(width) = widths.get_mut(col) {
                let column = grid.delegate().column(col, cx);
                *width = (*width + px(delta as f32)).clamp(column.min_width, column.max_width);
                grid.delegate_mut().widths = widths;
                grid.refresh(cx);
            }
        });
    }
}
