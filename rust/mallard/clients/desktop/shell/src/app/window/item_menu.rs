use super::*;
use crate::app::key_list::KeyList;
use crate::workbench::results::{GridItem, GridMenu, ResultGrid};
use gpui_kit::{
    base::ElementExt as _,
    component::{
        menu::{PopupMenu, PopupMenuItem},
        table::{ColumnSort, TableState},
    },
};
use std::cell::Cell;

pub(super) enum Target {
    Tab(EntityId),
    Journey(uuid::Uuid),
    Step(uuid::Uuid),
    Catalog(Rc<Vec<CatalogRow>>, usize),
    Grid {
        table: Entity<TableState<ResultGrid>>,
        revision: u64,
        item: GridItem,
    },
    History(SharedString, Vec<serde_json::Value>),
    Saved(SharedString),
}

impl Target {
    fn items<'a>(
        &'a self,
        app: &'a MallardWindow,
        window: &'a Window,
        cx: &'a App,
    ) -> impl Iterator<Item = (Command, bool)> + 'a {
        use ColumnSort::*;
        use Command::*;
        let fixed: &'static [Command] = match self {
            Self::Journey(_) => &[OpenJourney, CopyAnswer],
            Self::Step(_) => &[OpenStep, CopySql],
            Self::Tab(_) => &[
                RenameTab,
                SaveQuery,
                SaveQueryAs,
                DuplicateTab,
                CloseTab(None),
                CloseOthers,
                ReopenClosedTab,
            ],
            Self::Catalog(rows, id) if rows[*id].is_column() => {
                &[InsertName, CopyName, Preview, FilterColumn]
            }
            Self::Catalog(..) => &[Preview, Summarize],
            Self::Grid {
                item: GridItem::Cell(..),
                ..
            } => &[
                CopyValue,
                Inspect,
                CopyRowJson,
                CopyColumnName,
                Sort(Ascending),
                Sort(Descending),
            ],
            Self::Grid {
                item: GridItem::Header(_),
                ..
            } => &[
                Sort(Ascending),
                Sort(Descending),
                Sort(Default),
                CopyColumnName,
                ResizeColumn(32),
                ResizeColumn(-32),
            ],
            Self::History(..) => &[OpenEntry, CopySql, RunAgain],
            Self::Saved(_) => &[OpenEntry, CopySql],
        };
        let mut commands = fixed.to_vec();
        if matches!(self, Self::Catalog(rows, id) if !rows[*id].is_column()) {
            commands.extend(
                app.table_actions_here()
                    .map(|action| TableAction(action.id)),
            );
            commands.extend([InsertName, CopyName, CopyQualifiedName]);
        }
        let duckdb = app.reads_duckdb(cx);
        commands.into_iter().filter_map(move |cmd| {
            let enabled = match (self, &cmd) {
                (Self::Catalog(..), Summarize | FilterColumn) if !duckdb => return None,
                (Self::Catalog(rows, id), TableAction(action)) => app
                    .table_action(action)
                    .is_some_and(|a| !a.needs_row_counts || rows[*id].tracks_changes(rows)),
                (Self::Journey(id), CopyAnswer) => app
                    .notebook
                    .read(cx)
                    .journey(*id)
                    .is_some_and(|j| j.answer.is_some()),
                (
                    Self::Grid {
                        table,
                        item: GridItem::Cell(row, col),
                        ..
                    },
                    CopyValue,
                ) => table
                    .read(cx)
                    .delegate()
                    .result
                    .as_ref()?
                    .has_value(*row, *col),
                (_, Sort(..)) if !app.offered(&cmd, cx) => return None,
                (_, Sort(Default) | CloseOthers | ReopenClosedTab) => {
                    app.command_enabled(&cmd, window, cx)
                }
                _ => true,
            };
            Some((cmd, enabled))
        })
    }

    fn label(&self, command: &Command) -> &'static str {
        if matches!(self, Self::Catalog(rows, id) if rows[*id].is_column())
            && *command == Command::Preview
        {
            "Preview its table"
        } else {
            command.control_label()
        }
    }

    fn key_action(&self, item: &Command) -> Command {
        if matches!(self, Self::Catalog(rows, id) if rows[*id].action().as_ref() == Some(item)) {
            Command::CatalogAction
        } else {
            item.clone()
        }
    }

    pub(super) fn valid(&self, app: &MallardWindow, cx: &App) -> bool {
        match self {
            Self::Journey(id) => app.notebook.read(cx).journey(*id).is_some(),
            Self::Step(id) => app.notebook.read(cx).step(*id).is_some(),
            Self::Tab(id) => app
                .tabs
                .get(app.active)
                .is_some_and(|tab| tab.entity_id() == *id),
            Self::Catalog(rows, id) => {
                let CatalogState::Ready(catalog) = &app.catalog else {
                    return false;
                };
                Rc::ptr_eq(rows, &app.rows)
                    || rows[*id].resource(rows).is_some_and(|entry| {
                        catalog
                            .nodes
                            .get(&entry.path)
                            .is_some_and(|node| Arc::ptr_eq(entry, &node.entry))
                    })
            }
            Self::Grid {
                table, revision, ..
            } => {
                let grid = table.read(cx).delegate();
                *revision == grid.revision
                    && app
                        .tabs
                        .get(app.active)
                        .is_some_and(|tab| table == tab.read(cx).shown_grid())
            }
            _ => true,
        }
    }
}

