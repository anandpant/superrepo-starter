use async_channel::Sender;
use mallard_bill::ask::AskEvent;
use tokio::sync::oneshot;

use super::rejection::Rejection;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Progress {
    Downloading(Option<u8>),
    Unpacking,
}

pub enum Update {
    Ask(AskEvent),
    Installing(Progress),
    Installed,
    Rejected(Rejection),
    Permission(Permission),
}

impl From<AskEvent> for Update {
    fn from(event: AskEvent) -> Self {
        Self::Ask(event)
    }
}

pub struct Permission {
    pub title: String,
    pub detail: Option<String>,
    pub choices: Vec<Choice>,
    pub reply: oneshot::Sender<usize>,
}

pub struct Choice {
    pub name: String,
    pub rejects: bool,
}

pub struct Host {
    pub prompts: Sender<String>,
    cancel: Option<oneshot::Sender<()>>,
}

impl Host {
    pub fn new(prompts: Sender<String>, cancel: oneshot::Sender<()>) -> Self {
        Self {
            prompts,
            cancel: Some(cancel),
        }
    }

    pub fn cancelling(&self) -> bool {
        self.cancel.is_none()
    }

    pub fn cancel(&mut self) {
        self.prompts.close();
        if let Some(cancel) = self.cancel.take() {
            _ = cancel.send(());
        }
    }
}
