//! `generated-drift` (QM-96.generated, **Proposed**): each file `harness sync` generates equals
//! what it would write now (design D-2). The examined count is the number of generated files;
//! each file that differs is a finding. A project with no `harness/policy.toml` has not set up
//! `harness sync`, and the step is skipped.

use std::path::PathBuf;

use crate::checks::{CheckContext, CheckOutput};
use crate::exit::HarnessError;
use crate::record::Finding;

/// The measure of a finding.
pub const QM: &str = "QM-96.generated";

/// Runs the check.
///
/// # Errors
///
/// Returns the config error of a bad project or policy file.
pub fn run(ctx: &CheckContext<'_>) -> Result<CheckOutput, HarnessError> {
    if !ctx.root.join(crate::policy::FILE).is_file() {
        return Ok(CheckOutput {
            examined: 0,
            findings: Vec::new(),
            skipped: Some("no harness/policy.toml, so harness sync is not set up".to_owned()),
        });
    }
    let outputs = crate::sync::render(ctx.root)?;
    let findings = crate::sync::drift(ctx.root, &outputs)
        .into_iter()
        .map(|path| Finding {
            qm: QM.to_owned(),
            path: Some(PathBuf::from(&path)),
            line: None,
            value: None,
            limit: None,
            message: format!("{path} differs from what `harness sync` writes"),
            fix: "run harness sync, then commit the result".to_owned(),
        })
        .collect();
    Ok(CheckOutput {
        examined: outputs.len() as u64,
        findings,
        skipped: None,
    })
}
