pub const ASK_BILL: &str = ask_bill!();
pub const NOTEBOOK: &str = notebook!();

mod catalog_actions;
mod catalog_search;
pub mod commands;
mod history;
mod item_menu;
mod pages;
mod palette;
mod query_files;
mod side_panel;
mod sidebar;
mod status_bar;
mod tabs;
mod title_bar;
use catalog_search::{CatalogRow, CatalogSearch};
pub use commands::Command;
use query_files::TabRename;

use std::{collections::HashMap, rc::Rc, sync::Arc, time::Duration};

use gpui_kit::{
    TestSupportExt as _,
    base::TestTextExt as _,
    component::{
        ActiveTheme as _, Icon, IconName, Sizable as _, Theme, ThemeMode, TitleBar,
        button::Button,
        h_flex,
        input::{Input, InputEvent, InputState},
        kbd::Kbd,
        list::ListItem,
        popover::Popover,
        resizable::{ResizableState, h_resizable, resizable_panel},
        tab::{Tab, TabBar},
        tooltip::Tooltip,
        tree::{TreeItem, TreeState, tree},
        v_flex,
    },
    prelude::FluentBuilder as _,
    *,
};

use mallard_source::{Location, SourceRef};

use crate::{
    app::keys,
    app::layout,
    app::saved::{self, Appearance, HISTORY, Ran, RanOutcome, Saved, SavedTab, Store},
    app::theme::{Controls as _, Tabs as _, tokens},
    art::bill::Bill,
    ask::{AskPanel, agents::AgentChoice},
    composition::{AddForm, Composition, ResultEngine, SqlCheck, WindowFeature, composition},
    notebook::Notebook,
    notebook::journal::Journal,
    sources::source_picker::{SourcePicker, SourcePickerEvent},
    workbench::catalog::{self, Catalog},
    workbench::tab::{QueryTab, TabEvent, Tone, count_rows, seconds},
};

pub const MIN_WINDOW_SIZE: Size<Pixels> = size(px(900.), px(640.));

pub fn window_options(bounds: WindowBounds) -> WindowOptions {
    WindowOptions {
        window_bounds: Some(bounds),
        window_min_size: Some(MIN_WINDOW_SIZE),
        #[cfg(target_os = "linux")]
        window_decorations: Some(WindowDecorations::Client),
        titlebar: Some(TitlebarOptions {
            traffic_light_position: Some(point(px(16.), px(18.))),
            ..TitleBar::title_bar_options()
        }),
        ..TitleBar::window_options()
    }
}

fn saved_tab(tab: &QueryTab, cx: &App) -> SavedTab {
    SavedTab {
        path: tab.file.as_ref().map(|file| file.path.clone()),
        title: tab.title.to_string(),
        sql: tab.sql(cx),
        source: Some(tab.location().clone()),
    }
}

fn no_source() -> Location {
    Location::new("", "")
}

struct Known {
    source: SourceRef,
    catalog: Option<Arc<Catalog>>,
    checker: Option<Arc<dyn SqlCheck>>,
}

impl Known {
    fn new(source: SourceRef) -> Self {
        Self {
            source,
            catalog: None,
            checker: None,
        }
    }
}

const CONTEXT: &str = "Mallard";

pub fn init(composition: Composition, cx: &mut App) {
    commands::register(composition.definitions());
    cx.set_global(composition);
    crate::app::theme::init(cx);
    commands::init(cx);
    super::menus::init(cx);
}

