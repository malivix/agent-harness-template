//! The `Schemas` type.

use std::collections::{HashMap, HashSet};

use super::super::{ContractField, ContractType};
use super::view::View;
use crate::engine::answer::Reason;
use crate::engine::{Limits, Work};

/// The name of the type that is the whole file.
pub(super) const WHOLE: &str = "#";

/// Turns schemas into types.
#[derive(Debug)]
pub(super) struct Schemas<'a> {
    pub(super) view: &'a View<'a>,
    pub(super) types: Vec<ContractType>,
    /// Nodes that were not understood.
    pub(super) unknown: Vec<usize>,
    /// The type of each schema that was read. Many operations share an answer.
    known: HashMap<usize, String>,
    pub(super) work: &'a Work,
    depth: u32,
}

/// What a schema says.
#[derive(Debug, Default)]
struct Parts<'a> {
    fields: Vec<ContractField>,
    /// The words of `type`.
    words: Vec<&'a str>,
    items: Option<String>,
    limits: Vec<String>,
    /// It has fields, values or parts, so it needs a row of its own.
    is_own: bool,
}

impl<'a> Schemas<'a> {
    pub(super) fn new(view: &'a View<'a>, work: &'a Work) -> Self {
        Self {
            view,
            types: Vec::new(),
            unknown: Vec::new(),
            known: HashMap::new(),
            work,
            depth: 0,
        }
    }

    /// Reads a schema that has a name.
    pub(super) fn named(&mut self, node: usize, name: &str) -> Result<(), Reason> {
        let before = self.types.len();
        let written = self.schema(node, name)?;
        let is_there = self.types.len() > before && written == name;
        if !is_there {
            let line = self.view.line(node);
            self.types.push(ContractType {
                requires_object: false,
                name: name.to_owned(),
                fields: vec![nameless(written, line)],
                line,
            });
        }
        Ok(())
    }

    /// Gives the type of a schema as written. `place` is its name when it needs one.
    pub(super) fn schema(&mut self, node: usize, place: &str) -> Result<String, Reason> {
        if let Some(written) = self.known.get(&node) {
            self.work.draw(1 + written.len() as u64)?;
            return Ok(written.clone());
        }
        // Places grow with the depth.
        self.work.draw(1 + place.len() as u64)?;
        self.depth += 1;
        if self.depth > Limits::DEPTH {
            return Err(Reason::TooDeep);
        }
        let written = match (self.view.text(node), self.view.text_of(node, "$ref")) {
            // `true` allows all, and `false` nothing.
            (Some(text), _) => text.to_owned(),
            (None, Some(reference)) => self.reference(node, reference),
            (None, None) => self.parts(node, place)?,
        };
        self.depth -= 1;
        self.known.insert(node, written.clone());
        Ok(written)
    }

    fn reference(&mut self, node: usize, reference: &str) -> String {
        // Limits beside a reference count only in some versions.
        let mut others = self.view.children(node);
        if others.any(|child| self.view.key(child) != "$ref" && !self.is_note(child)) {
            self.unknown.push(node);
        }
        if !reference.starts_with('#') || reference == WHOLE {
            return reference.to_owned();
        }
        let named = View::named(reference).filter(|(kind, name)| self.view.has(kind, name));
        if let Some((_, name)) = named {
            return name;
        }
        self.unknown.push(node);
        reference.to_owned()
    }

