//! A language for the runner and its helper programs on macOS (ruling R-383). Gate steps keep
//! their own cleared environment.
//!
//! An app that the user opens from the Dock sets no `LANG`, and a session in it inherits that.
//! Each program with the GNU translation library, such as Git from Homebrew, then asks one
//! system service for the language at each start. The service answers one request at a time.
//! With several sessions, a start of Git took 350 ms in place of 7 ms.

/// What the library reads first. `LC_CTYPE` alone does not stop the question.
const NAMES: [&str; 2] = ["LC_ALL", "LANG"];

/// The neutral language: English text and byte order. The UTF-8 form also keeps names such as
/// `prüft_é` whole in the output of a program that follows the setting. A macOS without that
/// form gets plain `C`, because some programs warn about a language that they do not find.
#[cfg(unix)]
fn neutral(locales: &std::path::Path) -> &'static str {
    if locales.join("C.UTF-8").is_dir() {
        "C.UTF-8"
    } else {
        "C"
    }
}

/// Starts this program again with `LANG` when no language is set. It returns only when one is
/// set or the start failed; the command then runs as it is.
pub fn ensure() {
    if cfg!(target_os = "macos") && !is_set(|name| std::env::var_os(name)) {
        restart();
    }
}

fn is_set(read: impl Fn(&str) -> Option<std::ffi::OsString>) -> bool {
    NAMES
        .iter()
        .any(|name| read(name).is_some_and(|value| !value.is_empty()))
}

/// The same process with one more variable: `exec` keeps its ID, its streams and its name.
#[cfg(unix)]
fn restart() {
    use std::os::unix::process::CommandExt as _;
    use std::process::Command;
    let mut args = std::env::args_os();
    let (Ok(program), Some(name)) = (std::env::current_exe(), args.next()) else {
        return;
    };
    let _failed = Command::new(program)
        .arg0(name)
        .args(args)
        .env("LANG", neutral("/usr/share/locale".as_ref()))
        .env_remove("LC_ALL")
        .exec();
}

#[cfg(not(unix))]
fn restart() {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_setting_with_a_value_counts() {
        let with = |pair: (&'static str, &'static str)| {
            is_set(move |name| (name == pair.0).then(|| pair.1.into()))
        };
        assert!(with(("LANG", "de_DE.UTF-8")));
        assert!(with(("LC_ALL", "C")));
        assert!(!with(("LANG", "")));
        assert!(!with(("LC_CTYPE", "C.UTF-8")), "the library ignores it");
    }

    #[cfg(unix)]
    #[test]
    fn the_utf8_form_counts_only_where_the_system_has_it() {
        assert_eq!(neutral("/no/such/folder".as_ref()), "C");
        let locales = crate::fixture::Fixture::new("language_locales");
        locales.write("C.UTF-8/LC_CTYPE", "");
        assert_eq!(neutral(locales.root()), "C.UTF-8");
    }
}
