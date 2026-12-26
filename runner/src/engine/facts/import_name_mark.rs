//! The `ImportNameMark` type.

/// One name that an import brings.
///
/// Some have no name in the other file. Then `name` is a token that can be none, so nobody looks
/// for it there: in TypeScript the word `import` or `default` for the default and the `=` of
/// `import a = require("b")` for the whole module; in Go the text of the path for the package.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ImportNameMark {
    /// The token of the name in the other file. A star is the token `*`, and in Go the `.`.
    pub name: u32,
    /// The token of its name here, when it has another one.
    pub here: Option<u32>,
}
