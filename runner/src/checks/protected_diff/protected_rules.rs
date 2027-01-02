//! The rules of `harness/protected.toml` that `protected-diff` reads: the `[protected]` path
//! globs and the `[[deny_content]]` line rules (harness.md). A template project
//! keeps the same rules in `harness/policy.toml` as `[[protected]]` groups
//! ([`ProtectedRules::from_policy`]), and with neither file the compiled-in floor holds
//! ([`ProtectedRules::floor`]).
//!
//! Other tables and keys are ignored, so the same reader also takes the old
//! `harness/guard.toml` of a merge base from before the guard was removed. Globs match without
//! regard to case, `*` stays inside one path part, and `\` escapes the next character.

use std::path::Path;

use globset::{GlobBuilder, GlobSet, GlobSetBuilder};
use regex::Regex;
use serde::Deserialize;

/// The file as it stands in TOML.
#[derive(Debug, Deserialize)]
struct RawRules {
    #[serde(default)]
    deny_content: Vec<RawContentRule>,
    protected: RawProtected,
}

#[derive(Debug, Deserialize)]
struct RawContentRule {
    id: String,
    paths: Vec<String>,
    adds_line: String,
    reason: String,
}

#[derive(Debug, Deserialize)]
struct RawProtected {
    paths: Vec<String>,
}

/// The parts of `harness/policy.toml` that `protected-diff` reads. Other tables and keys are
/// ignored; `src/policy` reads the whole file.
#[derive(Debug, Deserialize)]
struct RawPolicy {
    #[serde(default)]
    protected: Vec<RawGroup>,
    #[serde(default)]
    deny_content: Vec<RawContentRule>,
}

/// One `[[protected]]` group of the policy file.
#[derive(Debug, Deserialize)]
struct RawGroup {
    #[serde(default)]
    pack: Option<String>,
    #[serde(default)]
    tier: Option<String>,
    #[serde(default)]
    approval: Option<String>,
    #[serde(default)]
    paths: Vec<String>,
}

impl RawGroup {
    /// True when a change needs the owner: `approval = "owner"`, or no `approval` key and a
    /// tier of T3 or T4. A `review` group only asks for a review (ruling R-6), so it is no
    /// protected path.
    fn needs_owner(&self) -> bool {
        match self.approval.as_deref() {
            Some(approval) => approval == "owner",
            None => matches!(self.tier.as_deref(), Some("T3" | "T4")),
        }
    }
}

/// The pack that brings the folder of the decision records.
const DOCS_PACK: &str = "docs";

/// The `adr-accept` rule of a project with the docs pack that writes no content rule itself. The
/// glob matches an ADR in a subfolder too; `**/` also matches no folder at all.
const FLOOR_ADR_ACCEPT: (&str, &str, &str) = (
    "docs/decisions/**/*.md",
    r"(?i)\bstatus\W*:\W*accepted",
    "only the owner accepts an ADR (HAR-05)",
);

/// One `[[deny_content]]` rule: a line that matches `adds_line` in a file the globs match.
#[derive(Debug)]
struct ContentRule {
    paths: GlobSet,
    adds_line: Regex,
    reason: String,
}

/// The protected paths and the content rules.
#[derive(Debug)]
pub(crate) struct ProtectedRules {
    protected: GlobSet,
    content: Vec<ContentRule>,
}

impl ProtectedRules {
    /// Reads the rules from TOML text.
    ///
    /// # Errors
    ///
    /// Returns the problem, on one line, for text that is not TOML, lacks `[protected]`, or
    /// holds a bad glob or regex.
    pub(crate) fn from_toml(text: &str) -> Result<Self, String> {
        let raw: RawRules = toml::from_str(text).map_err(|e| e.message().to_owned())?;
        let content = content_rules(raw.deny_content)?;
        Ok(Self {
            protected: glob_set(&raw.protected.paths).map_err(|e| format!("protected: {e}"))?,
            content,
        })
    }

    /// Reads the rules from the text of `harness/policy.toml`, or `None` when the file holds
    /// no `[[protected]]` group and no `[[deny_content]]` rule, such as a policy file with only
    /// `[core] paths`. A group with `pack` counts only when `packs` holds it. With groups but
    /// no content rule, the content rule of the floor holds.
    ///
    /// # Errors
    ///
    /// Returns the problem, on one line, for text that is not TOML, a `protected` key that is
    /// no list of groups, or a bad glob or regex.
    pub(crate) fn from_policy(text: &str, packs: &[String]) -> Result<Option<Self>, String> {
        let table: toml::Table = text
            .parse()
            .map_err(|e: toml::de::Error| e.message().to_owned())?;
        if !table.contains_key("protected") && !table.contains_key("deny_content") {
            return Ok(None);
        }
        let raw: RawPolicy = toml::from_str(text).map_err(|e| e.message().to_owned())?;
        let protected: Vec<String> = raw
            .protected
            .iter()
            .filter(|group| group.needs_owner())
            .filter(|group| {
                group
                    .pack
                    .as_ref()
                    .is_none_or(|pack| packs.iter().any(|have| have == pack))
            })
            .flat_map(|group| group.paths.iter().cloned())
            .collect();
        let content = if raw.deny_content.is_empty() {
            Self::floor(packs).content
        } else {
            content_rules(raw.deny_content)?
        };
        Ok(Some(Self {
            protected: glob_set(&protected).map_err(|e| format!("protected: {e}"))?,
            content,
        }))
    }

