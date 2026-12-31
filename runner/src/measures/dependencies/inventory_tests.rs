//! Compare exactly the dependency sets for a single build.
use crate::engine::answer::{Amount, Outcome};
use crate::measures::shape::tests::judged;
use crate::measures::{Crossing, Judged};
use serde_json::json;

const ROW: &str = "sbom-completeness";
const BOM: &str = "bom.cdx.json";
const CARGO: &str = "Cargo.lock";
const LOCK: &str = r#"
version = 4
[[package]]
name = "app"
version = "1.0.0"
dependencies = ["draw 1.0.0"]
[[package]]
name = "draw"
version = "1.0.0"
source = "registry+https://github.com/rust-lang/crates.io-index"
dependencies = ["draw 2.0.0"]
[[package]]
name = "draw"
version = "2.0.0"
source = "registry+https://github.com/rust-lang/crates.io-index"
"#;
const FIRST: &str = "pkg:cargo/draw@1.0.0";
const SECOND: &str = "pkg:cargo/draw@2.0.0";

fn cdx(urls: &[&str]) -> String {
    let list: Vec<_> = urls
        .iter()
        .map(|u| json!({"type":"library","purl":u}))
        .collect();
    json!({"bomFormat":"CycloneDX","specVersion":"1.5","components":list}).to_string()
}

