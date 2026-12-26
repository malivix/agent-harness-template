//! Single forms: which line runs after which one.

use std::collections::BTreeSet;

use super::super::super::answer::Reason;
use super::super::super::facts::{FactSet, SourceLanguage};
use super::super::super::{Work, flow};
use super::super::EdgeKind;
use super::source::functions;

/// The ways from step to step, as `from>to` with the lines of the text. The first line is 1, `in`
/// is the entry and `out` the exit. A way with `!` is one of an error.
fn ways(language: SourceLanguage, text: &str) -> String {
    let function = functions(language, text).swap_remove(0);
    let work = Work::new(1_000_000, None, FactSet::default());
    let graph = flow(&function, &work).unwrap();
    let last = graph.blocks.len() - 1;
    let lines = |block: usize| -> Vec<String> {
        let steps = graph.blocks[block].steps.of(&graph.steps).iter();
        let tokens = steps.map(|step| function.nodes[step.0 as usize].token as usize);
        let starts = tokens.map(|token| function.tokens.start[token] as usize);
        let line = |start: usize| function.text[..start].split(|&own| own == b'\n').count();
        let mut lines: Vec<String> = starts.map(|start| line(start).to_string()).collect();
        lines.dedup();
        match block {
            0 => vec!["in".into()],
            _ if block == last => vec!["out".into()],
            _ => lines,
        }
    };
    let mut found = BTreeSet::new();
    for block in 0..last {
        let own = lines(block);
        found.extend(
            own.windows(2)
                .map(|pair| format!("{}>{}", pair[0], pair[1])),
        );
        let Some(from) = own.last() else { continue };
        let mut seen = BTreeSet::new();
        let mut open = vec![(block, false)];
        while let Some((at, is_error)) = open.pop() {
            for edge in graph.edges.iter().filter(|edge| edge.from as usize == at) {
                let is_error = is_error || edge.kind == EdgeKind::Error;
                if !seen.insert((edge.to, is_error)) {
                    continue;
                }
                match lines(edge.to as usize).first() {
                    Some(to) if to == from && edge.kind != EdgeKind::Back => {}
                    Some(to) if is_error => {
                        found.insert(format!("{from}>{to}!"));
                    }
                    Some(to) => {
                        found.insert(format!("{from}>{to}"));
                    }
                    None => open.push((edge.to as usize, is_error)),
                }
            }
        }
    }
    found.into_iter().collect::<Vec<_>>().join(" ")
}

fn reason(language: SourceLanguage, text: &str) -> Option<Reason> {
    let function = functions(language, text).swap_remove(0);
    flow(&function, &Work::new(1_000_000, None, FactSet::default())).err()
}

#[track_caller]
fn assert_ways(language: SourceLanguage, text: &str, expected: &str) {
    assert_eq!(ways(language, text), expected, "{text}");
}

#[test]
fn a_question_mark_leaves_the_function() {
    let text = "fn f() {\n    a()?;\n    b();\n}\n";
    assert_ways(SourceLanguage::Rust, text, "2>3 2>out! 3>out in>2");
}

#[test]
fn a_question_mark_in_an_async_block_leaves_only_the_block() {
    let text = "fn f() {\n    let a = async {\n        b()?;\n        c();\n    };\n    d();\n}\n";
    assert_ways(SourceLanguage::Rust, text, "2>3 3>4 3>6! 4>6 6>out in>2");
}

#[test]
fn a_block_with_a_label_ends_at_its_break() {
    let text = "fn f() {\n    let a = 'b: {\n        if c {\n            break 'b 1;\n        }\n        2\n    };\n    d();\n}\n";
    assert_ways(SourceLanguage::Rust, text, "2>3 3>4 3>6 4>8 6>8 8>out in>2");
}

#[test]
fn let_else_leaves_when_the_pattern_does_not_fit() {
    let text = "fn f() {\n    let Some(a) = b() else {\n        return;\n    };\n    a();\n}\n";
    assert_ways(SourceLanguage::Rust, text, "2>3 2>5 3>out 5>out in>2");
}

#[test]
fn a_go_select_waits_for_one_arm() {
    let text = "func f() {\n\tselect {\n\tcase a := <-b:\n\t\tc(a)\n\tcase d <- 1:\n\t\te()\n\t}\n\tg()\n}\n";
    let found = ways(SourceLanguage::Go, text);
    assert!(!found.contains("3>8") && !found.contains("5>8"), "{found}");
    assert!(found.contains("4>8") && found.contains("6>8"), "{found}");
}

#[test]
fn a_go_type_switch_can_fit_no_arm() {
    let text = "func f(a any) {\n\tswitch b := a.(type) {\n\tcase int:\n\t\tc(b)\n\t}\n\td()\n}\n";
    let found = ways(SourceLanguage::Go, text);
    assert!(found.contains("4>6"), "{found}");
    assert!(found.contains("3>6") || found.contains("2>6"), "{found}");
}

#[test]
fn except_star_is_an_open_question() {
    let text = "def f():\n    try:\n        a()\n    except* E:\n        b()\n";
    assert_eq!(
        reason(SourceLanguage::Python, text),
        Some(Reason::UnknownForm)
    );
}

#[test]
fn a_try_with_a_label_ends_at_its_break() {
    let text =
        "function f() {\n  a: try {\n    break a;\n  } finally {\n    b();\n  }\n  c();\n}\n";
    let found = ways(SourceLanguage::JavaScript, text);
    assert!(found.contains("3>5") && found.contains("5>7"), "{found}");
}

#[test]
fn an_if_with_a_label_ends_at_its_break() {
    let text = "function f() {\n  a: if (b) {\n    if (c) break a;\n    d();\n  }\n  e();\n}\n";
    assert_ways(
        SourceLanguage::JavaScript,
        text,
        "2>3 2>6 3>4 3>6 4>6 6>out in>2",
    );
}

#[test]
fn commas_between_types_split_no_value() {
    let text = "function f(a) {\n  g(a ? h<A, B>(1) : 2, a && k<A, B>(a || 1));\n  b();\n}\n";
    assert_eq!(reason(SourceLanguage::TypeScript, text), None);
    // Two comparisons.
    let compared = "function f(a, b, c, d) {\n  g(a < b, c > d || a);\n}\n";
    assert_eq!(reason(SourceLanguage::TypeScript, compared), None);
}

#[test]
fn both_parts_of_a_comprehension_can_have_logic() {
    let text = "def f(a):\n    return [b for b in (a or []) if b == 0 or b.c]\n";
    assert_eq!(reason(SourceLanguage::Python, text), None);
}

#[test]
fn a_jump_without_a_target_is_an_open_question() {
    for text in ["func f() {\n\tgoto a\n}\n", "func f() {\n\tbreak\n}\n"] {
        assert_eq!(reason(SourceLanguage::Go, text), Some(Reason::UnknownForm));
    }
}

#[test]
fn too_little_work_is_no_graph() {
    let function = functions(SourceLanguage::Rust, "fn f() { a(); }").swap_remove(0);
    let work = Work::new(3, None, FactSet::default());
    assert_eq!(flow(&function, &work).err(), Some(Reason::WorkLimit));
}
