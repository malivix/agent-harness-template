//! A problem in a file of settings: which key, in which check, on which line.

use std::path::Path;

use super::{Place, Problem, near};

/// The name in the brackets of such a problem.
const CHECK: &str = "config";

/// The file whose tables are the checks.
const GATES: &str = "gates.toml";

/// How the reader of the format starts its message about a key that it does not know.
const UNKNOWN: &str = "unknown field `";

/// The words before an action in the text of an error.
const ACTIONS: [&str; 3] = ["; fix: ", "\nhelp: ", "\nfix: "];

/// Parts the text of an error into the fact and what to do.
pub(crate) fn split_help(text: &str) -> (String, Vec<String>) {
    let next = |part: &str| {
        let found = ACTIONS
            .iter()
            .filter_map(|words| Some((part.find(words)?, words.len())));
        found.min()
    };
    let (mut fact, mut helps) = (text.to_owned(), Vec::new());
    let mut rest = text;
    while let Some((at, length)) = next(rest) {
        if helps.is_empty() {
            rest[..at].clone_into(&mut fact);
        }
        rest = &rest[at + length..];
        let end = next(rest).map_or(rest.len(), |(end, _)| end);
        helps.push(rest[..end].trim().to_owned());
    }
    (fact.trim().trim_end_matches('.').to_owned(), helps)
}

/// The problem that `message` tells about the file `path`, and what the last line says of it.
/// `shown` is the path to show and `text` the text of the file, when it can be read.
pub(super) fn problem(
    (shown, text): (&Path, Option<&str>),
    line: Option<u32>,
    message: &str,
) -> (Problem, String) {
    let (mut fact, mut helps) = split_help(message);
    let mut place = Place::new(shown, line);
    let index = line.and_then(|line| usize::try_from(line).ok()?.checked_sub(1));
    let lines: Vec<&str> = text.map_or_else(Vec::new, |text| text.lines().collect());
    let source = index.and_then(|index| lines.get(index).copied());
    if let Some((key, known)) = unknown_key(&fact) {
        let known: Vec<String> = known.into_iter().map(str::to_owned).collect();
        let key = key.to_owned();
        let is_gates = shown.file_name().is_some_and(|name| name == GATES);
        let check = index
            // The name of a table belongs to the file, not to the check that stands in it.
            .filter(|at| is_gates && !is_table(lines.get(*at)))
            .and_then(|at| check_at(&lines, at));
        let of = check.map_or_else(String::new, |check| format!(" in the check `{check}`"));
        fact = format!("unknown key `{key}`{of}");
        place.columns = source.and_then(|source| columns(source, &key));
        helps.push(match near(&key, known.iter().map(String::as_str)) {
            Some(near) => format!("a key with a similar name exists: `{near}`"),
            None => format!("the keys that can stand here: {}", known.join(", ")),
        });
    }
    let file = &place.path;
    let why = if fact.starts_with("cannot read") {
        format!("{file} cannot be read")
    } else if line.is_some() {
        format!("{file} is not valid")
    } else {
        format!("a setting does not fit, see {file}")
    };
    let problem = Problem {
        source: source.map(str::to_owned),
        helps,
        ..Problem::new(CHECK, fact).at(Some(place))
    };
    (problem, why)
}

/// True for a line that starts a table, such as `[[fast]]`.
fn is_table(line: Option<&&str>) -> bool {
    line.is_some_and(|line| line.trim_start().starts_with('['))
}

/// The key that the reader does not know, and those that it knows.
fn unknown_key(fact: &str) -> Option<(&str, Vec<&str>)> {
    let (key, rest) = fact.strip_prefix(UNKNOWN)?.split_once('`')?;
    // `expected one of `a`, `b``, or `expected `a` or `b``.
    let known = rest.split('`').skip(1).step_by(2).collect();
    Some((key, known))
}

/// The columns of `word` in `line`, from 1.
pub(crate) fn columns(line: &str, word: &str) -> Option<(u32, u32)> {
    let before = line.get(..line.find(word)?)?.chars().count();
    let first = u32::try_from(before + 1).ok()?;
    let length = u32::try_from(word.chars().count()).ok()?;
    Some((first, first + length.saturating_sub(1)))
}

/// The `id` of the table around the line `at`.
fn check_at<'a>(lines: &[&'a str], at: usize) -> Option<&'a str> {
    let is_head = |line: &&str| line.trim_start().starts_with("[[");
    let start = lines.get(..=at)?.iter().rposition(is_head)?;
    lines[start + 1..]
        .iter()
        .take_while(|line| !is_head(line))
        .find_map(|line| value(line, "id"))
        .map(|id| id.trim_matches(['"', '\'']))
}

/// The value of `key` when `line` sets it, as it stands there.
fn value<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    let rest = line.trim_start().strip_prefix(key)?.trim_start();
    Some(rest.strip_prefix('=')?.trim())
}

/// Where the table of the check `id` in `text`, the text of `harness/gates.toml`, sets `key`: the
/// place of its value and the line. A check that stands there twice has no clear place.
pub(crate) fn place_of_key(text: &str, id: &str, key: &str) -> Option<(Place, String)> {
    let lines: Vec<&str> = text.lines().collect();
    let sets = |at: &usize| value(lines[*at], key).is_some() && check_at(&lines, *at) == Some(id);
    let mut found = (0..lines.len()).filter(sets);
    let (Some(at), None) = (found.next(), found.next()) else {
        return None;
    };
    let mut place = Place::new(
        &Path::new("harness").join(GATES),
        crate::config::line_number(at),
    );
    place.columns = columns(lines[at], value(lines[at], key)?);
    Some((place, lines[at].to_owned()))
}
