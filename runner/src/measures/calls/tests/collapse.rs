//! How many distinct error cases a caller can distinguish.
use crate::engine::answer::{Amount, Bound, Outcome, Reason};
use crate::measures::shape::tests::judged;

const ROW: &str = "error-collapse";
type Files<'a> = &'a [(&'a str, &'a str)];
fn run(files: Files<'_>) -> Outcome {
    judged(ROW, files, Some(&[])).outcome
}
#[derive(Clone, Copy)]
enum Retry {
    Ask,
    Quiet,
}
fn check(out: Outcome, name: &str, inputs: u64, outputs: u64, question: Retry) {
    let Outcome::Found { rows, open, .. } = out else {
        panic!("{out:?}")
    };
    assert!(open.is_empty(), "{open:?}");
    let [(hit, _)] = rows.as_slice() else {
        panic!("{rows:?}")
    };
    assert_eq!(hit.place.name.as_deref(), Some(name));
    assert_eq!(hit.sides.head.bound, Bound::Exact);
    assert_eq!(
        hit.sides.head.amount,
        Amount::Share {
            part: inputs - outputs,
            whole: inputs
        }
    );
    assert!(
        hit.text.contains(&inputs.to_string()) && hit.text.contains(&outputs.to_string()),
        "{hit:?}"
    );
    assert_eq!(
        hit.text.contains('?'),
        matches!(question, Retry::Ask),
        "{hit:?}"
    );
}
fn uncertain(out: &Outcome) {
    assert!(
        matches!(out,Outcome::Unknown{why,..} if why.contains(&Reason::UnclearLink)),
        "{out:?}"
    );
}

const RUST: &str = "enum Fail {Timeout,Denied}\nfn read(ok:bool)->Result<(),Fail>{if ok{Err(Fail::Timeout)}else{Err(Fail::Denied)}}";
#[test]
fn rust_maps_two_errors_to_one_status() {
    let body =
        format!("{RUST}\npub fn fetch(ok:bool)->u16{{match read(ok){{Ok(())=>200,Err(_)=>500}}}}");
    check(run(&[("src/lib.rs", &body)]), "fetch", 2, 1, Retry::Ask);
}
#[test]
fn rust_keeps_error_messages_apart_on_a_shared_status() {
    let body = format!(
        "{RUST}\npub fn fetch(ok:bool)->(u16,&'static str){{match read(ok){{Ok(())=>(200,\"ok\"),Err(Fail::Timeout)=>(500,\"slow\"),Err(Fail::Denied)=>(500,\"refused\")}}}}"
    );
    check(run(&[("lib.rs", &body)]), "fetch", 2, 2, Retry::Quiet);
}
#[test]
fn the_same_input_twice_counts_once() {
    let body = "enum Problem{Timeout,Denied}\nfn load(n:i32)->Result<(),Problem>{match n{0=>Err(Problem::Timeout),1=>Err(Problem::Timeout),_=>Err(Problem::Denied)}}\npub fn get(n:i32)->Result<(),u16>{load(n).map_err(|_|500)}";
    check(run(&[("lib.rs", body)]), "get", 2, 1, Retry::Ask);
}
#[test]
fn an_unmodified_result_can_pass_through_many_functions() {
    let body = format!(
        "{RUST}\nfn middle(ok:bool)->Result<(),Fail>{{read(ok)}}\npub fn fetch(ok:bool)->Result<(),Fail>{{middle(ok)}}"
    );
    check(run(&[("lib.rs", &body)]), "fetch", 2, 2, Retry::Quiet);
}
#[test]
fn a_recursive_group_reaches_a_fixed_set() {
    let body = "enum Problem{Timeout,Denied}\nfn one(n:i32)->Result<(),Problem>{if n<1{Err(Problem::Timeout)}else{two(n-1)}}\nfn two(n:i32)->Result<(),Problem>{if n<1{Err(Problem::Denied)}else{one(n-1)}}\npub fn get(n:i32)->u16{match one(n){Ok(())=>200,Err(_)=>503}}";
    check(run(&[("lib.rs", body)]), "get", 2, 1, Retry::Ask);
}
#[test]
fn named_go_errors_reach_a_single_return() {
    let body = "package api\nimport \"errors\"\nvar ErrTimeout=errors.New(\"t\")\nvar ErrForbidden=errors.New(\"f\")\nfunc load(slow bool)error{if slow{return ErrTimeout};return ErrForbidden}\nfunc Read(slow bool)int{if err:=load(slow); err!=nil{return 500};return 200}";
    check(run(&[("api.go", body)]), "Read", 2, 1, Retry::Ask);
}
#[test]
fn go_may_hand_the_actual_error_back() {
    let body = "package api\nimport \"errors\"\nvar ErrTimeout=errors.New(\"t\")\nvar ErrForbidden=errors.New(\"f\")\nfunc load(slow bool)error{if slow{return ErrTimeout};return ErrForbidden}\nfunc Read(slow bool)error{return load(slow)}";
    check(run(&[("api.go", body)]), "Read", 2, 2, Retry::Quiet);
}
#[test]
fn typescript_catches_two_named_errors() {
    let body = "class Timeout extends Error{}\nclass InvalidInput extends Error{}\nfunction load(n:number){if(n<1)throw new Timeout();throw new InvalidInput();}\nexport function read(n:number){try{return load(n);}catch(e){return 500;}}";
    check(run(&[("api.ts", body)]), "read", 2, 1, Retry::Ask);
}
#[test]
fn typescript_can_choose_different_outward_results() {
    let body = "class Timeout extends Error{}\nclass InvalidInput extends Error{}\nfunction load(n:number){if(n<1)throw new Timeout();throw new InvalidInput();}\nexport function read(n:number){try{return load(n);}catch(e){if(e instanceof Timeout)return 503;return 400;}}";
    check(run(&[("api.ts", body)]), "read", 2, 2, Retry::Quiet);
}
#[test]
fn two_bad_inputs_do_not_imply_a_retry_question() {
    let body = "class MissingField extends Error{}\nclass InvalidField extends Error{}\nfunction load(n:number){if(n<1)throw new MissingField();throw new InvalidField();}\nexport function read(n:number){try{return load(n);}catch(e){return 400;}}";
    check(run(&[("api.ts", body)]), "read", 2, 1, Retry::Quiet);
}
#[test]
fn three_in_and_two_out_gives_an_exact_third() {
    let body = "enum Issue{Timeout,Denied,Missing}\nfn load(n:i32)->Result<(),Issue>{match n{0=>Err(Issue::Timeout),1=>Err(Issue::Denied),_=>Err(Issue::Missing)}}\npub fn fetch(n:i32)->u16{match load(n){Ok(())=>200,Err(Issue::Timeout)=>500,Err(Issue::Denied)=>500,Err(Issue::Missing)=>404}}";
    check(run(&[("lib.rs", body)]), "fetch", 3, 2, Retry::Ask);
}
#[test]
fn a_string_error_does_not_establish_a_finite_domain() {
    uncertain(&run(&[(
        "api.ts",
        "function load(){throw 'bad';}\nexport function read(){try{return load();}catch(e){return 400;}}",
    )]));
}
#[test]
fn an_unknown_source_prevents_a_definite_result() {
    uncertain(&run(&[(
        "api.ts",
        "export function read(service:any){try{return service.load();}catch(e){return 500;}}",
    )]));
}
#[test]
fn ordinary_results_are_not_errors() {
    let out = run(&[("lib.rs", "pub fn max(a:i32,b:i32)->i32{if a>b{a}else{b}}")]);
    assert!(
        matches!(out, Outcome::NotHere | Outcome::Clear { .. }),
        "{out:?}"
    );
}

