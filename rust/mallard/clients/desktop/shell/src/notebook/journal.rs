use std::{
    fs,
    path::PathBuf,
    sync::{Arc, Mutex},
};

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
    path: Option<PathBuf>,
    entries: Vec<Entry>,
    saves: u64,
    written: Arc<Mutex<u64>>,
}

impl Journal {
    pub fn open(path: Option<PathBuf>) -> Self {
        let entries = path
            .as_ref()
            .and_then(|path| {
                let bytes = fs::read(path).ok()?;
                let entries = serde_json::from_slice(&bytes).ok();
                if entries.is_none() {
                    _ = fs::rename(path, path.with_extension("json.unreadable"));
                }
                entries
            })
            .unwrap_or_default();
        Self {
            path,
            entries,
            saves: 0,
            written: Arc::default(),
        }
    }

    pub fn journeys(&self) -> impl Iterator<Item = &Journey> {
        self.entries.iter().map(|entry| &entry.journey)
    }

    fn entry(&self, id: Uuid) -> Option<&Entry> {
        self.entries.iter().find(|entry| entry.journey.id == id)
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
                self.entries.push(Entry {
                    source: source.clone(),
                    journey: journey.clone(),
                    steps: vec![],
                });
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
        self.save();
    }

    fn entry_mut(&mut self, id: Uuid) -> Option<&mut Entry> {
        self.entries.iter_mut().find(|entry| entry.journey.id == id)
    }

    fn save(&mut self) {
        let Some(path) = self.path.clone() else {
            return;
        };
        self.saves += 1;
        let (seq, written) = (self.saves, self.written.clone());
        let Ok(bytes) = serde_json::to_vec(&self.entries) else {
            return;
        };
        std::thread::spawn(move || {
            let mut last = written.lock().unwrap_or_else(|e| e.into_inner());
            if *last >= seq {
                return;
            }
            let temp = path.with_extension("json.tmp");
            let saved = path
                .parent()
                .map_or(Ok(()), fs::create_dir_all)
                .and_then(|()| fs::write(&temp, bytes))
                .and_then(|()| fs::rename(&temp, &path));
            match saved {
                Ok(()) => *last = seq,
                Err(e) => eprintln!("Mallard couldn’t save the local notebook. {e}"),
            }
        });
    }
}
