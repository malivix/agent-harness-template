//! The `ContractKind` type.

/// The form of a contract.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ContractKind {
    /// `OpenAPI`.
    OpenApi,
    /// `AsyncAPI`.
    AsyncApi,
    /// Protocol Buffers.
    Protobuf,
    /// `GraphQL`.
    GraphQl,
    /// JSON Schema.
    JsonSchema,
}
