//! Collect the type arguments as well as a container's own declaration.
use super::super::members::Key;
use super::side::Node;
use crate::engine::answer::Reason;
use crate::engine::facts::{FileRecord, Link, MemberKind, NameId, RowRef};
use crate::engine::{Project, Work, Written};
use std::collections::BTreeMap;

pub(super) struct Source<'a> {
    pub project: &'a Project,
    pub file: &'a FileRecord,
    pub writer: &'a Written<'a>,
    pub items: &'a BTreeMap<RowRef, Key>,
    pub work: &'a Work,
}

impl Source<'_> {
    fn target(&self, word: &str) -> Result<Option<Key>, Reason> {
        let mut path = Vec::new();
        for part in word.split(['.', ':']).filter(|s| !s.is_empty()) {
            let Some(name) = self.project.find(part) else {
                return if builtin(word) || word.bytes().all(|b| b.is_ascii_digit()) {
                    Ok(None)
                } else {
                    Err(Reason::UnclearLink)
                };
            };
            path.push(name);
        }
        let target = self.writer.resolve(self.file, &path)?;
        match target {
            Link::Certain(at) => self
                .items
                .get(&at)
                .copied()
                .map(Some)
                .ok_or(Reason::UnclearLink),
            Link::Outside(_) => Ok(None),
            Link::Missing if builtin(word) => Ok(None),
            Link::Missing | Link::Local | Link::Doubtful { .. } => Err(Reason::UnclearLink),
        }
    }

    pub(super) fn add(
        &self,
        id: Key,
        node: &mut Node,
        text: NameId,
        kind: Option<MemberKind>,
    ) -> Result<(), Reason> {
        let written = self.project.name(text);
        self.work.draw(1 + written.len() as u64)?;
        let mut linked = false;
        let mut unclear = false;
        // The readers separate punctuation from words with spaces.
        let joined = written.replace(" . ", ".").replace(" :: ", "::");
        let boundary = |c: char| !c.is_alphanumeric() && !matches!(c, '_' | '$' | '.' | ':');
        for word in joined.split(boundary).filter(|s| !s.is_empty()) {
            match self.target(word) {
                Ok(Some(other)) if other != id => {
                    node.outgoing.insert(other);
                    node.typed.insert(other);
                    linked = true;
                }
                Ok(_) => {}
                Err(Reason::UnclearLink) => unclear = true,
                Err(reason) => return Err(reason),
            }
        }
        if kind == Some(MemberKind::Field) {
            node.fields += u64::from(linked);
            if unclear {
                node.fields_gap = Some(Reason::UnclearLink);
            }
        } else if unclear {
            node.signature_gap = Some(Reason::UnclearLink);
        }
        Ok(())
    }
}

const WORDS: &[&str] = &[
    "int",
    "str",
    "float",
    "bool",
    "bytes",
    "complex",
    "None",
    "NoneType",
    "object",
    "dict",
    "tuple",
    "set",
    "list",
    "type",
    "Self",
    "this",
    "string",
    "number",
    "boolean",
    "bigint",
    "void",
    "null",
    "any",
    "never",
    "unknown",
    "undefined",
    "readonly",
    "symbol",
    "char",
    "u8",
    "i8",
    "u16",
    "i16",
    "u32",
    "i32",
    "u64",
    "i64",
    "u128",
    "i128",
    "usize",
    "isize",
    "f32",
    "f64",
    "mut",
    "dyn",
    "impl",
    "const",
    "fn",
    "byte",
    "rune",
    "int8",
    "uint8",
    "int16",
    "uint16",
    "int32",
    "uint32",
    "int64",
    "uint64",
    "uint",
    "float32",
    "float64",
    "error",
    "map",
    "chan",
    "func",
    "String",
    "Option",
    "Result",
    "Vec",
    "Box",
    "Array",
    "Promise",
    "Map",
    "Set",
    "List",
    "Dict",
    "Optional",
    "Union",
    "Any",
    "Tuple",
    "Type",
    "Record",
    "Partial",
    "Readonly",
    "ReadonlyArray",
];

/// A project declaration with the same spelling takes precedence.
fn builtin(word: &str) -> bool {
    WORDS.contains(&word)
}
