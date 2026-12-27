use arrow_array::RecordBatch;
use arrow_array::{Array as _, cast::AsArray as _};
use arrow_cast::display::{ArrayFormatter, FormatOptions};
use arrow_schema::{DataType, Field, SchemaRef};
use gpui_kit::{
    Action, App, AppContext as _, Bounds, Context, Div, FontWeight, InteractiveElement as _,
    IntoElement, ParentElement as _, Pixels, Point, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, Task, Window,
    component::{
        h_flex,
        table::{Column, ColumnSort, TableDelegate, TableState},
        v_flex,
    },
    div, point, px,
};

use crate::{
    app::Command, app::theme::tokens, art::dabble::Dabble, art::waddle::Waddle,
    workbench::tab::Stored,
};

const CELL_CHARS: usize = 400;

const FORMAT: FormatOptions<'static> = FormatOptions::new()
    .with_display_error(true)
    .with_timestamp_format(Some("%Y-%m-%d %H:%M:%S%.f"))
    .with_timestamp_tz_format(Some("%Y-%m-%d %H:%M:%S%.f%:z"));

pub struct ResultSet {
    pub schema: SchemaRef,
    batches: Vec<RecordBatch>,
    starts: Vec<usize>,
    rows: usize,
    order: Option<Vec<u32>>,
}

impl ResultSet {
    pub fn new(schema: SchemaRef, batches: Vec<RecordBatch>) -> Self {
        let (mut starts, mut rows) = (vec![], 0);
        for batch in &batches {
            starts.push(rows);
            rows += batch.num_rows();
        }
        Self {
            schema,
            batches,
            starts,
            rows,
            order: None,
        }
    }

    pub fn rows(&self) -> usize {
        self.rows
    }

    fn set_order(&mut self, order: Option<Vec<u32>>) {
        debug_assert!(order.as_ref().is_none_or(|o| o.len() == self.rows));
        self.order = order;
    }

    fn batch_row(&self, row: usize) -> (&RecordBatch, usize) {
        let row = self.order.as_ref().map_or(row, |o| o[row] as usize);
        let b = self.starts.partition_point(|&start| start <= row) - 1;
        (&self.batches[b], row - self.starts[b])
    }

    pub fn row_json(&self, row: usize) -> anyhow::Result<String> {
        let (batch, ix) = self.batch_row(row);
        let mut writer = arrow_json::WriterBuilder::new()
            .with_explicit_nulls(true)
            .build::<_, arrow_json::writer::LineDelimited>(Vec::new());
        writer.write(&batch.slice(ix, 1))?;
        writer.finish()?;
        let mut text = String::from_utf8(writer.into_inner())?;
        text.pop();
        Ok(text)
    }

    pub fn has_value(&self, row: usize, col: usize) -> bool {
        let (batch, ix) = self.batch_row(row);
        !batch.column(col).is_null(ix)
    }

    pub fn text(&self, row: usize, col: usize) -> Option<String> {
        self.text_cut(row, col, usize::MAX)
    }

    pub fn text_cut(&self, row: usize, col: usize, max: usize) -> Option<String> {
        let (batch, i) = self.batch_row(row);
        let array = batch.column(col);
        if array.data_type() == &DataType::Null || array.is_null(i) {
            return None;
        }
        let cut = |text: &str| match text.char_indices().nth(max) {
            Some((end, _)) => format!("{}…", &text[..end]),
            None => text.to_owned(),
        };
        if let Some(strings) = array.as_string_opt::<i32>() {
            return Some(cut(strings.value(i)));
        }
        if let Some(strings) = array.as_string_opt::<i64>() {
            return Some(cut(strings.value(i)));
        }
        if let Some(strings) = array.as_string_view_opt() {
            return Some(cut(strings.value(i)));
        }
        Some(match ArrayFormatter::try_new(array.as_ref(), &FORMAT) {
            Ok(formatter) => cut(&formatter.value(i).to_string()),
            Err(e) => cut(&format!(
                "Couldn’t display this value. Cast the column to VARCHAR and run again. {e}"
            )),
        })
    }
}

fn is_number(t: &DataType) -> bool {
    t.is_numeric() || matches!(t, DataType::Decimal128(..) | DataType::Decimal256(..))
}

