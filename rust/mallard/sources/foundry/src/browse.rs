use anyhow::{Result, bail, ensure};
use reqwest::Method;
use serde::Deserialize;
use std::collections::BTreeMap;

use mallard_source::{
    Query,
    browse::{Column, Entry, EntryKind, Page, SchemaCache},
    sql_type,
};

use super::{Foundry, cache::Cache, url_escape};

type PageKey = (String, String, Option<String>);

fn page_key(folder: &Entry, token: Option<&str>) -> PageKey {
    (
        folder.path.clone(),
        folder.id.clone(),
        token.map(str::to_owned),
    )
}

#[derive(Default)]
pub(super) struct Metadata {
    pages: Cache<PageKey, Page<Entry>, 64>,
    paths: Cache<String, Entry, 256>,
    schemas: Cache<(String, String), Vec<Column>, 256>,
    objects: Cache<String, (Entry, Vec<Column>), 128>,
}

impl Metadata {
    pub fn schema_cache(&self) -> SchemaCache {
        let tables = self.schemas.usage();
        let objects = self.objects.usage();
        SchemaCache {
            entries: tables.entries + objects.entries,
            hits: tables.hits + objects.hits,
        }
    }

    pub fn clear(&self) {
        self.pages.clear();
        self.paths.clear();
        self.schemas.clear();
        self.objects.clear();
    }
}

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
    #[serde(flatten)]
    name: Named,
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
    pub async fn check(&self) -> Result<()> {
        let spaces = &roots()[0];
        self.metadata.pages.remove(&page_key(spaces, None));
        self.children(spaces, None).await.map(drop)
    }

    pub async fn children(&self, folder: &Entry, token: Option<&str>) -> Result<Page<Entry>> {
        self.metadata
            .pages
            .get(page_key(folder, token), self.list(folder, token))
            .await
    }

    async fn list(&self, folder: &Entry, token: Option<&str>) -> Result<Page<Entry>> {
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
                    token.map_or_else(
                        || "ontologies".to_owned(),
                        |t| format!("ontologies?pageToken={}", url_escape(t)),
                    )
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
            if path.contains('/') {
                return Ok(self.object(path).await?.0);
            }
            return Ok(Entry {
                name: rid.into(),
                id: rid.into(),
                path: path.into(),
                kind: EntryKind::Ontology,
            });
        }
        let path = format!("/{}", path.trim_start_matches('/'));
        if let Some(entry) = self
            .metadata
            .pages
            .find(|page| page.items.iter().find(|entry| entry.path == path).cloned())
        {
            return Ok(entry);
        }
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
        self.metadata
            .paths
            .get(path.clone(), self.by_path(&path))
            .await
    }

    async fn by_path(&self, path: &str) -> Result<Entry> {
        let resource: Resource = self
            .json(self.request(
                Method::GET,
                &format!(
                    "filesystem/resources/getByPath?path={}&preview=true",
                    url_escape(path)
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

    async fn object(&self, path: &str) -> Result<(Entry, Vec<Column>)> {
        self.metadata
            .objects
            .get(path.to_owned(), async {
                let Some((rid, object)) = path
                    .strip_prefix("ontology:")
                    .and_then(|s| s.split_once('/'))
                else {
                    bail!("Expected an ontology and object type.")
                };
                let endpoint = format!(
                    "ontologies/{}/objectTypes/{}",
                    url_escape(rid),
                    url_escape(object)
                );
                let object: ObjectType = self.json(self.request(Method::GET, &endpoint)).await?;
                let columns = object
                    .properties
                    .into_iter()
                    .map(|(name, prop)| Column {
                        name,
                        data_type: property_type(&prop.data_type),
                        nullable: None,
                    })
                    .collect();
                Ok((object.name.object(&format!("ontology:{rid}")), columns))
            })
            .await
    }

    pub async fn columns(&self, table: &Entry) -> Result<Vec<Column>> {
        if table.kind == EntryKind::ObjectType {
            return Ok(self.object(&table.path).await?.1);
        }
        self.metadata
            .schemas
            .get((table.id.clone(), table.path.clone()), async {
                match table.kind {
                    EntryKind::Dataset => self.dataset_columns(table).await,
                    EntryKind::VirtualTable => self.queried_columns(table).await,
                    _ => bail!("{} isn’t a table.", table.path),
                }
            })
            .await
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
