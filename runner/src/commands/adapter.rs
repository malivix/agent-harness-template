//! `harness adapter`: runs a built-in adapter. It is for steps and skills and not for people, so
//! the help does not list it.

mod mark;

use crate::adapters::ADAPTERS;
use crate::commands::Report;
use crate::exit::HarnessError;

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
        [name] if ADAPTERS.iter().any(|adapter| adapter.name() == name) => {
            Err(HarnessError::not_built(&format!("the adapter {name}")))
        }
        _ => Err(HarnessError::Usage(USAGE.to_owned())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::exit::ExitCode;

    #[test]
    fn an_unknown_name_is_a_usage_error_and_a_planned_one_says_so() {
        let code = |args: &[&str]| {
            let args: Vec<String> = args.iter().map(|&arg| arg.to_owned()).collect();
            run(&args).map(|_| ()).map_err(|error| error.exit_code())
        };
        assert_eq!(code(&[]), Err(ExitCode::Usage));
        assert_eq!(code(&["no-such-adapter"]), Err(ExitCode::Usage));
        assert_eq!(code(&["coverage"]), Err(ExitCode::Environment));
        assert_eq!(code(&["mark", "marks.json"]), Err(ExitCode::Environment));
    }
}
