use super::*;
use crate::workbench::catalog::{Dialect, Pending};
use gpui_kit::component::tree::TreeEvent;
use std::collections::HashSet;

type Fill = Box<dyn FnOnce(&mut Catalog) + Send>;

impl MallardWindow {
    pub fn load_catalog(&mut self, cx: &mut Context<Self>) {
        self.cancel_lookup();
        let location = self.location(cx);
        let Some(source) = self.source(cx) else {
            self.catalog_task = Task::ready(());
            self.catalog = CatalogState::Failed(
                format!("Connect {} to browse it.", composition(cx).name(&location)).into(),
            );
            cx.notify();
            return;
        };
        self.catalog = CatalogState::Loading;
        let sql = composition(cx).sql.clone();
        let task = cx.background_spawn(crate::runtime::enter(async move {
            let catalog = Arc::new(Catalog::fetch(&source).await?);
            let checker = sql
                .filter(|_| catalog.dialect == Dialect::DuckDb)
                .and_then(|sql| sql.checker(&catalog).ok());
            anyhow::Ok((catalog, checker))
        }));
        self.catalog_task = cx.spawn(async move |this, cx| {
            let result = task.await;
            _ = this.update(cx, |this, cx| {
                match result {
                    Ok((catalog, checker)) => {
                        let checker = checker.map(|(sql, words)| Checker {
                            sql,
                            words: Rc::new(words),
                        });
                        if let Some(checker) = &checker {
                            for tab in &this.tabs {
                                if *tab.read(cx).location() == location {
                                    tab.update(cx, |tab, cx| tab.set_checker(checker.clone(), cx));
                                }
                            }
                        }
                        if let Some(known) = this.known.get_mut(&location) {
                            known.catalog = Some(catalog.clone());
                            known.checker = checker;
                        }
                        this.notebook.update(cx, |notebook, cx| {
                            notebook.know_catalog(location.clone(), catalog.clone(), cx)
                        });
                        if this.shown == location {
                            this.show_catalog(catalog, false, cx);
                            if this.search.active() {
                                this.lookup_path(cx);
                            }
                        }
                    }
                    Err(e) if this.shown == location => {
                        this.catalog = CatalogState::Failed(format!("{e:#}").into())
                    }
                    Err(_) => {}
                }
                cx.notify();
            });
        });
        cx.notify();
    }

    pub(super) fn show_catalog(
        &mut self,
        catalog: Arc<Catalog>,
        keep_open: bool,
        cx: &mut Context<Self>,
    ) {
        let open = if keep_open {
            self.open_rows(cx)
        } else {
            HashSet::new()
        };
        let previous = self
            .browsed_row(cx)
            .and_then(|id| self.rows.get(id))
            .and_then(|row| {
                row.resource(&self.rows)
                    .map(|e| ("", e.path.as_str()))
                    .or_else(|| row.table(&self.rows))
            });
        let (rows, items, selection) = catalog_search::index(&catalog, previous, &open);
        self.rows = Rc::new(rows);
        self.search.filter(&self.rows);
        self.tree.update(cx, |tree, cx| {
            tree.set_items(items, cx);
            if let Some(id) = selection
                && tree.index_of(&id).is_some()
            {
                tree.reveal_item(&id, ScrollStrategy::Nearest, cx);
                tree.set_selected_index(tree.index_of(&id), cx);
            }
        });
        self.catalog = CatalogState::Ready(catalog);
    }

    fn open_rows(&self, cx: &App) -> HashSet<(String, Option<String>)> {
        let tree = self.tree.read(cx);
        (0..)
            .map_while(|ix| tree.entry(ix))
            .filter(|entry| entry.is_expanded())
            .filter_map(|entry| {
                let id: usize = entry.item().id.parse().ok()?;
                self.rows.get(id)?.key(&self.rows)
            })
            .collect()
    }

    pub(super) fn on_tree_event(
        &mut self,
        _: Entity<TreeState>,
        event: &TreeEvent,
        cx: &mut Context<Self>,
    ) {
        let TreeEvent::Expanded(id) = event else {
            return;
        };
        let (CatalogState::Ready(catalog), Some(source)) = (&self.catalog, self.source(cx)) else {
            return;
        };
        if source.browser().is_none() {
            return;
        }
        let Some(row) = id.parse::<usize>().ok().and_then(|id| self.rows.get(id)) else {
            return;
        };
        let page = row.page();
        let Some(path) = page.or_else(|| row.resource(&self.rows).map(|e| e.path.as_str())) else {
            return;
        };
        let path = path.to_owned();
        let location = self.shown.clone();
        let mut waiting = catalog.as_ref().clone();
        let Some(node) = waiting.nodes.get_mut(&path) else {
            return;
        };
        if node.pending == Some(Pending::Waiting) || (page.is_none() && node.pending.is_none()) {
            return;
        }
        node.pending = Some(Pending::Waiting);
        let entry = node.entry.clone();
        let token = node.next_page_token.clone();
        let origin = entry.clone();
        let load: Task<Fill> = cx.background_spawn(crate::runtime::enter(async move {
            let browser = source.browser().expect("checked before loading");
            if entry.is_table() {
                let columns = browser.columns(&entry).await;
                Box::new(move |catalog: &mut Catalog| catalog.described(&path, columns)) as Fill
            } else {
                let listed = browser.children(&entry, token.as_deref()).await;
                Box::new(move |catalog: &mut Catalog| catalog.listed(&path, listed)) as Fill
            }
        }));
        self.update_catalog(&location, waiting, cx);
        cx.spawn(async move |this, cx| {
            let apply = load.await;
            _ = this.update(cx, |this, cx| {
                let Some(mut catalog) = this.known_catalog(&location).map(|c| c.as_ref().clone())
                else {
                    return;
                };
                if !catalog
                    .nodes
                    .get(&origin.path)
                    .is_some_and(|n| Arc::ptr_eq(&n.entry, &origin))
                {
                    return;
                }
                apply(&mut catalog);
                this.update_catalog(&location, catalog, cx);
            });
        })
        .detach();
    }

