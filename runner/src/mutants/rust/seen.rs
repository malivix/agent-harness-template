//! Reads which tests the text of a crate has, and which lines a build can leave out.
//!
//! A build shows only the tests that it has built. Those behind a feature or for another system are
//! missing in its list, and nothing says so. The text has them all.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};

use crate::engine::Fuel;
use crate::engine::facts::{SourceLanguage, Tokens};

/// The last names of the attributes that make a function a test.
const TESTS: [&str; 5] = [
    "test",
    "rstest",
    "test_case",
    "quickcheck",
    "wasm_bindgen_test",
];

/// What the text of one crate has.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Seen {
    /// The tests with the names that a test program gives them.
    pub(super) tests: BTreeSet<String>,
    /// All files, each with the lines that stand under a condition.
    pub(super) files: BTreeMap<PathBuf, Vec<RangeInclusive<u32>>>,
}

impl Seen {
    /// True when a build can leave the line out. A file that no crate names is never built.
    pub(super) fn is_conditional(&self, path: &Path, line: u32) -> bool {
        let Some(ranges) = self.files.get(path) else {
            return true;
        };
        ranges.iter().any(|own| own.contains(&line))
    }
}

/// A file that is still to be read.
#[derive(Debug)]
struct Open {
    path: PathBuf,
    /// The folder of its modules.
    folder: PathBuf,
    /// The path of its module, with `::` behind it when it has one.
    module: String,
    is_conditional: bool,
}

/// Reads the crate that begins in the file `root`. `text` gives the text of a file.
pub(super) fn seen(root: &Path, text: &dyn Fn(&Path) -> Option<String>) -> Seen {
    let mut seen = Seen::default();
    let mut open = vec![Open {
        path: root.to_path_buf(),
        folder: root.parent().unwrap_or(Path::new("")).to_path_buf(),
        module: String::new(),
        is_conditional: false,
    }];
    while let Some(file) = open.pop() {
        if seen.files.contains_key(&file.path) {
            continue;
        }
        let Some(own) = text(&file.path) else {
            continue;
        };
        let mut tokens = Tokens::default();
        let mut fuel = Fuel::for_text(own.len());
        let is_read =
            crate::engine::tokens(SourceLanguage::Rust, own.as_bytes(), &mut fuel, &mut tokens);
        let mut reader = Reader::new(&file, &own, &tokens);
        if is_read.is_err() || file.is_conditional {
            reader.conditional.push(0..=u32::MAX);
        }
        if is_read.is_ok() {
            reader.read();
        }
        seen.tests.extend(reader.tests);
        open.extend(reader.modules);
        seen.files.insert(file.path.clone(), reader.conditional);
    }
    seen
}

/// An attribute.
#[derive(Debug)]
struct Attribute {
    /// The last part of its path.
    name: String,
    /// Its tokens.
    first: usize,
    last: usize,
}

/// Goes through the tokens of one file.
#[derive(Debug)]
struct Reader<'a> {
    file: &'a Open,
    tokens: &'a Tokens,
    words: Vec<&'a str>,
    /// The modules around the place, each with the token that ends it.
    around: Vec<(usize, String)>,
    tests: Vec<String>,
    modules: Vec<Open>,
    conditional: Vec<RangeInclusive<u32>>,
}

impl<'a> Reader<'a> {
    fn new(file: &'a Open, text: &'a str, tokens: &'a Tokens) -> Self {
        let starts = tokens.start.iter().zip(&tokens.end);
        let word = |(start, end): (&u32, &u32)| {
            text.get(*start as usize..*end as usize).unwrap_or_default()
        };
        Self {
            file,
            tokens,
            words: starts.map(word).collect(),
            around: Vec::new(),
            tests: Vec::new(),
            modules: Vec::new(),
            conditional: Vec::new(),
        }
    }

