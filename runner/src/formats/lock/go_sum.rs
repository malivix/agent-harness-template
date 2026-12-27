//! Reads `go.sum` (<https://go.dev/ref/mod#go-sum-files>).

use super::super::LockedPackage;
use super::REGISTRY;
use crate::engine::answer::Reason;

/// The modules whose content has a hash. A line for a `go.mod` alone is no package: Go read that
/// file to choose versions, and need not use the module.
pub(super) fn read(text: &str) -> Result<Vec<LockedPackage>, Reason> {
    let mut packages = Vec::new();
    for (line, whole) in (1_u32..).zip(text.lines()) {
        let words: Vec<&str> = whole.split_whitespace().collect();
        let [name, version, _] = words[..] else {
            if words.is_empty() {
                continue;
            }
            return Err(Reason::UnknownForm);
        };
        if version.ends_with("/go.mod") {
            continue;
        }
        packages.push(LockedPackage {
            name: name.to_owned(),
            version: version.to_owned(),
            source: Some(REGISTRY.to_owned()),
            needs: None,
            line,
        });
    }
    Ok(packages)
}
