//! Which commits are found, by the rules of `verify`.

use super::*;
use crate::fixture::Fixture;

type Pairs<'a> = &'a [(&'a str, &'a str)];

fn goal(fixture: &Fixture, target: Option<&str>, vars: Pairs<'_>) -> Goal {
    let vars = |name: &str| {
        let found = vars.iter().find(|(key, _)| *key == name);
        found.map(|(_, value)| (*value).to_owned())
    };
    let mut objects = Objects::open(fixture.root()).unwrap();
    find(fixture.root(), target, 4, &vars, &mut objects).unwrap()
}

fn bases(goal: &Goal) -> Result<Vec<String>, Reason> {
    let bases = goal.bases.as_ref().map_err(|why| *why)?;
    Ok(bases.iter().map(ObjectId::to_string).collect())
}

/// `main` with two commits, and `feat` with one more after the first. Gives all three.
fn branches(name: &str) -> (Fixture, [String; 3]) {
    let fixture = Fixture::new(name);
    fixture.git_init();
    fixture.write("a", "1");
    let start = fixture.commit("start");
    fixture.write("b", "1");
    let main = fixture.commit("main");
    fixture.git(&["checkout", "-q", "-b", "feat", &start]);
    fixture.write("c", "1");
    let feat = fixture.commit("feat");
    (fixture, [start, main, feat])
}

#[test]
fn a_local_branch_is_compared_with_main() {
    let (fixture, [start, main, feat]) = branches("target_local");
    let found = goal(&fixture, None, &[]);
    assert_eq!(bases(&found), Ok(vec![start.clone()]));
    let id = |text: &str| ObjectId::parse(text).unwrap();
    assert_eq!(found.branch, Some((id(&main), id(&feat))));
    assert_eq!(bases(&goal(&fixture, Some("main"), &[])), Ok(vec![start]));
    assert_eq!(
        bases(&goal(&fixture, Some(&main[..12]), &[]))
            .unwrap()
            .len(),
        1
    );
}

#[test]
fn the_name_of_the_project_counts() {
    let (fixture, [start, ..]) = branches("target_configured");
    fixture.git(&["branch", "-q", "-m", "main", "trunk"]);
    assert_eq!(bases(&goal(&fixture, None, &[])), Err(Reason::NoMergeBase));
    fixture.write(
        "harness/project.toml",
        "[project]\nname = \"demo\"\n[workspace]\ndefault_branch = \"trunk\"\n",
    );
    assert_eq!(bases(&goal(&fixture, None, &[])), Ok(vec![start]));
}

#[test]
fn a_branch_that_names_itself_has_no_base() {
    let (fixture, [_, main, _]) = branches("target_itself");
    fixture.git(&["checkout", "-q", "main"]);
    assert_eq!(bases(&goal(&fixture, None, &[])), Err(Reason::NoMergeBase));
    // The same commit under another name, and a merge of it.
    fixture.git(&["checkout", "-q", "-b", "other"]);
    assert_eq!(bases(&goal(&fixture, None, &[])), Err(Reason::NoMergeBase));
    fixture.git(&["checkout", "-q", "feat"]);
    fixture.git(&["merge", "-q", "--no-edit", "main"]);
    assert_eq!(bases(&goal(&fixture, None, &[])), Err(Reason::NoMergeBase));
    // `origin/HEAD` is no file of the branch, so its name is trusted.
    fixture.git(&["update-ref", "refs/remotes/origin/main", &main]);
    fixture.git(&[
        "symbolic-ref",
        "refs/remotes/origin/HEAD",
        "refs/remotes/origin/main",
    ]);
    assert_eq!(bases(&goal(&fixture, None, &[])), Ok(vec![main]));
}

