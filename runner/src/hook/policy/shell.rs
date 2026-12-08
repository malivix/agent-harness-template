//! Shell writes of the files that judge agents (review findings 2, 8 and 11).
//!
//! [`crate::policy::argv::commands`] finds the paths a line writes: redirections, writer
//! programs (`cp`, `mv`, `tee`, `dd of=`, `sed -i`, `rm`, git path checkouts, ...), the code of
//! inline interpreters and the patches it applies. This module resolves each path against the
//! command's folder, each `cd` of the line and each `git -C` folder, then meets it with:
//!
//! - the protected-edit floor and hooked path rules of the edit tools (`super::edit_file`);
//! - a recursive reach (`rm -r`, `mv` of a folder) that holds an existing protected file, the
//!   harness root or the trust pins;
//! - the trust pins under `~/.config/harness` and `$XDG_CONFIG_HOME/harness`;
//! - the tag refs under `.git/refs/tags`.
//!
//! A path the shell decides at run time is refused, inline interpreter code that names a
//! protected path is denied, and a patch that cannot be read is denied. **Proposed** (R-62).

use std::path::{Path, PathBuf};

use super::super::reply::Reply;
use super::{Writer, deny, edit_file};
use crate::policy::PROTECTED_EDITS;
use crate::policy::argv::{Judged, Patch, Reach, Write};
use crate::workspace;

/// Reads an environment variable.
pub(super) type Vars<'a> = &'a dyn Fn(&str) -> Option<String>;

/// Paths that hold the trust pins or tag refs, matched on any tail of a path, so that any
/// spelling of the home folder or of the git folder still meets them.
const LEXICAL_FLOOR: &[&str] = &[".config/harness/**", ".config/harness", ".git/refs/tags/**"];

/// What the code of an inline interpreter must not name.
const CODE_FLOOR: &[&str] = &[".config/harness", ".git/refs/tags"];

/// Where a line runs: the command's folder and the harness roots that hold it.
pub(super) struct Place<'a> {
    /// The folder of the command.
    pub cwd: &'a Path,
    /// The harness root of the project, and the workspace root when there is one.
    pub homes: Vec<PathBuf>,
    /// The environment.
    pub vars: Vars<'a>,
    /// The variables the line may set ([`Judged::shadowed`]): a path read with one is
    /// decided when the line runs.
    pub shadowed: &'a [String],
}

/// The denial of the writes, interpreter code and patches of `judged`, or `None`.
pub(super) fn denial(judged: &Judged, place: &Place<'_>) -> Option<Reply> {
    let bases = match bases(place, &judged.dirs) {
        Ok(bases) => bases,
        Err(reply) => return Some(reply),
    };
    for write in &judged.writes {
        if let Some(reply) = write_denial(write, &bases, place) {
            return Some(reply);
        }
    }
    if let Some(reply) = code_denial(&judged.code) {
        return Some(reply);
    }
    for patch in &judged.patches {
        if let Some(reply) = patch_denial(patch, &bases, place) {
            return Some(reply);
        }
    }
    None
}

/// The folders a relative path of the line may be read against: the command's folder, then
/// each `cd` of the line in turn. `cd -` returns to the folder before the last `cd`; with none
/// in the line, or with `OLDPWD` set by the line, it is decided at run time. With `CDPATH` set
/// by the line, so is a `cd` to a relative folder that does not start with `.`.
fn bases(place: &Place<'_>, dirs: &[String]) -> Result<Vec<PathBuf>, Reply> {
    let shadowed = |name: &str| place.shadowed.iter().any(|have| have == name);
    let mut bases = vec![place.cwd.to_path_buf()];
    let mut here = place.cwd.to_path_buf();
    let mut before: Option<PathBuf> = None;
    for dir in dirs {
        let next = if dir == "-" {
            match before.clone() {
                Some(back) if !shadowed("OLDPWD") => back,
                _ => return Err(dynamic(dir)),
            }
        } else {
            let relative = !dir.starts_with(['/', '~', '$', '.']);
            let Some(dir) = expand(dir, place.vars, place.shadowed)
                .filter(|_| !(relative && shadowed("CDPATH")))
            else {
                return Err(dynamic(dir));
            };
            workspace::resolved(&here.join(dir))
        };
        before = Some(std::mem::replace(&mut here, next));
        bases.push(here.clone());
    }
    Ok(bases)
}

