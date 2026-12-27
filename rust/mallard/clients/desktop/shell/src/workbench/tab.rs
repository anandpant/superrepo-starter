mod diagnostics;
mod export;
mod grid;
mod inspect;
mod params;
mod run;
mod summary;
mod view;

pub use crate::composition::Export;
pub use export::ExportNote;
pub use inspect::Inspected;
pub use run::{MAX_ROWS, RunState, Tone, count_rows, grouped, read, seconds};
pub use summary::ResultView;

use crate::{
    app::Command,
    app::feedback::Problem,
    notebook::replay::{ReadAt, Replay},
};
use gpui_kit::component::menu::DropdownMenu as _;
use std::{
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    TestSupportExt as _,
    base::InteractiveElementExt as _,
    component::{
        Disableable as _, IconName, Sizable as _,
        button::Button,
        h_flex,
        highlighter::{Diagnostic, DiagnosticSeverity},
        input::{Editor, EditorState, Input, InputEvent, InputState, Rope, RopeExt as _},
        resizable::{ResizableState, h_resizable, resizable_panel, v_resizable},
        scroll::{ScrollableElement as _, ScrollableMask},
        tab::{Tab, TabBar},
        table::{DataTable, TableEvent, TableState},
        v_flex,
    },
    *,
};
use mallard_source::{Location, Query, Refused, Reply, SourceRef};

use crate::{
    app::saved::{self, Ran, RanOutcome},
    app::theme::{Controls as _, Tabs as _, tokens},
    composition::{SqlCheck, StoredResult, composition},
    workbench::check::{Outcome, Span},
    workbench::completion::{SqlCompletion, Words},
    workbench::results::{ResultGrid, ResultSet},
};

pub type Stored = Arc<dyn StoredResult>;

#[derive(Clone)]
pub struct Checker {
    pub sql: Arc<dyn SqlCheck>,
    pub words: Rc<Words>,
}

pub enum TabEvent {
    Edited,
    Ran(Ran),
}

impl EventEmitter<TabEvent> for QueryTab {}

struct SqlEditor(Entity<EditorState>);

impl Render for SqlEditor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        Editor::new(&self.0)
            .bordered(false)
            .h_full()
            .font_family(tokens(cx).mono_font())
            .text_size(tokens(cx).mono_size())
    }
}

pub(crate) struct QueryFile {
    pub path: PathBuf,
    pub contents: Option<Rope>,
}

pub struct QueryTab {
    pub title: SharedString,
    pub(crate) file: Option<QueryFile>,
    pub(crate) dirty: bool,
    pub editor: Entity<EditorState>,
    editor_view: Entity<SqlEditor>,
    pub(crate) layout: Entity<ResizableState>,
    pub(crate) inspector_layout: Entity<ResizableState>,
    pub table: Entity<TableState<ResultGrid>>,
    pub run_state: RunState,
    pub check: Option<Outcome>,
    pub params: Vec<Entity<InputState>>,
    pub param_count: usize,
    param_scroll: ScrollHandle,
    pub view: ResultView,
    pub summary: Entity<TableState<ResultGrid>>,
    pub inspected: Option<Inspected>,
    pub(crate) inspector: Entity<EditorState>,
    pub export_note: Option<Result<ExportNote, Problem>>,
    export_dir: Option<PathBuf>,
    checker: Option<Arc<dyn SqlCheck>>,
    location: Location,
    source: Option<SourceRef>,
    check_task: Task<()>,
    run_task: Task<()>,
    clock_task: Task<()>,
    summary_task: Task<()>,
    export_task: Task<()>,
    _subscriptions: Vec<Subscription>,
}

impl QueryTab {
    pub fn new(
        title: SharedString,
        sql: &str,
        location: Location,
        source: Option<SourceRef>,
        checker: Option<Checker>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let editor = cx.new(|cx| {
            EditorState::new(window, cx)
                .language("sql")
                .line_number(true)
                .soft_wrap(false)
                .default_value(sql.to_owned())
        });
        let grid = |window: &mut Window, cx: &mut Context<Self>| {
            cx.new(|cx| {
                TableState::new(ResultGrid::default(), window, cx)
                    .col_movable(false)
                    .cell_selectable(true)
            })
        };
        let (table, summary) = (grid(window, cx), grid(window, cx));
        let inspector = cx.new(|cx| {
            let mut state = EditorState::new(window, cx)
                .language("text")
                .line_number(false)
                .soft_wrap(true);
            state.set_readonly(true, cx);
            state
        });
        let subscriptions = vec![
            cx.subscribe(&editor, |this, _, event, cx| {
                if let InputEvent::Change = event {
                    this.update_dirty(cx);
                    this.schedule_check(Duration::from_millis(300), cx);
                    cx.emit(TabEvent::Edited);
                }
            }),
            cx.observe(&table, Self::on_grid_changed),
            cx.observe(&summary, Self::on_grid_changed),
            cx.subscribe_in(&table, window, Self::on_table_event),
            cx.subscribe_in(&summary, window, Self::on_table_event),
        ];
        let mut this = Self {
            title,
            file: None,
            dirty: false,
            editor_view: cx.new(|_| SqlEditor(editor.clone())),
            editor,
            layout: cx.new(|_| ResizableState::default()),
            inspector_layout: cx.new(|_| ResizableState::default()),
            table,
            run_state: RunState::Idle,
            check: None,
            params: vec![],
            param_count: 0,
            param_scroll: ScrollHandle::default(),
            view: ResultView::Rows,
            summary,
            inspected: None,
            inspector,
            export_note: None,
            export_dir: dirs::download_dir()
                .or_else(|| dirs::home_dir().map(|home| home.join("Downloads"))),
            checker: None,
            location,
            source,
            check_task: Task::ready(()),
            run_task: Task::ready(()),
            clock_task: Task::ready(()),
            summary_task: Task::ready(()),
            export_task: Task::ready(()),
            _subscriptions: subscriptions,
        };
        if let Some(checker) = checker {
            this.set_checker(checker, cx);
        }
        this
    }

    pub(crate) fn attach_file(
        &mut self,
        path: PathBuf,
        contents: Option<Rope>,
        cx: &mut Context<Self>,
    ) {
        self.title = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned()
            .into();
        self.file = Some(QueryFile { path, contents });
        self.update_dirty(cx);
        cx.notify();
    }

    fn update_dirty(&mut self, cx: &mut Context<Self>) {
        let dirty = self
            .file
            .as_ref()
            .is_some_and(|file| file.contents.as_ref() != Some(self.editor.read(cx).text()));
        if self.dirty != dirty {
            self.dirty = dirty;
            cx.notify();
        }
    }

    pub fn source(&self) -> Option<&SourceRef> {
        self.source.as_ref()
    }

    pub fn location(&self) -> &Location {
        &self.location
    }

    pub(crate) fn set_source(
        &mut self,
        location: Location,
        source: Option<SourceRef>,
        checker: Option<Checker>,
        cx: &mut Context<Self>,
    ) {
        if self.location != location {
            self.clear_result(cx);
        } else if matches!(&self.run_state, RunState::Failed(problem) if problem.command == Command::UpdateToken)
        {
            self.run_state = RunState::Idle;
            cx.notify();
        }
        self.location = location;
        self.source = source;
        match checker {
            Some(checker) => self.set_checker(checker, cx),
            None => self.clear_checker(cx),
        }
    }

    pub fn sql(&self, cx: &App) -> String {
        self.editor.read(cx).value().to_string()
    }

    pub fn insert(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.editor.update(cx, |editor, cx| {
            editor.insert(text.to_owned(), window, cx);
            editor.focus(window, cx);
        });
    }
}
