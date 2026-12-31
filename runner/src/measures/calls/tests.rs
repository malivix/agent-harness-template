//! Which settings of a function do its callers use?
use crate::engine::answer::{Newness, Outcome, Reason};
use crate::measures::Catalog;
use crate::parsers::facts::{Beside, Case};

const CONSTANT: &str = "never-varying-parameter";
const OPTIONS: &str = "used-share-of-options";

fn judge(row: &str, path: &str, old: &str, new: &str) -> Outcome {
    let source = |text: &str| [(path.to_owned(), text.to_owned())].into_iter().collect();
    let case = Case {
        base: Some(source(old)),
        files: source(new),
        ..Case::default()
    };
    let catalog = Catalog::load().unwrap();
    case.judge(catalog.find(row).unwrap(), &super::UNIT, Beside::NOTHING)
        .unwrap()
        .outcome
}

fn found(out: Outcome, line: u32, name: &str, words: &str) {
    let Outcome::Found { rows, open, .. } = out else {
        panic!("{out:?}")
    };
    assert_eq!(open, vec![]);
    assert_eq!(rows.len(), 1, "{rows:?}");
    let (hit, new) = &rows[0];
    assert_eq!(*new, Newness::New);
    assert_eq!(hit.place.lines.unwrap().first, line);
    assert_eq!(hit.place.name.as_deref(), Some(name));
    assert!(hit.text.contains(words), "{hit:?}");
}

fn clear(out: &Outcome) {
    assert!(matches!(out, Outcome::Clear { .. }), "{out:?}");
}

fn unknown(out: &Outcome) {
    assert!(
        matches!(out,Outcome::Unknown{why,..} if why.iter().any(|r|matches!(r,Reason::UnclearLink|Reason::UnknownForm))),
        "{out:?}"
    );
}

const RS: &str = "fn paint(r: bool, g: bool, b: bool) {}\nfn main(){ paint(true,false,true); paint(false,true,false); paint(true,false,true); }";

#[test]
fn three_flags_form_eight_options_and_repeated_tuples_count_once() {
    found(judge(OPTIONS, "main.rs", "", RS), 1, "paint", "2 of 8");
}

#[test]
fn half_the_tuples_and_a_smaller_domain_are_clear() {
    let half = format!("{RS}\nfn more(){{ paint(true,true,true);paint(false,false,false); }}");
    clear(&judge(OPTIONS, "main.rs", "", &half));
    let small = "fn paint(r: bool, g: bool) {} fn main(){ paint(true,true); }";
    clear(&judge(OPTIONS, "main.rs", "", small));
}

#[test]
fn a_computed_option_prevents_a_share() {
    let code = RS.replacen("true", "pick()", 1);
    unknown(&judge(OPTIONS, "main.rs", "", &code));
}

#[test]
fn a_published_function_has_unseen_users() {
    let open = format!("pub {RS}");
    unknown(&judge(OPTIONS, "lib.rs", "", &open));
}

#[test]
fn a_repeated_literal_is_at_the_parameter_and_stays_private() {
    let code = "fn retry(\n    name: &str,\n    attempts: i32,\n) {}\nfn main(){retry(\"one\",27182);retry(\"two\",27182);}";
    let out = judge(CONSTANT, "main.rs", "", code);
    assert!(!format!("{out:?}").contains("27182"));
    found(out, 3, "attempts", "retry");
}

#[test]
fn a_single_call_and_a_changing_input_are_clear() {
    for code in [
        "fn try_it(n:i32) {} fn main(){try_it(3);}",
        "fn try_it(n:i32) {} fn main(){try_it(3);try_it(4);}",
    ] {
        clear(&judge(CONSTANT, "main.rs", "", code));
    }
}

#[test]
fn an_existing_constant_is_not_new() {
    let code = "fn try_it(n:i32) {} fn main(){try_it(3);try_it(3);}";
    let out = judge(CONSTANT, "main.rs", code, &format!("// moved\n{code}"));
    assert!(
        matches!(out,Outcome::Found{ref rows,..} if rows.len()==1&&rows[0].1==Newness::Old),
        "{out:?}"
    );
}

#[test]
fn a_default_that_no_caller_sets_is_named() {
    let code = "def _run(x, retries=2): return x\n_run(1)\n_run(2)\n";
    found(judge(CONSTANT, "job.py", "", code), 1, "retries", "_run");
}

#[test]
fn keywords_are_bound_by_name_in_both_orders() {
    let code = "def _run(x, retries=2): return x\n_run(x=1,retries=4)\n_run(retries=4,x=2)\n";
    found(judge(CONSTANT, "job.py", "", code), 1, "retries", "_run");
    clear(&judge(
        CONSTANT,
        "job.py",
        "",
        &code.replace("4,x=2", "3,x=2"),
    ));
}

#[test]
fn tests_are_not_product_callers() {
    let code = "fn tune(x:i32){}\nfn main(){tune(1);}\n#[test] fn check(){tune(1);}";
    clear(&judge(CONSTANT, "main.rs", "", code));
}

