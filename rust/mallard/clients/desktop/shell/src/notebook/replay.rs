use futures::future::BoxFuture;
use mallard_source::Reply;
use serde_json::Value;

#[derive(Clone, Copy)]
pub enum ReadAt {
    Recorded(i64),
    Latest,
    AsWritten,
}

pub trait Replay: Send {
    fn run(
        self: Box<Self>,
        sql: String,
        values: Vec<Value>,
    ) -> BoxFuture<'static, anyhow::Result<(Reply, ReadAt)>>;
}
