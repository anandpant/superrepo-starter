use std::{future::Future, sync::Arc};

use anyhow::{Context as _, Result, anyhow, ensure};
use futures::{StreamExt as _, stream};
use mallard_journey::{Journey, Read as ReadResult};
use mallard_source::Query as SourceQuery;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Map, Value, json};
use tokio::sync::{Mutex, Semaphore};
use uuid::Uuid;

use mallard_tools::{ToolOutput, ToolSpec};

pub const CONTEXT: &str = "context";
pub const QUERY: &str = "query";
pub const QUERY_MANY: &str = "query_many";
pub const ANSWER: &str = "answer";

pub const DEFAULT_ROWS: u32 = 50;
pub const LABEL: &str = "mallard.client";
pub const PARTIAL: &str = "Partial result. A row or byte limit was reached. Filter or aggregate the query to see the rest.";
pub const INSTRUCTIONS: &str = "Use one journey per question. Supply the user's question on the first tool call for it unless a journey is already open. A different question starts a new journey. Use context to find tables, query or query_many to collect evidence, then answer with the step IDs you cite.";

const PARALLEL: usize = 4;
const MAX_BATCH: usize = 8;

pub trait ToolSource: Send + Sync + 'static {
    fn start_journey(
        &self,
        question: String,
        agent: Option<String>,
    ) -> impl Future<Output = Result<Journey>> + Send;
    fn query(
        &self,
        journey: Uuid,
        query: SourceQuery,
    ) -> impl Future<Output = Result<ReadResult>> + Send;
    fn answer(
        &self,
        id: Uuid,
        answer: String,
        step_ids: Vec<Uuid>,
    ) -> impl Future<Output = Result<Journey>> + Send;
    fn context(
        &self,
        path: Option<String>,
        page_token: Option<String>,
    ) -> impl Future<Output = Result<Value>> + Send;
    fn browses(&self) -> bool {
        false
    }
}

impl<T: ToolSource> ToolSource for Arc<T> {
    fn start_journey(
        &self,
        question: String,
        agent: Option<String>,
    ) -> impl Future<Output = Result<Journey>> + Send {
        T::start_journey(self, question, agent)
    }

    fn query(
        &self,
        journey: Uuid,
        query: SourceQuery,
    ) -> impl Future<Output = Result<ReadResult>> + Send {
        T::query(self, journey, query)
    }

    fn answer(
        &self,
        id: Uuid,
        answer: String,
        step_ids: Vec<Uuid>,
    ) -> impl Future<Output = Result<Journey>> + Send {
        T::answer(self, id, answer, step_ids)
    }

    fn context(
        &self,
        path: Option<String>,
        page_token: Option<String>,
    ) -> impl Future<Output = Result<Value>> + Send {
        T::context(self, path, page_token)
    }

    fn browses(&self) -> bool {
        T::browses(self)
    }
}

pub fn query(sql: String, params: Vec<Value>, max_rows: u32) -> Result<SourceQuery> {
    ensure!(max_rows > 0, "maxRows must be positive");
    Ok(SourceQuery {
        sql,
        params,
        label: Some(LABEL.into()),
        max_rows: Some(max_rows),
        max_bytes: Some(64 * 1024),
        truncate: true,
    })
}

#[derive(JsonSchema)]
#[allow(dead_code)]
struct Begin {
    #[schemars(
        description = "The user's question. Required on the first tool call for each question unless a journey is already open. A different question starts a new journey."
    )]
    question: Option<String>,
}

#[derive(Deserialize, JsonSchema)]
struct Browse {
    #[schemars(
        description = "The user's question. Required on the first tool call for each question unless a journey is already open. A different question starts a new journey."
    )]
    question: Option<String>,
    #[schemars(
        description = "A path returned by context, or a full Compass path. Omit to list Datasets and Ontology."
    )]
    path: Option<String>,
    #[serde(rename = "pageToken")]
    #[schemars(description = "The nextPageToken returned for this path, to continue listing it.")]
    page_token: Option<String>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
struct Read {
    #[schemars(description = "One read-only SQL statement.")]
    sql: String,
    #[schemars(description = "Positional parameters, in binding order.")]
    #[serde(default)]
    params: Vec<Value>,
    #[schemars(description = "Maximum rows to return. Defaults to 50.")]
    max_rows: Option<u32>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
struct Query {
    #[schemars(
        description = "The user's question. Required on the first tool call for each question unless a journey is already open. A different question starts a new journey."
    )]
    question: Option<String>,
    #[schemars(description = "One read-only SQL statement.")]
    sql: String,
    #[schemars(description = "Positional parameters, in binding order.")]
    #[serde(default)]
    params: Vec<Value>,
    #[schemars(description = "Maximum rows to return. Defaults to 50.")]
    max_rows: Option<u32>,
}

#[derive(Deserialize, JsonSchema)]
struct Many {
    #[schemars(
        description = "The user's question. Required on the first tool call for each question unless a journey is already open. A different question starts a new journey."
    )]
    question: Option<String>,
    #[schemars(description = "One to eight reads. Results follow input order.")]
    queries: Vec<Read>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
