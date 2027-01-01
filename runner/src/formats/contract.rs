//! Reads contracts of services: `OpenAPI` 3, JSON Schema, Protocol Buffers and `GraphQL`.
//!
//! How the rows say what the types do not have a place for:
//!
//! - A type inside of another one gets a row of its own. Its name is its place, such as
//!   `Order.items`, and whoever uses it names it.
//! - A type that is no object has one field without a name, with what it is. An object has such a
//!   field only for limits on the object itself.
//! - Limits of `OpenAPI` and JSON Schema stand behind the type, sorted: `string maxLength=50`.
//! - The parts of `allOf`, `anyOf` and `oneOf` are fields with the name `(allOf)` and so on. `*` is the type of all
//!   other names.
//! - An input has its place before its name: `query.page`, `body application/json`. An output has
//!   the status, then the kind of media, `header` or `link`.
//!
//! Left out on purpose, because no row asks for it: texts for people, examples, defaults,
//! servers, security, `discriminator` and options. A part that is not
//! understood is a gap at its lines, and the rest still counts.

mod graphql;
mod idl;
mod open_api;
mod proto;
pub(crate) use graphql::graphql_roles;
pub(crate) use proto::{proto3, reservations};
pub(crate) mod response;
mod schema;
mod view;

use std::sync::Arc;

use super::{Contract, ContractKind, FormatFile, Formats, YamlTree, yaml};
use crate::engine::Work;
use crate::engine::answer::Reason;

/// Adds the rows of `file` to `Formats::contracts`, or nothing with the reason. It never guesses: a form
/// that it does not know is [`Reason::UnknownForm`].
pub(super) fn read(file: &FormatFile<'_>, work: &Work, into: &mut Formats) -> Result<(), Reason> {
    let ending = file.path.extension().and_then(|ending| ending.to_str());
    let (kind, (operations, types)) = match ending {
        Some("proto") => (ContractKind::Protobuf, proto::read(file.text, work)?),
        // Avro. Nobody may take the project for one without such contracts.
        Some("avsc") => return Err(Reason::NotBuilt),
        Some("gql" | "graphql") => (ContractKind::GraphQl, graphql::read(file.text, work)?),
        _ => return add(&yaml::tree(file, work)?, work, into),
    };
    // A file with queries of a client promises nothing.
    if !operations.is_empty() || !types.is_empty() {
        into.contracts.push(Contract {
            path: Arc::clone(file.path),
            kind,
            operations,
            types,
        });
    }
    Ok(())
}

/// True when the first keys of `tree` say that it is a contract.
pub(super) fn is_contract(tree: &YamlTree) -> bool {
    view::kind(tree).is_some()
}

/// Adds the contract in `tree`.
pub(super) fn add(tree: &YamlTree, work: &Work, into: &mut Formats) -> Result<(), Reason> {
    let path = tree.path.to_str().unwrap_or_default();
    // The name of the file says it when the file itself does not.
    let named = path
        .ends_with(".schema.json")
        .then_some(Ok(ContractKind::JsonSchema));
    let kind = view::kind(tree).or(named).ok_or(Reason::UnknownForm)??;
    open_api::read(tree, kind, work, into)
}

#[cfg(test)]
mod tests;
