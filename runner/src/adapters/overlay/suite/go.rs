//! `go test -json`: one JSON object for each event.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde::Deserialize;

use super::{Place, Results, Said};
use crate::engine::answer::Reason;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Event {
    action: String,
    #[serde(default)]
    package: String,
    test: Option<String>,
}

pub(super) fn run(place: &Place<'_>, files: &[&Path]) -> Result<Results, Reason> {
    let mut results = Results::new();
    let mut modules: BTreeMap<PathBuf, (BTreeSet<String>, BTreeSet<String>)> = BTreeMap::new();
    for file in files {
        let module = place.nearest(file, |folder| folder.join("go.mod").is_file());
        let module = module.ok_or(Reason::ToolAbsent)?;
        let folder = file.parent().unwrap_or(Path::new(""));
        let below = folder.strip_prefix(&module).unwrap_or(folder);
        let text = std::fs::read_to_string(place.tree.join(file));
        let text = text.map_err(|_error| Reason::Unreadable)?;
        let own: Vec<String> = tests_in(&text).collect();
        if own.is_empty() {
            results.insert(crate::walk::path_text(file), Said::Open);
        }
        let (packages, tests) = modules.entry(module).or_default();
        packages.insert(format!("./{}", crate::walk::path_text(below)));
        tests.extend(own);
    }
    for (module, (packages, tests)) in modules {
        // Nothing to run here, only helpers.
        if tests.is_empty() {
            continue;
        }
        let names: Vec<String> = tests.into_iter().collect();
        let mut go = place.tool("go")?;
        go.current_dir(place.tree.join(module));
        go.args(["test", "-json", "-count=1", "-vet=off", "-run"]);
        go.arg(format!("^({})$", names.join("|"))).args(packages);
        let said = read(&place.run(&go)?.text)?;
        // An example without a wanted output is only built.
        let ran: BTreeSet<&str> = said
            .keys()
            .filter_map(|own| own.rsplit(": ").next())
            .collect();
        let names = names.iter().filter(|name| !name.starts_with("Example"));
        let open = names.filter(|name| !ran.contains(name.as_str()));
        results.extend(open.map(|name| (name.clone(), Said::Open)));
        results.extend(said);
    }
    Ok(results)
}

/// The functions that `go test` runs.
fn tests_in(text: &str) -> impl Iterator<Item = String> + '_ {
    text.lines().filter_map(|line| {
        let name = line.strip_prefix("func ")?.split('(').next()?;
        let mut starts = ["Test", "Example", "Fuzz"].iter();
        let rest = starts.find_map(|start| name.strip_prefix(start))?;
        // `Testing` is a helper, and `TestMain` runs the others.
        let is_test = !rest.starts_with(char::is_lowercase) && name != "TestMain";
        is_test.then(|| name.to_owned())
    })
}

fn read(text: &str) -> Result<Results, Reason> {
    let mut results = Results::new();
    let mut ended = BTreeSet::new();
    let mut broken = false;
    let events = text.lines().filter(|line| line.starts_with('{'));
    for line in events {
        let event: Event = serde_json::from_str(line).map_err(|_error| Reason::ToolFailed)?;
        let said = match &*event.action {
            "pass" => Said::Green,
            "fail" => Said::Red,
            "skip" => Said::Open,
            "build-fail" => {
                broken = true;
                continue;
            }
            _ => continue,
        };
        match event.test {
            // A part of a test fails with its test.
            Some(test) if !test.contains('/') => {
                ended.insert(event.package.clone());
                results.insert(format!("{}: {test}", event.package), said);
            }
            Some(_) => {}
            // It failed before a test ran: a panic at the start, or no build on an older Go.
            None => broken |= said == Said::Red && !ended.contains(&event.package),
        }
    }
    if broken || results.is_empty() {
        return Err(Reason::ToolFailed);
    }
    Ok(results)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_tests_that_came_to_their_end_count() {
        let event = |action: &str, test: &str| {
            let test = if test.is_empty() {
                String::new()
            } else {
                format!(",\"Test\":\"{test}\"")
            };
            format!("{{\"Action\":\"{action}\",\"Package\":\"a/b\"{test}}}\n")
        };
        let good = event("run", "TestA")
            + &event("fail", "TestA/part")
            + &event("fail", "TestA")
            + &event("pass", "TestB")
            + &event("skip", "TestC")
            + &event("fail", "");
        let wanted = [
            ("TestA", Said::Red),
            ("TestB", Said::Green),
            ("TestC", Said::Open),
        ];
        let wanted = wanted.map(|(test, said)| (format!("a/b: {test}"), said));
        assert_eq!(read(&good), Ok(Results::from(wanted)));
        for bad in [
            event("fail", ""),
            good.clone() + &event("build-fail", ""),
            event("start", ""),
            "# a/b\n./a.go:1:1: syntax error\n".to_owned(),
            good + "{\"Action\":\n",
        ] {
            assert_eq!(read(&bad), Err(Reason::ToolFailed), "{bad}");
        }
    }

    #[test]
    fn helpers_are_no_tests() {
        let text = "func TestA(t *testing.T) {\nfunc helper() {}\nfunc (s S) TestB() {}\n\
                    func ExampleC() {\nfunc TestMain(m *testing.M) {\nfunc Testing() {\n";
        assert_eq!(tests_in(text).collect::<Vec<_>>(), ["TestA", "ExampleC"]);
    }
}