fn shares(j: &Judged, lock: (u64, u64), report: (u64, u64)) {
    let Outcome::Found { rows, open, .. } = &j.outcome else {
        panic!("{:?}", j.outcome)
    };
    assert!(open.is_empty(), "{open:?}");
    assert_eq!(rows.len(), 2);
    for (name, (part, whole)) in [("lock covered", lock), ("inventory matched", report)] {
        let (index, (hit, _)) = rows
            .iter()
            .enumerate()
            .find(|(_, (f, _))| f.place.name.as_deref() == Some(name))
            .unwrap();
        assert_eq!(hit.sides.head.amount, Amount::Share { part, whole });
        assert_eq!(
            j.crossings[index],
            if part == whole {
                Crossing::Within
            } else {
                Crossing::Beyond
            }
        );
    }
}
#[test]
fn the_two_shares_keep_versions_and_count_repeated_components_once() {
    for (urls, l, r) in [
        (vec![FIRST, FIRST], (1, 2), (1, 1)),
        (vec![FIRST, SECOND, "pkg:cargo/draw@3.0.0"], (2, 2), (2, 3)),
        (vec![FIRST, "pkg:cargo/other@1.0.0"], (1, 2), (1, 2)),
        (vec![SECOND, FIRST], (2, 2), (2, 2)),
    ] {
        shares(
            &judged(ROW, &[(CARGO, LOCK), (BOM, &cdx(&urls))], Some(&[])),
            l,
            r,
        );
    }
}
#[test]
fn a_development_only_package_is_excluded_on_both_sides() {
    let npm = r#"{"lockfileVersion":3,"packages":{"":{"name":"app"},"node_modules/alias":{"name":"real","version":"1.2.3"},"node_modules/tester":{"version":"1.0.0","dev":true}}}"#;
    for list in [
        vec!["pkg:npm/real@1.2.3"],
        vec!["pkg:npm/real@1.2.3", "pkg:npm/tester@1.0.0"],
    ] {
        shares(
            &judged(
                ROW,
                &[("package-lock.json", npm), (BOM, &cdx(&list))],
                Some(&[]),
            ),
            (1, 1),
            (1, 1),
        );
    }
}
#[test]
fn python_normalization_and_encoded_scope_work_with_spdx() {
    let uv = "version=1\n[[package]]\nname='small-name'\nversion='1'\nsource={ registry='https://pypi.org/simple' }\n";
    let pnpm = "lockfileVersion: '9.0'\npackages:\n  '@tools/a@1.0.0': {}\n";
    let spdx = r#"{"spdxVersion":"SPDX-2.3","packages":[{"externalRefs":[{"referenceType":"purl","referenceLocator":"pkg:pypi/Small_..Name@1"}]},{"externalRefs":[{"referenceType":"purl","referenceLocator":"pkg:npm/%40tools/a@1.0.0"}]}]}"#;
    shares(
        &judged(
            ROW,
            &[
                ("uv.lock", uv),
                ("pnpm-lock.yaml", pnpm),
                ("sbom.spdx.json", spdx),
            ],
            Some(&[]),
        ),
        (2, 2),
        (2, 2),
    );
}
#[test]
fn go_uses_both_require_lists_and_ignores_historic_hashes() {
    let module = "module example.org/app\ngo 1.24\nrequire (\n example.org/a v1.2.3\n example.org/b/v2 v2.1.0 // indirect\n)\n";
    let report = cdx(&["pkg:golang/example.org/a@v1.2.3"]);
    shares(
        &judged(
            ROW,
            &[
                ("go.mod", module),
                ("go.sum", "example.org/a v1.1.1 h1:old\n"),
                (BOM, &report),
            ],
            Some(&[]),
        ),
        (1, 2),
        (1, 1),
    );
    let replaced = format!("{module}replace example.org/a => ../local\n");
    assert!(matches!(
        judged(ROW, &[("go.mod", &replaced), (BOM, &report)], Some(&[])).outcome,
        Outcome::Unknown { .. }
    ));
}
#[test]
fn incomplete_reports_and_ambiguous_origins_cannot_pass() {
    let alternate = LOCK.replace(
        "github.com/rust-lang/crates.io-index",
        "registry.example.invalid",
    );
    for (lock, bom) in [
        (LOCK, "{".to_owned()),
        (LOCK, "{}".to_owned()),
        (LOCK, cdx(&["pkg:cargo/draw"])),
        (LOCK, cdx(&["pkg:cargo/%XX@2"])),
        (LOCK, cdx(&["pkg:cargo/draw@2?repository_url=other"])),
        (LOCK, cdx(&[FIRST]).replace("1.5", "99.0")),
        (&alternate, cdx(&[FIRST, SECOND])),
        ("[[package", cdx(&[FIRST])),
    ] {
        let j = judged(ROW, &[(CARGO, lock), (BOM, &bom)], Some(&[]));
        assert!(
            matches!(j.outcome, Outcome::Unknown { .. }),
            "{:?}",
            j.outcome
        );
    }
}
#[test]
fn a_zero_denominator_is_unknown_without_losing_the_other_share() {
    let j = judged(ROW, &[(CARGO, LOCK), (BOM, &cdx(&[]))], Some(&[]));
    let Outcome::Found { rows, open, .. } = &j.outcome else {
        panic!("{:?}", j.outcome)
    };
    assert_eq!(rows.len(), 1);
    assert_eq!(
        rows[0].0.sides.head.amount,
        Amount::Share { part: 0, whole: 2 }
    );
    assert_ne!(open.as_slice(), []);
}
#[test]
fn only_a_previously_declared_target_excludes_a_package() {
    let setting = (
        "harness/declared.toml",
        "[[inventory_exclude]]\nfile='bom.cdx.json'\npackage='pkg:cargo/draw@2.0.0'\n",
    );
    let report = cdx(&[FIRST]);
    let files = [(CARGO, LOCK), (BOM, report.as_str()), setting];
    shares(&judged(ROW, &files, Some(&[])), (1, 2), (1, 1));
    shares(&judged(ROW, &files, Some(&[setting])), (1, 1), (1, 1));
}

