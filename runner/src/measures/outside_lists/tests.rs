//! Dated versions compared against the same target on both sides.
use crate::adapters::{Evidence, EvidenceFact, Request};
use crate::engine::answer::{Amount, Outcome};
use crate::measures::{Catalog, Crossing, Judged};
use crate::parsers::facts::{Beside, Case};

const ROW: &str = "technical-lag";
const OLD: &str = "golang/example.org/a@v1.0.0";
const NEW: &str = "golang/example.org/a@v1.1.0";
const FILE: &str = "lib/go.mod";

fn sample() -> (Case, Evidence) {
    let files = |version: &str| {
        [(
            FILE.to_owned(),
            format!("module example.org/app\nrequire example.org/a {version}\n"),
        )]
        .into()
    };
    let case = Case {
        files: files("v1.0.0"),
        base: Some(files("v1.1.0")),
        ..Case::default()
    };
    let request = Request {
        adapter: "outside_lists".into(),
        id: "sample".into(),
        ..Request::default()
    };
    let mut reports = Evidence::begin(&request, "registry-releases", "1");
    reports
        .done
        .insert(ROW.into(), vec![OLD.into(), NEW.into()]);
    for (name, date, value) in [(NEW, "2025-01-12", 0.), (OLD, "2025-01-01", 11.)] {
        reports.facts.push(EvidenceFact {
            row: ROW.into(),
            item: name.into(),
            name: Some(name.into()),
            value,
            unit: Some("days".into()),
            text: Some(format!("2025-01-31 {date} 2025-01-12")),
            base: None,
            path: None,
            line: None,
            tries: None,
        });
    }
    (case, reports)
}

fn answer(case: &Case, reports: &Evidence) -> Judged {
    let catalog = Catalog::load().unwrap();
    let row = catalog.find(ROW).unwrap();
    case.judge(
        row,
        &super::UNIT,
        Beside {
            evidence: Some(reports),
            ..Beside::NOTHING
        },
    )
    .unwrap()
}

#[test]
fn the_older_of_two_versions_has_more_lag_even_when_it_is_listed_last() {
    let (case, reports) = sample();
    let judged = answer(&case, &reports);
    let Outcome::Found { rows, open, .. } = judged.outcome else {
        panic!("{judged:?}")
    };
    assert!(open.is_empty(), "{open:?}");
    assert_eq!(rows.len(), 2);
    let index = rows
        .iter()
        .position(|(f, _)| f.place.name.as_deref() == Some(OLD))
        .unwrap();
    assert_eq!(rows[index].0.sides.head.amount, Amount::Number(11.));
    assert_eq!(judged.crossings[index], Crossing::Beyond);
    assert_eq!(judged.crossings[1 - index], Crossing::NoMark);
}

#[test]
fn the_request_covers_every_side_once_including_indirect_modules_but_not_go_sum_history() {
    use crate::engine::{Work, facts::FactSet};
    use crate::formats::{FormatFile, Formats};
    use std::{path::Path, sync::Arc};
    let read = |path: &str, text: &str| {
        let mut data = Formats::default();
        let path = Arc::from(Path::new(path));
        data.read(
            &FormatFile { path: &path, text },
            &Work::new(u64::MAX, None, FactSet::ALL),
        );
        assert!(data.gaps.is_empty(), "{data:?}");
        data
    };
    let head = read(
        FILE,
        "module example.org/app\nrequire example.org/a v1.0.0\n",
    );
    let other = read(
        FILE,
        "module example.org/app\nrequire example.org/a v1.1.0 // indirect\n",
    );
    let history = read("lib/go.sum", "example.org/b v1.0.0 h1:A\n");
    let npm = read(
        "lib/package-lock.json",
        r#"{"lockfileVersion":3,"packages":{"node_modules/@scope/a":{"version":"1.0.0","resolved":"https://registry.npmjs.org/@scope/a/-/a-1.0.0.tgz"}}}"#,
    );
    let bases = [head.clone(), other, history, npm];
    assert_eq!(
        super::release_items(&head, &bases),
        [OLD, NEW, "npm/@scope/a@1.0.0"]
    );
}

