//! Structural wrappers versus wrappers that add behavior, and changes to an interface.
use crate::engine::answer::{Newness, Outcome, Reason};
use crate::measures::shape::tests::judged;

const ROW: &str = "pass-through-and-lone-interface";
fn report(path: &str, old: &str, new: &str) -> Outcome {
    judged(ROW, &[(path, new)], Some(&[(path, old)])).outcome
}
fn expect(out: Outcome, line: u32, name: &str, kind: &str) {
    let Outcome::Found { rows, open, .. } = out else {
        panic!("{out:?}")
    };
    assert!(open.is_empty(), "{open:?}");
    let new = rows
        .iter()
        .filter(|(_, n)| *n == Newness::New)
        .collect::<Vec<_>>();
    assert_eq!(new.len(), 1, "{rows:?}");
    let hit = &new[0].0;
    assert_eq!(hit.place.lines.unwrap().first, line);
    assert_eq!(hit.place.name.as_deref(), Some(name));
    assert!(hit.text.contains(kind), "{hit:?}");
}
fn quiet(out: Outcome) {
    match out {
        Outcome::Clear { .. } => {}
        Outcome::Found { rows, open, .. } => {
            assert!(open.is_empty(), "{open:?}");
            assert!(rows.iter().all(|(_, n)| *n == Newness::Old), "{rows:?}");
        }
        Outcome::Unchanged { .. }
        | Outcome::NoneNew { .. }
        | Outcome::Unknown { .. }
        | Outcome::NotHere => panic!("{out:?}"),
    }
}

#[test]
fn rust_tail_call_forwards_the_parameters() {
    let old = "fn sum(a:i32,b:i32)->i32{a+b}";
    expect(
        report(
            "app.rs",
            old,
            &format!("{old}\nfn total(x:i32,y:i32)->i32{{sum(x,y)}}"),
        ),
        2,
        "total",
        "forward",
    );
}
#[test]
fn a_python_store_has_a_known_definition() {
    let old = "class Store:\n    def load(self, key): return key+1";
    let new = format!(
        "{old}\nclass Service:\n    def __init__(self): self.store=Store()\n    def load(self, key): return self.store.load(key)"
    );
    expect(report("app.py", old, &new), 5, "load", "forward");
}
#[test]
fn a_typed_receiver_in_typescript_counts() {
    let old = "class Store { load(key:number){return key + 1;} }";
    let new = format!(
        "{old}\nclass Service {{\n constructor(private store:Store) {{}}\n load(key:number) {{ return this.store.load(key); }}\n}}"
    );
    expect(report("app.ts", old, &new), 4, "load", "forward");
}
#[test]
fn go_ignores_the_method_receiver() {
    let old = "package app\ntype Store struct{}\nfunc (s Store) Read(k int) int {return k+1}\ntype Service struct{store Store}";
    expect(
        report(
            "app.go",
            old,
            &format!("{old}\nfunc (s Service) Read(key int) int {{return s.store.Read(key)}}"),
        ),
        5,
        "Read",
        "forward",
    );
}
#[test]
fn wrapper_logic_changes_the_result_or_the_call() {
    let old = "def read(a,b): return a+b";
    for body in [
        "return read(a,b)+1",
        "return read(b,a)",
        "return read(a,0)",
        "if a: return read(a,b)",
        "return read(a+1,b)",
        "try: return read(a,b)\n    except ValueError: return 0",
        "print(a)\n    return read(a,b)",
    ] {
        quiet(report(
            "app.py",
            old,
            &format!("{old}\ndef get(a,b):\n    {body}"),
        ));
    }
}
#[test]
fn recursion_does_not_forward_to_another_function() {
    quiet(report("app.rs", "", "fn count(n:i32)->i32 { count(n) }"));
}
#[test]
fn a_dynamic_receiver_cannot_prove_an_extra_wrapper() {
    let out = report("app.py", "", "def new(x): return store.get(x)");
    assert!(
        matches!(out, Outcome::Unknown { ref why,.. } if why.contains(&Reason::UnclearLink)),
        "{out:?}"
    );
}
#[test]
fn two_rust_methods_are_one_implementation() {
    expect(
        report(
            "app.rs",
            "",
            "trait Api { fn read(&self); fn write(&self); }\nstruct Local;\nimpl Api for Local { fn read(&self) {} fn write(&self) {} }",
        ),
        1,
        "Api",
        "1 implementation",
    );
}
#[test]
fn a_typescript_interface_can_have_no_implementation() {
    expect(
        report("app.ts", "", "export interface User { key:number; }"),
        1,
        "User",
        "0 implementation",
    );
}
#[test]
fn a_python_protocol_with_two_concrete_types_is_quiet() {
    quiet(report(
        "app.py",
        "",
        "from typing import Protocol\nclass Service(Protocol):\n    def run(self): ...\nclass A(Service):\n    def run(self): return 1\nclass B(Service):\n    def run(self): return 2",
    ));
}
#[test]
fn go_requires_every_method() {
    let code = "package app\ntype API interface { Read(); Write() }\ntype A struct{}\nfunc (a A) Read(){}\nfunc (a A) Write(){}\ntype B struct{}\nfunc (b B) Read(){}";
    expect(report("app.go", "", code), 2, "API", "1 implementation");
    quiet(report(
        "app.go",
        "",
        &format!("{code}\nfunc (b *B) Write(){{}}"),
    ));
}
#[test]
fn an_unchanged_contract_can_lose_a_second_implementation() {
    let source =
        "pub trait View { fn open(&self); }\nstruct A;\nimpl View for A { fn open(&self){} }";
    let extra = "struct B;\nimpl View for B { fn open(&self){} }";
    let old = [("src/lib.rs", source), ("src/more.rs", extra)];
    let new = [("src/lib.rs", source)];
    expect(
        judged(ROW, &new, Some(&old)).outcome,
        1,
        "View",
        "1 implementation",
    );
}
#[test]
fn an_existing_wrapper_on_a_new_line_is_old() {
    let old = "def core(x): return x+1\ndef view(x): return core(x)";
    quiet(report("app.py", old, &format!("# document\n{old}")));
}
#[test]
fn a_new_wrapper_needs_a_base_for_comparison() {
    let report = judged(
        ROW,
        &[(
            "app.py",
            "def core(x): return x+1\ndef view(x): return core(x)",
        )],
        None,
    );
    assert!(
        matches!(report.outcome, Outcome::Unknown{ref why,..} if why.contains(&Reason::NoMergeBase)),
        "{report:?}"
    );
    assert!(
        !report
            .crossings
            .contains(&crate::measures::Crossing::Beyond)
    );
    assert!(
        !matches!(report.outcome, Outcome::Clear { .. }),
        "{report:?}"
    );
}

