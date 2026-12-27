use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::Instant,
};

use anyhow::{Context as _, Result, anyhow, ensure};
use mallard_agent_tools::ToolSource;
use mallard_journey::{
    Journey, JourneyDetail, JourneyEvent, Owner, Read, StartedStep, Step, StepFinished, StepOutcome,
};
use mallard_source::{Browse, Catalog, Location, Query, SourceRef};
use serde_json::{Value, json};
use time::OffsetDateTime;
use uuid::Uuid;

const PREVIEW_ROWS: usize = 10;
const PREVIEW_BYTES: usize = 16 * 1024;

pub type Record = Arc<dyn Fn(JourneyEvent) + Send + Sync>;

#[derive(Clone)]
pub struct Local {
    source: SourceRef,
    journeys: Arc<Mutex<HashMap<Uuid, JourneyDetail>>>,
    record: Record,
}

impl Local {
    pub fn new(source: SourceRef, record: Record) -> Self {
        Self {
            source,
            journeys: Arc::default(),
            record,
        }
    }

    pub fn location(&self) -> Location {
        self.source.location()
    }

    pub fn source(&self) -> &SourceRef {
        &self.source
    }

    fn journeys(&self) -> std::sync::MutexGuard<'_, HashMap<Uuid, JourneyDetail>> {
        self.journeys.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn start_journey(&self, question: String, agent: Option<String>) -> Journey {
        let journey = Journey {
            id: Uuid::new_v4(),
            question,
            started_by: Owner::unknown(),
            agent,
            started_at: OffsetDateTime::now_utc(),
            finished_at: None,
            answer: None,
            step_ids: vec![],
        };
        self.journeys().insert(
            journey.id,
            JourneyDetail {
                journey: journey.clone(),
                steps: vec![],
            },
        );
        (self.record)(JourneyEvent::JourneyStarted(journey.clone()));
        journey
    }

    pub fn journey(&self, id: Uuid) -> Option<JourneyDetail> {
        self.journeys().get(&id).cloned()
    }

    pub(crate) fn take_journey(&self, id: Uuid) -> Option<JourneyDetail> {
        self.journeys().remove(&id)
    }

    pub async fn read(&self, journey: Uuid, request: Query) -> Result<Read> {
        let started = {
            let mut journeys = self.journeys();
            let detail = journeys
                .get_mut(&journey)
                .context("This journey isn’t open. Ask the question again.")?;
            let started = StartedStep {
                id: Uuid::new_v4(),
                journey_id: journey,
                step: detail.steps.len() as i32 + 1,
                sql: request.sql.clone(),
                params: request.params.clone(),
                started_at: OffsetDateTime::now_utc(),
            };
            detail.steps.push(Step::from(started.clone()));
            started
        };
        (self.record)(JourneyEvent::StepStarted(started.clone()));
        let (max_rows, max_bytes) = (
            request.max_rows.map_or(usize::MAX, |n| n as usize),
            request.max_bytes.unwrap_or(usize::MAX),
        );
        let clock = Instant::now();
        let read = self.source.query(request).await.and_then(|reply| {
            let preview = reply.json_rows(PREVIEW_ROWS, PREVIEW_BYTES)?.rows;
            let limited = reply.json_rows(max_rows, max_bytes)?;
            let total = reply.rows();
            Ok((limited, preview, total, reply.meta.truncated))
        });
        let ms = clock.elapsed().as_millis() as i64;
        let (outcome, first_rows, result) = match read {
            Ok((limited, preview, total, truncated)) => (
                StepOutcome {
                    row_count: Some(total as i64),
                    ms: Some(ms),
                    cached: Some(false),
                    ..StepOutcome::default()
                },
                Some(preview),
                Ok((limited, truncated)),
            ),
            Err(error) => (
                StepOutcome {
                    ms: Some(ms),
                    error: Some(format!("{error:#}")),
                    ..StepOutcome::default()
                },
                None,
                Err(error),
            ),
        };
        if let Some(step) = self
            .journeys()
            .get_mut(&journey)
            .and_then(|detail| detail.steps.iter_mut().find(|s| s.started.id == started.id))
        {
            step.finished_at = Some(OffsetDateTime::now_utc());
            step.first_rows = first_rows.clone();
            step.outcome = outcome.clone();
        }
        (self.record)(JourneyEvent::StepFinished(StepFinished {
            journey_id: journey,
            id: started.id,
            step: started.step,
            first_rows,
            outcome,
        }));
        let (limited, truncated) = result?;
        Ok(Read {
            snapshot_id: None,
            columns: limited.rows.columns,
            rows: limited.rows.rows,
            cached: false,
            truncated: truncated || limited.cut,
            step_id: Some(started.id),
            step: Some(started.step),
        })
    }