#[test]
fn a_contradictory_lookup_cannot_be_a_measured_downgrade() {
    for index in 0..6 {
        let (case, mut reports) = sample();
        match index {
            0 => reports.facts[1].value = 12.,
            1 => reports.facts[1].item = NEW.into(),
            2 => reports.facts.push(reports.facts[1].clone()),
            3 => reports.facts[1].unit = Some("years".into()),
            4 => reports.facts[0].text = Some("2025-01-30 2025-01-12 2025-01-12".into()),
            _ => reports.facts[1].base = Some(0.),
        }
        let result = answer(&case, &reports);
        assert!(
            matches!(result.outcome, Outcome::Unknown { .. }),
            "{index} {result:?}"
        );
    }
}

#[test]
fn an_unread_package_on_either_side_must_not_look_complete() {
    for (path, text) in [
        (
            "other/Cargo.lock",
            "version=4\n[[package]]\nname='local'\nversion='1.0.0'\nsource=7\n",
        ),
        (
            "other/package-lock.json",
            r#"{"lockfileVersion":4,"packages":{}}"#,
        ),
        ("other/uv.lock", "version=1\npackage='not a table'\n"),
    ] {
        for on_base in [false, true] {
            let (mut case, report) = sample();
            let files = if on_base {
                case.base.as_mut().unwrap()
            } else {
                &mut case.files
            };
            files.insert(path.into(), text.into());
            let judged = answer(&case, &report);
            assert!(
                matches!(judged.outcome, Outcome::Unknown { .. }),
                "{path} {on_base} {judged:?}"
            );
        }
    }
}

#[test]
fn no_base_keeps_the_number_and_the_comparison_gap() {
    let (mut case, mut report) = sample();
    case.base = None;
    report.facts.swap_remove(0);
    report.done.insert(ROW.into(), vec![OLD.into()]);
    let result = answer(&case, &report);
    assert!(
        matches!(result.outcome, Outcome::Found { .. }),
        "{result:?}"
    );
    assert!(
        result.crossings.contains(&Crossing::NotComparable),
        "{result:?}"
    );
}

#[test]
fn an_omission_does_not_hide_an_independent_downgrade() {
    use crate::adapters::LeftOut;
    use crate::engine::answer::Reason;
    let (mut case, mut report) = sample();
    case.files
        .get_mut(FILE)
        .unwrap()
        .push_str("require example.org/b v2.0.0\n");
    report.left_out.push(LeftOut::new(
        ROW,
        "golang/example.org/b@v2.0.0",
        Reason::ItemLeftOut,
    ));
    let judged = answer(&case, &report);
    let Outcome::Found { rows, open, .. } = judged.outcome else {
        panic!("{judged:?}")
    };
    assert_eq!(rows.len(), 1);
    assert_eq!(judged.crossings, [Crossing::Beyond]);
    assert!(open.iter().any(|g| g.reason == Reason::ItemLeftOut));
}

#[test]
fn a_registry_chosen_by_local_npm_settings_has_no_public_identity() {
    use crate::engine::{Work, facts::FactSet};
    use crate::formats::{FormatFile, Formats};
    use std::{path::Path, sync::Arc};
    let path = Arc::from(Path::new("package-lock.json"));
    let text = r#"{"lockfileVersion":3,"packages":{"node_modules/a":{"version":"1.0.0"}}}"#;
    let mut formats = Formats::default();
    formats.read(
        &FormatFile { path: &path, text },
        &Work::new(u64::MAX, None, FactSet::ALL),
    );
    assert_eq!(formats.locks.len(), 1);
    assert_eq!(super::release_items(&formats, &[]), Vec::<String>::new());
}

