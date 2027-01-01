//! The catalog that is built into the runner.

use std::collections::BTreeSet;

use super::super::{Level, LimitKind, Proof, Scope, UNITS};
use super::Catalog;
use crate::engine::answer::{Claim, LooksAt};
use crate::engine::facts::FactGroup;

fn catalog() -> Catalog {
    Catalog::load().unwrap()
}

#[test]
fn a_first_read_can_share_the_catalog_with_the_caller() {
    let runs = std::cell::Cell::new(0);
    let (own, other) = Catalog::alongside(|| {
        runs.set(runs.get() + 1);
        Catalog::load().unwrap()
    });
    assert_eq!(runs.get(), 1);
    assert!(std::ptr::eq(own.rows(), other.unwrap().rows()));
    let (value, cached) = Catalog::alongside(|| "source error");
    assert_eq!(value, "source error");
    assert!(std::ptr::eq(own.rows(), cached.unwrap().rows()));
}

#[test]
fn reading_units_together_preserves_row_order_and_proofs() {
    let serial = Catalog::read(UNITS, 1).unwrap();
    assert_eq!(serial, Catalog::read(UNITS, 4).unwrap());
    assert_eq!(serial, catalog());
    let expected = UNITS.iter().flat_map(|entry| super::ids(entry.catalog));
    assert!(serial.rows().iter().map(|row| row.id).eq(expected));
}

#[test]
fn a_broken_catalog_names_the_first_file_even_across_workers() {
    let mut entries = UNITS.to_vec();
    entries[1].catalog = "[unfinished";
    entries.last_mut().unwrap().catalog = "[also-unfinished";
    let serial = Catalog::read(&entries, 1).unwrap_err().to_string();
    assert!(serial.contains(&format!("measures/{}.toml", entries[1].unit.name())));
    assert_eq!(serial, Catalog::read(&entries, 4).unwrap_err().to_string());
}

#[test]
fn it_holds_each_of_the_446_rows_once() {
    let catalog = catalog();
    let mut seen = BTreeSet::new();
    for row in catalog.rows() {
        assert!(seen.insert(row.id.0), "{} twice", row.id);
    }
    for row in catalog.not_built() {
        assert!(seen.insert(row.id.0), "{} twice", row.id);
        assert!(row.reason.ends_with('.'), "{}", row.id);
    }
    // 446 rows. 19 could never be measured honestly. Each part of the third wave found more: copies 5,
    // size and shape 7, history and words 17, coverage and overlay 9.
    assert_eq!((catalog.rows().len(), catalog.not_built().len()), (389, 57));
    assert_eq!((seen.len(), UNITS.len()), (446, 49));
}

#[test]
fn every_row_is_complete_and_plain_text() {
    for row in catalog().rows() {
        let text = &row.text;
        assert_eq!(text.limit.fault(), None, "{}", row.id);
        for part in [
            &text.name,
            &text.area,
            &text.trust,
            &text.computes,
            &text.threshold,
            &text.unknown_when,
            &text.fault,
            &text.lookalike,
        ] {
            let is_plain = part.chars().all(|sign| !sign.is_control());
            assert!(
                is_plain && part.trim() == part && !part.is_empty(),
                "{}",
                row.id
            );
        }
        assert!(
            !text.facts.is_empty() && !text.languages.is_empty(),
            "{}",
            row.id
        );
    }
}

#[test]
fn a_row_knows_its_unit_and_its_facts() {
    let catalog = catalog();
    let row = catalog.find("new-dependency-cycle").unwrap();
    assert_eq!((row.unit.0, row.text.claim), ("graph", Claim::Presence));
    assert!(row.facts.has(FactGroup::Imports));
    assert!(!row.facts.has(FactGroup::Sessions));
    assert!(catalog.of_unit(row.unit).any(|other| other.id == row.id));
    assert!(catalog.find("no-such-row").is_none());
}