struct Answer {
    #[schemars(
        description = "The user's question. Required on the first tool call for each question unless a journey is already open. A different question starts a new journey."
    )]
    question: Option<String>,
    #[schemars(description = "The answer to the journey's question.")]
    answer: String,
    #[schemars(description = "Successful step IDs cited by this answer, in citation order.")]
    step_ids: Vec<String>,
}

pub struct Definition {
    pub name: &'static str,
    pub description: &'static str,
    pub input_schema: Map<String, Value>,
}

pub fn definitions() -> Vec<Definition> {
    vec![
        define::<Begin>(
            CONTEXT,
            "Get the current catalog visible to you, including types, descriptions, row counts, freshness and samples. Supply the question on the first call.",
        ),
        define::<Query>(
            QUERY,
            "Run one read-only SQL statement. Returns column names and types, positional JSON rows and a step ID. If truncated is true, filter or aggregate the query for the remaining rows.",
        ),
        define::<Many>(
            QUERY_MANY,
            "Run up to eight reads on this journey, at most four concurrently. Results are in input order. An individual error keeps the other results and step IDs.",
        ),
        define::<Answer>(
            ANSWER,
            "Record the final answer and the successful step IDs it cites, closing this journey.",
        ),
    ]
}

pub fn specs(browses: bool) -> Vec<ToolSpec> {
    definitions()
        .into_iter()
        .map(|d| match d.name {
            CONTEXT if browses => define::<Browse>(
                CONTEXT,
                "Browse one level at a time. Open a table to get its SQL reference and columns. Supply the question on the first call.",
            ),
            _ => d,
        })
        .map(|d| ToolSpec {
            name: d.name,
            description: d.description,
            input_schema: Value::Object(d.input_schema),
        })
        .collect()
}

fn define<T: JsonSchema>(name: &'static str, description: &'static str) -> Definition {
    let schema = schemars::generate::SchemaSettings::draft2020_12()
        .into_generator()
        .into_root_schema_for::<T>();
    let Value::Object(mut input_schema) = serde_json::to_value(schema).expect("schema serializes")
    else {
        unreachable!("an argument struct's schema is an object")
    };
    for key in ["$schema", "title", "description"] {
        input_schema.remove(key);
    }
    Definition {
        name,
        description,
        input_schema,
    }
}

pub fn title(name: &str, input: &Value) -> String {
    match name {
        QUERY => "Query".into(),
        QUERY_MANY => match input["queries"].as_array().map(Vec::len) {
            Some(1) => "Query 1 read".into(),
            Some(n) => format!("Query {n} reads"),
            None => "Query several reads".into(),
        },
        CONTEXT => match input["path"].as_str() {
            Some(path) => format!("Browse {path}"),
            None => "Read the catalog".into(),
        },
        ANSWER => "Record the answer".into(),
        other => other.to_owned(),
    }
}

pub struct Output {
    pub text: String,
    pub structured: Option<Value>,
    pub partial: bool,
    pub is_error: bool,
}

impl Output {
    pub fn failed(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            structured: None,
            partial: false,
            is_error: true,
        }
    }

    fn value(value: Value) -> Self {
        Self {
            text: value.to_string(),
            structured: Some(value),
            partial: false,
            is_error: false,
        }
    }
}

#[derive(Serialize)]
#[serde(untagged)]
enum BatchItem {
    Read(ReadResult),
    Error { error: String },
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Batch {
    journey_id: Uuid,
    results: Vec<BatchItem>,
}

fn query_output<'a>(
    body: &impl Serialize,
    reads: impl Iterator<Item = &'a ReadResult>,
) -> Result<Output> {
    let mut partial = false;
    let mut exact = true;
    for read in reads {
        partial |= read.truncated;
        exact = exact
            && read.rows.iter().flatten().all(|cell| {
                serde_json::from_str::<Value>(cell.get())
                    .and_then(|value| serde_json::to_string(&value))
                    .is_ok_and(|encoded| encoded == cell.get())
            });
    }
    let text = serde_json::to_string(body)?;
    let structured = if exact {
        serde_json::from_str(&text).ok()
    } else {
        None
    };
    Ok(Output {
        text,
        structured,
        partial,
        is_error: false,
    })
}

fn arguments<T: DeserializeOwned>(tool: &str, input: Value) -> Result<T> {
    serde_path_to_error::deserialize(input).map_err(|err| {
        let path = err.path().to_string();
        let inner = err.into_inner();
        if path == "." {
            anyhow!("Invalid {tool} arguments: {inner}")
        } else {
            anyhow!("Invalid {tool} argument {path}: {inner}")
        }
    })
}

struct SessionJourney {
    id: Uuid,
    question: Option<String>,
}

#[derive(Clone)]
pub struct Tools<P> {
    place: P,
    agent: String,
    journey: Arc<Mutex<Option<SessionJourney>>>,
    slots: Arc<Semaphore>,
}

