//! A planted fault for the DES-13 `BuildHasherDefault` row.

/// Holds a hasher builder.
#[derive(Debug, Default)]
pub struct Builder {
    /// The builder.
    pub hasher: std::hash::BuildHasherDefault<std::hash::DefaultHasher>,
}
