use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::Value;
use time::OffsetDateTime;
use uuid::Uuid;

pub use mallard_source::{ResultColumn, ResultRow, ResultRows};

#[derive(Deserialize, Serialize)]
pub struct StartJourney {
    pub question: String,
    pub agent: Option<String>,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordAnswer {
    pub answer: String,
    pub step_ids: Vec<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(transparent)]
pub struct Owner(Value);

impl Owner {
    pub fn unknown() -> Self {
        Self(serde_json::json!({"kind": "unknown"}))
    }

    pub fn of(owner: &impl Serialize) -> Self {
        Self(serde_json::to_value(owner).unwrap_or_else(|_| Self::unknown().0))
    }

    pub fn kind(&self) -> Option<&str> {
        self.0["kind"].as_str()
    }

    pub fn name(&self) -> Option<&str> {
        ["login", "name", "subject"]
            .into_iter()
            .find_map(|key| self.0[key].as_str())
            .or_else(|| (self.kind() == Some("local")).then_some("Local"))
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Journey<O = Owner> {
    pub id: Uuid,
    pub question: String,
    pub started_by: O,
    pub agent: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    pub started_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339::option")]
    pub finished_at: Option<OffsetDateTime>,
    pub answer: Option<String>,
    pub step_ids: Vec<Uuid>,
}

impl<O> Journey<O> {
    pub fn with_owner<P>(self, owner: impl FnOnce(O) -> P) -> Journey<P> {
        Journey {
            id: self.id,
            question: self.question,
            started_by: owner(self.started_by),
            agent: self.agent,
            started_at: self.started_at,
            finished_at: self.finished_at,
            answer: self.answer,
            step_ids: self.step_ids,
        }
    }

    pub fn to_local(self) -> Journey
    where
        O: Serialize,
    {
        self.with_owner(|owner| Owner::of(&owner))
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct JourneyDetail<O = Owner> {
    #[serde(flatten)]
    pub journey: Journey<O>,
    pub steps: Vec<Step>,
}

impl<O: Serialize> JourneyDetail<O> {
    pub fn to_local(self) -> JourneyDetail {
        JourneyDetail {
            journey: self.journey.to_local(),
            steps: self.steps,
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StartedStep {
    pub id: Uuid,
    pub journey_id: Uuid,
    pub step: i32,
    pub sql: String,
    pub params: Vec<Value>,
    #[serde(with = "time::serde::rfc3339")]
    pub started_at: OffsetDateTime,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StepOutcome {
    pub row_count: Option<i64>,
    pub snapshot_id: Option<i64>,
    pub ms: Option<i64>,
    pub cached: Option<bool>,
    pub error: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Step {
    #[serde(flatten)]
    pub started: StartedStep,
    #[serde(with = "time::serde::rfc3339::option")]
    pub finished_at: Option<OffsetDateTime>,
    pub first_rows: Option<ResultRows>,
    #[serde(flatten)]
    pub outcome: StepOutcome,
}

impl From<StartedStep> for Step {
    fn from(started: StartedStep) -> Self {
        Self {
            started,
            finished_at: None,
            first_rows: None,
            outcome: StepOutcome::default(),
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StepFinished {
    pub journey_id: Uuid,
    pub id: Uuid,
    pub step: i32,
    pub first_rows: Option<ResultRows>,
    #[serde(flatten)]
    pub outcome: StepOutcome,
}

#[derive(Clone, Debug)]
pub enum JourneyEvent<O = Owner> {
    JourneyStarted(Journey<O>),
    StepStarted(StartedStep),
    StepFinished(StepFinished),
    AnswerRecorded(Journey<O>),
    Resync,
}

impl<O: Serialize + DeserializeOwned> JourneyEvent<O> {
    const JOURNEY_STARTED: &str = "journey-started";
    const STEP_STARTED: &str = "step-started";
    const STEP_FINISHED: &str = "step-finished";
    const ANSWER_RECORDED: &str = "answer-recorded";
    const RESYNC: &str = "resync";

    pub fn name(&self) -> &'static str {
        match self {
            Self::JourneyStarted(_) => Self::JOURNEY_STARTED,
            Self::StepStarted(_) => Self::STEP_STARTED,
            Self::StepFinished(_) => Self::STEP_FINISHED,
            Self::AnswerRecorded(_) => Self::ANSWER_RECORDED,
            Self::Resync => Self::RESYNC,
        }
    }

    pub fn data(&self) -> String {
        match self {
            Self::JourneyStarted(journey) | Self::AnswerRecorded(journey) => {
                serde_json::to_string(journey)
            }
            Self::StepStarted(step) => serde_json::to_string(step),
            Self::StepFinished(step) => serde_json::to_string(step),
            Self::Resync => Ok("{}".into()),
        }
        .expect("journey events serialize")
    }

    pub fn to_local(self) -> JourneyEvent {
        match self {
            Self::JourneyStarted(journey) => JourneyEvent::JourneyStarted(journey.to_local()),
            Self::AnswerRecorded(journey) => JourneyEvent::AnswerRecorded(journey.to_local()),
            Self::StepStarted(step) => JourneyEvent::StepStarted(step),
            Self::StepFinished(step) => JourneyEvent::StepFinished(step),
            Self::Resync => JourneyEvent::Resync,
        }
    }

    pub fn parse(name: &str, data: &str) -> serde_json::Result<Option<Self>> {
        Ok(Some(match name {
            Self::JOURNEY_STARTED => Self::JourneyStarted(serde_json::from_str(data)?),
            Self::STEP_STARTED => Self::StepStarted(serde_json::from_str(data)?),
            Self::STEP_FINISHED => Self::StepFinished(serde_json::from_str(data)?),
            Self::ANSWER_RECORDED => Self::AnswerRecorded(serde_json::from_str(data)?),
            Self::RESYNC => Self::Resync,
            _ => return Ok(None),
        }))
    }
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Read {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub snapshot_id: Option<i64>,
    pub columns: Vec<ResultColumn>,
    pub rows: Vec<ResultRow>,
    pub cached: bool,
    pub truncated: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub step_id: Option<Uuid>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub step: Option<i32>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn previews_keep_the_original_json_numbers_in_details_and_events() {
        let raw = "[123456789012345678901234567890,1e400]";
        let rows = format!(r#"{{"columns":[{{"name":"v","type":"JSON"}}],"rows":[[{raw}]]}}"#);
        let ids = r#""id":"00000000-0000-0000-0000-000000000001","journeyId":"00000000-0000-0000-0000-000000000002","step":1"#;
        let finished = format!(
            r#"{{"journeyId":"00000000-0000-0000-0000-000000000002","id":"00000000-0000-0000-0000-000000000001","step":1,"firstRows":{rows},"rowCount":1,"snapshotId":3,"ms":4,"cached":false,"error":null}}"#
        );
        let detail = format!(
            r#"{{"id":"00000000-0000-0000-0000-000000000002","question":"q","startedBy":{{"kind":"tailnet","login":"a"}},"agent":null,"startedAt":"2025-01-01T00:00:00Z","finishedAt":null,"answer":null,"stepIds":[],"steps":[{{{ids},"sql":"SELECT 1","params":[],"startedAt":"2025-01-01T00:00:00Z","finishedAt":"2025-01-01T00:00:01Z","firstRows":{rows},"rowCount":1,"snapshotId":3,"ms":4,"cached":false,"error":null}}]}}"#
        );
        let Some(JourneyEvent::StepFinished(event)) =
            JourneyEvent::<Owner>::parse("step-finished", &finished).unwrap()
        else {
            panic!("a step-finished event");
        };
        let parsed: JourneyDetail = serde_json::from_str(&detail).unwrap();
        for preview in [&event.first_rows, &parsed.steps[0].first_rows] {
            assert_eq!(preview.as_ref().unwrap().rows[0][0].get(), raw);
        }
        assert_eq!(serde_json::to_string(&event).unwrap(), finished);
        assert_eq!(serde_json::to_string(&parsed).unwrap(), detail);
    }
}
