//! Read the same `OpenAPI` dialect as the contract checks. For recorded
//! replies also distinguish mandatory and optional response headers.
use super::super::{ContractKind, FormatFile, Formats, add, view::View, yaml};
use super::{Contract, Reason, Work};
use std::{collections::BTreeSet, path::Path, sync::Arc};

pub(crate) struct Document {
    pub(crate) spec: Contract,
    pub(crate) required: BTreeSet<(String, String)>,
}

pub(crate) fn document(file_name: &str, text: &str, work: &Work) -> Result<Document, Reason> {
    let file = FormatFile {
        path: &Arc::from(Path::new(file_name)),
        text,
    };
    let tree = yaml::tree(&file, work)?;
    let mut formats = Formats::default();
    add(&tree, work, &mut formats)?;
    let spec = formats.contracts.pop().ok_or(Reason::UnknownForm)?;
    if spec.kind != ContractKind::OpenApi || !formats.gaps.is_empty() || spec.operations.is_empty()
    {
        return Err(Reason::UnknownForm);
    }
    let view = View::new(&tree.nodes);
    // A named component and a primitive would have identical internal spelling.
    for group in view.shared_kinds() {
        if matches!(view.key(group), "schemas" | "definitions" | "$defs")
            && view.children(group).any(|node| {
                matches!(
                    view.key(node),
                    "integer"
                        | "string"
                        | "number"
                        | "boolean"
                        | "null"
                        | "true"
                        | "false"
                        | "any"
                        | "object"
                        | "array"
                )
            })
        {
            return Err(Reason::UnknownForm);
        }
    }
    let paths = view.child(0, "paths").ok_or(Reason::UnknownForm)?;
    let mut required = BTreeSet::new();
    for path in view.children(paths) {
        for method in view.children(path) {
            let Some(responses) = view.child(method, "responses") else {
                continue;
            };
            let name = format!(
                "{} {}",
                view.key(method).to_ascii_uppercase(),
                view.key(path)
            );
            headers(&view, responses, &name, work, &mut required)?;
        }
    }
    Ok(Document { spec, required })
}

fn headers(
    view: &View<'_>,
    responses: usize,
    name: &str,
    work: &Work,
    required: &mut BTreeSet<(String, String)>,
) -> Result<(), Reason> {
    for status in view.children(responses) {
        let target = view.resolve(status).ok_or(Reason::UnknownForm)?;
        let Some(headers) = view.child(target, "headers") else {
            continue;
        };
        work.draw(view.size(headers) as u64)?;
        for header in view.children(headers) {
            let node = view.resolve(header).ok_or(Reason::UnknownForm)?;
            if view.text_of(node, "required") == Some("true") {
                work.draw((name.len() + view.key(status).len() + view.key(header).len()) as u64)?;
                required.insert((
                    name.into(),
                    format!("{} header {}", view.key(status), view.key(header)),
                ));
            }
        }
    }
    Ok(())
}
