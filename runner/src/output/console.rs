//! Select the output for one CLI invocation. Library calls do not start a console.
use std::io::{IsTerminal, Write};
use std::path::PathBuf;
use std::sync::OnceLock;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Color {
    Auto,
    Always,
    Never,
}

pub(super) struct Console {
    color: Color,
    actions: bool,
    pub(super) annotate: bool,
    summary: Option<PathBuf>,
}

pub(super) static CONSOLE: OnceLock<Console> = OnceLock::new();

pub(super) fn start(args: &[String]) {
    let actions = std::env::var("GITHUB_ACTIONS").as_deref() == Ok("true");
    let verify = args.first().is_some_and(|s| s == "verify");
    let ci = verify && args.iter().any(|a| a == "--ci") && !args.iter().any(|a| a == "--from-base");
    let summary = (ci && actions)
        .then(|| std::env::var_os("GITHUB_STEP_SUMMARY"))
        .flatten()
        .map(PathBuf::from);
    let mode = args
        .windows(2)
        .find(|pair| pair[0] == "--color")
        .map(|pair| pair[1].as_str());
    let color = match mode.filter(|_| verify) {
        Some("never") => Color::Never,
        Some("always") => Color::Always,
        _ if std::env::var_os("NO_COLOR").is_some() => Color::Never,
        _ => Color::Auto,
    };
    let _installed = CONSOLE.set(Console {
        color,
        actions,
        summary,
        annotate: actions && ci,
    });
}

pub(super) fn safe_line(line: &str) -> std::borrow::Cow<'_, str> {
    if !CONSOLE.get().is_some_and(|c| c.actions) {
        return line.into();
    }
    if line.trim_start().starts_with("::") {
        return format!("  | {}", line.replace("##[", "## [")).into();
    }
    if line.contains("##[") {
        return line.replace("##[", "## [").into();
    }
    line.into()
}

fn color(line: &str) -> String {
    for (word, code) in [("error", 31), ("warning", 33)] {
        if let Some(after) = line.strip_prefix(word)
            && after.starts_with(['[', ':'])
        {
            return format!("\x1b[{code}m{word}\x1b[0m{after}");
        }
    }
    if line.trim_start().starts_with("--> ") {
        return format!("\x1b[1m{line}\x1b[0m");
    }
    line.to_owned()
}

pub(super) fn display(line: &str, stream: &impl IsTerminal) -> String {
    let line = crate::runner_name::rename(line);
    let line = safe_line(&line);
    if CONSOLE.get().is_some_and(|c| c.color != Color::Never) && stream.is_terminal() {
        return color(&line);
    }
    line.into_owned()
}

/// Write plain text as an indented code block. A result cannot open a link or
/// close a fence. GitHub supplies the file, the runner never creates one.
pub(super) fn summary(lines: &[String]) -> std::io::Result<()> {
    let Some(path) = CONSOLE.get().and_then(|c| c.summary.as_ref()) else {
        return Ok(());
    };
    if !path.is_absolute() || !path.symlink_metadata()?.is_file() {
        return Ok(());
    }
    let mut body = String::from("\n### Harness verification\n\n");
    for line in lines {
        body.push_str("    ");
        body.push_str(&crate::runner_name::rename(line));
        body.push('\n');
    }
    std::fs::OpenOptions::new()
        .append(true)
        .open(path)?
        .write_all(body.as_bytes())
}
