//! A build step names its project inputs, never a command to execute.
use serde::Deserialize;

/// The input set for one build step.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BuildInput {
    /// Stable identifier for the step.
    pub step: String,
    /// Sorted, distinct files relative to the project root.
    pub inputs: Vec<String>,
}

fn part(s: &str) -> bool {
    !s.starts_with('-')
        && !matches!(s, "" | "." | "..")
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._+-".contains(&b))
}

impl BuildInput {
    pub(crate) fn valid_step(name: &str) -> bool {
        name.len() <= 128 && part(name)
    }
    pub(crate) fn path(path: &str) -> bool {
        path.len() <= 512 && path.split('/').all(part)
    }
    pub(crate) fn paths(files: &[String]) -> bool {
        files.len() <= 8192
            && files.windows(2).all(|pair| pair[0] < pair[1])
            && files.iter().all(|path| Self::path(path))
    }
}

/// A named setup on a fresh instance, with optional repeatable restart events.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Setup {
    /// Stable identifier for this setup.
    pub step: String,
    /// Sorted names of intentional restarts. These never exclude file changes.
    #[serde(default)]
    pub allow_restarts: Vec<String>,
}

/// Provider-qualified kinds for one saved deployment plan.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Plan {
    /// Stable plan identifier.
    pub step: String,
    /// Sorted stateful or stateless classifications with provider and type.
    pub kinds: Vec<String>,
}

impl Plan {
    pub(crate) fn valid_kind(kind: &str) -> bool {
        let mut parts = kind.split('/');
        let Some(host) = parts.next() else {
            return false;
        };
        let name = |s: &str| {
            !s.is_empty()
                && s.len() <= 128
                && !s.starts_with('-')
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
        };
        kind.len() <= 500
            && host.split('.').all(name)
            && parts.clone().count() == 3
            && parts.all(name)
    }
}

/// One inventory and refresh, with exceptional top-level fields.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Drift {
    /// Stable service identifier for the comparison.
    pub step: String,
    /// Sorted provider/type/field entries. Never excludes a removal.
    #[serde(default)]
    pub ignore: Vec<String>,
}
