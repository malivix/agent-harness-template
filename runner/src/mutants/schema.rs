//! Writes all mutants of a file into its text, each behind the switch.
//!
//! The code as it is stays, so with every mutant off the file does what it did. No line moves, but
//! below an emptied function of Python: there the switch needs a line of its own.

use std::ops::Range;

use super::place::{Edit, Shape};
use crate::engine::facts::SourceLanguage;

/// The text of a file with its mutants.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Written {
    pub(super) text: String,
    /// The bytes of the new text that each mutant wrote, also those around the code as it is.
    spans: Vec<(Range<usize>, u32)>,
    /// Mutants that cannot stand beside another one.
    pub(super) refused: Vec<u32>,
}

impl Written {
    /// The mutant that wrote the text at `byte`: the innermost one.
    pub(super) fn mutant_at(&self, byte: usize) -> Option<u32> {
        let around = self.spans.iter().filter(|(span, _)| span.contains(&byte));
        let nearest = around.min_by_key(|(span, _)| span.len());
        nearest.map(|(_, id)| *id)
    }
}

/// `text` with the `mutants`.
pub(super) fn write(language: SourceLanguage, text: &str, mutants: &[(u32, &Edit)]) -> Written {
    let mut order: Vec<&(u32, &Edit)> = mutants.iter().collect();
    // One that only adds text comes first, so that it stands in no other one.
    order.sort_by_key(|(id, own)| {
        let whole = &own.whole;
        (whole.start, !whole.is_empty(), usize::MAX - whole.end, *id)
    });
    let mut out = Written::default();
    // What is open: its end, its number, the text behind it and where its own text began.
    let mut open: Vec<(usize, u32, String, usize)> = Vec::new();
    let mut at = 0;
    for (id, own) in order {
        while let Some(last) = open.pop_if(|last| {
            last.0 <= own.whole.start && !(last.0 == own.whole.start && own.whole.is_empty())
        }) {
            close(&mut out, text, &mut at, last);
        }
        let crosses = open.last().is_some_and(|last| last.0 < own.whole.end);
        let is_inside = text.is_char_boundary(own.whole.start) && own.whole.end <= text.len();
        if crosses || !is_inside {
            out.refused.push(*id);
            continue;
        }
        out.text.push_str(&text[at..own.whole.start]);
        at = own.whole.start;
        let begin = out.text.len();
        let (before, behind) = around(language, *id, own, text);
        out.text.push_str(&before);
        if own.whole.is_empty() {
            out.text.push_str(&behind);
            out.spans.push((begin..out.text.len(), *id));
        } else {
            open.push((own.whole.end, *id, behind, begin));
        }
    }
    while let Some(last) = open.pop() {
        close(&mut out, text, &mut at, last);
    }
    out.text.push_str(&text[at..]);
    out
}

fn close(
    out: &mut Written,
    text: &str,
    at: &mut usize,
    (end, id, behind, begin): (usize, u32, String, usize),
) {
    out.text.push_str(&text[*at..end]);
    *at = end;
    out.text.push_str(&behind);
    out.spans.push((begin..out.text.len(), id));
}

/// `text` with the mutant alone and without the switch.
pub(super) fn apply(language: SourceLanguage, text: &str, own: &Edit) -> String {
    let is_python = language == SourceLanguage::Python;
    let code = &text[own.whole.clone()];
    let new = match &own.shape {
        Shape::Return(value) if value.starts_with("var ") => format!("{value}; "),
        Shape::Return(value) if is_python => format!("return {value}\n{}", margin(own, text)),
        Shape::Return(value) => format!("return {value}; "),
        Shape::Instead(other) => format!("({other})"),
        Shape::Turned if is_python => format!("(not ({code}))"),
        Shape::Turned => format!("!({code})"),
        Shape::LeftOut if is_python => "None".to_owned(),
        Shape::LeftOut => "{}".to_owned(),
    };
    replaced(text, own, &new)
}

/// `text` with the end of the program at the place of the mutant.
pub(super) fn apply_end(language: SourceLanguage, text: &str, own: &Edit) -> String {
    let is_value = matches!(own.shape, Shape::Instead(_) | Shape::Turned);
    let new = match (language, is_value) {
        (SourceLanguage::Python, true) => "(1 / 0)".to_owned(),
        (SourceLanguage::Python, false) if own.whole.is_empty() => {
            format!("raise SystemExit\n{}", margin(own, text))
        }
        (SourceLanguage::Python, false) => "exit(77)".to_owned(),
        (SourceLanguage::Go, true) => "func() bool { panic(77) }()".to_owned(),
        (SourceLanguage::Go, false) => "panic(77); ".to_owned(),
        (_, true) => "std::process::abort()".to_owned(),
        (_, false) => "{ std::process::abort(); } ".to_owned(),
    };
    replaced(text, own, &new)
}

fn replaced(text: &str, own: &Edit, new: &str) -> String {
    format!(
        "{}{new}{}",
        &text[..own.whole.start],
        &text[own.whole.end..]
    )
}

/// The space before the first statement of a function in Python.
fn margin<'a>(own: &Edit, text: &'a str) -> &'a str {
    let start = text[..own.whole.start].rfind('\n').map_or(0, |at| at + 1);
    &text[start..own.whole.start]
}

