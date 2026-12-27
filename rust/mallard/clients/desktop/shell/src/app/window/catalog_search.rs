use super::*;
use crate::workbench::catalog::Pending;
use gpui_kit::base::{
    Disableable as _, TestTextExt as _,
    actions::{Confirm, SelectDown, SelectLeft, SelectRight, SelectUp},
};
use gpui_kit::component::{
    scroll::ScrollableElement as _, searchable_list::SearchableListItem as _,
};
use mallard_source::browse::{Entry, EntryKind};
use std::collections::HashSet;

enum Kind {
    Schema,
    Table {
        schema: usize,
        rows: Option<i64>,
    },
    Resource {
        entry: Arc<Entry>,
        depth: usize,
    },
    More {
        path: String,
        depth: usize,
    },
    Column {
        table: usize,
        ty: String,
        depth: usize,
        browsed: bool,
    },
    Note {
        depth: usize,
    },
}

pub(super) struct CatalogRow {
    pub(super) name: SharedString,
    folded: SharedString,
    kind: Kind,
}

impl CatalogRow {
    fn push(rows: &mut Vec<Self>, name: &str, kind: Kind) -> TreeItem {
        let id = rows.len().to_string();
        let name = SharedString::from(name.to_owned());
        let folded = if name
            .bytes()
            .all(|b| b.is_ascii() && !b.is_ascii_uppercase())
        {
            name.clone()
        } else {
            name.to_lowercase().into()
        };
        rows.push(Self {
            name: name.clone(),
            folded,
            kind,
        });
        TreeItem::new(id, name)
    }