pub enum CatalogState {
    Loading,
    Ready(Arc<Catalog>),
    Failed(SharedString),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Sidebar {
    Catalog,
    SavedQueries,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Page {
    Home,
    Explore,
    Bill,
    Feature(&'static str),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum AskView {
    Ask,
    Journeys,
}

const ASK_PANEL_MIN: Pixels = px(280.);
const SIDEBAR_WIDTH: Pixels = px(270.);

#[derive(Clone, Copy, PartialEq)]
enum Entries {
    History,
    SavedQueries,
    Journeys,
}

pub struct MallardWindow {
    pub page: Page,
    home: Entity<crate::home::Home>,
    bill_page: Entity<crate::bill_page::BillPage>,
    pub tabs: Vec<Entity<QueryTab>>,
    pub active: usize,
    pub history: Vec<Ran>,
    pub sidebar: Sidebar,
    pub history_open: bool,
    pub ask_panel: Option<AskView>,
    pub tree: Entity<TreeState>,
    pub catalog: CatalogState,
    layout: Entity<ResizableState>,
    tab_scroll: ScrollHandle,
    tab_overflow: Pixels,
    session_error: Option<(SharedString, SessionIssue)>,
    discard_on_close: bool,
    known: HashMap<Location, Known>,
    shown: Location,
    pub notebook: Entity<Notebook>,
    pub features: Vec<Rc<dyn WindowFeature>>,
    table_actions: Vec<&'static crate::composition::TableAction>,
    pub(crate) saved_queries: Vec<crate::composition::SavedQuery>,
    pub ask: Entity<AskPanel>,
    status_bill: Entity<Bill>,
    panel_bill: Entity<Bill>,
    ask_button_focus: FocusHandle,
    appearance: Option<Appearance>,
    search: CatalogSearch,
    menus: item_menu::ItemMenus,
    rows: Rc<Vec<CatalogRow>>,
    store: Store,
    catalog_task: Task<()>,
    _clock: Task<()>,
    save_task: Task<()>,
    saves: u64,
    tab_subscriptions: HashMap<EntityId, [Subscription; 2]>,
    closed: Vec<(usize, SavedTab)>,
    preserved: Preserved,
    engine: Option<Arc<dyn ResultEngine>>,
    _subscriptions: Vec<Subscription>,
    renaming: Option<TabRename>,
    pub source_picker: Entity<SourcePicker>,
}

#[derive(Default)]
struct Preserved {
    tabs: Vec<SavedTab>,
    sources: Vec<Location>,
    source: Option<Location>,
}

impl Drop for MallardWindow {
    fn drop(&mut self) {
        self.close_engine();
    }
}

#[derive(Clone, Copy, PartialEq)]
enum SessionIssue {
    Restore,
    Save,
    Notebook,
    Close,
    PausedClose,
}

impl MallardWindow {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let startup = composition(cx)
            .connectors
            .iter()
            .find_map(|connector| Some(Location::new(connector.kind(), connector.startup()?)));
        Self::open(startup, Store::standard(), window, cx)
    }

    pub fn open(
        startup: Option<Location>,
        store: Store,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe_window_appearance(window, |this, window, cx| {
            if this.appearance.is_none() {
                Theme::sync_system_appearance(Some(window), cx)
            }
        })
        .detach();
        let view = cx.entity().downgrade();
        window.on_window_should_close(cx, move |_, cx| {
            view.upgrade()
                .is_none_or(|view| view.update(cx, |this, cx| this.can_close(cx)))
        });
        cx.on_app_quit(|this, cx| {
            this.shut_down(cx);
            async {}
        })
        .detach();
        let (saved, warning) = store.restore();
        let Saved {
            mut tabs,
            active,
            history,
            sources,
            source,
            agent,
            accounts,
            appearance,
        } = saved;
        for tab in &mut tabs {
            if tab.source.is_none() {
                tab.source.clone_from(&source);
            }
        }
        let comp = composition(cx);
        let (sources, unknown_sources): (Vec<_>, Vec<_>) =
            sources.into_iter().partition(|s| comp.knows(s));
        let unknown_source = source.clone().filter(|s| !comp.knows(s));
        let selected = startup
            .or(source.filter(|s| comp.knows(s)))
            .or_else(|| sources.first().cloned());
        let (current, mut invalid) = match selected.as_ref().map(|s| comp.open(s)).transpose() {
            Ok(source) => (source, None),
            Err(error) => (None, Some(error)),
        };
        let mut sources = sources;
        if let Some(source) = &current
            && !sources.contains(&source.location())
        {
            sources.push(source.location());
        }
        let location = match (&selected, &invalid) {
            (Some(selected), None) => selected.clone(),
            _ => no_source(),
        };
        let tree = cx.new(|cx| TreeState::new(cx));
        let menus = item_menu::ItemMenus::new(cx);
        let mut journal = Journal::open(store.journal_path());
        let warning = warning.or(journal.warning.take());
        let notebook = cx.new(|cx| Notebook::new(journal, menus.anchor.clone(), cx));
        let home = cx.new(|cx| crate::home::Home::new(notebook.clone(), cx));
        let source_picker = cx.new(|_| SourcePicker::new(sources, location.clone()));
        let ask = cx.new(|cx| {
            AskPanel::new(
                agent,
                accounts,
                source_picker.clone(),
                location.clone(),
                current.clone(),
                cx,
            )
        });
        let bill_page =
            cx.new(|cx| crate::bill_page::BillPage::new(ask.clone(), notebook.clone(), cx));
        let status_bill = cx.new(|_| Bill::new(px(18.)));
        let ask_button_focus = cx.focus_handle();
        let layout = cx.new(|_| ResizableState::default());
        let mut subscriptions = vec![
            cx.on_blur(&tree.focus_handle(cx), window, |this, _, cx| {
                this.search.browsing_from_field = false;
                cx.notify();
            }),
            cx.observe(&tree, |_, _, cx| cx.notify()),
            cx.subscribe(&tree, Self::on_tree_event),
            cx.on_focus_out(&menus.history.focus, window, |this, _, _, cx| {
                if !this.menus.is_open() {
                    this.close_history();
                    cx.notify();
                }
            }),
            cx.on_focus_in(&ask_button_focus, window, |this, window, cx| {
                if window.last_input_was_keyboard() {
                    this.status_bill.update(cx, |bill, cx| bill.chatter(cx));
                }
            }),
            cx.observe(&layout, |this, _, cx| {
                this.tab_scroll.scroll_to_item(this.active);
                cx.notify();
            }),
            cx.subscribe_in(&notebook, window, Self::on_notebook_event),
            cx.subscribe_in(&ask, window, Self::on_ask_event),
            cx.subscribe_in(&source_picker, window, Self::on_source_picker_event),
            cx.subscribe_in(&bill_page, window, Self::on_bill_page_event),
        ];
        let mut features = vec![];
        for feature in composition(cx).features.clone() {
            let (opened, watching) = feature.open(window, cx);
            features.push(opened);
            subscriptions.extend(watching);
        }
        home.update(cx, |home, _| home.set_features(features.clone()));
        let mut known = HashMap::new();
        if let Some(source) = &current {
            known.insert(location.clone(), Known::new(source.clone()));
        }
        let mut this = Self {
            page: Page::Home,
            home,
            bill_page,
            tabs: vec![],
            active: 0,
            history,
            sidebar: Sidebar::Catalog,
            tree,
            catalog: CatalogState::Loading,
            layout,
            tab_scroll: ScrollHandle::default(),
            tab_overflow: px(0.),
            session_error: None,
            discard_on_close: false,
            notebook,
            features,
            saved_queries: composition(cx)
                .features
                .iter()
                .flat_map(|f| f.saved_queries())
                .collect(),
            table_actions: composition(cx)
                .features
                .iter()
                .flat_map(|f| f.table_actions())
                .collect(),
            ask,
            status_bill,
            panel_bill: cx.new(|_| Bill::new(px(22.))),
            ask_button_focus,
            appearance,
            known,
            shown: location.clone(),
            rows: Rc::default(),
            search: CatalogSearch::new(window, cx),
            menus,
            saves: store.last_saved(),
            store,
            catalog_task: Task::ready(()),
            _clock: cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor()
                        .timer(Duration::from_secs(60))
                        .await;
                    if this.update(cx, |_, cx| cx.notify()).is_err() {
                        break;
                    }
                }
            }),
            save_task: Task::ready(()),
            tab_subscriptions: HashMap::new(),
            closed: Vec::new(),
            preserved: Preserved {
                tabs: vec![],
                sources: unknown_sources,
                source: unknown_source,
            },
            engine: composition(cx).engine.clone(),
            _subscriptions: subscriptions,
            renaming: None,
            source_picker,
            history_open: false,
            ask_panel: None,
        };
        let active = tabs
            .iter()
            .take(active.saturating_add(1))
            .filter(|tab| tab.source.as_ref().is_none_or(|s| this.can_open(s, cx)))
            .count()
            .saturating_sub(1);
        for tab in tabs {
            match tab.source {
                Some(ref source) if !this.can_open(source, cx) => this.preserved.tabs.push(tab),
                _ => _ = this.restore_tab(tab, window, cx),
            }
        }
        if this.tabs.is_empty() {
            this.restore_tab(
                SavedTab {
                    path: None,
                    title: "Query 1".into(),
                    sql: String::new(),
                    source: None,
                },
                window,
                cx,
            );
        }
        this.active = active.min(this.tabs.len() - 1);
        this.tab_scroll.scroll_to_item(this.active);
        this.focus_home(window, cx);
        this.shown = this.active_tab().read(cx).location().clone();
        this.apply_appearance(window, cx);
        if selected.is_none() {
            window.set_window_title("Mallard");
            if let [only] = composition(cx).connectors.as_slice()
                && matches!(only.form(), AddForm::Token { .. })
            {
                let kind = only.kind();
                this.source_picker
                    .update(cx, |picker, cx| picker.start(kind, window, cx));
            }
        } else if invalid.is_some() {
            window.set_window_title("Mallard");
            if let Some(selected) = selected
                && this.source_picker.update(cx, |picker, cx| {
                    picker.ask_to_connect(&selected, invalid.clone().map(Into::into), window, cx)
                })
            {
                invalid = None;
            }
        } else {
            this.show_source(true, window, cx);
            this.refresh_home(cx);
        }
        this.session_error = warning
            .or(invalid)
            .map(|s| (s.into(), SessionIssue::Restore))
            .or(this.session_error.take());
        this
    }

    fn can_open(&self, location: &Location, cx: &App) -> bool {
        *location == self.shown || composition(cx).knows(location)
    }

    pub fn notify_home(&self, cx: &mut App) {
        self.home.update(cx, |_, cx| cx.notify());
    }

    pub fn page(&self) -> Page {
        self.page
    }

    pub fn catalog_failure(&self) -> Option<&SharedString> {
        match &self.catalog {
            CatalogState::Failed(why) => Some(why),
            _ => None,
        }
    }

    pub fn features(&self) -> Vec<Rc<dyn WindowFeature>> {
        self.features.clone()
    }

    pub fn shown(&self) -> &Location {
        &self.shown
    }

    pub fn has_source(&self, cx: &App) -> bool {
        self.source_picker.read(cx).has_current()
    }

    pub fn source_for(&mut self, location: &Location, cx: &App) -> Result<SourceRef, String> {
        if let Some(known) = self.known.get(location) {
            return Ok(known.source.clone());
        }
        let source = composition(cx).open(location)?;
        self.known
            .insert(location.clone(), Known::new(source.clone()));
        Ok(source)
    }

    pub(super) fn checker_for(&self, location: &Location) -> Option<Arc<dyn SqlCheck>> {
        self.known.get(location)?.checker.clone()
    }

    pub fn known_catalog(&self, location: &Location) -> Option<Arc<Catalog>> {
        self.known.get(location)?.catalog.clone()
    }

    pub fn location(&self, cx: &App) -> Location {
        self.tabs
            .get(self.active)
            .map(|tab| tab.read(cx).location().clone())
            .unwrap_or_else(|| self.shown.clone())
    }

    pub fn source(&self, cx: &App) -> Option<SourceRef> {
        match self.tabs.get(self.active) {
            Some(tab) => tab.read(cx).source().cloned(),
            None => self.known.get(&self.shown).map(|k| k.source.clone()),
        }
    }

    fn show_source(&mut self, initial: bool, window: &mut Window, cx: &mut Context<Self>) {
        let location = self.location(cx);
        if !initial && location == self.shown {
            return;
        }
        if location != self.shown {
            self.search.clear(window, cx);
        }
        self.shown = location.clone();
        let source = self.source(cx);
        self.search.set_source(
            source.as_ref().is_some_and(|s| s.browser().is_some()),
            window,
            cx,
        );
        let name = composition(cx).name(&location);
        window.set_window_title(&format!("Mallard — {name}"));
        self.source_picker
            .update(cx, |picker, cx| picker.set_current(location.clone(), cx));
        match self.known_catalog(&location) {
            Some(catalog) => self.show_catalog(catalog, false, cx),
            None => self.load_catalog(cx),
        }
        for feature in self.features() {
            feature.source_shown(&location, self, cx);
        }
        if self
            .ask
            .update(cx, |ask, cx| ask.set_location(location, source, window, cx))
        {
            self.unfollow(cx);
        }
        cx.notify();
    }

    pub fn remove_source(&mut self, location: &Location, cx: &mut Context<Self>) {
        if *location == self.shown {
            return;
        }
        let shown = self.shown.clone();
        let source = self.source(cx);
        let checker = self.checker_for(&shown);
        for tab in &self.tabs {
            if tab.read(cx).location() == location {
                tab.update(cx, |tab, cx| {
                    tab.set_source(shown.clone(), source.clone(), checker.clone(), cx)
                });
            }
        }
        for (_, closed) in &mut self.closed {
            if closed.source.as_ref() == Some(location) {
                closed.source = Some(shown.clone());
            }
        }
        self.known.remove(location);
        self.source_picker
            .update(cx, |picker, cx| picker.remove_source(location, cx));
        for feature in self.features() {
            feature.source_removed(location, self, cx);
        }
    }

    pub fn switch_source(
        &mut self,
        location: &Location,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let source = match self.source_for(location, cx) {
            Ok(source) => source,
            Err(error) => {
                let asked = self.source_picker.update(cx, |picker, cx| {
                    picker.ask_to_connect(location, Some(error.clone().into()), window, cx)
                });
                if !asked {
                    self.session_error = Some((error.into(), SessionIssue::Restore));
                }
                cx.notify();
                return;
            }
        };
        let checker = self.checker_for(location);
        let first = !self.source_picker.read(cx).has_current();
        for (ix, tab) in self.tabs.iter().enumerate() {
            if ix == self.active || (first && *tab.read(cx).location() == self.shown) {
                tab.update(cx, |tab, cx| {
                    tab.set_source(location.clone(), Some(source.clone()), checker.clone(), cx)
                });
            }
        }
        self.show_source(first, window, cx);
        if first {
            self.show_page(Page::Explore, window, cx);
        }
        self.source_picker.update(cx, |picker, cx| picker.close(cx));
        self.focus_active(window, cx);
        self.save_soon(cx);
        cx.notify();
    }

    fn refresh_connection(
        &mut self,
        location: &Location,
        source: Option<&SourceRef>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(source) = source {
            self.known
                .insert(location.clone(), Known::new(source.clone()));
        } else {
            self.known.remove(location);
        }
        for tab in &self.tabs {
            if tab.read(cx).location() == location {
                tab.update(cx, |tab, cx| {
                    tab.cancel(cx);
                    tab.set_source(location.clone(), source.cloned(), None, cx)
                });
            }
        }
        if self.shown == *location && self.has_source(cx) {
            self.show_source(true, window, cx);
        }
    }

    fn on_source_picker_event(
        &mut self,
        _: &Entity<SourcePicker>,
        event: &SourcePickerEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            SourcePickerEvent::Switch(location) => self.switch_source(location, window, cx),
            SourcePickerEvent::Remove(location) => self.remove_source(location, cx),
            SourcePickerEvent::Changed => self.save_soon(cx),
            SourcePickerEvent::Connect(kind) => {
                let account = match composition(cx).connector(kind).map(|c| c.form()) {
                    Some(AddForm::Token { account, .. }) => self.ask.read(cx).account(account, cx),
                    _ => None,
                };
                let kind = *kind;
                self.source_picker.update(cx, |picker, cx| {
                    picker.connect_with(kind, account, window, cx)
                });
            }
            SourcePickerEvent::Connected {
                source,
                account,
                switch,
            } => {
                let location = source.location();
                self.refresh_connection(&location, Some(source), window, cx);
                if *switch {
                    self.ask
                        .update(cx, |ask, cx| ask.set_account(account.clone(), cx));
                    self.switch_source(&location, window, cx);
                } else {
                    if self.ask.read(cx).account(account.kind(), cx).as_ref() == Some(account) {
                        self.ask.update(cx, |ask, cx| ask.forget_key(account, cx));
                    }
                    self.focus_active(window, cx);
                }
            }
        }
    }

    pub fn saved(&self, cx: &App) -> Saved {
        let picker = self.source_picker.read(cx);
        let source = if picker.has_current() {
            Some(self.shown.clone())
        } else {
            self.preserved.source.clone()
        };
        let mut tabs: Vec<SavedTab> = self
            .tabs
            .iter()
            .map(|tab| {
                let mut saved = saved_tab(tab.read(cx), cx);
                if !picker.has_current() && saved.source.as_ref() == Some(&self.shown) {
                    saved.source = None;
                }
                saved
            })
            .collect();
        tabs.extend(self.preserved.tabs.iter().cloned());
        let mut sources = picker.sources.clone();
        sources.extend(self.preserved.sources.iter().cloned());
        Saved {
            tabs,
            active: self.active,
            history: self.history.clone(),
            source,
            sources,
            agent: self.ask.read(cx).agent_to_save(),
            accounts: self.ask.read(cx).accounts.clone(),
            appearance: self.appearance,
        }
    }

    fn save_soon(&mut self, cx: &mut Context<Self>) {
        self.save_task = cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(500))
                .await;
            let Ok((store, seq, saved)) = this.update(cx, |this, cx| this.snapshot(cx)) else {
                return;
            };
            let result = cx
                .background_spawn(async move { store.save(seq, &saved) })
                .await;
            _ = this.update(cx, |this, cx| {
                if this.saves == seq {
                    this.saved_result(result, SessionIssue::Save, cx);
                }
            });
        });
    }

    pub fn shut_down(&mut self, cx: &mut App) {
        self.ask.update(cx, |ask, _| ask.end());
        if !self.discard_on_close
            && let Err(e) = self.save_now(cx)
        {
            eprintln!(
                "Mallard couldn’t save the session. Check your data folder’s permissions. {e:#}"
            );
        }
        self.close_engine();
    }

    fn close_engine(&self) {
        if let Some(engine) = &self.engine {
            engine.close();
        }
    }

    fn can_close(&mut self, cx: &mut Context<Self>) -> bool {
        if self.discard_on_close {
            return true;
        }
        let result = self.save_now(cx);
        let saved = result.is_ok();
        self.saved_result(result, SessionIssue::Close, cx);
        saved
    }

    fn save_now(&mut self, cx: &App) -> anyhow::Result<()> {
        self.save_task = Task::ready(());
        let (store, seq, saved) = self.snapshot(cx);
        let session = store.save(seq, &saved);
        self.notebook.read(cx).flush()?;
        if matches!(self.session_error, Some((_, SessionIssue::Notebook))) {
            self.session_error = None;
        }
        session
    }

    fn saved_result(
        &mut self,
        result: anyhow::Result<()>,
        issue: SessionIssue,
        cx: &mut Context<Self>,
    ) {
        match result {
            Err(e) if self.store.saving_paused() => {
                if issue == SessionIssue::Close {
                    self.session_error = Some((e.to_string().into(), SessionIssue::PausedClose));
                } else if self.session_error.is_none() {
                    self.session_error = Some((e.to_string().into(), SessionIssue::Restore));
                }
            }
            Err(e) => {
                let message = format!(
                    "Couldn’t save this session. {} Check your data folder’s permissions and available space, then retry.",
                    crate::plain_errors::file_cause(e.as_ref())
                );
                self.session_error = Some((message.into(), issue));
            }
            Ok(())
                if !matches!(
                    self.session_error,
                    Some((_, SessionIssue::Restore | SessionIssue::Notebook))
                ) =>
            {
                self.session_error = None;
            }
            Ok(()) => {}
        }
        cx.notify();
    }

    fn render_session_error(&self, cx: &Context<Self>) -> Option<impl IntoElement + use<>> {
        let (message, issue) = self.session_error.clone()?;
        let buttons = issue.actions().map(|entry| {
            let id = if entry.command == Command::DiscardSession {
                "discard-session"
            } else {
                "recover-session"
            };
            crate::app::feedback::action(id, entry.control, entry.command)
        });
        Some(
            crate::app::feedback::problem("session-error", message, cx)
                .child(h_flex().gap_2().children(buttons)),
        )
    }

    fn snapshot(&mut self, cx: &App) -> (Store, u64, Saved) {
        self.saves += 1;
        (self.store.clone(), self.saves, self.saved(cx))
    }

    fn apply_appearance(&self, window: &mut Window, cx: &mut App) {
        match self.appearance {
            Some(Appearance::Light) => Theme::change(ThemeMode::Light, Some(window), cx),
            Some(Appearance::Dark) => Theme::change(ThemeMode::Dark, Some(window), cx),
            None => Theme::sync_system_appearance(Some(window), cx),
        }
    }

    pub(super) fn set_appearance(
        &mut self,
        appearance: Option<Appearance>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.appearance = appearance;
        self.apply_appearance(window, cx);
        self.save_soon(cx);
    }
}

