//! Count observed finite tuples, not repeated constructions or inferred inputs.
use super::tests::judged;
use crate::engine::answer::{Newness, Outcome, Reason};
use crate::measures::{Catalog, RunWhen, run};
const ROW: &str = "impossible-states";
const RUST: &str = "struct State { a: bool, b: bool, c: bool }\n";
const ONE: &str = "fn first() -> State { State { a:true, b:false, c:false } }\n";
const TWO: &str = "fn second() -> State { State { c:true, b:false, a:false } }\n";
const THREE: &str = "fn third() -> State { State { a:false, b:true, c:false } }\n";
fn hit(out: Outcome, ty: &str, n: usize) {
    let Outcome::Found { rows, .. } = out else {
        panic!("{out:?}")
    };
    assert_eq!(rows.len(), 1);
    let (f, age) = &rows[0];
    assert_eq!(f.place.name.as_deref(), Some(ty));
    assert_eq!(*age, Newness::New);
    assert!(
        f.text.contains(&format!("{n} distinct")) && f.text.contains('?'),
        "{f:?}"
    );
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
        matches!(out, Outcome::Unknown { why,.. } if why.contains(&Reason::UnknownForm)),
        "{out:?}"
    );
}
fn rust(code: &str) -> Outcome {
    judged(ROW, &[("src/lib.rs", code)], &[]).outcome
}
#[test]
fn two_of_eight_leave_two_bits_but_three_do_not() {
    let two = RUST.to_owned() + ONE + TWO;
    hit(rust(&two), "State", 2);
    quiet(&rust(&(two.clone() + THREE)));
    let duplicate = "fn same() -> State { State { b:false, c:false, a:true } }\n";
    hit(rust(&(two + duplicate)), "State", 2);
}
#[test]
fn a_preexisting_type_is_not_a_new_type() {
    let code = RUST.to_owned() + ONE;
    quiet(&judged(ROW, &[("src/lib.rs", &code)], &[("src/lib.rs", RUST)]).outcome);
}
#[test]
fn a_computed_value_or_an_omitted_default_can_hide_a_combination() {
    for s in [
        "fn next(x:bool)->State{State{a:x,b:false,c:false}}\n",
        "fn next(s:State)->State{State{a:true,..s}}\n",
    ] {
        uncertain(&rust(&(RUST.to_owned() + ONE + s)));
    }
}
#[test]
fn enum_alternatives_and_option_presence_multiply_the_domain() {
    let s = "enum Mode {A,B,C}\nstruct Row { mode:Mode, data:Option<i32>, ok:bool }\nfn a()->Row {Row{mode:Mode::A,data:Some(1),ok:true}}\nfn b()->Row {Row{mode:Mode::A,data:Some(2),ok:true}}\nfn c()->Row {Row{mode:Mode::B,data:None,ok:false}}\n";
    hit(rust(s), "Row", 2);
}
#[test]
fn inputs_outside_the_project_and_unbounded_fields_stay_open() {
    uncertain(&rust(RUST));
    let s = "struct Row { a:bool,b:bool,c:String }\nfn next(c:String)->Row{Row{a:true,b:true,c}}\n";
    uncertain(&rust(s));
}
#[test]
fn external_construction_and_untyped_spreads_cannot_prove_absence() {
    let s = "class State { a:boolean; b:boolean; c:boolean; }\nconst old:State={a:true,b:true,c:false};\n";
    let config = s.to_owned() + "const live:State=readFile();\n";
    let spread = s.to_owned() + "const live:State={...input,a:false};\n";
    for code in [config, spread] {
        uncertain(&judged(ROW, &[("a.ts", &code)], &[]).outcome);
    }
}
#[test]
fn a_python_keyword_and_a_positional_call_can_be_the_same_tuple() {
    let s = "from dataclasses import dataclass\n@dataclass\nclass Flags:\n    a:bool\n    b:bool\n    c:bool\none=Flags(True,False,False)\ntwo=Flags(c=False,a=True,b=False)\n";
    hit(judged(ROW, &[("a.py", s)], &[]).outcome, "Flags", 1);
    uncertain(
        &judged(
            ROW,
            &[("a.py", &(s.to_owned() + "three=Flags(a=False)\n"))],
            &[],
        )
        .outcome,
    );
}
#[test]
fn state_counts_stay_off_the_default_path() {
    let catalog = Catalog::load().unwrap();
    let row = catalog.find(ROW).unwrap();
    assert!(!run::is_due(row, RunWhen::Verify));
    assert!(run::is_due(row, RunWhen::Schedule));
}

#[test]
fn rust_self_constructs_the_enclosing_record() {
    let code = RUST.to_owned()
        + ONE
        + TWO
        + "impl State { fn third() -> Self { Self { a:false,b:true,c:false } } }\n";
    quiet(&rust(&code));
}
