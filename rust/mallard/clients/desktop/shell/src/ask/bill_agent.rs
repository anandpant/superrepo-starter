use std::{sync::Arc, time::Duration};

use async_channel::{Receiver, Sender};
use mallard_agent_loop::{CancellationToken, ModelRef};
use mallard_bill::{
    ask::{Ask, AskEvent, Failure},
    local::Local,
    place::Place,
};
use mallard_source::SourceRef;
use tokio::sync::oneshot;

use crate::{
    ask::{
        conversation::{Host, Update},
        rejection::Rejection,
    },
    sources::accounts::Kind,
};

pub struct BillAsk {
    pub kind: Kind,
    pub model: ModelRef,
    pub agent: String,
    pub question: String,
}

impl BillAsk {
    pub fn local(self, source: SourceRef) -> (Host, Receiver<Update>) {
        self.start(|tx| {
            Local::new(
                source,
                Arc::new(move |event| _ = tx.try_send(AskEvent::Recorded(event).into())),
            )
        })
    }

    pub fn start<P: Place>(
        self,
        place: impl FnOnce(Sender<Update>) -> P,
    ) -> (Host, Receiver<Update>) {
        let (tx, rx) = async_channel::unbounded();
        let kind = self.kind;
        let ask = Ask {
            model: self.model,
            place: place(tx.clone()),
            agent: self.agent,
            question: self.question,
        };
        let (prompts, input) = async_channel::bounded(1);
        let (cancel, stop) = oneshot::channel();
        crate::runtime::handle().spawn(async move {
            let token = CancellationToken::new();
            let conversation = ask.run(&input, &tx, &token);
            tokio::pin!(conversation);
            let result = tokio::select! {
                result = &mut conversation => result,
                _ = async { tokio::select! { _ = stop => {}, _ = tx.closed() => {} } } => {
                    token.cancel();
                    tokio::time::timeout(Duration::from_secs(1), conversation)
                        .await
                        .unwrap_or(Ok(()))
                }
            };
            let update = match result {
                Err(Failure::Model(error)) => Update::Rejected(Rejection::new(kind, error)),
                Err(Failure::Other(error)) => AskEvent::Stopped(Err(error)).into(),
                Ok(()) => AskEvent::Stopped(Ok(())).into(),
            };
            _ = tx.send(update).await;
        });
        (Host::new(prompts, cancel), rx)
    }
}