/// Independent planted faults that met the medium rule in December 2026.
const PLANTED: [&str; 9] = [
    "blocking-migration",
    "broken-watch",
    "dead-document-references",
    "environment-differences",
    "redundant-index",
    "slsa-level",
    "stable-error-codes",
    "stale-flags",
    "undeclared-config-keys",
];

#[test]
fn nothing_is_stronger_than_its_proof() {
    for row in catalog().rows() {
        let kept = row.text.starts.unwrap_or(Level::Weak);
        let wanted = if PLANTED.contains(&row.id.0) {
            let proof = row.proof.as_ref().expect("missing planted result");
            assert_eq!(proof.experiment, "X6");
            assert_eq!(proof.level, Level::Medium);
            assert_eq!(proof.shown, "10 of 10 faults found, 0 of 20 false");
            assert!(row.is_built());
            Level::Medium
        } else if row.id.0 == "runtime-monitor" {
            let proof = row.proof.as_ref().expect("missing stream experiment");
            assert_eq!(proof.experiment, "X17");
            assert_eq!(proof.level, Level::Medium);
            assert_eq!(
                proof.shown,
                "Per language and system, 5 of 5 faults found in all 5 runs, 0 of 20 controls flagged in any run"
            );
            assert!(row.is_built());
            Level::Medium
        } else if matches!(
            row.id.0,
            "script-size"
                | "builds-per-target"
                | "boundary-coverage"
                | "mcdc-unique-cause"
                | "mcdc-masking"
                | "state-transition-coverage"
        ) {
            let proof = row
                .proof
                .as_ref()
                .expect("missing repeated experiment result");
            assert_eq!(proof.experiment, "X17");
            assert_eq!(proof.level, Level::Medium);
            let faults = if row.id.0 == "builds-per-target" {
                15
            } else {
                5
            };
            assert_eq!(
                proof.shown,
                format!(
                    "{faults} of {faults} faults found in every repetition, 0 of 60 false across 12 controls per system"
                )
            );
            assert!(row.is_built());
            Level::Medium
        } else {
            assert!(row.proof.is_none(), "unlisted proof for {}", row.id);
            if row.text.off { Level::Off } else { kept }
        };
        assert_eq!(row.level(), wanted, "{}", row.id);
        assert!(kept <= row.text.level, "{}", row.id);
    }
    let off = catalog()
        .rows()
        .iter()
        .filter(|row| row.level() == Level::Off)
        .count();
    assert_eq!(off, 3, "rows about single people");
}

/// Only inherited checks and rows with independent evidence can speak.
#[test]
fn only_inherited_or_proven_rows_are_above_weak() {
    let catalog = catalog();
    let rows = catalog.rows().iter().filter(|row| row.is_built());
    let above: BTreeSet<_> = rows
        .filter(|row| row.level() > Level::Weak)
        .map(|row| (row.id.0, row.level()))
        .collect();
    let mut wanted = BTreeSet::from([
        ("agent-instruction-length", Level::Medium),
        ("commit-form", Level::Strong),
        ("fix-without-test", Level::Medium),
        ("generated-equal-source", Level::Strong),
        ("new-dependency-admission", Level::Medium),
        ("new-secrets", Level::Strong),
        ("suppressed-warnings", Level::Medium),
        ("unsafe-code", Level::Strong),
    ]);
    wanted.insert(("script-size", Level::Medium));
    wanted.insert(("builds-per-target", Level::Medium));
    wanted.insert(("boundary-coverage", Level::Medium));
    wanted.insert(("mcdc-unique-cause", Level::Medium));
    wanted.insert(("mcdc-masking", Level::Medium));
    wanted.insert(("state-transition-coverage", Level::Medium));
    wanted.insert(("runtime-monitor", Level::Medium));
    wanted.extend(PLANTED.map(|id| (id, Level::Medium)));
    assert_eq!(above, wanted);
    // The older check read only Rust.
    assert_eq!(
        catalog.find("unsafe-code").unwrap().text.languages,
        ["rust"]
    );
}

