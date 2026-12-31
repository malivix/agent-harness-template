//! An import edge is judged by its strongest use.
use crate::engine::answer::{Newness, Outcome, Reason};
use crate::measures::shape::tests::judged;
const ROW: &str = "kind-of-coupling";
type Files<'a> = &'a [(&'a str, &'a str)];

fn check(base: Files<'_>, head: Files<'_>, expected: Option<(&str, u32, &str)>) {
    let out = judged(ROW, head, Some(base)).outcome;
    if matches!(&out, Outcome::Clear { .. }) {
        assert!(expected.is_none(), "missing {expected:?}");
        return;
    }
    let Outcome::Found { rows, open, .. } = out else {
        panic!("{out:?}")
    };
    assert!(open.is_empty(), "{open:?}");
    let mut new = rows.iter().filter(|(_, n)| *n == Newness::New);
    if let Some((path, line, kind)) = expected {
        let hit = &new.next().unwrap_or_else(|| panic!("{rows:?}")).0;
        assert_eq!(hit.place.path.as_deref(), Some(std::path::Path::new(path)));
        assert_eq!(hit.place.lines.unwrap().first, line);
        assert!(hit.text.to_lowercase().contains(kind), "{hit:?}");
    }
    assert!(new.next().is_none(), "{rows:?}");
    assert!(
        rows.iter()
            .all(|(_, n)| matches!(n, Newness::New | Newness::Old))
    );
}
fn python(state: &str, body: &str, expected: Option<(u32, &str)>) {
    let defined = ("prefs.py", state);
    check(
        &[defined],
        &[defined, ("main.py", body)],
        expected.map(|(n, k)| ("main.py", n, k)),
    );
}
#[test]
fn assignments_to_an_imported_global_are_shared_state() {
    python(
        "total=0",
        "import prefs\ndef run():\n    prefs.total = 4",
        Some((3, "common")),
    );
}
#[test]
fn assignment_through_an_alias_is_still_a_write() {
    python(
        "total=0",
        "import prefs as p\ndef run():\n    p.total += 5",
        Some((3, "common")),
    );
}
#[test]
fn two_writes_to_the_same_module_are_one_edge() {
    python(
        "total=0\nrate=0",
        "import prefs\ndef run():\n    prefs.rate = 2\n    prefs.total += 2",
        Some((3, "common")),
    );
}
#[test]
fn reading_a_constant_or_comparing_it_does_not_change_it() {
    python(
        "LIMIT=30",
        "import prefs\ndef full(n): return prefs.LIMIT == n",
        None,
    );
}
#[test]
fn assigning_a_local_copy_does_not_change_the_source() {
    python(
        "total=0",
        "from prefs import total\ndef reset():\n    total=0\n    return total",
        None,
    );
}
#[test]
fn a_parameter_can_hide_a_module() {
    python(
        "total=0",
        "import prefs\ndef run(prefs):\n    prefs.total=6",
        None,
    );
}
#[test]
fn a_private_field_of_an_imported_instance_is_content() {
    python(
        "class Dial:\n    _rate=0\ndial=Dial()",
        "from prefs import dial\ndef update():\n    dial._rate=4",
        Some((3, "content")),
    );
}
#[test]
fn a_public_field_of_a_passed_record_is_data() {
    python(
        "class Dial:\n    rate=0",
        "from prefs import Dial\ndef update(d:Dial):\n    d.rate=4",
        None,
    );
}
#[test]
fn an_unrelated_record_with_the_same_spelling_does_not_establish_a_link() {
    python(
        "class Dial:\n    _rate=0",
        "from prefs import Dial\nclass Local:\n    _rate=2\ndef update(d:Local):\n    d._rate=4",
        None,
    );
}
#[test]
fn an_old_write_to_the_same_edge_does_not_count_again() {
    let data = ("prefs.py", "total=0");
    check(
        &[data, ("main.py", "import prefs\nprefs.total=5")],
        &[data, ("main.py", "import prefs as p\n\np.total=8")],
        None,
    );
}
#[test]
fn an_import_can_change_from_read_to_write() {
    let data = ("prefs.py", "total=0");
    check(
        &[data, ("main.py", "import prefs\nn=prefs.total")],
        &[data, ("main.py", "import prefs\nprefs.total=8")],
        Some(("main.py", 2, "common")),
    );
}
#[test]
fn go_qualified_assignment_names_the_exporting_package() {
    let module = ("go.mod", "module example.org/tool\n\ngo 1.24\n");
    let prefs = ("prefs/main.go", "package prefs\nvar Total int");
    let caller = (
        "main.go",
        "package main\nimport p \"example.org/tool/prefs\"\nfunc main(){p.Total++}",
    );
    check(
        &[module, prefs],
        &[module, prefs, caller],
        Some(("main.go", 3, "common")),
    );
}
#[test]
fn rust_can_write_a_foreign_static_through_a_renamed_import() {
    let root = ("src/lib.rs", "pub mod prefs;\npub mod worker;");
    let prefs = ("src/prefs.rs", "pub static mut TOTAL:i32=0;");
    let caller = (
        "src/worker.rs",
        "use crate::prefs::TOTAL as SUM;\npub fn run(){unsafe {SUM=4;}}",
    );
    check(
        &[root, prefs],
        &[root, prefs, caller],
        Some(("src/worker.rs", 2, "common")),
    );
}
#[test]
fn a_private_field_on_a_typescript_parameter_has_a_known_owner() {
    let prefs = ("prefs.ts", "export class Dial { _rate=0; }");
    let caller = (
        "worker.ts",
        "import {Dial} from './prefs';\nfunction set(dial:Dial){\n    dial._rate=4;\n}",
    );
    check(
        &[prefs],
        &[prefs, caller],
        Some(("worker.ts", 3, "content")),
    );
}
#[test]
fn a_branch_controlled_by_a_literal_does_not_cross_the_write_limit() {
    python(
        "def choose(flag):\n    if flag: return 1\n    return 0",
        "from prefs import choose\nfirst=choose(True)",
        None,
    );
}
#[test]
fn an_unresolved_module_cannot_prove_a_write() {
    let out = judged(
        ROW,
        &[("main.py", "from . import missing\nmissing.total=2")],
        Some(&[]),
    )
    .outcome;
    assert!(
        matches!(out,Outcome::Unknown{ref why,..} if why.contains(&Reason::UnclearLink)),
        "{out:?}"
    );
}
#[test]
fn a_change_needs_a_base_for_comparison() {
    let out = judged(
        ROW,
        &[
            ("main.py", "import prefs\nprefs.total=2"),
            ("prefs.py", "total=0"),
        ],
        None,
    )
    .outcome;
    assert!(
        matches!(out,Outcome::Unknown{ref why,..} if why.contains(&Reason::NoMergeBase)),
        "{out:?}"
    );
}
#[test]
fn a_python_package_can_import_a_sibling_module_under_an_alias() {
    let init = ("tools/__init__.py", "");
    let data = ("tools/state.py", "LIMIT = 8\ntotal = 0");
    let caller = (
        "tools/ui.py",
        "from . import state as st\ndef update():\n    st.total += 1",
    );
    check(
        &[init, data],
        &[init, data, caller],
        Some((caller.0, 3, "common")),
    );
}

#[test]
fn rust_can_import_the_module_instead_of_the_static() {
    let root = ("src/lib.rs", "pub mod prefs;\npub mod worker;");
    let prefs = ("src/prefs.rs", "pub static mut TOTAL:i32=0;");
    let caller = (
        "src/worker.rs",
        "use crate::prefs as p;\npub fn run(){unsafe {p::TOTAL=4;}}",
    );
    check(
        &[root, prefs],
        &[root, prefs, caller],
        Some((caller.0, 2, "common")),
    );
}
