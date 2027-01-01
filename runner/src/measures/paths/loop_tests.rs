//! An unanswered question about a bound does not imply nontermination.
use crate::engine::answer::{Newness, Outcome};
use crate::measures::Crossing;
use crate::measures::shape::tests::judged;

const ROW: &str = "loop-termination";
const BASE: &str = "def run(x): return x\n";

fn clear(path: &str, text: &str) {
    let result = judged(ROW, &[(path, text)], Some(&[]));
    assert!(
        matches!(result.outcome, Outcome::Clear { .. }),
        "{text}\n{result:?}"
    );
}

#[test]
fn literal_ranges_and_fixed_steps_have_a_visible_limit() {
    for (ext, code) in [
        (
            "py",
            "def run(x):\n    for i in range(10): x+=i\n    return x\n",
        ),
        ("rs", "fn run() { for i in 0..10 { send(i); } }"),
        (
            "go",
            "package a\nfunc run(){ for i:=0; i<10; i++ { send(i) } }",
        ),
        ("ts", "function run(){ for(let i=10;i>0;i--) { send(i); } }"),
        (
            "py",
            "def run(x):\n    while x > 0:\n        if x>2: x-=2\n        else: x-=1\n    return x\n",
        ),
        ("rs", "fn run(mut i:i32){ while i < 10 {i+=1;} }"),
    ] {
        clear(&format!("src/a.{ext}"), code);
    }
}

#[test]
fn ask_about_a_new_loop_only_if_the_update_is_uncertain() {
    for body in [
        "if x>2: x-=1",
        "x+=1",
        "y-=1",
        "x-=0",
        "x-=1\n        x=5",
        "if x==3: continue\n        x-=1",
    ] {
        let text = format!("def run(x):\n    y=4\n    while x>0:\n        {body}\n    return x\n");
        let result = judged(ROW, &[("src/a.py", &text)], Some(&[("src/a.py", BASE)]));
        let Outcome::Found { rows, .. } = result.outcome else {
            panic!("{text} {result:?}")
        };
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].0.place.lines.unwrap().first, 3);
        assert_eq!(rows[0].1, Newness::New);
        assert_eq!(result.crossings, [Crossing::Beyond]);
    }
}

#[test]
fn service_marker_must_be_a_comment_on_its_own() {
    for code in [
        "# harness: server loop\ndef run(x):\n    while x: poll()\n",
        "def run(x):\n    # harness: server loop\n    while x: poll()\n",
    ] {
        clear("src/a.py", code);
    }
    let text = "def run(x):\n    s='# harness: server loop'\n    while x: poll()\n";
    assert_eq!(
        judged(ROW, &[("src/a.py", text)], Some(&[])).crossings,
        [Crossing::Beyond]
    );
}

#[test]
fn a_repeated_unknown_loop_uses_each_old_match_once() {
    let base = "def run(x):\n    while x: poll()\n";
    let text = "def run(x):\n    while x: poll()\n    while x: poll()\n";
    let result = judged(ROW, &[("src/a.py", text)], Some(&[("src/a.py", base)]));
    let Outcome::Found { rows, .. } = result.outcome else {
        panic!("{result:?}")
    };
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].1, Newness::Old);
    assert_eq!(rows[1].1, Newness::New);
    assert_eq!(result.crossings, [Crossing::Within, Crossing::Beyond]);
    assert!(matches!(
        judged(ROW, &[("src/a.py", text)], None).outcome,
        Outcome::Unknown { .. }
    ));
}

fn question(path: &str, text: &str, prior: &str) {
    let result = judged(ROW, &[(path, text)], Some(&[(path, prior)]));
    assert_eq!(result.crossings, [Crossing::Beyond], "{text}\n{result:?}");
}

#[test]
fn jumps_can_bypass_the_only_step() {
    question(
        "src/a.go",
        "package a\nfunc run(i int){ for i>0 { if i>2 {goto skip}; i--; skip: poll() } }",
        "package a\nfunc run(i int){}",
    );
}

#[test]
fn indexing_a_list_can_return_an_arbitrary_iterator() {
    question(
        "src/a.py",
        "def run(x):\n    for i in [x][0]: poll(i)\n",
        BASE,
    );
}

#[test]
fn one_comment_marks_only_one_loop() {
    question(
        "src/a.ts",
        "function run(){\n// harness: server loop\nwhile (a) poll(); while (b) retry();\n}",
        "function run(){}",
    );
}

#[test]
fn post_tested_loops_compare_their_conditions() {
    question(
        "src/a.ts",
        "function run(){do { retry() } while(true);}",
        "function run(){do { poll() } while(ready());}",
    );
}

