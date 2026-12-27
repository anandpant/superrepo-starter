mod browse;
mod cache;
mod guide;
mod sql;

use std::{sync::Arc, time::Duration};

use anyhow::{Context as _, Result, anyhow, ensure};
use arrow_buffer::Buffer;
use arrow_ipc::reader::StreamDecoder;
use arrow_schema::ArrowError;
use futures::future::BoxFuture;
use mallard_source::{
    ARROW_LIMIT, Browse, Catalog, Dialect, Location, Query, ReadMeta, Refused, Reply, Source,
    browse::{Column, Entry, Page},
};
use reqwest::{Client, Method, RequestBuilder, Response};
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::{Value, json};
use tokio::time::Instant;

pub use browse::roots;
pub use sql::cache_risk;

pub const KIND: &str = "foundry";

const CONNECT: Duration = Duration::from_secs(10);
const ANSWER: Duration = Duration::from_secs(60);
const FIRST_POLL: Duration = Duration::from_millis(150);
const LAST_POLL: Duration = Duration::from_secs(2);
const WAIT: Duration = Duration::from_secs(15 * 60);
const ERROR_LIMIT: usize = 64 << 10;
const OBJECT_ROWS: usize = 10_000;
const END: u8 = b'E';

#[derive(Clone)]
pub struct Foundry {
    base: String,
    token: Arc<str>,
    http: Client,
    metadata: Arc<browse::Metadata>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Status {
    #[serde(rename = "type")]
    kind: String,
    query_id: Option<String>,
    error_message: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ErrorBody {
    error_name: Option<String>,
    error_code: Option<String>,
    error_description: Option<String>,
    #[serde(default)]
    parameters: serde_json::Map<String, Value>,
}

impl Foundry {
    pub fn new(url: &str, token: &str) -> Result<Self> {
        let base = mallard_foundry_auth::stack_url(url)?;
        let token = mallard_foundry_auth::token(token)?;
        let plain_http = base.starts_with("http://");
        let mut http = Client::builder()
            .https_only(!plain_http)
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(CONNECT);
        if plain_http {
            http = http.no_proxy();
        }
        Ok(Self {
            base,
            token: token.into(),
            http: http.build()?,
            metadata: Arc::default(),
        })
    }

    pub fn base(&self) -> &str {
        &self.base
    }

    pub fn location(&self) -> Location {
        Location::new(KIND, &self.base)
    }

    fn request(&self, method: Method, path: &str) -> RequestBuilder {
        self.http
            .request(method, format!("{}/api/v2/{path}", self.base))
            .bearer_auth(&self.token)
            .timeout(ANSWER)
    }

    async fn send(&self, request: RequestBuilder) -> Result<Response> {
        let response = request.send().await.map_err(|e| self.unreachable(e))?;
        let status = response.status();
        if status.is_success() {
            return Ok(response);
        }
        if matches!(status.as_u16(), 401 | 403) {
            self.clear_cache();
        }
        let body = read_limited(response, ERROR_LIMIT)
            .await
            .unwrap_or_default();
        Err(refusal(status.as_u16(), &body))
    }

    async fn json<T: DeserializeOwned>(&self, request: RequestBuilder) -> Result<T> {
        let response = self.send(request).await?;
        let body = read_limited(response, ARROW_LIMIT).await?;
        serde_json::from_slice(&body).context(
            "Foundry answered in an unexpected shape. Check that the address is a Foundry stack.",
        )
    }

    pub async fn query(&self, request: Query) -> Result<Reply> {
        ensure!(
            request.params.is_empty(),
            Refused {
                status: 400,
                message: "Foundry SQL doesn’t take parameters. Write the values into the query."
                    .into(),
                position: None,
            }
        );
        if sql::uses_ontology(&request.sql) {
            let row_limit = request.max_rows.map_or(OBJECT_ROWS, |n| {
                (n as usize).saturating_add(1).min(OBJECT_ROWS)
            });
            let response = self
                .send(
                    self.request(Method::POST, "sqlQueries/executeOntology?preview=true")
                        .header("accept", "application/octet-stream")
                        .json(&json!({"query": request.sql, "rowLimit": row_limit})),
                )
                .await?;
            let mut reply = self.arrow(response, &request).await?;
            let rows: usize = reply.batches.iter().map(|b| b.num_rows()).sum();
            if rows == OBJECT_ROWS {
                ensure!(
                    request.truncate,
                    Refused {
                        status: 400,
                        message: format!(
                            "Foundry returns at most {OBJECT_ROWS} objects for one query. Add a filter or a smaller LIMIT."
                        ),
                        position: None,
                    }
                );
                reply.meta.truncated = true;
            }
            return Ok(reply);
        }
        let status: Status = self
            .json(
                self.request(Method::POST, "sqlQueries/execute")
                    .json(&json!({
                        "query": request.sql,
                        "serializationFormat": "ARROW",
                    })),
            )
            .await?;
        let mut running = Running {
            foundry: self.clone(),
            id: status.query_id.clone(),
        };
        let id = self.wait(status).await?;
        running.id = None;
        self.results(&id, &request).await
    }

    async fn wait(&self, mut status: Status) -> Result<String> {
        let started = Instant::now();
        let mut pause = FIRST_POLL;
        loop {
            match status.kind.as_str() {
                "succeeded" => {
                    return status
                        .query_id
                        .context("Foundry finished the query without its ID.");
                }
                "running" => {}
                "failed" => {
                    return Err(Refused {
                        status: 400,
                        message: status
                            .error_message
                            .filter(|m| !m.trim().is_empty())
                            .unwrap_or_else(|| "Foundry couldn’t run the query.".into()),
                        position: None,
                    }
                    .into());
                }
                "canceled" | "cancelled" => {
                    return Err(anyhow!("Foundry cancelled the query."));
                }
                other => return Err(anyhow!("Foundry reported the query as {other}.")),
            }
            ensure!(
                started.elapsed() < WAIT,
                Refused {
                    status: 408,
                    message: format!(
                        "Foundry didn’t finish the query within {} minutes.",
                        WAIT.as_secs() / 60
                    ),
                    position: None,
                }
            );
            tokio::time::sleep(pause).await;
            pause = (pause * 3 / 2).min(LAST_POLL);
            let id = status
                .query_id
                .clone()
                .context("Foundry is running the query without an ID.")?;
            status = self
                .json(self.request(Method::GET, &query_path(&id, "getStatus")))
                .await?;
            status.query_id.get_or_insert(id);
        }
    }

    async fn results(&self, id: &str, request: &Query) -> Result<Reply> {
        let response = self
            .send(
                self.request(Method::GET, &query_path(id, "getResults"))
                    .header("accept", "application/octet-stream"),
            )
            .await?;
        self.arrow(response, request).await
    }

    async fn arrow(&self, mut response: Response, request: &Query) -> Result<Reply> {
        let unreadable = |error: ArrowError| {
            anyhow::Error::new(error)
                .context("Couldn’t read Foundry’s Arrow result. Retry the query.")
        };
        let max_rows = request.max_rows.map_or(usize::MAX, |n| n as usize);
        let mut decoder = StreamDecoder::new();
        let (mut batches, mut rows, mut received, mut truncated) = (Vec::new(), 0, 0, false);
        let mut held: Option<u8> = None;
        'read: loop {
            let Some(chunk) = response.chunk().await.map_err(|e| self.interrupted(e))? else {
                if let Some(last) = held.take().filter(|b| *b != END) {
                    decoder
                        .decode(&mut Buffer::from(vec![last]))
                        .map_err(unreadable)?;
                }
                break;
            };
            if chunk.is_empty() {
                continue;
            }
            received += chunk.len();
            ensure!(
                received <= ARROW_LIMIT,
                "The result is larger than {} MiB. Add a LIMIT or select fewer columns.",
                ARROW_LIMIT >> 20
            );
            let mut bytes = Vec::with_capacity(chunk.len());
            bytes.extend(held.take());
            bytes.extend_from_slice(&chunk);
            held = bytes.pop();
            let mut buffer = Buffer::from(bytes);
            while let Some(batch) = decoder.decode(&mut buffer).map_err(unreadable)? {
                let room = max_rows - rows;
                if batch.num_rows() > room {
                    ensure!(
                        request.truncate,
                        Refused {
                            status: 400,
                            message: format!(
                                "The result has more than {max_rows} rows. Add a LIMIT."
                            ),
                            position: None,
                        }
                    );
                    truncated = true;
                    batches.push(batch.slice(0, room));
                    break 'read;
                }
                rows += batch.num_rows();
                batches.push(batch);
            }
        }
        if !truncated {
            decoder.finish().map_err(unreadable)?;
        }
        let schema = decoder
            .schema()
            .ok_or_else(|| unreadable(ArrowError::IpcError("The stream has no schema".into())))?;
        Ok(Reply {
            meta: ReadMeta {
                truncated,
                ..ReadMeta::default()
            },
            schema,
            batches,
        })
    }

    async fn cancel(&self, id: &str) -> Result<()> {
        self.send(self.request(Method::POST, &query_path(id, "cancel")))
            .await
            .map(drop)
    }

    fn unreachable(&self, error: reqwest::Error) -> anyhow::Error {
        if error.is_connect() {
            anyhow!("Can’t reach Foundry. Check the stack address and your network connection.")
        } else if error.is_timeout() {
            anyhow!(
                "Foundry didn’t answer within {} s. Retry.",
                ANSWER.as_secs()
            )
        } else {
            anyhow::Error::new(error).context("Couldn’t contact Foundry. Retry.")
        }
    }

    fn interrupted(&self, error: reqwest::Error) -> anyhow::Error {
        anyhow::Error::new(error)
            .context("Foundry stopped partway through the result. Check the connection and retry.")
    }
}

struct Running {
    foundry: Foundry,
    id: Option<String>,
}

impl Drop for Running {
    fn drop(&mut self) {
        if let (Some(id), Ok(runtime)) = (self.id.take(), tokio::runtime::Handle::try_current()) {
            let foundry = self.foundry.clone();
            runtime.spawn(async move { _ = foundry.cancel(&id).await });
        }
    }
}

fn query_path(id: &str, operation: &str) -> String {
    let id: String = url_escape(id);
    format!("sqlQueries/{id}/{operation}")
}

fn url_escape(segment: &str) -> String {
    segment
        .bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                (b as char).to_string()
            }
            other => format!("%{other:02X}"),
        })
        .collect()
}

