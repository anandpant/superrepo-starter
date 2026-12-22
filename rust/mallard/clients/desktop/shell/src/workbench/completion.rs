use std::{collections::BTreeSet, rc::Rc};

use anyhow::Result;

use gpui_kit::{
    App, Task, Window,
    component::input::{CompletionProvider, Rope, RopeExt as _},
};
use lsp_types::{
    CompletionContext, CompletionItem, CompletionItemKind, CompletionResponse, CompletionTextEdit,
    TextEdit,
};

use crate::workbench::catalog::Catalog;

pub struct Words {
    catalog: std::sync::Arc<Catalog>,
    functions: Vec<String>,
    keywords: Vec<String>,
}

impl Words {
    pub fn new(
        catalog: std::sync::Arc<Catalog>,
        functions: Vec<String>,
        keywords: Vec<String>,
    ) -> Self {
        Self {
            catalog,
            functions,
            keywords,
        }
    }

    pub fn candidates(
        &self,
        text: &str,
        qualifier: Option<&str>,
        prefix: &str,
    ) -> Vec<CompletionItem> {
        let prefix_lower = prefix.to_lowercase();
        let matches = |s: &str| s.to_lowercase().starts_with(&prefix_lower);
        let mut out = vec![];
        let mut push = |label: &str, kind, detail: Option<String>| {
            if matches(label) {
                out.push(CompletionItem {
                    label: label.to_owned(),
                    kind: Some(kind),
                    detail,
                    ..Default::default()
                });
            }
        };
        if let Some(q) = qualifier {
            let q = q.to_lowercase();
            for (schema, table) in self.catalog.tables.keys() {
                if *schema == q {
                    push(table, CompletionItemKind::CLASS, None);
                }
            }
            for table in tables_for(text, &q, &self.catalog) {
                for (column, ty) in &self.catalog.tables[&table].columns {
                    push(column, CompletionItemKind::FIELD, Some(ty.clone()));
                }
            }
            return out;
        }
        let in_query: BTreeSet<_> = referenced_tables(text, &self.catalog);
        for table in &in_query {
            for (column, ty) in &self.catalog.tables[table].columns {
                push(
                    column,
                    CompletionItemKind::FIELD,
                    Some(format!("{ty} · {}", table.1)),
                );
            }
        }
        let schemas: BTreeSet<_> = self.catalog.tables.keys().map(|(s, _)| s.clone()).collect();
        for schema in &schemas {
            push(schema, CompletionItemKind::MODULE, None);
        }
        for (schema, table) in self.catalog.tables.keys() {
            if schema == "main" {
                push(table, CompletionItemKind::CLASS, None);
            }
        }
        for f in &self.functions {
            push(f, CompletionItemKind::FUNCTION, None);
        }
        for k in &self.keywords {
            push(k, CompletionItemKind::KEYWORD, None);
        }
        out
    }
}

fn referenced_tables(text: &str, catalog: &Catalog) -> BTreeSet<(String, String)> {
    table_refs(text, catalog)
        .into_iter()
        .map(|(t, _)| t)
        .collect()
}

fn tables_for(text: &str, name: &str, catalog: &Catalog) -> Vec<(String, String)> {
    table_refs(text, catalog)
        .into_iter()
        .filter(|(table, alias)| alias.as_deref() == Some(name) || table.1 == name)
        .map(|(t, _)| t)
        .collect()
}

fn table_refs(text: &str, catalog: &Catalog) -> Vec<((String, String), Option<String>)> {
    let tokens: Vec<String> = text
        .split(|c: char| !(c.is_alphanumeric() || c == '_' || c == '.'))
        .filter(|t| !t.is_empty())
        .map(str::to_lowercase)
        .collect();
    let mut out = vec![];
    for (i, t) in tokens.iter().enumerate() {
        if t != "from" && t != "join" {
            continue;
        }
        let Some(name) = tokens.get(i + 1) else {
            continue;
        };
        let name = name
            .strip_prefix(catalog.database.to_lowercase().as_str())
            .and_then(|rest| rest.strip_prefix('.'))
            .unwrap_or(name);
        let key = match name.split_once('.') {
            Some((s, t)) => (s.to_owned(), t.to_owned()),
            None => ("main".to_owned(), name.to_owned()),
        };
        if !catalog.tables.contains_key(&key) {
            continue;
        }
        let mut alias = tokens.get(i + 2).cloned();
        if alias.as_deref() == Some("as") {
            alias = tokens.get(i + 3).cloned();
        }
        let alias = alias.filter(|a| !is_clause_word(a));
        out.push((key, alias));
    }
    out
}