    fn parts(&mut self, node: usize, place: &str) -> Result<String, Reason> {
        let view = self.view;
        let mut parts = Parts::default();
        for child in view.children(node) {
            self.part(child, place, &mut parts)?;
        }
        if let Some(needed) = view.child(node, "required") {
            let names: HashSet<&str> = view
                .children(needed)
                .filter_map(|item| view.text(item))
                .collect();
            for field in &mut parts.fields {
                field.is_needed = names.contains(field.name.as_str());
            }
            // A name without a field of its own is still asked for.
            let fields: HashSet<&str> = parts.fields.iter().map(|field| &*field.name).collect();
            let mut others: Vec<&str> = names.difference(&fields).copied().collect();
            others.sort_unstable();
            let others = others.iter().map(|name| format!("required={name}"));
            parts.limits.extend(others);
        }
        parts.limits.sort_unstable();
        let is_own = parts.is_own;
        let mut fields = std::mem::take(&mut parts.fields);
        let written = parts.written();
        if !is_own {
            return Ok(written);
        }
        let line = view.line(node);
        let written_is_object = written == "object";
        if !matches!(written.as_str(), "any" | "object") {
            fields.push(nameless(written, line));
        }
        self.types.push(ContractType {
            requires_object: written_is_object,
            name: place.to_owned(),
            fields,
            line,
        });
        Ok(place.to_owned())
    }

    fn part(&mut self, child: usize, place: &str, parts: &mut Parts<'a>) -> Result<(), Reason> {
        let view = self.view;
        let key = view.key(child);
        match (key, view.text(child)) {
            _ if self.is_note(child) => {}
            ("type", Some(word)) => parts.words.push(word),
            ("type", None) => {
                let words = view.children(child).filter_map(|word| view.text(word));
                parts.words.extend(words);
            }
            ("required", _) => {}
            ("properties", None) => {
                parts.is_own = true;
                for field in view.children(child) {
                    let name = view.key(field);
                    let written = self.schema(field, &format!("{place}.{name}"))?;
                    parts.fields.push(self.field(name, written, field));
                }
            }
            ("items", _) => parts.items = Some(self.schema(child, &format!("{place}[]"))?),
            ("additionalProperties", None) => {
                parts.is_own = true;
                let written = self.schema(child, &format!("{place}.*"))?;
                parts.fields.push(self.field("*", written, child));
            }
            ("allOf" | "anyOf" | "oneOf", None) => {
                parts.is_own = true;
                // In brackets, because a field can have the name `allOf` too.
                let name = format!("({key})");
                for (index, part) in view.children(child).enumerate() {
                    let written = self.schema(part, &format!("{place}.{key}.{index}"))?;
                    parts.fields.push(self.field(&name, written, part));
                }
            }
            ("enum", None) => {
                parts.is_own = true;
                for value in view.children(child) {
                    match view.text(value) {
                        Some(text) => parts.fields.push(self.field(text, String::new(), value)),
                        None => self.unknown.push(value),
                    }
                }
            }
            (_, Some(text)) => parts.limits.push(format!("{key}={text}")),
            (_, None) => self.unknown.push(child),
        }
        Ok(())
    }

    fn field(&self, name: &str, written: String, node: usize) -> ContractField {
        ContractField {
            name: name.to_owned(),
            line: self.view.line(node),
            ..nameless(written, 0)
        }
    }

    /// True for what changes nothing for a caller, or is read elsewhere.
    fn is_note(&self, node: usize) -> bool {
        let key = self.view.key(node);
        key.starts_with("x-")
            || matches!(
                key,
                "$comment"
                    | "$defs"
                    | "$id"
                    | "$schema"
                    | "default"
                    | "definitions"
                    | "deprecated"
                    | "description"
                    | "discriminator"
                    | "example"
                    | "examples"
                    | "externalDocs"
                    | "title"
                    | "xml"
            )
    }
}

impl Parts<'_> {
    /// The type with its limits: `[Order]|null maxItems=10`.
    fn written(&self) -> String {
        let list = self.items.as_deref().unwrap_or("any");
        let list = format!("[{list}]");
        let mut words: Vec<&str> = self.words.clone();
        for word in &mut words {
            if *word == "array" {
                *word = &list;
            }
        }
        if words.is_empty() {
            words.push(if self.items.is_some() { &list } else { "any" });
        }
        let mut written = words.join("|");
        for limit in &self.limits {
            written.push(' ');
            written.push_str(limit);
        }
        written
    }
}

fn nameless(written: String, line: u32) -> ContractField {
    ContractField {
        name: String::new(),
        written,
        is_needed: false,
        number: None,
        line,
    }
}
