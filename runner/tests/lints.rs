//! Planted faults for the lints of owner question 23 (HAR-08 E1).
//!
//! Each crate under `tests/data/lints/` breaks one lint, or one `disallowed-*` row, in one file.
//! The tests run clippy (or rustdoc for the two `rustdoc::` lints) on the crate and pass the JSON
//! stream to the `clippy` parser. A lint joins the gate only while its test passes.
//!
//! The fixtures are not workspace members. Each has its own `[workspace]` table and a copy of the
//! root lint table, which `planted_lint_tables_match_root` keeps in step. The config comes from
//! the root `clippy.toml` through `CLIPPY_CONF_DIR`. All fixtures share one target directory,
//! `target/lint-fixtures`.

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};
    use std::process::Command;
    use std::time::SystemTime;

    use harness_runner::checks::{CheckOutput, ParseContext, ProgramOutput};
    use harness_runner::parsers::clippy;

    /// One planted fault: the fixture and what its run must report.
    struct Plant {
        /// The folder name under `tests/data/lints/`.
        fixture: &'static str,
        /// `check` for clippy or `doc` for rustdoc.
        subcommand: &'static str,
        /// A part of a message, one per expected finding. Each matches exactly one finding.
        expect: &'static [&'static str],
        /// Parts of messages of findings that may come with the planted one.
        also: &'static [&'static str],
    }

    /// The runner is its own workspace, so its manifest folder is the root that holds the
    /// lint table and `clippy.toml`.
    fn workspace_root() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .canonicalize()
            .unwrap()
    }

    fn fixtures_root() -> PathBuf {
        workspace_root().join("tests/data/lints")
    }

    /// Runs cargo on a fixture and parses the JSON stream.
    fn run(plant: &Plant) -> (CheckOutput, Vec<u8>) {
        let root = workspace_root();
        let folder = fixtures_root().join(plant.fixture);
        let program = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
        let mut command = Command::new(program);
        match plant.subcommand {
            "doc" => command.args(["doc", "--no-deps"]),
            _ => command.arg("clippy"),
        };
        let output = command
            .args(["--locked", "--message-format", "json", "--manifest-path"])
            .arg(folder.join("Cargo.toml"))
            .env_remove("CARGO_BUILD_BUILD_DIR")
            .env_remove("CARGO_BUILD_TARGET_DIR")
            .env("CARGO_TARGET_DIR", root.join("target/lint-fixtures"))
            .env("CLIPPY_CONF_DIR", &root)
            .output()
            .unwrap();
        let program_output = ProgramOutput {
            status: output.status.code(),
            stdout: output.stdout.clone(),
            stderr: output.stderr,
        };
        let context = ParseContext {
            spec: &harness_runner::config::gates::ParseSpec::NONE,
            root: &folder,
            started: SystemTime::now(),
            merge_base: None,
        };
        (
            clippy::parse(&program_output, &context).unwrap(),
            output.stdout,
        )
    }

    fn assert_planted(plant: &Plant) {
        let (found, _) = run(plant);
        let mut rest: Vec<_> = found.findings.iter().collect();
        for part in plant.expect {
            let hits: Vec<_> = rest
                .iter()
                .filter(|finding| finding.message.contains(part))
                .copied()
                .collect();
            assert_eq!(
                hits.len(),
                1,
                "{}: `{part}` in {:#?}",
                plant.fixture,
                found.findings
            );
            assert_eq!(hits[0].path.as_deref(), Some(Path::new("src/lib.rs")));
            assert!(hits[0].line.is_some());
            rest.retain(|finding| !finding.message.contains(part));
        }
        let strays: Vec<_> = rest
            .iter()
            .filter(|finding| !plant.also.iter().any(|part| finding.message.contains(part)))
            .collect();
        assert_eq!(
            strays.len(),
            0,
            "{}: stray findings {strays:#?}",
            plant.fixture
        );
    }

    /// One test per fixture. The test name is `planted_lint_` and the fixture name.
    macro_rules! planted {
        ($test:ident, $fixture:literal, $subcommand:literal, [$($expect:literal),+], [$($also:literal),*]) => {
            #[test]
            fn $test() {
                assert_planted(&Plant {
                    fixture: $fixture,
                    subcommand: $subcommand,
                    expect: &[$($expect),+],
                    also: &[$($also),*],
                });
            }
        };
    }

    planted!(
        planted_lint_assertions_on_result_states,
        "assertions_on_result_states",
        "check",
        ["clippy::assertions_on_result_states:"],
        []
    );
    planted!(
        planted_lint_unnecessary_safety_comment,
        "unnecessary_safety_comment",
        "check",
        ["clippy::unnecessary_safety_comment:"],
        []
    );
    planted!(
        planted_lint_unnecessary_safety_doc,
        "unnecessary_safety_doc",
        "check",
        ["clippy::unnecessary_safety_doc:"],
        []
    );
    planted!(
        planted_lint_doc_paragraphs_missing_punctuation,
        "doc_paragraphs_missing_punctuation",
        "check",
        ["clippy::doc_paragraphs_missing_punctuation:"],
        []
    );
    planted!(
        planted_lint_rustdoc_missing_crate_level_docs,
        "rustdoc_missing_crate_level_docs",
        "doc",
        ["rustdoc::missing_crate_level_docs:"],
        ["missing_docs:"]
    );
    planted!(
        planted_lint_rustdoc_unescaped_backticks,
        "rustdoc_unescaped_backticks",
        "doc",
        ["rustdoc::unescaped_backticks:"],
        []
    );
    planted!(
        planted_lint_unreachable,
        "unreachable",
        "check",
        ["clippy::unreachable:"],
        []
    );
    planted!(
        planted_lint_map_err_ignore,
        "map_err_ignore",
        "check",
        ["clippy::map_err_ignore:"],
        []
    );
    planted!(
        planted_lint_unused_result_ok,
        "unused_result_ok",
        "check",
        ["clippy::unused_result_ok:"],
        []
    );
    planted!(
        planted_lint_shadow_unrelated,
        "shadow_unrelated",
        "check",
        ["clippy::shadow_unrelated:"],
        []
    );
    planted!(
        planted_lint_rest_pat_in_fully_bound_structs,
        "rest_pat_in_fully_bound_structs",
        "check",
        ["clippy::rest_pat_in_fully_bound_structs:"],
        []
    );
    planted!(
        planted_lint_clone_on_ref_ptr,
        "clone_on_ref_ptr",
        "check",
        ["clippy::clone_on_ref_ptr:"],
        []
    );
    planted!(
        planted_lint_mutex_atomic,
        "mutex_atomic",
        "check",
        ["clippy::mutex_atomic:"],
        []
    );
    planted!(
        planted_lint_mutex_integer,
        "mutex_integer",
        "check",
        ["clippy::mutex_integer:"],
        []
    );
    planted!(
        planted_lint_mem_forget,
        "mem_forget",
        "check",
        ["clippy::mem_forget:"],
        []
    );
    planted!(
        planted_lint_rc_buffer,
        "rc_buffer",
        "check",
        ["clippy::rc_buffer:"],
        []
    );
    planted!(
        planted_lint_iter_over_hash_type,
        "iter_over_hash_type",
        "check",
        ["clippy::iter_over_hash_type:"],
        []
    );
    /// The abort row also carries its `clippy.toml` reason, once, in a note of the finding.
    #[test]
    fn planted_lint_disallowed_process_abort() {
        let plant = Plant {
            fixture: "disallowed_process_abort",
            subcommand: "check",
            expect: &["use of a disallowed method `std::process::abort`"],
            also: &[],
        };
        assert_planted(&plant);
        let (_, stdout) = run(&plant);
        let reason = "CODE-17: return an error, or stop through the exit port";
        let hits = String::from_utf8_lossy(&stdout)
            .lines()
            .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
            .filter_map(|record| record["message"]["children"].as_array().cloned())
            .flatten()
            .filter(|child| child["message"] == reason)
            .count();
        assert_eq!(hits, 1);
    }
    planted!(
        planted_lint_disallowed_linked_list,
        "disallowed_linked_list",
        "check",
        ["use of a disallowed type `std::collections::LinkedList`"],
        ["clippy::linkedlist:"]
    );
    planted!(
        planted_lint_disallowed_build_hasher_default,
        "disallowed_build_hasher_default",
        "check",
        ["use of a disallowed type `std::hash::BuildHasherDefault`"],
        []
    );
    planted!(
        planted_lint_disallowed_with_hasher,
        "disallowed_with_hasher",
        "check",
        [
            "use of a disallowed method `std::collections::HashMap::with_hasher`",
            "use of a disallowed method `std::collections::HashMap::with_capacity_and_hasher`",
            "use of a disallowed method `std::collections::HashSet::with_hasher`",
            "use of a disallowed method `std::collections::HashSet::with_capacity_and_hasher`"
        ],
        []
    );
    planted!(
        planted_lint_disallowed_linear_calls,
        "disallowed_linear_calls",
        "check",
        [
            "use of a disallowed method `std::vec::Vec::insert`",
            "use of a disallowed method `std::vec::Vec::remove`",
            "use of a disallowed method `std::string::String::insert`",
            "use of a disallowed method `std::string::String::insert_str`"
        ],
        []
    );

    /// Every fixture folder, each with its own `planted_lint_<name>` test above.
    const FIXTURES: [&str; 22] = [
        "assertions_on_result_states",
        "clone_on_ref_ptr",
        "disallowed_build_hasher_default",
        "disallowed_linear_calls",
        "disallowed_linked_list",
        "disallowed_process_abort",
        "disallowed_with_hasher",
        "doc_paragraphs_missing_punctuation",
        "iter_over_hash_type",
        "map_err_ignore",
        "mem_forget",
        "mutex_atomic",
        "mutex_integer",
        "rc_buffer",
        "rest_pat_in_fully_bound_structs",
        "rustdoc_missing_crate_level_docs",
        "rustdoc_unescaped_backticks",
        "shadow_unrelated",
        "unnecessary_safety_comment",
        "unnecessary_safety_doc",
        "unreachable",
        "unused_result_ok",
    ];

    /// The `[lints]` table of each fixture equals `[lints]` of the runner manifest.
    #[test]
    fn planted_lint_tables_match_root() {
        let read = |path: PathBuf| -> toml::Table {
            std::fs::read_to_string(path).unwrap().parse().unwrap()
        };
        let root = read(workspace_root().join("Cargo.toml"));
        let expected = &root["lints"];
        let mut names = Vec::new();
        for entry in std::fs::read_dir(fixtures_root()).unwrap() {
            let folder = entry.unwrap().path();
            if !folder.is_dir() {
                continue;
            }
            names.push(folder.file_name().unwrap().to_string_lossy().into_owned());
            let manifest = read(folder.join("Cargo.toml"));
            assert_eq!(&manifest["lints"], expected, "{}", folder.display());
            assert!(manifest.contains_key("workspace"), "{}", folder.display());
            assert!(folder.join("Cargo.lock").is_file(), "{}", folder.display());
        }
        names.sort();
        assert_eq!(names, FIXTURES);
        // A deleted planted!() call hides from the syntax compare, so each fixture is tied to
        // its test by name here.
        let source = std::fs::read_to_string(workspace_root().join("tests/lints.rs")).unwrap();
        for name in FIXTURES {
            let test = format!("planted_lint_{name}");
            let named =
                source.contains(&format!("{test},")) || source.contains(&format!("fn {test}("));
            assert!(named, "no planted test is named {test}");
        }
    }
}
