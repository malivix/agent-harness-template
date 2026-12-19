//! `bench`: runs the benchmarks and writes one JSON report under
//! `.artifacts/bench/<stamp>/`.
//!
//! M0 has no benchmark and no `harness/perf.toml`, so the report holds an empty result list.
//! The compare with `harness/perf.toml` joins at the milestone that adds the first benchmark.
//! Until then a `harness/perf.toml` exits 3, so a required benchmark never passes unrun.

use std::path::Path;

use super::Report;
use crate::clock;
use crate::exit::{ExitCode, HarnessError};
use crate::repo;

pub(super) const USAGE: &str = "usage: cargo xtask bench";

/// Runs `bench` in the current checkout, stamped with the current UTC time.
///
/// # Errors
///
/// Returns [`HarnessError::Usage`] for an argument, and the errors of [`bench()`].
pub fn run(args: &[String]) -> Result<Report, HarnessError> {
    if !args.is_empty() {
        return Err(HarnessError::Usage(USAGE.to_owned()));
    }
    bench(&repo::toplevel()?, &clock::utc_stamp(clock::now()))
}

/// Writes `.artifacts/bench/<stamp>/bench.json` under `root`.
///
/// # Errors
///
/// Returns [`HarnessError::Config`] when `harness/perf.toml` exists, since the compare with
/// it is not built yet, and [`HarnessError::Environment`] when the folder or the file cannot
/// be written.
pub fn bench(root: &Path, stamp: &str) -> Result<Report, HarnessError> {
    let perf = Path::new("harness").join("perf.toml");
    if root.join(&perf).exists() {
        return Err(HarnessError::Config {
            path: perf,
            line: None,
            message: "bench cannot compare with perf.toml yet; the milestone that adds the \
                      first benchmark builds the compare"
                .to_owned(),
        });
    }
    let shown = Path::new(".artifacts").join("bench").join(stamp);
    let folder = root.join(&shown);
    let path = folder.join("bench.json");
    let environment = |error: std::io::Error| HarnessError::Environment {
        what: format!(
            "cannot write {}: {error}",
            shown.join("bench.json").display()
        ),
        install: "make the .artifacts folder writable".to_owned(),
    };
    std::fs::create_dir_all(&folder).map_err(environment)?;
    std::fs::write(&path, "{\n  \"benchmarks\": []\n}\n").map_err(environment)?;
    Ok(Report {
        lines: vec![
            shown.join("bench.json").display().to_string(),
            "bench: 0 benchmarks".to_owned(),
        ],
        code: ExitCode::Success,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::Fixture;

    #[test]
    fn no_benchmarks_exits_zero() {
        let fixture = Fixture::new("bench_no_benchmarks");
        let report = bench(fixture.root(), "20261128T140501Z").unwrap();
        assert_eq!(report.code, ExitCode::Success);
        assert_eq!(report.lines.last().unwrap(), "bench: 0 benchmarks");
        let path = fixture
            .root()
            .join(".artifacts/bench/20261128T140501Z/bench.json");
        let json: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        assert_eq!(json, serde_json::json!({ "benchmarks": [] }));
    }

    #[test]
    fn perf_file_exits_three() {
        let fixture = Fixture::new("bench_perf_file");
        fixture.write("harness/perf.toml", "version = 1\n");
        match bench(fixture.root(), "20261128T140501Z") {
            Err(error @ HarnessError::Config { .. }) => {
                assert_eq!(error.exit_code(), ExitCode::Config);
                assert_eq!(
                    error.to_string(),
                    "harness/perf.toml: bench cannot compare with perf.toml yet; \
                     the milestone that adds the first benchmark builds the compare"
                );
            }
            other => panic!("expected a config error, got {other:?}"),
        }
        assert!(!fixture.root().join(".artifacts").exists());
    }

    #[test]
    fn rejects_an_argument() {
        match run(&["--all".to_owned()]) {
            Err(HarnessError::Usage(text)) => assert_eq!(text, USAGE),
            other => panic!("expected a usage error, got {other:?}"),
        }
    }
}
