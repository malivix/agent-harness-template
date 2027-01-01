//! Hand counts of directed and undirected links and of calls and fields.
use super::tests::{judged, values};
use crate::engine::answer::{BaseValue, Outcome, Reason};
use crate::measures::{Catalog, Crossing, RunWhen, run};
use std::fmt::Write as _;

const H: &str = "relational-cohesion";
const CBO: &str = "cbo";
const BOTH: &str = "mpc-dac";

fn value(id: &str, s: &str, name: &str) -> f64 {
    let rows = values(judged(id, &[("a.py", s)], &[]));
    let hit = rows
        .iter()
        .find(|(f, _)| f.place.name.as_deref() == Some(name))
        .unwrap_or_else(|| panic!("{name}: {rows:?}"));
    hit.0.sides.head.amount.as_number().unwrap()
}

#[test]
fn reciprocal_links_count_twice_in_a_package_but_once_per_neighbor() {
    let s = "class A:\n    a:A\n    first:B\n    again:B\nclass B:\n    back:A\n    def send(self, to:C): pass\nclass C: pass\n";
    assert_eq!(value(CBO, s, "A"), 1.);
    assert_eq!(value(CBO, s, "B"), 2.);
    assert_eq!(value(CBO, s, "C"), 1.);
    let rows = values(judged(H, &[("a.py", s)], &[]));
    assert_eq!(rows.len(), 1);
    let f = &rows[0].0;
    assert_eq!(f.sides.head.amount.as_number(), Some(4. / 3.));
    assert!(
        f.text.contains("3 links") && f.text.contains("3 types"),
        "{f:?}"
    );
}
#[test]
fn empty_and_single_type_packages_do_not_raise_warnings() {
    let j = judged(H, &[("a.py", "def f(): pass\n")], &[]);
    assert!(
        matches!(j.outcome, Outcome::Unknown{ref why,..} if why.contains(&Reason::Undefined)),
        "{j:?}"
    );
    let rows = values(judged(H, &[("a.py", "class C: pass\n")], &[]));
    assert_eq!(rows[0].0.sides.head.amount.as_number(), Some(1.));
    assert_eq!(rows[0].1, Crossing::NoMark);
}
#[test]
fn external_sites_repeat_but_own_calls_do_not_count() {
    let s = "def free(): return 1\nclass C:\n    def own(self): return 1\n    def both(self): return free()+free()+self.own()\n";
    assert_eq!(value(BOTH, s, "C MPC"), 2.);
    assert_eq!(value(BOTH, s, "C DAC"), 0.);
}
#[test]
fn a_container_is_one_field_and_self_and_primitive_fields_are_never_foreign() {
    let s =
        "class A: pass\nclass B: pass\nclass C:\n    x:int\n    y:A\n    z:dict[A,B]\n    own:C\n";
    assert_eq!(value(BOTH, s, "C DAC"), 2.);
    assert_eq!(value(CBO, s, "C"), 2.);
}
#[test]
fn imports_distinguish_same_named_types_and_count_aliases_once() {
    let files = [
        ("a.py", "class Data: pass\n"),
        ("b.py", "class Data: pass\n"),
        (
            "client.py",
            "from a import Data as A\nfrom b import Data as B\nclass C:\n    x:A\n    y:B\n    z:A\n",
        ),
    ];
    let rows = values(judged(CBO, &files, &[]));
    assert_eq!(rows.len(), 3);
    for (f, _) in rows {
        let want = if f.place.name.as_deref() == Some("C") {
            2.
        } else {
            1.
        };
        assert_eq!(f.sides.head.amount.as_number(), Some(want), "{f:?}");
    }
}
#[test]
fn a_qualified_type_can_share_its_short_name_with_a_local_declaration() {
    let files = [
        ("models.py", "class Data: pass\n"),
        (
            "client.py",
            "import models\nclass Data: pass\nclass C:\n    x:models.Data\n    y:Data\n",
        ),
    ];
    let rows = values(judged(CBO, &files, &[]));
    assert_eq!(rows.len(), 3);
    let c = rows
        .iter()
        .find(|(f, _)| f.place.name.as_deref() == Some("C"))
        .unwrap();
    assert_eq!(c.0.sides.head.amount.as_number(), Some(2.));
}

#[test]
fn uncertain_calls_do_not_remove_known_fields() {
    let s = "class Data: pass\nclass C:\n    obj:Data\n    def run(self, x): return x.unknown()\n";
    let rows = values(judged(BOTH, &[("a.py", s)], &[]));
    let field = rows
        .iter()
        .find(|(f, _)| f.place.name.as_deref() == Some("C DAC"))
        .unwrap();
    assert_eq!(field.0.sides.head.amount.as_number(), Some(1.));
    assert!(
        !rows
            .iter()
            .any(|(f, _)| f.place.name.as_deref() == Some("C MPC"))
    );
}

#[test]
fn an_unresolved_import_cannot_be_a_new_link() {
    let s = "from .absent import Data\nclass C:\n    x:Data\n";
    let external = s.replace(".absent", "absent");
    assert_eq!(value(CBO, &external, "C"), 0.);
    for id in [H, CBO] {
        let j = judged(id, &[("pkg/__init__.py", ""), ("pkg/a.py", s)], &[]);
        assert!(
            matches!(j.outcome, Outcome::Unknown{ref why,..} if why.contains(&Reason::UnclearLink)),
            "{j:?}"
        );
    }
}
#[test]
fn fields_and_calls_have_separate_percentiles_and_each_keeps_its_base() {
    let mut before = "def ping(): return 1\nclass Data: pass\n".to_owned();
    for i in 0..29 {
        writeln!(
            before,
            "class C{i}:\n    x:Data\n    y:Data\n    def go(self): return 0"
        )
        .unwrap();
    }
    let now = before.replacen("return 0", "return ping()", 1);
    let rows = values(judged(BOTH, &[("a.py", &now)], &[("a.py", &before)]));
    for (name, old, want) in [("C0 MPC", 0., true), ("C0 DAC", 2., false)] {
        let (f, mark) = rows
            .iter()
            .find(|(f, _)| f.place.name.as_deref() == Some(name))
            .unwrap();
        assert_eq!(*mark == Crossing::Beyond, want, "{f:?}");
        assert!(
            matches!(f.sides.bases.as_slice(),[BaseValue::Known{value,..}] if value.amount.as_number()==Some(old))
        );
    }
}
#[test]
fn relationships_only_run_on_request() {
    let catalog = Catalog::load().unwrap();
    for id in [H, CBO, BOTH] {
        let row = catalog.find(id).unwrap();
        assert!(!run::is_due(row, RunWhen::Verify));
        assert!(run::is_due(row, RunWhen::Schedule));
    }
}
