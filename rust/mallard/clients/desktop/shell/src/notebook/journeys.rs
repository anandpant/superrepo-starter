use std::ops::Deref;

use gpui_kit::gpui::{App, SharedString};
use mallard_journey::{
    Journey, JourneyDetail, JourneyEvent, StartedStep, Step, StepFinished, StepOutcome,
};
use mallard_source::Location;
use time::{UtcOffset, macros::format_description};
use tokio::sync::watch;
use uuid::Uuid;

use super::query_graph::Reads;
use crate::{composition::composition, workbench::sql_display::pretty};

pub(crate) fn author(journey: &Journey) -> String {
    let who = journey.started_by.name();
    match (journey.agent.as_deref(), who) {
        (Some(agent), Some(who)) if agent != who => format!("{agent} · {who}"),
        (_, Some(who)) | (Some(who), None) => who.to_owned(),
        (None, None) => String::new(),
    }
}

pub(crate) fn when(journey: &Journey) -> String {
    journey
        .started_at
        .to_offset(UtcOffset::UTC)
        .format(format_description!(
            "[month repr:short] [day padding:none], [year] · [hour]:[minute] UTC"
        ))
        .expect("date and time are present")
}

pub(crate) fn summary(outcome: &StepOutcome) -> String {
    match (&outcome.error, outcome.row_count) {
        (Some(_), _) => "Failed".into(),
        (_, Some(n)) => {
            let rows = crate::workbench::tab::count_rows(n as usize);
            match outcome.ms {
                Some(ms) => format!("{rows} · {ms} ms"),
                None => rows,
            }
        }
        _ => "Running…".into(),
    }
}

pub(crate) struct ShownStep {
    pub step: Step,
    pub shown_sql: SharedString,
    pub reads: Reads,
    cache_hint: Option<SharedString>,
}

impl ShownStep {
    pub(crate) fn cache_hint(&self) -> Option<SharedString> {
        self.outcome.row_count?;
        self.cache_hint.clone()
    }

    pub(crate) fn new(step: Step, source: Option<&Location>, cx: &App) -> Self {
        let app = composition(cx);
        Self {
            shown_sql: pretty(&step.started.sql).into(),
            cache_hint: source
                .and_then(|s| app.cache_hint(s, &step.started.sql))
                .map(Into::into),
            reads: app
                .sql
                .as_ref()
                .map(|sql| sql.reads(&step.started.sql))
                .unwrap_or_default(),
            step,
        }
    }
}

impl Deref for ShownStep {
    type Target = Step;

    fn deref(&self) -> &Step {
        &self.step
    }
}

pub enum Update {
    List(Vec<Journey>),
    Detail(JourneyDetail),
    Journey(Journey),
    Started(StartedStep),
    Finished(StepFinished),
    Disconnected(String),
    DetailError(Uuid, String),
}

impl Update {
    pub fn from_event(event: JourneyEvent) -> Option<Self> {
        match event {
            JourneyEvent::JourneyStarted(journey) | JourneyEvent::AnswerRecorded(journey) => {
                Some(Self::Journey(journey))
            }
            JourneyEvent::StepStarted(step) => Some(Self::Started(step)),
            JourneyEvent::StepFinished(step) => Some(Self::Finished(step)),
            JourneyEvent::Resync => None,
        }
    }
}

pub type Selection = watch::Sender<Option<Uuid>>;

pub struct JourneyFeed {
    pub location: Location,
    pub selection: Selection,
    pub updates: async_channel::Receiver<Update>,
}