#[test]
fn matching_an_ordinary_enum_is_not_an_error_handler() {
    let body =
        "enum Color{Red,Blue}\npub fn code(c:Color)->i32{match c{Color::Red=>1,Color::Blue=>2}}";
    assert!(matches!(run(&[("lib.rs", body)]), Outcome::NotHere));
}
#[test]
fn a_box_erases_the_type() {
    uncertain(&run(&[(
        "lib.rs",
        "pub fn read()->Result<(),Box<dyn std::error::Error>>{Err(Box::new(std::fmt::Error))}",
    )]));
}
#[test]
fn go_replies_include_the_second_value() {
    let body = "package api\nimport \"errors\"\nvar ErrTimeout=errors.New(\"t\")\nvar ErrForbidden=errors.New(\"f\")\nfunc load(slow bool)error{if slow{return ErrTimeout};return ErrForbidden}\nfunc Read(slow bool)(int,string){err:=load(slow);switch err{case ErrTimeout:return 500,\"slow\";case ErrForbidden:return 500,\"denied\"};return 200,\"ok\"}";
    check(run(&[("api.go", body)]), "Read", 2, 2, Retry::Quiet);
}
#[test]
fn retryable_errors_may_share_their_own_reply() {
    let body = "enum Issue{Timeout,Busy,Denied}\nfn load(n:i32)->Result<(),Issue>{match n{0=>Err(Issue::Timeout),1=>Err(Issue::Busy),_=>Err(Issue::Denied)}}\npub fn fetch(n:i32)->u16{match load(n){Ok(())=>200,Err(Issue::Timeout)|Err(Issue::Busy)=>503,Err(Issue::Denied)=>403}}";
    check(run(&[("lib.rs", body)]), "fetch", 3, 2, Retry::Quiet);
}
#[test]
fn a_reply_made_in_a_helper_stays_merged() {
    let body = format!(
        "{RUST}\nfn middle(ok:bool)->u16{{match read(ok){{Ok(())=>200,Err(_)=>500}}}}\npub fn get(ok:bool)->u16{{middle(ok)}}"
    );
    check(run(&[("lib.rs", &body)]), "get", 2, 1, Retry::Ask);
}
#[test]
fn changing_an_error_source_reaches_an_unchanged_entry() {
    let head =
        format!("{RUST}\npub fn fetch(ok:bool)->u16{{match read(ok){{Ok(())=>200,Err(_)=>500}}}}");
    let base = head.replace("Err(Fail::Timeout)", "Ok(())");
    check(
        judged(ROW, &[("lib.rs", &head)], Some(&[("lib.rs", &base)])).outcome,
        "fetch",
        2,
        1,
        Retry::Ask,
    );
    assert!(matches!(
        judged(ROW, &[("lib.rs", &head)], Some(&[("lib.rs", &head)])).outcome,
        Outcome::NotHere
    ));
}
#[test]
fn a_catch_with_a_dynamic_result_is_open() {
    let body = "class Timeout extends Error{}\nclass InvalidInput extends Error{}\nfunction load(n:number){if(n<1)throw new Timeout();throw new InvalidInput();}\nexport function read(n:number, interpret:any){try{return load(n);}catch(e){return interpret(e);}}";
    uncertain(&run(&[("api.ts", body)]));
}

