//! Hand calculations for method connections and distinct responses.
use super::tests::{judged, values};
use crate::engine::answer::{BaseValue, Outcome, Reason};
use crate::measures::{Catalog, Crossing, RunWhen, run};

const LINKS: &str = "tcc-lcc";
const RESPONSE: &str = "rfc";

fn shares(code: &str, tight: f64, loose: f64) {
    let rows = values(judged(LINKS, &[("a.py", code)], &[]));
    assert_eq!(rows.len(), 2);
    for (name, want) in [("C TCC", tight), ("C LCC", loose)] {
        let (f, crossing) = rows
            .iter()
            .find(|(f, _)| f.place.name.as_deref() == Some(name))
            .unwrap();
        let got = f.sides.head.amount.as_number().unwrap();
        assert!((got - want).abs() < 1e-10, "{got} vs {want}");
        assert_eq!(*crossing == Crossing::Beyond, want < 0.5);
    }
}
#[test]
fn shared_fields_can_connect_by_a_bridge() {
    let chain = "class C:\n    x=0\n    y=0\n    def a(self): return self.x\n    def b(self): return self.x+self.y\n    def c(self): return self.y\n    def d(self): return self.y\n";
    shares(chain, 4. / 6., 1.);
    shares(&chain.replace("self.x+self.y", "self.x"), 2. / 6., 2. / 6.);
}
#[test]
fn only_private_helpers_pass_their_fields_to_callers() {
    let code = "class C:\n    x=0\n    def _fetch(self): return self.x\n    def _other(self): return self._fetch()\n    def a(self): return self._other()\n    def b(self): return self.x\n";
    shares(code, 1., 1.);
    shares(&code.replace("_fetch", "fetch"), 1. / 3., 1. / 3.);
}
#[test]
fn a_stateless_type_and_a_single_public_method_have_no_share() {
    for s in [
        "class C:\n    def a(self): return 1\n    def b(self): return 2\n",
        "class C:\n    x=0\n    def a(self): return self.x\n    def _b(self): return self.x\n",
    ] {
        let j = judged(LINKS, &[("a.py", s)], &[]);
        assert!(
            matches!(j.outcome, Outcome::Unknown{ref why,..} if why.contains(&Reason::Undefined)),
            "{j:?}"
        );
    }
}
#[test]
fn unknown_receiver_is_not_an_edge_to_a_method_with_the_same_name() {
    let s = "class C:\n    x=0\n    def a(self, o): return o.b()\n    def b(self): return self.x\n";
    for id in [RESPONSE, LINKS] {
        let j = judged(id, &[("a.py", s)], &[]);
        assert!(
            matches!(j.outcome, Outcome::Unknown{ref why,..} if why.contains(&Reason::UnclearLink)),
            "{j:?}"
        );
    }
}
#[test]
fn responses_exclude_repeated_and_transitive_calls_and_count_own_methods_once() {
    let s = "def deep(): return 1\ndef outside(): return deep()\nclass C:\n    def a(self): return self.b()+outside()+outside()\n    def b(self): return 1\n";
    let old = s.replace("+outside()+outside()", "");
    let rows = values(judged(RESPONSE, &[("a.py", s)], &[("a.py", &old)]));
    assert_eq!(rows.len(), 1);
    let sides = &rows[0].0.sides;
    assert_eq!(sides.head.amount.as_number(), Some(3.));
    assert!(
        matches!(sides.bases.as_slice(),[BaseValue::Known{value,..}] if value.amount.as_number()==Some(2.))
    );
}
#[test]
fn different_owners_keep_their_own_method_with_the_same_spelling() {
    let s = "class A:\n    def go(self): return 0\nclass B:\n    def go(self): return 1\nclass C:\n    def both(self): return A.go(self)+B.go(self)\n";
    let rows = values(judged(RESPONSE, &[("a.py", s)], &[]));
    let c = rows
        .iter()
        .find(|(f, _)| f.place.name.as_deref() == Some("C"))
        .unwrap();
    assert_eq!(c.0.sides.head.amount.as_number(), Some(3.));
}
#[test]
fn method_links_are_explicit_only() {
    let catalog = Catalog::load().unwrap();
    for id in [LINKS, RESPONSE] {
        let row = catalog.find(id).unwrap();
        assert!(!run::is_due(row, RunWhen::Verify));
        assert!(run::is_due(row, RunWhen::Schedule));
    }
}
