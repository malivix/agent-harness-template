//! This repo's own harness (the dogfood in `harness/`) keeps the judges of its runner: the
//! merge-base build of `runner/` runs the core checks, the runner, packs and template harness
//! files are core paths. CI reports paths and rejects local state or unapproved ADR acceptance.

#[cfg(test)]
mod tests {
    const PROJECT: &str = include_str!("../../harness/project.toml");
    const POLICY: &str = include_str!("../../harness/policy.toml");
    const QUALITY: &str = include_str!("../../harness/quality.toml");

    fn table(text: &str) -> toml::Table {
        text.parse().unwrap()
    }

    /// The `[harness]` crate names `runner/`, so `verify --ci` builds the merge base.
    #[test]
    fn the_runner_is_built_at_the_merge_base() {
        let project = table(PROJECT);
        let harness = project["harness"].as_table().unwrap();
        assert_eq!(harness["crate_dir"].as_str(), Some("runner"));
        assert_eq!(harness["crate"].as_str(), Some("harness-runner"));
        assert_eq!(harness["binary"].as_str(), Some("harness"));
    }

    #[test]
    fn the_engine_and_what_it_installs_are_core_paths() {
        let policy = table(POLICY);
        let paths: Vec<&str> = policy["core"]["paths"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(toml::Value::as_str)
            .collect();
        for wanted in ["runner/**", "packs/**", "template/harness/**"] {
            assert!(paths.contains(&wanted), "{wanted} in {paths:?}");
        }
    }

    /// The reporting change applies only to path findings.
    #[test]
    fn path_changes_report_and_content_still_gates() {
        let quality = table(QUALITY);
        let rows = quality["row"].as_array().unwrap();
        let stage = |qm: &str| {
            rows.iter()
                .find(|row| row["qm"].as_str() == Some(qm))
                .and_then(|row| row["stage"].as_str())
                .map(str::to_owned)
        };
        assert_eq!(stage("QM-108").as_deref(), Some("gate"));
        assert_eq!(stage("QM-108.unapproved").as_deref(), Some("report"));
        assert_eq!(stage("QM-108.core").as_deref(), Some("report"));
        assert_eq!(stage("QM-108.core-local").as_deref(), Some("report"));
    }
}