    pub(super) fn update_catalog(
        &mut self,
        location: &Location,
        catalog: Catalog,
        cx: &mut Context<Self>,
    ) {
        let catalog = Arc::new(catalog);
        if let Some(known) = self.known.get_mut(location) {
            known.catalog = Some(catalog.clone());
        }
        self.notebook.update(cx, |notebook, cx| {
            notebook.know_catalog(location.clone(), catalog.clone(), cx)
        });
        if self.shown == *location && matches!(self.catalog, CatalogState::Ready(_)) {
            self.show_catalog(catalog, true, cx);
        }
        cx.notify();
    }

    pub(super) fn browsed_row(&self, cx: &App) -> Option<usize> {
        self.tree.read(cx).selected_item()?.id.parse().ok()
    }

    pub(super) fn selected_row_id(&self, cx: &App) -> Option<usize> {
        if self.search.active() {
            self.search.selected_row()
        } else {
            self.browsed_row(cx)
        }
    }

    pub(super) fn selected_row(&self, cx: &App) -> Option<&CatalogRow> {
        if !matches!(self.catalog, CatalogState::Ready(_)) {
            return None;
        }
        self.rows.get(self.selected_row_id(cx)?)
    }

    pub fn picked_table(&self, cx: &App) -> Option<(&str, &str)> {
        self.selected_row(cx)?.table(&self.rows)
    }

    pub(super) fn render_tree(&self, cx: &mut Context<Self>) -> AnyElement {
        match &self.catalog {
            CatalogState::Ready(_) => {}
            CatalogState::Loading => {
                return div()
                    .p_3()
                    .text_sm()
                    .text_color(tokens(cx).text_muted())
                    .child("Loading the catalog…")
                    .into_any_element();
            }
            CatalogState::Failed(why) => {
                let reconnect =
                    self.source(cx).is_none() && composition(cx).account(&self.shown).is_some();
                return crate::app::feedback::problem("catalog-error", why.clone(), cx)
                    .child(
                        h_flex()
                            .gap_1()
                            .child(if reconnect {
                                crate::app::feedback::action(
                                    "catalog-token",
                                    "Update token",
                                    Command::UpdateToken,
                                )
                            } else {
                                crate::app::feedback::action(
                                    "retry-catalog",
                                    "Retry catalog",
                                    Command::Reload,
                                )
                            })
                            .child(crate::app::feedback::action(
                                "catalog-source",
                                "Choose source",
                                Command::Sources,
                            )),
                    )
                    .into_any_element();
            }
        }
        if self.search.active() {
            return self.render_catalog_matches(cx);
        }
        let rows = self.rows.clone();
        let view = cx.entity().downgrade();
        let anchor = self.menus.anchor.clone();
        div()
            .size_full()
            .when(self.search.browsing_from_field, |el| {
                el.key_context("CatalogBrowse")
            })
            .child(tree(&self.tree, move |ix, entry, selected, window, cx| {
                let id: usize = entry.item().id.parse().expect("catalog row index");
                let chevron = entry.is_folder().then(|| {
                    if entry.is_expanded() {
                        IconName::ChevronDown
                    } else {
                        IconName::ChevronRight
                    }
                });
                let menu_view = view.clone();
                let view = view.clone();
                let item = rows[id]
                    .render(ix, selected, chevron, "", window, cx)
                    .on_click(move |event, window, cx| {
                        if event.click_count() == 2 {
                            _ = view.update(cx, |this, cx| this.insert_catalog_row(id, window, cx));
                        }
                    });
                item_menu::catalog_menu_row(
                    item,
                    ix,
                    selected,
                    anchor.clone(),
                    menu_view,
                    &rows,
                    id,
                )
            }))
            .into_any_element()
    }

