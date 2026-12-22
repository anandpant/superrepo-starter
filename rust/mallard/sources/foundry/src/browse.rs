use anyhow::{Result, bail, ensure};
use reqwest::Method;
use serde::Deserialize;
use std::collections::BTreeMap;

use mallard_source::{
    Query,
    browse::{Column, Entry, EntryKind, Page},
    sql_type,
};

use super::{Foundry, url_escape};

pub fn roots() -> [Entry; 2] {
    [
        ("Datasets", "datasets:", EntryKind::Datasets),
        ("Ontology", "ontology:", EntryKind::Ontologies),
    ]
    .map(|(name, path, kind)| Entry {
        name: name.into(),
        path: path.into(),
        kind,
        id: String::new(),
    })
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Named {
    rid: String,
    display_name: String,
    api_name: String,
}

impl Named {
    fn object(self, ontology: &str) -> Entry {
        Entry {
            name: self.display_name,
            path: format!("{ontology}/{}", self.api_name),
            id: self.rid,
            kind: EntryKind::ObjectType,
        }
    }
}

#[derive(Deserialize)]
struct ObjectType {
    properties: BTreeMap<String, Property>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Property {
    data_type: serde_json::Value,
}

fn property_type(data: &serde_json::Value) -> String {
    match data["type"].as_str() {
        Some("array") => format!("array<{}>", property_type(&data["subType"])),
        Some(kind) => kind.into(),
        None => "?".into(),
    }
}

fn object_path(path: &str) -> Result<String> {
    let Some((ontology, object)) = path
        .strip_prefix("ontology:")
        .and_then(|s| s.split_once('/'))
    else {
        bail!("Expected an ontology and object type.")
    };
    Ok(format!(
        "ontologies/{}/objectTypes/{}",
        url_escape(ontology),
        url_escape(object)
    ))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Listed<T> {
    data: Vec<T>,
    next_page_token: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Space {
    rid: String,
    display_name: String,
    path: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Resource {
    rid: String,
    display_name: String,
    path: String,
    #[serde(rename = "type")]
    kind: String,
    project_rid: Option<String>,
    trash_status: Option<String>,
}

impl From<Resource> for Entry {
    fn from(resource: Resource) -> Self {
        let kind = match resource.kind.as_str() {
            "FOUNDRY_DATASET" => EntryKind::Dataset,
            "TABLES_TABLE" => EntryKind::VirtualTable,
            "COMPASS_FOLDER" if resource.project_rid.as_ref() == Some(&resource.rid) => {
                EntryKind::Project
            }
            "COMPASS_FOLDER" => EntryKind::Folder,
            _ => EntryKind::Other,
        };
        Self {
            name: resource.display_name,
            path: resource.path,
            id: resource.rid,
            kind,
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SchemaReply {
    schema: Option<Fields>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Fields {
    field_schema_list: Vec<Field>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Field {
    name: Option<String>,
    #[serde(rename = "type")]
    kind: String,
    #[serde(default = "yes")]
    nullable: bool,
    precision: Option<u32>,
    scale: Option<u32>,
    array_subtype: Option<Box<Field>>,
    map_key_type: Option<Box<Field>>,
    map_value_type: Option<Box<Field>>,
    #[serde(default)]
    sub_schemas: Vec<Field>,
}

fn yes() -> bool {
    true
}

impl Field {
    fn type_name(&self) -> String {
        let inner = |field: &Option<Box<Field>>| {
            field
                .as_ref()
                .map_or_else(|| "?".to_owned(), |f| f.type_name())
        };
        match self.kind.as_str() {
            "ARRAY" => format!("ARRAY<{}>", inner(&self.array_subtype)),
            "MAP" => format!(
                "MAP<{}, {}>",
                inner(&self.map_key_type),
                inner(&self.map_value_type)
            ),
            "STRUCT" => format!(
                "STRUCT<{}>",
                self.sub_schemas
                    .iter()
                    .map(|f| format!("{}: {}", f.name.as_deref().unwrap_or("?"), f.type_name()))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            "DECIMAL" => match (self.precision, self.scale) {
                (Some(p), Some(s)) => format!("DECIMAL({p}, {s})"),
                _ => "DECIMAL".into(),
            },
            other => other.to_owned(),
        }
    }
}

impl Foundry {
    pub async fn children(&self, folder: &Entry, token: Option<&str>) -> Result<Page<Entry>> {
        let suffix = token
            .map(|t| format!("&pageToken={}", url_escape(t)))
            .unwrap_or_default();
        let (mut items, next) = match folder.kind {
            EntryKind::Datasets => {
                let page: Listed<Space> = self
                    .json(self.request(
                        Method::GET,
                        &format!("filesystem/spaces?preview=true&pageSize=500{suffix}"),
                    ))
                    .await?;
                let items = page
                    .data
                    .into_iter()
                    .map(|space| Entry {
                        name: space.display_name,
                        path: space.path,
                        id: space.rid,
                        kind: EntryKind::Space,
                    })
                    .collect::<Vec<_>>();
                (items, page.next_page_token)
            }
            EntryKind::Ontologies | EntryKind::Ontology => {
                let path = if folder.kind == EntryKind::Ontologies {
                    "ontologies".to_owned()
                } else {
                    format!(
                        "ontologies/{}/objectTypes?pageSize=100{suffix}",
                        url_escape(&folder.id)
                    )
                };
                let page: Listed<Named> = self.json(self.request(Method::GET, &path)).await?;
                let items = page
                    .data
                    .into_iter()
                    .map(|item| {
                        if folder.kind == EntryKind::Ontologies {
                            Entry {
                                name: item.display_name,
                                path: format!("ontology:{}", item.rid),
                                id: item.rid,
                                kind: EntryKind::Ontology,
                            }
                        } else {
                            item.object(&folder.path)
                        }
                    })
                    .collect();
                (items, page.next_page_token)
            }
            EntryKind::Space | EntryKind::Project | EntryKind::Folder => {
                let path = format!(
                    "filesystem/folders/{}/children?preview=true&pageSize=500{suffix}",
                    url_escape(&folder.id)
                );
                let page: Listed<Resource> = self.json(self.request(Method::GET, &path)).await?;
                let items = page
                    .data
                    .into_iter()
                    .filter(|r| r.trash_status.as_deref().is_none_or(|s| s == "NOT_TRASHED"))
                    .map(Entry::from)
                    .filter(|entry| entry.kind != EntryKind::Other)
                    .map(|mut entry| {
                        if folder.kind == EntryKind::Space && entry.kind == EntryKind::Folder {
                            entry.kind = EntryKind::Project;
                        }
                        entry
                    })
                    .collect();
                (items, page.next_page_token)
            }
            _ => bail!("{} isn’t a folder.", folder.path),
        };
        items.sort_by_cached_key(Entry::sort_key);
        Ok(Page {
            items,
            next_page_token: next.filter(|t| !t.is_empty()),
        })
    }

    pub async fn resource(&self, path: &str) -> Result<Entry> {
        let path = path.trim().trim_end_matches('/');
        if let Some(root) = roots().into_iter().find(|e| e.path == path) {
            return Ok(root);
        }
        if let Some(rid) = path.strip_prefix("ontology:") {
            if let Some((ontology, _)) = path.split_once('/') {
                let object: Named = self
                    .json(self.request(Method::GET, &object_path(path)?))
                    .await?;
                return Ok(object.object(ontology));
            }
            return Ok(Entry {
                name: rid.into(),
                id: rid.into(),
                path: path.into(),
                kind: EntryKind::Ontology,
            });
        }
        let path = format!("/{}", path.trim_start_matches('/'));
        if !path[1..].contains('/') {
            let mut token = None;
            loop {
                let page = self.children(&roots()[0], token.as_deref()).await?;
                if let Some(space) = page.items.into_iter().find(|s| s.path == path) {
                    return Ok(space);
                }
                token = page.next_page_token;
                if token.is_none() {
                    break;
                }
            }
        }
        let resource: Resource = self
            .json(self.request(
                Method::GET,
                &format!(
                    "filesystem/resources/getByPath?path={}&preview=true",
                    url_escape(&path)
                ),
            ))
            .await?;
        ensure!(
            resource
                .trash_status
                .as_deref()
                .is_none_or(|s| s == "NOT_TRASHED"),
            "This resource is in the trash."
        );
        Ok(resource.into())
    }

    pub async fn columns(&self, table: &Entry) -> Result<Vec<Column>> {
        match table.kind {
            EntryKind::ObjectType => {
                let object: ObjectType = self
                    .json(self.request(Method::GET, &object_path(&table.path)?))
                    .await?;
                Ok(object
                    .properties
                    .into_iter()
                    .map(|(name, prop)| Column {
                        name,
                        data_type: property_type(&prop.data_type),
                        nullable: None,
                    })
                    .collect())
            }
            EntryKind::Dataset => self.dataset_columns(table).await,
            EntryKind::VirtualTable => self.queried_columns(table).await,
            _ => bail!("{} isn’t a table.", table.path),
        }
    }

    async fn queried_columns(&self, table: &Entry) -> Result<Vec<Column>> {
        let reply = self
            .query(Query {
                sql: format!("SELECT * FROM {} LIMIT 0", table.table()),
                ..Query::default()
            })
            .await?;
        Ok(reply
            .schema
            .fields()
            .iter()
            .map(|field| Column {
                name: field.name().clone(),
                data_type: sql_type(field.data_type()),
                nullable: Some(field.is_nullable()),
            })
            .collect())
    }

    async fn dataset_columns(&self, dataset: &Entry) -> Result<Vec<Column>> {
        let reply: SchemaReply = self
            .json(self.request(
                Method::GET,
                &format!(
                    "datasets/{}/getSchema?preview=true",
                    url_escape(&dataset.id)
                ),
            ))
            .await?;
        Ok(reply
            .schema
            .map(|fields| {
                fields
                    .field_schema_list
                    .iter()
                    .map(|field| Column {
                        name: field.name.clone().unwrap_or_default(),
                        data_type: field.type_name(),
                        nullable: Some(field.nullable),
                    })
                    .collect()
            })
            .unwrap_or_default())
    }
}
