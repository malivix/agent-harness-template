//! One logical store in a disposable record deletion test.
use super::{Declared, service_label};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};

/// A required read and an optional existing retention reason.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct ErasureStore {
    /// Public label, never a connection string.
    pub name: String,
    /// Retention requires the same reason in the change and all merge bases.
    pub retain: Option<String>,
}

impl ErasureStore {
    pub(super) fn valid(stores: &[Self]) -> bool {
        let mut names = BTreeSet::new();
        stores.iter().all(|s| {
            service_label(&s.name)
                && names.insert(&s.name)
                && s.retain.as_deref().is_none_or(service_label)
        })
    }

    pub(super) fn merge(head: &[Self], bases: &[Declared]) -> Vec<Self> {
        // Every revision must name the same exception. Missing stores still need a read.
        let mut union = BTreeMap::new();
        let all = bases
            .iter()
            .map(|b| b.erasure_stores.as_slice())
            .chain([head]);
        for s in all.flatten() {
            let (n, reason) = union.entry(&s.name).or_insert((0, s.retain.as_deref()));
            *n += 1;
            if *reason != s.retain.as_deref() {
                *reason = None;
            }
        }
        union
            .into_iter()
            .map(|(name, (n, reason))| Self {
                name: name.clone(),
                retain: if !bases.is_empty() && n == bases.len() + 1 {
                    reason.map(str::to_owned)
                } else {
                    None
                },
            })
            .collect()
    }
}
