//! Other names for folders, from `tsconfig.json` and what it extends
//! (<https://www.typescriptlang.org/tsconfig/#extends>, `#paths`, `#baseUrl`).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use super::super::import_settings::{below, is_script_config};
use super::super::{Formats, SettingFile};
use crate::engine::ImportAlias;
use crate::engine::answer::{Gap, Reason};

/// The longest chain of files that extend each other. It bounds the recursion.
const CHAIN: usize = 32;
const PATHS: &str = "compilerOptions.paths.";
/// The folder of the first `tsconfig.json`, in one that others extend.
const OWN_FOLDER: &str = "${configDir}";

/// Adds the aliases of each `tsconfig.json` and `jsconfig.json`. When a part of its chain is not
/// there, such as a package that is not installed, the file is a gap, and only what it says by
/// itself counts.
pub(super) fn add(formats: &mut Formats) {
    let packages = formats.manifests.iter().filter_map(|manifest| {
        let name = manifest.name.as_deref()?;
        Some((name, manifest.folder()))
    });
    let mut configs = Configs {
        files: formats
            .settings
            .iter()
            .map(|file| (&*file.path, file))
            .collect(),
        packages: packages.collect(),
        done: HashMap::new(),
    };
    let mut aliases = Vec::new();
    let mut gaps = Vec::new();
    for file in formats
        .settings
        .iter()
        .filter(|file| is_script_config(&file.path))
    {
        let found = configs.of(&file.path, 0).and_then(|own| {
            let own = configs.with_references(file, own)?;
            let missing = own.missing;
            Ok((
                own.aliases(file.path.parent().unwrap_or(Path::new("")))?,
                missing,
            ))
        });
        match found {
            Ok((found, missing)) => {
                aliases.extend(found);
                let reason = missing.map(|_| Reason::PartUnread);
                gaps.extend(reason.map(|reason| Gap::file(&file.path, reason)));
            }
            Err(reason) => gaps.push(Gap::file(&file.path, reason)),
        }
    }
    formats.aliases.append(&mut aliases);
    formats.gaps.append(&mut gaps);
}

/// What one file says about names, together with the files that it extends.
#[derive(Clone, Default)]
struct Config {
    /// The folder of `baseUrl`, below the root.
    base: Option<String>,
    paths: Option<Paths>,
    /// A file that it extends is not there.
    missing: Option<Missing>,
}

/// What a file that is not there can hide.
#[derive(Clone, Copy, PartialEq)]
enum Missing {
    /// `baseUrl` and `paths`.
    All,
    /// Only `paths`: the file stands in a package that is not installed, and a `baseUrl` there
    /// would lead into that package. Or this file has an own `baseUrl`.
    Paths,
}

#[derive(Clone, PartialEq)]
struct Paths {
    /// The folder of the file that has them.
    folder: PathBuf,
    names: Vec<(String, Vec<String>)>,
}

struct Configs<'a> {
    files: HashMap<&'a Path, &'a SettingFile>,
    packages: HashMap<&'a str, &'a Path>,
    /// Each file is read once. One that is still open extends itself, which is an error.
    done: HashMap<PathBuf, Result<Config, Reason>>,
}

