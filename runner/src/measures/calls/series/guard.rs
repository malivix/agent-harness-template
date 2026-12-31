//! An early return can restrict a field to a short list of literals.
use super::{Code, HashSet, TokenKind};

pub(super) struct Guard<'a> {
    root: &'a str,
    field: &'a str,
    use_line: u32,
    count: i64,
}

impl<'a> Guard<'a> {
    pub(super) fn read(code: &Code<'a>, start: u32) -> Option<Self> {
        let mut at = start + 1;
        let paren = code.text(at) == "(";
        at += u32::from(paren);
        let root = code.text(at);
        let field = code.text(at + 2);
        let mut values = HashSet::new();
        loop {
            if !code.is_name(at)
                || code.text(at) != root
                || code.text(at + 1) != "."
                || code.text(at + 2) != field
            {
                return None;
            }
            at += 3;
            if code.text(at) == "."
                && code.text(at + 1) == "as_str"
                && code.text(at + 2) == "("
                && code.text(at + 3) == ")"
            {
                at += 4;
            }
            if !matches!(code.text(at), "!=" | "!==") || code.kind(at + 1) != TokenKind::Text {
                return None;
            }
            values.insert(code.text(at + 1));
            at += 2;
            if !matches!(code.text(at), "&&" | "and") {
                break;
            }
            at += 1;
        }
        if paren {
            if code.text(at) != ")" {
                return None;
            }
            at += 1;
        }
        if !matches!(code.text(at), ":" | "{") || code.text(at + 1) != "return" {
            return None;
        }
        let end = if code.text(at) == "{" {
            code.close(at)
        } else {
            at + 1
        };
        if code.line(start) != code.line(end) {
            return None;
        }
        Some(Self {
            root,
            field,
            use_line: code.line(end) + 1,
            count: i64::try_from(values.len()).ok()?,
        })
    }

    pub(super) fn limit(&self, code: &Code<'_>, at: u32) -> Option<i64> {
        (code.line(at) == self.use_line
            && code.text(at) == self.root
            && code.text(at + 2) == self.field)
            .then_some(self.count)
    }
}
