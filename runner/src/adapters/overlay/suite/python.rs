//! `pytest` with a plugin of ours: its reports do not hold the type of an error.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use super::{Place, Results, Said};
use crate::engine::answer::Reason;
use crate::walk::path_text;

const PLUGIN: &str = include_str!("harness_overlay.py");

/// What the plugin writes.
#[derive(Debug, Deserialize)]
struct Report {
    tests: Results,
    /// A file with tests could not be loaded.
    broken: bool,
    /// Code came from the project itself or from an installed copy of it. Then both sides would be
    /// judged by the same code.
    outside: bool,
}

pub(super) fn run(place: &Place<'_>, files: &[&Path]) -> Result<Results, Reason> {
    let failed = |_error: std::io::Error| Reason::ToolFailed;
    let real = |path: &Path| path.canonicalize().map_err(failed);
    let plugins = place.room.join("plugin");
    std::fs::create_dir_all(&plugins).map_err(failed)?;
    std::fs::write(plugins.join("harness_overlay.py"), PLUGIN).map_err(failed)?;
    let report = place.room.join("report.json");
    let _old = std::fs::remove_file(&report);
    let tree = real(place.tree)?;
    let mut paths = vec![plugins, tree.clone(), tree.join("src")];
    paths.extend(
        std::env::var_os("PYTHONPATH")
            .iter()
            .flat_map(std::env::split_paths),
    );
    let paths = std::env::join_paths(paths).map_err(|_error| Reason::ToolFailed)?;
    // An installed copy of the project would hide the code of the tree.
    let code: Vec<_> = place.code.iter().map(|path| path_text(path)).collect();
    let list = place.room.join("code.txt");
    std::fs::write(&list, code.join("\n")).map_err(failed)?;
    let mut python = place.tool(python_of(place.root))?;
    python
        .current_dir(&tree)
        .env("PYTHONPATH", paths)
        .env("HARNESS_OVERLAY_ROOT", real(place.root)?)
        // The tree stands in it, and so does the plugin.
        .env("HARNESS_OVERLAY_ROOM", real(place.room)?)
        .env("HARNESS_OVERLAY_OUT", &report)
        .env("HARNESS_OVERLAY_CODE", &list)
        .args([
            "-m",
            "pytest",
            "-q",
            "-p",
            "harness_overlay",
            "-p",
            "no:cacheprovider",
        ])
        .arg("--rootdir")
        .arg(&tree)
        .args(files);
    place.run(&python)?;
    let mut results = read(&std::fs::read(report).map_err(failed)?)?;
    let ran = results.keys().filter_map(|name| name.split("::").next());
    let ran: BTreeSet<String> = ran.map(str::to_owned).collect();
    let open = files.iter().map(|file| path_text(file));
    let open = open.filter(|file| !ran.contains(file));
    results.extend(open.map(|file| (file, Said::Open)));
    Ok(results)
}

/// The Python of the project.
fn python_of(root: &Path) -> PathBuf {
    let own = [".venv/bin/python", "venv/bin/python"].map(|name| root.join(name));
    let own = own.into_iter().find(|path| path.exists());
    own.unwrap_or_else(|| PathBuf::from("python3"))
}

fn read(text: &[u8]) -> Result<Results, Reason> {
    let report: Report = serde_json::from_slice(text).map_err(|_error| Reason::ToolFailed)?;
    if report.outside {
        return Err(Reason::OtherTree);
    }
    if report.broken || report.tests.is_empty() {
        return Err(Reason::ToolFailed);
    }
    Ok(report.tests)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_whole_report_about_the_copy_counts() {
        let report = |tests: &str, broken: bool, outside: bool| {
            let text =
                format!("{{\"tests\": {{{tests}}}, \"broken\": {broken}, \"outside\": {outside}}}");
            read(text.as_bytes())
        };
        let tests = "\"a\": \"green\", \"b\": \"red\", \"c\": \"open\"";
        let wanted = [("a", Said::Green), ("b", Said::Red), ("c", Said::Open)];
        let wanted = wanted.map(|(name, said)| (name.to_owned(), said));
        assert_eq!(report(tests, false, false), Ok(Results::from(wanted)));
        assert_eq!(report(tests, true, false), Err(Reason::ToolFailed));
        assert_eq!(report(tests, false, true), Err(Reason::OtherTree));
        assert_eq!(report("", false, false), Err(Reason::ToolFailed));
        assert_eq!(read(b"{\"tests\": {"), Err(Reason::ToolFailed));
    }
}
