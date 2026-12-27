use super::item_menu::Target;
use super::*;
use crate::{composition::Export, workbench::results::GridItem};
use crate::{sources::accounts::Kind, workbench::tab::ResultView};
use gpui_kit::component::table::{ColumnSort, TableDelegate as _};
use std::sync::Mutex as StdMutex;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Panel {
    Sidebar,
    Editor,
    Inspector,
}

#[derive(Clone, Debug, PartialEq, Action)]
#[action(namespace = mallard_desktop, no_json)]
pub enum Command {
    OpenPalette,
    ShowPage(Page),
    ToggleAppearance,
    FollowSystemAppearance,
    Run,
    CancelRun,
    NewTab,
    OpenFiles,
    SaveQuery,
    SaveQueryAs,
    RenameTab,
    DuplicateTab,
    CloseOthers,
    CloseTab(Option<usize>),
    ReopenClosedTab,
    NextTab,
    PreviousTab,
    SelectTab(usize),
    ShowSidebar(Sidebar),
    ShowHistory,
    ShowJourneys,
    CloseJourney,
    OpenAsk,
    CloseAsk,
    CancelAsk,
    SendAsk,
    ChooseAgent(AgentChoice),
    ReplaceKey(Kind),
    RemoveKey(Kind),
    SearchCatalog,
    Sources,
    AddSource(&'static str),
    SwitchSource(Location),
    RemoveSource(Location),
    SaveSource,
    UpdateToken,
    Feature(&'static str),
    TableAction(&'static str),
    OpenSql(SharedString),
    FocusEditor,
    Parameter(usize),
    Edit(&'static str),
    SelectColumn(usize, SharedString),
    SelectRow,
    ItemMenu,
    MoveEntry(isize),
    OpenEntry,
    OpenJourney,
    OpenStep,
    CopyAnswer,
    CopySql,
    RunAgain,
    RunLast,
    CatalogAction,
    FilterColumn,
    OtherSource,
    RetrySave,
    DismissRestore,
    DiscardSession,
    RetrySummary,
    RetrySort(usize, ColumnSort),
    SaveAs(Export),
    CopyName,
    CopyQualifiedName,
    CopyRowJson,
    CopyColumnName,
    InsertName,
    ToggleFolder,
    Preview,
    Summarize,
    Reload,
    View(ResultView),
    Inspect,
    FocusInspector,
    CloseInspector,
    CopyValue,
    ExportRows(Export),
    Sort(ColumnSort),
    ResizeColumn(i32),
    ResizePanel(Panel, i32),
}

use Command::*;

#[derive(Clone)]
pub struct Definition {
    pub command: Command,
    pub palette: &'static str,
    pub control: &'static str,
    key: Option<&'static str>,
}

pub const fn action(command: Command, label: &'static str) -> Definition {
    Definition {
        command,
        palette: label,
        control: label,
        key: None,
    }
}

impl Definition {
    pub const fn short(mut self, label: &'static str) -> Self {
        self.control = label;
        self
    }

    const fn key(mut self, key: &'static str) -> Self {
        self.key = Some(key);
        self
    }
}

const WINDOW_CONTROLS: &[Definition] = &[
    action(OpenPalette, "Command palette…")
        .short("Command palette")
        .key(keys::PALETTE),
    action(OpenStep, "Open step in new tab"),
];

pub(super) const PALETTE_COMMANDS: &[Definition] = &[
    action(ShowPage(Page::Home), "Go to Home").short("Home"),
    action(ShowPage(Page::Explore), "Go to Explore").short("Explore"),
    action(ShowPage(Page::Bill), "Go to Bill").short("Bill"),
    action(Run, "Run query").short("Run").key(keys::RUN),
    action(RunLast, "Run last query").key(keys::LAST_RUN),
    action(OtherSource, "Switch to the other saved source").key(keys::OTHER_SOURCE),
    action(FilterColumn, "Filter by catalog column").short("Filter by this column"),
    action(SaveAs(Export::Csv), "Save CSV as…"),
    action(SaveAs(Export::Parquet), "Save Parquet as…"),
    action(CancelRun, "Cancel query")
        .short("Stop")
        .key(keys::CANCEL),
    action(NewTab, "New tab").key(keys::NEW_QUERY),
    action(OpenFiles, "Open SQL files…").key(keys::OPEN_QUERY),
    action(SaveQuery, "Save query")
        .short("Save")
        .key(keys::SAVE_QUERY),
    action(SaveQueryAs, "Save query as…")
        .short("Save as…")
        .key(keys::SAVE_QUERY_AS),
    action(RenameTab, "Rename tab")
        .short("Rename")
        .key(keys::RENAME_QUERY),
    action(DuplicateTab, "Duplicate tab")
        .short("Duplicate")
        .key(keys::DUPLICATE_QUERY),
    action(CloseOthers, "Close other tabs")
        .short("Close others")
        .key(keys::CLOSE_OTHERS),
    action(CloseTab(None), "Close tab")
        .short("Close")
        .key(keys::CLOSE_QUERY),
    action(ReopenClosedTab, "Reopen closed tab").key(keys::REOPEN_QUERY),
    action(NextTab, "Next tab").key(keys::NEXT_TAB),
    action(PreviousTab, "Previous tab").key(keys::PREVIOUS_TAB),
    action(OpenAsk, ask_bill!()).key(keys::ASK),
    action(CloseAsk, concat!("Close ", ask_bill!())).short("Close"),
    action(SendAsk, "Send question").short("Send"),
    action(CancelAsk, "Cancel agent turn").short("Cancel"),
    action(
        ReplaceKey(Kind::AnthropicApiKey),
        "Replace Anthropic API key…",
    ),
    action(RemoveKey(Kind::AnthropicApiKey), "Remove Anthropic API key"),
    action(ReplaceKey(Kind::FoundryToken), "Update Foundry token…"),
    action(RemoveKey(Kind::FoundryToken), "Remove Foundry token"),
    action(SearchCatalog, "Search catalog").key(keys::SEARCH_CATALOG),
    action(ShowSidebar(Sidebar::Catalog), "Show catalog"),
    action(ShowHistory, "Show history").key(keys::HISTORY),
    action(ShowSidebar(Sidebar::SavedQueries), "Show saved queries"),
    action(ShowJourneys, concat!("Show ", notebook!())),
    action(CloseJourney, concat!("Back to ", notebook!())).short(notebook!()),
    action(OpenJourney, concat!("Open ", notebook!(), " entry")),
    action(CopyAnswer, "Copy answer"),
    action(Sources, "Show sources").key(keys::SOURCES),
    action(FocusEditor, "Focus query editor"),
    action(ToggleAppearance, "Switch between light and dark appearance"),
    action(FollowSystemAppearance, "Follow system appearance"),
    action(View(ResultView::Rows), "Show result rows").short("Rows"),
    action(View(ResultView::Summary), "Show column summary").short("Summary"),
    action(Inspect, "Inspect cell")
        .short("Inspect")
        .key(keys::INSPECT),
    action(FocusInspector, "Focus inspector text"),
    action(CopyValue, "Copy cell value")
        .short("Copy value")
        .key(keys::COPY_VALUE),
    action(CloseInspector, "Close inspector").key("escape"),
    action(SelectRow, "Select result row"),
    action(ExportRows(Export::Csv), "Export CSV").key(keys::EXPORT),
    action(ExportRows(Export::Parquet), "Export Parquet"),
    action(Sort(ColumnSort::Ascending), "Sort column ascending").short("Sort ascending"),
    action(Sort(ColumnSort::Descending), "Sort column descending").short("Sort descending"),
    action(Sort(ColumnSort::Default), "Clear sort"),
    action(CopyRowJson, "Copy result row as JSON").short("Copy row as JSON"),
    action(CopyColumnName, "Copy result column name").short("Copy column name"),
    action(OpenEntry, "Open selected entry in new tab").short("Open in new tab"),
    action(CopySql, "Copy selected SQL").short("Copy SQL"),
    action(RunAgain, "Run selected history entry again").short("Run again"),
    action(InsertName, "Insert catalog name").short("Insert name"),
    action(CopyName, "Copy catalog name").short("Copy name"),
    action(CopyQualifiedName, "Copy qualified table name").short("Copy qualified name"),
    action(ToggleFolder, "Expand or collapse catalog item"),
    action(Preview, "Preview table").short("Preview"),
    action(Summarize, "Summarize table").short("Summarize"),
    action(Reload, "Reload catalog"),
    action(SaveSource, "Save source address"),
    action(ResizeColumn(32), "Widen result column").short("Widen"),
    action(ResizeColumn(-32), "Narrow result column").short("Narrow"),
    action(ResizePanel(Panel::Sidebar, 32), "Widen sidebar"),
    action(ResizePanel(Panel::Sidebar, -32), "Narrow sidebar"),
    action(ResizePanel(Panel::Editor, 32), "Increase editor height"),
    action(ResizePanel(Panel::Editor, -32), "Decrease editor height"),
    action(ResizePanel(Panel::Inspector, 32), "Widen inspector"),
    action(ResizePanel(Panel::Inspector, -32), "Narrow inspector"),
];

impl SessionIssue {
    pub(super) fn actions(self) -> impl Iterator<Item = Definition> {
        const DISMISS: Definition =
            action(DismissRestore, "Dismiss session notice").short("Dismiss");
        const KEEP: Definition = action(DismissRestore, "Keep editing");
        const RETRY: Definition = action(RetrySave, "Retry saving session").short("Retry save");
        const DISCARD: Definition = action(DiscardSession, "Close without saving");
        let primary = match self {
            Self::Restore => DISMISS,
            Self::Save | Self::Notebook | Self::Close => RETRY,
            Self::PausedClose => KEEP,
        };
        let discard = matches!(self, Self::Close | Self::PausedClose).then_some(DISCARD);
        std::iter::once(primary).chain(discard)
    }
}

static REGISTERED: StdMutex<Vec<Definition>> = StdMutex::new(Vec::new());

pub(crate) fn register(definitions: impl IntoIterator<Item = Definition>) {
    let mut registered = REGISTERED.lock().unwrap_or_else(|e| e.into_inner());
    for definition in definitions {
        if !registered.iter().any(|d| d.command == definition.command) {
            registered.push(definition);
        }
    }
}

pub(crate) fn registered() -> Vec<Definition> {
    REGISTERED.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

impl Command {
    pub fn definition(&self) -> Definition {
        WINDOW_CONTROLS
            .iter()
            .chain(PALETTE_COMMANDS)
            .find(|entry| entry.command == *self)
            .cloned()
            .or_else(|| {
                registered()
                    .into_iter()
                    .find(|entry| entry.command == *self)
            })
            .expect("command has a definition")
    }

    pub fn control_label(&self) -> &'static str {
        self.definition().control
    }

    pub fn shortcut_label(&self) -> String {
        self.definition().key.map(keys::label).unwrap_or_default()
    }

    pub fn hint(&self) -> String {
        self.hint_for(self.definition().palette)
    }

    pub fn hint_for(&self, text: &str) -> String {
        self.definition()
            .key
            .map_or_else(|| text.into(), |key| keys::hint(text, key))
    }

    pub fn on_click(self) -> impl Fn(&ClickEvent, &mut Window, &mut App) {
        move |_, window, cx| window.dispatch_action(Box::new(self.clone()), cx)
    }

    pub fn button(self, id: impl Into<ElementId>) -> Button {
        Button::new(id)
            .label(self.control_label())
            .on_click(self.on_click())
    }
}

actions!(mallard_desktop, [Quit]);
pub(crate) const QUIT_LABEL: &str = "Quit Mallard";

pub(super) fn init(cx: &mut App) {
    catalog_search::bind_keys(cx);
    cx.bind_keys(
        PALETTE_COMMANDS
            .iter()
            .chain(WINDOW_CONTROLS)
            .filter_map(|entry| {
                Some(KeyBinding::new(
                    entry.key?,
                    entry.command.clone(),
                    Some(CONTEXT),
                ))
            }),
    );
    cx.bind_keys(
        keys::TAB_NUMBERS
            .into_iter()
            .enumerate()
            .map(|(ix, keys)| KeyBinding::new(keys, SelectTab(ix), Some(CONTEXT))),
    );
    cx.bind_keys([
        KeyBinding::new(keys::RUN, Run, Some("Mallard > Input")),
        KeyBinding::new(keys::SEARCH_CATALOG, SearchCatalog, Some("Mallard > Input")),
        KeyBinding::new("enter", InsertName, Some("Mallard > Tree")),
        KeyBinding::new("escape", CloseInspector, Some("Inspecting > DataTable")),
        KeyBinding::new("escape", CloseInspector, Some("Inspecting > Input")),
        KeyBinding::new("escape", CancelAsk, Some("Ask")),
        KeyBinding::new("escape", CancelAsk, Some("Ask > Input")),
        KeyBinding::new(keys::QUIT, Quit, None),
    ]);
    for context in [
        "Mallard > Tree",
        "CatalogResults",
        "Mallard > DataTable",
        "HistoryList",
        "SavedQueryList",
        "JourneyList",
        "JourneyStep",
    ] {
        cx.bind_keys(
            ["menu", "shift-f10"].map(|key| KeyBinding::new(key, ItemMenu, Some(context))),
        );
    }
    cx.bind_keys([
        KeyBinding::new(keys::COPY, CopySql, Some("JourneyStep")),
        KeyBinding::new("up", MoveEntry(-1), Some("JourneyList")),
        KeyBinding::new("down", MoveEntry(1), Some("JourneyList")),
        KeyBinding::new("enter", OpenJourney, Some("JourneyList")),
        KeyBinding::new("escape", CloseJourney, Some("JourneyDetail")),
        KeyBinding::new(keys::CLOSE_QUERY, CloseAsk, Some("AskPanel")),
    ]);
    for context in ["HistoryList", "SavedQueryList"] {
        cx.bind_keys(
            [
                ("up", MoveEntry(-1)),
                ("down", MoveEntry(1)),
                ("enter", OpenEntry),
                (keys::COPY, CopySql),
            ]
            .map(|(key, cmd)| KeyBinding::new(key, cmd, Some(context))),
        );
    }
    cx.bind_keys([KeyBinding::new(keys::RUN, RunAgain, Some("HistoryList"))]);
    for context in [
        "Mallard > Tree",
        "CatalogField > Input",
        "CatalogResults",
        "CatalogItemMenu",
    ] {
        cx.bind_keys([KeyBinding::new(
            keys::CATALOG_ACTION,
            CatalogAction,
            Some(context),
        )]);
    }
    cx.on_action(|_: &Quit, cx| cx.quit());
}

impl MallardWindow {
    pub(super) fn offered(&self, command: &Command, cx: &App) -> bool {
        let comp = composition(cx);
        match command {
            ReplaceKey(kind) | RemoveKey(kind) => comp.model(*kind).is_some(),
            SaveAs(_) | ExportRows(_) | Sort(_) | View(_) | RetrySort(..) | RetrySummary => {
                comp.engine.is_some()
            }
            ShowPage(Page::Feature(id)) => self.features.iter().any(|f| f.page_available(id, cx)),
            Feature(id) => self
                .features
                .iter()
                .any(|f| f.command_enabled(id, self, cx)),
            ShowSidebar(Sidebar::SavedQueries) => !self.saved_queries.is_empty(),
            TableAction(id) => self.table_action(id).is_some(),
            _ => true,
        }
    }

    pub(super) fn command_enabled(&self, command: &Command, window: &Window, cx: &App) -> bool {
        if !self.offered(command, cx) {
            return false;
        }
        if !self.source_picker.read(cx).has_current() {
            return matches!(
                command,
                ShowPage(Page::Home)
                    | ToggleAppearance
                    | FollowSystemAppearance
                    | RetrySave
                    | DismissRestore
                    | DiscardSession
            );
        }
        let tab = || self.tabs.get(self.active).map(|tab| tab.read(cx));
        let grid = || tab().map(|tab| tab.shown_grid().read(cx));
        match command {
            CloseAsk => self.ask_panel.is_some(),
            CloseJourney => {
                self.ask_panel == Some(AskView::Journeys) && self.notebook.read(cx).open
            }
            SendAsk => self.ask.read(cx).can_send(cx),
            CancelAsk => self.ask.read(cx).is_busy(),
            RemoveKey(kind) => self.ask.read(cx).has_key(*kind, cx),
            Run => tab().is_some_and(|tab| !tab.is_running()),
            RunLast => !self.history.is_empty(),
            OtherSource => tab().is_some() && self.source_picker.read(cx).other_source().is_some(),
            FollowSystemAppearance => self.appearance.is_some(),
            FilterColumn => {
                self.reads_duckdb(cx) && self.selected_row(cx).is_some_and(CatalogRow::is_column)
            }
            DismissRestore | RetrySave | DiscardSession => self
                .session_error
                .as_ref()
                .is_some_and(|(_, issue)| issue.actions().any(|entry| &entry.command == command)),
            RetrySort(..) | RetrySummary => grid()
                .and_then(|grid| grid.delegate().notice.as_ref())
                .is_some_and(|p| &p.command == command),
            CancelRun => tab().is_some_and(QueryTab::is_running),
            SaveQuery
            | SaveQueryAs
            | RenameTab
            | DuplicateTab
            | CloseTab(None)
            | FocusEditor
            | Edit(_)
            | ResizePanel(Panel::Editor, _)
            | SwitchSource(_) => tab().is_some(),
            CloseOthers | NextTab | PreviousTab => self.tabs.len() > 1,
            ReopenClosedTab => self.can_reopen_closed_tab(),
            SelectTab(ix) | CloseTab(Some(ix)) => *ix < self.tabs.len(),
            Parameter(ix) => tab().is_some_and(|tab| *ix < tab.param_count),
            SelectColumn(ix, name) => grid().is_some_and(|grid| {
                *ix < grid.delegate().columns_count(cx)
                    && grid.delegate().column(*ix, cx).name == *name
            }),
            SelectRow | CopyRowJson => grid().is_some_and(|grid| grid.selected_cell().is_some()),
            View(_) | ExportRows(_) | SaveAs(_) => {
                tab().is_some_and(|tab| tab.table.read(cx).delegate().result.is_some())
            }
            Inspect => grid()
                .and_then(|grid| grid.delegate().result.as_ref())
                .is_some_and(|r| r.rows() > 0),
            Sort(ColumnSort::Default) => {
                grid().is_some_and(|grid| grid.delegate().sorted.is_some())
            }
            Sort(_) | ResizeColumn(_) | CopyColumnName => {
                grid().and_then(GridItem::selected).is_some()
            }
            FocusInspector | CloseInspector | ResizePanel(Panel::Inspector, _) => {
                tab().is_some_and(|tab| tab.inspected.is_some())
            }
            CopyValue => tab()
                .and_then(|tab| tab.inspected.as_ref())
                .is_some_and(|i| i.value.is_some()),
            OpenJourney | CopyAnswer => {
                let notebook = self.notebook.read(cx);
                self.entries(window, cx) == Some(Entries::Journeys)
                    && notebook.entry().is_some_and(|id| {
                        *command == OpenJourney
                            || notebook.journey(id).is_some_and(|j| j.answer.is_some())
                    })
            }
            OpenEntry | CopySql | RunAgain => self.entries(window, cx).is_some_and(|list| {
                list != Entries::Journeys
                    && (*command != RunAgain || list == Entries::History)
                    && self.cursor(list, cx) < self.entry_count(list, cx)
            }),
            CopyQualifiedName => self
                .selected_row(cx)
                .is_some_and(|row| !row.is_column() && row.table(&self.rows).is_some()),
            CopyName | Preview => self.picked_table(cx).is_some(),
            InsertName => tab().is_some() && self.picked_table(cx).is_some(),
            ToggleFolder if self.search.active() => {
                self.search.selected_folder(&self.rows).is_some()
            }
            ToggleFolder => self
                .tree
                .read(cx)
                .selected_item()
                .is_some_and(TreeItem::is_folder),
            Summarize => self.reads_duckdb(cx) && self.picked_table(cx).is_some(),
            TableAction(id) => self.table_action(id).is_some_and(|action| {
                self.selected_row(cx)
                    .is_some_and(|row| !action.needs_row_counts || row.tracks_changes(&self.rows))
            }),
            ShowPage(Page::Feature(id)) => self.features.iter().any(|f| f.page_available(id, cx)),
            Feature(id) => self
                .features
                .iter()
                .any(|f| f.command_enabled(id, self, cx)),
            AddSource(kind) => composition(cx).connector(kind).is_some(),
            SaveSource => self.source_picker.read(cx).can_save(),
            _ => true,
        }
    }

    pub(super) fn execute(&mut self, cmd: &Command, window: &mut Window, cx: &mut Context<Self>) {
        if self.run_menu_shortcut(cmd, window, cx) {
            return;
        }
        if !self.command_enabled(cmd, window, cx) {
            cx.propagate();
            return;
        }
        if let Some(page) = self.page_for(cmd)
            && page != self.page
        {
            self.show_page(page, window, cx);
        }
        self.execute_at(cmd, None, window, cx);
    }

    pub(super) fn execute_at(
        &mut self,
        cmd: &Command,
        target: Option<&Target>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let tab = || self.active_tab();
        let clicked = || match target {
            Some(Target::Grid { item, .. }) => Some(*item),
            _ => None,
        };
        match cmd {
            OpenPalette => self.open_palette(window, cx),
            ShowPage(page) => self.show_page(*page, window, cx),
            ToggleAppearance => {
                let next = if cx.theme().is_dark() {
                    Appearance::Light
                } else {
                    Appearance::Dark
                };
                self.set_appearance(Some(next), window, cx);
            }
            FollowSystemAppearance => self.set_appearance(None, window, cx),
            OpenAsk if self.page == Page::Bill => self
                .ask
                .update(cx, |ask, cx| ask.focus_question(window, cx)),
            OpenAsk => self.open_ask(window, cx),
            CloseAsk => self.close_ask_panel(window, cx),
            SendAsk => self.ask.update(cx, |ask, cx| ask.send_question(window, cx)),
            CancelAsk => self.ask.update(cx, |ask, cx| ask.cancel(cx)),
            ChooseAgent(choice) => self
                .ask
                .update(cx, |ask, cx| ask.choose_agent(choice.clone(), window, cx)),
            ReplaceKey(kind) => {
                let location = self.location(cx);
                if self.page == Page::Explore
                    && self.ask_panel != Some(AskView::Ask)
                    && composition(cx)
                        .account(&location)
                        .is_some_and(|a| a.kind() == *kind)
                {
                    self.source_picker
                        .update(cx, |picker, cx| picker.update_token(&location, window, cx));
                } else {
                    self.ask
                        .update(cx, |ask, cx| ask.ask_for_key(*kind, window, cx));
                }
            }
            RemoveKey(kind) => self
                .ask
                .update(cx, |ask, cx| ask.remove_key(*kind, window, cx)),
            Run => tab().update(cx, QueryTab::run),
            CancelRun => tab().update(cx, QueryTab::cancel),
            NewTab => self.new_tab("", window, cx),
            OpenFiles => self.open_query_files(window, cx),
            SaveQuery | SaveQueryAs => self.save_query(*cmd == SaveQueryAs, window, cx),
            RenameTab => self.start_rename(window, cx),
            DuplicateTab => self.new_tab(&tab().read(cx).sql(cx), window, cx),
            CloseOthers => self.close_other_tabs(window, cx),
            CloseTab(ix) => self.close_tab(ix.unwrap_or(self.active), window, cx),
            ReopenClosedTab => self.reopen_closed_tab(window, cx),
            NextTab => self.select_tab((self.active + 1) % self.tabs.len(), window, cx),
            PreviousTab => self.select_tab(
                (self.active + self.tabs.len() - 1) % self.tabs.len(),
                window,
                cx,
            ),
            SelectTab(ix) => self.select_tab(*ix, window, cx),
            SearchCatalog => self.focus_catalog_search(window, cx),
            ShowSidebar(side) => self.show_sidebar(*side, window, cx),
            ShowJourneys => self.show_journeys(window, cx),
            CloseJourney => self.close_journey(window, cx),
            ShowHistory => {
                self.open_history();
                cx.notify();
            }
            ItemMenu => self.keyboard_menu(window, cx),
            CatalogAction => {
                if let Some(action) = self.selected_row(cx).and_then(CatalogRow::action) {
                    self.execute(&action, window, cx);
                }
            }
            OtherSource => {
                if let Some(location) = self.source_picker.read(cx).other_source().cloned() {
                    self.switch_source(&location, window, cx);
                }
            }
            RunLast => self.run_last(window, cx),
            DismissRestore => {
                self.session_error = None;
                cx.notify();
            }
            RetrySave => {
                if matches!(self.session_error, Some((_, SessionIssue::Close))) {
                    if self.can_close(cx) {
                        window.remove_window();
                    }
                } else {
                    let result = self.save_now(cx);
                    self.saved_result(result, SessionIssue::Save, cx);
                }
            }
            DiscardSession => {
                self.discard_on_close = true;
                window.remove_window();
            }
            RetrySummary => tab().update(cx, QueryTab::summarize),
            RetrySort(col, sort) => tab().update(cx, |tab, cx| {
                tab.sort_column(Some(GridItem::Header(*col)), *sort, window, cx)
            }),
            MoveEntry(by) => self.move_entry(*by, window, cx),
            OpenJourney | CopyAnswer => {
                let id = match target {
                    Some(Target::Journey(id)) => Some(*id),
                    _ => self.notebook.read(cx).entry(),
                };
                let Some(id) = id else { return };
                if *cmd == OpenJourney {
                    self.open_journey(id, window, cx);
                } else {
                    self.notebook
                        .update(cx, |notebook, cx| notebook.copy_answer(id, cx));
                }
            }
            OpenStep => {
                if let Some(Target::Step(id)) = target {
                    self.open_step(*id, window, cx);
                }
            }
            OpenEntry | CopySql | RunAgain => {
                let selected = if target.is_none() {
                    self.selected_entry(window, cx)
                } else {
                    None
                };
                let Some(entry) = target.or(selected.as_ref()) else {
                    return;
                };
                if *cmd == CopySql {
                    self.copy_sql(entry, cx);
                } else {
                    self.open_entry(entry, *cmd == RunAgain, window, cx);
                }
            }
            Sources => {
                self.source_picker
                    .update(cx, |picker, cx| picker.toggle(cx));
            }
            AddSource(kind) => {
                let kind = *kind;
                self.source_picker
                    .update(cx, |picker, cx| picker.start(kind, window, cx))
            }
            UpdateToken => {
                let location = self.location(cx);
                self.source_picker
                    .update(cx, |picker, cx| picker.update_token(&location, window, cx));
            }
            SaveSource => self
                .source_picker
                .update(cx, |picker, cx| picker.submit(window, cx)),
            Feature(id) => {
                for feature in self.features() {
                    feature.run(id, self, window, cx);
                }
            }
            TableAction(id) => self.run_table_action(id, target, window, cx),
            SwitchSource(location) => self.switch_source(location, window, cx),
            RemoveSource(location) => self.remove_source(location, cx),
            OpenSql(sql) => self.new_tab(sql, window, cx),
            FocusEditor => self.focus_active(window, cx),
            Edit(name) => {
                let editor = tab().read(cx).editor.focus_handle(cx);
                window.focus(&editor, cx);
                if let Ok(action) = cx.build_action(name, None) {
                    editor.dispatch_action(&*action, window, cx);
                }
            }
            SelectColumn(col, _) => tab().update(cx, |tab, cx| tab.select_column(*col, window, cx)),
            SelectRow => tab().update(cx, |tab, cx| tab.select_row(window, cx)),
            Parameter(ix) => tab().update(cx, |tab, cx| tab.focus_parameter(*ix, window, cx)),
            InsertName => self.insert_name(target, window, cx),
            CopyName | CopyQualifiedName => self.copy_name(target, *cmd == CopyQualifiedName, cx),
            Preview => self.preview_table(target, window, cx),
            Summarize => self.summarize_table(target, window, cx),
            FilterColumn => self.filter_column(target, window, cx),
            ToggleFolder => self.toggle_folder(window, cx),
            Reload => self.reload_catalog(cx),
            View(view) => tab().update(cx, |tab, cx| tab.show_view(*view, window, cx)),
            Inspect => tab().update(cx, |tab, cx| tab.inspect_cell(clicked(), window, cx)),
            CopyValue => tab().update(cx, |tab, cx| match clicked() {
                Some(item) => tab.copy_cell(item, cx),
                None => tab.copy_value(cx),
            }),
            CopyRowJson => tab().update(cx, |tab, cx| tab.copy_row_json(clicked(), cx)),
            CopyColumnName => tab().update(cx, |tab, cx| tab.copy_column_name(clicked(), cx)),
            FocusInspector => window.focus(&tab().read(cx).inspector.focus_handle(cx), cx),
            CloseInspector => tab().update(cx, |tab, cx| tab.close_inspector(window, cx)),
            ExportRows(format) => tab().update(cx, |tab, cx| tab.quick_export(*format, cx)),
            SaveAs(format) => tab().update(cx, |tab, cx| tab.save_as(*format, cx)),
            Sort(sort) => tab().update(cx, |tab, cx| tab.sort_column(clicked(), *sort, window, cx)),
            ResizeColumn(delta) => {
                tab().update(cx, |tab, cx| tab.resize_column(clicked(), *delta, cx))
            }
            ResizePanel(panel, delta) => {
                let (group, ix): (&Entity<ResizableState>, _) = match panel {
                    Panel::Sidebar => (&self.layout, 0),
                    Panel::Editor => (&tab().read(cx).layout, 0),
                    Panel::Inspector => (&tab().read(cx).inspector_layout, 1),
                };
                group.clone().update(cx, |group, cx| {
                    if let Some(size) = group.sizes().get(ix) {
                        group.resize_panel(ix, *size + px(*delta as f32), window, cx);
                    }
                });
            }
        }
    }
}
