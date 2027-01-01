//! A report can only answer the ordered pair named by its two input hashes.
use super::{BTreeMap, Checked, Reason, Version, View};
use crate::measures::tool_reports::{completed, whole_number};

#[derive(Default)]
pub(super) struct Reports<'a> {
    answers: BTreeMap<(&'a str, &'a str, &'a str), Checked<bool>>,
}

impl<'a> Reports<'a> {
    pub(super) fn read(view: &View<'a>) -> Checked<Self> {
        let mut result = Self::default();
        for fact in completed(view, "tool_reports", "type-and-lint-findings")? {
            if fact.unit.as_deref() != Some("schema-pair") {
                continue;
            }
            let Some(name) = fact.name.as_deref() else {
                continue;
            };
            let mut parts = name.splitn(5, ':');
            let (Some(tool), Some(writer), Some(reader), Some(state), None) = (
                parts.next(),
                parts.next(),
                parts.next(),
                parts.next(),
                parts.next(),
            ) else {
                continue;
            };
            let key = (tool, writer, reader);
            let decision = match (tool, state, whole_number(fact.value)) {
                ("avro-1.12.1", "compatible", Some(1)) => Ok(true),
                ("avro-1.12.1" | "jsonschema-4.25.1", "incompatible", Some(1)) => Ok(false),
                _ => Err(Reason::UnknownForm),
            };
            result
                .answers
                .entry(key)
                .and_modify(|v| *v = Err(Reason::UnknownForm))
                .or_insert(decision);
        }
        Ok(result)
    }

    pub(super) fn pair(
        &self,
        tool: &str,
        writer: &Version<'_>,
        reader: &Version<'_>,
    ) -> Checked<Option<bool>> {
        self.answers
            .get(&(tool, &writer.digest, &reader.digest))
            .copied()
            .transpose()
    }
}