/// The refusal of a path the shell decides at run time.
fn dynamic(path: &str) -> Reply {
    deny(
        "dynamic-write",
        &format!(
            "denied: cannot judge the write target `{path}`, which the shell decides at run time; \
             run it with a literal path"
        ),
    )
}

/// `path` with `~`, `$HOME`, `$XDG_CONFIG_HOME` and `$TMPDIR` expanded, or `None` when another
/// expansion is left. A variable the line may set (`shadowed`) is left, so a path read with it
/// is `None`; the default of `XDG_CONFIG_HOME` follows `HOME`.
fn expand(path: &str, vars: Vars<'_>, shadowed: &[String]) -> Option<String> {
    let set = |name: &str| shadowed.iter().any(|have| have == name);
    if set("HOME") && (path == "~" || path.starts_with("~/")) {
        return None;
    }
    let home = vars("HOME").unwrap_or_default();
    let config = vars("XDG_CONFIG_HOME")
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| format!("{home}/.config"));
    let temp = vars("TMPDIR")
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "/tmp".to_owned());
    let mut out = if path == "~" {
        home.clone()
    } else if let Some(rest) = path.strip_prefix("~/") {
        format!("{home}/{rest}")
    } else {
        path.to_owned()
    };
    for (name, value) in [
        ("HOME", &home),
        ("XDG_CONFIG_HOME", &config),
        ("TMPDIR", &temp),
    ] {
        let follows_home = name == "XDG_CONFIG_HOME" && set("HOME");
        if set(name) || follows_home {
            continue;
        }
        out = out.replace(&format!("${{{name}}}"), value);
        out = replace_variable(&out, name, value);
    }
    let left = out.contains('$') || out.contains('`') || out.starts_with('~');
    (!left).then_some(out)
}

/// `text` with each `$name` that is not the start of a longer name (`$HOMEX`) replaced by
/// `value`.
fn replace_variable(text: &str, name: &str, value: &str) -> String {
    let pattern = format!("${name}");
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find(&pattern) {
        let after = &rest[at + pattern.len()..];
        out.push_str(&rest[..at]);
        if after.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_') {
            out.push_str(&pattern);
        } else {
            out.push_str(value);
        }
        rest = after;
    }
    out.push_str(rest);
    out
}

/// The denial of one write.
fn write_denial(write: &Write, bases: &[PathBuf], place: &Place<'_>) -> Option<Reply> {
    let bare = write.dynamic == crate::policy::argv::Dyn::Bare;
    let Some(path) = expand(&write.path, place.vars, place.shadowed)
        .filter(|path| !(bare && path.contains('{')))
    else {
        return Some(dynamic(&write.path));
    };
    if let Some(reply) = lexical_denial(&path) {
        return Some(reply);
    }
    let mut folders = bases.to_vec();
    for base in bases {
        for dir in &write.dirs {
            let Some(dir) = expand(dir, place.vars, place.shadowed) else {
                return Some(dynamic(dir));
            };
            folders.push(workspace::resolved(&base.join(dir)));
        }
    }
    let globbed = path.contains(['*', '?', '[']);
    for folder in &folders {
        let reply = if globbed {
            glob_denial(folder, &path, write.reach)
        } else {
            path_denial(
                &workspace::resolved(&folder.join(&path)),
                write.reach,
                place,
            )
        };
        if reply.is_some() {
            return reply;
        }
    }
    None
}

