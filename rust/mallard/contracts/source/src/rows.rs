use anyhow::{Result, ensure};
use arrow_json::writer::{EncoderOptions, make_encoder};
use arrow_schema::DataType;
use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;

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
        let options = EncoderOptions::default().with_explicit_nulls(true);
        let mut rows = Vec::new();
        let mut bytes = 2;
        let mut buffer = Vec::new();
        'batches: for batch in &self.batches {
            if rows.len() == max_rows {
                break;
            }
            let fields = self.schema.fields();
            ensure!(
                batch.num_columns() == fields.len(),
                "Unexpected number of columns"
            );
            let mut columns = batch
                .columns()
                .iter()
                .zip(fields)
                .map(|(array, field)| {
                    ensure!(
                        array.data_type() == field.data_type(),
                        "Unexpected type for {}",
                        field.name()
                    );
                    Ok(make_encoder(field, array.as_ref(), &options)?)
                })
                .collect::<Result<Vec<_>>>()?;
            for i in 0..batch.num_rows().min(max_rows - rows.len()) {
                bytes += 2 + columns.len().saturating_sub(1) + usize::from(!rows.is_empty());
                if bytes > max_bytes {
                    break 'batches;
                }
                let mut row = Vec::with_capacity(columns.len());
                for column in &mut columns {
                    buffer.clear();
                    if column.is_null(i) {
                        buffer.extend_from_slice(b"null");
                    } else {
                        column.encode(i, &mut buffer);
                    }
                    bytes += buffer.len();
                    if bytes > max_bytes {
                        break 'batches;
                    }
                    row.push(serde_json::from_slice(&buffer)?);
                }
                rows.push(row);
            }
        }
        Ok(Limited {
            cut: rows.len() < self.rows(),
            rows: ResultRows {
                columns: self.columns(),
                rows,
            },
        })
    }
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
#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use arrow_array::{
        ArrayRef, Decimal128Array, Int32Array, RecordBatch, StringArray, StructArray,
    };
    use arrow_schema::{DataType, Field};

    use super::*;

    fn reply(batches: Vec<RecordBatch>) -> Reply {
        Reply {
            schema: batches[0].schema(),
            batches,
            meta: Default::default(),
        }
    }

    #[test]
    fn decimal_digits_survive_sliced_batches_and_duplicate_names() -> Result<()> {
        let amounts =
            Decimal128Array::from(vec![Some(0), Some(12_345_678_901_234_567_890_123), None])
                .with_precision_and_scale(38, 2)?;
        let batch = RecordBatch::try_from_iter([
            ("value", Arc::new(amounts) as ArrayRef),
            (
                "value",
                Arc::new(Int32Array::from(vec![1, 2, 3])) as ArrayRef,
            ),
        ])?;
        let result = reply(vec![batch.slice(1, 2)]).json_rows(2, usize::MAX)?;
        assert_eq!(
            serde_json::to_string(&result.rows.rows)?,
            "[[123456789012345678901.23,2],[null,3]]"
        );
        assert!(!result.cut);
        Ok(())
    }

    #[test]
    fn limits_count_the_encoded_array_and_only_cut_if_rows_remain() -> Result<()> {
        let values = StringArray::from(vec![Some("é\\\""), None]);
        let batch = RecordBatch::try_from_iter([("text", Arc::new(values) as ArrayRef)])?;
        let empty = batch.slice(0, 0);
        let all = reply(vec![
            batch.slice(0, 1),
            empty.clone(),
            batch.slice(1, 1),
            empty,
        ]);
        let first = serde_json::to_string(&[["é\\\""]])?;
        let both = serde_json::to_string(&[[Some("é\\\"")], [None]])?;
        for (max_rows, max_bytes, expected, cut) in [
            (0, both.len(), "[]", true),
            (1, both.len(), first.as_str(), true),
            (2, first.len() - 1, "[]", true),
            (2, first.len(), first.as_str(), true),
            (2, both.len() - 1, first.as_str(), true),
            (2, both.len(), both.as_str(), false),
        ] {
            let limited = all.json_rows(max_rows, max_bytes)?;
            assert_eq!(serde_json::to_string(&limited.rows.rows)?, expected);
            assert_eq!(limited.cut, cut);
        }
        Ok(())
    }

    #[test]
    fn nested_nulls_remain_explicit() -> Result<()> {
        let nested = StructArray::from(vec![(
            Arc::new(Field::new("inner", DataType::Int32, true)),
            Arc::new(Int32Array::from(vec![None, Some(4)])) as ArrayRef,
        )]);
        let batch = RecordBatch::try_from_iter([("nested", Arc::new(nested) as ArrayRef)])?;
        let result = reply(vec![batch]).json_rows(2, 1024)?;
        assert_eq!(
            serde_json::to_string(&result.rows.rows)?,
            r#"[[{"inner":null}],[{"inner":4}]]"#
        );
        Ok(())
    }
}