async fn read_limited(mut response: Response, limit: usize) -> Result<Vec<u8>> {
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        ensure!(
            body.len() + chunk.len() <= limit,
            "Foundry answered with more than {} KiB. Check the stack address.",
            limit >> 10
        );
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

fn refusal(status: u16, body: &[u8]) -> anyhow::Error {
    let message = match status {
        401 => "Foundry rejected this token. Use a current personal access token for this stack."
            .to_owned(),
        403 => "Foundry says this token can’t read that. Check the token’s scopes and your access."
            .to_owned(),
        _ => match serde_json::from_slice::<ErrorBody>(body) {
            Ok(error) => {
                let name = error
                    .error_name
                    .or(error.error_code)
                    .unwrap_or_else(|| format!("HTTP {status}"));
                let detail = error
                    .parameters
                    .get("errorMessage")
                    .and_then(Value::as_str)
                    .map(str::to_owned)
                    .or(error.error_description)
                    .or_else(|| {
                        (!error.parameters.is_empty())
                            .then(|| Value::Object(error.parameters).to_string())
                    });
                match detail {
                    Some(detail) => format!("Foundry refused the request ({name}). {detail}"),
                    None => format!("Foundry refused the request ({name})."),
                }
            }
            Err(_) => format!("Foundry answered HTTP {status}. Retry, or check the stack address."),
        },
    };
    Refused {
        status,
        message,
        position: None,
    }
    .into()
}

impl Source for Foundry {
    fn location(&self) -> Location {
        Foundry::location(self)
    }

    fn dialect(&self) -> Dialect {
        Dialect::Foundry
    }

    fn guide(&self) -> String {
        guide::for_question(chrono::Local::now().fixed_offset())
    }

    fn check(&self) -> BoxFuture<'_, Result<()>> {
        Box::pin(Foundry::check(self))
    }

    fn query(&self, query: Query) -> BoxFuture<'_, Result<Reply>> {
        Box::pin(Foundry::query(self, query))
    }

    fn catalog(&self) -> BoxFuture<'_, Result<Catalog>> {
        Box::pin(async { Ok(Catalog::Browse(roots().into())) })
    }

    fn browser(&self) -> Option<&dyn Browse> {
        Some(self)
    }
}

impl Browse for Foundry {
    fn clear_cache(&self) {
        self.metadata.clear();
    }

    fn schema_cache(&self) -> mallard_source::browse::SchemaCache {
        self.metadata.schema_cache()
    }

    fn roots(&self) -> Vec<Entry> {
        roots().into()
    }

    fn children<'a>(
        &'a self,
        folder: &'a Entry,
        page_token: Option<&'a str>,
    ) -> BoxFuture<'a, Result<Page<Entry>>> {
        Box::pin(Foundry::children(self, folder, page_token))
    }

    fn resource<'a>(&'a self, path: &'a str) -> BoxFuture<'a, Result<Entry>> {
        Box::pin(Foundry::resource(self, path))
    }

    fn columns<'a>(&'a self, table: &'a Entry) -> BoxFuture<'a, Result<Vec<Column>>> {
        Box::pin(Foundry::columns(self, table))
    }
}

#[cfg(test)]
mod tests;