/// The text before and behind the code that a mutant is about.
fn around(language: SourceLanguage, id: u32, own: &Edit, text: &str) -> (String, String) {
    let pair = |before: String, behind: &str| (before, behind.to_owned());
    let is_go = language == SourceLanguage::Go;
    if language == SourceLanguage::Python {
        return match &own.shape {
            Shape::Return(value) => {
                let margin = margin(own, text);
                pair(
                    format!("if _zz_mutants.on({id}): return {value}\n{margin}"),
                    "",
                )
            }
            Shape::Instead(other) if can_know_both(other) => {
                pair(format!("_zz_mutants.pick({id}, ({other}), ("), "))")
            }
            Shape::Instead(other) => {
                pair(format!("(({other}) if _zz_mutants.on({id}) else ("), "))")
            }
            Shape::Turned => pair(format!("(_zz_mutants.on({id}) != bool("), "))"),
            Shape::LeftOut => pair(format!("_zz_mutants.on({id}) or ("), ")"),
        };
    }
    let on = if is_go {
        format!("zzMutantOn({id})")
    } else {
        format!("crate::zz_mutants::on({id})")
    };
    match &own.shape {
        Shape::Return(value) if is_go && value.starts_with("var ") => {
            pair(format!("if {on} {{ {value} }}; "), "")
        }
        Shape::Return(value) => pair(format!("if {on} {{ return {value} }}; "), ""),
        Shape::Instead(other) if is_go => pair(
            format!("func() bool {{ if {on} {{ return {other} }}; return "),
            " }()",
        ),
        Shape::Instead(other) => pair(format!("(if {on} {{ {other} }} else {{ "), " })"),
        Shape::Turned => pair(format!("{on} != ("), ")"),
        Shape::LeftOut => pair(format!("if !{on} {{ "), " }"),
    }
}

/// True for a comparison without a call: its two operands stand on both sides, so nothing more happens
/// when both values are asked for.
fn can_know_both(other: &str) -> bool {
    !["(", " and ", " or ", ":="]
        .iter()
        .any(|word| other.contains(word))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mutants::places;

    /// The text with the first mutant of each place, numbered from 1.
    fn written(language: SourceLanguage, text: &str) -> Written {
        let found = places::find(language, text.as_bytes(), &|_| true).unwrap();
        let edits: Vec<Edit> = found.into_iter().filter_map(|own| own.edit.ok()).collect();
        let numbered: Vec<(u32, &Edit)> = (1..).zip(&edits).collect();
        write(language, text, &numbered)
    }

    #[test]
    fn rust_keeps_its_lines_and_nests() {
        let text = "fn a(x: u8) {\n    if b(\n        x < 3,\n    ) {\n        c(x);\n    }\n}\n";
        let own = written(SourceLanguage::Rust, text);
        let on = "crate::zz_mutants::on";
        assert_eq!(
            own.text,
            format!(
                "fn a(x: u8) {{\n    if {on}(1) {{ return  }}; if b(\n        \
                 (if {on}(2) {{ x <= 3 }} else {{ x < 3 }}),\n    ) {{\n        \
                 if !{on}(3) {{ c(x); }}\n    }}\n}}\n"
            )
        );
        assert_eq!(own.refused, [0; 0]);
        let at = own.text.find("x <= 3").unwrap();
        assert_eq!(own.mutant_at(at), Some(2));
        assert_eq!(own.mutant_at(3), None);
    }

    #[test]
    fn a_condition_holds_the_mutants_inside_of_it() {
        let text = "fn a(x: X) {\n    if x\n        .b(x.c && x.d)\n    {\n    }\n}\n";
        let own = written(SourceLanguage::Rust, text);
        assert!(own.text.contains("on(2) != (x\n"), "{}", own.text);
        let nested = "(if crate::zz_mutants::on(3) { (x.c) || (x.d) } else { x.c && x.d })";
        assert!(own.text.contains(nested), "{}", own.text);
    }

    #[test]
    fn python_and_go_have_their_own_forms() {
        let text = "def a(x):\n    \"\"\"Text.\"\"\"\n    if x:\n        b(x)\n    return x < 3\n";
        let own = written(SourceLanguage::Python, text);
        assert_eq!(
            own.text,
            "def a(x):\n    \"\"\"Text.\"\"\"\n    if _zz_mutants.on(1): return None\n    \
             if (_zz_mutants.on(2) != bool(x)):\n        _zz_mutants.on(3) or (b(x))\n    \
             return _zz_mutants.pick(4, (x <= 3), (x < 3))\n"
        );
        let go = "package a\n\nfunc a(x int) bool {\n\tb(x)\n\treturn x < 3\n}\n";
        let own_go = written(SourceLanguage::Go, go);
        assert_eq!(
            own_go.text,
            "package a\n\nfunc a(x int) bool {\n\tif zzMutantOn(1) { return true }; \
             if zzMutantOn(2) { return false }; if !zzMutantOn(3) { b(x) }\n\t\
             return func() bool { if zzMutantOn(4) { return x <= 3 }; return x < 3 }()\n}\n"
        );
    }

    #[test]
    fn two_that_cross_do_not_both_stand() {
        let edit = |whole| Edit {
            whole,
            shape: Shape::LeftOut,
        };
        let (one, two) = (edit(0..5), edit(3..8));
        let own = write(SourceLanguage::Rust, "abcdefghij", &[(1, &one), (2, &two)]);
        assert_eq!(own.refused, [2]);
        assert!(own.text.ends_with("abcde }fghij"), "{}", own.text);
    }
}
