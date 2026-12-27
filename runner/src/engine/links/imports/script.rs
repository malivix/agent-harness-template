//! Imports of TypeScript and JavaScript.

use std::collections::HashMap;

use super::super::super::answer::Reason;
use super::super::super::facts::{FileId, FileRecord, Import, ItemKind, Visibility};
use super::super::super::{ImportAlias, Project, ProjectSettings, Work};
use super::packages::{Family, Named};
use super::places::{ROOT, Spot};
use super::script_files::ScriptFiles;
use super::standard::STANDARD;
use super::{EDGE_STEPS, Found, Tables, Target};

/// Starts of a path that is an address and no file, such as `node:fs`.
const ADDRESSES: [&str; 7] = ["node:", "bun:", "npm:", "jsr:", "http:", "https:", "data:"];

/// The search for the file behind an `import`, `export from` or `require`.
pub(super) struct Script<'a> {
    tables: &'a Tables<'a>,
    /// The aliases of each folder with a `tsconfig.json`.
    aliases: HashMap<u32, Vec<&'a ImportAlias>>,
    /// The files with `declare module "a"`, by the name of the module. TypeScript asks them first.
    declared: HashMap<&'a str, Vec<FileId>>,
    /// Those with a star, such as `*.svg`: what stands before it and behind it, and the file.
    patterns: Vec<(&'a str, &'a str, FileId)>,
}

/// An alias that fits, and what stands for its `*`.
struct Match<'p> {
    alias: &'p ImportAlias,
    star: &'p str,
}

impl<'a> Script<'a> {
    pub(super) fn new(tables: &'a Tables<'a>, settings: &'a ProjectSettings) -> Self {
        let mut aliases: HashMap<u32, Vec<&ImportAlias>> = HashMap::new();
        for alias in &settings.aliases {
            if let Some(folder) = tables.places.folder_at(&alias.folder) {
                aliases.entry(folder).or_default().push(alias);
            }
        }
        let mut declared: HashMap<&str, Vec<FileId>> = HashMap::new();
        let mut patterns = Vec::new();
        for record in tables.project.records() {
            for name in modules(tables.project, record) {
                match name.split_once('*') {
                    Some((before, behind)) => patterns.push((before, behind, record.file)),
                    None => declared.entry(name).or_default().push(record.file),
                }
            }
        }
        Self {
            tables,
            aliases,
            declared,
            patterns,
        }
    }

    /// Puts the files behind an import into `files`.
    pub(super) fn find(
        &self,
        record: &FileRecord,
        import: &Import,
        files: &mut Vec<FileId>,
        work: &Work,
    ) -> Result<Found, Reason> {
        let tables = self.tables;
        let path = tables.project.name(import.path);
        // Up to 30 names are tried for a path.
        work.draw(EDGE_STEPS + path.len() as u64 / 8)?;
        let search = ScriptFiles {
            places: &tables.places,
            packages: &tables.packages,
            is_typed: ScriptFiles::is_typed(record.language, self.name_of(record.file)),
        };
        let folder = tables.places.folder_of(record.file);
        let mut is_inside = is_relative(path);
        let spot = if is_inside {
            search.find(folder, path)
        } else if let Some(own) = self.declared.get(path) {
            work.draw(EDGE_STEPS.saturating_mul(own.len() as u64))?;
            files.extend(own);
            return Ok(Found::Files);
        } else {
            match self.by_name(search, folder, path, work)? {
                Target::Ours(spot) => Some(spot),
                Target::Outside => return Ok(Found::Outside(import.path)),
                Target::Inside => {
                    is_inside = true;
                    None
                }
                Target::Nothing => None,
            }
        };
        let mut is_found =
            spot.is_some_and(|spot| search.push(spot, self.name_of(spot.file), files));
        // `./a?raw` is what a bundler makes of the file.
        if !is_found || path.contains('?') {
            is_found |= self.add_patterns(path, files, work)?;
        }
        Ok(if is_found {
            Found::Files
        } else if is_inside {
            Found::Inside
        } else {
            Found::Nothing
        })
    }

    /// Adds the files with the pattern for `path` that says the most before its star. TypeScript
    /// asks them last
    /// (<https://www.typescriptlang.org/docs/handbook/modules/reference.html#ambient-modules>).
    fn add_patterns(
        &self,
        path: &str,
        files: &mut Vec<FileId>,
        work: &Work,
    ) -> Result<bool, Reason> {
        work.draw(self.patterns.len() as u64)?;
        let fits = |own: &&(&str, &str, FileId)| {
            let rest = path.strip_prefix(own.0);
            rest.is_some_and(|rest| rest.ends_with(own.1))
        };
        let own = self.patterns.iter().filter(fits);
        let Some(most) = own.clone().map(|own| own.0.len()).max() else {
            return Ok(false);
        };
        for (_, _, file) in own.filter(|own| own.0.len() == most) {
            if !files.contains(file) {
                files.push(*file);
            }
        }
        Ok(true)
    }

    fn name_of(&self, file: FileId) -> &str {
        let source = self.tables.project.sources().file(file);
        let name = source.and_then(|source| source.path.file_name()?.to_str());
        name.unwrap_or("")
    }