#[test]
fn an_interface_with_an_embedded_go_contract_needs_its_other_methods() {
    let out = report(
        "app.go",
        "",
        "package app\nimport \"io\"\ntype Port interface {io.Reader; Write()}\n",
    );
    assert!(
        matches!(out,Outcome::Unknown{ref why,..} if why.contains(&Reason::UnclearLink)),
        "{out:?}"
    );
}

#[test]
fn rust_error_translation_is_more_than_forwarding() {
    let text =
        "fn load(x:u32)->Result<u32,()> { Ok(x) }\nfn get(x:u32)->Option<u32> { load(x).ok() }";
    quiet(report("app.rs", "", text));
}

#[test]
fn defaulted_parameters_do_not_forward_the_whole_contract() {
    let old = "def read(x): return x+1";
    quiet(report(
        "app.py",
        old,
        &format!("{old}\ndef get(x=2): return read(x)"),
    ));
}
#[test]
fn changing_an_old_wrapper_can_make_a_new_one() {
    let old = "def read(x): return x+1\ndef view(x): return read(x+1)";
    let new = "def read(x): return x+1\ndef view(x): return read(x)";
    expect(report("app.py", old, new), 2, "view", "forward");
}
#[test]
fn a_rust_field_type_connects_a_trait_free_method_to_the_store() {
    let old = "struct Store;\nimpl Store { fn fetch(&self, n:i32)->i32 {n+1} }\nstruct Service {inner: Store}";
    expect(
        report(
            "src/lib.rs",
            old,
            &format!(
                "{old}\nimpl Service {{\n    fn fetch(&self, n:i32)->i32 {{self.inner.fetch(n)}}\n}}"
            ),
        ),
        5,
        "fetch",
        "forward",
    );
}