struct OpenMenu {
    menu: Entity<PopupMenu>,
    target: Rc<Target>,
    at: Point<Pixels>,
    _dismiss: Subscription,
}

pub(super) struct ItemMenus {
    open: Option<OpenMenu>,
    pub(super) anchor: Rc<Cell<Point<Pixels>>>,
    pub(super) history: KeyList,
    pub(super) saved: KeyList,
}

impl ItemMenus {
    pub(super) fn new(cx: &mut App) -> Self {
        Self {
            open: None,
            anchor: Default::default(),
            history: KeyList::new(cx),
            saved: KeyList::new(cx),
        }
    }

    pub(super) fn is_open(&self) -> bool {
        self.open.is_some()
    }

    pub(super) fn popup(&self) -> Option<impl IntoElement + use<>> {
        let open = self.open.as_ref()?;
        let popup = match open.target.as_ref() {
            Target::History(..) => div()
                .key_context("HistoryList")
                .child(open.menu.clone())
                .into_any_element(),
            Target::Saved(_) => div()
                .key_context("SavedQueryList")
                .child(open.menu.clone())
                .into_any_element(),
            Target::Catalog(..) => div()
                .key_context("CatalogItemMenu")
                .child(open.menu.clone())
                .into_any_element(),
            Target::Step(_) => div()
                .key_context("JourneyStep")
                .child(open.menu.clone())
                .into_any_element(),
            Target::Journey(_) | Target::Tab(_) | Target::Grid { .. } => {
                open.menu.clone().into_any_element()
            }
        };
        Some(
            deferred(
                anchored()
                    .position(open.at)
                    .snap_to_window_with_margin(px(8.))
                    .child(popup),
            )
            .with_priority(gpui_kit::base::POPUP_PRIORITY),
        )
    }
}

pub(super) fn catalog_menu_row(
    item: ListItem,
    ix: usize,
    selected: bool,
    anchor: Rc<Cell<Point<Pixels>>>,
    view: WeakEntity<MallardWindow>,
    rows: &Rc<Vec<CatalogRow>>,
    id: usize,
) -> ListItem {
    let row = &rows[id];
    let item = if let Some(cmd) = row.action() {
        let (icon, label) = if cmd == Command::FilterColumn {
            (IconName::Settings2, cmd.control_label())
        } else {
            (IconName::Eye, "Preview table")
        };
        let target = Rc::new(Target::Catalog(rows.clone(), id));
        let owner = view.clone();
        let preview = selected && row.is_browsed_table();
        item.group("catalog-item")
            .pr(if preview { px(82.) } else { px(32.) })
            .suffix(move |_, _| {
                let (view, target, cmd) = (owner.clone(), target.clone(), cmd.clone());
                div()
                    .absolute()
                    .right_1()
                    .when(!selected, |el| {
                        el.invisible()
                            .group_hover("catalog-item", |el| el.visible())
                    })
                    .child(
                        Button::new(("catalog-action", ix))
                            .inline_button()
                            .icon(icon.clone())
                            .when(preview, |b| b.label("Preview"))
                            .accessibility_label(label)
                            .tooltip(keys::hint(label, keys::CATALOG_ACTION))
                            .on_click(move |_, window, cx| {
                                cx.stop_propagation();
                                _ = view.update(cx, |app, cx| {
                                    if target.valid(app, cx) {
                                        app.execute_at(&cmd, Some(&target), window, cx);
                                    }
                                });
                            }),
                    )
            })
    } else {
        item
    };
    menu_row(item, ix, None, selected, anchor, view)
}

