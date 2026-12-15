//! Upgrade a runner whose project parser predates `next_ci`.

use super::{PROJECT_FILE, drift, make_migration, render_held, sync_main, text_of, write};
use crate::policy::FILE as POLICY_FILE;

const POLICY: &str = include_str!("../../../../template/harness/policy.toml");

fn pins() -> (String, String, String) {
    let (active, _, _) = make_migration();
    let before = format!(
        "runner_fingerprint = '{}'\nrunner_archive = 'file:{}'",
        "1".repeat(64),
        "2".repeat(64)
    );
    let after = format!(
        "runner_fingerprint = '{}'\nrunner_archive = 'file:{}'\nrust_on_runner_miss = true",
        "3".repeat(64),
        "4".repeat(64)
    );
    let from = "a".repeat(40);
    let to = "b".repeat(64);
    let active = active.replace("setup = []", &format!("setup = []\n{before}"));
    let target = active.replace(&from, &to).replace(&before, &after);
    let proposed =
        format!("{POLICY}\n[core.runner_upgrade]\nfrom = '{from}'\nrunner_rev = '{to}'\n{after}\n");
    (active, proposed, target)
}

#[test]
fn runner_upgrade_requires_a_merged_proposal_and_fresh_workflows() {
    let (active, proposed, target) = pins();
    let fixture = sync_main("runner_upgrade", &active);
    let root = fixture.root();
    let base = fixture.git(&["rev-parse", "HEAD"]);
    fixture.git(&["switch", "-qc", "stage"]);
    fixture.write(POLICY_FILE, &proposed);
    fixture.write(PROJECT_FILE, &target);
    let untrusted = render_held(root, None).unwrap();
    assert_eq!(untrusted.runner_pin, Some("a".repeat(40)));
    assert!(untrusted.held.contains(&"harness.runner_rev".to_owned()));
    fixture.write(PROJECT_FILE, &active);
    fixture.commit("stage");
    fixture.git(&["switch", "-q", "main"]);
    fixture.git(&["merge", "--ff-only", "stage"]);
    let waiting = render_held(root, None).unwrap();
    assert_eq!(waiting.runner_pin, Some("a".repeat(40)));
    assert_eq!(drift(root, &waiting.outputs), Vec::<String>::new());
    fixture.git(&["switch", "-qc", "activate"]);
    fixture.write(POLICY_FILE, POLICY);
    fixture.write(PROJECT_FILE, &target);
    let next = render_held(root, None).unwrap();
    assert_eq!(next.runner_pin, Some("b".repeat(64)));
    assert_eq!(next.held, Vec::<String>::new());
    assert_eq!(drift(root, &next.outputs).len(), 2);
    for file in [
        ".github/workflows/ci.yml",
        ".github/workflows/scheduled.yml",
    ] {
        let workflow = text_of(&next.outputs, file);
        assert!(workflow.contains(&"3".repeat(64)) && workflow.contains(&"4".repeat(64)));
    }
    write(root, &next.outputs).unwrap();
    assert_eq!(
        drift(root, &render_held(root, None).unwrap().outputs),
        Vec::<String>::new()
    );
    let stale = render_held(root, Some(base.trim())).unwrap();
    assert_eq!(stale.runner_pin, Some("a".repeat(40)));
    assert_eq!(drift(root, &stale.outputs).len(), 2);
}

#[test]
fn runner_upgrade_refuses_extra_or_partial_changes() {
    let (active, proposed, target) = pins();
    let fixture = sync_main("runner_upgrade_mismatch", &active);
    fixture.write(POLICY_FILE, &proposed);
    fixture.commit("stage");
    fixture.git(&["switch", "-qc", "activate"]);
    fixture.write(PROJECT_FILE, &target);
    let refused = || {
        let error = render_held(fixture.root(), None).unwrap_err();
        assert!(error.to_string().contains("runner_upgrade"), "{error}");
    };
    refused();
    fixture.write(POLICY_FILE, POLICY);
    for wrong in [
        active.replace(&"1".repeat(64), &"3".repeat(64)),
        active.replace(&"2".repeat(64), &"4".repeat(64)),
        target.replace(&"b".repeat(64), &"e".repeat(64)),
        target.replace(&"3".repeat(64), &"1".repeat(64)),
        target.replace(&"4".repeat(64), &"2".repeat(64)),
        target.replace("setup = []", "setup = ['echo changed']"),
        target.replace("rust_on_runner_miss = true", "rust_on_runner_miss = false"),
        target.replace("login = \"owner\"", "login = \"other\""),
        format!("{target}[next_ci]\nrunner_rev = '{}'\n", "b".repeat(64)),
    ] {
        fixture.write(PROJECT_FILE, &wrong);
        refused();
    }
    fixture.write(PROJECT_FILE, &active);
    assert_eq!(
        render_held(fixture.root(), None).unwrap().held,
        Vec::<String>::new()
    );
}

#[test]
fn runner_upgrade_rejects_stale_or_unsupported_policy_values() {
    let (active, proposed, target) = pins();
    let fixture = sync_main("runner_upgrade_bad", &active);
    for invalid in [
        proposed.replace(&"a".repeat(40), &"e".repeat(40)),
        proposed.replace(&"3".repeat(64), &"1".repeat(64)),
        proposed.replace(&"4".repeat(64), &"2".repeat(64)),
        proposed.replace("file:", "missing:"),
        format!("{proposed}setup = ['echo changed']\n"),
        format!("{proposed}require_runner_binary = false\n"),
    ] {
        fixture.write(POLICY_FILE, &invalid);
        let rev = fixture.commit("invalid proposal");
        fixture.write(POLICY_FILE, POLICY);
        fixture.write(PROJECT_FILE, &target);
        let error = render_held(fixture.root(), Some(rev.trim())).unwrap_err();
        assert!(error.to_string().contains("runner_upgrade"), "{error}");
        fixture.write(PROJECT_FILE, &active);
    }
}

#[test]
fn runner_upgrade_checks_the_proposal_before_activation() {
    let (active, proposed, _) = pins();
    let fixture = sync_main("runner_upgrade_stage", &active);
    fixture.git(&["switch", "-qc", "stage"]);
    let refused = || {
        let error = render_held(fixture.root(), None).unwrap_err();
        assert!(error.to_string().contains("runner_upgrade"), "{error}");
    };
    fixture.write(
        POLICY_FILE,
        &proposed.replace(&"4".repeat(64), &"2".repeat(64)),
    );
    refused();
    fixture.write(POLICY_FILE, &proposed);
    fixture.write(
        PROJECT_FILE,
        &format!("{active}[next_ci]\nrunner_rev = '{}'\n", "a".repeat(40)),
    );
    refused();
}