    pub fn record_answer(&self, id: Uuid, answer: String, step_ids: Vec<Uuid>) -> Result<Journey> {
        let journey = {
            let mut journeys = self.journeys();
            let detail = journeys
                .get_mut(&id)
                .context("This journey isn’t open. Ask the question again.")?;
            for step in &step_ids {
                let cited = detail.steps.iter().find(|s| s.started.id == *step);
                ensure!(
                    cited.is_some_and(|s| s.finished_at.is_some() && s.outcome.error.is_none()),
                    "Step {step} isn’t a successful read in this journey. Cite only step IDs your reads returned."
                );
            }
            detail.journey.answer = Some(answer);
            detail.journey.step_ids = step_ids;
            detail.journey.finished_at = Some(OffsetDateTime::now_utc());
            detail.journey.clone()
        };
        (self.record)(JourneyEvent::AnswerRecorded(journey.clone()));
        Ok(journey)
    }

    async fn tables(&self) -> Result<Value> {
        let tables = match self.source.catalog().await? {
            Catalog::Tables { tables, .. } => tables,
            Catalog::Browse(_) => vec![],
        };
        let tables: Vec<Value> = tables
            .into_iter()
            .map(|t| {
                let columns: Vec<Value> = t
                    .columns
                    .iter()
                    .map(|(name, ty)| json!({"name": name, "type": ty}))
                    .collect();
                json!({"schema": t.schema, "name": t.name, "rowCount": t.rows, "columns": columns})
            })
            .collect();
        Ok(json!({ "tables": tables }))
    }
}

impl ToolSource for Local {
    async fn start_journey(&self, question: String, agent: Option<String>) -> Result<Journey> {
        Ok(Local::start_journey(self, question, agent))
    }

    async fn query(&self, journey: Uuid, query: Query) -> Result<Read> {
        self.read(journey, query).await
    }

    async fn answer(&self, id: Uuid, answer: String, step_ids: Vec<Uuid>) -> Result<Journey> {
        self.record_answer(id, answer, step_ids)
    }

    async fn context(&self, path: Option<String>, page_token: Option<String>) -> Result<Value> {
        match self.source.browser() {
            Some(browser) => browse(browser, path, page_token).await,
            None => self.tables().await,
        }
    }

    fn browses(&self) -> bool {
        self.source.browser().is_some()
    }
}

impl crate::place::Place for Local {
    fn guide(&self) -> String {
        self.source.guide()
    }

    async fn journey(&self, id: Uuid) -> Result<JourneyDetail> {
        Local::journey(self, id).context("This journey isn’t open. Ask the question again.")
    }
}

async fn browse(
    browser: &dyn Browse,
    path: Option<String>,
    page_token: Option<String>,
) -> Result<Value> {
    let Some(path) = path.filter(|p| !p.trim().is_empty() && p.trim() != "/") else {
        return Ok(json!({"children":browser.roots()}));
    };
    let entry = browser
        .resource(&path)
        .await
        .map_err(|e| anyhow!("Couldn’t find {path}. {e:#}"))?;
    if entry.is_table() {
        return Ok(json!({
            "path":entry.path, "kind":entry.kind, "table":entry.table(),
            "columns":browser.columns(&entry).await?,
        }));
    }
    let page = browser.children(&entry, page_token.as_deref()).await?;
    Ok(json!({
        "path":entry.path,"kind":entry.kind,"children":page.items,"nextPageToken":page.next_page_token
    }))
}
