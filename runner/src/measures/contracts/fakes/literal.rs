//! Read data only. Expressions and interpolations have no known value.
use crate::engine::{
    Work,
    answer::Reason,
    facts::{SourceLanguage, Tokens},
};
use serde_json::{Map, Value};
use std::ops::Range;

pub(super) struct Source<'a> {
    pub(super) language: SourceLanguage,
    pub(super) tokens: &'a Tokens,
    pub(super) text: &'a [u8],
    pub(super) work: &'a Work,
}

pub(super) type Span = Range<u32>;

impl<'a> Source<'a> {
    pub(super) fn word(&self, at: u32) -> &'a str {
        std::str::from_utf8(self.tokens.text(at, self.text)).unwrap_or_default()
    }

    pub(super) fn close(&self, at: u32) -> Option<u32> {
        self.tokens
            .mate
            .get(at as usize)
            .copied()
            .filter(|&n| n > at && n != Tokens::NONE)
    }

    pub(super) fn args(&self, open: u32) -> Option<Vec<Span>> {
        let end = self.close(open)?;
        let mut start = open + 1;
        let mut i = start;
        let mut args = Vec::new();
        while i < end {
            if self.word(i) == "," {
                args.push(start..i);
                start = i + 1;
            }
            i = self.close(i).unwrap_or(i) + 1;
        }
        if start < end {
            args.push(start..end);
        }
        Some(args)
    }

    pub(super) fn string(&self, range: &Span) -> Option<String> {
        if range.end != range.start + 1 {
            return None;
        }
        let token = self.word(range.start);
        let q = token.chars().next()?;
        if !matches!(q, '\'' | '"' | '`') {
            return None;
        }
        let s = token.strip_prefix(q)?.strip_suffix(q)?;
        if s.contains('\\') && q != '`' {
            return serde_json::from_str::<String>(token).ok();
        }
        (!s.contains("${")).then(|| s.to_owned())
    }

    pub(super) fn object(&self, span: &Span, key: &str) -> Option<Span> {
        if self.word(span.start) != "{" || self.close(span.start)? + 1 != span.end {
            return None;
        }
        let args = self.args(span.start)?;
        let [r] = args.as_slice() else { return None };
        let k = self.key(r.start)?;
        (k == key && self.word(r.start + 1) == ":").then_some(r.start + 2..r.end)
    }

    fn key(&self, at: u32) -> Option<String> {
        let name = self.word(at);
        self.string(&(at..at + 1)).or_else(|| {
            (matches!(
                self.language,
                SourceLanguage::TypeScript | SourceLanguage::Script
            ) && !name.is_empty()
                && name.chars().all(|c| c.is_alphanumeric() || c == '_'))
            .then(|| name.into())
        })
    }

    fn go_type(&self, at: u32) -> u32 {
        if self.word(at) == "interface" && self.word(at + 1) == "{" && self.word(at + 2) == "}" {
            at + 3
        } else if matches!(self.word(at), "string" | "int" | "any" | "bool" | "float64") {
            at + 1
        } else {
            at
        }
    }
    pub(super) fn value(&self, span: Span, depth: u8) -> Result<Value, Reason> {
        self.work
            .draw(u64::from(span.end.saturating_sub(span.start)))?;
        if depth > 40 || span.is_empty() {
            return Err(Reason::UnknownForm);
        }
        if let Some(s) = self.string(&span) {
            return Ok(Value::String(s));
        }
        let mut at = span.start;
        if span.end == at + 1 {
            let word = self.word(at);
            return match (self.language, word) {
                (SourceLanguage::Python, "True" | "False") => Ok(Value::Bool(word == "True")),
                (SourceLanguage::Python, "None")
                | (SourceLanguage::Go, "nil")
                | (SourceLanguage::TypeScript | SourceLanguage::Script, "null") => Ok(Value::Null),
                (
                    SourceLanguage::Go | SourceLanguage::TypeScript | SourceLanguage::Script,
                    "true" | "false",
                ) => Ok(Value::Bool(word == "true")),
                (_, n) if n.as_bytes().first().is_some_and(u8::is_ascii_digit) => {
                    serde_json::from_str(n).map_err(|_parse| Reason::UnknownForm)
                }
                _ => Err(Reason::UnknownForm),
            };
        }
        if self.word(at) == "-" && span.end == at + 2 {
            return serde_json::from_str(&format!("-{}", self.word(at + 1)))
                .map_err(|_parse| Reason::UnknownForm);
        }
        let mut array = self.word(at) == "[";
        if self.language == SourceLanguage::Go
            && array
            && self.word(at + 1) == "]"
            && span.end > at + 2
        {
            at = self.go_type(at + 2);
        }
        if self.word(at) == "map"
            && self.word(at + 1) == "["
            && self.word(at + 2) == "string"
            && self.word(at + 3) == "]"
        {
            at = self.go_type(at + 4);
        }
        if !matches!(self.word(at), "[" | "{") || self.close(at) != Some(span.end - 1) {
            return Err(Reason::UnknownForm);
        }
        let parts = self.args(at).ok_or(Reason::UnknownForm)?;
        array |= self.word(at) == "[";
        if array {
            return parts
                .into_iter()
                .map(|r| self.value(r, depth + 1))
                .collect::<Result<Vec<_>, _>>()
                .map(Value::Array);
        }
        let mut fields = Map::new();
        for r in parts {
            if r.start + 2 >= r.end || self.word(r.start + 1) != ":" {
                return Err(Reason::UnknownForm);
            }
            let k = self.key(r.start).ok_or(Reason::UnknownForm)?;
            let child = self.value(r.start + 2..r.end, depth + 1)?;
            if fields.insert(k, child).is_some() {
                return Err(Reason::UnknownForm);
            }
        }
        Ok(Value::Object(fields))
    }
}
