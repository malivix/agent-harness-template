//! Information sent and received between functions and shared data.
use crate::engine::answer::{BaseValue, Bound, Outcome};
use crate::measures::Crossing;
use crate::measures::shape::tests::judged;
use std::fmt::Write;

const ROW: &str = "henry-kafura";

fn check(path: &str, text: &str, incoming: u32, outgoing: u32, lines: u32) {
    let report = judged(ROW, &[(path, text)], Some(&[]));
    let Outcome::Found { rows, .. } = report.outcome else {
        panic!("{report:?}")
    };
    let own = &rows
        .iter()
        .find(|f| f.0.place.name.as_deref() == Some("run"))
        .unwrap()
        .0;
    assert_eq!(own.sides.head.bound, Bound::Exact);
    let value = f64::from(lines) * f64::from(incoming * outgoing).powi(2);
    assert_eq!(own.sides.head.amount.as_number(), Some(value), "{own:?}");
    assert!(
        own.text.contains(&format!("{incoming} in, {outgoing} out")),
        "{own:?}"
    );
}

#[test]
fn arguments_and_consumed_results_flow_in_opposite_directions() {
    check(
        "lib.rs",
        "fn send(x:i32, y:i32) -> i32 {x+y}\nfn run(n:i32)->i32 {\n    send(n,n)\n}\nfn use_it(){let x=run(4);}",
        2,
        3,
        3,
    );
}

#[test]
fn repeated_calls_use_the_same_channels() {
    check(
        "lib.rs",
        "fn send(x:i32){}\nfn run(n:i32){send(n);send(n);}\nfn use_it(){run(2);run(3);}",
        1,
        1,
        1,
    );
}

#[test]
fn no_outflow_means_zero_even_with_many_callers() {
    let mut source = String::from("def run(n): pass\n");
    for i in 0..100 {
        writeln!(source, "def client{i}(): run({i})").unwrap();
    }
    check("job.py", &source, 100, 0, 1);
}

#[test]
fn calling_a_function_alone_is_not_a_flow() {
    check(
        "core.go",
        "package core\nfunc send() int {return 1}\nfunc run(){send()}\nfunc client(){run()}",
        0,
        0,
        1,
    );
}

#[test]
fn a_result_flows_into_the_argument_of_another_call() {
    check(
        "core.ts",
        "function source(){return 1;}\nfunction use(x:number){}\nfunction run(){ use(source()); }",
        1,
        1,
        1,
    );
}

#[test]
fn one_shared_value_per_direction() {
    check(
        "core.ts",
        "let ready=0;\nlet done=0;\nfunction run(){ done=ready+ready; }",
        1,
        1,
        1,
    );
    check(
        "core.go",
        "package core\nvar counter int\nfunc run(){counter += 1}",
        1,
        1,
        1,
    );
}

#[test]
fn a_local_shadow_is_not_shared() {
    check(
        "core.ts",
        "let ready=0;\nlet done=0;\nfunction run(ready:number){ let done=ready; }",
        0,
        0,
        1,
    );
}

#[test]
fn the_incoming_flows_can_change_without_editing_the_receiver() {
    let before = "fn sink(n:i32){}\nfn run(n:i32){sink(n);}\nfn first(){run(1);}\n";
    let after = format!("{before}fn second(){{run(2);}}\n");
    let report = judged(ROW, &[("lib.rs", &after)], Some(&[("lib.rs", before)]));
    let Outcome::Found { rows, .. } = report.outcome else {
        panic!("{report:?}")
    };
    let sides = &rows
        .iter()
        .find(|f| f.0.place.name.as_deref() == Some("run"))
        .unwrap()
        .0
        .sides;
    assert_eq!(sides.head.amount.as_number(), Some(4.0));
    let [BaseValue::Known { value, .. }] = sides.bases.as_slice() else {
        panic!("{sides:?}")
    };
    assert_eq!(value.amount.as_number(), Some(1.0));
}

#[test]
fn the_rank_uses_all_two_hundred_functions() {
    for (total, expected) in [(199, Crossing::TooFew), (200, Crossing::Beyond)] {
        let mut others = String::from("fn send(n:i32){}\nfn client(){run(1);}\n");
        for i in 3..total {
            writeln!(others, "fn unit{i}() {{}}").unwrap();
        }
        let before = format!("{others}fn run(n:i32){{}}");
        let after = format!("{others}fn run(n:i32){{send(n);}}");
        let report = judged(ROW, &[("core.rs", &after)], Some(&[("core.rs", &before)]));
        let Outcome::Found { ref rows, .. } = report.outcome else {
            panic!("{report:?}")
        };
        let at = rows
            .iter()
            .position(|f| f.0.place.name.as_deref() == Some("run"))
            .unwrap();
        assert_eq!(report.crossings[at], expected, "{report:?}");
    }
}

#[test]
fn a_rust_tail_call_can_return_nothing() {
    check(
        "lib.rs",
        "fn send(x:i32){}\nfn run(n:i32){send(n)}\nfn client(){run(2)}",
        1,
        1,
        1,
    );
}

#[test]
fn global_declarations_are_distinct_from_local_names() {
    check(
        "core.py",
        "ready=1\ndone=0\ndef run():\n    global done\n    done=ready\n",
        1,
        1,
        3,
    );
}

#[test]
fn a_doubtful_call_leaves_both_ends_uncertain() {
    let before = "class C:\n    def send(self,x): pass\n";
    let after = format!("{before}def run(c): c.send(1)\n");
    let report = judged(ROW, &[("core.py", &after)], Some(&[("core.py", before)]));
    let Outcome::Unknown { why, .. } = report.outcome else {
        panic!("{report:?}")
    };
    assert!(why.contains(&crate::engine::answer::Reason::UnclearLink));
}

#[test]
fn a_discarded_return_does_not_transfer_a_result() {
    check(
        "core.ts",
        "function source(){ return 1; }\nfunction run(){ source(); }",
        0,
        0,
        1,
    );
}

#[test]
fn the_same_name_can_be_global_and_local_in_the_same_function() {
    check(
        "core.ts",
        "let ready=2;\nlet done=0;\nfunction run(){ done=ready; { let ready=3; ready=4; } }",
        1,
        1,
        1,
    );
}

#[test]
fn ten_sources_two_shared_inputs_and_ten_destinations() {
    let mut source = String::from("let tax=2; let rate=3;\n");
    for i in 0..10 {
        writeln!(
            source,
            "function client{i}(){{run(1);}} function send{i}(x:number){{}}"
        )
        .unwrap();
    }
    source.push_str("function run(n:number){");
    for i in 0..10 {
        write!(source, "send{i}(n+tax+rate);").unwrap();
    }
    source.push('}');
    check("core.ts", &source, 12, 10, 1);
}

#[test]
fn a_python_global_can_be_one_of_several() {
    check(
        "core.py",
        "first=1\nsecond=2\ndef run():\n    global first, second\n    first=3\n    second=4\n",
        0,
        2,
        4,
    );
}

#[test]
fn a_rust_static_has_one_shared_location_but_a_constant_does_not() {
    check(
        "lib.rs",
        "pub static BASE:i32=1;\nconst EXTRA:i32=2;\nfn send(v:i32){}\nfn run(){send(BASE+EXTRA+BASE);}",
        1,
        1,
        1,
    );
}

#[test]
fn a_singular_code_line() {
    let report = judged(ROW, &[("job.py", "def run(): pass\n")], Some(&[]));
    let Outcome::Found { rows, .. } = report.outcome else {
        panic!("{report:?}")
    };
    assert!(rows[0].0.text.contains("1 code line."), "{rows:?}");
}
