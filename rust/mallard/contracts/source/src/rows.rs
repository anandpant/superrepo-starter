use std::sync::Arc;

use anyhow::{Context as _, Result};
use arrow_array::RecordBatch;
use arrow_json::{WriterBuilder, writer::LineDelimited};
use arrow_schema::{DataType, Field, Schema};
use serde::{Deserialize, Serialize};
use serde_json::value::{RawValue, to_raw_value};

use crate::Reply;

pub const SQL_TYPE_KEY: &str = "mallard:sql_type";

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct ResultColumn {
    pub name: String,
    #[serde(rename = "type")]
    pub data_type: Option<String>,
}

pub type ResultRow = Vec<Box<RawValue>>;

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct ResultRows {
    pub columns: Vec<ResultColumn>,
    pub rows: Vec<ResultRow>,
}

pub struct Limited {
    pub rows: ResultRows,
    pub cut: bool,
}

impl Reply {
    pub fn columns(&self) -> Vec<ResultColumn> {
        self.schema
            .fields()
            .iter()
            .map(|field| ResultColumn {
                name: field.name().clone(),
                data_type: Some(
                    field
                        .metadata()
                        .get(SQL_TYPE_KEY)
                        .cloned()
                        .unwrap_or_else(|| sql_type(field.data_type())),
                ),
            })
            .collect()
    }

    pub fn json_rows(&self, max_rows: usize, max_bytes: usize) -> Result<Limited> {
        let mut rows: Vec<ResultRow> = Vec::new();
        let mut bytes = 2;
        let mut cut = false;
        'batches: for batch in &self.batches {
            let columns = batch
                .columns()
                .iter()
                .zip(self.schema.fields())
                .map(|(array, field)| column(field, array.clone(), batch.num_rows()))
                .collect::<Result<Vec<_>>>()?;
            for i in 0..batch.num_rows() {
                if rows.len() == max_rows {
                    cut = true;
                    break 'batches;
                }
                let row: ResultRow = columns.iter().map(|cells| cells[i].clone()).collect();
                let size = serde_json::to_string(&row)?.len() + usize::from(!rows.is_empty());
                if bytes + size > max_bytes {
                    cut = true;
                    break 'batches;
                }
                bytes += size;
                rows.push(row);
            }
        }
        Ok(Limited {
            rows: ResultRows {
                columns: self.columns(),
                rows,
            },
            cut,
        })
    }
}

fn column(field: &Field, array: arrow_array::ArrayRef, len: usize) -> Result<Vec<Box<RawValue>>> {
    let field = Field::new("v", field.data_type().clone(), true);
    let batch = RecordBatch::try_new(Arc::new(Schema::new(vec![field])), vec![array])?;
    let mut writer = WriterBuilder::new()
        .with_explicit_nulls(true)
        .build::<_, LineDelimited>(Vec::new());
    writer.write(&batch)?;
    writer.finish()?;
    let out = writer.into_inner();
    let cells = out
        .split(|b| *b == b'\n')
        .filter(|line| !line.is_empty())
        .map(|line| {
            let mut object: serde_json::Map<String, serde_json::Value> =
                serde_json::from_slice(line)?;
            Ok(to_raw_value(
                &object.remove("v").context("a JSON row lost its value")?,
            )?)
        })
        .collect::<Result<Vec<_>>>()?;
    anyhow::ensure!(cells.len() == len, "a JSON column lost rows");
    Ok(cells)
}

pub fn sql_type(data_type: &DataType) -> String {
    match data_type {
        DataType::Null => "NULL".into(),
        DataType::Boolean => "BOOLEAN".into(),
        DataType::Int8 => "TINYINT".into(),
        DataType::Int16 => "SMALLINT".into(),
        DataType::Int32 => "INTEGER".into(),
        DataType::Int64 => "BIGINT".into(),
        DataType::UInt8 => "UTINYINT".into(),
        DataType::UInt16 => "USMALLINT".into(),
        DataType::UInt32 => "UINTEGER".into(),
        DataType::UInt64 => "UBIGINT".into(),
        DataType::Float16 | DataType::Float32 => "FLOAT".into(),
        DataType::Float64 => "DOUBLE".into(),
        DataType::Utf8 | DataType::LargeUtf8 | DataType::Utf8View => "VARCHAR".into(),
        DataType::Binary | DataType::LargeBinary | DataType::BinaryView => "BLOB".into(),
        DataType::Date32 | DataType::Date64 => "DATE".into(),
        DataType::Time32(_) | DataType::Time64(_) => "TIME".into(),
        DataType::Timestamp(_, None) => "TIMESTAMP".into(),
        DataType::Timestamp(_, Some(_)) => "TIMESTAMP WITH TIME ZONE".into(),
        DataType::Decimal128(p, s) | DataType::Decimal256(p, s) => format!("DECIMAL({p}, {s})"),
        DataType::List(f) | DataType::LargeList(f) | DataType::FixedSizeList(f, _) => {
            format!("{}[]", sql_type(f.data_type()))
        }
        DataType::Struct(fields) => format!(
            "STRUCT({})",
            fields
                .iter()
                .map(|f| format!("{} {}", f.name(), sql_type(f.data_type())))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        DataType::Map(entries, _) => match entries.data_type() {
            DataType::Struct(kv) if kv.len() == 2 => format!(
                "MAP({}, {})",
                sql_type(kv[0].data_type()),
                sql_type(kv[1].data_type())
            ),
            _ => "MAP".into(),
        },
        other => other.to_string(),
    }
}