    pub(super) fn table<'a>(&'a self, rows: &'a [Self]) -> Option<(&'a str, &'a str)> {
        match &self.kind {
            Kind::Resource { entry, .. } if entry.is_table() => Some(("", &entry.path)),
            Kind::Table { schema, .. } => Some((&rows[*schema].name, &self.name)),
            Kind::Column { table, .. } => rows[*table].table(rows),
            _ => None,
        }
    }

    pub(super) fn tracks_changes(&self, rows: &[Self]) -> bool {
        match self.kind {
            Kind::Table { rows, .. } => rows.is_some(),
            Kind::Column { table, .. } => rows[table].tracks_changes(rows),
            _ => false,
        }
    }

    pub(super) fn is_browsed_table(&self) -> bool {
        matches!(&self.kind, Kind::Resource { entry, .. } if entry.is_table())
    }

    pub(super) fn action(&self) -> Option<Command> {
        match &self.kind {
            Kind::Resource { entry, .. } if entry.is_table() => Some(Command::Preview),
            Kind::Table { .. } | Kind::Column { browsed: true, .. } => Some(Command::Preview),
            Kind::Column { .. } => Some(Command::FilterColumn),
            _ => None,
        }
    }

    pub(super) fn resource<'a>(&'a self, rows: &'a [Self]) -> Option<&'a Arc<Entry>> {
        match &self.kind {
            Kind::Resource { entry, .. } => Some(entry),
            Kind::Column { table, .. } => rows[*table].resource(rows),
            _ => None,
        }
    }

    pub(super) fn page(&self) -> Option<&str> {
        match &self.kind {
            Kind::More { path, .. } => Some(path),
            _ => None,
        }
    }

    pub(super) fn is_column(&self) -> bool {
        matches!(self.kind, Kind::Column { .. })
    }

    fn is_note(&self) -> bool {
        matches!(self.kind, Kind::Note { .. })
    }

    pub(super) fn key(&self, rows: &[Self]) -> Option<(String, Option<String>)> {
        match &self.kind {
            Kind::Schema => Some((self.name.to_string(), None)),
            Kind::Resource { entry, .. } => Some((entry.path.clone(), None)),
            Kind::Table { schema, .. } => {
                Some((rows[*schema].name.to_string(), Some(self.name.to_string())))
            }
            _ => None,
        }
    }

    fn depth(&self) -> usize {
        match self.kind {
            Kind::Schema => 0,
            Kind::Table { .. } => 1,
            Kind::Column { depth, .. }
            | Kind::Resource { depth, .. }
            | Kind::More { depth, .. }
            | Kind::Note { depth } => depth,
        }
    }

    pub(super) fn render(
        &self,
        ix: usize,
        selected: bool,
        chevron: Option<IconName>,
        query: &str,
        window: &mut Window,
        cx: &mut App,
    ) -> ListItem {
        use gpui_kit::assets::IconName as Glyph;
        let glyph = match &self.kind {
            Kind::Resource { entry, .. } => match entry.kind {
                EntryKind::Datasets => Some(Glyph::Database),
                EntryKind::Ontologies => Some(Glyph::Network),
                EntryKind::Project => Some(Glyph::FolderOpen),
                EntryKind::Folder => Some(Glyph::Folder),
                _ => None,
            },
            _ => None,
        };
        let meta = match &self.kind {
            _ if selected && self.is_browsed_table() => None,
            Kind::Resource { entry, .. } => match entry.kind {
                EntryKind::VirtualTable => Some("virtual table".to_owned()),
                EntryKind::Dataset => Some("dataset".to_owned()),
                EntryKind::ObjectType => Some("object type".to_owned()),
                _ => None,
            },
            Kind::Schema | Kind::More { .. } => None,
            Kind::Table { rows, .. } => {
                Some(rows.map_or_else(|| "view".to_owned(), catalog::approx))
            }
            Kind::Column { ty, .. } => Some(catalog::short_type(ty)),
            Kind::Note { .. } => None,
        };
        let tooltip = match &self.kind {
            Kind::Resource { entry, .. } if entry.path.starts_with('/') => {
                SharedString::from(entry.path.clone())
            }
            Kind::Resource { entry, .. } if entry.kind == EntryKind::ObjectType => {
                SharedString::from(entry.path.rsplit('/').next().unwrap().to_owned())
            }
            _ => self.name.clone(),
        };
        let label = if query.is_empty() || self.depth() == 0 {
            self.name.clone().into_any_element()
        } else {
            self.name
                .render_highlighted(query, window, cx)
                .into_any_element()
        };
        let resource = matches!(self.kind, Kind::Resource { .. });
        let indent = match self.kind {
            Kind::Schema | Kind::Table { .. } | Kind::Column { browsed: false, .. } => 14.,
            _ => 11.,
        };
        let theme = tokens(cx);
        let muted = theme.text_muted();
        ListItem::new(("catalog", ix))
            .selected(selected)
            .w_full()
            .h(px(28.))
            .pl(px(indent) * self.depth().min(7) + px(8.))
            .py_0()
            .child(
                h_flex()
                    .w_full()
                    .gap_1p5()
                    .text_sm()
                    .when(self.depth() == 0, |row| {
                        row.font_weight(FontWeight::SEMIBOLD)
                    })
                    .when(self.depth() > 0 && !self.is_note() && !resource, |row| {
                        row.font_family(theme.mono_font())
                    })
                    .when(self.is_note(), |row| row.text_color(muted))
                    .child(
                        div()
                            .size_4()
                            .flex_shrink_0()
                            .children(chevron.map(|i| Icon::new(i).small().text_color(muted))),
                    )
                    .children(glyph.map(|icon| Icon::new(icon).small().text_color(muted)))
                    .child(
                        div()
                            .id("catalog-name")
                            .when(resource && self.depth() > 0, |label| {
                                label.font_family(theme.mono_font())
                            })
                            .min_w_0()
                            .truncate()
                            .tooltip(crate::app::layout::full_text(tooltip))
                            .child(label)
                            .test_text(self.name.clone()),
                    )
                    .children(meta.map(|m| {
                        div()
                            .ml_auto()
                            .pl_2()
                            .flex_shrink_0()
                            .text_xs()
                            .text_color(muted)
                            .id("catalog-detail")
                            .when(resource, |el| el.max_w(px(96.)))
                            .when(!resource, |el| el.max_w(relative(0.4)))
                            .truncate()
                            .tooltip(crate::app::layout::full_text(m.clone()))
                            .child(m.clone())
                            .test_text(m)
                    })),
            )
    }
}