#[test]
fn excluded_components_do_not_cover_a_locked_package() {
    let report = cdx(&[FIRST, SECOND]).replace(
        &format!(r#""purl":"{SECOND}""#),
        &format!(r#""scope":"excluded","purl":"{SECOND}""#),
    );
    shares(
        &judged(ROW, &[(CARGO, LOCK), (BOM, &report)], Some(&[])),
        (1, 2),
        (1, 1),
    );
}

fn two_direct() -> String {
    LOCK.replace("dependencies = [\"draw 2.0.0\"]", "")
        .replace("[\"draw 1.0.0\"]", "[\"draw 1.0.0\",\"draw 2.0.0\"]")
}

#[test]
fn workspace_members_may_have_their_own_test_tools() {
    let m = "[package]\nname='app'\nversion='1.0.0'\n[dependencies]\ndraw='1'\n[dev-dependencies]\ntester='2'\n";
    let lock = two_direct().replace("draw 2.0.0", "tester 2.0.0").replace(
        "name = \"draw\"\nversion = \"2",
        "name = \"tester\"\nversion = \"2",
    );
    let files = [
        ("Cargo.toml", "[workspace]\nmembers=['app']\n"),
        ("app/Cargo.toml", m),
        (CARGO, &lock),
        (BOM, &cdx(&[FIRST])),
    ];
    shares(&judged(ROW, &files, Some(&[])), (1, 1), (1, 1));
}
#[test]
fn a_dev_alias_does_not_hide_or_require_a_runtime_version() {
    let m = "[package]\nname='app'\nversion='1.0.0'\n[dependencies]\ndraw='1'\n[dev-dependencies]\ntester={package='draw',version='2'}\n";
    for (lock, needed) in [(two_direct(), 1), (LOCK.to_owned(), 2)] {
        let files = [("Cargo.toml", m), (CARGO, &lock), (BOM, &cdx(&[FIRST]))];
        shares(&judged(ROW, &files, Some(&[])), (1, needed), (1, 1));
    }
}

#[test]
fn an_unknown_lock_version_or_invalid_list_cannot_count_as_an_empty_lock() {
    let npm = r#"{"lockfileVersion":3,"packages":{"node_modules/a":{"version":"1.0.0"}}}"#;
    let report = cdx(&["pkg:npm/a@1.0.0"]);
    for files in [
        vec![
            ("package-lock.json", npm.replace(":3", ":99")),
            (BOM, report.clone()),
        ],
        vec![
            (CARGO, LOCK.replace("version = 4", "version = 99")),
            (BOM, cdx(&[FIRST, SECOND])),
        ],
        vec![
            (CARGO, "version=4\npackage='broken'\n".to_owned()),
            ("package-lock.json", npm.to_owned()),
            (BOM, report.clone()),
        ],
        vec![
            ("uv.lock", "version=1\npackage={}\n".to_owned()),
            ("package-lock.json", npm.to_owned()),
            (BOM, report),
        ],
    ] {
        let f: Vec<_> = files
            .iter()
            .map(|(name, text)| (*name, text.as_str()))
            .collect();
        let j = judged(ROW, &f, Some(&[]));
        assert!(
            matches!(j.outcome, Outcome::Unknown { .. }),
            "{:?}",
            j.outcome
        );
    }
}
#[test]
fn an_invalid_exclusion_for_another_report_cannot_hide_a_difference() {
    let setting = (
        "harness/declared.toml",
        "[[inventory_exclude]]\nfile='other.cdx.json'\npackage='pkg:npm/@team/name'\n",
    );
    let files = [(CARGO, LOCK), (BOM, &cdx(&[FIRST])), setting];
    shares(&judged(ROW, &files, Some(&[setting])), (1, 2), (1, 1));
}

#[test]
fn an_unrelated_manifest_does_not_invalidate_a_lock() {
    shares(
        &judged(
            ROW,
            &[
                ("setup.py", "import unknown\n"),
                (CARGO, LOCK),
                (BOM, &cdx(&[FIRST])),
            ],
            Some(&[]),
        ),
        (1, 2),
        (1, 1),
    );
}
#[test]
fn development_only_edges_can_share_a_runtime_child() {
    let pnpm = "lockfileVersion: '9.0'\nimporters:\n  .:\n    dependencies:\n      common: 1.0.0\n    devDependencies:\n      tools: 1.0.0\npackages:\n  common@1.0.0: {}\n  tools@1.0.0: {}\nsnapshots:\n  common@1.0.0: {}\n  tools@1.0.0:\n    dependencies:\n      common: 1.0.0\n";
    let uv = "version=1\n[[package]]\nname='app'\nsource={virtual='.'}\ndependencies=[{name='common'}]\n[package.dev-dependencies]\ndev=[{name='test'}]\n[[package]]\nname='common'\nversion='1'\nsource={registry='https://pypi.org/simple'}\n[[package]]\nname='test'\nversion='1'\nsource={registry='https://pypi.org/simple'}\ndependencies=[{name='common'}]\n";
    shares(
        &judged(
            ROW,
            &[
                ("pnpm-lock.yaml", pnpm),
                ("uv.lock", uv),
                (BOM, &cdx(&["pkg:npm/common@1.0.0", "pkg:pypi/common@1"])),
            ],
            Some(&[]),
        ),
        (2, 2),
        (2, 2),
    );
}
#[test]
fn comparing_inventories_charges_linear_work() {
    crate::counted::assert_linear(100, |n| {
        let urls: Vec<_> = (0..n)
            .map(|i| format!("pkg:golang/example.org/n{i}@v1.0.0"))
            .collect();
        let mut module = String::from("module example.org/app\ngo 1.24\nrequire (\n");
        for i in 0..n {
            use std::fmt::Write as _;
            writeln!(module, " example.org/n{i} v1.0.0").unwrap();
        }
        module.push_str(")\n");
        let text = cdx(&urls.iter().map(String::as_str).collect::<Vec<_>>());
        let share = (n as u64, n as u64);
        shares(
            &judged(ROW, &[("go.mod", &module), (BOM, &text)], Some(&[])),
            share,
            share,
        );
    });
}

#[test]
fn the_pnpm_package_map_and_its_links_must_be_maps() {
    let npm = r#"{"lockfileVersion":3,"packages":{"node_modules/a":{"version":"1.0.0"}}}"#;
    let report = cdx(&["pkg:npm/a@1.0.0"]);
    for key in ["packages", "importers", "snapshots"] {
        let text = format!("lockfileVersion: '9.0'\n{key}: broken\n");
        let files = [
            ("package-lock.json", npm),
            ("pnpm-lock.yaml", &text),
            (BOM, &report),
        ];
        let j = judged(ROW, &files, Some(&[]));
        assert!(
            matches!(j.outcome, Outcome::Unknown { .. }),
            "{:?}",
            j.outcome
        );
    }
}

#[test]
fn the_profile_can_distinguish_a_new_mismatch_from_an_inherited_one() {
    use crate::engine::answer::{Comparison, Direction};
    let short = cdx(&[FIRST]);
    let full = cdx(&[FIRST, SECOND]);
    let no_base: [(&str, &str); 0] = [];
    for (before, expected) in [
        (no_base.as_slice(), Comparison::NoBase),
        (
            &[(CARGO, LOCK), (BOM, full.as_str())][..],
            Comparison::Worse,
        ),
        (
            &[(CARGO, LOCK), (BOM, short.as_str())][..],
            Comparison::NotWorse,
        ),
        (&[(CARGO, LOCK), (BOM, "{")][..], Comparison::NotComparable),
    ] {
        let j = judged(ROW, &[(CARGO, LOCK), (BOM, &short)], Some(before));
        let Outcome::Found { rows, .. } = &j.outcome else {
            panic!("{:?}", j.outcome)
        };
        let locked = rows
            .iter()
            .find(|(f, _)| f.place.name.as_deref() == Some("lock covered"))
            .unwrap();
        assert_eq!(
            locked.0.sides.compare(Direction::Below),
            expected,
            "{before:?}"
        );
    }
}
#[test]
fn an_unchanged_report_can_stop_matching_after_a_lock_update() {
    use crate::engine::answer::{Comparison, Direction};
    let old = cdx(&[FIRST, SECOND]);
    let current = LOCK.replace("2.0.0", "2.1.0");
    let j = judged(
        ROW,
        &[(CARGO, &current), (BOM, &old)],
        Some(&[(CARGO, LOCK), (BOM, &old)]),
    );
    let Outcome::Found { rows, .. } = &j.outcome else {
        panic!("{:?}", j.outcome)
    };
    assert_eq!(rows.len(), 2);
    for (f, _) in rows {
        assert_eq!(f.sides.compare(Direction::Below), Comparison::Worse);
    }
}

#[test]
fn a_renamed_inventory_is_not_new_and_a_copy_is_not_a_rename() {
    use crate::engine::answer::{Comparison, Direction};
    let short = cdx(&[FIRST]);
    let before = [(CARGO, LOCK), (BOM, short.as_str())];
    let new = ("later.cdx.json", short.as_str());
    for (files, expected) in [
        (vec![before[0], new], Comparison::NotComparable),
        (vec![before[0], new, before[1]], Comparison::NoBase),
    ] {
        let j = judged(ROW, &files, Some(&before));
        let Outcome::Found { rows, .. } = &j.outcome else {
            panic!("{:?}", j.outcome)
        };
        let value = rows
            .iter()
            .find(|(f, _)| f.place.path.as_deref() == Some(std::path::Path::new(new.0)))
            .unwrap();
        assert_eq!(value.0.sides.compare(Direction::Below), expected);
    }
}
