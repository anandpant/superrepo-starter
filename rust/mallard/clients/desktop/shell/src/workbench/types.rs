use anyhow::bail;
use arrow_schema::{DataType, Field, TimeUnit};
pub use mallard_source::SQL_TYPE_KEY;

pub fn display_type(field: &Field) -> String {
    field
        .metadata()
        .get(SQL_TYPE_KEY)
        .cloned()
        .unwrap_or_else(|| {
            duck_type(field.data_type()).unwrap_or_else(|_| field.data_type().to_string())
        })
}

pub fn ident(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

pub fn duck_type(t: &DataType) -> anyhow::Result<String> {
    Ok(match t {
        DataType::Null => "INTEGER".into(),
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
        DataType::Binary
        | DataType::LargeBinary
        | DataType::BinaryView
        | DataType::FixedSizeBinary(_) => "BLOB".into(),
        DataType::Date32 | DataType::Date64 => "DATE".into(),
        DataType::Time64(TimeUnit::Nanosecond) => "TIME_NS".into(),
        DataType::Time32(_) | DataType::Time64(_) => "TIME".into(),
        DataType::Timestamp(_, Some(_)) => "TIMESTAMPTZ".into(),
        DataType::Timestamp(unit, None) => match unit {
            TimeUnit::Second => "TIMESTAMP_S",
            TimeUnit::Millisecond => "TIMESTAMP_MS",
            TimeUnit::Microsecond => "TIMESTAMP",
            TimeUnit::Nanosecond => "TIMESTAMP_NS",
        }
        .into(),
        DataType::Decimal128(p, s) | DataType::Decimal256(p, s) => format!("DECIMAL({p},{s})"),
        DataType::Interval(_) => "INTERVAL".into(),
        DataType::List(f)
        | DataType::LargeList(f)
        | DataType::ListView(f)
        | DataType::LargeListView(f) => {
            format!("{}[]", duck_type(f.data_type())?)
        }
        DataType::FixedSizeList(f, n) => format!("{}[{n}]", duck_type(f.data_type())?),
        DataType::Struct(fields) => {
            let parts: anyhow::Result<Vec<String>> = fields
                .iter()
                .map(|f| Ok(format!("{} {}", ident(f.name()), duck_type(f.data_type())?)))
                .collect();
            format!("STRUCT({})", parts?.join(", "))
        }
        DataType::Map(entries, _) => match entries.data_type() {
            DataType::Struct(kv) if kv.len() == 2 => {
                format!(
                    "MAP({}, {})",
                    duck_type(kv[0].data_type())?,
                    duck_type(kv[1].data_type())?
                )
            }
            other => bail!("unexpected map entries {other}"),
        },
        DataType::Dictionary(_, values) => duck_type(values)?,
        other => bail!("can't load {other} locally"),
    })
}