struct BrowseTree<'a> {
    catalog: &'a Catalog,
    rows: Vec<CatalogRow>,
    open: &'a HashSet<(String, Option<String>)>,
    previous: Option<&'a str>,
    selection: Option<SharedString>,
}

impl BrowseTree<'_> {
    fn item(&mut self, path: &str, depth: usize) -> TreeItem {
        let node = &self.catalog.nodes[path];
        let entry = node.entry.clone();
        let id = self.rows.len();
        let item = CatalogRow::push(
            &mut self.rows,
            &entry.name,
            Kind::Resource {
                entry: entry.clone(),
                depth,
            },
        );
        if self.previous == Some(path) {
            self.selection = Some(item.id.clone());
        }
        let mut children: Vec<_> = node
            .children
            .iter()
            .map(|child| self.item(child, depth + 1))
            .collect();
        let opened = self.open.contains(&(path.to_owned(), None));
        let depth = depth + 1;
        for column in &node.columns {
            children.push(CatalogRow::push(
                &mut self.rows,
                &column.name,
                Kind::Column {
                    table: id,
                    ty: column.data_type.clone(),
                    depth,
                    browsed: true,
                },
            ));
        }
        if let Some(pending) = &node.pending {
            let text = match pending {
                Pending::Waiting | Pending::Unloaded => "Loading…",
                Pending::Failed(why) => why,
            };
            children.push(CatalogRow::push(&mut self.rows, text, Kind::Note { depth }));
        }
        if node.next_page_token.is_some() && node.pending != Some(Pending::Waiting) {
            let more = CatalogRow::push(
                &mut self.rows,
                "Load more",
                Kind::More {
                    depth,
                    path: path.into(),
                },
            );
            let loading =
                CatalogRow::push(&mut self.rows, "Loading…", Kind::Note { depth: depth + 1 });
            children.push(more.children(vec![loading]));
        } else if children.is_empty() {
            let text = match entry.kind {
                EntryKind::Ontology => "No object types",
                EntryKind::ObjectType => "No properties",
                _ if entry.is_table() => "No columns",
                _ => "Empty",
            };
            children.push(CatalogRow::push(&mut self.rows, text, Kind::Note { depth }));
        }
        item.expanded(opened).children(children)
    }
}

pub(super) fn index(
    catalog: &Catalog,
    previous: Option<(&str, &str)>,
    open: &HashSet<(String, Option<String>)>,
) -> (Vec<CatalogRow>, Vec<TreeItem>, Option<SharedString>) {
    if !catalog.roots.is_empty() {
        let mut tree = BrowseTree {
            catalog,
            rows: vec![],
            open,
            previous: previous.map(|(_, path)| path),
            selection: None,
        };
        let roots = catalog
            .roots
            .iter()
            .map(|path| tree.item(path, 0))
            .collect();
        for path in &catalog.lookups {
            let entry = catalog.nodes[path].entry.clone();
            CatalogRow::push(&mut tree.rows, path, Kind::Resource { entry, depth: 0 });
        }
        return (tree.rows, roots, tree.selection);
    }
    let mut rows = Vec::new();
    let mut roots = Vec::new();
    let mut selection = None;
    for schema in catalog.schemas() {
        let schema_id = rows.len();
        let root = CatalogRow::push(&mut rows, schema, Kind::Schema);
        let mut tables = Vec::new();
        for (table, info) in catalog.tables_in(schema) {
            let table_id = rows.len();
            let item = CatalogRow::push(
                &mut rows,
                table,
                Kind::Table {
                    schema: schema_id,
                    rows: info.rows,
                },
            );
            if previous == Some((schema, table)) {
                selection = Some(item.id.clone());
            }
            let columns = info
                .columns
                .iter()
                .map(|(name, ty)| {
                    CatalogRow::push(
                        &mut rows,
                        name,
                        Kind::Column {
                            table: table_id,
                            ty: ty.clone(),
                            depth: 2,
                            browsed: false,
                        },
                    )
                })
                .collect::<Vec<_>>();
            let opened = open.contains(&(schema.to_owned(), Some(table.to_owned())));
            tables.push(item.expanded(opened).children(columns));
        }
        let opened = schema == "main" || open.contains(&(schema.to_owned(), None));
        roots.push(root.expanded(opened).children(tables));
    }
    (rows, roots, selection)
}