    fn word(&self, at: usize) -> &'a str {
        self.words.get(at).copied().unwrap_or_default()
    }

    /// The token that closes the bracket at `at`.
    fn mate(&self, at: usize) -> usize {
        let mate = self.tokens.mate.get(at).copied().unwrap_or(Tokens::NONE);
        if mate == Tokens::NONE {
            self.words.len()
        } else {
            mate as usize
        }
    }

    fn line(&self, at: usize) -> u32 {
        let last = self.tokens.start.last().copied().unwrap_or(0);
        self.tokens
            .line_of(self.tokens.start.get(at).copied().unwrap_or(last))
    }

    fn read(&mut self) {
        let mut attributes: Vec<Attribute> = Vec::new();
        let mut at = 0;
        while at < self.words.len() {
            self.around.retain(|(end, _)| *end > at);
            match self.word(at) {
                "#" => {
                    let is_inner = self.word(at + 1) == "!";
                    let bracket = at + 1 + usize::from(is_inner);
                    if self.word(bracket) == "[" {
                        let own = self.attribute(bracket);
                        at = own.last;
                        attributes.extend((!is_inner).then_some(own));
                    }
                }
                "macro_rules" if self.word(at + 1) == "!" => {
                    // Its text is no code yet, and a name in it can stand for another one.
                    at = self.mate(at + 3);
                    attributes.clear();
                }
                "mod" => {
                    self.module(at, &attributes);
                    attributes.clear();
                }
                "fn" => {
                    let is_test =
                        |own: &Attribute| TESTS.contains(&&*own.name) || self.turns_into_test(own);
                    let name = self.word(at + 1);
                    if attributes.iter().any(is_test) && is_name(name) {
                        self.tests.push(format!("{}{name}", self.path()));
                    }
                    attributes.clear();
                }
                "{" | "}" | ";" | "," => attributes.clear(),
                _ => {}
            }
            at += 1;
        }
    }

    /// The path of the module around the place, with `::` behind it.
    fn path(&self) -> String {
        let mut path = self.file.module.clone();
        for (_, name) in &self.around {
            path.push_str(name);
            path.push_str("::");
        }
        path
    }

    /// The attribute whose bracket is at `bracket`. A condition marks what stands behind it.
    fn attribute(&mut self, bracket: usize) -> Attribute {
        let last = self.mate(bracket);
        let mut name = self.word(bracket + 1);
        let mut at = bracket + 2;
        while self.word(at) == "::" {
            name = self.word(at + 1);
            at += 2;
        }
        let own = Attribute {
            name: name.to_owned(),
            first: bracket,
            last,
        };
        if self.is_condition(&own) {
            let is_inner = self.word(bracket.saturating_sub(1)) == "!";
            let end = if is_inner {
                self.around.last().map_or(self.words.len(), |(end, _)| *end)
            } else {
                self.end_behind(last + 1)
            };
            self.mark(bracket, end);
        }
        own
    }

    /// True for `#[cfg_attr(.., test)]`: under its condition the function is a test.
    fn turns_into_test(&self, own: &Attribute) -> bool {
        if own.name != "cfg_attr" {
            return false;
        }
        let mut at = own.first + 3;
        let mut is_behind = false;
        while at < own.last {
            let word = self.word(at);
            if ["(", "[", "{"].contains(&word) {
                at = self.mate(at);
            } else if word == "," {
                is_behind = true;
            } else if is_behind && TESTS.contains(&word) {
                return true;
            }
            at += 1;
        }
        false
    }

    /// True for a condition that asks for more than a build of the tests.
    fn is_condition(&self, own: &Attribute) -> bool {
        let words = self.words.get(own.first + 1..own.last).unwrap_or_default();
        own.name == "cfg" && words != ["cfg", "(", "test", ")"]
    }

    fn mark(&mut self, first: usize, last: usize) {
        self.conditional.push(self.line(first)..=self.line(last));
    }

    /// The last token of what stands at `at`: an item, a statement, a field or a branch, with the other
    /// branches behind it.
    fn end_behind(&self, mut at: usize) -> usize {
        let is_value = {
            let mut first = at;
            while self.word(first) == "#" {
                first = self.mate(first + 1) + 1;
            }
            ["let", "use", "static", "const", "type"].contains(&self.word(first))
                && self.word(first + 1) != "fn"
        };
        while at < self.words.len() {
            match self.word(at) {
                ";" | "," | "}" | ")" | "]" => return at,
                "{" if !is_value => {
                    let end = self.mate(at);
                    if self.word(end + 1) != "else" {
                        return end;
                    }
                    at = end;
                }
                "(" | "[" | "{" => at = self.mate(at),
                _ => {}
            }
            at += 1;
        }
        at
    }

    /// The module that `mod` at `at` begins or names.
    fn module(&mut self, at: usize, attributes: &[Attribute]) {
        let name = self.word(at + 1);
        if !is_name(name) {
            return;
        }
        if self.word(at + 2) == "{" {
            self.around.push((self.mate(at + 2), name.to_owned()));
            return;
        }
        if self.word(at + 2) != ";" {
            return;
        }
        let mut folder = self.file.folder.clone();
        folder.extend(self.around.iter().map(|(_, part)| part));
        let plain = name.strip_prefix("r#").unwrap_or(name);
        let deep = folder.join(plain);
        let mut places = vec![
            (folder.join(format!("{plain}.rs")), deep.clone()),
            (deep.join("mod.rs"), deep),
        ];
        let named = attributes.iter().filter(|own| own.name == "path");
        for own in named {
            let text = self.word(own.first + 3).trim_matches('"');
            // Such a path begins at the folder of the file.
            let above = if self.around.is_empty() {
                self.file.path.parent().unwrap_or(Path::new(""))
            } else {
                &folder
            };
            let path = tidy(&above.join(text));
            let inside = path.parent().unwrap_or(Path::new("")).to_path_buf();
            places = vec![(path, inside)];
        }
        let line = self.line(at);
        let is_conditional =
            self.file.is_conditional || self.conditional.iter().any(|own| own.contains(&line));
        let module = format!("{}{name}::", self.path());
        // The one that is not there has no text.
        self.modules
            .extend(places.into_iter().map(|(path, inside)| Open {
                path,
                folder: inside,
                module: module.clone(),
                is_conditional,
            }));
    }
}

