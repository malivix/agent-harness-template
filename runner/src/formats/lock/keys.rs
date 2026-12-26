//! The `Keys` type.

use std::collections::HashMap;

use super::super::LockedPackage;
use crate::engine::answer::Reason;

/// Finds a package by its name, by name and version, or by all three with the source. A lock file
/// writes as much as it needs to be clear. One lookup each, however many packages share a name.
pub(super) struct Keys {
    /// `None` for a key that several packages have.
    all: HashMap<String, Option<u32>>,
}

impl Keys {
    pub(super) fn new(packages: &[LockedPackage]) -> Self {
        let mut own = Self {
            all: HashMap::new(),
        };
        for (at, package) in (0_u32..).zip(packages) {
            let source = package.source.as_deref().unwrap_or_default();
            own.add(key(&package.name, None, None), at);
            own.add(key(&package.name, Some(&package.version), None), at);
            own.add(key(&package.name, Some(&package.version), Some(source)), at);
        }
        own
    }

    fn add(&mut self, key: String, at: u32) {
        let entry = self.all.entry(key);
        entry.and_modify(|kept| *kept = None).or_insert(Some(at));
    }

    /// The only package that fits. A lock file that does not name one is not understood.
    pub(super) fn find(
        &self,
        name: &str,
        version: Option<&str>,
        source: Option<&str>,
    ) -> Result<u32, Reason> {
        let one = |key: &str| self.all.get(key).copied().flatten();
        let found = one(&key(name, version, source));
        // A package of the project has no source to write, also when another one has its version.
        let own = || one(&key(name, version, Some("")));
        found.or_else(own).ok_or(Reason::UnknownForm)
    }
}

fn key(name: &str, version: Option<&str>, source: Option<&str>) -> String {
    let parts = [Some(name), version, source];
    parts.into_iter().flatten().collect::<Vec<_>>().join("\n")
}