/// The current branch is named, and `origin` has other commits of it.
#[test]
fn a_checkout_of_the_default_branch_has_no_base_without_origin_head() {
    let (fixture, [start, ..]) = branches("target_current");
    fixture.git(&["checkout", "-q", "main"]);
    fixture.git(&["update-ref", "refs/remotes/origin/main", &start]);
    assert_eq!(bases(&goal(&fixture, None, &[])), Err(Reason::NoMergeBase));
    fixture.git(&["checkout", "-q", "-b", "fresh"]);
    assert_eq!(bases(&goal(&fixture, None, &[])), Ok(vec![start]));
}

#[test]
fn a_default_branch_of_origin_that_is_gone_keeps_its_name() {
    let (fixture, [start, ..]) = branches("target_dangling");
    fixture.git(&[
        "symbolic-ref",
        "refs/remotes/origin/HEAD",
        "refs/remotes/origin/old",
    ]);
    assert_eq!(bases(&goal(&fixture, None, &[])), Err(Reason::NoMergeBase));
    fixture.git(&["branch", "-q", "old", "main"]);
    assert_eq!(bases(&goal(&fixture, None, &[])), Ok(vec![start]));
}

#[test]
fn without_a_common_commit_there_is_no_base() {
    let empty = Fixture::new("target_unborn");
    empty.git_init();
    let found = goal(&empty, None, &[]);
    assert_eq!(
        (found.head, bases(&found)),
        (None, Err(Reason::NoMergeBase))
    );

    let (fixture, _) = branches("target_unrelated");
    fixture.git(&["checkout", "-q", "--orphan", "alone"]);
    fixture.commit("alone");
    assert_eq!(bases(&goal(&fixture, None, &[])), Err(Reason::NoMergeBase));
    fixture.commit("second");
    assert_eq!(bases(&goal(&fixture, None, &[])), Err(Reason::NoMergeBase));
    assert_eq!(
        bases(&goal(&fixture, Some("nope"), &[])),
        Err(Reason::NoMergeBase)
    );
    let mut objects = Objects::open(fixture.root()).unwrap();
    for bad in ["", "--all", "a\nb"] {
        let error = find(fixture.root(), Some(bad), 4, &|_| None, &mut objects).unwrap_err();
        assert!(matches!(error, HarnessError::Usage(_)), "{bad:?}: {error}");
    }
}

#[test]
fn a_shallow_clone_says_that_commits_are_missing() {
    let (fixture, [_, _, feat]) = branches("target_shallow");
    fixture.write(".git/shallow", &format!("{feat}\n"));
    assert_eq!(
        bases(&goal(&fixture, None, &[])),
        Err(Reason::ShallowHistory)
    );
    let named = goal(&fixture, Some("main"), &[]);
    assert_eq!(bases(&named), Err(Reason::ShallowHistory));
    assert_eq!(bases(&goal(&fixture, Some("feat"), &[])), Ok(vec![feat]));
}

/// The newest common commit stands behind the cut, and an older one is still reached.
#[test]
fn a_shallow_clone_does_not_offer_an_older_base() {
    let (fixture, [start, main, _]) = branches("target_shallow_older");
    fixture.git(&["merge", "-q", "--no-edit", "main"]);
    fixture.write("d", "1");
    let cut = fixture.commit("after the merge");
    fixture.git(&["branch", "-q", "old", &start]);
    assert_eq!(
        bases(&goal(&fixture, Some("main"), &[])),
        Ok(vec![main.clone()])
    );
    // The way to `main` is cut, and a second one to `start` is not.
    fixture.git(&["checkout", "-q", "-b", "side", "old"]);
    fixture.write("e", "1");
    fixture.commit("side");
    fixture.git(&["merge", "-q", "--no-edit", &cut]);
    fixture.write(".git/shallow", &format!("{cut}\n"));
    assert_eq!(
        bases(&goal(&fixture, Some("main"), &[])),
        Err(Reason::ShallowHistory)
    );
    // A cut behind the base hides nothing.
    fixture.write(".git/shallow", &format!("{start}\n"));
    assert_eq!(bases(&goal(&fixture, Some("main"), &[])), Ok(vec![main]));
}