fn width(field: &Field) -> Pixels {
    let values: f32 = match field.data_type() {
        DataType::Boolean => 90.,
        DataType::Date32 | DataType::Date64 => 120.,
        DataType::Timestamp(_, None) => 250.,
        DataType::Timestamp(_, Some(_)) => 290.,
        t if is_number(t) => 142.,
        _ => 220.,
    };
    let ty = crate::workbench::types::display_type(field);
    let header = field.name().chars().count() as f32 * 8.5 + ty.chars().count() as f32 * 7. + 66.;
    px(values.max(header).min(344.))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum GridItem {
    Cell(usize, usize),
    Header(usize),
}

impl GridItem {
    pub(crate) fn selected(table: &TableState<ResultGrid>) -> Option<Self> {
        table
            .selected_cell()
            .map(|(r, c)| Self::Cell(r, c))
            .or_else(|| table.selected_col().map(Self::Header))
    }

    pub(crate) fn column(self) -> usize {
        match self {
            Self::Cell(_, col) | Self::Header(col) => col,
        }
    }

    pub(crate) fn row(self) -> Option<usize> {
        match self {
            Self::Cell(row, _) => Some(row),
            Self::Header(_) => None,
        }
    }

    fn headers(
        table: &TableState<ResultGrid>,
    ) -> impl Iterator<Item = (usize, Bounds<Pixels>)> + '_ {
        let head = table.horizontal_scroll_handle.bounds();
        let mut x = head.left() + table.horizontal_scroll_handle.offset().x;
        (0..).map_while(move |col| {
            let width = table.col_width(col)?;
            let bounds = Bounds::new(
                point(x, head.top()),
                gpui_kit::size(width, head.size.height),
            );
            x += width;
            Some((col, bounds))
        })
    }

    pub(crate) fn header_at(table: &TableState<ResultGrid>, at: Point<Pixels>) -> Option<Self> {
        if !table.horizontal_scroll_handle.bounds().contains(&at) {
            return None;
        }
        Self::headers(table)
            .find(|(_, b)| b.contains(&at))
            .map(|(col, _)| Self::Header(col))
    }

    pub(crate) fn anchor(self, table: &TableState<ResultGrid>) -> Option<Point<Pixels>> {
        let (_, col) = Self::headers(table).nth(self.column())?;
        let viewport = table.horizontal_scroll_handle.bounds();
        let x = col.left().clamp(viewport.left(), viewport.right());
        let y = if let Some(row) = self.row() {
            let scroll = table.vertical_scroll_handle.0.borrow();
            let body = scroll.base_handle.bounds();
            let y = body.top()
                + scroll.base_handle.offset().y
                + scroll.last_item_size?.item.height * (row + 1) as f32;
            y.clamp(body.top(), body.bottom())
        } else {
            col.bottom()
        };
        Some(point(x, y))
    }
}

#[derive(Clone, Debug, PartialEq, Action)]
#[action(namespace = mallard_desktop, no_json)]
pub(crate) struct GridMenu {
    pub item: GridItem,
    pub at: Point<Pixels>,
}

#[derive(Default)]
pub struct ResultGrid {
    pub result: Option<ResultSet>,
    stored: Option<Result<Stored, SharedString>>,
    pub running: bool,
    pub notice: Option<crate::app::feedback::Problem>,
    pub sorted: Option<(usize, bool)>,
    pub(crate) widths: Vec<Pixels>,
    pub(crate) revision: u64,
    sort_task: Option<Task<()>>,
}

impl ResultGrid {
    pub fn show(&mut self, result: ResultSet, stored: Option<Result<Stored, SharedString>>) {
        self.clear();
        self.result = Some(result);
        self.stored = stored;
    }

    pub fn clear(&mut self) {
        self.revision += 1;
        self.running = false;
        self.result = None;
        self.stored = None;
        self.notice = None;
        self.sorted = None;
        self.widths.clear();
        self.sort_task = None;
    }

    pub fn stored(&self) -> Option<&Result<Stored, SharedString>> {
        self.stored.as_ref()
    }
}

impl TableDelegate for ResultGrid {
    fn columns_count(&self, _: &App) -> usize {
        self.result.as_ref().map_or(0, |r| r.schema.fields().len())
    }

    fn rows_count(&self, _: &App) -> usize {
        self.result.as_ref().map_or(0, ResultSet::rows)
    }

    fn column(&self, col_ix: usize, _: &App) -> Column {
        let field = self
            .result
            .as_ref()
            .expect("columns only exist with a result")
            .schema
            .field(col_ix);
        let mut column = Column::new(format!("c{col_ix}"), field.name().clone())
            .width(
                self.widths
                    .get(col_ix)
                    .copied()
                    .unwrap_or_else(|| width(field)),
            )
            .resizable(true)
            .paddings(gpui_kit::Edges {
                top: gpui_kit::px(4.),
                bottom: gpui_kit::px(4.),
                left: gpui_kit::px(14.),
                right: gpui_kit::px(14.),
            });
        if self.stored.is_some() {
            column = column.sort(match self.sorted {
                Some((ix, true)) if ix == col_ix => ColumnSort::Ascending,
                Some((ix, false)) if ix == col_ix => ColumnSort::Descending,
                _ => ColumnSort::Default,
            });
        }
        if is_number(field.data_type()) {
            column = column.text_right();
        }
        column
    }