    /// The compiled-in floor: no protected glob beyond the core paths, and with the docs pack the
    /// `adr-accept` content rule. It judges when the merge base has no rules file, so a branch never
    /// writes the rules it is checked against.
    #[must_use]
    pub(crate) fn floor(packs: &[String]) -> Self {
        if !packs.iter().any(|pack| pack == DOCS_PACK) {
            return Self {
                protected: GlobSet::empty(),
                content: Vec::new(),
            };
        }
        let (glob, line, reason) = FLOOR_ADR_ACCEPT;
        // Both parts are constants that a test parses, so the empty list is never taken.
        let content = match (glob_set(&[glob.to_owned()]), Regex::new(line)) {
            (Ok(paths), Ok(adds_line)) => vec![ContentRule {
                paths,
                adds_line,
                reason: reason.to_owned(),
            }],
            _ => Vec::new(),
        };
        Self {
            protected: GlobSet::empty(),
            content,
        }
    }

    /// True when the `[protected]` globs match `relative`, a path relative to the checkout.
    pub(crate) fn is_protected(&self, relative: &Path) -> bool {
        self.protected.is_match(relative)
    }

    /// The reason of the first content rule whose globs match `relative` and whose regex
    /// matches `line`.
    pub(crate) fn content_rule_hit(&self, relative: &Path, line: &str) -> Option<&str> {
        self.content
            .iter()
            .find(|rule| rule.paths.is_match(relative) && rule.adds_line.is_match(line))
            .map(|rule| rule.reason.as_str())
    }

    /// True when the globs of a content rule match `relative`, such as an ADR path.
    pub(crate) fn content_rule_covers(&self, relative: &Path) -> bool {
        self.content
            .iter()
            .any(|rule| rule.paths.is_match(relative))
    }
}

/// The content rules of the raw `[[deny_content]]` entries.
fn content_rules(raw: Vec<RawContentRule>) -> Result<Vec<ContentRule>, String> {
    raw.into_iter()
        .map(|rule| {
            Ok(ContentRule {
                paths: glob_set(&rule.paths).map_err(|e| format!("{}: {e}", rule.id))?,
                adds_line: Regex::new(&rule.adds_line)
                    .map_err(|e| format!("{}: adds_line: {e}", rule.id))?,
                reason: rule.reason,
            })
        })
        .collect()
}

