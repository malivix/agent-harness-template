//! The examples in the documentation of a library. `cargo test` runs them, and each is a program of
//! its own.
//!
//! `rustdoc` keeps these programs when it is asked to, so a mutant needs no new build of them.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;

/// Stands in for `rustdoc` and keeps the programs in `$HARNESS_DOCS`. Two of its options are not stable.
/// One program for all examples would hide which one runs a mutant.
pub(super) const WRAPPER: &str = r#"#!/bin/sh
case " $* " in
*" --test "*) ;;
*) exec rustdoc "$@" ;;
esac
RUSTC_BOOTSTRAP=1
export RUSTC_BOOTSTRAP
set -- "$@" --cap-lints allow -Zunstable-options --persist-doctests "$HARNESS_DOCS"
if rustdoc -Zunstable-options --help | grep -q -e --merge-doctests; then
    set -- "$@" --merge-doctests no
fi
exec rustdoc "$@"
"#;

/// Runs the programs that the list $4 names below $1, $3 at once, and says how each ended. With $2 each
/// notes there what it reaches.
pub(super) const RUN: &str = r#"
xargs -P "$3" -n 2 /bin/sh -c '
if [ "$2" ]; then HARNESS_REACH="$2/reach-$3"; export HARNESS_REACH; fi
"$1/$4/rust_out" >/dev/null 2>&1 </dev/null
echo "zz-end $3 $?"
' sh "$1" "$2" <"$4"
"#;

/// The examples of one library.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Examples {
    /// The folder with their programs.
    pub(super) folder: PathBuf,
    /// Each by its name, with the folder of its program and whether it has to panic.
    pub(super) all: BTreeMap<String, (String, bool)>,
    /// Those that do not build.
    pub(super) broken: Vec<String>,
}

/// Reads what `cargo test --doc` printed, with the names of the folders that it left in `folder`. An
/// example that is only built or marked `ignore` runs nothing, so it is no test. `line` gives a line of
/// a file, because `rustdoc` does not say which one has to panic.
pub(super) fn examples(
    text: &str,
    folder: &Path,
    made: &[String],
    line: &dyn Fn(&str, usize) -> Option<String>,
) -> Examples {
    #[expect(
        clippy::unwrap_used,
        reason = "the pattern is fixed, and a test uses it"
    )]
    static LINE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?m)^test (.+) - (.*)\(line (\d+)\)( - [a-z ]+)? \.\.\. (ok|FAILED)").unwrap()
    });
    let mut out = Examples {
        folder: folder.to_path_buf(),
        ..Examples::default()
    };
    let mut turns: BTreeMap<String, usize> = BTreeMap::new();
    for own in LINE.captures_iter(text) {
        let kind = own.get(4).map_or("", |own| own.as_str());
        if kind.starts_with(" - compile") {
            continue;
        }
        let plain = |char: char| {
            if char.is_ascii_alphanumeric() {
                char
            } else {
                '_'
            }
        };
        let file: String = own[1].chars().map(plain).collect();
        let start = format!("{file}_{}", &own[3]);
        // Two examples of one macro stand on the same line.
        let turn = turns.entry(start.clone()).or_default();
        let (place, name) = (
            format!("{start}_{turn}"),
            format!("{} - {}(line {})", &own[1], &own[2], &own[3]),
        );
        *turn += 1;
        if made.contains(&place) {
            let mark = own[3].parse().ok().and_then(|at| line(&own[1], at));
            let panics = mark.is_some_and(|mark| mark.contains("should_panic"));
            out.all.insert(name, (place, panics));
        } else {
            out.broken.push(name);
        }
    }
    out
}

/// True for a text that can have an example: `rustdoc` takes each block of code for one, whether it
/// stands between marks or only deeper than the text around it. More than one line fits here that is
/// none, and `rustdoc` then finds nothing.
pub(super) fn may_have_example(text: &str) -> bool {
    let marks = ["```", "~~~", "include_str!", "doc =", "doc=", "/**", "/*!"];
    let is_deep = |line: &str| {
        let line = line.trim_start();
        let rest = line
            .strip_prefix("///")
            .or_else(|| line.strip_prefix("//!"));
        rest.is_some_and(|rest| {
            ["    ", "\t", " \t"]
                .iter()
                .any(|own| rest.starts_with(own))
        })
    };
    marks.iter().any(|mark| text.contains(mark)) || text.lines().any(is_deep)
}

/// The status of each program that [`RUN`] has run, by its number.
pub(super) fn ends(text: &str) -> BTreeMap<usize, i32> {
    let ends = text.lines().filter_map(|line| line.strip_prefix("zz-end "));
    let ends = ends.filter_map(|end| end.split_once(' '));
    ends.filter_map(|(at, status)| Some((at.parse().ok()?, status.parse().ok()?)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_form_of_an_example_is_seen() {
        for text in [
            "/// ```\n",
            "    //! ~~~rust\n",
            "/// Use:\n///\n///     f();\n",
            "///\tf();\n",
            "#[doc = \"    f();\"]\n",
            "/** Use:\n\n    f();\n*/\n",
        ] {
            assert!(may_have_example(text), "{text}");
        }
        assert!(!may_have_example(
            "/// A word.\n///  - two\nfn a() {\n        b();\n}\n"
        ));
    }

    #[test]
    fn only_an_example_that_runs_is_a_test() {
        let text = "running 7 tests\n\
                    test src/lib.rs - is_old (line 16) ... ignored\n\
                    test src/lib.rs - is_old (line 19) - compile fail ... ok\n\
                    test src/lib.rs - is_old (line 13) - compile ... ok\n\
                    test src/lib.rs - (line 2) ... ok\n\
                    test src/lib.rs - is_old (line 10) ... ok\n\
                    test src/a-b.rs - A<T>::b (line 6) ... FAILED\n\
                    test src/a-b.rs - A<T>::c (line 6) ... FAILED\n";
        let made = ["src_lib_rs_2_0", "src_lib_rs_10_0", "src_a_b_rs_6_0"].map(str::to_owned);
        let line = |file: &str, at: usize| {
            (file == "src/lib.rs" && at == 10).then(|| "/// ```should_panic".to_owned())
        };
        let own = examples(text, Path::new("/x"), &made, &line);
        let all: Vec<_> = own.all.iter().collect();
        let entry = |place: &str, panics| (place.to_owned(), panics);
        assert_eq!(
            all,
            [
                (
                    &"src/a-b.rs - A<T>::b (line 6)".to_owned(),
                    &entry("src_a_b_rs_6_0", false)
                ),
                (
                    &"src/lib.rs - (line 2)".to_owned(),
                    &entry("src_lib_rs_2_0", false)
                ),
                (
                    &"src/lib.rs - is_old (line 10)".to_owned(),
                    &entry("src_lib_rs_10_0", true)
                ),
            ]
        );
        assert_eq!(own.broken, ["src/a-b.rs - A<T>::c (line 6)"]);
        assert_eq!(
            ends("x\nzz-end 4 0\nzz-end 7 101\n"),
            BTreeMap::from([(4, 0), (7, 101)])
        );
    }
}