fn is_name(word: &str) -> bool {
    word.starts_with(|first: char| first.is_alphabetic() || first == '_')
}

/// `path` without `..` and `.`.
pub(super) fn tidy(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            std::path::Component::ParentDir => {
                out.pop();
            }
            std::path::Component::CurDir => {}
            std::path::Component::Normal(_)
            | std::path::Component::RootDir
            | std::path::Component::Prefix(_) => out.push(part),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(files: &[(&str, &str)]) -> Seen {
        let text = |path: &Path| {
            let mut own = files.iter().filter(|(name, _)| Path::new(name) == path);
            own.next().map(|(_, text)| (*text).to_owned())
        };
        seen(Path::new("src/lib.rs"), &text)
    }

    #[test]
    fn tests_are_found_in_all_modules_with_their_names() {
        let seen = read(&[
            (
                "src/lib.rs",
                "mod a;\n#[cfg(feature = \"x\")]\nmod b;\n#[path = \"other/c.rs\"] mod c;\n\
                 #[cfg(test)]\nmod tests {\n    mod deep;\n    #[tokio::test(flavor = \"x\")]\n    \
                 pub async fn waits() {}\n    fn helps() {}\n    #[test]\n    #[ignore]\n    fn slow() {}\n}\n\
                 #[test]\nfn top() { let text = \"#[test] fn no() {}\"; }\n\
                 macro_rules! make { ($n:ident) => { #[test] fn $n() {} #[test] fn inner() {} } }\n\
                 // #[test] fn comment() {}\n",
            ),
            (
                "src/a.rs",
                "mod own;\n#[rstest]\n#[case(1)]\nfn many(#[case] a: u8) {}\n",
            ),
            ("src/a/own.rs", "#[test] fn at_own() {}"),
            ("src/b/mod.rs", "mod more;"),
            (
                "src/b/more.rs",
                "proptest! { #[test] fn any(a in 0..9u8) { } }",
            ),
            ("src/other/c.rs", "#[test_case(1)] fn case(a: u8) {}"),
            ("src/tests/deep.rs", "#[test] fn at_deep() {}"),
            ("src/alone.rs", "#[test] fn never() {}"),
        ]);
        let names: Vec<&str> = seen.tests.iter().map(|own| &**own).collect();
        assert_eq!(
            names,
            [
                "a::many",
                "a::own::at_own",
                "b::more::any",
                "c::case",
                "tests::deep::at_deep",
                "tests::slow",
                "tests::waits",
                "top",
            ]
        );
        let is = |path: &str, line: u32| seen.is_conditional(Path::new(path), line);
        assert!(is("src/b/more.rs", 1) && is("src/alone.rs", 1));
        assert!(!is("src/a/own.rs", 1) && !is("src/tests/deep.rs", 1));
    }

    #[test]
    fn a_function_that_only_a_condition_makes_a_test_is_one() {
        let text = "#[cfg_attr(not(miri), test)]\nfn one() {}\n\
                    #[cfg_attr(all(a, test), tokio::test(flavor = \"x\"))]\nasync fn two() {}\n\
                    #[cfg_attr(test, derive(Debug))]\nfn no() {}\n\
                    #[cfg_attr(any(a, test), inline)]\nfn none() {}\n";
        let seen = read(&[("src/lib.rs", text)]);
        assert_eq!(
            seen.tests,
            BTreeSet::from(["one".to_owned(), "two".to_owned()])
        );
    }

    #[test]
    fn lines_under_a_condition_are_known() {
        let text = "#[cfg(feature = \"x\")]\nuse a::{b};\nfn plain() {\n    \
                    #[cfg(unix)]\n    let a = if on {\n        1\n    } else { 2 };\n    \
                    go();\n    #[cfg(windows)]\n    {\n        stop();\n    }\n    end();\n}\n\
                    #[cfg(not(test))]\nfn far(\n    a: u8,\n) {\n    a\n}\n\
                    #[cfg(test)]\nmod tests {\n    fn x() {}\n}\n\
                    cfg_if! {\n    if #[cfg(a)] {\n        one()\n    } else {\n        two()\n    }\n}\n";
        let seen = read(&[("src/lib.rs", text)]);
        let lines = 1..=text.lines().count();
        let own: Vec<usize> = lines
            .filter(|line| {
                seen.is_conditional(Path::new("src/lib.rs"), u32::try_from(*line).unwrap())
            })
            .collect();
        let expected = [1..=2, 4..=7, 9..=12, 15..=20, 26..=30];
        assert_eq!(own, expected.into_iter().flatten().collect::<Vec<_>>());
        let inner = read(&[("src/lib.rs", "#![cfg(loom)]\nfn a() {}\n")]);
        assert!(inner.is_conditional(Path::new("src/lib.rs"), 2));
    }
}
