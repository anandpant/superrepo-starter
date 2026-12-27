use async_channel::{Receiver, Sender};
use mallard_agent_loop::{Agent, CancellationToken, Event, ModelError, ModelRef, Outcome};
use mallard_agent_tools::Tools;
use mallard_journey::{Journey, JourneyDetail, JourneyEvent};
use serde_json::Value;
use uuid::Uuid;

use crate::place::Place;

pub enum AskEvent {
    Journey(Journey),
    Recorded(JourneyEvent),
    Text(String),
    AnswerRecorded {
        id: String,
    },
    Tool {
        id: String,
        title: Option<String>,
        input: Option<Value>,
        state: Option<ToolState>,
    },
    TurnEnded {
        reason: TurnEnd,
        detail: Option<JourneyDetail>,
    },
    Stopped(anyhow::Result<()>),
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ToolState {
    #[default]
    Pending,
    Running,
    Completed,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TurnEnd {
    Done,
    Cancelled,
    OutputLimit,
    TurnLimit,
    Refused,
    Other,
}

impl TurnEnd {
    pub fn notice(self) -> Option<&'static str> {
        match self {
            Self::Done => None,
            Self::Cancelled => Some("Turn cancelled."),
            Self::OutputLimit => {
                Some("The model reached its output limit. Ask for a shorter reply.")
            }
            Self::TurnLimit => Some("The agent reached its turn limit."),
            Self::Refused => Some("The agent declined this request."),
            Self::Other => Some("The agent stopped."),
        }
    }
}

impl From<Event> for AskEvent {
    fn from(event: Event) -> Self {
        match event {
            Event::Text(text) => Self::Text(text),
            Event::AnswerRecorded { id } => Self::AnswerRecorded { id },
            Event::ToolStarted { id, title, input } => Self::Tool {
                id,
                title: Some(title),
                input: Some(input),
                state: Some(ToolState::Running),
            },
            Event::ToolFinished { id, ok } => Self::Tool {
                id,
                title: None,
                input: None,
                state: Some(if ok {
                    ToolState::Completed
                } else {
                    ToolState::Failed
                }),
            },
        }
    }
}

pub trait Turn {
    type Error: From<anyhow::Error>;

    fn turn(
        &mut self,
        journey: Uuid,
        prompt: String,
    ) -> impl Future<Output = Result<Option<TurnEnd>, Self::Error>>;
}

pub async fn each_question<E: From<AskEvent>, T: Turn>(
    place: &impl Place,
    agent: &str,
    question: String,
    prompts: &Receiver<String>,
    events: &Sender<E>,
    mut turn: T,
) -> Result<(), T::Error> {
    let mut prompt = question;
    loop {
        let journey = place
            .start_journey(prompt.clone(), Some(agent.to_owned()))
            .await?;
        let id = journey.id;
        if events
            .send(AskEvent::Journey(journey).into())
            .await
            .is_err()
        {
            return Ok(());
        }
        let Some(reason) = turn.turn(id, prompt).await? else {
            return Ok(());
        };
        let detail = place.journey(id).await.ok();
        let ended = AskEvent::TurnEnded { reason, detail };
        if events.send(ended.into()).await.is_err() {
            return Ok(());
        }
        let Ok(next) = prompts.recv().await else {
            return Ok(());
        };
        prompt = next;
    }
}

#[derive(Debug)]
pub enum Failure {
    Model(ModelError),
    Other(anyhow::Error),
}

impl From<anyhow::Error> for Failure {
    fn from(error: anyhow::Error) -> Self {
        Self::Other(error)
    }
}

pub struct Ask<P> {
    pub model: ModelRef,
    pub place: P,
    pub agent: String,
    pub question: String,
}

impl<P: Place> Ask<P> {
    pub async fn run<E: From<AskEvent> + Send>(
        self,
        prompts: &Receiver<String>,
        events: &Sender<E>,
        cancel: &CancellationToken,
    ) -> Result<(), Failure> {
        let tools = Tools::new(self.place.clone(), self.agent.clone(), None);
        let bill = BillTurn {
            bill: Agent::new(self.model, tools),
            place: &self.place,
            events,
            cancel,
        };
        each_question(
            &self.place,
            &self.agent,
            self.question,
            prompts,
            events,
            bill,
        )
        .await
    }
}

struct BillTurn<'a, P, E> {
    bill: Agent<Tools<P>>,
    place: &'a P,
    events: &'a Sender<E>,
    cancel: &'a CancellationToken,
}

impl<P: Place, E: From<AskEvent> + Send> Turn for BillTurn<'_, P, E> {
    type Error = Failure;

    async fn turn(&mut self, journey: Uuid, prompt: String) -> Result<Option<TurnEnd>, Failure> {
        let events = self.events;
        run_turn(
            &mut self.bill,
            self.place,
            journey,
            &prompt,
            &mut |event| _ = events.try_send(AskEvent::from(event).into()),
            self.cancel,
        )
        .await
    }
}

pub(crate) async fn run_turn<P: Place>(
    bill: &mut Agent<Tools<P>>,
    place: &P,
    journey: Uuid,
    prompt: &str,
    emit: &mut (dyn FnMut(Event) + Send),
    cancel: &CancellationToken,
) -> Result<Option<TurnEnd>, Failure> {
    bill.tools().set_journey(journey).await;
    let system = crate::system_prompt(place);
    let outcome = bill.run(&system, prompt, emit, cancel).await;
    Ok(match outcome {
        Outcome::Finished | Outcome::Replied => Some(TurnEnd::Done),
        Outcome::Length => Some(TurnEnd::OutputLimit),
        Outcome::TurnLimit => Some(TurnEnd::TurnLimit),
        Outcome::Aborted => None,
        Outcome::Failed(error) => return Err(Failure::Model(error)),
    })
}