#[test]
fn rust_can_return_an_error_value_directly() {
    let body = "enum ParseError{Timeout,Denied}\nfn read(x:bool)->ParseError{if x{return ParseError::Timeout;} ParseError::Denied}\npub fn get(x:bool)->u16{match read(x){ParseError::Timeout=>503,ParseError::Denied=>503}}";
    check(run(&[("lib.rs", body)]), "get", 2, 1, Retry::Ask);
}
#[test]
fn typescript_can_switch_on_an_error_enum() {
    let body = "enum ParseError{Timeout,Denied}\nfunction read(x:boolean):ParseError{if(x)return ParseError.Timeout;return ParseError.Denied;}\nexport function get(x:boolean){const e=read(x);switch(e){case ParseError.Timeout:return {status:500,message:'later'};case ParseError.Denied:return {status:500,message:'refused'};}}";
    check(run(&[("lib.ts", body)]), "get", 2, 2, Retry::Quiet);
}
#[test]
fn go_typed_constants_can_implement_error() {
    let body = "package api\ntype ParseError int\nconst(Timeout ParseError=1;Denied ParseError=2)\nfunc (e ParseError) Error()string{return \"bad\"}\nfunc read(x bool)ParseError{if x{return Timeout};return Denied}\nfunc Get(x bool)int{switch read(x){case Timeout:return 500;case Denied:return 500};panic(\"unknown\")}";
    check(run(&[("api.go", body)]), "Get", 2, 1, Retry::Ask);
}

#[test]
fn replacing_a_reply_by_one_already_present_is_a_change() {
    let head = "enum FetchError{Timeout,Denied}\nfunction read(x:boolean){if(x)return FetchError.Timeout;return FetchError.Denied;}\nexport function get(x:boolean){switch(read(x)){\ncase FetchError.Timeout:\nreturn 500;\ncase FetchError.Denied:\nreturn 500;\n}}";
    let base = head.replacen("return 500;", "return 503;", 1);
    check(
        judged(ROW, &[("api.ts", head)], Some(&[("api.ts", &base)])).outcome,
        "get",
        2,
        1,
        Retry::Ask,
    );
}
#[test]
fn an_existing_merge_is_not_a_new_retry_question() {
    let head =
        format!("{RUST}\npub fn fetch(ok:bool)->u16{{match read(ok){{Ok(())=>201,Err(_)=>500}}}}");
    let base = head.replace("201", "200");
    check(
        judged(ROW, &[("lib.rs", &head)], Some(&[("lib.rs", &base)])).outcome,
        "fetch",
        2,
        1,
        Retry::Quiet,
    );
}

#[test]
fn rust_or_patterns_combine_plain_error_kinds() {
    let body = "enum ReadError{Timeout,Denied}\nfn read(x:bool)->ReadError{if x{return ReadError::Timeout;} ReadError::Denied}\npub fn get(x:bool)->u16{match read(x){ReadError::Timeout | ReadError::Denied=>500}}";
    check(run(&[("lib.rs", body)]), "get", 2, 1, Retry::Ask);
}
#[test]
fn go_switch_groups_plain_error_constants() {
    let body = "package api\ntype ReadError int\nconst(Timeout ReadError=1;Denied ReadError=2;Invalid ReadError=3)\nfunc read(x int)ReadError{if x==0{return Timeout};if x==1{return Denied};return Invalid}\nfunc Get(x int)int{switch read(x){case Timeout,Denied,Invalid:return 500};panic(\"unknown\")}";
    check(run(&[("api.go", body)]), "Get", 3, 1, Retry::Ask);
}