pub(super) fn menu_row(
    item: ListItem,
    ix: usize,
    list: Option<Entries>,
    selected: bool,
    anchor: Rc<Cell<Point<Pixels>>>,
    view: WeakEntity<MallardWindow>,
) -> ListItem {
    item.when(selected, |el| {
        el.on_prepaint(move |bounds, _, _| anchor.set(bounds.bottom_left()))
    })
    .on_mouse_down(MouseButton::Right, move |event, window, cx| {
        cx.stop_propagation();
        _ = view.update(cx, |this, cx| {
            this.open_sidebar_menu(Some((list, ix)), event.position, window, cx)
        });
    })
}

impl MallardWindow {
    pub(super) fn show_menu(
        &mut self,
        target: Target,
        focus: FocusHandle,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let view = cx.entity().downgrade();
        focus.focus(window, cx);
        let target = Rc::new(target);
        let menu = PopupMenu::build(window, cx, |mut menu, window, cx| {
            menu = menu.action_context(focus);
            for (command, enabled) in target.items(self, window, cx) {
                let view = view.clone();
                let target = target.clone();
                menu = menu.item(
                    PopupMenuItem::new(target.label(&command))
                        .action(Box::new(target.key_action(&command)))
                        .disabled(!enabled)
                        .on_click(move |_, window, cx| {
                            _ = view.update(cx, |this, cx| {
                                if target.valid(this, cx) {
                                    this.execute_at(&command, Some(&target), window, cx);
                                }
                            });
                        }),
                );
            }
            menu
        });
        let dismiss = cx.subscribe(&menu, |this, menu, _: &DismissEvent, cx| {
            if this
                .menus
                .open
                .as_ref()
                .is_some_and(|open| open.menu == menu)
            {
                this.menus.open = None;
                cx.notify();
            }
        });
        menu.focus_handle(cx).focus(window, cx);
        self.menus.open = Some(OpenMenu {
            menu,
            target,
            at,
            _dismiss: dismiss,
        });
        cx.notify();
    }

    pub(super) fn run_menu_shortcut(
        &mut self,
        cmd: &Command,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(open) = &self.menus.open else {
            return false;
        };
        let focus = open.menu.focus_handle(cx);
        if !focus.contains_focused(window, cx) {
            return false;
        }
        let target = open.target.clone();
        if !target.valid(self, cx) {
            focus.dispatch_action(&gpui_kit::base::actions::Cancel, window, cx);
            return true;
        }
        let Some((item, enabled)) = target
            .items(self, window, cx)
            .find(|(item, _)| target.key_action(item) == *cmd)
        else {
            return false;
        };
        focus.dispatch_action(&gpui_kit::base::actions::Cancel, window, cx);
        if enabled {
            self.execute_at(&item, Some(&target), window, cx);
        }
        true
    }

    pub(super) fn open_tab_menu(
        &mut self,
        ix: usize,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.select_tab(ix, window, cx);
        let tab = self.active_tab();
        let focus = tab.read(cx).editor.focus_handle(cx);
        self.show_menu(Target::Tab(tab.entity_id()), focus, at, window, cx);
    }

    pub(super) fn open_grid_menu(
        &mut self,
        event: &GridMenu,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let table = self.active_tab().read(cx).shown_grid().clone();
        let grid = table.read(cx).delegate();
        let Some(result) = &grid.result else { return };
        if event.item.column() >= result.schema.fields().len()
            || event.item.row().is_some_and(|row| row >= result.rows())
        {
            return;
        }
        let focus = table.focus_handle(cx);
        let target = Target::Grid {
            revision: grid.revision,
            table,
            item: event.item,
        };
        self.show_menu(target, focus, event.at, window, cx);
    }

