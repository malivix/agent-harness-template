//! Marks from a file.

use std::path::Path;
use std::sync::Arc;

use super::*;
use crate::engine::answer::{Finding, LineRange, Place};
use crate::fixture::Fixture;

fn key(line: u32) -> String {
    let path: Arc<Path> = Arc::from(Path::new("src/a.rs"));
    let place = Place::lines(&path, LineRange::one(line)).named("total");
    let row = Catalog::load().unwrap().find("near-copies").unwrap().id;
    FindingKey::new(row, &Finding::new(place, "a copy")).0
}

fn line(key: &str) -> String {
    let tree = "a".repeat(40);
    format!(
        "{{\"row\": \"near-copies\", \"key\": \"{key}\", \"tree\": \"{tree}\", \
         \"by\": \"reviewer\", \"mark\": \"useful\"}}\n"
    )
}

#[test]
fn a_mark_survives_moved_lines() {
    let fixture = Fixture::new("mark_adapter");
    fixture.git_init();
    fixture.write("a.txt", "a\n");
    let commit = fixture.commit("chore: start");
    let given = |tree: &str| {
        let text = line(&key(4)).replace(&"a".repeat(40), tree);
        marks(&text, Some("s1")).unwrap()
    };
    let refused = |tree: &str| {
        let error = add(fixture.root(), &given(tree)).unwrap_err();
        assert_eq!(error.exit_code(), ExitCode::Usage);
        error.to_string()
    };
    assert!(refused(&commit).contains("no run of this checkout"));
    let profile = |row: &str| {
        let rows = format!(
            r#"[{{"row": "{row}", "found": [{{"key": "{}"}}]}}]"#,
            key(4)
        );
        let file = ".artifacts/verify/20260101T000000.000Z/profile.json";
        fixture.write(file, &format!(r#"{{"rows": {rows}, "not_built": []}}"#));
    };
    profile("new-copies");
    assert!(refused(&commit).contains("`near-copies`"));
    profile("near-copies");
    assert!(refused(&"a".repeat(40)).contains("no commit or tree"));
    let given = given(&commit);
    let report = add(fixture.root(), &given).unwrap();
    assert_eq!(report.lines(), ["marks written: 1"]);
    let known = verdicts::read(&root_for(fixture.root())).unwrap();
    // Somebody wrote 90 lines above it.
    assert_eq!(known[0].key.0, key(94));
    assert_eq!(known[0].session.as_deref(), Some("s1"));
    assert!(known[0].at > 1_600_000_000);
}

#[test]
fn one_wrong_line_stops_the_file() {
    let good = line(&key(4));
    for (bad, part) in [
        (String::new(), "no mark"),
        (good.clone() + &line("abc"), "line 2: `key`"),
        (good.replace("near-copies", "no-such-row"), "`no-such-row`"),
        (
            good.replace("\"by\"", "\"at\": 1, \"by\""),
            "unknown field `at`",
        ),
        (good.replace("useful", "nice"), "unknown variant `nice`"),
        (good.replace(&"a".repeat(40), "HEAD"), "`tree`"),
    ] {
        let error = marks(&bad, None).unwrap_err();
        assert_eq!(error.exit_code(), ExitCode::Usage);
        assert!(error.to_string().contains(part), "{error}");
    }
}
