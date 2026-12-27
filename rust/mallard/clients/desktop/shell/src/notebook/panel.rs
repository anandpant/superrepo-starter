use std::{cell::Cell, collections::HashMap, rc::Rc, sync::Arc};

use gpui_kit::*;
use mallard_journey::{Journey, JourneyDetail, JourneyEvent, StartedStep, Step, StepOutcome};
use mallard_source::Location;
use uuid::Uuid;

use super::{
    journal::Journal,
    journeys::{JourneyFeed, Selection, ShownStep, Update},
    query_graph::{Graph, TableKey},
};
use crate::{app::key_list::KeyList, workbench::catalog::Catalog};

#[derive(Clone, PartialEq)]
pub(crate) enum Hovered {
    Step(Uuid),
    Table(TableKey),
}

pub(crate) enum StepChange {
    Listed(Uuid, Vec<(StartedStep, StepOutcome)>),
    Started(StartedStep),
    Finished {
        journey: Uuid,
        step: Uuid,
        outcome: StepOutcome,
    },
}

pub(crate) enum NotebookEvent {
    Saved(Option<String>),
    Steps(StepChange),
    Unlisted(Uuid),
    OpenStep(Uuid),
    JourneyMenu {
        ix: usize,
        at: Point<Pixels>,
    },
    StepMenu {
        step: Uuid,
        focus: FocusHandle,
        at: Point<Pixels>,
    },
}

impl EventEmitter<NotebookEvent> for Notebook {}

pub struct Notebook {
    pub(crate) rows: Vec<Journey>,
    pub(crate) open: bool,
    selected: Option<Uuid>,
    remote: Option<Remote>,
    journal: Journal,
    saves: async_channel::Sender<()>,
    pub(super) steps: Option<Vec<ShownStep>>,
    pub(super) detail_error: Option<String>,
    pub(super) loaded: bool,
    pub(super) connection_error: Option<String>,
    pub(super) focus_step: Option<Uuid>,
    pub(super) scroll: ScrollHandle,
    pub(crate) keys: KeyList,
    pub(super) anchor: Rc<Cell<Point<Pixels>>>,
    pub(super) hovered: Option<Hovered>,
    catalogs: HashMap<Location, Arc<Catalog>>,
}

struct Remote {
    location: Location,
    selection: Selection,
    _updates: Task<()>,
}

