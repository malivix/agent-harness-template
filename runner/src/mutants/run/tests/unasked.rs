//! A test that exists and was not asked: nothing says then that no test notices a change.

use super::*;

const EDGE: &str = "pub fn is_small(size: u32) -> bool {\n    size < 10\n}\n";
const WEAK: &str =
    "    #[test]\n    fn small() {\n        assert!(is_small(3) && !is_small(30));\n    }\n";
/// It notices the edge.
const STRONG: &str = "#[test]\nfn edge() {\n    assert!(!app::is_small(10));\n}\n";

/// The answer about the edge in line 2.
fn edge(report: &MutantReport) -> &Mutant {
    let own = report
        .mutants
        .iter()
        .find(|own| own.now.starts_with("size <= "));
    own.unwrap()
}

/// The state of the edge after a run about `fixture`, with the reason and what the report names.
fn answer(fixture: &Fixture) -> Option<(MutantState, String, String)> {
    let report = tried(fixture, ReportScope::Change)?;
    let own = edge(&report);
    let named = crate::mutants::words("mutants", &report).notes.join("\n");
    Some((own.state, own.why.clone().unwrap_or_default(), named))
}

fn assert_noticed(fixture: &Fixture) {
    if let Some((state, why, named)) = answer(fixture) {
        assert_eq!(state, MutantState::Noticed, "{why}: {named}");
    }
}

/// Nobody knows the answer, and the run says why with `word`.
fn assert_unknown(fixture: &Fixture, word: &str) {
    if let Some((state, why, named)) = answer(fixture) {
        assert_eq!(state, MutantState::NotTried, "{why}: {named}");
        assert!(named.contains(word), "{why}: {named}");
    }
}

/// Like [`rust`], but all other files that `write` adds are older than the change.
fn beside(name: &str, code: &str, tests: &str, write: impl FnOnce(&Fixture)) -> Fixture {
    let fixture = rust(name, "", "");
    write(&fixture);
    // With these the other packages build before the change too.
    fixture.write("src/lib.rs", EDGE);
    fixture.commit("feat: more");
    let tests = format!("#[cfg(test)]\nmod tests {{\n    use super::*;\n{tests}}}\n");
    fixture.write(
        "src/lib.rs",
        &format!("{}{tests}", code.replace("size < 10", "size < 5 + 5")),
    );
    fixture
}

fn package(name: &str, more: &str) -> String {
    let own = MANIFEST.replace("\"app\"", &format!("\"{name}\""));
    format!("{own}\n{more}")
}

#[test]
fn the_tests_of_a_package_that_uses_the_changed_one_are_asked() {
    let fixture = beside("unasked_user", EDGE, WEAK, |fixture| {
        let members = "[workspace]\nmembers = [\"mid\", \"far\"]\n";
        fixture.write("Cargo.toml", &package("app", members));
        let uses =
            |name: &str, path: &str| format!("[dependencies]\n{name} = {{ path = \"{path}\" }}\n");
        fixture.write("mid/Cargo.toml", &package("mid", &uses("app", "..")));
        fixture.write(
            "mid/src/lib.rs",
            "pub fn is_tiny(size: u32) -> bool {\n    app::is_small(size)\n}\n",
        );
        fixture.write("far/Cargo.toml", &package("far", &uses("mid", "../mid")));
        fixture.write("far/src/lib.rs", "");
        fixture.write(
            "far/tests/edge.rs",
            "#[test]\nfn edge() {\n    assert!(!mid::is_tiny(10));\n}\n",
        );
    });
    assert_noticed(&fixture);
}

#[test]
fn the_tests_of_a_user_in_another_workspace_are_asked() {
    let fixture = beside("unasked_workspace", EDGE, WEAK, |fixture| {
        let more = "[workspace]\n[dependencies]\napp = { path = \"..\" }\n";
        fixture.write("checks/Cargo.toml", &package("checks", more));
        fixture.write("checks/src/lib.rs", "");
        fixture.write("checks/tests/edge.rs", STRONG);
        let own = package("app", "[workspace]\nexclude = [\"checks\"]\n");
        fixture.write("Cargo.toml", &own);
    });
    assert_noticed(&fixture);
}