    pub(super) fn render_saved_queries(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = tokens(cx);
        let items = self.saved_queries.iter().enumerate().map(|(ix, query)| {
            let params = query
                .sql
                .lines()
                .filter_map(|l| l.strip_prefix("-- $"))
                .map(|l| format!("${l}"))
                .collect::<Vec<_>>()
                .join(" · ");
            let item = ListItem::new(("saved-query", ix)).py_1().child(
                v_flex()
                    .w_full()
                    .min_w_0()
                    .gap_0p5()
                    .child(div().text_sm().child(query.title))
                    .children((!params.is_empty()).then(|| {
                        div()
                            .text_xs()
                            .truncate()
                            .text_color(theme.text_muted())
                            .id("saved-query-parameters")
                            .tooltip(crate::app::layout::full_text(params.clone()))
                            .child(params)
                    })),
            );
            self.sql_menu_row(item, Entries::SavedQueries, ix, query.sql.into(), cx)
        });
        self.entry_list("saved-queries", "SavedQueryList", items)
    }

    pub(super) fn entry_list(
        &self,
        id: &'static str,
        context: &'static str,
        items: impl IntoIterator<Item = ListItem>,
    ) -> AnyElement {
        div()
            .id(id)
            .test_support()
            .key_context(context)
            .track_focus(&self.menus.saved.focus)
            .track_scroll(&self.menus.saved.scroll)
            .size_full()
            .overflow_y_scroll()
            .py_1()
            .children(items)
            .into_any_element()
    }

    fn render_table_actions(
        &self,
        width: Pixels,
        window: &Window,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        use gpui_kit::component::Disableable as _;
        let compact = width < SIDEBAR_WIDTH && self.table_actions_here().next().is_some();
        let disabled_reason = match self.catalog {
            CatalogState::Loading => Some("Waiting for the catalog to load"),
            CatalogState::Failed(_) => Some("Reload the catalog to use table actions"),
            CatalogState::Ready(_) if self.picked_table(cx).is_none() => {
                Some("Select a table or column first")
            }
            CatalogState::Ready(_) => None,
        };
        let button = |cmd: Command,
                      icon: IconName,
                      hint: &'static str,
                      unavailable: Option<&'static str>| {
            let disabled_reason = disabled_reason
                .or_else(|| unavailable.filter(|_| !self.command_enabled(&cmd, window, cx)));
            let id = cmd.control_label();
            cmd.button(id)
                .toolbar_button()
                .when(!compact, |btn| btn.icon(icon))
                .when(compact, |btn| btn.px_0p5().flex_grow(1.))
                .disabled(disabled_reason.is_some())
                .tooltip(disabled_reason.unwrap_or(hint))
        };
        h_flex()
            .id("table-actions")
            .test_support()
            .px_2()
            .pb_2()
            .gap_1()
            .when(compact, |row| row.gap_0p5().px_1p5())
            .flex_wrap()
            .child(button(
                Command::Preview,
                IconName::Eye,
                "Preview the first 100 rows",
                None,
            ))
            .child(button(
                Command::Summarize,
                IconName::ChartPie,
                "Summarize the table’s columns",
                None,
            ))
            .children(self.table_actions_here().map(|action| {
                button(
                    Command::TableAction(action.id),
                    action.icon.clone(),
                    action.hint,
                    Some(action.unavailable),
                )
            }))
    }

    pub(super) fn render_sidebar(
        &self,
        width: Pixels,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let content = match self.sidebar {
            Sidebar::Catalog => self.render_tree(cx),
            Sidebar::SavedQueries => self.render_saved_queries(cx),
        };
        let sidebars = [Sidebar::Catalog, Sidebar::SavedQueries];
        let has_saved = !self.saved_queries.is_empty();
        let location = self.location(cx);
        let footer = (self.sidebar == Sidebar::Catalog)
            .then(|| {
                self.features
                    .iter()
                    .find_map(|f| f.sidebar_footer(&location, self, cx))
            })
            .flatten();
        let theme = tokens(cx);
        v_flex()
            .id("sidebar")
            .test_support()
            .size_full()
            .border_r_1()
            .border_color(theme.border())
            .bg(linear_gradient(
                135.,
                linear_color_stop(theme.sidebar(), 0.),
                linear_color_stop(theme.panel(), 1.),
            ))
            .children(has_saved.then(|| {
                h_flex().px_2().pt_2().pb_1().child(
                    TabBar::new("sidebar-tabs")
                        .sidebar_tabs(cx)
                        .selected_index(
                            sidebars
                                .iter()
                                .position(|s| *s == self.sidebar)
                                .unwrap_or(0),
                        )
                        .on_click(move |ix, window, cx| {
                            window
                                .dispatch_action(Box::new(Command::ShowSidebar(sidebars[*ix])), cx);
                        })
                        .child(Tab::new().label("Catalog").tooltip(|window, cx| {
                            Tooltip::new(Command::SearchCatalog.hint()).build(window, cx)
                        }))
                        .child(Tab::new().label("Saved queries")),
                )
            }))
            .children((self.sidebar == Sidebar::Catalog).then(|| self.render_catalog_field(cx)))
            .children(
                (self.sidebar == Sidebar::Catalog && self.reads_duckdb(cx))
                    .then(|| self.render_table_actions(width, window, cx)),
            )
            .child(div().flex_1().min_h_0().child(content))
            .children(footer)
    }
}
