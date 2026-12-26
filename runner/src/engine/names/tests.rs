//! The table of names.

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