impl<P: ToolSource> Tools<P> {
    pub fn new(place: P, agent: impl Into<String>, existing: Option<Uuid>) -> Self {
        Self {
            place,
            agent: agent.into(),
            journey: Arc::new(Mutex::new(
                existing.map(|id| SessionJourney { id, question: None }),
            )),
            slots: Arc::new(Semaphore::new(PARALLEL)),
        }
    }

    pub async fn set_journey(&self, id: Uuid) {
        *self.journey.lock().await = Some(SessionJourney { id, question: None });
    }

    pub async fn journey(&self) -> Option<Uuid> {
        self.journey.lock().await.as_ref().map(|j| j.id)
    }

    pub async fn run(&self, name: &str, input: Value) -> Output {
        let result = match name {
            CONTEXT => self.context(input).await,
            QUERY => self.query(input).await,
            QUERY_MANY => self.query_many(input).await,
            ANSWER => self.answer(input).await,
            other => Err(anyhow!(
                "There is no tool named {other}. Use context, query, query_many or answer."
            )),
        };
        result.unwrap_or_else(|err| Output::failed(format!("{err:#}")))
    }

    async fn id(&self, question: Option<String>) -> Result<Uuid> {
        let mut journey = self.journey.lock().await;
        if let Some(active) = journey.as_ref() {
            let new_question = matches!(
                (&active.question, &question),
                (Some(previous), Some(question)) if previous != question
            );
            if !new_question {
                return Ok(active.id);
            }
        }
        let question = question.context(
            "Supply the user's question in the question argument on the first tool call",
        )?;
        let id = self
            .place
            .start_journey(question.clone(), Some(self.agent.clone()))
            .await?
            .id;
        *journey = Some(SessionJourney {
            id,
            question: Some(question),
        });
        Ok(id)
    }

    async fn read(&self, id: Uuid, read: Read) -> Result<ReadResult> {
        let _slot = self.slots.acquire().await?;
        self.place
            .query(
                id,
                query(read.sql, read.params, read.max_rows.unwrap_or(DEFAULT_ROWS))?,
            )
            .await
    }

    async fn context(&self, input: Value) -> Result<Output> {
        let begin: Browse = arguments(CONTEXT, input)?;
        let id = self.id(begin.question).await?;
        let mut result = self.place.context(begin.path, begin.page_token).await?;
        result["journeyId"] = json!(id);
        Ok(Output::value(result))
    }

    async fn query(&self, input: Value) -> Result<Output> {
        let args: Query = arguments(QUERY, input)?;
        let id = self.id(args.question).await?;
        let read = self
            .read(
                id,
                Read {
                    sql: args.sql,
                    params: args.params,
                    max_rows: args.max_rows,
                },
            )
            .await?;
        query_output(&read, std::iter::once(&read))
    }

    async fn query_many(&self, input: Value) -> Result<Output> {
        let args: Many = arguments(QUERY_MANY, input)?;
        ensure!(
            (1..=MAX_BATCH).contains(&args.queries.len()),
            "Send between one and {MAX_BATCH} queries"
        );
        let id = self.id(args.question).await?;
        let results: Vec<_> = stream::iter(args.queries)
            .map(|read| async move {
                match self.read(id, read).await {
                    Ok(read) => BatchItem::Read(read),
                    Err(err) => BatchItem::Error {
                        error: format!("{err:#}"),
                    },
                }
            })
            .buffered(PARALLEL)
            .collect()
            .await;
        let batch = Batch {
            journey_id: id,
            results,
        };
        query_output(
            &batch,
            batch.results.iter().filter_map(|item| match item {
                BatchItem::Read(read) => Some(read),
                BatchItem::Error { .. } => None,
            }),
        )
    }

    async fn answer(&self, input: Value) -> Result<Output> {
        let args: Answer = arguments(ANSWER, input)?;
        let ids = args
            .step_ids
            .iter()
            .map(|s| s.parse())
            .collect::<Result<Vec<_>, _>>()
            .context("Each stepId must be a UUID returned by a read")?;
        let id = self.id(args.question).await?;
        let saved = self.place.answer(id, args.answer, ids).await?;
        let mut journey = self.journey.lock().await;
        if journey.as_ref().is_some_and(|active| active.id == id) {
            *journey = None;
        }
        Ok(Output::value(
            json!({"journeyId":saved.id,"answer":saved.answer,"stepIds":saved.step_ids}),
        ))
    }
}

impl<P: ToolSource> mallard_tools::Tools for Tools<P> {
    fn specs(&self) -> Vec<ToolSpec> {
        specs(self.place.browses())
    }

    fn title(&self, name: &str, input: &Value) -> String {
        title(name, input)
    }

    async fn call(&self, name: &str, input: Value) -> ToolOutput {
        let output = self.run(name, input).await;
        let mut content = output.text;
        if output.partial {
            content.push_str("\n\n");
            content.push_str(PARTIAL);
        }
        ToolOutput {
            content,
            is_error: output.is_error,
            answer: output
                .structured
                .as_ref()
                .filter(|_| name == ANSWER && !output.is_error)
                .and_then(|value| value["answer"].as_str())
                .map(str::to_owned),
        }
    }
}