/// The denial of a path whose tail, as written, is a trust pin or a tag ref.
fn lexical_denial(path: &str) -> Option<Reply> {
    let lowered = path.to_lowercase().replace('\\', "/");
    let parts: Vec<&str> = lowered
        .split('/')
        .filter(|part| !matches!(*part, "" | "." | ".."))
        .collect();
    (0..parts.len()).find_map(|start| {
        let tail = parts.get(start..)?.join("/");
        LEXICAL_FLOOR
            .iter()
            .map(|glob| glob.trim_start_matches('/').to_lowercase())
            .find(|glob| crate::walk::glob_matches(glob, &tail))
            .map(|glob| protected(path, &glob))
    })
}

/// The denial of a write of `path`, which matches the protected `glob`.
fn protected(path: &str, glob: &str) -> Reply {
    deny(
        "protected-edit",
        &format!(
            "denied: the command writes {path}, which matches {glob}, a file that judges agents \
             (T3, design D-7); only the owner changes it"
        ),
    )
}

/// The denial of a write of the absolute, resolved path `full`.
fn path_denial(full: &Path, reach: Reach, place: &Place<'_>) -> Option<Reply> {
    if let Some(reply) = config_denial(full, reach, place.vars) {
        return Some(reply);
    }
    if let Some(reply) = edit_file(full, Writer::Shell) {
        return Some(reply);
    }
    match reach {
        Reach::File => None,
        Reach::Tree => tree_denial(full, &place.homes),
    }
}

/// The denial of a recursive write of `full` that holds a harness root or an existing
/// protected path.
fn tree_denial(full: &Path, homes: &[PathBuf]) -> Option<Reply> {
    let shown = full.display().to_string();
    if homes.iter().any(|home| home.starts_with(full)) {
        return Some(protected(&shown, "the harness root"));
    }
    let mut roots: Vec<PathBuf> = homes.to_vec();
    roots.extend(crate::repo::harness_root(full));
    roots.extend(full.parent().and_then(workspace::outer_root));
    for home in roots.iter().map(|home| crate::real_path::canonical(home)) {
        let Ok(relative) = full.strip_prefix(&home) else {
            continue;
        };
        let relative = relative.to_string_lossy().to_lowercase();
        for glob in PROTECTED_EDITS {
            let literal = literal(glob);
            let inside = relative.is_empty()
                || literal == relative
                || literal.starts_with(&format!("{relative}/"));
            if inside && home.join(&literal).exists() {
                return Some(protected(&shown, glob));
            }
        }
    }
    None
}

/// The literal folder or file a protected glob starts with, without its leading `/`.
fn literal(glob: &str) -> String {
    glob.trim_start_matches('/')
        .trim_end_matches("/**")
        .to_lowercase()
}

/// The denial of a write of the glob `path` read against `folder`: a glob that may name a
/// protected path, or a folder that holds one when it reaches recursively.
fn glob_denial(folder: &Path, path: &str, reach: Reach) -> Option<Reply> {
    let cut = path.find(['*', '?', '[']).unwrap_or(path.len());
    let split = path.get(..cut).and_then(|head| head.rfind('/'));
    let (dir, rest) = split.map_or(("", path), |at| (&path[..at], &path[at + 1..]));
    let full = workspace::resolved(&folder.join(dir));
    let home = crate::repo::harness_root(&full).map(|home| crate::real_path::canonical(&home))?;
    let relative = full
        .strip_prefix(&home)
        .ok()?
        .to_string_lossy()
        .to_lowercase();
    let pattern = squared(&rest.to_lowercase());
    let pattern = if relative.is_empty() {
        pattern
    } else {
        format!("{relative}/{pattern}")
    };
    PROTECTED_EDITS.iter().find_map(|glob| {
        let literal = literal(glob);
        let depth = literal.split('/').count();
        let head: Vec<&str> = pattern.split('/').take(depth).collect();
        let under = glob.ends_with("/**")
            && pattern.split('/').count() > depth
            && crate::walk::glob_matches(&head.join("/"), &literal);
        let inside = under
            || (!relative.is_empty()
                && (literal == relative || relative.starts_with(&format!("{literal}/"))));
        let mut names = vec![literal.clone()];
        if reach == Reach::Tree || glob.ends_with("/**") {
            let parts: Vec<&str> = literal.split('/').collect();
            names.extend((1..parts.len()).map(|end| parts[..end].join("/")));
        }
        let hit = inside
            || names
                .iter()
                .any(|name| crate::walk::glob_matches(&pattern, name));
        hit.then(|| protected(path, glob))
    })
}