#[test]
fn an_external_or_required_signature_has_no_warning() {
    let code = "pub fn send(n:i32) {} fn run(){send(1);send(1);}";
    clear(&judge(CONSTANT, "lib.rs", "", code));
    let method = "trait Change {fn run(&self,n:i32);} struct A; impl Change for A{fn run(&self,n:i32){}} fn main(){A.run(1); A.run(1);}";
    clear(&judge(CONSTANT, "main.rs", "", method));
}

#[test]
fn a_callback_can_receive_different_values() {
    let code = "fn use_it(f:fn(i32)){} fn tune(n:i32){} fn run(){use_it(tune);tune(5);tune(5);}";
    unknown(&judge(CONSTANT, "main.rs", "", code));
}

#[test]
fn an_enum_and_a_boolean_are_finite() {
    let code = "type Mode='hot'|'cold'|'warm'|'none';\nfunction wash(m: Mode, spin: boolean) {}\nwash('hot',true); wash('cold',false);";
    found(judge(OPTIONS, "wash.ts", "", code), 2, "wash", "2 of 8");
}

#[test]
fn go_constants_supply_the_options() {
    let code = "package main\ntype Mode int\nconst (\n Hot Mode = iota\n Warm\n Cold\n None\n)\nfunc wash(mode Mode, spin bool) {}\nfunc main(){wash(Cold,true);wash(Hot,false)}";
    found(judge(OPTIONS, "wash.go", "", code), 9, "wash", "2 of 8");
}

#[test]
fn defaulted_flags_are_normalised_in_the_tuple() {
    let code = "def _paint(r: bool, g: bool, b: bool=False): pass\n_paint(True,False)\n_paint(True,False,b=False)\n_paint(False,True,True)\n";
    found(judge(OPTIONS, "paint.py", "", code), 1, "_paint", "2 of 8");
}

#[test]
fn the_function_body_can_change_without_moving_the_parameters() {
    let old = "fn paint(r: bool, g: bool, b: bool) {\n let before = 1;\n}\nfn main(){paint(true,false,true);}";
    let new = old.replace("before = 1", "now = 2");
    let out = judge(OPTIONS, "main.rs", old, &new);
    assert!(
        matches!(out,Outcome::Found{ref rows,..} if rows.len()==1&&rows[0].1==Newness::Old),
        "{out:?}"
    );
}

#[test]
fn unrelated_changes_do_not_select_options() {
    clear(&judge(
        OPTIONS,
        "main.rs",
        RS,
        &format!("{RS}\nfn unrelated(){{}}"),
    ));
}

#[test]
fn distinct_defaults_are_not_a_third_boolean() {
    let code = "function set(a: boolean=true,b: boolean=false) {}\nset(true);";
    clear(&judge(OPTIONS, "set.ts", "", code));
}

#[test]
fn a_rust_optional_boolean_has_three_values() {
    let code = "fn tune(a:Option<bool>, b:bool, c:bool) {}\nfn main(){tune(Some(true),true,false); tune(None,false,true);}";
    found(judge(OPTIONS, "main.rs", "", code), 1, "tune", "2 of 12");
}

#[test]
fn the_option_product_has_a_checked_limit() {
    let params = (0..65)
        .map(|i| format!("arg{i}: bool"))
        .collect::<Vec<_>>()
        .join(",");
    let out = judge(OPTIONS, "main.rs", "", &format!("fn huge({params}){{}}"));
    assert!(matches!(out,Outcome::Unknown{why,..} if why.contains(&Reason::WorkLimit)));
}

#[test]
fn a_variable_that_happens_to_share_an_enum_name_is_not_a_literal() {
    let code = "type Mode='hot'|'cold'|'warm'|'none';\nfunction wash(m: Mode, spin: boolean) {}\nfunction run(hot: Mode){ wash(hot,true); wash('cold',false); }";
    unknown(&judge(OPTIONS, "wash.ts", "", code));
}

#[test]
fn repeated_test_calls_do_not_supply_combinations() {
    let code =
        format!("{RS}\n#[test] fn check(){{paint(true,true,true);paint(false,false,false);}}");
    found(judge(OPTIONS, "main.rs", "", &code), 1, "paint", "2 of 8");
}

#[test]
fn a_callback_assignment_can_hide_an_extra_call() {
    let code = "fn tune(n:i32){} fn run(){let other=tune; other(3);tune(5);tune(5);}";
    unknown(&judge(CONSTANT, "main.rs", "", code));
}

#[test]
fn two_different_callees_do_not_share_parameter_counts() {
    let code = "fn left(x:i32){} fn right(x:i32){} fn run(){left(1);right(1);}";
    clear(&judge(CONSTANT, "main.rs", "", code));
}

#[test]
fn go_boolean_names_can_be_shadowed() {
    let plain = "package ink\nfunc paint(red bool) {}\nfunc run(){paint(true);paint(true)}";
    found(judge(CONSTANT, "ink.go", "", plain), 2, "red", "paint");
    let shadow = plain.replace("func run()", "func run(true bool)");
    clear(&judge(CONSTANT, "ink.go", "", &shadow));
}

mod again;
mod ban;
mod collapse;
mod coupling;
mod density;
mod flow;
mod forward;
mod glass;
mod meaning;
mod series;
mod swap;
