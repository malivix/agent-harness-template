//! Reads `OpenAPI` 3 and JSON Schema.

use std::collections::HashSet;
use std::sync::Arc;

use super::super::{Contract, ContractField, ContractKind, ContractOperation, Formats, YamlTree};
use super::schema::{Schemas, WHOLE};
use super::view::View;
use crate::engine::Work;
use crate::engine::answer::{Gap, Reason};

const METHODS: [&str; 9] = [
    "delete", "get", "head", "options", "patch", "post", "put", "query", "trace",
];

/// Adds the contract in `tree` with a gap for each part that is not understood.
pub(super) fn read(
    tree: &YamlTree,
    kind: ContractKind,
    work: &Work,
    into: &mut Formats,
) -> Result<(), Reason> {
    if tree.nodes.iter().skip(1).any(|node| node.parent.is_none()) {
        // More than one document.
        return Err(Reason::UnknownForm);
    }
    let view = View::new(&tree.nodes);
    let mut reader = Reader {
        view: &view,
        schemas: Schemas::new(&view, work),
        operations: Vec::new(),
    };
    for shared in view.shared_kinds() {
        if matches!(view.key(shared), "$defs" | "definitions" | "schemas") {
            for node in view.children(shared) {
                reader.schemas.named(node, view.key(node))?;
            }
        }
    }
    if kind == ContractKind::JsonSchema {
        reader.schemas.named(0, WHOLE)?;
    }
    for (key, before) in [("paths", ""), ("webhooks", "webhook ")] {
        let paths = view.child(0, key).into_iter();
        if let Some(node) = view.child(0, key)
            && view.text(node).is_some()
        {
            reader.schemas.unknown.push(node);
        }
        for path in paths.flat_map(|paths| view.children(paths)) {
            if !view.key(path).starts_with("x-") {
                reader.path(path, before)?;
            }
        }
    }
    let Schemas { types, unknown, .. } = reader.schemas;
    let operations = reader.operations;
    into.gaps.extend(unknown.into_iter().map(|node| Gap {
        path: Arc::clone(&tree.path),
        lines: Some(view.lines(node)),
        reason: Reason::UnknownForm,
    }));
    into.contracts.push(Contract {
        path: Arc::clone(&tree.path),
        kind,
        operations,
        types,
    });
    Ok(())
}

#[derive(Debug)]
struct Reader<'a> {
    view: &'a View<'a>,
    schemas: Schemas<'a>,
    operations: Vec<ContractOperation>,
}

