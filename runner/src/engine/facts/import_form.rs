//! The `ImportForm` type.

/// What an import does with its path.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ImportForm {
    /// It looks the path up: `use`, `import`, `from`, `require`.
    Path,
    /// `mod x;` of Rust: it makes the module `x` of another file. Never a package, also when one
    /// has that name.
    Module,
    /// `extern crate x;` of Rust: always a package, also when a module has that name.
    Package,
}