pub(super) struct CatalogSearch {
    input: Entity<InputState>,
    query: String,
    lookup: Task<()>,
    lookup_status: Option<String>,
    matches: Vec<usize>,
    selected: Option<usize>,
    collapsed: HashMap<usize, Vec<usize>>,
    results: FocusHandle,
    scroll: UniformListScrollHandle,
    origin: Option<WeakFocusHandle>,
    pub(super) browsing_from_field: bool,
}

impl CatalogSearch {
    pub(super) fn new(window: &mut Window, cx: &mut Context<MallardWindow>) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx));
        cx.subscribe(&input, |this, input, event, cx| {
            if let InputEvent::Change = event {
                this.search.query = input.read(cx).value().to_lowercase();
                this.search.filter(&this.rows);
                this.lookup_path(cx);
                cx.notify();
            }
        })
        .detach();
        Self {
            input,
            query: String::new(),
            lookup: Task::ready(()),
            lookup_status: None,
            matches: Vec::new(),
            selected: None,
            collapsed: HashMap::new(),
            results: cx.focus_handle(),
            scroll: UniformListScrollHandle::default(),
            origin: None,
            browsing_from_field: false,
        }
    }

    pub(super) fn set_source(&self, browsing: bool, window: &mut Window, cx: &mut App) {
        let placeholder = if browsing {
            "Search loaded items…"
        } else {
            "Find tables or columns…"
        };
        self.input.update(cx, |input, cx| {
            input.set_placeholder(placeholder, window, cx)
        });
    }

    pub(super) fn clear(&mut self, window: &mut Window, cx: &mut App) {
        if self.active() {
            self.input.update(cx, |input, cx| input.clean(window, cx));
        }
        self.browsing_from_field = false;
    }

    pub(super) fn active(&self) -> bool {
        !self.query.is_empty()
    }

    fn highlight(&self) -> &str {
        self.query
            .split_once('.')
            .map_or(&self.query, |(_, name)| name)
    }

    pub(super) fn select_match(&mut self, ix: usize) {
        self.selected = Some(ix);
    }

    pub(super) fn selected_row(&self) -> Option<usize> {
        self.matches.get(self.selected?).copied()
    }

    pub(super) fn expanded(&self, ix: usize, rows: &[CatalogRow]) -> Option<bool> {
        let id = *self.matches.get(ix)?;
        if self.collapsed.contains_key(&id) {
            return Some(false);
        }
        self.matches
            .get(ix + 1)
            .filter(|&&next| rows[next].depth() > rows[id].depth())
            .map(|_| true)
    }

    fn toggle(&mut self, ix: usize, rows: &[CatalogRow]) {
        let id = self.matches[ix];
        if let Some(children) = self.collapsed.remove(&id) {
            self.matches.splice(ix + 1..ix + 1, children);
        } else {
            let end = ix
                + 1
                + self.matches[ix + 1..]
                    .iter()
                    .take_while(|&&child| rows[child].depth() > rows[id].depth())
                    .count();
            if end > ix + 1 {
                self.collapsed
                    .insert(id, self.matches.drain(ix + 1..end).collect());
            }
        }
    }

    pub(super) fn selected_folder(&self, rows: &[CatalogRow]) -> Option<bool> {
        self.expanded(self.selected?, rows)
    }

    pub(super) fn filter(&mut self, rows: &[CatalogRow]) {
        self.collapsed.clear();
        self.matches.clear();
        self.selected = None;
        if !self.active() {
            return;
        }
        if matches!(rows.first().map(|r| &r.kind), Some(Kind::Resource { .. })) {
            let mut parents = Vec::new();
            for (id, row) in rows.iter().enumerate() {
                parents.truncate(row.depth());
                let found = match &row.kind {
                    Kind::Resource { entry, .. } => {
                        entry.is_table()
                            && (row.folded.contains(&self.query)
                                || entry.path.to_lowercase().contains(&self.query))
                    }
                    Kind::Column { .. } => row.folded.contains(&self.query),
                    _ => false,
                };
                if found {
                    let last = self.matches.last().copied();
                    self.matches
                        .extend(parents.iter().copied().filter(|p| Some(*p) > last));
                    self.selected.get_or_insert(self.matches.len());
                    self.matches.push(id);
                }
                parents.push(id);
            }
            self.scroll.scroll_to_item(0, ScrollStrategy::Top);
            return;
        }
        let qualified = self.query.split_once('.');
        let mut schema = None;
        let mut in_schema = false;
        let mut table = None;
        for (id, row) in rows.iter().enumerate() {
            match row.kind {
                Kind::Schema => {
                    schema = Some(id);
                    in_schema = qualified.is_some_and(|(s, _)| row.folded.contains(s));
                    table = None;
                    continue;
                }
                Kind::Table { .. } => table = Some(id),
                Kind::Column { .. } => {}
                _ => continue,
            }
            let by_qualified_name = in_schema
                && matches!(row.kind, Kind::Table { .. })
                && qualified.is_some_and(|(_, name)| row.folded.contains(name));
            if by_qualified_name || row.folded.contains(&self.query) {
                self.matches.extend(schema.take());
                self.matches.extend(table.take().filter(|&t| t != id));
                self.selected.get_or_insert(self.matches.len());
                self.matches.push(id);
            }
        }
        self.scroll.scroll_to_item(0, ScrollStrategy::Top);
    }
}