/// The glob set of `patterns`, case folded, with `*` kept inside one path part.
fn glob_set(patterns: &[String]) -> Result<GlobSet, String> {
    let mut set = GlobSetBuilder::new();
    for pattern in patterns {
        let glob = GlobBuilder::new(pattern)
            .literal_separator(true)
            .backslash_escape(true)
            .case_insensitive(true)
            .build()
            .map_err(|e| format!("bad glob `{pattern}`: {e}"))?;
        set.add(glob);
    }
    set.build().map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHIPPED: &str = include_str!("../../../tests/data/roundtrip/harness/protected.toml");

    #[test]
    fn shipped_rules_protect_core_files_without_case() {
        let rules = ProtectedRules::from_toml(SHIPPED).unwrap();
        assert!(rules.is_protected(Path::new("AGENTS.md")));
        assert!(rules.is_protected(Path::new("Harness/gates.toml")));
        assert!(rules.is_protected(Path::new("xtask/src/main.rs")));
        assert!(!rules.is_protected(Path::new("crates/acme/src/lib.rs")));
        assert!(!rules.is_protected(Path::new("docs/standards")));
    }

    #[test]
    fn star_stays_inside_one_path_part() {
        let rules = ProtectedRules::from_toml(SHIPPED).unwrap();
        assert!(rules.is_protected(Path::new("crates/a/clippy.toml")));
        assert!(!rules.is_protected(Path::new("crates/a/b/clippy.toml")));
    }

    #[test]
    fn shipped_content_rule_catches_an_accepted_adr() {
        let rules = ProtectedRules::from_toml(SHIPPED).unwrap();
        let adr = Path::new("docs/decisions/0001-x.md");
        assert!(rules.content_rule_covers(adr));
        assert_eq!(
            rules.content_rule_hit(adr, "Status: Accepted"),
            Some("only the owner accepts an ADR")
        );
        assert_eq!(rules.content_rule_hit(adr, "Status: Proposed"), None);
        assert!(!rules.content_rule_covers(Path::new("docs/plans/a.md")));
    }

    #[test]
    fn reads_an_old_guard_file_and_ignores_its_other_tables() {
        let old = "version = 1\n[[deny]]\nid = \"x\"\nprogram = [\"git\"]\nreason = \"r\"\n\
                   [[deny_content]]\nid = \"adr-accept\"\npaths = [\"docs/decisions/*.md\"]\n\
                   adds_line = '(?i)\\bstatus\\W*:\\W*accepted'\nreason = \"owner only\"\n\
                   [protected]\npaths = [\"harness/**\"]\nreason = \"r\"\n";
        let rules = ProtectedRules::from_toml(old).unwrap();
        assert!(rules.is_protected(Path::new("harness/guard.toml")));
        let adr = Path::new("docs/decisions/0001-x.md");
        assert_eq!(
            rules.content_rule_hit(adr, "Status: Accepted"),
            Some("owner only")
        );
    }

    #[test]
    fn missing_protected_table_and_bad_regex_are_errors() {
        let missing = ProtectedRules::from_toml("version = 1\n").unwrap_err();
        assert!(missing.contains("protected"), "{missing}");
        let bad = "[protected]\npaths = []\n[[deny_content]]\nid = \"a\"\npaths = [\"*.md\"]\n\
                   adds_line = \"(\"\nreason = \"r\"\n";
        assert!(
            ProtectedRules::from_toml(bad)
                .unwrap_err()
                .starts_with("a: adds_line")
        );
    }

    #[test]
    fn the_floor_catches_an_accepted_adr() {
        let floor = ProtectedRules::floor(&[DOCS_PACK.to_owned()]);
        let adr = Path::new("docs/decisions/0002-y.md");
        assert!(floor.content_rule_hit(adr, "Status: Accepted").is_some());
        assert!(floor.content_rule_hit(adr, "Status: Proposed").is_none());
        assert!(!floor.is_protected(Path::new("AGENTS.md")));
        let without = ProtectedRules::floor(&["rust".to_owned()]);
        assert!(without.content_rule_hit(adr, "Status: Accepted").is_none());
    }

    /// An ADR in a subfolder of `docs/decisions/` is still the owner's to accept: the floor and
    /// this repo's policy use `docs/decisions/**/*.md`, which matches at any depth.
    #[test]
    fn an_accepted_adr_in_a_subfolder_is_caught() {
        let root_policy = include_str!("../../../../harness/policy.toml");
        let policy = ProtectedRules::from_policy(root_policy, &[])
            .unwrap()
            .unwrap();
        for rules in [ProtectedRules::floor(&[DOCS_PACK.to_owned()]), policy] {
            for adr in [
                "docs/decisions/0001-x.md",
                "docs/decisions/runner/0002-y.md",
            ] {
                let adr = Path::new(adr);
                assert!(
                    rules.content_rule_hit(adr, "Status: Accepted").is_some(),
                    "{adr:?}"
                );
            }
            let plan = Path::new("docs/plans/0003-z.md");
            assert!(rules.content_rule_hit(plan, "Status: Accepted").is_none());
        }
    }

    #[test]
    fn the_template_policy_reads_its_owner_groups() {
        let text = include_str!("../../../../template/harness/policy.toml");
        let rules = ProtectedRules::from_policy(text, &[]).unwrap().unwrap();
        assert!(rules.is_protected(Path::new("AGENTS.md")));
        assert!(rules.is_protected(Path::new("harness/gates.toml")));
        assert!(!rules.is_protected(Path::new("crates/a/tests/t.rs")));
        assert!(!rules.is_protected(Path::new("Cargo.lock")));
        let grouped = format!(
            "{text}\n[[protected]]\nid = \"r\"\ntier = \"T2\"\napproval = \"owner\"\npack = \"rust\"\npaths = [\"Cargo.lock\"]\nreason = \"r\"\n"
        );
        let of = |packs: &[String]| {
            let owned = ProtectedRules::from_policy(&grouped, packs);
            owned
                .unwrap()
                .unwrap()
                .is_protected(Path::new("Cargo.lock"))
        };
        assert!(of(&["rust".to_owned()]) && !of(&[]));
        let adr = Path::new("docs/decisions/0001-x.md");
        let accepts = |packs: &[String]| {
            let owned = ProtectedRules::from_policy(text, packs).unwrap().unwrap();
            owned.content_rule_hit(adr, "Status: Accepted").is_none()
        };
        assert!(!accepts(&[]) && !accepts(&[DOCS_PACK.to_owned()]));
        let nested = Path::new("docs/decisions/api/choice.md");
        assert!(rules.content_rule_hit(nested, "Status: Accepted").is_some());
        assert!(rules.content_rule_hit(nested, "Status: Proposed").is_none());
        let guide = Path::new("docs/guide/example.md");
        assert!(rules.content_rule_hit(guide, "Status: Accepted").is_none());
        assert!(
            ProtectedRules::from_policy("[core]\npaths = []\n", &[])
                .unwrap()
                .is_none()
        );
    }
}