const MEMORY: &str = "version-from-memory";
fn new_direct(days: u16) -> (Case, Evidence) {
    let (mut case, mut report) = sample();
    case.base = Some([(FILE.into(), "module example.org/app\n".into())].into());
    report.done = [(MEMORY.into(), vec![OLD.into()])].into();
    report.facts.retain(|f| f.item == OLD);
    let fact = &mut report.facts[0];
    fact.row = MEMORY.into();
    fact.value = days.into();
    assert!(matches!(days, 180 | 181));
    let used = if days == 181 {
        "2025-01-01"
    } else {
        "2025-01-02"
    };
    fact.text = Some(format!("2025-07-09 {used} 2025-07-01"));
    (case, report)
}

fn memory(case: &Case, report: &Evidence) -> Judged {
    let catalog = Catalog::load().unwrap();
    let row = catalog.find(MEMORY).unwrap();
    case.judge(
        row,
        &super::UNIT,
        Beside {
            evidence: Some(report),
            ..Beside::NOTHING
        },
    )
    .unwrap()
}

#[test]
fn newly_direct_is_measured_even_if_it_was_previously_indirect() {
    for days in [180, 181] {
        let (mut case, report) = new_direct(days);
        case.base
            .as_mut()
            .unwrap()
            .get_mut(FILE)
            .unwrap()
            .push_str("require example.org/a v1.0.0 // indirect\n");
        let result = memory(&case, &report);
        let Outcome::Found { rows, open, .. } = result.outcome else {
            panic!("{result:?}")
        };
        assert_eq!(open, []);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].0.sides.head.amount, Amount::Number(days.into()));
        assert_eq!(rows[0].0.place.lines.unwrap().first, 2);
        assert_eq!(
            result.crossings,
            [if days == 181 {
                Crossing::Beyond
            } else {
                Crossing::Within
            }]
        );
    }
}

#[test]
fn a_new_pin_cannot_excuse_itself() {
    let (mut case, report) = new_direct(181);
    let reason = format!(
        "[[allow]]\nrow='{MEMORY}'\nplace='{OLD}'\nreason='required by current hardware'\nuntil='2025-07-09'\n"
    );
    let policy = "harness/declared.toml";
    case.files.insert(policy.into(), reason.clone());
    assert_eq!(memory(&case, &report).crossings, [Crossing::Beyond]);
    for (date, crossing) in [
        ("2025-07-09", Crossing::NoMark),
        ("2025-07-08", Crossing::Beyond),
    ] {
        case.base
            .as_mut()
            .unwrap()
            .insert(policy.into(), reason.replace("2025-07-09", date));
        assert_eq!(memory(&case, &report).crossings, [crossing]);
    }
}
#[test]
fn one_week_is_too_young_and_a_missing_base_cannot_clear_a_choice() {
    let (mut case, mut report) = new_direct(181);
    case.base = None;
    assert!(matches!(
        memory(&case, &report).outcome,
        Outcome::Unknown { .. }
    ));
    case.base = Some(std::collections::BTreeMap::new());
    report.facts[0].text = Some("2025-07-08 2025-01-01 2025-07-01".into());
    assert!(matches!(
        memory(&case, &report).outcome,
        Outcome::Unknown { .. }
    ));
}

