//! A teams document as JSON reads it, before its teams are checked. Each
//! entry keeps every key it gives, so that a key given twice is refused
//! where serde_json's own map reading would keep the last.

use serde::Deserialize;
use serde::de::{Deserializer, IgnoredAny, MapAccess, SeqAccess, Visitor};
use serde_json::Value;
use std::collections::BTreeMap;
use std::fmt;

/// A teams document as JSON reads it.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Raw {
    #[serde(deserialize_with = "once_each")]
    pub(super) teams: BTreeMap<String, RawEntry>,
}

/// One team's entry as JSON reads it: an object's keys and values in the
/// order given, each repeated key kept, or anything else.
pub(super) enum RawEntry {
    Object(Vec<(String, Value)>),
    Other,
}

impl<'de> Deserialize<'de> for RawEntry {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Fields;

        impl<'de> Visitor<'de> for Fields {
            type Value = RawEntry;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a team's entry")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<RawEntry, A::Error> {
                let mut fields = Vec::new();
                while let Some(field) = map.next_entry::<String, Value>()? {
                    fields.push(field);
                }
                Ok(RawEntry::Object(fields))
            }

            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<RawEntry, A::Error> {
                while seq.next_element::<IgnoredAny>()?.is_some() {}
                Ok(RawEntry::Other)
            }

            fn visit_bool<E>(self, _: bool) -> Result<RawEntry, E> {
                Ok(RawEntry::Other)
            }

            fn visit_i64<E>(self, _: i64) -> Result<RawEntry, E> {
                Ok(RawEntry::Other)
            }

            fn visit_u64<E>(self, _: u64) -> Result<RawEntry, E> {
                Ok(RawEntry::Other)
            }

            fn visit_f64<E>(self, _: f64) -> Result<RawEntry, E> {
                Ok(RawEntry::Other)
            }

            fn visit_str<E>(self, _: &str) -> Result<RawEntry, E> {
                Ok(RawEntry::Other)
            }

            fn visit_unit<E>(self) -> Result<RawEntry, E> {
                Ok(RawEntry::Other)
            }
        }

        deserializer.deserialize_any(Fields)
    }
}

/// The `teams` map, refusing a team named twice, which serde_json's own map
/// reading would settle by keeping the last list.
fn once_each<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<BTreeMap<String, RawEntry>, D::Error> {
    struct OnceEach;

    impl<'de> Visitor<'de> for OnceEach {
        type Value = BTreeMap<String, RawEntry>;

        fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
            formatter.write_str("a map from each team's name, once, to its entry")
        }

        fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
            let mut teams = BTreeMap::new();
            while let Some((name, entry)) = map.next_entry::<String, RawEntry>()? {
                if teams.insert(name, entry).is_some() {
                    return Err(serde::de::Error::custom("a team is named twice"));
                }
            }
            Ok(teams)
        }
    }

    deserializer.deserialize_map(OnceEach)
}