fn ago(at: u64, now: u64) -> String {
    match now.saturating_sub(at) {
        s if s < 60 => "just now".into(),
        s if s < 3600 => format!("{} min ago", s / 60),
        s if s < 86_400 => format!("{} h ago", s / 3600),
        s => format!("{} d ago", s / 86_400),
    }
}

impl MallardWindow {
    fn render_explore(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let viewport = window.viewport_size().width;
        let beside = self.ask_panel.is_some();
        let work_min = if beside {
            layout::GRID_MIN_WIDTH + layout::INSPECTOR_MIN_WIDTH
        } else {
            layout::WORK_MIN
        };
        let right_min = if beside { ASK_PANEL_MIN } else { px(0.) };
        let sidebar_max = (viewport - work_min - right_min).clamp(px(210.), px(560.));
        let sidebar_width = self
            .layout
            .read(cx)
            .sizes()
            .first()
            .copied()
            .unwrap_or(SIDEBAR_WIDTH)
            .min(sidebar_max);
        let mut content = h_resizable("mallard")
            .with_state(&self.layout)
            .child(
                resizable_panel()
                    .size(SIDEBAR_WIDTH)
                    .fixed()
                    .size_range(px(210.)..sidebar_max)
                    .child(self.render_sidebar(sidebar_width, window, cx)),
            )
            .child(
                resizable_panel().size_range(work_min..Pixels::MAX).child(
                    v_flex()
                        .size_full()
                        .child(self.render_tabs(window, cx))
                        .child(div().flex_1().min_h_0().child(self.active_tab().clone())),
                ),
            );
        if let Some(view) = self.ask_panel {
            let right = self.render_ask_panel(view, cx);
            content = content.child(
                resizable_panel()
                    .size((viewport * 0.32).clamp(ASK_PANEL_MIN, px(440.)))
                    .size_range(ASK_PANEL_MIN..px(720.))
                    .child(right),
            );
        }
        content.into_any_element()
    }
}

