use serde::Serialize;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SchemaCache {
    pub entries: usize,
    pub hits: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum EntryKind {
    Datasets,
    Ontologies,
    Ontology,
    ObjectType,
    Space,
    Project,
    Folder,
    Dataset,
    VirtualTable,
    Other,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub name: String,
    pub path: String,
    #[serde(skip)]
    pub id: String,
    pub kind: EntryKind,
}

impl Entry {
    pub fn is_table(&self) -> bool {
        matches!(
            self.kind,
            EntryKind::Dataset | EntryKind::VirtualTable | EntryKind::ObjectType
        )
    }

    pub fn table(&self) -> String {
        let name = if self.kind == EntryKind::ObjectType {
            &self.id
        } else {
            &self.path
        };
        format!("`{}`", name.replace('`', "``"))
    }

    pub fn sort_key(&self) -> (bool, String) {
        (self.is_table(), self.name.to_lowercase())
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Column {
    pub name: String,
    #[serde(rename = "type")]
    pub data_type: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub nullable: Option<bool>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Page<T> {
    pub items: Vec<T>,
    pub next_page_token: Option<String>,
}
