use std::future::Future;

use anyhow::Result;
use mallard_agent_tools::ToolSource;
use mallard_journey::JourneyDetail;
use uuid::Uuid;

pub trait Place: ToolSource + Clone {
    fn guide(&self) -> &'static str;

    fn journey(&self, id: Uuid) -> impl Future<Output = Result<JourneyDetail>> + Send;
}