#[test]
fn a_proof_lifts_a_row_above_the_level_of_the_older_check() {
    let mut row = catalog().find("new-dependency-admission").unwrap().clone();
    assert_eq!(row.level(), Level::Medium);
    let mut proven = |level| {
        row.proof = Some(Proof {
            level,
            experiment: "X4".to_owned(),
            shown: String::new(),
            date: String::new(),
        });
        row.level()
    };
    assert_eq!(proven(Level::Strong), Level::Strong);
    assert_eq!(proven(Level::Weak), Level::Medium);
}

/// Experiment X3 failed for the uses of a name in Rust, and the owner has not decided on its calls.
#[test]
fn no_proof_lifts_a_row_on_links_that_reads_rust() {
    let mut free = 0;
    for mut row in catalog().rows().iter().cloned() {
        row.proof = Some(Proof {
            level: Level::Strong,
            experiment: "X7".to_owned(),
            shown: String::new(),
            date: String::new(),
        });
        let mut languages = row.text.languages.iter();
        let is_rust = languages.any(|own| matches!(own.as_str(), "rust" | "any"));
        if row.facts.has(FactGroup::Links) && is_rust {
            assert!(row.text.starts.is_none(), "{}", row.id);
            assert!(row.level() <= Level::Weak, "{}", row.id);
        } else if !row.text.off {
            assert_eq!(row.level(), row.text.level, "{}", row.id);
            free += usize::from(row.facts.has(FactGroup::Links) && row.level() > Level::Weak);
        }
    }
    assert!(free > 0, "the rule must leave the other languages alone");
}

/// Rows that compare two setups inside of the records, not two sides of the change.
const OWN_PAIRS: &[&str] = &["pass-at-k"];

#[test]
fn a_limit_that_looks_back_needs_the_base() {
    let mut missing = Vec::new();
    for row in catalog().rows() {
        let limit = &row.text.limit;
        let looks_back = matches!(limit.kind, LimitKind::New | LimitKind::Worse) || limit.grown;
        // An adapter runs on both sides and brings the value of the base along.
        let brings_it = row.text.scope == Scope::Evidence || OWN_PAIRS.contains(&row.id.0);
        if looks_back && !brings_it && !row.facts.has(FactGroup::Base) {
            missing.push(row.id.0);
        }
    }
    assert_eq!(missing, Vec::<&str>::new());
}

#[test]
fn a_row_with_findings_and_a_base_says_where_it_looks() {
    for row in catalog().rows() {
        let has_choice = row.text.claim != Claim::Value && row.facts.has(FactGroup::Base);
        assert_eq!(row.text.looks_at.is_some(), has_choice, "{}", row.id);
        // Such a row shows only what is new, so its unit cannot list the rest as old.
        if has_choice && row.text.limit.kind == LimitKind::Each {
            assert_eq!(row.looks_at(), LooksAt::Both, "{}", row.id);
        }
    }
    let catalog = catalog();
    let looks_at = |id| catalog.find(id).unwrap().looks_at();
    assert_eq!(looks_at("breaking-interface-change"), LooksAt::Both);
    assert_eq!(looks_at("new-dependency-cycle"), LooksAt::Head);
}

#[test]
fn unchanged_catalogs_share_storage_and_project_settings_are_private() {
    use crate::config::measures::{MeasureSettings, RowSetting};

    let original = catalog();
    let plain = catalog().of_project(&MeasureSettings::default(), &[]);
    assert!(std::ptr::eq(original.rows(), plain.rows()));
    let name = "dead-document-references";
    let mut own = MeasureSettings::default();
    own.rows.insert(
        name.to_owned(),
        RowSetting {
            level: Some(Level::Off),
            ..RowSetting::default()
        },
    );
    let changed = plain.of_project(&own, &[]);
    assert_eq!(changed.find(name).unwrap().level(), Level::Off);
    assert_eq!(original.find(name).unwrap().level(), Level::Medium);
    assert_eq!(catalog().find(name).unwrap().level(), Level::Medium);
    assert!(std::ptr::eq(original.not_built(), changed.not_built()));
}