/// `pattern` with each `[...]` set as `?`, which matches more: the glob matcher has no sets.
fn squared(pattern: &str) -> String {
    let mut out = String::new();
    let mut set = false;
    for character in pattern.chars() {
        match (set, character) {
            (false, '[') => {
                set = true;
                out.push('?');
            }
            (true, ']') => set = false,
            (true, _) => {}
            (false, other) => out.push(other),
        }
    }
    out
}

/// The trust pins: `~/.config/harness` and `$XDG_CONFIG_HOME/harness`.
fn config_homes(vars: Vars<'_>) -> Vec<PathBuf> {
    let mut homes: Vec<PathBuf> = vars("HOME")
        .filter(|home| !home.is_empty())
        .map(|home| Path::new(&home).join(".config/harness"))
        .into_iter()
        .collect();
    homes.extend(
        vars("XDG_CONFIG_HOME")
            .filter(|config| !config.is_empty())
            .map(|config| Path::new(&config).join("harness")),
    );
    let real: Vec<PathBuf> = homes.iter().map(|home| workspace::resolved(home)).collect();
    homes.extend(real);
    homes
}

/// The denial of a write of `full` in the trust pins, or of a recursive write that holds them.
pub(super) fn config_denial(full: &Path, reach: Reach, vars: Vars<'_>) -> Option<Reply> {
    let shown = full.display().to_string();
    if let Some(reply) = lexical_denial(&shown) {
        return Some(reply);
    }
    config_homes(vars).iter().find_map(|home| {
        let hit = full.starts_with(home) || (reach == Reach::Tree && home.starts_with(full));
        hit.then(|| {
            deny(
                "protected-edit",
                &format!(
                    "denied: {shown} is in {}, the trust pins of harness; only the owner \
                     changes them",
                    home.display()
                ),
            )
        })
    })
}

/// The denial of inline interpreter code that names a protected path.
fn code_denial(code: &[String]) -> Option<Reply> {
    code.iter().find_map(|text| {
        let lowered = text.to_lowercase();
        let names = PROTECTED_EDITS.iter().map(|glob| literal(glob));
        names
            .chain(CODE_FLOOR.iter().map(|name| (*name).to_owned()))
            .find(|name| lowered.contains(name.as_str()))
            .map(|name| {
                deny(
                    "protected-edit",
                    &format!(
                        "denied: inline interpreter code names {name}, a file that judges \
                         agents (T3, design D-7); the hook cannot tell a read from a write there"
                    ),
                )
            })
    })
}

/// The denial of a patch that writes a protected path, or that cannot be read.
fn patch_denial(patch: &Patch, bases: &[PathBuf], place: &Place<'_>) -> Option<Reply> {
    let text = match patch {
        Patch::Text(text) => text.clone(),
        Patch::File(file) => {
            let Some(file) = expand(file, place.vars, place.shadowed) else {
                return Some(dynamic(file));
            };
            let read = bases.iter().find_map(|base| {
                std::fs::read_to_string(workspace::resolved(&base.join(&file))).ok()
            });
            let Some(text) = read else {
                return Some(deny(
                    "patch-unread",
                    &format!(
                        "denied: cannot read the patch {file} to judge the files it writes; \
                         apply it from a readable file"
                    ),
                ));
            };
            text
        }
    };
    patch_paths(&text).into_iter().find_map(|path| {
        let write = Write {
            path,
            reach: Reach::File,
            dynamic: crate::policy::argv::Dyn::Static,
            dirs: Vec::new(),
        };
        write_denial(&write, bases, place)
    })
}

