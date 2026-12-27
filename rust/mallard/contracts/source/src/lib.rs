pub mod browse;
mod location;
mod rows;

pub use location::Location;
pub use rows::{Limited, ResultColumn, ResultRow, ResultRows, SQL_TYPE_KEY, sql_type};

use std::{fmt, sync::Arc};

use anyhow::Result;
use arrow_array::RecordBatch;
use arrow_schema::SchemaRef;
use futures::future::BoxFuture;
use serde::Serialize;
use serde_json::Value;

use browse::{Column, Entry, Page};

pub const ARROW_LIMIT: usize = 80 << 20;

pub type SourceRef = Arc<dyn Source>;

pub trait Source: Send + Sync + 'static {
    fn location(&self) -> Location;

    fn dialect(&self) -> Dialect;

    fn guide(&self) -> String;

    fn check(&self) -> BoxFuture<'_, Result<()>>;

    fn query(&self, query: Query) -> BoxFuture<'_, Result<Reply>>;

    fn catalog(&self) -> BoxFuture<'_, Result<Catalog>>;

    fn browser(&self) -> Option<&dyn Browse> {
        None
    }
}

pub trait Browse: Send + Sync {
    fn clear_cache(&self);

    fn schema_cache(&self) -> browse::SchemaCache;

    fn roots(&self) -> Vec<Entry>;

    fn children<'a>(
        &'a self,
        folder: &'a Entry,
        page_token: Option<&'a str>,
    ) -> BoxFuture<'a, Result<Page<Entry>>>;

    fn resource<'a>(&'a self, path: &'a str) -> BoxFuture<'a, Result<Entry>>;

    fn columns<'a>(&'a self, table: &'a Entry) -> BoxFuture<'a, Result<Vec<Column>>>;
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Dialect {
    #[default]
    DuckDb,
    Foundry,
}

#[derive(Debug, Clone, Default)]
pub struct Query {
    pub sql: String,
    pub params: Vec<Value>,
    pub label: Option<String>,
    pub max_rows: Option<u32>,
    pub max_bytes: Option<usize>,
    pub truncate: bool,
}

impl Query {
    pub fn new(sql: impl Into<String>) -> Self {
        Self {
            sql: sql.into(),
            ..Self::default()
        }
    }
}

#[derive(Debug, Clone, Copy, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReadMeta {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub snapshot_id: Option<i64>,
    pub cached: bool,
    pub truncated: bool,
}

pub struct Reply {
    pub meta: ReadMeta,
    pub schema: SchemaRef,
    pub batches: Vec<RecordBatch>,
}

impl Reply {
    pub fn rows(&self) -> usize {
        self.batches.iter().map(RecordBatch::num_rows).sum()
    }
}

#[derive(Debug, Clone)]
pub struct Refused {
    pub status: u16,
    pub message: String,
    pub position: Option<usize>,
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for Refused {}

#[derive(Debug, Clone)]
pub enum Catalog {
    Tables {
        database: String,
        tables: Vec<Table>,
    },
    Browse(Vec<Entry>),
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Table {
    pub schema: String,
    pub name: String,
    pub rows: Option<i64>,
    pub columns: Vec<(String, String)>,
}