#[test]
fn an_example_in_the_documentation_is_asked() {
    let code = format!("/// ```\n/// assert!(!app::is_small(10));\n/// ```\n{EDGE}");
    let fixture = rust("unasked_example", &code, WEAK);
    assert_noticed(&fixture);
}

#[test]
fn an_example_that_has_to_panic_and_one_that_only_builds_are_no_doubt() {
    let code = format!(
        "/// ```\n/// assert!(app::is_small(3));\n/// ```\n/// ```should_panic\n/// \
         assert!(app::is_small(30));\n/// ```\n/// ```no_run\n/// app::is_small(10);\n/// ```\n\
         /// ```compile_fail\n/// app::is_small(\"\");\n/// ```\n{EDGE}"
    );
    let fixture = rust("unasked_example_kinds", &code, "");
    let Some(report) = tried(&fixture, ReportScope::Change) else {
        return;
    };
    let own = edge(&report);
    assert_eq!(own.state, MutantState::Survived, "{report:?}");
    assert_eq!(own.reached_by.len(), 2, "{report:?}");
}

#[test]
fn a_test_behind_a_feature_is_asked() {
    let fixture = beside("unasked_feature", EDGE, WEAK, |fixture| {
        let more =
            "[features]\nmore = []\n\n[[test]]\nname = \"edge\"\nrequired-features = [\"more\"]\n";
        fixture.write("Cargo.toml", &package("app", more));
        fixture.write("tests/edge.rs", STRONG);
    });
    assert_noticed(&fixture);
}

#[test]
fn a_test_for_another_system_or_build_is_named() {
    let hidden = format!("{WEAK}    #[cfg(app_loom)]\n    #[test]\n    fn edge() {{}}\n");
    let fixture = rust("unasked_condition", EDGE, &hidden);
    assert_unknown(&fixture, "tests::edge in src/lib.rs");
}

#[test]
fn a_test_that_the_project_ignores_is_named() {
    let ignored = format!(
        "{WEAK}    #[test]\n    #[ignore]\n    fn edge() {{\n        assert!(!is_small(10));\n    }}\n"
    );
    let fixture = rust("unasked_ignored", EDGE, &ignored);
    assert_unknown(&fixture, "tests::edge");
}

#[test]
fn a_test_that_fails_already_makes_the_answer_unknown() {
    let failing = format!(
        "{WEAK}    #[test]\n    fn edge() {{\n        assert!(!is_small(10) && false);\n    }}\n"
    );
    let fixture = rust("unasked_failing", EDGE, &failing);
    assert_unknown(&fixture, "tests::edge");
}

#[test]
fn a_test_program_that_is_one_test_is_asked() {
    let fixture = beside("unasked_harness", EDGE, WEAK, |fixture| {
        let more = "[[test]]\nname = \"own\"\nharness = false\n";
        fixture.write("Cargo.toml", &package("app", more));
        fixture.write(
            "tests/own.rs",
            "fn main() {\n    assert!(!app::is_small(10));\n}\n",
        );
    });
    assert_noticed(&fixture);
}

#[test]
fn a_test_program_that_does_not_list_its_tests_is_named() {
    let fixture = beside("unasked_list", EDGE, WEAK, |fixture| {
        let more = "[[test]]\nname = \"own\"\nharness = false\n";
        fixture.write("Cargo.toml", &package("app", more));
        fixture.write(
            "tests/own.rs",
            "fn main() {\n    assert_eq!(std::env::args().count(), 1);\n    \
             assert!(!app::is_small(10));\n}\n",
        );
    });
    assert_unknown(&fixture, "the test program own");
}

#[test]
fn a_test_program_that_does_not_build_is_named() {
    let fixture = beside("unasked_no_build", EDGE, WEAK, |fixture| {
        let more = "[workspace]\nmembers = [\"user\"]\n";
        fixture.write("Cargo.toml", &package("app", more));
        let uses = "[dependencies]\napp = { path = \"..\" }\n";
        fixture.write("user/Cargo.toml", &package("user", uses));
        fixture.write("user/src/lib.rs", "pub fn broken() -> u32 { \"\" }\n");
    });
    assert_unknown(&fixture, "the tests of user");
}

