//! Hides what an error of the tests can tell about the user.
//!
//! A test that does not load often names the address of a database, with the password in it. The forms
//! of known tokens are hidden everywhere; this also takes what stands behind a name such as `password`.

use std::sync::LazyLock;

use regex::{Captures, Regex};

const HIDDEN: &str = "[hidden: password]";

/// `text` without tokens, keys and passwords.
pub(super) fn quiet(text: &str) -> String {
    #[expect(
        clippy::unwrap_used,
        reason = "the patterns are fixed, and a test uses them"
    )]
    static FORMS: LazyLock<[Regex; 2]> = LazyLock::new(|| {
        [
            // `postgres://name:password@host`
            r"(://[^\s/:@]*:)[^\s/@]+(@)",
            // `password=...`, `"db_password": "..."`, `API_KEY='...'`
            r#"(?i)((?:pass(?:word|wd|phrase)|pwd|secret|(?:api|access)[_-]?key)\w*["']?\s*[:=]\s*|token\w*["']?\s*=\s*)(?:"[^"]*"|'[^']*'|[^\s,;)"']+)()"#,
        ]
        .map(|form| Regex::new(form).unwrap())
    });
    let mut text = crate::checks::secrets::hidden(text);
    for form in &*FORMS {
        let hide = |own: &Captures<'_>| format!("{}{HIDDEN}{}", &own[1], &own[2]);
        text = form.replace_all(&text, hide).into_owned();
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_password_in_an_error_is_hidden_and_its_words_stay() {
        // In two parts, so that no scanner takes this line for a secret.
        let value = ["hunter", "2"].concat();
        for (before, after) in [
            ("no server at postgres://me:", "@db.invalid/x"),
            ("KeyError: DB_PASSWORD=", ", retry"),
            ("{'password': '", "'} is wrong"),
            ("secret: \"", "\")"),
            ("api_key='", "'"),
            ("auth_token=", ""),
        ] {
            let said = quiet(&format!("{before}{value}{after}"));
            assert!(!said.contains(&value), "{said}");
            assert!(said.contains(HIDDEN), "{said}");
        }
        for plain in [
            "ModuleNotFoundError: No module named 'secrets_of'",
            "SyntaxError: unexpected token: ;",
            "see https://example.invalid:8080/a@b",
        ] {
            assert_eq!(quiet(plain), plain);
        }
    }
}
