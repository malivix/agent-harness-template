//! The table of names.

use std::hash::BuildHasher;

use super::super::facts::NameId;
use super::NameTable;

#[test]
fn equal_texts_have_one_number() {
    let mut names = NameTable::default();
    let numbers: Vec<NameId> = ["a", "", "b", "a", ""]
        .iter()
        .map(|text| names.add(text).unwrap())
        .collect();
    assert_eq!(numbers, [0, 1, 2, 0, 1].map(NameId::new));
    assert_eq!(names.name(NameId::new(2)), "b");
    assert_eq!(
        names.name(NameId::new(9)),
        "",
        "a foreign number names nothing"
    );
    assert_eq!(names.find("b"), Some(NameId::new(2)));
    assert_eq!(names.find("c"), None);
    assert_eq!(names.len(), 3);
}

#[test]
fn a_joined_table_does_not_depend_on_who_read_what() {
    let table = |texts: &[&str]| {
        let mut names = NameTable::default();
        for text in texts {
            names.add(text).unwrap();
        }
        names
    };
    let mut all = table(&["x", "y"]);
    let moved = all.join(&table(&["y", "z", "x"])).unwrap();
    assert_eq!(moved, [1, 2, 0].map(NameId::new));
    let alone = table(&["x", "y", "y", "z", "x"]);
    assert!(all.texts().eq(alone.texts()));
}

/// Someone who knew the start value of one table could prepare names for it. Every table has its
/// own, so those names cost nothing extra in another one.
#[test]
fn prepared_names_cost_no_extra_work() {
    let aim = NameTable::default();
    let is_prepared = |text: &String| (aim.hasher.hash_one(text) >> 32).trailing_zeros() >= 10;
    let texts = (0..).map(|number: u32| format!("name{number}"));
    let prepared: Vec<String> = texts.filter(is_prepared).take(300).collect();
    let steps = |mut names: NameTable| {
        for text in &prepared {
            names.add(text).unwrap();
        }
        names.steps()
    };
    assert!(steps(aim.clone()) > 40_000, "they all want the same slot");
    // At most 2.5 looks for each name is the mean. A single small table can have bad luck.
    let others: u64 = (0..20).map(|_| steps(NameTable::default())).sum();
    assert!(others < 20 * 300 * 5, "{others}");
}