#[test]
fn a_script_that_starts_the_program_is_named() {
    let fixture = beside("unasked_script", EDGE, WEAK, |fixture| {
        fixture.write("src/main.rs", "fn main() {}\n");
        fixture.write("tests/cli.sh", "\"$BIN/app\" 10\n");
    });
    assert_unknown(&fixture, "tests/cli.sh");
}

#[test]
fn a_line_that_a_plain_build_leaves_out_is_not_called_untested() {
    let code = format!("#[cfg(feature = \"more\")]\n{EDGE}");
    let fixture = beside(
        "unasked_line",
        &code,
        "    #[test]\n    fn none() {}\n",
        |fixture| {
            let more = "[features]\nmore = []\n";
            fixture.write("Cargo.toml", &package("app", more));
        },
    );
    let Some((state, why, _)) = answer(&fixture) else {
        return;
    };
    assert_eq!(state, MutantState::NotTried);
    assert!(why.contains("leave the line out"), "{why}");
}

#[test]
fn code_that_runs_in_a_build_is_not_judged_by_its_tests() {
    let fixture = beside("unasked_build", EDGE, WEAK, |fixture| {
        let more = "[workspace]\nmembers = [\"user\"]\n";
        fixture.write("Cargo.toml", &package("app", more));
        let uses = "[build-dependencies]\napp = { path = \"..\" }\n";
        fixture.write("user/Cargo.toml", &package("user", uses));
        fixture.write("user/build.rs", "fn main() {\n    app::is_small(10);\n}\n");
        fixture.write("user/src/lib.rs", "");
    });
    assert_unknown(&fixture, "other code is built");
}

#[test]
fn a_program_that_a_test_starts_without_its_variables_has_the_change_too() {
    let fixture = beside("unasked_clear", EDGE, WEAK, |fixture| {
        fixture.write(
            "src/main.rs",
            "fn main() {\n    assert!(!app::is_small(10));\n}\n",
        );
        fixture.write(
            "tests/start.rs",
            "#[test]\nfn starts() {\n    let own = env!(\"CARGO_BIN_EXE_app\");\n    let own = \
             std::process::Command::new(own).env_clear().status();\n    assert!(own.unwrap().success());\n}\n",
        );
    });
    assert_noticed(&fixture);
}

/// macOS keeps this computer closed at first; the test shows that it needs it.
#[test]
fn a_test_that_needs_a_server_on_this_computer_is_asked() {
    let fixture = beside("unasked_server", EDGE, WEAK, |fixture| {
        fixture.write(
            "tests/server.rs",
            "#[test]\nfn edge() {\n    let own = std::net::TcpListener::bind(\"127.0.0.1:0\").unwrap();\n    \
             let at = own.local_addr().unwrap();\n    std::net::TcpStream::connect(at).unwrap();\n    \
             assert!(!app::is_small(10));\n}\n",
        );
    });
    assert_noticed(&fixture);
}

/// A mutant can put a link in place of a file that the next run writes.
#[test]
fn a_link_that_a_test_leaves_is_not_followed() {
    let outside = Fixture::outside_home("unasked_link_other");
    outside.write("own.txt", "mine");
    let own = outside.root().join("own.txt");
    let test = format!(
        "#[test]\nfn links() {{\n    assert!(app::is_small(3));\n    let home = \
         std::path::PathBuf::from(std::env::var_os(\"HOME\").unwrap());\n    let run = \
         home.parent().unwrap().join(\"run\");\n    for name in [\"switch\", \"reach\", \"ask-once\"] {{\n        \
         let _ = std::fs::remove_file(run.join(name));\n        let _ = \
         std::os::unix::fs::symlink({own:?}, run.join(name));\n    }}\n    let target = \
         std::path::Path::new(env!(\"CARGO_MANIFEST_DIR\")).join(\"target\");\n    \
         let _ = std::fs::remove_dir_all(&target);\n    let _ = \
         std::os::unix::fs::symlink({:?}, &target);\n}}\n",
        outside.root()
    );
    let fixture = beside("unasked_link", EDGE, "", |fixture| {
        fixture.write("tests/links.rs", &test);
    });
    tried(&fixture, ReportScope::Change);
    assert_eq!(std::fs::read_to_string(&own).unwrap(), "mine");
    assert_eq!(outside.files().len(), 1);
}
