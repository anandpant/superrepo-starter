use std::fmt;

use serde::{
    Deserialize, Deserializer, Serialize, Serializer,
    de::{self, MapAccess, Visitor},
    ser::SerializeMap as _,
};

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Location {
    kind: String,
    address: String,
}

impl Location {
    pub fn new(kind: impl Into<String>, address: impl Into<String>) -> Self {
        Self {
            kind: kind.into(),
            address: address.into(),
        }
    }

    pub fn kind(&self) -> &str {
        &self.kind
    }

    pub fn address(&self) -> &str {
        &self.address
    }

    pub fn is(&self, kind: &str) -> bool {
        self.kind == kind
    }
}

impl Serialize for Location {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(Some(1))?;
        map.serialize_entry(&self.kind, &self.address)?;
        map.end()
    }
}

impl<'de> Deserialize<'de> for Location {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct One;

        impl<'de> Visitor<'de> for One {
            type Value = Location;

            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("an object with one source kind and its address")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Location, A::Error> {
                let (kind, address): (String, String) = map
                    .next_entry()?
                    .ok_or_else(|| de::Error::invalid_length(0, &self))?;
                if map.next_key::<de::IgnoredAny>()?.is_some() {
                    return Err(de::Error::invalid_length(2, &self));
                }
                Ok(Location { kind, address })
            }
        }

        deserializer.deserialize_map(One)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_location_keeps_its_stored_kind_and_address() {
        for stored in [
            r#"{"lake":"http://localhost:8480"}"#,
            r#"{"duckDbFile":"/data/shop.duckdb"}"#,
            r#"{"foundry":"https://stack.example"}"#,
            r#"{"somethingNew":"opaque address"}"#,
        ] {
            let location: Location = serde_json::from_str(stored).unwrap();
            assert_eq!(serde_json::to_string(&location).unwrap(), stored);
        }
        let lake: Location = serde_json::from_str(r#"{"lake":"http://h"}"#).unwrap();
        assert_eq!((lake.kind(), lake.address()), ("lake", "http://h"));
        assert!(serde_json::from_str::<Location>(r#"{"a":"x","b":"y"}"#).is_err());
        assert!(serde_json::from_str::<Location>("{}").is_err());
    }
}
