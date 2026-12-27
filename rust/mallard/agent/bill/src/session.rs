use std::{mem::DropGuard, sync::Arc};

use anyhow::{Context, Result, bail};
use mallard_agent_loop::{Agent, CancellationToken, Event, ModelRef};
use mallard_agent_tools::Tools;
use mallard_journey::JourneyDetail;
use mallard_source::SourceRef;

use crate::{
    ask::{Failure, TurnEnd, run_turn},
    local::Local,
};

pub struct Bill {
    agent: Agent<Tools<Local>>,
    place: Local,
}

pub struct Answer {
    pub text: String,
    pub detail: JourneyDetail,
}

impl Bill {
    pub fn new(model: ModelRef, source: SourceRef) -> Self {
        let place = Local::new(source, Arc::new(|_| {}));
        let agent = Agent::new(model, Tools::new(place.clone(), "Bill", None));
        Self { agent, place }
    }

    pub async fn ask(
        &mut self,
        question: impl Into<String>,
        cancel: &CancellationToken,
    ) -> Result<Answer> {
        let question = question.into();
        let journey = self.place.start_journey(question, Some("Bill".into()));
        let pending = DropGuard::new(journey.id, |id| {
            self.place.take_journey(id);
        });
        let mut text = String::new();
        let result = run_turn(
            &mut self.agent,
            &self.place,
            journey.id,
            &journey.question,
            &mut |event| {
                if let Event::Text(chunk) = event {
                    text.push_str(&chunk);
                }
            },
            cancel,
        )
        .await;
        let detail = self
            .place
            .take_journey(DropGuard::dismiss(pending))
            .context("Missing question record")?;
        match result {
            Ok(end) => {
                if let Some(notice) = end.unwrap_or(TurnEnd::Cancelled).notice() {
                    bail!("{notice}");
                }
                Ok(Answer {
                    text: detail.journey.answer.clone().unwrap_or(text),
                    detail,
                })
            }
            Err(Failure::Model(error)) => bail!("{}", error.message),
            Err(Failure::Other(error)) => Err(error),
        }
    }
}