    fn render_th(
        &mut self,
        col_ix: usize,
        _: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        let field = self
            .result
            .as_ref()
            .expect("columns only exist with a result")
            .schema
            .field(col_ix);
        let ty = crate::workbench::types::display_type(field);
        h_flex()
            .id(("header-label", col_ix))
            .tooltip(crate::app::layout::full_text(format!(
                "{} · {ty}",
                field.name()
            )))
            .w_full()
            .min_w_0()
            .gap_1p5()
            .overflow_hidden()
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_ellipsis_middle()
                    .text_color(tokens(cx).text())
                    .child(field.name().clone()),
            )
            .child(
                div()
                    .truncate()
                    .text_xs()
                    .text_color(tokens(cx).text_muted())
                    .flex_shrink_0()
                    .max_w(gpui_kit::relative(0.68))
                    .child(ty),
            )
    }

    fn render_tr(
        &mut self,
        row_ix: usize,
        _: &mut Window,
        _: &mut Context<TableState<Self>>,
    ) -> Stateful<Div> {
        div().id(("row", row_ix)).text_ellipsis()
    }

    fn render_td(
        &mut self,
        row_ix: usize,
        col_ix: usize,
        _: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        let Some(result) = &self.result else {
            return div().into_any_element();
        };
        match result.text_cut(row_ix, col_ix, CELL_CHARS) {
            None => div()
                .text_color(tokens(cx).text_faint())
                .child("NULL")
                .into_any_element(),
            Some(text) => {
                let text = if text.contains(['\n', '\r']) {
                    text.replace(['\n', '\r'], " ")
                } else {
                    text
                };
                let text = SharedString::from(text);
                div()
                    .id(("cell-value", col_ix))
                    .truncate()
                    .tooltip(crate::app::layout::full_text(text.clone()))
                    .child(text)
                    .into_any_element()
            }
        }
    }

    fn cell_text(&self, row_ix: usize, col_ix: usize, _: &App) -> String {
        self.result
            .as_ref()
            .and_then(|r| r.text(row_ix, col_ix))
            .unwrap_or_default()
    }

    fn loading(&self, _: &App) -> bool {
        self.running
    }

    fn render_empty(
        &mut self,
        _: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        let empty = h_flex()
            .size_full()
            .justify_center()
            .text_sm()
            .text_color(tokens(cx).text_muted());
        match (&self.result, &self.notice) {
            (Some(_), _) => empty.child("The query returned no rows."),
            (None, None) => empty.gap_4().child(Waddle(px(64.))).child(
                v_flex()
                    .gap_1()
                    .child(
                        div()
                            .text_2xl()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(tokens(cx).text())
                            .child("Bottoms up"),
                    )
                    .child(format!(
                        "Run a query with {}",
                        Command::Run.shortcut_label()
                    )),
            ),
            (None, Some(_)) => empty,
        }
    }

    fn perform_sort(
        &mut self,
        col_ix: usize,
        sort: ColumnSort,
        _: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) {
        let Some(result) = &mut self.result else {
            return;
        };
        let ascending = match sort {
            ColumnSort::Default => {
                result.set_order(None);
                self.notice = None;
                self.sorted = None;
                self.sort_task = None;
                self.revision += 1;
                return;
            }
            ColumnSort::Ascending => true,
            ColumnSort::Descending => false,
        };
        let stored = match &self.stored {
            Some(Ok(stored)) => stored.clone(),
            Some(Err(why)) => {
                self.notice = Some(crate::app::feedback::Problem::new(
                    format!("Couldn’t sort these rows locally. {why}"),
                    "Edit query",
                    crate::app::Command::FocusEditor,
                ));
                return;
            }
            None => return,
        };
        let revision = self.revision;
        let task = cx.background_spawn(async move { stored.order(col_ix, ascending) });
        self.sort_task = Some(cx.spawn(async move |table, cx| {
            let sorted = task.await;
            _ = table.update(cx, |table, cx| {
                let grid = table.delegate_mut();
                if grid.revision != revision {
                    return;
                }
                match sorted {
                    Ok(order) => {
                        if let Some(result) = &mut grid.result {
                            result.set_order(Some(order));
                        }
                        grid.sorted = Some((col_ix, ascending));
                        grid.notice = None;
                        grid.revision += 1;
                        table.clear_selection(cx);
                        table.refresh(cx);
                    }
                    Err(e) => {
                        grid.notice = Some(crate::app::feedback::Problem::new(
                            format!("Couldn’t sort these rows. {e:#}"),
                            "Retry sort",
                            crate::app::Command::RetrySort(col_ix, sort),
                        ))
                    }
                }
                cx.notify();
            });
        }));
    }

    fn render_loading(
        &mut self,
        _: gpui_kit::component::Size,
        _: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        h_flex()
            .size_full()
            .justify_center()
            .gap_2()
            .text_sm()
            .text_color(tokens(cx).text_muted())
            .child(Dabble::new("grid-running", px(32.)))
            .child("Running query…")
    }
}
