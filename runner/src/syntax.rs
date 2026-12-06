//! Reads Rust source for the checks that look at syntax.
//!
//! A file that does not parse is data, not a crash: [`read_file`] returns [`Parsed::Broken`],
//! and the calling check turns it into a finding with [`broken_finding`]. A file that cannot be
//! read at all is an environment error.

use std::path::Path;

use proc_macro2::Span;

use crate::exit::HarnessError;
use crate::record::Finding;

mod broken;
pub use broken::Broken;

/// The name of `ident` without a raw `r#` prefix, so `r#path` compares as `path`. rustc reads
/// a raw identifier as the plain name, so every name compare of the checks goes through this.
#[must_use]
pub fn ident_name(ident: &proc_macro2::Ident) -> String {
    use syn::ext::IdentExt;
    ident.unraw().to_string()
}

/// True when `path` is the single name `name`, a raw `r#` prefix aside.
#[must_use]
pub fn path_is(path: &syn::Path, name: &str) -> bool {
    path.get_ident()
        .is_some_and(|ident| ident_name(ident) == name)
}

/// The fix line of a file that does not parse.
pub const BROKEN_FIX: &str = "fix the syntax error so the check can read the file";

/// The result of reading one source file.
pub enum Parsed {
    /// The syntax tree.
    File(Box<syn::File>),
    /// The file does not parse.
    Broken(Broken),
}

impl std::fmt::Debug for Parsed {
    // `syn::File` has no `Debug` without the heavy `extra-traits` feature.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::File(file) => write!(f, "File({} items)", file.items.len()),
            Self::Broken(broken) => f.debug_tuple("Broken").field(broken).finish(),
        }
    }
}

/// Reads and parses the file at `path`.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when the file cannot be read as UTF-8 text.
pub fn read_file(path: &Path) -> Result<Parsed, HarnessError> {
    let text = std::fs::read_to_string(path).map_err(|error| HarnessError::Environment {
        what: format!("cannot read {}: {error}", path.display()),
        install: "check the file permissions and that the file is UTF-8 text".to_owned(),
    })?;
    Ok(parse_text(&text))
}

/// Parses `text` as a Rust file.
#[must_use]
pub fn parse_text(text: &str) -> Parsed {
    match syn::parse_file(text) {
        Ok(file) => Parsed::File(Box::new(file)),
        Err(error) => Parsed::Broken(Broken {
            line: line_of(error.span()),
            message: error.to_string(),
        }),
    }
}

/// Reads and parses the file at `path`, for a caller that has no use for a broken file.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when the file cannot be read, and
/// [`HarnessError::Config`] when it does not parse.
pub fn parse_file(path: &Path) -> Result<syn::File, HarnessError> {
    match read_file(path)? {
        Parsed::File(file) => Ok(*file),
        Parsed::Broken(broken) => Err(HarnessError::Config {
            path: path.to_path_buf(),
            line: broken.line,
            message: format!("syntax error: {}", broken.message),
        }),
    }
}

/// The 1-based line where `span` starts. `None` when the span carries no position.
#[must_use]
pub fn line_of(span: Span) -> Option<u32> {
    u32::try_from(span.start().line)
        .ok()
        .filter(|line| *line > 0)
}

/// The finding of the measure `qm` for the file `path` that does not parse.
#[must_use]
pub fn broken_finding(qm: &str, path: &Path, broken: &Broken) -> Finding {
    Finding {
        qm: qm.to_owned(),
        path: Some(path.to_path_buf()),
        line: broken.line,
        value: None,
        limit: None,
        message: format!("the file does not parse: {}", broken.message),
        fix: BROKEN_FIX.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::Fixture;

    #[test]
    fn reads_a_valid_file() {
        let fixture = Fixture::new("syntax_reads_a_valid_file");
        fixture.write("a.rs", "fn f() {}\n");
        let file = parse_file(&fixture.root().join("a.rs")).unwrap();
        assert_eq!(file.items.len(), 1);
    }

    #[test]
    fn a_broken_file_is_data_with_its_line() {
        let fixture = Fixture::new("syntax_a_broken_file_is_data_with_its_line");
        fixture.write("a.rs", "fn ok() {}\nfn f( {\n");
        let path = fixture.root().join("a.rs");
        let Parsed::Broken(broken) = read_file(&path).unwrap() else {
            panic!("the file has a syntax error");
        };
        assert_eq!(broken.line, Some(2));
        let finding = broken_finding("QM-32", Path::new("a.rs"), &broken);
        assert_eq!(finding.fix, BROKEN_FIX);
        assert_eq!(finding.line, Some(2));
        match parse_file(&path) {
            Err(HarnessError::Config { line, message, .. }) => {
                assert_eq!(line, Some(2));
                assert!(message.starts_with("syntax error: "), "{message}");
            }
            Err(other) => panic!("expected a config error, got {other:?}"),
            Ok(_) => panic!("the file has a syntax error"),
        }
    }

    #[test]
    fn a_missing_file_is_an_environment_error() {
        let fixture = Fixture::new("syntax_a_missing_file_is_an_environment_error");
        match read_file(&fixture.root().join("none.rs")) {
            Err(HarnessError::Environment { what, .. }) => {
                assert!(what.contains("none.rs"), "{what}");
            }
            other => panic!("expected an environment error, got {other:?}"),
        }
    }
}
