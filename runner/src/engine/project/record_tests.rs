//! Records of files in the small language of [`small`](super::small).

use std::path::Path;
use std::sync::Arc;

use super::super::answer::{LineRange, Reason};
use super::super::facts::{
    ByteOrigin, FileId, FileLook, FileRecord, FileText, NameFlags, NameUse, PathClass, RowId,
    SideSet, SourceFile, SourceLanguage, Tokens, Tree, ValueForm,
};
use super::super::{NameTable, record};
use super::small;
use crate::fixture::Random;

struct Made {
    record: FileRecord,
    names: NameTable,
}

fn made(text: &str) -> Made {
    let mut names = NameTable::default();
    let record = add(text, &mut names).unwrap();
    Made { record, names }
}

fn add(text: &str, names: &mut NameTable) -> Result<FileRecord, Reason> {
    let (mut tokens, mut tree) = (Tokens::default(), Tree::default());
    let language = SourceLanguage::Rust;
    small::parse(language, text.as_bytes(), &mut tokens, &mut tree)?;
    let file = SourceFile {
        path: Arc::from(Path::new("a.rs")),
        language: Some(language),
        class: PathClass::Product,
        new_class: None,
        hidden: false,
        side: SideSet::HEAD,
        origin: ByteOrigin::Disk,
        size: 1,
        look: FileLook::Unknown,
    };
    let file = FileText {
        id: FileId(0),
        file: &file,
        language,
        text: text.as_bytes(),
        tokens: &tokens,
        tree: &tree,
    };
    record(&file, names, &[])
}

impl Made {
    fn flags(&self, function: Option<u32>, name: &str) -> Option<NameFlags> {
        let name = self.names.find(name)?;
        let function = function.map(RowId::new);
        NameUse::find(&self.record.name_uses, function, name).map(NameUse::flags)
    }

    fn name_of(&self, row: usize) -> &str {
        self.names.name(self.record.functions[row].name)
    }
}

#[test]
fn paths_are_counted_through_branches_loops_and_jumps() {
    let cases = [
        ("", 1),
        ("a(); b();", 1),
        ("if a { }", 2),
        ("if a { b(); } else { c(); }", 2),
        ("if a { } if b { }", 4),
        ("if a { return; } if b { }", 3),
        ("if a { } else if b { } else { }", 3),
        ("if a && b { }", 3),
        ("if a && b { } else { return; } if c { }", 4),
        ("if a || b { }", 3),
        ("let c = a && b;", 2),
        ("return a && b;", 2),
        ("while a { }", 2),
        ("while a { if b { } }", 3),
        ("while a { if b { break; } if c { } }", 4),
        ("while a { if b { continue; } if c { } }", 4),
        ("while a { return; }", 2),
        ("loop { }", 1),
        ("loop { if a { break; } }", 2),
        ("loop { if a { return; } b(); }", 2),
        ("a()?; b()?;", 3),
        ("match a { b { } c { } _ { } }", 3),
        ("match a { b { return; } _ { } } if c { }", 3),
        ("while a { match b { c { break; } _ { } } }", 3),
        ("a(|b| { if b { return; } });", 2),
        ("if a { } a(|b| { if b { } });", 4),
        ("fn g() { if a { } if b { } } if c { }", 2),
    ];
    for (body, paths) in cases {
        let made = made(&format!("fn f() {{ {body} }}"));
        assert_eq!(made.record.functions[0].counts.paths, paths, "{body}");
    }
}

#[test]
fn a_huge_number_of_paths_stops_at_the_limit() {
    let body = "if a { } ".repeat(100);
    let made = made(&format!("fn f() {{ {body} }}"));
    assert_eq!(made.record.functions[0].counts.paths, 1 << 63);
}

#[test]
fn nodes_are_counted_for_the_innermost_function() {
    let made = made(
        "fn f(a, b) {
            if a && b || a { while b { g(1); } } else if b { } else { return; }
            let c = a; c = b;
            fn inner() { if a { } }
            g(|x| { if x { h()?; } });
            match a { 1 { } 2 { } _ { } }
        }",
    );
    let counts = made.record.functions[0].counts;
    assert_eq!((counts.decisions, counts.arms, counts.loops), (3, 2, 1));
    assert_eq!(counts.short_circuits, 2);
    assert_eq!((counts.returns, counts.error_exits), (1, 1));
    assert_eq!((counts.calls, counts.assignments), (3, 2));
    assert_eq!(counts.depth, 2);
    // if 1, `&&` 1, `||` 1, while 2, else if 1, else 1, if in the closure 2, match 1.
    assert_eq!(counts.cognitive, 10);
    let inner = made.record.functions[1].counts;
    assert_eq!((inner.decisions, inner.depth, inner.cognitive), (1, 1, 1));
}

