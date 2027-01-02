//! Output contracts at the boundary between the runner and a check or parser.
//! The individual tools' fixtures exercise how each finding is read.

use super::*;
use crate::parsers::generic;

#[test]
fn the_first_finding_keeps_its_cause_and_place() {
    for entry in crate::checks::CHECKS {
        let id = entry.id;
        let (file, fact) = match id {
            "unsafe-scope" => ("src/lib.rs", "unsafe block has no explanation"),
            "test-integrity" => ("tests/sum.rs", "the sum test lost an assertion"),
            "commits" => ("", "commit ab12345 has no subject"),
            "agents-md" => ("AGENTS.md", "managed section missing"),
            "links" => ("README.md", "link target is missing"),
            "generated-drift" => ("ci.yml", "generated workflow changed"),
            "secrets" => (".env.local", "new environment file"),
            "duplicates" => ("src/a.rs", "lines 3-9 repeat src/b.rs"),
            "test-lists" => ("tests/foo.rs", "test is missing from the list"),
            "protected-diff" => ("policy.toml", "a protected file changed"),
            "measures" => ("src/a.rs", "new copy exceeds the limit"),
            "fetch-lists" => ("", "the requested list is unavailable"),
            "mutants" => ("src/lib.rs", "no test noticed the changed sum"),
            _ => panic!("missing check example for {id}"),
        };
        // A commit message and an unavailable remote list have no source location.
        let place = (!file.is_empty()).then_some((file, 3));
        let one = finding("QM-01", place, fact, generic::FIX);
        let sample = row(&check(id), &found(vec![one]), &[]);
        if id == "commits" {
            // Commit form always reports, even with a gate row.
            let text = run(&[], &[sample], 1);
            assert!(
                text.contains(&format!("warning: commits: {fact}")),
                "{text}"
            );
            assert!(text.ends_with("exit code: 0\n"), "{text}");
        } else if id == "measures" {
            // Measures also report, even when the example uses a gate row.
            let text = run(&[], &[sample], 1);
            assert!(
                text.contains(&format!("warning[measures]: {fact}")),
                "{text}"
            );
            assert!(text.contains(&format!("--> {file}:3")), "{text}");
            assert!(text.ends_with("exit code: 0\n"), "{text}");
        } else {
            assert_display(id, &sample, fact, file);
        }
    }
}

#[test]
fn parser_findings_keep_their_source_and_drop_generic_help() {
    for &(id, _) in crate::parsers::PARSERS {
        let (file, fact) = match id {
            // A process exit and a package resolution failure can have no file.
            "exit-code" => ("", "command ended with exit code 1"),
            "deps-policy" => ("", "package has no license"),
            "junit" | "test" | "test-all" | "test-output" => ("tests/sum.rs", "test sum failed"),
            "sarif" => ("app.ts", "unused name"),
            "lines" => ("app.py", "unexpected indent"),
            "facts" => ("app.ts", "too many imports"),
            "svelte-check" => ("App.svelte", "unclosed tag"),
            "fmt" => ("src/lib.rs", "formatting differs"),
            "clippy" => ("src/lib.rs", "unneeded return"),
            "doctest" => ("src/lib.rs", "example did not compile"),
            "diff-coverage" => ("src/lib.rs", "line was not run"),
            _ => panic!("missing parser example for {id}"),
        };
        let mut step = program(id, &["example"]);
        step.parse.parser = Some(id.to_owned());
        let place = (!file.is_empty()).then_some((file, 3));
        let fix = if fact.starts_with("test ") {
            generic::TEST_FIX
        } else {
            generic::FIX
        };
        let one = finding("QM-01", place, fact, fix);
        let sample = row(&step, &exited(Some(1), 1, vec![one]), &[]);
        assert_display(id, &sample, fact, file);
    }
}

fn assert_display(id: &str, sample: &Row, fact: &str, file: &str) {
    let text = run(&[], std::slice::from_ref(sample), 1);
    let clean = text.replace('`', "");
    assert!(clean.contains(&format!("error[{id}]: {fact}")), "{text}");
    if !file.is_empty() {
        assert!(text.contains(&format!("--> {file}:3")), "{text}");
    }
    for generic in [generic::FIX, generic::TEST_FIX] {
        assert!(!text.contains(generic), "{text}");
    }
}
