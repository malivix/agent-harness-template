//! An import alias names the same library. Local modules are not libraries.
use super::{changed, found, outcome};
use crate::engine::answer::{Newness, Outcome, Reason};
use crate::parsers::facts::Case;

const ROW: &str = "ways-to-do-one-job";

#[test]
fn library_comparison_requires_explicit_selection() {
    use crate::measures::{Catalog, RunWhen, run};
    let catalog = Catalog::load().unwrap();
    let row = catalog.find(ROW).unwrap();
    assert!(!run::is_due(row, RunWhen::Verify));
    assert!(run::is_due(row, RunWhen::Schedule));
}

fn before(major: usize, minor: usize, added: &str) -> Case {
    let a = "import requests as r\n".repeat(major);
    let b = "from httpx import Client\n".repeat(minor);
    changed(
        &[("a.py", &a), ("b.py", &b), ("c.py", "")],
        &[("c.py", added)],
    )
}

#[test]
fn four_fifths_counts_but_a_smaller_lead_does_not() {
    let new = "import aiohttp as another\nimport aiohttp\n";
    let rows = found(outcome(ROW, &before(4, 1, new)));
    assert_eq!(rows.len(), 1);
    let (f, age) = &rows[0];
    assert_eq!(*age, Newness::New);
    assert_eq!(f.place.name.as_deref(), Some("python http aiohttp"));
    assert_eq!(super::path_of(f), "c.py");
    assert_eq!(f.place.lines.unwrap().first, 1);
    assert!(f.text.contains("requests"), "{f:?}");
    assert_eq!(found(outcome(ROW, &before(3, 1, new))), []);
}

#[test]
fn first_choice_minority_and_alias_are_not_new_alternatives() {
    for case in [
        before(0, 0, "import requests\n"),
        before(4, 1, "import httpx as http\n"),
        before(1, 0, "import requests.api as api\n"),
    ] {
        assert!(matches!(outcome(ROW, &case), Outcome::Clear { .. }));
    }
}

#[test]
fn local_module_and_another_language_cannot_make_an_alternative() {
    let mut case = before(1, 0, "import httpx\n");
    case.files.insert("httpx.py".into(), "X=1\n".into());
    case.files
        .insert("other.ts".into(), "import 'axios';\n".into());
    assert!(matches!(outcome(ROW, &case), Outcome::Clear { .. }));
}

#[test]
fn an_unclear_link_or_a_missing_base_leaves_the_question_open() {
    let mut case = before(1, 0, "import httpx\n");
    case.base = None;
    assert!(
        matches!(outcome(ROW,&case),Outcome::Unknown{why,..} if why.contains(&Reason::NoMergeBase))
    );
    let mut missing = before(1, 0, "import httpx\n");
    missing
        .files
        .insert("gap.ts".into(), "import './missing';\n".into());
    assert!(
        matches!(outcome(ROW,&missing),Outcome::Unknown{why,..} if why.contains(&Reason::UnclearLink))
    );
    let receiver = before(1, 0, "def fetch(receiver):\n    receiver.get()\n");
    assert!(
        matches!(outcome(ROW, &receiver), Outcome::Unknown {why,..} if why.contains(&Reason::UnclearLink))
    );
}

#[test]
fn only_a_shared_mapping_can_extend_the_table() {
    let extra = "[[library]]\nlanguage='python'\npackage='another_client'\njob='http'\n";
    let mut case = before(1, 0, "import another_client\n");
    let file = "harness/declared.toml";
    case.files.insert(file.into(), extra.into());
    assert!(matches!(outcome(ROW, &case), Outcome::Clear { .. }));
    case.base
        .as_mut()
        .unwrap()
        .insert(file.into(), extra.into());
    let rows = found(outcome(ROW, &case));
    assert_eq!(rows.len(), 1);
    assert_eq!(
        rows[0].0.place.name.as_deref(),
        Some("python http another_client")
    );
}