    /// The file of a path that starts with a name.
    fn by_name(
        &self,
        search: ScriptFiles<'_>,
        folder: u32,
        path: &str,
        work: &Work,
    ) -> Result<Target<Spot>, Reason> {
        let tables = self.tables;
        let (packages, places) = (&tables.packages, &tables.places);
        if ADDRESSES.iter().any(|start| path.starts_with(start)) {
            return Ok(Target::Outside);
        }
        // TypeScript asks `paths` before it looks for packages, and goes on when no target is there.
        let alias = self.alias(folder, path, work)?;
        if let Some(own) = &alias {
            work.draw(EDGE_STEPS.saturating_mul(own.alias.targets.len() as u64))?;
            let mut targets = own.alias.targets.iter();
            let found =
                targets.find_map(|target| search.find(ROOT, &target.replacen('*', own.star, 1)));
            if let Some(spot) = found {
                return Ok(Target::Ours(spot));
            }
            // `null` in `exports` takes the path away.
            if own.alias.targets.is_empty() {
                return Ok(Target::Nothing);
            }
        }
        let Some((name, rest)) = split_package(path) else {
            return Ok(Target::Inside);
        };
        if STANDARD.node.contains(name) {
            return Ok(Target::Outside);
        }
        let package = packages.named(Family::Script, name, folder);
        if package == Named::Several {
            return Ok(Target::Nothing);
        }
        if package != Named::No {
            let root = package.only().and_then(|package| packages.folder(package));
            let spot = root.and_then(|root| match rest {
                "" => search.start(root),
                rest => search.find(root, rest),
            });
            return Ok(spot.map_or(Target::Inside, Target::Ours));
        }
        if packages
            .needs(places, Family::Script, (folder, false), name)
            .is_some()
        {
            return Ok(Target::Outside);
        }
        // By the rules of Node the rest can only be a package, declared or not. It stays a doubt
        // when an alias other than "everything" claims it, when a manifest was not read, or when
        // something of that name stands where a bundler may look: in a folder around the file, up
        // to its package and the root, or in `src` of the package.
        let is_claimed = alias.is_some_and(|own| own.alias.pattern != "*");
        let first = name.split('/').next().unwrap_or(name);
        let own = packages.around(Family::Script, folder);
        let own = own.and_then(|own| packages.folder(own));
        let top = own.unwrap_or(ROOT);
        let around =
            std::iter::successors(Some(folder), |&at| places.above(at).filter(|_| at != top));
        let source = places.below(top, b"src");
        let is_ours = around.chain([ROOT]).chain(source).any(|root| {
            places.below(root, first.as_bytes()).is_some() || search.find(root, first).is_some()
        });
        Ok(
            if is_claimed
                || is_ours
                || packages.has_gaps(Family::Script)
                || packages.has_open_config(places, folder)
            {
                Target::Nothing
            } else {
                Target::Outside
            },
        )
    }

    /// The alias for `path` from the nearest folder that has aliases. "The pattern with the longest
    /// matching prefix before any `*`" wins, and one without a star comes before all
    /// (<https://www.typescriptlang.org/docs/handbook/modules/reference.html#paths>).
    fn alias<'p>(
        &'p self,
        folder: u32,
        path: &'p str,
        work: &Work,
    ) -> Result<Option<Match<'p>>, Reason> {
        if self.aliases.is_empty() {
            return Ok(None);
        }
        let mut next = Some(folder);
        while let Some(at) = next {
            let Some(aliases) = self.aliases.get(&at) else {
                next = self.tables.places.above(at);
                continue;
            };
            work.draw(aliases.len() as u64)?;
            let mut best: Option<(usize, Match<'p>)> = None;
            for &alias in aliases {
                let Some((length, star)) = fits(&alias.pattern, path) else {
                    continue;
                };
                if best.as_ref().is_none_or(|(longest, _)| length > *longest) {
                    best = Some((length, Match { alias, star }));
                }
            }
            return Ok(best.map(|(_, own)| own));
        }
        Ok(None)
    }
}

/// How long the part before the `*` is, and what the `*` stands for.
fn fits<'p>(pattern: &str, path: &'p str) -> Option<(usize, &'p str)> {
    match pattern.split_once('*') {
        Some((start, end)) => {
            let star = path.strip_prefix(start)?.strip_suffix(end)?;
            Some((start.len(), star))
        }
        None => (pattern == path).then_some((usize::MAX, "")),
    }
}

/// The names of the packages that a file declares, without their marks. The reader makes them
/// public, and not those that only add to a package from elsewhere
/// (<https://www.typescriptlang.org/docs/handbook/declaration-merging.html#module-augmentation>).
fn modules<'a>(project: &'a Project, record: &'a FileRecord) -> impl Iterator<Item = &'a str> {
    let modules = record.items.iter().filter(|item| {
        let is_public = item.visibility == Visibility::Public;
        item.kind == ItemKind::Module && item.owner.is_none() && is_public
    });
    modules.filter_map(|item| {
        let name = project.name(item.name);
        let bare = name.trim_matches(['"', '\'']);
        (bare.len() < name.len()).then_some(bare)
    })
}

fn is_relative(path: &str) -> bool {
    matches!(path, "." | "..") || path.starts_with("./") || path.starts_with("../")
}

/// The name of a package, which has two parts after an `@`, and the path in it. `None` for what
/// cannot be one: `/a`, `#a`, `~/a` or `@/a`
/// (<https://docs.npmjs.com/cli/configuring-npm/package-json#name>).
fn split_package(path: &str) -> Option<(&str, &str)> {
    let scope = match path.strip_prefix('@') {
        Some(scoped) => scoped.find('/').filter(|&end| end > 0)? + 2,
        None => 0,
    };
    let end = path[scope..]
        .find('/')
        .map_or(path.len(), |end| scope + end);
    let (name, rest) = path.split_at(end);
    let is_allowed = |sign: char| sign.is_ascii_alphanumeric() || "-_.".contains(sign);
    let mut parts = name.strip_prefix('@').unwrap_or(name).split('/');
    let is_name = parts.all(|part| {
        part.starts_with(|sign: char| sign.is_ascii_alphanumeric()) && part.chars().all(is_allowed)
    });
    is_name.then(|| (name, rest.strip_prefix('/').unwrap_or(rest)))
}