#[test]
fn tokens_and_lines_are_counted_once() {
    let text = "// one\nfn f() {\n\n  a(\"x\ny\"); // two\n  fn g() { b(); }\n  a(1);\n}\n\n";
    let made = made(text);
    let lines = made.record.lines;
    assert_eq!((lines.all, lines.code), (9, 6));
    assert_eq!((lines.comment, lines.blank), (2, 2));
    assert_eq!(made.record.tokens, 26);
    let (outer, inner) = (&made.record.functions[0], &made.record.functions[1]);
    assert_eq!(outer.lines, LineRange { first: 2, last: 8 });
    assert_eq!(inner.lines, LineRange::one(6));
    assert_eq!((outer.counts.tokens, inner.counts.tokens), (16, 10));
    assert_eq!((outer.counts.code_lines, inner.counts.code_lines), (5, 1));
    // f a "x y" a 1
    assert_eq!(
        (outer.counts.operands, outer.counts.distinct_operands),
        (5, 4)
    );
    // fn ( ) { ; }
    assert_eq!(
        (outer.counts.operators, outer.counts.distinct_operators),
        (11, 6)
    );
}

#[test]
fn names_say_how_they_are_used() {
    let made = made(
        "use one::two;
        const top = other;
        fn f(given) {
            let own = given; own.key; own.key(); plain(plain.x);
            let c = Point { field: 1 };
            fn late() { deep; }
        }",
    );
    let f = Some(0);
    let both = NameFlags::PLAIN.with(NameFlags::MADE_HERE);
    assert_eq!(made.flags(f, "given"), Some(both));
    assert_eq!(made.flags(f, "own"), Some(both));
    assert_eq!(made.flags(f, "key"), Some(NameFlags::KEY));
    assert_eq!(made.flags(f, "plain"), Some(NameFlags::PLAIN));
    assert_eq!(made.flags(f, "field"), Some(NameFlags::KEY));
    assert_eq!(made.flags(None, "other"), Some(NameFlags::PLAIN));
    assert_eq!(
        made.flags(f, "deep"),
        None,
        "it belongs to the inner function"
    );
    assert_eq!(made.flags(Some(1), "deep"), Some(NameFlags::PLAIN));
    for declared in ["f", "late", "one", "two"] {
        assert_eq!(made.flags(f, declared), None, "{declared}");
        assert_eq!(made.flags(None, declared), None, "{declared}");
    }
    assert_eq!(made.names.name(made.record.imports[0].path), "one::two");
}

#[test]
fn arguments_have_a_form_and_a_text() {
    let made = made("fn f() { g(1, true, a, a.b.c, h(1), a.b(2), |x| { x; }, a + b, \"t\"); }");
    let call = made
        .record
        .calls
        .iter()
        .max_by_key(|call| call.arguments.len());
    let arguments = call.unwrap().arguments.of(&made.record.arguments);
    let forms: Vec<ValueForm> = arguments.iter().map(|argument| argument.form).collect();
    let expected = [
        ValueForm::Literal,
        ValueForm::Flag,
        ValueForm::Name,
        ValueForm::Path,
        ValueForm::Call,
        ValueForm::Call,
        ValueForm::Closure,
        ValueForm::Other,
        ValueForm::Literal,
    ];
    assert_eq!(forms, expected);
    let texts: Vec<Option<&str>> = arguments
        .iter()
        .map(|argument| argument.value.map(|value| made.names.name(value)))
        .collect();
    assert_eq!(
        texts[..4],
        [Some("1"), Some("true"), Some("a"), Some("a.b.c")]
    );
    assert_eq!(texts[4..], [None, None, None, None, Some("\"t\"")]);
}

