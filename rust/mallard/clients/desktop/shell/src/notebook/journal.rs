use std::{
    fs, io,
    path::PathBuf,
    sync::{Arc, Mutex},
};

use crate::plain_errors::{file_cause, short_path};
use mallard_journey::{Journey, JourneyDetail, JourneyEvent, Step};
use mallard_source::Location;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use uuid::Uuid;

const JOURNEYS: usize = 200;

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct Entry {
    source: Location,
    journey: Journey,
    steps: Vec<Step>,
}

pub struct Journal {
    entries: Vec<Arc<Entry>>,
    file: Option<Arc<JournalFile>>,
    revision: u64,
    pub(crate) warning: Option<String>,
}

struct JournalFile {
    path: PathBuf,
    written: Mutex<u64>,
}

pub(super) struct Save {
    file: Arc<JournalFile>,
    entries: Vec<Arc<Entry>>,
    revision: u64,
}

impl Save {
    pub(super) fn write(self) -> io::Result<()> {
        let mut written = self.file.written.lock().unwrap_or_else(|e| e.into_inner());
        if self.revision <= *written {
            return Ok(());
        }
        crate::profile::write_json(&self.file.path, |writer| {
            serde_json::to_writer(writer, &self.entries)
        })?;
        *written = self.revision;
        Ok(())
    }
}

impl Journal {
    pub fn open(path: Option<PathBuf>) -> Self {
        let mut journal = Self {
            entries: Vec::new(),
            file: None,
            revision: 0,
            warning: None,
        };
        let Some(path) = path else { return journal };
        match fs::read(&path) {
            Ok(bytes) => match serde_json::from_slice(&bytes) {
                Ok(entries) => journal.entries = entries,
                Err(_) => {
                    let aside = path.with_extension("json.unreadable");
                    if fs::hard_link(&path, &aside)
                        .and_then(|()| fs::remove_file(&path))
                        .is_err()
                    {
                        journal.warning = Some(format!(
                            "Couldn’t back up the unreadable notebook at {}. Move it to a safe place and reopen Mallard. Notebook saving is paused.",
                            short_path(&path)
                        ));
                        return journal;
                    }
                    journal.warning = Some(format!(
                        "Couldn’t read the local notebook. The original is at {} for recovery.",
                        short_path(&aside)
                    ));
                }
            },
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => {
                journal.warning = Some(format!(
                    "Couldn’t open the local notebook. {} Check file permissions and reopen Mallard. Notebook saving is paused.",
                    file_cause(&e)
                ));
                return journal;
            }
        }
        journal.file = Some(Arc::new(JournalFile {
            path,
            written: Mutex::new(0),
        }));
        journal
    }

    pub fn journeys(&self) -> impl Iterator<Item = &Journey> {
        self.entries.iter().map(|entry| &entry.journey)
    }

    fn entry(&self, id: Uuid) -> Option<&Entry> {
        self.entries
            .iter()
            .find(|entry| entry.journey.id == id)
            .map(Arc::as_ref)
    }

    pub fn detail(&self, id: Uuid) -> Option<JourneyDetail> {
        self.entry(id).map(|entry| JourneyDetail {
            journey: entry.journey.clone(),
            steps: entry.steps.clone(),
        })
    }

    pub fn source(&self, id: Uuid) -> Option<&Location> {
        self.entry(id).map(|entry| &entry.source)
    }

    pub fn apply(&mut self, source: &Location, event: &JourneyEvent) {
        match event {
            JourneyEvent::JourneyStarted(journey) => {
                self.entries.push(Arc::new(Entry {
                    source: source.clone(),
                    journey: journey.clone(),
                    steps: vec![],
                }));
                if self.entries.len() > JOURNEYS {
                    self.entries.remove(0);
                }
            }
            JourneyEvent::StepStarted(started) => {
                let Some(entry) = self.entry_mut(started.journey_id) else {
                    return;
                };
                entry.steps.push(Step::from(started.clone()));
            }
            JourneyEvent::StepFinished(finished) => {
                let Some(step) = self
                    .entry_mut(finished.journey_id)
                    .and_then(|entry| entry.steps.iter_mut().find(|s| s.started.id == finished.id))
                else {
                    return;
                };
                step.finished_at = Some(OffsetDateTime::now_utc());
                step.first_rows = finished.first_rows.clone();
                step.outcome = finished.outcome.clone();
            }
            JourneyEvent::AnswerRecorded(journey) => {
                let Some(entry) = self.entry_mut(journey.id) else {
                    return;
                };
                entry.journey = journey.clone();
            }
            JourneyEvent::Resync => return,
        }
        self.revision += 1;
    }