actions!(catalog_search, [Dismiss]);

pub(super) fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("down", SelectDown, Some("CatalogField > Input")),
        KeyBinding::new("escape", Dismiss, Some("CatalogField > Input")),
        KeyBinding::new("enter", Command::InsertName, Some("CatalogField > Input")),
        KeyBinding::new("down", SelectDown, Some("CatalogResults")),
        KeyBinding::new("up", SelectUp, Some("CatalogResults")),
        KeyBinding::new("left", SelectLeft, Some("CatalogResults")),
        KeyBinding::new("right", SelectRight, Some("CatalogResults")),
        KeyBinding::new("escape", Dismiss, Some("CatalogResults")),
        KeyBinding::new("enter", Command::InsertName, Some("CatalogResults")),
        KeyBinding::new("escape", Dismiss, Some("CatalogBrowse > Tree")),
    ]);
}

impl MallardWindow {
    pub(super) fn cancel_lookup(&mut self) {
        self.search.lookup = Task::ready(());
        self.search.lookup_status = None;
    }

    pub(super) fn lookup_path(&mut self, cx: &mut Context<Self>) {
        self.cancel_lookup();
        let (Some(source), CatalogState::Ready(catalog)) = (self.source(cx), &self.catalog) else {
            return;
        };
        if source.browser().is_none() {
            return;
        }
        let path = self.search.input.read(cx).value().trim().to_owned();
        if !path.starts_with('/')
            || path.as_str().matches('/').count() < 3
            || catalog.nodes.contains_key(&path)
        {
            return;
        }
        let location = self.shown.clone();
        self.search.lookup_status = Some("Looking up path…".into());
        self.search.lookup = cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(300))
                .await;
            let result = cx
                .background_spawn(crate::runtime::enter(async move {
                    let browser = source.browser().expect("checked before looking up");
                    browser.resource(&path).await
                }))
                .await;
            _ = this.update(cx, |this, cx| {
                this.search.lookup_status = None;
                cx.notify();
                if this.shown != location {
                    return;
                }
                let CatalogState::Ready(current) = &this.catalog else {
                    return;
                };
                match result {
                    Ok(entry) if entry.is_table() && !current.nodes.contains_key(&entry.path) => {
                        let mut catalog = current.as_ref().clone();
                        catalog.lookups.insert(entry.path.clone());
                        catalog
                            .nodes
                            .insert(entry.path.clone(), catalog::Node::new(entry));
                        this.update_catalog(&location, catalog, cx);
                    }
                    Err(e)
                        if !e
                            .downcast_ref::<mallard_source::Refused>()
                            .is_some_and(|r| r.status == 404) =>
                    {
                        this.search.lookup_status = Some(format!("{e:#}"));
                    }
                    _ => {}
                }
            });
        });
    }

    pub(super) fn insert_catalog_row(
        &mut self,
        id: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let target = item_menu::Target::Catalog(self.rows.clone(), id);
        self.execute_at(&Command::InsertName, Some(&target), window, cx);
    }

    pub(super) fn remember_search_origin(&mut self, window: &Window, cx: &App) {
        if let Some(focus) = window.focused(cx)
            && focus != self.search.input.focus_handle(cx)
            && focus != self.search.results
            && !(self.search.browsing_from_field && focus == self.tree.focus_handle(cx))
        {
            self.search.origin = Some(focus.downgrade());
        }
    }

    pub(super) fn focus_catalog_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.remember_search_origin(window, cx);
        self.sidebar = Sidebar::Catalog;
        self.search
            .input
            .update(cx, |input, cx| input.focus(window, cx));
        cx.notify();
    }

    pub(super) fn catalog_results_focus(&self, cx: &App) -> FocusHandle {
        if self.search.active() {
            self.search.results.clone()
        } else {
            self.tree.focus_handle(cx)
        }
    }

    pub(super) fn dismiss_catalog_search(
        &mut self,
        _: &Dismiss,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.search.clear(window, cx);
        if let Some(origin) = self.search.origin.take().and_then(|h| h.upgrade()) {
            window.focus(&origin, cx);
        } else {
            self.focus_active(window, cx);
        }
        cx.notify();
    }

    pub(super) fn render_catalog_field(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let browsable = self.source(cx).filter(|s| s.browser().is_some());
        h_flex()
            .gap_1()
            .key_context("CatalogField")
            .px_2()
            .py_1p5()
            .capture_any_mouse_down(
                cx.listener(|this, _, window, cx| this.remember_search_origin(window, cx)),
            )
            .on_action(cx.listener(|this, _: &SelectDown, window, cx| {
                if matches!(this.catalog, CatalogState::Ready(_))
                    && (this.search.selected.is_some()
                        || (!this.search.active() && !this.rows.is_empty()))
                {
                    this.search.browsing_from_field = !this.search.active();
                    window.focus(&this.catalog_results_focus(cx), cx);
                    cx.notify();
                }
            }))
            .child(
                div().min_w_0().flex_1().child(
                    Input::new(&self.search.input)
                        .id("catalog-search")
                        .aria_label("Search catalog")
                        .small()
                        .cleanable(true),
                ),
            )
            .when_some(browsable, |row, source| {
                let reload = Button::new("reload-catalog")
                    .inline_button()
                    .icon(IconName::RotateCw)
                    .accessibility_label(Command::Reload.control_label())
                    .disabled(matches!(self.catalog, CatalogState::Loading))
                    .on_click(Command::Reload.on_click());
                row.child(
                    div()
                        .id("schema-cache")
                        .tooltip(move |window, cx| {
                            let cache = source
                                .browser()
                                .map(|browser| browser.schema_cache())
                                .unwrap_or_default();
                            let hits = if cache.hits == 1 { "hit" } else { "hits" };
                            let action = "Reload catalog and clear schemas shared with Bill";
                            Tooltip::new(format!(
                                "{action}\n{} cached · {} {hits}",
                                cache.entries, cache.hits
                            ))
                            .build(window, cx)
                        })
                        .child(reload),
                )
            })
    }

    fn step_match(&mut self, delta: isize, cx: &mut Context<Self>) {
        if let Some(ix) = self.search.selected {
            let next = ix
                .saturating_add_signed(delta)
                .min(self.search.matches.len() - 1);
            self.search.selected = Some(next);
            self.search
                .scroll
                .scroll_to_item(next, ScrollStrategy::Nearest);
            cx.notify();
        }
    }

    fn fold_match(&mut self, expand: Option<bool>, cx: &mut Context<Self>) {
        if let Some(ix) = self.search.selected
            && let Some(open) = self.search.expanded(ix, &self.rows)
            && expand != Some(open)
        {
            self.search.toggle(ix, &self.rows);
            cx.notify();
        }
    }

    pub(super) fn render_catalog_matches(&self, cx: &mut Context<Self>) -> AnyElement {
        let list = if self.search.matches.is_empty() {
            div()
                .p_3()
                .text_sm()
                .text_color(tokens(cx).text_muted())
                .child(gpui_kit::component::label::Label::new(
                    self.search.lookup_status.clone().unwrap_or_else(|| {
                        if self.source(cx).is_some_and(|s| s.browser().is_some()) {
                            "No matches in loaded folders. Paste a full path to look elsewhere."
                                .into()
                        } else {
                            "No matches".into()
                        }
                    }),
                ))
                .into_any_element()
        } else {
            uniform_list(
                "catalog-matches",
                self.search.matches.len(),
                cx.processor(|this, range: std::ops::Range<usize>, window, cx| {
                    range
                        .map(|ix| {
                            let id = this.search.matches[ix];
                            let row = &this.rows[id];
                            let open = this.search.expanded(ix, &this.rows);
                            let chevron = open.map(|open| {
                                if open {
                                    IconName::ChevronDown
                                } else {
                                    IconName::ChevronRight
                                }
                            });
                            let selected = this.search.selected == Some(ix);
                            let item = row
                                .render(ix, selected, chevron, this.search.highlight(), window, cx)
                                .on_click(cx.listener(move |this, e: &ClickEvent, window, cx| {
                                    window.focus(&this.search.results, cx);
                                    this.search.selected = Some(ix);
                                    this.search.toggle(ix, &this.rows);
                                    if e.click_count() == 2 {
                                        this.insert_catalog_row(id, window, cx);
                                    }
                                    cx.notify();
                                }));
                            div()
                                .id(ix)
                                .role(Role::TreeItem)
                                .aria_label(row.name.clone())
                                .aria_level(row.depth() + 1)
                                .aria_selected(selected)
                                .when_some(open, |el, open| el.aria_expanded(open))
                                .child(item_menu::catalog_menu_row(
                                    item,
                                    ix,
                                    selected,
                                    this.menus.anchor.clone(),
                                    cx.entity().downgrade(),
                                    &this.rows,
                                    id,
                                ))
                        })
                        .collect()
                }),
            )
            .size_full()
            .track_scroll(&self.search.scroll)
            .into_any_element()
        };
        div()
            .id("catalog-results")
            .test_support()
            .key_context("CatalogResults")
            .track_focus(&self.search.results)
            .role(Role::Tree)
            .on_action(cx.listener(|this, _: &SelectLeft, _, cx| this.fold_match(Some(false), cx)))
            .on_action(cx.listener(|this, _: &SelectRight, _, cx| this.fold_match(Some(true), cx)))
            .on_action(cx.listener(|this, _: &Confirm, _, cx| this.fold_match(None, cx)))
            .on_action(cx.listener(|this, _: &SelectDown, _, cx| this.step_match(1, cx)))
            .on_action(cx.listener(|this, _: &SelectUp, _, cx| this.step_match(-1, cx)))
            .size_full()
            .child(list)
            .vertical_scrollbar(&self.search.scroll)
            .into_any_element()
    }
}