#[test]
fn ask_only_when_the_collection_limit_is_unclear() {
    for (ext, code) in [
        (
            "go",
            "package a\nfunc run(xs []int){ for _,x := range xs[1:] { show(x) } }",
        ),
        (
            "go",
            "package a\nfunc run(){ for _,x := range []int{1,2,3} { show(x) } }",
        ),
        (
            "ts",
            "function run(o:object){for(const k of Object.getOwnPropertyNames(o)){show(k)}}",
        ),
        ("ts", "function run(o:object){for(const k in o){show(k)}}"),
        (
            "py",
            "def run(a):\n    for key,value in a.items(): use(key,value)\n",
        ),
        (
            "py",
            "def run(a):\n    for line in a.splitlines(): use(line)\n",
        ),
        (
            "py",
            "def run(n):\n    for i in reversed(range(n+1)): use(i)\n",
        ),
        (
            "rs",
            "fn run(xs:&[u32]){for (i,x) in xs.iter().enumerate(){use_it(i,x);}}",
        ),
        ("rs", "fn run(a:&Map){for key in a.keys(){use_it(key);}}"),
    ] {
        clear(&format!("src/a.{ext}"), code);
    }
}

#[test]
fn a_callback_that_leaves_the_counter_alone_does_not_hide_the_step() {
    clear(
        "src/a.tsx",
        "function run(){for(let i=0;i<3;i++){visit(()=>{show();})}}",
    );
    question(
        "src/a.tsx",
        "function run(){for(let i=0;i<3;i++){visit(()=>{i=0;})}}",
        "function run(){}",
    );
}

#[test]
fn a_custom_iterator_and_a_channel_can_keep_supplying_values() {
    question(
        "src/a.go",
        "package a\nfunc run(c chan int){for x:=range c {show(x)}}",
        "package a\nfunc run(c chan int){}",
    );
    question(
        "src/a.rs",
        "fn run(xs:&[u32]){for x in xs.iter().cycle(){show(x);}}",
        "fn run(xs:&[u32]){}",
    );
    question(
        "src/a.py",
        "def run(x):\n    for v in x.stream(): use(v)\n",
        BASE,
    );
    question(
        "src/a.ts",
        "function run(o){for(const k of o.keys().repeat()){show(k)}}",
        "function run(o){}",
    );
}

#[test]
fn an_unknown_operation_after_a_collection_can_supply_unbounded_values() {
    question(
        "src/a.ts",
        "function run(o){for(const k of Object.keys(o).repeat()){show(k)}}",
        "function run(o){}",
    );
    question(
        "src/a.py",
        "def run(x):\n    for i in reversed(range(3)).repeat(f(x)): use(i)\n",
        BASE,
    );
}

#[test]
fn a_collection_mentioned_in_an_expression_does_not_limit_the_loop() {
    question(
        "src/a.ts",
        "function run(){ const o={ready:1}; for(; 'ready' in o;){poll()} }",
        "function run(){}",
    );
    question(
        "src/a.py",
        "from itertools import count\ndef run(d):\n    for i in count() or d.items(): use(i)\n",
        BASE,
    );
}

#[test]
fn rust_receiver_iterators_can_wait_for_a_sender() {
    question(
        "src/a.rs",
        "fn run(rx:std::sync::mpsc::Receiver<u32>){for x in rx.iter(){show(x);}}",
        "fn run(rx:std::sync::mpsc::Receiver<u32>){}",
    );
    question(
        "src/a.rs",
        "fn run(){let (_tx,rx)=std::sync::mpsc::channel::<u32>(); for _ in rx.iter() {}}",
        "fn run(){}",
    );
}

#[test]
fn the_collection_must_still_own_the_name() {
    question(
        "src/a.rs",
        "fn run(){let (_tx,rx)=std::sync::mpsc::channel::<u32>(); {let rx=vec![1];} for _ in rx.iter() {}}",
        "fn run(){}",
    );
    question(
        "src/a.rs",
        "fn run(){let (_tx,c)=std::sync::mpsc::channel::<u32>(); let rx=vec![c].pop().unwrap(); for _ in rx.iter(){}}",
        "fn run(){}",
    );
    clear(
        "src/a.rs",
        "fn run(){let xs=vec![1,2,3]; for x in xs.iter(){show(x);}}",
    );
}

#[test]
fn the_callback_parameter_is_not_the_binding_after_the_callback() {
    question(
        "src/a.rs",
        "fn run(){let (_tx,rx)=std::sync::mpsc::channel::<u32>(); let f=|rx:Vec<u32>| 0; for _ in rx.iter(){}}",
        "fn run(){}",
    );
}