    fn entry_mut(&mut self, id: Uuid) -> Option<&mut Entry> {
        self.entries
            .iter_mut()
            .find(|entry| entry.journey.id == id)
            .map(Arc::make_mut)
    }

    pub(super) fn snapshot(&self) -> Option<Save> {
        if self.revision == 0 {
            return None;
        }
        Some(Save {
            file: self.file.clone()?,
            entries: self.entries.clone(),
            revision: self.revision,
        })
    }

    pub fn flush(&self) -> io::Result<()> {
        self.snapshot().map_or(Ok(()), Save::write)
    }
}

impl Drop for Journal {
    fn drop(&mut self) {
        if let Err(e) = self.flush() {
            eprintln!("Mallard couldn’t save the local notebook. {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mallard_journey::{Owner, ResultRows, StartedStep, StepFinished, StepOutcome};

    fn question() -> Journey {
        Journey {
            id: Uuid::new_v4(),
            question: "How many rows?".into(),
            started_by: Owner::unknown(),
            agent: None,
            started_at: OffsetDateTime::now_utc(),
            finished_at: None,
            answer: None,
            step_ids: vec![],
        }
    }

    #[test]
    fn closing_immediately_keeps_the_answer_query_and_preview() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("journal.json");
        let source = Location::new("foundry", "https://stack.example");
        let mut journal = Journal::open(Some(path.clone()));
        let mut answer = question();
        let journey_id = answer.id;
        let id = Uuid::new_v4();
        journal.apply(&source, &JourneyEvent::JourneyStarted(answer.clone()));
        journal.apply(
            &source,
            &JourneyEvent::StepStarted(StartedStep {
                id,
                journey_id,
                step: 1,
                sql: "SELECT 42".into(),
                params: vec![],
                started_at: answer.started_at,
            }),
        );
        journal.apply(
            &source,
            &JourneyEvent::StepFinished(StepFinished {
                id,
                journey_id,
                step: 1,
                first_rows: Some(ResultRows {
                    columns: vec![],
                    rows: vec![vec![serde_json::value::to_raw_value(&42).unwrap()]],
                }),
                outcome: StepOutcome {
                    row_count: Some(1),
                    ..Default::default()
                },
            }),
        );
        answer.answer = Some("42".into());
        answer.finished_at = Some(OffsetDateTime::now_utc());
        answer.step_ids = vec![id];
        journal.apply(&source, &JourneyEvent::AnswerRecorded(answer));
        drop(journal);

        let reopened = Journal::open(Some(path));
        let detail = reopened.detail(journey_id).expect("missing question");
        assert_eq!(reopened.source(journey_id), Some(&source));
        assert_eq!(detail.journey.answer.as_deref(), Some("42"));
        assert_eq!(detail.journey.step_ids, [id]);
        let step = &detail.steps[0];
        assert_eq!(step.started.sql, "SELECT 42");
        assert_eq!(step.first_rows.as_ref().unwrap().rows[0][0].get(), "42");
    }

    #[test]
    fn a_second_unreadable_notebook_preserves_both_files() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("journal.json");
        let recovery = path.with_extension("json.unreadable");
        fs::write(&path, b"partial notebook").unwrap();
        fs::write(&recovery, b"earlier notebook").unwrap();
        let mut journal = Journal::open(Some(path.clone()));
        assert!(journal.warning.is_some());
        let source = Location::new("foundry", "https://stack.example");
        journal.apply(&source, &JourneyEvent::JourneyStarted(question()));
        drop(journal);
        assert_eq!(fs::read(&recovery).unwrap(), b"earlier notebook");
        assert_eq!(fs::read(&path).unwrap(), b"partial notebook");
    }

    #[test]
    fn retrying_after_a_write_failure_supersedes_an_older_save() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("journal.json");
        let source = Location::new("foundry", "https://stack.example");
        let mut journal = Journal::open(Some(path.clone()));
        let mut answer = question();
        journal.apply(&source, &JourneyEvent::JourneyStarted(answer.clone()));
        let old = journal.snapshot().unwrap();
        answer.answer = Some("42".into());
        journal.apply(&source, &JourneyEvent::AnswerRecorded(answer));
        fs::create_dir(&path).unwrap();
        assert!(journal.flush().is_err());
        fs::remove_dir(&path).unwrap();
        journal.flush().unwrap();
        old.write().unwrap();
        let restored = Journal::open(Some(path));
        let saved = restored.journeys().next().unwrap();
        assert_eq!(saved.answer.as_deref(), Some("42"));
    }
}
