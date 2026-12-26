//! The layout and the order of rows of which a project has millions.

use super::{
    Argument, Call, CopyMark, FieldUse, Literal, NameFlags, NameId, NameUse, Node, RowId, RowRef,
};

#[test]
fn rows_stay_small() {
    let sizes = [
        size_of::<Option<NameId>>(),
        size_of::<Option<RowId>>(),
        size_of::<NameUse>(),
        size_of::<RowRef>(),
        size_of::<Argument>(),
        size_of::<Node>(),
        size_of::<CopyMark>(),
        size_of::<Literal>(),
        size_of::<FieldUse>(),
        size_of::<Call>(),
    ];
    assert_eq!(sizes, [4, 4, 8, 8, 12, 12, 16, 16, 20, 28]);
}

#[test]
fn a_number_comes_back_and_keeps_its_order() {
    for number in [0, 1, 7, u32::MAX - 1] {
        assert_eq!(NameId::new(number).number(), number);
        assert_eq!(RowId::new(number).row(), number);
    }
    assert!(NameId::new(3) < NameId::new(4));
    assert!(None < Some(NameId::new(0)));
    assert_eq!(format!("{:?}", RowId::new(3)), "RowId(3)");
}

#[test]
fn a_name_use_is_found_by_function_and_name() {
    let flags = [
        NameFlags::PLAIN,
        NameFlags::MADE_HERE.with(NameFlags::KEY),
        NameFlags::MADE_HERE
            .with(NameFlags::KEY)
            .with(NameFlags::PLAIN),
    ];
    let mut uses = Vec::new();
    for (index, function) in [None, Some(1), Some(0)].into_iter().enumerate() {
        for name in [5, 0, 9] {
            let function = function.map(RowId::new);
            uses.push(NameUse::new(function, NameId::new(name), flags[index]));
        }
    }
    uses.sort_unstable();
    let find = |function: Option<u32>, name| {
        let function = function.map(RowId::new);
        let found = NameUse::find(&uses, function, NameId::new(name))?;
        assert_eq!(
            (found.function(), found.name()),
            (function, NameId::new(name))
        );
        Some(found.flags())
    };
    assert_eq!(find(None, 5), Some(flags[0]));
    assert_eq!(find(Some(1), 9), Some(flags[1]));
    assert_eq!(find(Some(0), 0), Some(flags[2]));
    assert_eq!(find(Some(0), 1), None);
    assert_eq!(find(Some(2), 0), None);
    assert_eq!(uses[8].function(), None, "the top of the file comes last");
    let local = find(Some(1), 5).unwrap();
    assert!(local.has(NameFlags::MADE_HERE) && !local.has(NameFlags::PLAIN));
}
