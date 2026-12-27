//! The names of signals.

/// The signals that end a program, with the numbers of this system.
const NAMES: [(i32, &str); 14] = [
    (1, "SIGHUP"),
    (2, "SIGINT"),
    (3, "SIGQUIT"),
    (4, "SIGILL"),
    (5, "SIGTRAP"),
    (6, "SIGABRT"),
    (if cfg!(target_os = "linux") { 7 } else { 10 }, "SIGBUS"),
    (8, "SIGFPE"),
    (9, "SIGKILL"),
    (11, "SIGSEGV"),
    (if cfg!(target_os = "linux") { 31 } else { 12 }, "SIGSYS"),
    (13, "SIGPIPE"),
    (14, "SIGALRM"),
    (15, "SIGTERM"),
];

/// `signal 11 (SIGSEGV)`.
pub(crate) fn named(number: i32) -> String {
    match NAMES.iter().find(|(own, _)| *own == number) {
        Some((_, name)) => format!("signal {number} ({name})"),
        None => format!("signal {number}"),
    }
}

/// The signal that a shell means with the exit code `code`: it adds 128 to the number.
pub(crate) fn of_exit_code(code: i32) -> Option<String> {
    let number = code.checked_sub(128)?;
    let is_known = NAMES.iter().any(|(own, _)| *own == number);
    is_known.then(|| named(number))
}

/// The number in a text of Cargo such as `(signal: 6, SIGABRT: process abort signal)`.
pub(super) fn in_text(text: &str) -> Option<i32> {
    let (_, rest) = text.split_once("(signal: ")?;
    let digits = rest.split(|char: char| !char.is_ascii_digit()).next()?;
    digits.parse().ok()
}