impl Notebook {
    pub(crate) fn new(
        journal: Journal,
        anchor: Rc<Cell<Point<Pixels>>>,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut rows: Vec<Journey> = journal.journeys().cloned().collect();
        rows.sort_unstable_by_key(|j| std::cmp::Reverse((j.started_at, j.id)));
        let (saves, requests) = async_channel::bounded(1);
        cx.spawn(async move |view, cx| {
            let mut failed = false;
            while let Ok(()) = requests.recv().await {
                let Ok(Some(save)) = view.read_with(cx, |view, _| view.journal.snapshot()) else {
                    continue;
                };
                let result = cx.background_spawn(async move { save.write() }).await;
                if !failed && result.is_ok() {
                    continue;
                }
                failed = result.is_err();
                if view
                    .update(cx, |_, cx| {
                        cx.emit(NotebookEvent::Saved(
                            result.err().map(|e| crate::plain_errors::file_cause(&e)),
                        ));
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        Self {
            rows,
            open: false,
            selected: None,
            remote: None,
            journal,
            saves,
            steps: None,
            detail_error: None,
            loaded: true,
            connection_error: None,
            focus_step: None,
            scroll: ScrollHandle::default(),
            keys: KeyList::new(cx),
            anchor,
            hovered: None,
            catalogs: HashMap::new(),
        }
    }

    fn subscribe(feed: JourneyFeed, cx: &mut Context<Self>) -> Remote {
        let JourneyFeed {
            location,
            selection,
            updates: rx,
        } = feed;
        let updates = cx.spawn(async move |view, cx| {
            while let Ok(update) = rx.recv().await {
                if view
                    .update(cx, |notebook, cx| notebook.apply(update, cx))
                    .is_err()
                {
                    break;
                }
            }
        });
        Remote {
            location,
            selection,
            _updates: updates,
        }
    }

    pub fn remote_location(&self) -> Option<&Location> {
        self.remote.as_ref().map(|r| &r.location)
    }

    pub fn set_feed(&mut self, feed: Option<JourneyFeed>, cx: &mut Context<Self>) {
        if feed.as_ref().map(|f| &f.location) == self.remote_location() && feed.is_some() {
            return;
        }
        self.loaded = feed.is_none();
        self.remote = feed.map(|feed| Self::subscribe(feed, cx));
        self.rows.retain(|j| self.journal.source(j.id).is_some());
        self.connection_error = None;
        if self
            .selected()
            .is_some_and(|id| self.journal.source(id).is_none())
        {
            self.select(None, cx);
        }
        cx.notify();
    }

    pub(crate) fn know_catalog(
        &mut self,
        location: Location,
        catalog: Arc<Catalog>,
        cx: &mut Context<Self>,
    ) {
        self.catalogs.insert(location, catalog);
        cx.notify();
    }

    pub(super) fn catalog(&self, journey: Uuid) -> Option<&Catalog> {
        let location = self.source_of(journey)?;
        self.catalogs.get(location).map(Arc::as_ref)
    }

    pub(super) fn graph(&self, journey: &Journey) -> Option<Graph> {
        let steps = self.steps.as_deref()?;
        let succeeded = |s: &&ShownStep| s.outcome.error.is_none() && s.outcome.row_count.is_some();
        let mut chosen: Vec<&ShownStep> = steps
            .iter()
            .filter(|s| journey.step_ids.contains(&s.started.id))
            .filter(succeeded)
            .collect();
        if chosen.is_empty() {
            chosen = steps.iter().filter(succeeded).collect();
        }
        Graph::of(chosen.into_iter().map(|s| &s.reads))
    }

    pub(super) fn hover(&mut self, target: Hovered, on: bool, cx: &mut Context<Self>) {
        if on {
            self.hovered = Some(target);
        } else if self.hovered.as_ref() == Some(&target) {
            self.hovered = None;
        } else {
            return;
        }
        cx.notify();
    }

    pub(crate) fn selected(&self) -> Option<Uuid> {
        self.selected
    }

    pub(crate) fn select(&mut self, id: Option<Uuid>, cx: &App) {
        if id.is_none() {
            self.open = false;
        }
        if self.selected() != id {
            self.focus_step = None;
            self.hovered = None;
        }
        if self.selected() != id || self.detail_error.is_some() {
            self.selected = id;
            self.detail_error = None;
            let local = id.and_then(|id| self.journal.detail(id));
            if let Some(remote) = &self.remote {
                remote
                    .selection
                    .send_replace(if local.is_some() { None } else { id });
            }
            self.steps = local.map(|detail| self.show_steps(detail.journey.id, detail.steps, cx));
        }
    }

    fn show_steps(&self, journey: Uuid, steps: Vec<Step>, cx: &App) -> Vec<ShownStep> {
        let source = self.source_of(journey);
        steps
            .into_iter()
            .map(|step| ShownStep::new(step, source, cx))
            .collect()
    }

    pub(crate) fn record_local(
        &mut self,
        source: &Location,
        event: &JourneyEvent,
        cx: &mut Context<Self>,
    ) {
        self.journal.apply(source, event);
        _ = self.saves.try_send(());
        if let Some(update) = Update::from_event(event.clone()) {
            self.apply(update, cx);
        }
    }

    pub(crate) fn flush(&self) -> std::io::Result<()> {
        self.journal.flush()
    }

    pub(crate) fn shown_steps(&self) -> Option<&[ShownStep]> {
        self.steps.as_deref()
    }

    pub(crate) fn detail_error(&self) -> Option<&str> {
        self.detail_error.as_deref()
    }

    pub(crate) fn source_of(&self, journey: Uuid) -> Option<&Location> {
        self.local_source(journey)
            .or_else(|| self.remote_location())
    }

    pub(crate) fn is_loaded(&self) -> bool {
        self.loaded
    }

    pub(crate) fn local_source(&self, journey: Uuid) -> Option<&Location> {
        self.journal.source(journey)
    }

    pub(crate) fn journey(&self, id: Uuid) -> Option<&Journey> {
        self.rows.iter().find(|j| j.id == id)
    }

    pub(crate) fn step(&self, id: Uuid) -> Option<&ShownStep> {
        self.steps.as_ref()?.iter().find(|s| s.started.id == id)
    }

    pub(crate) fn copy_step_sql(&self, id: Uuid, cx: &mut App) {
        if let Some(step) = self.step(id) {
            cx.write_to_clipboard(ClipboardItem::new_string(step.started.sql.clone()));
        }
    }

    pub(crate) fn copy_answer(&self, id: Uuid, cx: &mut App) {
        if let Some(answer) = self.journey(id).and_then(|journey| journey.answer.clone()) {
            cx.write_to_clipboard(ClipboardItem::new_string(answer));
        }
    }

    pub(crate) fn entry(&self) -> Option<Uuid> {
        self.rows.get(self.keys.cursor).map(|j| j.id)
    }

    pub(crate) fn focus(&self, window: &mut Window, cx: &mut App) {
        self.keys.focus.focus(window, cx);
    }

    fn reveal_step(&self) {
        let (Some(journey), Some(steps), Some(focus)) = (
            self.selected().and_then(|id| self.journey(id)),
            &self.steps,
            self.focus_step,
        ) else {
            return;
        };
        if let Some(ix) = steps.iter().position(|s| s.started.id == focus) {
            let before = usize::from(self.connection_error.is_some())
                + 2
                + usize::from(journey.answer.is_some())
                + usize::from(self.graph(journey).is_some());
            self.scroll.scroll_to_top_of_item(before + ix);
        }
    }

    pub(crate) fn focus_on_step(&mut self, step: Uuid) {
        self.focus_step = Some(step);
        self.reveal_step();
    }

    fn put(&mut self, row: Journey) {
        if let Some(previous) = self.rows.iter_mut().find(|j| j.id == row.id) {
            if previous.answer.is_none() || row.answer.is_some() {
                *previous = row;
            }
        } else {
            let at = self
                .rows
                .partition_point(|j| (j.started_at, j.id) > (row.started_at, row.id));
            self.rows.insert(at, row);
        }
    }

    pub(crate) fn follow(&mut self, journey: Journey, cx: &mut Context<Self>) {
        self.select(Some(journey.id), cx);
        self.open = true;
        self.put(journey);
        cx.notify();
    }

    pub(crate) fn open_journey(
        &mut self,
        id: Uuid,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(ix) = self.rows.iter().position(|j| j.id == id) else {
            return false;
        };
        self.keys.cursor = ix;
        self.select(Some(id), cx);
        self.open = true;
        self.focus(window, cx);
        cx.notify();
        true
    }

    pub(crate) fn close_journey(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open = false;
        self.focus(window, cx);
        cx.notify();
    }

    pub(crate) fn retry(&mut self, id: Uuid, cx: &mut Context<Self>) {
        self.select(Some(id), cx);
        cx.notify();
    }

    pub(crate) fn detail(&mut self, detail: JourneyDetail, cx: &mut Context<Self>) {
        self.apply(Update::Detail(detail), cx);
    }

    fn apply(&mut self, update: Update, cx: &mut Context<Self>) {
        if let Some(change) = StepChange::of(&update) {
            cx.emit(NotebookEvent::Steps(change));
        }
        let cursor = self.entry();
        match update {
            Update::List(mut rows) => {
                rows.extend(self.journal.journeys().cloned());
                rows.sort_unstable_by_key(|j| std::cmp::Reverse((j.started_at, j.id)));
                self.rows = rows;
                self.loaded = true;
                self.connection_error = None;
                if let Some(id) = self.selected().filter(|id| self.journey(*id).is_none()) {
                    cx.emit(NotebookEvent::Unlisted(id));
                }
            }
            Update::Journey(journey) => self.put(journey),
            Update::Detail(JourneyDetail { journey, steps })
                if Some(journey.id) == self.selected() =>
            {
                self.steps = Some(self.show_steps(journey.id, steps, cx));
                self.put(journey);
                self.detail_error = None;
                self.reveal_step();
            }
            Update::Started(step) if Some(step.journey_id) == self.selected() => {
                let source = self.source_of(step.journey_id).cloned();
                if let Some(steps) = &mut self.steps
                    && let Err(ix) = steps.binary_search_by_key(&step.step, |s| s.started.step)
                {
                    steps.insert(ix, ShownStep::new(Step::from(step), source.as_ref(), cx));
                }
            }
            Update::Finished(finish) if Some(finish.journey_id) == self.selected() => {
                if let Some(shown) = self
                    .steps
                    .iter_mut()
                    .flatten()
                    .find(|s| s.started.id == finish.id)
                {
                    shown.step.first_rows = finish.first_rows;
                    shown.step.outcome = finish.outcome;
                }
            }
            Update::Disconnected(error) => self.connection_error = Some(error),
            Update::DetailError(id, error) if Some(id) == self.selected() => {
                self.detail_error = Some(error)
            }
            _ => return,
        }
        if let Some(ix) = cursor.and_then(|id| self.rows.iter().position(|j| j.id == id)) {
            self.keys.cursor = ix;
        }
        cx.notify();
    }
}

impl StepChange {
    fn of(update: &Update) -> Option<Self> {
        Some(match update {
            Update::Detail(detail) => Self::Listed(
                detail.journey.id,
                detail
                    .steps
                    .iter()
                    .map(|s| (s.started.clone(), s.outcome.clone()))
                    .collect(),
            ),
            Update::Started(step) => Self::Started(step.clone()),
            Update::Finished(finish) => Self::Finished {
                journey: finish.journey_id,
                step: finish.id,
                outcome: finish.outcome.clone(),
            },
            _ => return None,
        })
    }
}