    pub(super) fn keyboard_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let grid = self
            .tabs
            .get(self.active)
            .map(|tab| tab.read(cx).shown_grid());
        if let Some(table) = grid
            && table.focus_handle(cx).contains_focused(window, cx)
        {
            let table = table.read(cx);
            if let Some(item) = GridItem::selected(table)
                && let Some(at) = item.anchor(table)
            {
                self.open_grid_menu(&GridMenu { item, at }, window, cx);
            }
        } else {
            self.open_sidebar_menu(None, self.menus.anchor.get(), window, cx);
        }
    }

    pub(super) fn open_sidebar_menu(
        &mut self,
        pick: Option<(Option<Entries>, usize)>,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let list = match pick {
            Some((list, _)) => list,
            None => self.entries(window, cx),
        };
        let ix = pick.map(|(_, ix)| ix);
        let (target, focus) = if let Some(list) = list {
            if let Some(ix) = ix {
                self.update_list(list, cx, |keys| keys.cursor = ix);
            }
            let Some(entry) = self.entry(list, cx) else {
                return;
            };
            (entry, self.with_list(list, cx, |keys| keys.focus.clone()))
        } else {
            if let Some(ix) = ix {
                if self.search.active() {
                    self.search.select_match(ix);
                } else {
                    self.tree
                        .update(cx, |tree, cx| tree.set_selected_index(Some(ix), cx));
                }
                cx.notify();
            }
            let Some(id) = self.selected_row_id(cx) else {
                return;
            };
            if self.rows[id].table(&self.rows).is_none() {
                return;
            }
            (
                Target::Catalog(self.rows.clone(), id),
                self.catalog_results_focus(cx),
            )
        };
        self.show_menu(target, focus, at, window, cx);
    }

    pub(super) fn sql_menu_row(
        &self,
        item: ListItem,
        list: Entries,
        ix: usize,
        sql: SharedString,
        cx: &Context<Self>,
    ) -> ListItem {
        let item = item.on_click(Command::OpenSql(sql).on_click());
        let selected = self.cursor(list, cx) == ix;
        menu_row(
            item.selected(selected),
            ix,
            Some(list),
            selected,
            self.menus.anchor.clone(),
            cx.entity().downgrade(),
        )
    }

    pub(super) fn entries(&self, window: &Window, cx: &App) -> Option<Entries> {
        if self.history_open {
            Some(Entries::History)
        } else if self.notebook.read(cx).keys.has_keyboard(window, cx) {
            Some(Entries::Journeys)
        } else {
            (self.sidebar == Sidebar::SavedQueries).then_some(Entries::SavedQueries)
        }
    }

    fn with_list<R>(&self, list: Entries, cx: &App, read: impl FnOnce(&KeyList) -> R) -> R {
        match list {
            Entries::History => read(&self.menus.history),
            Entries::SavedQueries => read(&self.menus.saved),
            Entries::Journeys => read(&self.notebook.read(cx).keys),
        }
    }

    fn update_list(
        &mut self,
        list: Entries,
        cx: &mut Context<Self>,
        edit: impl FnOnce(&mut KeyList),
    ) {
        match list {
            Entries::History => edit(&mut self.menus.history),
            Entries::SavedQueries => edit(&mut self.menus.saved),
            Entries::Journeys => self.notebook.update(cx, |notebook, cx| {
                edit(&mut notebook.keys);
                cx.notify();
            }),
        }
    }

    pub(super) fn cursor(&self, list: Entries, cx: &App) -> usize {
        self.with_list(list, cx, |keys| keys.cursor)
    }

    fn entry(&self, list: Entries, cx: &App) -> Option<Target> {
        let ix = self.cursor(list, cx);
        match list {
            Entries::Journeys => self
                .notebook
                .read(cx)
                .rows
                .get(ix)
                .map(|j| Target::Journey(j.id)),
            Entries::History => {
                let ran = self.history.get(ix)?;
                Some(Target::History(ran.sql.clone().into(), ran.params.clone()))
            }
            Entries::SavedQueries => Some(Target::Saved(self.saved_queries.get(ix)?.sql.into())),
        }
    }

    pub(super) fn selected_entry(&self, window: &Window, cx: &App) -> Option<Target> {
        self.entry(self.entries(window, cx)?, cx)
    }

    pub(super) fn entry_count(&self, list: Entries, cx: &App) -> usize {
        match list {
            Entries::History => self.history.len(),
            Entries::Journeys => self.notebook.read(cx).rows.len(),
            Entries::SavedQueries => self.saved_queries.len(),
        }
    }

    pub(super) fn move_entry(&mut self, by: isize, window: &Window, cx: &mut Context<Self>) {
        let Some(list) = self.entries(window, cx) else {
            return;
        };
        let last = self.entry_count(list, cx).saturating_sub(1);
        self.update_list(list, cx, |keys| {
            keys.cursor = keys.cursor.saturating_add_signed(by).min(last);
            keys.scroll.scroll_to_item(keys.cursor);
        });
        cx.notify();
    }

    pub(super) fn show_sidebar(
        &mut self,
        side: Sidebar,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close_history();
        if self.sidebar != side {
            self.menus.saved.reset();
        }
        self.sidebar = side;
        match side {
            Sidebar::Catalog if matches!(self.catalog, CatalogState::Ready(_)) => {
                self.catalog_results_focus(cx).focus(window, cx)
            }
            Sidebar::Catalog => self.focus_active(window, cx),
            Sidebar::SavedQueries => self.menus.saved.focus.focus(window, cx),
        }
        cx.notify();
    }
}
