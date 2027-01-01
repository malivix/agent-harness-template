//! Boundaries and attribution for field access and newly added members.
use super::tests::judged;
use crate::engine::answer::{Newness, Outcome, Reason};
use crate::measures::{Catalog, RunWhen, run};
use std::fmt::Write as _;

const FOREIGN: &str = "god-class-feature-envy";
const MISSED: &str = "forgotten-sibling-field";
const DATA: &str =
    "class Data:\n    a:int\n    b:int\n    c:int\n    d:int\n    e:int\n    f:int\n";
const COPY: &str = "def copy(v:Data): return v.a+v.b+v.c+v.d+v.e\n";
const READ: &str = "class Reader:\n    a:int\n    b:int\n    c:int\n    def read(self,v:Data): return v.a+v.b+v.c+v.d+v.e+v.f\n";

fn found(out: Outcome, want: &[&str]) {
    let Outcome::Found { rows, .. } = out else {
        panic!("{out:?}")
    };
    let mut got: Vec<_> = rows
        .iter()
        .map(|(f, age)| {
            assert_eq!(*age, Newness::New, "{f:?}");
            assert!(f.text.contains('?'), "{f:?}");
            f.place.name.as_deref().unwrap()
        })
        .collect();
    got.sort_unstable();
    assert_eq!(got, want);
}
fn quiet(out: &Outcome) {
    assert!(
        matches!(
            out,
            Outcome::Clear { .. } | Outcome::Unchanged { .. } | Outcome::NoneNew { .. }
        ),
        "{out:?}"
    );
}
fn uncertain(out: &Outcome) {
    assert!(
        matches!(out,Outcome::Unknown{why,..} if why.contains(&Reason::UnclearLink)),
        "{out:?}"
    );
}
fn check(id: &str, head: &str, old: &str) -> Outcome {
    judged(id, &[("a.py", head)], &[("a.py", old)]).outcome
}
#[test]
fn six_different_foreign_fields_but_not_six_accesses_or_one_third_local() {
    let head = DATA.to_owned() + READ;
    found(check(FOREIGN, &head, DATA), &["Reader.read"]);
    quiet(&check(FOREIGN, &head.replace("+v.f", "+v.a"), DATA));
    quiet(&check(
        FOREIGN,
        &head.replace("+v.f", "+v.f+self.a+self.b+self.c"),
        DATA,
    ));
    found(
        check(FOREIGN, &head.replace("+v.f", "+v.f+self.a+self.b"), DATA),
        &["Reader.read"],
    );
    quiet(&check(FOREIGN, &(head.clone() + "# retained\n"), &head));
}
#[test]
fn a_field_of_the_same_type_on_another_instance_is_still_local() {
    let head = DATA.to_owned() + "    def read(self,v:Data): return v.a+v.b+v.c+v.d+v.e+v.f\n";
    quiet(&check(FOREIGN, &head, DATA));
}
#[test]
fn six_providers_do_not_count_as_few() {
    let mut source = String::new();
    for i in 0..6 {
        writeln!(source, "class D{i}:\n    x:int").unwrap();
    }
    source += "class C:\n    def run(self,a:D0,b:D1,c:D2,d:D3,e:D4,f:D5): return a.x+b.x+c.x+d.x+e.x+f.x\n";
    quiet(&check(FOREIGN, &source, ""));
    found(
        check(
            FOREIGN,
            &source
                .replace("f:D5", "f:D4")
                .replace("class D4:\n", "class D4:\n    y:int\n")
                .replace("+f.x", "+f.y"),
            "",
        ),
        &["C.run"],
    );
}
fn big(n: usize, field: &str) -> String {
    let start = DATA.to_owned()
        + "class Large:\n    x:int\n    y:int\n    z:int\n    def one(self,v:Data):\n";
    start
        + &"        if self.x: pass\n".repeat(n)
        + "        return v.a+v.b+v.c\n    def two(self,v:Data): return self.y+v.d+v.e+v.f\n    def three(self): return self."
        + field
        + "\n"
}
#[test]
fn class_needs_all_three_conditions_and_they_must_be_new() {
    let hit = big(44, "z");
    found(check(FOREIGN, &hit, &big(43, "z")), &["Large"]);
    quiet(&check(FOREIGN, &big(43, "z"), DATA));
    quiet(&check(FOREIGN, &big(44, "y"), DATA));
    quiet(&check(FOREIGN, &hit.replace("+v.f", ""), DATA));
    quiet(&check(FOREIGN, &big(45, "z"), &hit));
}
#[test]
fn untyped_parameters_are_never_matched_by_spelling() {
    let unknown = (DATA.to_owned() + READ).replace("v:Data", "v");
    uncertain(&check(FOREIGN, &unknown, DATA));
    uncertain(&check(
        MISSED,
        &(DATA.to_owned() + &COPY.replace("v:Data", "v")),
        &DATA.replace("    f:int\n", ""),
    ));
}
#[test]
fn a_new_field_needs_four_of_five_or_three_of_three() {
    for (n, used, hit) in [
        (2, 2, false),
        (3, 3, true),
        (5, 4, true),
        (5, 3, false),
        (6, 4, false),
    ] {
        let old = DATA.lines().take(n + 1).collect::<Vec<_>>().join("\n") + "\n";
        let names = ["v.a", "v.b", "v.c", "v.d", "v.e", "v.f"];
        let code = format!("def copy(v:Data): return {}\n", names[..used].join("+"));
        let src = old.clone() + "    currency:int\n" + &code;
        let result = check(MISSED, &src, &(old + &code));
        if hit {
            found(result, &["copy Data.currency"]);
        } else {
            quiet(&result);
        }
    }
}
#[test]
fn handled_fields_and_other_types_with_the_same_names_are_quiet() {
    let new = DATA.to_owned() + COPY;
    let old = new.replace("    f:int\n", "");
    quiet(&check(MISSED, &new.replace("v.e", "v.e+v.f"), &old));
    quiet(&check(MISSED, &(new.clone() + "# stable\n"), &new));
    let other = DATA.replace("Data", "Other") + &COPY.replace("v:Data", "v:Other");
    quiet(&check(
        MISSED,
        &(DATA.to_owned() + &other),
        &(DATA.replace("    f:int\n", "") + &other),
    ));
}
#[test]
fn an_imported_alias_identifies_the_type_across_files() {
    let before = DATA.replace("    f:int\n", "");
    let code = "from row import Data as D\ndef copy(v:D): return v.a+v.b+v.c+v.d+v.e\n";
    let j = judged(
        MISSED,
        &[("row.py", DATA), ("use.py", code)],
        &[("row.py", &before), ("use.py", code)],
    );
    found(j.outcome, &["copy Data.f"]);
}
#[test]
fn only_an_existing_targeted_reason_can_excuse_a_projection() {
    let decl = "harness/declared.toml";
    let yes = "[[allow]]\nrow='forgotten-sibling-field'\nplace='a.py:copy:Data.f'\nreason='Display only'\n";
    let head = DATA.to_owned() + COPY;
    let base = head.replace("    f:int\n", "");
    let result = |old: &str| {
        judged(
            MISSED,
            &[("a.py", &head), (decl, yes)],
            &[("a.py", &base), (decl, old)],
        )
        .outcome
    };
    quiet(&result(yes));
    for old in [
        String::new(),
        yes.to_owned() + "until='2000-01-01'\n",
        yes.replace("copy", "other"),
    ] {
        found(result(&old), &["copy Data.f"]);
    }
}
#[test]
fn a_new_variant_can_be_missed_in_a_function_handling_the_others() {
    let old =
        "enum Mode { A,B,C }\nfn check(m: Mode) -> bool { matches!(m,Mode::A|Mode::B|Mode::C) }\n";
    let new = old.replace("A,B,C", "A,B,C,D");
    let test = |s: &str| judged(MISSED, &[("src/lib.rs", s)], &[("src/lib.rs", old)]).outcome;
    found(test(&new), &["check Mode.D"]);
    quiet(&test(&new.replace("::C)", "::C|Mode::D)")));
}
#[test]
fn matching_all_enum_variants_does_not_read_another_objects_fields() {
    let src = "enum Mode { A,B,C,D,E,F }\nstruct Reader {}\nimpl Reader { pub fn accepts(&self,m:Mode)->bool {matches!(m,Mode::A|Mode::B|Mode::C|Mode::D|Mode::E|Mode::F)} }\n";
    quiet(&judged(FOREIGN, &[("src/lib.rs", src)], &[]).outcome);
}
#[test]
fn a_typed_chain_uses_the_inner_record() {
    let base = DATA.replace("    f:int\n", "")
        + "class Box:\n    data:Data\n    def display(self): return self.data.a+self.data.b+self.data.c+self.data.d+self.data.e\n";
    let head = base.replace("class Box:", "    f:int\nclass Box:");
    found(check(MISSED, &head, &base), &["Box.display Data.f"]);
}
#[test]
fn field_rules_stay_explicit() {
    let catalog = Catalog::load().unwrap();
    for name in [FOREIGN, MISSED] {
        let row = catalog.find(name).unwrap();
        assert!(!run::is_due(row, RunWhen::Verify));
        assert!(run::is_due(row, RunWhen::Schedule));
    }
}