fn is_clause_word(w: &str) -> bool {
    matches!(
        w,
        "where"
            | "join"
            | "left"
            | "right"
            | "inner"
            | "full"
            | "cross"
            | "on"
            | "using"
            | "group"
            | "order"
            | "limit"
            | "having"
            | "union"
            | "window"
            | "qualify"
            | "at"
            | "natural"
            | "positional"
            | "asof"
            | "anti"
            | "semi"
            | "select"
            | "outer"
    )
}

fn word_start_of(text: &str) -> usize {
    text.char_indices()
        .rev()
        .find(|(_, c)| !(c.is_alphanumeric() || *c == '_'))
        .map_or(0, |(i, c)| i + c.len_utf8())
}

pub struct SqlCompletion(pub Rc<Words>);

impl CompletionProvider for SqlCompletion {
    fn completions(
        &self,
        rope: &Rope,
        offset: usize,
        _trigger: CompletionContext,
        _: &mut Window,
        _: &mut App,
    ) -> Task<Result<CompletionResponse>> {
        let text = rope.to_string();
        let Some(before) = text.get(..offset) else {
            return Task::ready(Ok(CompletionResponse::Array(vec![])));
        };
        let word_start = word_start_of(before);
        let prefix = &before[word_start..];
        let qualifier = before[..word_start]
            .strip_suffix('.')
            .map(|q| &q[word_start_of(q)..]);
        let range = lsp_types::Range::new(
            rope.offset_to_position(word_start),
            rope.offset_to_position(offset),
        );
        let items = self
            .0
            .candidates(&text, qualifier, prefix)
            .into_iter()
            .take(200)
            .map(|mut item| {
                item.text_edit = Some(CompletionTextEdit::Edit(TextEdit::new(
                    range,
                    item.label.clone(),
                )));
                item
            })
            .collect();
        Task::ready(Ok(CompletionResponse::Array(items)))
    }

    fn is_completion_trigger(&self, _offset: usize, new_text: &str, _: &mut App) -> bool {
        new_text
            .chars()
            .all(|c| c.is_alphanumeric() || c == '_' || c == '.')
            && !new_text.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words() -> Words {
        let catalog = Catalog::from_columns([
            ("main", "generations", "id", "VARCHAR"),
            ("main", "generations", "model", "VARCHAR"),
            ("main", "messages", "role", "VARCHAR"),
            ("cliproxy", "usage", "n", "BIGINT"),
        ]);
        Words::new(catalog.into(), vec![], vec![])
    }

    fn labels(items: Vec<CompletionItem>) -> Vec<String> {
        items.into_iter().map(|i| i.label).collect()
    }

    #[test]
    fn alias_columns() {
        let w = words();
        let text = "SELECT g. FROM generations g JOIN messages AS m ON true";
        assert_eq!(labels(w.candidates(text, Some("g"), "")), ["id", "model"]);
        assert_eq!(labels(w.candidates(text, Some("m"), "r")), ["role"]);
        assert_eq!(
            labels(w.candidates("FROM cliproxy.", Some("cliproxy"), "")),
            ["usage"]
        );
    }

    #[test]
    fn words_end_at_multibyte_delimiters() {
        let text = "SELECT 🐱g.mo";
        let start = word_start_of(text);
        assert_eq!(&text[start..], "mo");
        let qualifier = text[..start].strip_suffix('.').unwrap();
        assert_eq!(
            &qualifier[word_start_of(qualifier)..],
            "🐱g".trim_start_matches('🐱')
        );
    }
}
