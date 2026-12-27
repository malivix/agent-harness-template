//! `fix` commits that come without a test.

use std::collections::BTreeSet;
use std::path::Path;

use super::{Changed, Found, TESTS, has_word};
use crate::checks::CheckContext;
use crate::checks::duplicates::code::product_and_tests;
use crate::checks::test_integrity::proofs::words;
use crate::git::Commit;
use crate::{commit_message, trailers};

/// Scopes of a `fix` that no test can show.
const NO_TEST: &[&str] = &[
    "deps", "docs", "ci", "build", "lint", "types", "typo", "style",
];

/// File names that say nothing about what the file holds. Its folder does.
const NAMELESS: &[&str] = &["index", "main", "mod", "lib", "init"];

/// The words of a line that names another file.
const IMPORTS: &[&str] = &["import", "from ", "use ", "require(", "mock("];

/// The `fix` commits of product code without a test: none that belongs to it in an earlier commit,
/// and none at all in it, in a later commit or in an open edit. A test in the change does not show
/// that it fails without the fix.
pub(super) fn found(ctx: &CheckContext<'_>, commits: &[Commit], files: &[Changed]) -> Vec<Found> {
    let halves = |half: usize| {
        let differs = files.iter().filter(move |file| differs(file, half));
        differs.map(|file| file.text.path.as_path())
    };
    let product: BTreeSet<&Path> = files
        .iter()
        .filter(|file| file.is_product && differs(file, 0))
        .map(|file| file.text.path.as_path())
        .collect();
    // Code in a test file, Rust test items, and data that tests read.
    let mut tests: BTreeSet<&Path> = halves(1).collect();
    tests.extend(halves(0).filter(|path| has_word(path, TESTS)));
    let is_data =
        |path: &&Path| has_word(path, TESTS) && !files.iter().any(|file| file.text.path == **path);
    tests.extend(
        ctx.changed_files
            .iter()
            .map(std::path::PathBuf::as_path)
            .filter(is_data),
    );
    let policy = &ctx.policy.commits;
    let mut open = tests.clone();
    for path in commits.iter().flat_map(|commit| &commit.files) {
        open.remove(path.as_path());
    }
    let mut is_tested = !open.is_empty();
    let mut found = Vec::new();
    for (at, commit) in commits.iter().enumerate().rev() {
        let of = |one: &Commit, paths: &BTreeSet<&Path>| -> Vec<_> {
            let own = one.files.iter();
            own.filter(|path| paths.contains(path.as_path()))
                .cloned()
                .collect()
        };
        is_tested |= !of(commit, &tests).is_empty()
            || !trailers::find(&commit.message, &policy.test_change_trailer).is_empty();
        let fixed = of(commit, &product);
        let has_earlier = || {
            let mut earlier = commits[..at].iter().flat_map(|one| of(one, &tests));
            earlier.any(|test| fixed.iter().any(|path| belongs(files, &test, path)))
        };
        let header = commit.message.lines().next().unwrap_or_default();
        // Whole words: `builder` and `pricing` are parts of a product.
        let scope = header.split(':').next().unwrap_or_default();
        if !is_tested
            && commit.parents.len() == 1
            && commit_message::commit_type_with(&commit.message, policy) == Some("fix")
            && !has_word(Path::new(scope), NO_TEST)
            && !fixed.is_empty()
            && !has_earlier()
        {
            let short: String = commit.sha.chars().take(7).collect();
            found.push(Found::one(
                "fix without a test",
                &format!("{short} `{header}`"),
            ));
        }
    }
    found
}

/// True when `test` has the name of `product`, imports it, or tests its whole folder.
fn belongs(files: &[Changed], test: &Path, product: &Path) -> bool {
    let ((test_name, own), (name, wanted)) = (named(test), named(product));
    let is_named = !own.is_empty()
        && !wanted.is_empty()
        && (wanted.starts_with(&own) || own.windows(wanted.len()).any(|part| part == wanted));
    let is_of_folder =
        test.extension() == Some("go".as_ref()) || test.file_stem() != Some(test_name.as_ref());
    let is_word = |sign: char| sign.is_alphanumeric() || sign == '_';
    let imports = |line: &str| {
        let mut places = line.match_indices(&name);
        IMPORTS.iter().any(|word| line.contains(word))
            && places.any(|(at, _)| {
                !line[..at].ends_with(is_word) && !line[at + name.len()..].starts_with(is_word)
            })
    };
    let text = files.iter().find(|file| file.text.path == test);
    let mut lines = text.map_or("", |file| &file.text.new).lines();
    test == product
        || is_named
        || (is_of_folder && test.parent() == product.parent())
        || (!wanted.is_empty() && lines.any(imports))
}

/// The name of what `path` holds and its words, from the folder when the file name says nothing.
fn named(path: &Path) -> (String, Vec<String>) {
    let read = |place: &Path| {
        let name = place.file_stem().unwrap_or_default().to_string_lossy();
        let found = words(&name).map(str::to_ascii_lowercase);
        let says = |word: &String| {
            let word = word.as_str();
            !word.is_empty() && !TESTS.contains(&word) && !NAMELESS.contains(&word)
        };
        let found: Vec<String> = found.filter(says).collect();
        (name.into_owned(), found)
    };
    let own = read(path);
    if own.1.is_empty() {
        path.parent().map_or(own, read)
    } else {
        own
    }
}

/// True when the product code (0) or the Rust test items (1) differ in more than comments.
fn differs(file: &Changed, half: usize) -> bool {
    let Some(language) = file.language else {
        return false;
    };
    let [old, new] = [&file.text.old, &file.text.new].map(|text| {
        let parts = &product_and_tests(language, text)[half];
        parts.iter().map(|part| part.text).collect::<Vec<_>>()
    });
    old != new
}