#[test]
fn the_direct_version_comes_from_the_adjacent_lock_and_must_match_the_manifest() {
    for (manifest, text, lock, data, key) in [
        (
            "Cargo.toml",
            "[package]\nname='app'\nversion='1.0.0'\n[dependencies]\npaint='1.2'\n",
            "Cargo.lock",
            "version=4\n[[package]]\nname='app'\nversion='1.0.0'\ndependencies=['paint']\n[[package]]\nname='paint'\nversion='1.2.3'\nsource='registry+https://github.com/rust-lang/crates.io-index'\n",
            "cargo/paint@1.2.3",
        ),
        (
            "pyproject.toml",
            "[project]\nname='app'\ndependencies=['New_Paint==1.2.3']\n",
            "uv.lock",
            "version=1\n[[package]]\nname='app'\nversion='1.0.0'\nsource={virtual='.'}\ndependencies=[{name='new-paint'}]\n[[package]]\nname='new-paint'\nversion='1.2.3'\nsource={registry='https://pypi.org/simple'}\n",
            "pypi/new-paint@1.2.3",
        ),
        (
            "package.json",
            r#"{"name":"app","dependencies":{"paint":"^1.2.0"}}"#,
            "package-lock.json",
            r#"{"lockfileVersion":3,"packages":{"":{"name":"app","dependencies":{"paint":"^1.2.0"}},"node_modules/paint":{"version":"1.2.3","resolved":"https://registry.npmjs.org/paint/-/paint-1.2.3.tgz"}}}"#,
            "npm/paint@1.2.3",
        ),
    ] {
        let (mut case, mut report) = new_direct(181);
        case.base = Some(std::collections::BTreeMap::new());
        case.files = [
            (manifest.to_owned(), text.to_owned()),
            (lock.into(), data.into()),
        ]
        .into();
        report.done.insert(MEMORY.into(), vec![key.into()]);
        report.facts[0].name = Some(key.into());
        report.facts[0].item = key.into();
        let correct = memory(&case, &report);
        assert_eq!(
            correct.crossings,
            [Crossing::Beyond],
            "{manifest} {correct:?}"
        );
        case.files
            .insert(manifest.into(), text.replace("1.2", "3.2"));
        let wrong = memory(&case, &report);
        assert!(
            matches!(wrong.outcome, Outcome::Unknown { .. }),
            "{manifest} {wrong:?}"
        );
    }
}

#[test]
fn an_unresolved_new_package_keeps_an_independent_finding() {
    let (mut case, report) = new_direct(181);
    case.files.insert(
        "other/package.json".into(),
        r#"{"dependencies":{"unresolved":"^3.0.0"}}"#.into(),
    );
    let result = memory(&case, &report);
    let Outcome::Found { open, .. } = result.outcome else {
        panic!("{result:?}")
    };
    assert_eq!(result.crossings, [Crossing::Beyond]);
    assert!(open.iter().any(|g| g.path.ends_with("other/package.json")));
}

#[test]
fn an_existing_direct_package_is_not_new_when_its_manifest_moves() {
    let (mut case, mut report) = new_direct(181);
    case.base = Some(
        [(
            "prior/go.mod".to_owned(),
            case.files[FILE].replace("v1.0.0", "v1.1.0"),
        )]
        .into(),
    );
    report.facts.clear();
    report.done.insert(MEMORY.into(), vec![]);
    let result = memory(&case, &report);
    assert!(
        matches!(
            result.outcome,
            Outcome::Clear { .. } | Outcome::NotHere | Outcome::NoneNew { .. }
        ),
        "{result:?}"
    );
}

#[test]
fn a_direct_declaration_with_no_eligible_target_stays_unknown() {
    use crate::adapters::LeftOut;
    use crate::engine::answer::Reason;
    let (case, mut report) = new_direct(181);
    report.facts.clear();
    report.done.insert(MEMORY.into(), vec![]);
    report
        .left_out
        .push(LeftOut::new(MEMORY, OLD, Reason::NoEligibleRelease));
    let result = memory(&case, &report);
    let Outcome::Unknown { why, .. } = result.outcome else {
        panic!("{result:?}")
    };
    assert!(why.contains(&Reason::NoEligibleRelease));
}

#[test]
fn an_unrelated_lock_does_not_hide_a_new_direct_requirement() {
    for (path, text) in [
        ("elsewhere/yarn.lock", "old yarn format"),
        (
            "elsewhere/package-lock.json",
            r#"{"lockfileVersion":3,"packages":{"node_modules/other":{"version":"1.0.0"}}}"#,
        ),
    ] {
        let (mut case, report) = new_direct(181);
        case.files.insert(path.into(), text.into());
        let result = memory(&case, &report);
        assert_eq!(result.crossings, [Crossing::Beyond], "{result:?}");
    }
}