#[test]
fn two_branches_that_merged_each_other_have_two_bases() {
    let (fixture, [_, main, feat]) = branches("target_crossed");
    fixture.git(&["merge", "-q", "--no-edit", "main"]);
    fixture.git(&["checkout", "-q", "main"]);
    fixture.git(&["merge", "-q", "--no-edit", &feat]);
    fixture.git(&["commit", "-q", "--amend", "-m", "other"]);
    let mut both = vec![main, feat];
    both.sort();
    assert_eq!(bases(&goal(&fixture, Some("feat"), &[])), Ok(both));
    let mut objects = Objects::open(fixture.root()).unwrap();
    let few = find(fixture.root(), Some("feat"), 1, &|_| None, &mut objects).unwrap();
    assert_eq!((bases(&few), few.branch), (Err(Reason::TooManyBases), None));
}

#[test]
fn a_ci_run_names_its_branch() {
    let (fixture, [start, ..]) = branches("target_ci");
    fixture.git(&["branch", "-q", "-m", "main", "trunk"]);
    let request = [
        ("GITHUB_EVENT_NAME", "pull_request"),
        ("GITHUB_BASE_REF", "trunk"),
    ];
    assert_eq!(
        bases(&goal(&fixture, None, &request)),
        Ok(vec![start.clone()])
    );
    let nameless = [("GITHUB_EVENT_NAME", "pull_request")];
    assert_eq!(
        bases(&goal(&fixture, None, &nameless)),
        Err(Reason::NoMergeBase)
    );
    let schedule = [
        ("GITHUB_EVENT_NAME", "schedule"),
        ("GITHUB_REF", "refs/heads/trunk"),
    ];
    assert_eq!(
        bases(&goal(&fixture, None, &schedule)),
        Ok(vec![start.clone()])
    );
    let event =
        r#"{"repository":{"default_branch":"trunk"},"pull_request":{"base":{"ref":"trunk"}}}"#;
    fixture.write("event.json", event);
    let path = fixture.root().join("event.json");
    let path = path.to_str().unwrap();
    for name in ["push", "pull_request_review"] {
        let vars = [("GITHUB_EVENT_NAME", name), ("GITHUB_EVENT_PATH", path)];
        assert_eq!(
            bases(&goal(&fixture, None, &vars)),
            Ok(vec![start.clone()]),
            "{name}"
        );
    }
}

/// GitHub merged the pull request for the run, and then the target took it in.
#[test]
fn a_preview_keeps_its_first_parent() {
    let (fixture, [_, main, feat]) = branches("target_preview");
    fixture.git(&["checkout", "-q", "main"]);
    fixture.git(&["merge", "-q", "--no-ff", "--no-edit", "feat"]);
    let merge = fixture.git(&["rev-parse", "HEAD"]);
    fixture.write("d", "1");
    fixture.commit("later");
    fixture.git(&["checkout", "-q", "--detach", &merge]);
    let event = |base: &str| {
        let text = format!(
            r#"{{"pull_request":{{"base":{{"ref":"main","sha":"{base}"}},"head":{{"sha":"{feat}"}}}}}}"#
        );
        fixture.write("event.json", &text);
    };
    let path = fixture.root().join("event.json");
    let vars = [
        ("GITHUB_EVENT_NAME", "pull_request"),
        ("GITHUB_REF", "refs/pull/7/merge"),
        ("GITHUB_SHA", merge.as_str()),
        ("GITHUB_BASE_REF", "main"),
        ("GITHUB_EVENT_PATH", path.to_str().unwrap()),
    ];
    event(&main);
    let found = goal(&fixture, None, &vars);
    assert_eq!(bases(&found), Ok(vec![main]));
    assert_eq!(found.branch.unwrap().1.to_string(), feat);
    event(&feat);
    assert_eq!(
        bases(&goal(&fixture, None, &vars)),
        Err(Reason::NoMergeBase)
    );
}
