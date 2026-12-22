use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

pub use mallard_source::Dialect;
use mallard_source::{
    SourceRef,
    browse::{Column, Entry, Page},
};

pub const PREVIEW_ROWS: u32 = 100;

#[derive(Debug, Clone, PartialEq)]
pub enum Pending {
    Unloaded,
    Waiting,
    Failed(String),
}

#[derive(Debug, Clone, Default)]
pub struct Table {
    pub rows: Option<i64>,
    pub columns: Vec<(String, String)>,
}

#[derive(Debug, Clone)]
pub struct Node {
    pub entry: Arc<Entry>,
    pub pending: Option<Pending>,
    pub children: Vec<String>,
    pub next_page_token: Option<String>,
    pub columns: Vec<Column>,
}

impl Node {
    pub fn new(entry: Entry) -> Self {
        Self {
            entry: Arc::new(entry),
            pending: Some(Pending::Unloaded),
            children: Vec::new(),
            next_page_token: None,
            columns: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Catalog {
    pub database: String,
    pub dialect: Dialect,
    pub tables: BTreeMap<(String, String), Table>,
    pub roots: Vec<String>,
    pub nodes: BTreeMap<String, Node>,
    pub lookups: BTreeSet<String>,
}

impl Catalog {
    pub async fn fetch(source: &SourceRef) -> anyhow::Result<Self> {
        Ok(match source.catalog().await? {
            mallard_source::Catalog::Browse(roots) => Self {
                database: source.location().kind().to_owned(),
                dialect: source.dialect(),
                roots: roots.iter().map(|entry| entry.path.clone()).collect(),
                nodes: roots
                    .into_iter()
                    .map(|entry| (entry.path.clone(), Node::new(entry)))
                    .collect(),
                ..Self::default()
            },
            mallard_source::Catalog::Tables { database, tables } => {
                let mut by_name: BTreeMap<_, Table> = BTreeMap::new();
                for table in tables {
                    let entry = by_name.entry((table.schema, table.name)).or_default();
                    entry.rows = table.rows;
                    entry.columns.extend(table.columns);
                }
                Self {
                    database,
                    dialect: source.dialect(),
                    tables: by_name,
                    ..Self::default()
                }
            }
        })
    }

    pub fn listed(&mut self, path: &str, listed: anyhow::Result<Page<Entry>>) {
        let Some(node) = self.nodes.get_mut(path) else {
            return;
        };
        let page = match listed {
            Ok(page) => page,
            Err(e) => {
                node.pending = Some(Pending::Failed(format!("{e:#}")));
                return;
            }
        };
        node.pending = None;
        node.next_page_token = page.next_page_token;
        let mut children = std::mem::take(&mut node.children);
        for entry in page.items {
            self.lookups.remove(&entry.path);
            children.push(entry.path.clone());
            self.nodes
                .entry(entry.path.clone())
                .or_insert_with(|| Node::new(entry));
        }
        children.sort_by_cached_key(|p| (self.nodes[p].entry.sort_key(), p.clone()));
        children.dedup();
        self.nodes.get_mut(path).unwrap().children = children;
    }

    pub fn described(&mut self, path: &str, columns: anyhow::Result<Vec<Column>>) {
        let Some(node) = self.nodes.get_mut(path) else {
            return;
        };
        match columns {
            Ok(columns) => {
                node.pending = None;
                node.columns = columns;
            }
            Err(e) => node.pending = Some(Pending::Failed(format!("{e:#}"))),
        }
    }

    pub fn name(&self, schema: &str, table: &str) -> String {
        match self.dialect {
            Dialect::DuckDb => qualified(schema, table),
            Dialect::Foundry => self.full_name(schema, table),
        }
    }

    pub fn full_name(&self, schema: &str, table: &str) -> String {
        match self.dialect {
            Dialect::DuckDb => full_name(schema, table),
            Dialect::Foundry => self.nodes[table].entry.table(),
        }
    }

    pub fn title(&self, schema: &str, table: &str) -> String {
        match self.dialect {
            Dialect::DuckDb => full_name(schema, table),
            Dialect::Foundry => self.nodes[table].entry.name.clone(),
        }
    }

    pub fn preview(&self, schema: &str, table: &str) -> String {
        format!(
            "SELECT *\nFROM {}\nLIMIT {PREVIEW_ROWS}",
            self.name(schema, table)
        )
    }

    pub fn from_columns<'a>(
        rows: impl IntoIterator<Item = (&'a str, &'a str, &'a str, &'a str)>,
    ) -> Self {
        let mut tables: BTreeMap<_, Table> = BTreeMap::new();
        for (schema, table, column, ty) in rows {
            let table = tables
                .entry((schema.to_owned(), table.to_owned()))
                .or_default();
            table.columns.push((column.to_owned(), ty.to_owned()));
        }
        Self {
            database: "lake".into(),
            tables,
            ..Self::default()
        }
    }

    pub fn schemas(&self) -> Vec<&str> {
        let mut schemas: Vec<&str> = self.tables.keys().map(|(s, _)| s.as_str()).collect();
        schemas.sort_unstable();
        schemas.dedup();
        schemas.sort_by_key(|s| (*s != "main", *s));
        schemas
    }

    pub fn tables_in<'a>(&'a self, schema: &'a str) -> impl Iterator<Item = (&'a str, &'a Table)> {
        self.tables
            .iter()
            .filter(move |((s, _), _)| s == schema)
            .map(|((_, t), table)| (t.as_str(), table))
    }
}

pub fn filtered(schema: &str, table: &str, column: &str) -> String {
    format!(
        "SELECT *\nFROM {}\nWHERE {} IS NOT DISTINCT FROM $1\nLIMIT 100",
        qualified(schema, table),
        quote(column)
    )
}

pub fn summarize(schema: &str, table: &str) -> String {
    format!("SELECT *\nFROM (SUMMARIZE {})", qualified(schema, table))
}

const RESERVED: &[&str] = &[
    "all",
    "analyse",
    "analyze",
    "and",
    "any",
    "array",
    "as",
    "asc",
    "asymmetric",
    "both",
    "case",
    "cast",
    "check",
    "collate",
    "column",
    "constraint",
    "create",
    "default",
    "deferrable",
    "desc",
    "describe",
    "distinct",
    "do",
    "else",
    "end",
    "except",
    "false",
    "fetch",
    "for",
    "foreign",
    "from",
    "group",
    "having",
    "in",
    "initially",
    "intersect",
    "into",
    "lambda",
    "lateral",
    "leading",
    "limit",
    "not",
    "null",
    "offset",
    "on",
    "only",
    "or",
    "order",
    "pivot",
    "pivot_longer",
    "pivot_wider",
    "placing",
    "primary",
    "qualify",
    "references",
    "returning",
    "select",
    "show",
    "some",
    "summarize",
    "symmetric",
    "table",
    "then",
    "to",
    "trailing",
    "true",
    "union",
    "unique",
    "unpivot",
    "using",
    "variadic",
    "when",
    "where",
    "window",
    "with",
];

pub fn qualified(schema: &str, table: &str) -> String {
    if schema == "main" {
        quote(table)
    } else {
        full_name(schema, table)
    }
}

pub fn full_name(schema: &str, table: &str) -> String {
    format!("{}.{}", quote(schema), quote(table))
}

fn quote(name: &str) -> String {
    let plain = name
        .chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
        && !name.starts_with(|c: char| c.is_ascii_digit())
        && !RESERVED.contains(&name);
    if plain {
        name.to_owned()
    } else {
        format!("\"{}\"", name.replace('"', "\"\""))
    }
}

pub fn short_type(ty: &str) -> String {
    let ty = ty.to_lowercase();
    for (long, short) in [
        ("timestamp with time zone", "timestamptz"),
        ("time with time zone", "timetz"),
    ] {
        if let Some(rest) = ty.strip_prefix(long) {
            return format!("{short}{rest}");
        }
    }
    ty
}

pub fn approx(n: i64) -> String {
    match n {
        n if n >= 1_000_000 => format!("{:.1}M", n as f64 / 1e6),
        n if n >= 10_000 => format!("{}k", (n as f64 / 1e3).round()),
        n if n >= 1_000 => format!("{:.1}k", n as f64 / 1e3),
        n => n.to_string(),
    }
}