impl Render for MallardWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let page = match self.page {
            Page::Home if !self.source_picker.read(cx).has_current() => div()
                .id("home")
                .test_support()
                .track_focus(&self.home.focus_handle(cx))
                .size_full()
                .child(self.source_picker.clone())
                .into_any_element(),
            Page::Home => self.home.clone().into_any_element(),
            Page::Explore => self.render_explore(window, cx),
            Page::Bill => self.render_bill_page(cx),
            Page::Feature(id) => self
                .features
                .iter()
                .find_map(|f| f.page(id))
                .map_or_else(|| div().into_any_element(), AnyView::into_any_element),
        };
        v_flex()
            .key_context(CONTEXT)
            .on_action(cx.listener(Self::execute))
            .on_action(|_: &super::menus::Minimize, window, _| window.minimize_window())
            .on_action(|_: &super::menus::Zoom, window, _| window.zoom_window())
            .on_action(cx.listener(|this, _: &commands::Quit, window, cx| {
                if this.can_close(cx) {
                    window.remove_window();
                }
            }))
            .on_action(cx.listener(Self::open_grid_menu))
            .on_action(cx.listener(Self::dismiss_catalog_search))
            .capture_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "tab" {
                    this.remember_search_origin(window, cx);
                }
            }))
            .size_full()
            .bg(tokens(cx).surface())
            .text_color(tokens(cx).text())
            .child(self.render_title_bar(cx))
            .child(div().flex_1().min_h_0().child(page))
            .children(self.render_session_error(cx))
            .when(self.page == Page::Explore, |el| {
                el.child(self.render_status(cx))
            })
            .children(self.menus.popup())
    }
}
