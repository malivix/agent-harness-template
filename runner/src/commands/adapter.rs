//! `harness adapter`: runs a built-in adapter. It is for steps and skills and not for people, so
//! the help does not list it.

mod mark;

use std::path::Path;

use crate::adapters::{ADAPTERS, Request};
use crate::commands::Report;
use crate::exit::{ExitCode, HarnessError};

/// The usage line.
const USAGE: &str = "usage: harness adapter <name> | harness adapter mark <file>";

/// Runs the adapter that `args` names on the request in `HARNESS_REQUEST`.
///
/// # Errors
///
/// For an unknown name, and the error of the adapter.
pub(super) fn run(args: &[String]) -> Result<Report, HarnessError> {
    match args {
        [name, file] if name == "mark" => mark::run(file),
        [name] => {
            let mut all = ADAPTERS.iter();
            let adapter = all.find(|adapter| adapter.name() == name);
            let adapter = adapter.ok_or_else(|| HarnessError::Usage(USAGE.to_owned()))?;
            let Some(path) = std::env::var_os(Request::VARIABLE) else {
                return Err(HarnessError::Usage(format!(
                    "an adapter answers a step of `harness verify`, which sets {}",
                    Request::VARIABLE
                )));
            };
            let answer = Request::serve(*adapter, Path::new(&path))?;
            Ok(Report {
                messages: vec![crate::message::Message::Data(answer)],
                code: ExitCode::Success,
            })
        }
        _ => Err(HarnessError::Usage(USAGE.to_owned())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wrong_name_and_a_missing_request_are_usage_errors() {
        let code = |args: &[&str]| {
            let args: Vec<String> = args.iter().map(|&arg| arg.to_owned()).collect();
            run(&args).map(|_| ()).map_err(|error| error.exit_code())
        };
        assert_eq!(code(&[]), Err(ExitCode::Usage));
        assert_eq!(code(&["no-such-adapter"]), Err(ExitCode::Usage));
        assert_eq!(code(&["coverage"]), Err(ExitCode::Usage));
        assert_eq!(code(&["mark", "marks.json"]), Err(ExitCode::Environment));
    }
}
