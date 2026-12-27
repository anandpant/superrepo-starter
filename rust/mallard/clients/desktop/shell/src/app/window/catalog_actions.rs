use super::{item_menu::Target, *};
use gpui_kit::base::actions::Confirm;

struct Selection<'a> {
    catalog: &'a Catalog,
    row: &'a CatalogRow,
    schema: &'a str,
    table: &'a str,
}

impl Selection<'_> {
    fn title(&self, action: Command) -> SharedString {
        format!(
            "{} {}",
            action.control_label(),
            self.catalog.title(self.schema, self.table)
        )
        .into()
    }
}

impl MallardWindow {
    fn catalog_selection<'a>(
        &'a self,
        target: Option<&'a Target>,
        cx: &App,
    ) -> Option<Selection<'a>> {
        let CatalogState::Ready(catalog) = &self.catalog else {
            return None;
        };
        let (rows, id) = match target {
            Some(Target::Catalog(rows, id)) => (rows, *id),
            _ => (&self.rows, self.selected_row_id(cx)?),
        };
        let row = rows.get(id)?;
        let (schema, table) = row.table(rows)?;
        Some(Selection {
            catalog,
            row,
            schema,
            table,
        })
    }

    pub(super) fn insert_name(
        &self,
        target: Option<&Target>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(pick) = self.catalog_selection(target, cx) else {
            return;
        };
        let name = if !pick.row.is_column() {
            pick.catalog.name(pick.schema, pick.table)
        } else if pick.catalog.dialect == catalog::Dialect::Foundry {
            format!("`{}`", pick.row.name.replace('`', "``"))
        } else {
            pick.row.name.to_string()
        };
        self.active_tab()
            .update(cx, |tab, cx| tab.insert(&name, window, cx));
    }

    pub(super) fn copy_name(&self, target: Option<&Target>, qualified: bool, cx: &mut App) {
        let Some(pick) = self.catalog_selection(target, cx) else {
            return;
        };
        let name = if qualified {
            pick.catalog.full_name(pick.schema, pick.table)
        } else {
            pick.row.name.to_string()
        };
        cx.write_to_clipboard(ClipboardItem::new_string(name));
    }

    pub(super) fn filter_column(
        &mut self,
        target: Option<&Target>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(pick) = self.catalog_selection(target, cx) else {
            return;
        };
        let sql = catalog::filtered(pick.schema, pick.table, &pick.row.name);
        let title = format!("Filter {}", catalog::full_name(pick.schema, pick.table));
        self.new_named_tab(title.into(), &sql, window, cx)
            .update(cx, |tab, cx| tab.focus_filter_value(window, cx));
    }

    pub(super) fn preview_table(
        &mut self,
        target: Option<&Target>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(pick) = self.catalog_selection(target, cx) {
            let sql = pick.catalog.preview(pick.schema, pick.table);
            self.new_named_tab(pick.title(Command::Preview), &sql, window, cx)
                .update(cx, QueryTab::preview);
        }
    }

    pub(super) fn summarize_table(
        &mut self,
        target: Option<&Target>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(pick) = self.catalog_selection(target, cx) {
            let sql = catalog::summarize(pick.schema, pick.table);
            self.new_named_tab(pick.title(Command::Summarize), &sql, window, cx)
                .update(cx, QueryTab::run);
        }
    }

    pub(super) fn table_action(
        &self,
        id: &str,
    ) -> Option<&'static crate::composition::TableAction> {
        self.table_actions_here().find(|action| action.id == id)
    }

    pub(super) fn table_actions_here(
        &self,
    ) -> impl Iterator<Item = &'static crate::composition::TableAction> + '_ {
        self.table_actions
            .iter()
            .copied()
            .filter(|action| action.kind == self.shown.kind())
    }

    pub(super) fn reads_duckdb(&self, cx: &App) -> bool {
        self.source(cx)
            .is_some_and(|source| source.dialect() == catalog::Dialect::DuckDb)
    }

    pub(super) fn run_table_action(
        &mut self,
        id: &'static str,
        target: Option<&Target>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(action) = self.table_action(id) else {
            return;
        };
        if let Some(pick) = self.catalog_selection(target, cx) {
            let sql = (action.sql)(pick.schema, pick.table);
            self.new_named_tab(pick.title(Command::TableAction(id)), &sql, window, cx)
                .update(cx, QueryTab::run);
        }
    }

    pub(super) fn toggle_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.sidebar = Sidebar::Catalog;
        let focus = self.catalog_results_focus(cx);
        window.focus(&focus, cx);
        window.on_next_frame(move |window, cx| {
            focus.dispatch_action(&Confirm { secondary: false }, window, cx)
        });
        cx.notify();
    }

    pub(super) fn reload_catalog(&mut self, cx: &mut Context<Self>) {
        if let Some(known) = self.known.get_mut(&self.shown) {
            if let Some(browser) = known.source.browser() {
                browser.clear_cache();
            }
            known.catalog = None;
        }
        self.load_catalog(cx);
        for feature in self.features() {
            feature.refresh(cx);
        }
    }
}
