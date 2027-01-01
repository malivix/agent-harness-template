//! Shared data is counted by declaration, not by the number of writes.
use crate::engine::answer::Outcome;
use crate::measures::Crossing;
use crate::measures::shape::tests::judged;

const ROW: &str = "changeable-state";
const FILE: &str = "src/amount.py";
const FILL: &str =
    "cache = {}\nunit = 5\ndef fill(i):\n    cache[i] = unit\n    cache.update({i:i})\n";

#[test]
fn one_shared_table_changes_twice_and_one_binding_is_read_only() {
    let got = judged(ROW, &[(FILE, FILL)], Some(&[]));
    let Outcome::Found { rows, .. } = got.outcome else {
        panic!("{got:?}")
    };
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].0.place.name.as_deref(), Some("cache"));
    assert_eq!(rows[0].0.place.lines.unwrap().first, 1);
    assert!(rows[0].0.text.contains("1 of 2"), "{rows:?}");
    assert_eq!(got.crossings, [Crossing::Beyond]);
}

#[test]
fn assignments_and_collection_operations_can_change_shared_data() {
    for (path, text) in [
        (FILE, "size=0\ndef bump():\n    global size\n    size+=1\n"),
        (FILE, "data=[]\ndef store(n): data.append(n)\n"),
        ("src/a.go", "package a\nvar n int\nfunc bump(){n++}\n"),
        (
            "src/a.ts",
            "const items=new Map(); function add(){items.set(1,2)}",
        ),
        ("src/a.ts", "let n=0; function bump(){n=n+1}"),
        (
            "src/a.rs",
            "use std::sync::atomic::{AtomicU32,Ordering};\nstatic N:AtomicU32=AtomicU32::new(0);\nfn bump(){N.fetch_add(1,Ordering::Relaxed);}\n",
        ),
    ] {
        let got = judged(ROW, &[(path, text)], Some(&[]));
        assert_eq!(got.crossings, [Crossing::Beyond], "{path} {text} {got:?}");
    }
}

#[test]
fn locals_parameters_fields_and_reads_do_not_count() {
    for (path, text) in [
        (FILE, "data={1:5}\ndef read(): return data[1] == 5\n"),
        (FILE, "data={}\ndef add(data): data[1]=5\n"),
        (
            FILE,
            "data={}\ndef add():\n    data={}\n    data.update({1:2})\n",
        ),
        (FILE, "data=[]\ndef add(obj): obj.data.append(1)\n"),
        ("src/a.go", "package a\nvar n int\nfunc bump(){n:=2;n++}\n"),
        ("src/a.ts", "let n=0; function bump(){let n=3;n++}"),
        (
            "src/a.rs",
            "static N:u32=0;\nfn bump(mut value: Vec<u32>){value.push(N);}\n",
        ),
    ] {
        let got = judged(ROW, &[(path, text)], Some(&[]));
        assert!(
            matches!(got.outcome, Outcome::Clear { examined: 1, .. }),
            "{text} {got:?}"
        );
    }
}

#[test]
fn a_new_writer_is_not_a_new_binding() {
    for path in [FILE, "src/old.py"] {
        let got = judged(ROW, &[(FILE, FILL)], Some(&[(path, "cache = {}\n")]));
        assert_eq!(got.crossings, [Crossing::Within], "{got:?}");
    }
}

#[test]
fn missing_history_or_broken_source_leaves_the_result_open() {
    let missing = judged(ROW, &[(FILE, FILL)], None);
    assert!(
        matches!(missing.outcome, Outcome::Unknown { .. }),
        "{missing:?}"
    );
    let broken = format!("{FILL}x = = 1\n");
    let got = judged(ROW, &[(FILE, &broken)], Some(&[]));
    assert!(matches!(got.outcome, Outcome::Unknown { .. }), "{got:?}");
}

#[test]
fn a_file_with_only_a_function_has_no_data_bindings() {
    let code = "def rate(n): return n+1\n";
    let got = judged(ROW, &[(FILE, code)], Some(&[]));
    assert!(matches!(got.outcome, Outcome::NotHere), "{got:?}");
}

#[test]
fn a_branch_local_variable_stops_hiding_the_global_after_its_block() {
    let code = "let total=0; function act(n:number){if(n<1){let total=1; total++;} total++;}";
    let got = judged(ROW, &[("src/a.ts", code)], Some(&[]));
    assert_eq!(got.crossings, [Crossing::Beyond], "{got:?}");
}

#[test]
fn a_copy_cannot_use_an_existing_binding_as_its_history() {
    let old = (FILE, "cache = {}\n");
    let got = judged(
        ROW,
        &[(FILE, "cache = {}\nunit = 0\n"), ("src/other.py", FILL)],
        Some(&[old]),
    );
    assert_eq!(got.crossings, [Crossing::Beyond], "{got:?}");
}

#[test]
fn an_enclosing_parameter_and_a_temporary_are_not_shared_data() {
    for (path, code) in [
        (
            FILE,
            "data=[]\ndef outer(data):\n    def inner(): data.append(1)\n    inner()\n",
        ),
        (
            "src/a.rs",
            "use std::cell::Cell;\nconst N: Cell<u32> = Cell::new(0);\nfn set(){ N.set(1); }\n",
        ),
    ] {
        let got = judged(ROW, &[(path, code)], Some(&[]));
        assert!(
            matches!(got.outcome, Outcome::Clear { examined: 1, .. }),
            "{code} {got:?}"
        );
    }
}

#[test]
fn a_rust_const_is_a_value_but_a_static_is_shared() {
    let code = "use std::sync::atomic::{AtomicU32, Ordering};\nconst A:AtomicU32=AtomicU32::new(0);\nstatic B:AtomicU32=AtomicU32::new(0);\nfn next(){ A.store(0,Ordering::Relaxed); B.store(0,Ordering::Relaxed); }\n";
    let got = judged(ROW, &[("src/a.rs", code)], Some(&[]));
    let Outcome::Found { rows, .. } = got.outcome else {
        panic!("{got:?}")
    };
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0].0.place.name.as_deref(), Some("B"));
    assert!(rows[0].0.text.contains("1 of 2"));
}

#[test]
fn go_builtin_writes_require_the_builtin_callee() {
    let path = "src/a.go";
    let common = "package demo\nvar data = map[int]int{}\n";
    for (body, other) in [
        (
            "func size(clear func(map[int]int) int) int { return clear(data) }",
            "package demo\n",
        ),
        (
            "func record(){delete(data,1)}",
            "package demo\nfunc delete(m map[int]int, k int) int {return m[k]}\n",
        ),
    ] {
        let text = format!("{common}{body}\n");
        let peer = ("src/b.go", other);
        let got = judged(ROW, &[(path, &text), peer], Some(&[peer]));
        assert!(
            matches!(got.outcome, Outcome::Clear { examined: 1, .. }),
            "{text} {got:?}"
        );
    }
    for op in ["delete(data,1)", "clear(data)"] {
        let text = format!("{common}func record(){{{op}}}\n");
        let got = judged(ROW, &[(path, &text)], Some(&[]));
        assert_eq!(got.crossings, [Crossing::Beyond], "{got:?}");
    }
}