impl Configs<'_> {
    fn of(&mut self, path: &Path, depth: usize) -> Result<Config, Reason> {
        if let Some(done) = self.done.get(path) {
            return done.clone();
        }
        if depth > CHAIN {
            return Err(Reason::TooDeep);
        }
        self.done.insert(path.to_owned(), Err(Reason::UnknownForm));
        let config = self.read(path, depth);
        self.done.insert(path.to_owned(), config.clone());
        config
    }

    fn read(&mut self, path: &Path, depth: usize) -> Result<Config, Reason> {
        let file = *self.files.get(path).ok_or(Reason::PartUnread)?;
        let folder = path.parent().unwrap_or(Path::new(""));
        let mut config = Config::default();
        for entry in &file.entries {
            if entry.name == "extends" || entry.name.starts_with("extends.") {
                if entry.value.reveal() == "[]" {
                    continue;
                }
                let written = entry.value.reveal();
                let Some(other) = self.extended(folder, written) else {
                    let is_package = !written.starts_with(['.', '/']);
                    config.missing = Some(match config.missing {
                        None | Some(Missing::Paths) if is_package => Missing::Paths,
                        _ => Missing::All,
                    });
                    continue;
                };
                let other = self.of(&other, depth + 1)?;
                config.base = other.base.or(config.base);
                config.paths = other.paths.or(config.paths);
                config.missing = other.missing.or(config.missing);
            }
        }
        let mut names: Option<Vec<(String, Vec<String>)>> = None;
        for entry in &file.entries {
            let value = entry.value.reveal();
            if entry.name == "compilerOptions.baseUrl" {
                let value = value.replace(OWN_FOLDER, ".");
                config.base = Some(below(folder, &value).ok_or(Reason::UnknownForm)?);
                config.missing = config.missing.map(|_| Missing::Paths);
            } else if entry.name == "compilerOptions.paths" {
                // `{}` takes away what the other file has.
                names = Some(Vec::new());
            } else if let Some(name) = entry.name.strip_prefix(PATHS) {
                let names = names.get_or_insert_default();
                if value == "[]" {
                    names.push((name.to_owned(), Vec::new()));
                    continue;
                }
                // A name can hold dots, and its paths have numbers.
                let (name, _) = name.rsplit_once('.').ok_or(Reason::UnknownForm)?;
                match names.last_mut().filter(|(last, _)| last == name) {
                    Some((_, targets)) => targets.push(value.to_owned()),
                    None => names.push((name.to_owned(), vec![value.to_owned()])),
                }
            }
        }
        if let Some(names) = names {
            let folder = folder.to_owned();
            config.paths = Some(Paths { folder, names });
        }
        Ok(config)
    }

    /// The file that `extends` means: a path, or a file of a package.
    fn extended(&self, folder: &Path, written: &str) -> Option<PathBuf> {
        let own = if written.starts_with('.') {
            below(folder, written)?
        } else {
            let slash = written.match_indices('/').map(|(at, _)| at);
            let end = slash
                .chain([written.len()])
                .nth(usize::from(written.starts_with('@')))?;
            let package = self.packages.get(&written[..end])?;
            match written[end..].trim_start_matches('/') {
                "" => below(package, "tsconfig.json")?,
                rest => below(package, rest)?,
            }
        };
        let candidates = [PathBuf::from(&own), PathBuf::from(format!("{own}.json"))];
        let mut candidates = candidates.into_iter();
        candidates.find(|path| self.files.contains_key(path.as_path()))
    }

    /// A file without own names can hand its folder on to others beside it, such as
    /// `tsconfig.app.json`. Which of them holds for a file is not clear when they differ.
    fn with_references(&mut self, file: &SettingFile, own: Config) -> Result<Config, Reason> {
        if own.base.is_some() || own.paths.is_some() || own.missing.is_some() {
            return Ok(own);
        }
        let folder = file.path.parent().unwrap_or(Path::new(""));
        let mut found: Option<Config> = None;
        for entry in &file.entries {
            let inner = entry.name.strip_prefix("references.");
            let is_path = inner.is_some_and(|name| name.strip_suffix(".path").is_some());
            let path = is_path
                .then(|| below(folder, entry.value.reveal()))
                .flatten();
            let path = path.map(PathBuf::from).filter(|path| {
                path.parent() == Some(folder) && self.files.contains_key(path.as_path())
            });
            let Some(path) = path else {
                continue;
            };
            let other = self.of(&path, 1)?;
            if other.base.is_none() && other.paths.is_none() && other.missing.is_none() {
                continue;
            }
            let is_same = |kept: &Config| kept.base == other.base && kept.paths_equal(&other);
            if found.as_ref().is_some_and(|kept| !is_same(kept)) {
                return Err(Reason::UnclearLink);
            }
            found = Some(other);
        }
        Ok(found.unwrap_or(own))
    }
}

impl Config {
    fn paths_equal(&self, other: &Self) -> bool {
        self.paths == other.paths
    }

    fn aliases(self, folder: &Path) -> Result<Vec<ImportAlias>, Reason> {
        let is_known = match self.missing {
            None => true,
            Some(Missing::Paths) => self.paths.is_some(),
            Some(Missing::All) => false,
        };
        if !is_known {
            return Err(Reason::PartUnread);
        }
        let mut found = Vec::new();
        let mut has_star = false;
        if let Some(paths) = self.paths {
            let around = self.base.as_ref().map_or(paths.folder.as_path(), Path::new);
            for (pattern, targets) in paths.names {
                if pattern.matches('*').count() > 1 {
                    return Err(Reason::UnknownForm);
                }
                has_star |= pattern == "*";
                let targets = targets.iter().filter_map(|target| {
                    let own = target.strip_prefix(OWN_FOLDER);
                    let own = own.map(|rest| below(folder, rest.trim_start_matches('/')));
                    own.unwrap_or_else(|| below(around, target))
                });
                found.push(ImportAlias {
                    folder: folder.to_owned(),
                    targets: targets.collect(),
                    pattern,
                });
            }
        }
        // A name that no pattern fits is looked for in the folder of `baseUrl`, before the
        // packages.
        if let Some(base) = self.base.filter(|_| !has_star) {
            let slash = if base.is_empty() { "" } else { "/" };
            found.push(ImportAlias {
                folder: folder.to_owned(),
                pattern: "*".to_owned(),
                targets: vec![format!("{base}{slash}*")],
            });
        }
        Ok(found)
    }
}