#[test]
fn a_body_is_equal_when_only_name_and_layout_differ() {
    let made = made(
        "fn a(x) { b(x, 1); fn i() { } }
        fn c(x) { // moved
            b(x, 1); fn i() { } }
        fn d(x) { b(x, 2); fn i() { } }
        fn e(x) { b(x, 1); fn j() { } }",
    );
    let body = |name: &str| {
        let row = (0..made.record.functions.len()).find(|&row| made.name_of(row) == name);
        made.record.functions[row.unwrap()].body
    };
    assert_eq!(body("a"), body("c"));
    assert_ne!(body("a"), body("d"), "another number");
    assert_ne!(body("a"), body("e"), "another inner name");
}

#[test]
fn copies_share_marks_also_with_new_names() {
    let block = |name: &str| -> String {
        let steps = (0..12).map(|step| format!("{name}({step}, {name}.x); if {name} {{ }} "));
        steps.collect::<Vec<_>>().concat()
    };
    let made = made(&format!(
        "fn f() {{ {} }} fn g(a, b) {{ {} }}",
        block("one"),
        block("two")
    ));
    let marks = &made.record.copy_marks;
    let split = made.record.functions[1].lines;
    assert_eq!(split.first, 1);
    let mut hashes: Vec<u64> = marks.iter().map(|mark| mark.hash).collect();
    let all = hashes.len();
    hashes.sort_unstable();
    hashes.dedup();
    assert!(hashes.len() < all, "{all} marks and none twice");
    assert!(marks.is_sorted_by_key(|mark| mark.token));
}

#[test]
fn a_part_that_was_not_read_is_a_gap_and_marks_its_function() {
    let made = made("fn f() { a();\n \\ b(); }\nfn g() { }\nfn h() { 'x }");
    let marked: Vec<bool> = made
        .record
        .functions
        .iter()
        .map(|function| {
            let flag = super::super::facts::FunctionFlags::UNREAD_PART;
            function.flags.has(flag)
        })
        .collect();
    assert_eq!(marked, [true, false, true]);
    assert_eq!(made.record.gaps[0].lines, Some(LineRange::one(2)));
}

#[test]
fn twice_the_input_costs_at_most_2_2_times_the_steps() {
    // Pair each size with the same starting layout. Independent groups of eight
    // sometimes compared a lucky short search with an unlucky long one.
    let starts = std::array::from_fn::<_, 32, _>(|_| NameTable::default());
    let steps = |times: usize| {
        let rows = (0..times)
            .map(|row| format!("fn f{row}(a) {{ if a {{ g{row}(a.b.c.d, {row}); }} }}\n"));
        let text = rows.collect::<Vec<_>>().concat();
        starts
            .iter()
            .map(|start| {
                let mut names = start.clone();
                add(&text, &mut names).unwrap();
                names.steps()
            })
            .sum::<u64>()
    };
    let (one, two) = (steps(1_000), steps(2_000));
    assert!(two * 10 <= one * 22, "{one} {two}");
}

#[test]
fn deep_and_broken_files_end() {
    let deep = format!(
        "fn f() {{ {}a{} }}",
        "if a { ".repeat(250),
        " }".repeat(250)
    );
    assert_eq!(made(&deep).record.functions[0].counts.depth, 250);
    let chain = format!(
        "fn f() {{ if a {{ }} {} }}",
        "else if b { } ".repeat(20_000)
    );
    let made = made(&chain);
    assert_eq!(made.record.functions[0].counts.paths, 20_002);
    assert_eq!(made.record.functions[0].counts.depth, 1);
}

#[test]
fn random_text_gives_a_record_or_a_reason() {
    let words = [
        "fn ", "f ", "(", ")", "{", "}", "if ", "else ", "while ", "loop ", "a", ".", "?", "&&",
        "||", "|", "\"x\"", "\n", "'", "1", ";", "match ", "return ", "é", "use ", "::", "let ",
        "=", ",",
    ];
    let mut random = Random::new(5);
    for _ in 0..3_000 {
        let length = random.below(60);
        let text: String = (0..length)
            .filter_map(|_| random.pick(&words))
            .copied()
            .collect();
        if let Ok(record) = add(&text, &mut NameTable::default()) {
            let own: u32 = record.functions.iter().map(|row| row.counts.tokens).sum();
            assert!(own <= record.tokens, "{text}");
            assert!(record.name_uses.is_sorted());
            assert!(record.functions.iter().all(|row| row.counts.paths > 0));
        }
    }
}
