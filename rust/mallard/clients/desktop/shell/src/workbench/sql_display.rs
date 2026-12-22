use gpui_kit::SharedString;
use sqlformat::{Dialect, FormatOptions, QueryParams};

const COLUMN_WORDS: &[&str] = &[
    "action",
    "algorithm",
    "change",
    "changed",
    "charset",
    "checksum",
    "collation",
    "columns",
    "comment",
    "committed",
    "compressed",
    "database",
    "databases",
    "day",
    "definer",
    "delayed",
    "disable",
    "duplicate",
    "dynamic",
    "enable",
    "engine",
    "engines",
    "events",
    "extended",
    "fast",
    "fields",
    "file",
    "first",
    "fixed",
    "global",
    "hosts",
    "hour",
    "index",
    "indexes",
    "key",
    "keys",
    "language",
    "level",
    "lines",
    "local",
    "locks",
    "logs",
    "medium",
    "minute",
    "mode",
    "month",
    "names",
    "open",
    "option",
    "page",
    "partial",
    "partitions",
    "password",
    "process",
    "quick",
    "read",
    "rule",
    "second",
    "security",
    "session",
    "share",
    "start",
    "status",
    "stop",
    "storage",
    "string",
    "tables",
    "temp",
    "type",
    "types",
    "usage",
    "variables",
    "work",
    "write",
];

#[derive(Debug, Clone)]
pub(crate) struct Sql {
    pub text: String,
    pub shown: SharedString,
}

impl Sql {
    pub fn new(text: String) -> Self {
        let shown = pretty(&text).into();
        Self { text, shown }
    }
}

pub fn pretty(sql: &str) -> String {
    let options = FormatOptions {
        uppercase: Some(true),
        ignore_case_convert: Some(COLUMN_WORDS.to_vec()),
        max_inline_arguments: Some(60),
        max_inline_top_level: Some(60),
        joins_as_top_level: true,
        dialect: Dialect::PostgreSql,
        ..FormatOptions::default()
    };
    std::panic::catch_unwind(|| sqlformat::format(sql, &QueryParams::None, &options))
        .map(|shown| shown.trim().to_owned())
        .ok()
        .filter(|shown| !shown.is_empty())
        .unwrap_or_else(|| sql.trim().to_owned())
}