impl Reader<'_> {
    fn path(&mut self, path: usize, before: &str) -> Result<(), Reason> {
        let view = self.view;
        if view.text(path).is_some() {
            self.schemas.unknown.push(path);
        }
        let shared = view.child(path, "parameters");
        for child in view.children(path) {
            let key = view.key(child);
            if METHODS.contains(&key) {
                let name = format!("{before}{} {}", key.to_uppercase(), view.key(path));
                self.operation(child, name, shared)?;
            } else if key == "$ref" {
                self.schemas.unknown.push(path);
            }
        }
        Ok(())
    }

    fn operation(
        &mut self,
        node: usize,
        name: String,
        shared: Option<usize>,
    ) -> Result<(), Reason> {
        let view = self.view;
        let mut operation = ContractOperation {
            name,
            input: Vec::new(),
            outputs: Vec::new(),
            line: view.line(node),
        };
        if view.text(node).is_some()
            || view
                .child(node, "responses")
                .is_none_or(|n| view.text(n).is_some())
        {
            self.schemas.unknown.push(node);
        }
        // Those of the operation come first and win over those of the path.
        let own = view.child(node, "parameters");
        let mut known = HashSet::new();
        for list in [own, shared].into_iter().flatten() {
            // Each operation of a path reads what they share.
            self.schemas.work.draw(view.size(list) as u64)?;
            for parameter in view.children(list) {
                self.parameter(parameter, &mut known, &mut operation)?;
            }
        }
        for child in view.children(node) {
            match view.key(child) {
                "requestBody" => self.body(child, &mut operation)?,
                "responses" => {
                    for answer in view.children(child) {
                        self.answer(answer, &mut operation)?;
                    }
                }
                "callbacks" => self.schemas.unknown.push(child),
                _ => {}
            }
        }
        self.operations.push(operation);
        Ok(())
    }

    /// Reads an input that is not `known` yet.
    fn parameter(
        &mut self,
        node: usize,
        known: &mut HashSet<String>,
        operation: &mut ContractOperation,
    ) -> Result<(), Reason> {
        let view = self.view;
        let Some(target) = self.resolve(node)? else {
            return Ok(());
        };
        let (Some(group), Some(name)) = (view.text_of(target, "in"), view.text_of(target, "name"))
        else {
            self.schemas.unknown.push(node);
            return Ok(());
        };
        let name = format!("{group}.{name}");
        if !known.insert(name.clone()) {
            return Ok(());
        }
        let content = view.child(target, "content");
        let media = content.and_then(|content| view.children(content).next());
        let holder = media.unwrap_or(target);
        let place = format!("{} {name}", operation.name);
        let written = self.type_in(holder, &place)?;
        operation.input.push(ContractField {
            name,
            written: written.unwrap_or_else(|| "any".to_owned()),
            is_needed: view.text_of(target, "required") == Some("true"),
            number: None,
            line: view.line(node),
        });
        Ok(())
    }

    fn body(&mut self, node: usize, operation: &mut ContractOperation) -> Result<(), Reason> {
        let view = self.view;
        let Some(target) = self.resolve(node)? else {
            return Ok(());
        };
        let is_needed = view.text_of(target, "required") == Some("true");
        if view
            .child(target, "content")
            .is_none_or(|n| view.children(n).next().is_none())
        {
            self.schemas.unknown.push(node);
        }
        let content = view.child(target, "content").into_iter();
        for media in content.flat_map(|content| view.children(content)) {
            let name = format!("body {}", view.key(media));
            let written = self.type_in(media, &format!("{} {name}", operation.name))?;
            operation.input.push(ContractField {
                name,
                written: written.unwrap_or_else(|| "any".to_owned()),
                is_needed,
                number: None,
                line: view.line(media),
            });
        }
        Ok(())
    }

    fn answer(&mut self, node: usize, operation: &mut ContractOperation) -> Result<(), Reason> {
        let view = self.view;
        let status = view.key(node);
        if status.starts_with("x-") {
            return Ok(());
        }
        let Some(target) = self.resolve(node)? else {
            operation.outputs.push((status.to_owned(), None));
            return Ok(());
        };
        let before = operation.outputs.len();
        if view.text(target).is_some() || view.children(target).next().is_none() {
            self.schemas.unknown.push(node);
        }
        for (key, word) in [("content", ""), ("headers", "header "), ("links", "link ")] {
            let parts = view.child(target, key).into_iter();
            for part in parts.flat_map(|parts| view.children(parts)) {
                let name = format!("{status} {word}{}", view.key(part));
                let place = format!("{} {name}", operation.name);
                let written = match (key, self.resolve(part)?) {
                    ("links", Some(holder)) if !valid_link(view, holder) => {
                        self.schemas.unknown.push(part);
                        None
                    }
                    ("links", _) | (_, None) => None,
                    (_, Some(holder)) => self.type_in(holder, &place)?,
                };
                operation.outputs.push((name, written));
            }
        }
        // An answer without a body still has its status.
        if view.child(target, "content").is_none() || operation.outputs.len() == before {
            operation.outputs.push((status.to_owned(), None));
        }
        Ok(())
    }

    /// The type below `schema` in `holder`.
    fn type_in(&mut self, holder: usize, place: &str) -> Result<Option<String>, Reason> {
        // It repeats the name of the operation.
        self.schemas.work.draw(place.len() as u64)?;
        let schema = self.view.child(holder, "schema");
        let written = schema.map(|schema| self.schemas.schema(schema, place));
        written.transpose()
    }

    /// Follows a reference, or notes that it leads nowhere.
    fn resolve(&mut self, node: usize) -> Result<Option<usize>, Reason> {
        let target = self.view.resolve(node);
        match target {
            // Many operations can read the same large part.
            Some(target) if target != node => {
                self.schemas.work.draw(self.view.size(target) as u64)?;
            }
            Some(_) => {}
            None => self.schemas.unknown.push(node),
        }
        Ok(target)
    }
}

fn valid_link(view: &View<'_>, node: usize) -> bool {
    let id = view.child(node, "operationId");
    let reference = view.child(node, "operationRef");
    match (id, reference) {
        (Some(child), None) | (None, Some(child)) => view.text(child).is_some_and(|s| {
            let word = s.trim();
            !matches!(
                word.to_ascii_lowercase().as_str(),
                "" | "null" | "true" | "false" | "~"
            ) && word.parse::<f64>().is_err()
        }),
        _ => false,
    }
}