#[test]
fn malformed_or_nonpublic_declarations_do_not_establish_a_comparison() {
    for (file, bad) in [
        (
            "Cargo.toml",
            "[dependencies]\npaint={version='1.2',registry='other'}\n",
        ),
        ("Cargo.toml", "dependencies=[]\n"),
        ("pyproject.toml", "[project]\ndependencies='paint'\n"),
        ("package.json", r#"{"dependencies":["paint"]}"#),
    ] {
        let (mut case, report) = new_direct(181);
        case.base.as_mut().unwrap().insert(file.into(), bad.into());
        let result = memory(&case, &report);
        assert!(
            matches!(result.outcome, Outcome::Unknown { .. }),
            "{file} {result:?}"
        );
    }
}

#[test]
fn a_package_of_another_workspace_or_a_transitive_lock_is_not_a_direct_selection() {
    for name in ["tools/package.json", "package.json"] {
        let (mut case, mut report) = new_direct(181);
        let target = "npm/paint@1.2.3";
        case.base = Some(std::collections::BTreeMap::new());
        case.files=[(name.into(),r#"{"name":"app","dependencies":{"paint":"^1.2.0"}}"#.into()),
            ("package-lock.json".into(),r#"{"lockfileVersion":3,"packages":{"node_modules/parent/node_modules/paint":{"version":"1.2.3","resolved":"https://registry.npmjs.org/paint/-/paint-1.2.3.tgz"}}}"#.into())].into();
        report.done.insert(MEMORY.into(), vec![target.into()]);
        report.facts[0].name = Some(target.into());
        report.facts[0].item = target.into();
        let result = memory(&case, &report);
        assert!(
            matches!(result.outcome, Outcome::Unknown { .. }),
            "{name} {result:?}"
        );
    }
}

#[test]
fn the_two_rules_cannot_disagree_on_when_the_same_version_was_published() {
    let (case, mut report) = new_direct(181);
    let mut other = report.facts[0].clone();
    other.row = ROW.into();
    other.text = Some("2025-07-09 2025-01-02 2025-07-02".into());
    report.facts.push(other);
    report.done.insert(ROW.into(), vec![OLD.into()]);
    for result in [answer(&case, &report), memory(&case, &report)] {
        assert!(
            matches!(result.outcome, Outcome::Unknown { .. }),
            "{result:?}"
        );
    }
}

#[test]
fn a_competing_unread_lock_in_the_same_folder_is_a_gap() {
    let (mut case, mut report) = new_direct(181);
    let key = "npm/paint@1.2.3";
    case.files=[
        ("package.json".into(),r#"{"name":"app","dependencies":{"paint":"1.2.3"}}"#.into()),
        ("package-lock.json".into(),r#"{"lockfileVersion":3,"packages":{"":{"name":"app","dependencies":{"paint":"1.2.3"}},"node_modules/paint":{"version":"1.2.3","resolved":"https://registry.npmjs.org/paint/-/paint-1.2.3.tgz"}}}"#.into())
    ].into();
    report.done.insert(MEMORY.into(), vec![key.into()]);
    report.facts[0].name = Some(key.into());
    report.facts[0].item = key.into();
    for other in ["yarn.lock", "pnpm-lock.yaml"] {
        case.files.insert(other.into(), "[invalid".into());
        let result = memory(&case, &report);
        assert!(
            matches!(result.outcome, Outcome::Unknown { .. }),
            "{other} {result:?}"
        );
        case.files.remove(other);
    }
}

#[test]
fn a_local_replacement_is_not_an_existing_public_dependency() {
    let (mut case, report) = new_direct(181);
    case.base.as_mut().unwrap().insert(
        FILE.into(),
        format!("{}replace example.org/a => ../local\n", case.files[FILE]),
    );
    let result = memory(&case, &report);
    assert!(
        matches!(result.outcome, Outcome::Unknown { .. }),
        "{result:?}"
    );
}

#[test]
fn an_alias_cannot_lend_its_public_version_to_a_private_installation() {
    let (mut case, mut report) = new_direct(181);
    let key = "npm/paint@1.2.3";
    case.files=[
        ("package.json".into(),r#"{"name":"app","dependencies":{"paint":"^1.2.0","alias":"npm:paint@1.2.3"}}"#.into()),
        ("package-lock.json".into(),r#"{"lockfileVersion":3,"packages":{"":{"name":"app","dependencies":{"paint":"^1.2.0","alias":"npm:paint@1.2.3"}},"node_modules/paint":{"version":"1.2.9","resolved":"https://packages.example.org/paint.tgz"},"node_modules/alias":{"name":"paint","version":"1.2.3","resolved":"https://registry.npmjs.org/paint/-/paint-1.2.3.tgz"}}}"#.into())
    ].into();
    report.done.insert(MEMORY.into(), vec![key.into()]);
    report.facts[0].name = Some(key.into());
    report.facts[0].item = key.into();
    let result = memory(&case, &report);
    assert!(
        matches!(result.outcome, Outcome::Unknown { .. }),
        "{result:?}"
    );
}

#[test]
fn the_lock_must_install_the_package_under_the_declared_name() {
    let (mut case, mut report) = new_direct(181);
    let key = "npm/paint@1.2.3";
    case.files=[
        ("package.json".into(),r#"{"name":"app","dependencies":{"paint":"^1.2.0"}}"#.into()),
        ("package-lock.json".into(),r#"{"lockfileVersion":3,"packages":{"":{"name":"app","dependencies":{"alias":"npm:paint@1.2.3"}},"node_modules/alias":{"name":"paint","version":"1.2.3","resolved":"https://registry.npmjs.org/paint/-/paint-1.2.3.tgz"}}}"#.into())
    ].into();
    report.done.insert(MEMORY.into(), vec![key.into()]);
    report.facts[0].name = Some(key.into());
    report.facts[0].item = key.into();
    let result = memory(&case, &report);
    assert!(
        matches!(result.outcome, Outcome::Unknown { .. }),
        "{result:?}"
    );
}

#[test]
fn an_old_pnpm_importer_cannot_supply_an_aliased_release() {
    let (mut case, mut report) = new_direct(181);
    let key = "npm/paint@1.2.3";
    let lock = r"lockfileVersion: '9.0'
importers:
  .:
    dependencies:
      alias:
        specifier: 'npm:paint@1.2.3'
        version: paint@1.2.3
packages:
  paint@1.2.3:
    resolution: {tarball: 'https://registry.npmjs.org/paint/-/paint-1.2.3.tgz'}
snapshots:
  paint@1.2.3: {}
";
    case.files = [
        (
            "package.json".into(),
            r#"{"name":"app","dependencies":{"paint":"^1.2.0"}}"#.into(),
        ),
        ("pnpm-lock.yaml".into(), lock.into()),
    ]
    .into();
    report.done.insert(MEMORY.into(), vec![key.into()]);
    report.facts[0].name = Some(key.into());
    report.facts[0].item = key.into();
    let result = memory(&case, &report);
    assert!(
        matches!(result.outcome, Outcome::Unknown { .. }),
        "{result:?}"
    );
    let valid = lock
        .replace("alias:", "paint:")
        .replace("version: paint@", "version: ")
        .replace("npm:paint@1.2.3", "^1.2.0");
    case.files.insert("pnpm-lock.yaml".into(), valid);
    let measured = memory(&case, &report);
    assert_eq!(measured.crossings, [Crossing::Beyond], "{measured:?}");
    let id = "look-alike-package";
    case.files.insert("pnpm-lock.yaml".into(), lock.into());
    report.done = [(id.into(), vec![key.into()])].into();
    let fact = &mut report.facts[0];
    fact.row = id.into();
    fact.unit = Some("name".into());
    fact.value = 1.;
    fact.text = Some(r#"{"date":"2025-07-09","source":"sample","long_from":16,"near":""}"#.into());
    let catalog = Catalog::load().unwrap();
    let row = catalog.find(id).unwrap();
    let judged = case
        .judge(
            row,
            &super::UNIT,
            Beside {
                evidence: Some(&report),
                ..Beside::NOTHING
            },
        )
        .unwrap();
    let Outcome::Unknown { open, .. } = judged.outcome else {
        panic!("{judged:?}")
    };
    assert!(
        open.iter().any(|g| g.path.to_str() == Some(key)),
        "{open:?}"
    );
}

#[test]
fn the_npm_workspace_member_cannot_speak_for_the_lock_root() {
    let (mut case, mut report) = new_direct(181);
    let key = "npm/paint@1.2.3";
    case.files=[
        ("package.json".into(),r#"{"name":"app","dependencies":{"paint":"1.2.3"}}"#.into()),
        ("package-lock.json".into(),r#"{"lockfileVersion":3,"packages":{"":{"name":"root"},"tools":{"name":"app","dependencies":{"alias":"npm:paint@1.2.3"}},"tools/node_modules/alias":{"name":"paint","version":"1.2.3","resolved":"https://registry.npmjs.org/paint/-/paint-1.2.3.tgz"}}}"#.into())
    ].into();
    report.done.insert(MEMORY.into(), vec![key.into()]);
    report.facts[0].name = Some(key.into());
    report.facts[0].item = key.into();
    let result = memory(&case, &report);
    assert!(
        matches!(result.outcome, Outcome::Unknown { .. }),
        "{result:?}"
    );
}

#[test]
fn spelling_questions_are_for_new_direct_names_only() {
    let id = "look-alike-package";
    let (mut case, mut report) = new_direct(180);
    let catalog = Catalog::load().unwrap();
    let row = catalog.find(id).unwrap();
    report.done = [(id.into(), vec![OLD.into()])].into();
    let fact = &mut report.facts[0];
    fact.row = id.into();
    fact.unit = Some("name".into());
    fact.value = 1.;
    fact.text = Some(
        r#"{"date":"2025-07-09","source":"sample","long_from":16,"near":"golang/example.org/b"}"#
            .into(),
    );
    let check = |files: &Case, doc: &Evidence| {
        files
            .judge(
                row,
                &super::UNIT,
                Beside {
                    evidence: Some(doc),
                    ..Beside::NOTHING
                },
            )
            .unwrap()
    };
    let result = check(&case, &report);
    assert_eq!(result.crossings, [Crossing::Beyond]);
    for wrong in [
        "golang/example.org/distant",
        "npm/abc",
        "golang/example.org/a",
    ] {
        let mut bad = report.clone();
        let data = bad.facts[0].text.as_mut().unwrap();
        *data = data.replace("golang/example.org/b", wrong);
        let invalid = check(&case, &bad);
        assert!(invalid.crossings.is_empty() && !matches!(invalid.outcome, Outcome::Clear { .. }));
    }
    for (key, day, expected) in [
        (OLD, "2025-07-09", vec![Crossing::NoMark]),
        (OLD, "2025-07-08", vec![Crossing::Beyond]),
        (NEW, "2025-07-10", vec![Crossing::Beyond]),
    ] {
        let mut declared_case = case.clone();
        declared_case.files.insert(
            "harness/declared.toml".into(),
            format!(
                "[[allow]]\nrow='{id}'\nplace='{key}'\nreason='confirmed spelling'\nuntil='{day}'\n"
            ),
        );
        assert_eq!(check(&declared_case, &report).crossings, [Crossing::Beyond]);
        let policy = "harness/declared.toml";
        declared_case
            .base
            .as_mut()
            .unwrap()
            .insert(policy.into(), declared_case.files[policy].clone());
        assert_eq!(check(&declared_case, &report).crossings, expected);
    }
    case.base = sample().0.base;
    let moved = check(&case, &report);
    assert_eq!(moved.crossings, []);
}

const CRITICAL: &str = "ossf-criticality";
const OTHER: &str = "golang/example.org/b@v1.0.0";
fn critical_report(key: &str, number: f64) -> (Case, Evidence) {
    let (mut case, mut data) = sample();
    let old = "module example.org/app\nrequire example.org/a v1.1.0\n";
    case.files.insert(
        FILE.into(),
        if key == OTHER {
            format!("{old}require example.org/b v1.0.0\n")
        } else {
            "module example.org/app\nrequire example.org/a v1.0.0\n".to_owned()
        },
    );
    data.done = [(CRITICAL.into(), vec![NEW.into(), key.into()])].into();
    for (fact, (k, value)) in data.facts.iter_mut().zip([(NEW, 0.5), (key, number)]) {
        fact.row = CRITICAL.into();
        fact.name = Some(k.into());
        fact.item = k.into();
        fact.unit = Some("criticality".into());
        fact.value = value;
        fact.text = Some(format!("2025-01-31 2025-01-30 v2.1.0 {value:.5}"));
    }
    (case, data)
}

fn critical(case: &Case, data: &Evidence) -> Judged {
    let catalog = Catalog::load().unwrap();
    case.judge(
        catalog.find(CRITICAL).unwrap(),
        &super::UNIT,
        Beside {
            evidence: Some(data),
            ..Beside::NOTHING
        },
    )
    .unwrap()
}
#[test]
fn criticality_compares_only_new_dependencies_to_the_lowest_existing_value() {
    for (key, value, count) in [
        (OTHER, 0.49, 1),
        (OTHER, 0.5, 0),
        (OTHER, 0., 1),
        (OLD, 0.2, 0),
    ] {
        let (case, report) = critical_report(key, value);
        let result = critical(&case, &report);
        assert_eq!(
            result
                .crossings
                .iter()
                .filter(|c| **c == Crossing::Beyond)
                .count(),
            count,
            "{result:?}"
        );
        let Outcome::Found { open, .. } = result.outcome else {
            panic!("{result:?}")
        };
        assert_eq!(open, []);
    }
}

#[test]
fn criticality_keeps_a_partial_minimum_and_mismatched_times_open() {
    let (case, mut e) = critical_report(OTHER, 0.2);
    e.facts[0].text = Some("2025-01-31 2025-01-29 v2.1.0 0.50000".into());
    assert!(matches!(
        critical(&case, &e).outcome,
        Outcome::Unknown { .. }
    ));
    e.facts.retain(|f| f.name.as_deref() != Some(NEW));
    e.done.insert(CRITICAL.into(), vec![OTHER.into()]);
    e.left_out.push(crate::adapters::LeftOut::new(
        CRITICAL,
        NEW,
        crate::engine::answer::Reason::ItemLeftOut,
    ));
    let result = critical(&case, &e);
    assert!(!result.crossings.contains(&Crossing::Beyond), "{result:?}");
    let Outcome::Found { open, .. } = result.outcome else {
        panic!("{result:?}")
    };
    assert!(open.iter().any(|g| g.path.to_str() == Some(NEW)));
}

#[test]
fn criticality_distinguishes_the_smallest_published_step() {
    let (case, report) = critical_report(OTHER, 0.49999);
    let result = critical(&case, &report);
    assert!(result.crossings.contains(&Crossing::Beyond));
    let Outcome::Found { rows, .. } = result.outcome else {
        panic!("{result:?}")
    };
    let (hit, _) = rows
        .iter()
        .find(|(f, _)| f.place.name.as_deref() == Some(OTHER))
        .unwrap();
    assert_eq!(hit.sides.head.amount, Amount::Number(0.49999));
    assert!(
        hit.text.contains("0.49999") && hit.text.contains("0.50000"),
        "{hit:?}"
    );
}

#[test]
fn criticality_retains_the_original_value_for_an_existing_dependency() {
    use crate::engine::answer::BaseValue;
    let (case, report) = critical_report(OTHER, 0.49999);
    let result = critical(&case, &report);
    let Outcome::Found { rows, .. } = result.outcome else {
        panic!("{result:?}")
    };
    let (hit, _) = rows
        .iter()
        .find(|(f, _)| f.place.name.as_deref() == Some(NEW))
        .unwrap();
    assert!(
        matches!(&hit.sides.bases[..],[BaseValue::Known{value,..}] if value.amount==Amount::Number(0.5)),
        "{hit:?}"
    );
}
