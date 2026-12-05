use std::fmt;

use anyhow::{Result, ensure};
use schemars::JsonSchema;
use serde::{
    Deserialize, Deserializer,
    de::{self, IntoDeserializer, SeqAccess, value::SeqAccessDeserializer},
};
use strum::{Display, VariantArray};

/// Where sessions come from, for ordering the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema, Display, VariantArray)]
#[serde(rename_all = "lowercase")]
#[strum(serialize_all = "lowercase")]
pub enum SortSource {
    /// Sessions running in Rex, configured or not.
    Running,
    /// `[[session]]`s that aren't running.
    Config,
    /// zoxide directories without a session.
    Zoxide,
}

/// One source, or several merged into one group ordered by zoxide rank.
#[derive(Debug, Clone, PartialEq, Eq, JsonSchema)]
#[schemars(untagged)]
pub enum SortGroup {
    One(SortSource),
    Merged(Vec<SortSource>),
}

/// A source name, or an array of them; an unknown name is an error that lists the known ones.
impl<'de> Deserialize<'de> for SortGroup {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Visitor;

        impl<'de> de::Visitor<'de> for Visitor {
            type Value = SortGroup;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a source, `running`, `config` or `zoxide`, or an array of sources")
            }

            fn visit_str<E: de::Error>(self, source: &str) -> Result<SortGroup, E> {
                SortSource::deserialize(source.into_deserializer()).map(SortGroup::One)
            }

            fn visit_seq<A: SeqAccess<'de>>(self, sources: A) -> Result<SortGroup, A::Error> {
                Vec::deserialize(SeqAccessDeserializer::new(sources)).map(SortGroup::Merged)
            }
        }

        deserializer.deserialize_any(Visitor)
    }
}

impl SortGroup {
    fn sources(&self) -> &[SortSource] {
        match self {
            SortGroup::One(source) => std::slice::from_ref(source),
            SortGroup::Merged(sources) => sources,
        }
    }
}

/// The order of the list's groups; sources it leaves out follow in the default order, `running`,
/// `config`, `zoxide`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(transparent)]
pub struct SortOrder(Vec<SortGroup>);

impl SortOrder {
    /// The index of the group `source` sorts in, and whether that group merges several sources.
    ///
    /// ```
    /// # use resh::config::{SortOrder, SortSource};
    /// let order: SortOrder = serde_json::from_str(r#"["zoxide", ["running", "config"]]"#).unwrap();
    /// assert_eq!(order.group(SortSource::Zoxide), (0, false));
    /// assert_eq!(order.group(SortSource::Config), (1, true));
    /// ```
    pub fn group(&self, source: SortSource) -> (usize, bool) {
        match self.0.iter().position(|g| g.sources().contains(&source)) {
            Some(i) => (i, self.0[i].sources().len() > 1),
            None => {
                let missing_before =
                    SortSource::VARIANTS.iter().take_while(|&&s| s != source).filter(|&&s| !self.contains(s)).count();
                (self.0.len() + missing_before, false)
            },
        }
    }

    /// Fails when a group is empty or a source is listed twice.
    pub(super) fn validate(&self) -> Result<()> {
        ensure!(self.0.iter().all(|g| !g.sources().is_empty()), "sort_order has an empty group");
        for &source in SortSource::VARIANTS {
            let listed = self.0.iter().flat_map(SortGroup::sources).filter(|&&s| s == source).count();
            ensure!(listed <= 1, "sort_order lists `{source}` more than once");
        }
        Ok(())
    }

    fn contains(&self, source: SortSource) -> bool {
        self.0.iter().any(|g| g.sources().contains(&source))
    }
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::{SortSource::*, *};

    fn order(json: &str) -> SortOrder {
        serde_json::from_str(json).unwrap()
    }

    #[rstest]
    #[case::default("[]", [(0, false), (1, false), (2, false)])]
    #[case::left_out_follow_in_default_order(r#"["zoxide"]"#, [(1, false), (2, false), (0, false)])]
    fn each_source_sorts_in_its_group(#[case] json: &str, #[case] groups: [(usize, bool); 3]) {
        let order = order(json);

        assert_eq!([Running, Config, Zoxide].map(|s| order.group(s)), groups);
    }

    #[rstest]
    #[case::empty_group(r#"["running", []]"#, "sort_order has an empty group")]
    #[case::listed_twice(r#"["config", ["config", "zoxide"]]"#, "sort_order lists `config` more than once")]
    fn invalid_orders_are_rejected(#[case] json: &str, #[case] message: &str) {
        assert_eq!(order(json).validate().unwrap_err().to_string(), message);
    }
}