/// The paths a unified or git patch names, with and without the `a/` and `b/` prefixes.
fn patch_paths(text: &str) -> Vec<String> {
    let mut paths = Vec::new();
    for line in text.lines() {
        let named: Vec<&str> = if let Some(rest) = line.strip_prefix("diff --git ") {
            rest.split_whitespace().collect()
        } else {
            [
                "--- ",
                "+++ ",
                "rename from ",
                "rename to ",
                "copy from ",
                "copy to ",
                "*** ",
            ]
            .iter()
            .find_map(|head| line.strip_prefix(head))
            .and_then(|rest| rest.split('\t').next())
            .map(str::trim)
            .into_iter()
            .collect()
        };
        for path in named.into_iter().filter(|path| *path != "/dev/null") {
            paths.push(path.to_owned());
            if let Some(bare) = path.strip_prefix("a/").or_else(|| path.strip_prefix("b/")) {
                paths.push(bare.to_owned());
            }
        }
    }
    paths
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vars(name: &str) -> Option<String> {
        match name {
            "HOME" => Some("/home/u".to_owned()),
            "XDG_CONFIG_HOME" => Some("/cfg".to_owned()),
            _ => None,
        }
    }

    #[test]
    fn expands_the_home_and_config_and_refuses_the_rest() {
        assert_eq!(expand("~/x", &vars, &[]).as_deref(), Some("/home/u/x"));
        assert_eq!(
            expand("${HOME}/x", &vars, &[]).as_deref(),
            Some("/home/u/x")
        );
        assert_eq!(
            expand("$XDG_CONFIG_HOME/h", &vars, &[]).as_deref(),
            Some("/cfg/h")
        );
        assert_eq!(expand("$TMPDIR/o", &vars, &[]).as_deref(), Some("/tmp/o"));
        assert_eq!(expand("$OUT", &vars, &[]), None);
        assert_eq!(expand("`pwd`/x", &vars, &[]), None);
        assert_eq!(expand("~other/x", &vars, &[]), None);
        assert_eq!(expand("$HOMEX/x", &vars, &[]), None);
        let home = ["HOME".to_owned()];
        assert_eq!(expand("~", &vars, &home), None);
        assert_eq!(expand("$HOME/x", &vars, &home), None);
        assert_eq!(expand("$XDG_CONFIG_HOME/h", &vars, &home), None);
        assert_eq!(expand("$TMPDIR/o", &vars, &home).as_deref(), Some("/tmp/o"));
    }

    #[test]
    fn a_tail_of_a_path_meets_the_floor() {
        for path in [
            "a/.config/harness/trust/x.toml",
            "~/.Config/harness",
            ".git/refs/tags/v1",
            "../repo/.git/refs/tags/v1",
        ] {
            assert!(lexical_denial(path).is_some(), "{path}");
        }
        for path in [
            "notes.md",
            "harness/policy.toml",
            ".config/other",
            ".git/refs/heads/x",
        ] {
            assert!(lexical_denial(path).is_none(), "{path}");
        }
    }

    #[test]
    fn a_patch_names_its_paths() {
        let text = "diff --git a/x b/harness/policy.toml\nrename to .githooks/y\n--- /dev/null\n";
        assert_eq!(
            patch_paths(text),
            [
                "a/x",
                "x",
                "b/harness/policy.toml",
                "harness/policy.toml",
                ".githooks/y"
            ]
        );
    }

    #[test]
    fn a_set_becomes_one_character() {
        assert_eq!(squared("p[ao]licy.*"), "p?licy.*");
    }

    #[test]
    fn code_that_names_a_judging_file_is_denied() {
        assert!(code_denial(&["open('HARNESS/policy.toml','w')".to_owned()]).is_some());
        assert!(code_denial(&["print(1)".to_owned()]).is_none());
    }
}
