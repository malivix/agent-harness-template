//! The files that an unread manifest points to: `-r deps.txt`, `file = ["deps.txt"]`, or what
//! `setup.py` opens and imports. The manifest can stand as it was while they name other packages.

use std::borrow::Cow;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::ffi::OsStr;
use std::path::{Component, Path, PathBuf};

use crate::engine::answer::Reason;
use crate::engine::facts::{PathClass, SideSet, SourceFile, SourceLanguage};
use crate::formats::FormatKind;
use crate::measures::View;
use crate::measures::meaning::is_same_at;
use crate::measures::word_list::words_of;

/// Starts of the names of texts for people. `setup.py` reads them for its description, and they
/// name no packages.
const SPOKEN: [&str; 11] = [
    "AUTHORS",
    "CHANGE",
    "CONTRIBUTORS",
    "COPYING",
    "HISTORY",
    "LICEN",
    "MANIFEST",
    "NEWS",
    "NOTICE",
    "README",
    "TODO",
];

/// Endings of settings. A manifest names them for other tools.
const SETTINGS: [&str; 8] = ["cfg", "ini", "json", "jsonc", "lock", "toml", "yaml", "yml"];

/// The most links on the way to a file, as the system has it.
const LINKS: usize = 40;

/// What a change did to the names in some files.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Shift {
    /// They name the same.
    #[default]
    Same,
    /// A list names something more.
    More,
    /// A name is gone, or a program is another one.
    Other,
}

/// The files behind the manifests, each looked at once.
pub(super) struct Behind<'v, 'a> {
    view: &'v View<'a>,
    /// The versions of each file. Filled with the first question.
    versions: Option<HashMap<&'a Path, Vec<&'a SourceFile>>>,
    /// Where each file leads to.
    targets: HashMap<&'a Path, Vec<&'a Path>>,
    shifts: HashMap<(&'a Path, usize), Shift>,
    /// The lists that changed since a merge base and that no program has to name.
    lists: HashMap<usize, Vec<&'a Path>>,
}

impl<'v, 'a> Behind<'v, 'a> {
    pub(super) fn new(view: &'v View<'a>) -> Self {
        Self {
            view,
            versions: None,
            targets: HashMap::new(),
            shifts: HashMap::new(),
            lists: HashMap::new(),
        }
    }

    /// What happened since the merge base at the position `at` to the files that `manifest` leads to,
    /// also over others. A change of the manifest itself is a question of its own.
    pub(super) fn shift(&mut self, manifest: &Path, at: usize) -> Result<Shift, Reason> {
        let Some((&start, _)) = self.versions().get_key_value(manifest) else {
            return Ok(Shift::Same);
        };
        let mut seen: HashSet<&Path> = HashSet::from([start]);
        let mut open = vec![start];
        let mut shift = Shift::Same;
        while let Some(path) = open.pop() {
            self.view.work().draw(1)?;
            if path != start {
                shift = shift.max(self.shift_of(path, at)?);
            }
            for target in self.targets(path)? {
                if seen.insert(target) {
                    open.push(target);
                }
            }
        }
        if start.file_name().is_some_and(|name| name == "setup.py") {
            shift = shift.max(self.shift_below(start, &seen, at)?);
        }
        Ok(shift)
    }

    fn versions(&mut self) -> &HashMap<&'a Path, Vec<&'a SourceFile>> {
        self.versions.get_or_insert_with(|| {
            let mut all: HashMap<&Path, Vec<&SourceFile>> = HashMap::new();
            for file in &self.view.sources().files {
                all.entry(&file.path).or_default().push(file);
            }
            all
        })
    }

    /// The version of a file on one side.
    fn version(&mut self, path: &Path, side: SideSet) -> Option<&'a SourceFile> {
        let all = self.versions().get(path)?;
        all.iter().copied().find(|file| file.side.has(side))
    }

    fn text(&self, file: &SourceFile) -> Result<Option<String>, Reason> {
        self.view.work().draw(1 + file.size / 8)?;
        let mut bytes = Vec::new();
        let is_read = !file.look.is_link() && self.view.bytes().read(file, &mut bytes).is_ok();
        Ok(is_read.then(|| String::from_utf8(bytes).ok()).flatten())
    }

    /// What the change did to one file.
    fn shift_of(&mut self, path: &'a Path, at: usize) -> Result<Shift, Reason> {
        if let Some(known) = self.shifts.get(&(path, at)) {
            return Ok(*known);
        }
        let now = self.version(path, SideSet::HEAD);
        let old = self.version(path, SideSet::base(at));
        let shift = if now.is_some_and(|file| is_same_at(file, at)) {
            Shift::Same
        } else {
            let mut names = [Vec::new(), Vec::new()];
            let mut is_known = now.is_some();
            for (file, words) in [old, now].into_iter().zip(&mut names) {
                if let Some(file) = file {
                    let text = self.text(file)?;
                    is_known &= text.is_some();
                    words.extend(
                        text.iter()
                            .flat_map(|text| names_in(text))
                            .map(str::to_owned),
                    );
                }
            }
            let [before, after] = names;
            // In a program the same names can say something else in another order.
            let is_same = before == after;
            let [before, after] = [before, after].map(BTreeSet::from_iter);
            if is_known && (is_same || (before == after && !is_program(path))) {
                Shift::Same
            } else if is_known && before.is_subset(&after) && !is_program(path) {
                Shift::More
            } else {
                Shift::Other
            }
        };
        self.shifts.insert((path, at), shift);
        Ok(shift)
    }

    /// The files that stand in the text of `from`. A list that has a reader of its own is none: its
    /// names are compared where all lists are.
    fn targets(&mut self, from: &'a Path) -> Result<Vec<&'a Path>, Reason> {
        if let Some(known) = self.targets.get(from) {
            return Ok(known.clone());
        }
        let folder = from.parent().unwrap_or(Path::new(""));
        let mut found: BTreeSet<&Path> = BTreeSet::new();
        if let Some(target) = self.link(from) {
            if let Some(place) = below(folder, &target) {
                found.extend(self.at(place)?);
            }
            found.retain(|path| *path != from && !has_reader(path));
            let found: Vec<&Path> = found.into_iter().collect();
            self.targets.insert(from, found.clone());
            return Ok(found);
        }
        let file = self
            .versions()
            .get(from)
            .and_then(|all| all.first().copied());
        let text = file.map(|file| self.text(file)).transpose()?.flatten();
        let text = text.unwrap_or_default();
        let imports = if is_program(from) {
            imports_in(&text)
        } else {
            Vec::new()
        };
        let named = paths_in(&text).map(|path| (Cow::Borrowed(path), false));
        let imports = imports.into_iter().map(|path| (Cow::Owned(path), true));
        for (written, is_import) in named.chain(imports) {
            self.view.work().draw(1)?;
            let Some(place) = below(folder, Path::new(&*written)) else {
                continue;
            };
            let known = self.at(place)?;
            found.extend(known.into_iter().filter(|path| {
                *path != from && !has_reader(path) && (is_import || is_named_by(from, path))
            }));
        }
        let found: Vec<&Path> = found.into_iter().collect();
        self.targets.insert(from, found.clone());
        Ok(found)
    }

    /// The file at `place`, and each link to a folder on the way to it.
    fn at(&mut self, mut place: PathBuf) -> Result<Vec<&'a Path>, Reason> {
        let mut found = Vec::new();
        for _ in 0..LINKS {
            self.view.work().draw(1)?;
            let versions = self.versions();
            let known = place.ancestors().find_map(|path| {
                let (path, _) = versions.get_key_value(path)?;
                Some(*path)
            });
            let Some(known) = known else {
                break;
            };
            let rest = place.strip_prefix(known).unwrap_or(Path::new(""));
            if rest.as_os_str().is_empty() {
                found.push(known);
                break;
            }
            let folder = known.parent().unwrap_or(Path::new(""));
            let target = self.link(known).and_then(|target| below(folder, &target));
            let Some(target) = target else {
                break;
            };
            found.push(known);
            place = target.join(rest);
        }
        Ok(found)
    }

    /// Where the link at `path` leads to, as it is written there.
    fn link(&mut self, path: &Path) -> Option<PathBuf> {
        let file = self.version(path, SideSet::HEAD)?;
        let root = &self.view.sources().root;
        let is_link = file.look.is_link();
        is_link.then(|| root.join(path).read_link().ok()).flatten()
    }

    /// `setup.py` can put a path together while it runs. So each changed list below it may be one that
    /// it reads. Code counts only when it is named: nearly every change touches some.
    fn shift_below(
        &mut self,
        program: &Path,
        seen: &HashSet<&Path>,
        at: usize,
    ) -> Result<Shift, Reason> {
        let folder = program.parent().unwrap_or(Path::new(""));
        let mut shift = Shift::Same;
        for path in self.changed_lists(at)? {
            self.view.work().draw(1)?;
            if path.starts_with(folder) && !seen.contains(path) {
                shift = shift.max(self.shift_of(path, at)?);
            }
        }
        Ok(shift)
    }

    fn changed_lists(&mut self, at: usize) -> Result<Vec<&'a Path>, Reason> {
        if let Some(known) = self.lists.get(&at) {
            return Ok(known.clone());
        }
        let files = &self.view.sources().files;
        self.view.work().draw(files.len() as u64)?;
        let lists = files.iter().filter(|file| {
            let path = &*file.path;
            let is_list = path
                .extension()
                .is_some_and(|own| own == "txt" || own == "in");
            let is_of_tests = matches!(
                file.class,
                PathClass::Test | PathClass::Vendored | PathClass::Generated
            );
            is_list
                && !is_same_at(file, at)
                && !is_of_tests
                && !path.iter().any(|own| own == "doc" || own == "docs")
                && !path.ends_with("CMakeLists.txt")
                && !has_reader(path)
                && !is_spoken(path)
        });
        let lists: BTreeSet<&Path> = lists.map(|file| &*file.path).collect();
        let lists: Vec<&Path> = lists.into_iter().collect();
        self.lists.insert(at, lists.clone());
        Ok(lists)
    }
}

fn is_program(path: &Path) -> bool {
    SourceLanguage::of(path) == Some(SourceLanguage::Python)
}

fn has_reader(path: &Path) -> bool {
    matches!(
        FormatKind::of(path),
        Some(FormatKind::Manifest | FormatKind::Lock)
    )
}

fn is_spoken(path: &Path) -> bool {
    let stem = path.file_stem().and_then(|stem| stem.to_str());
    let stem = stem.unwrap_or_default().to_ascii_uppercase();
    let is_text = path
        .extension()
        .is_some_and(|own| own == "md" || own == "rst" || own == "markdown");
    is_text || SPOKEN.iter().any(|start| stem.starts_with(start))
}

/// Whether the name of the file `to` in `from` can say that packages stand there.
fn is_named_by(from: &Path, to: &Path) -> bool {
    let ending = |path: &Path| path.extension().map(OsStr::to_ascii_lowercase);
    let is_setting = ending(to).is_some_and(|own| SETTINGS.iter().any(|name| own == *name));
    let is_code = SourceLanguage::of(to).is_some();
    // `"importMap": "./imports.json"` of Deno.
    let is_json = |path: &Path| ending(path).is_some_and(|own| own == "json" || own == "jsonc");
    let is_map = is_json(from) && is_json(to);
    !is_spoken(to) && (is_program(from) || is_map || !(is_setting || is_code))
}

/// `path` as it is written in a file of `folder`. `None` when it leaves the project.
fn below(folder: &Path, path: &Path) -> Option<PathBuf> {
    let mut whole = folder.to_path_buf();
    for part in path.components() {
        match part {
            Component::Normal(name) => whole.push(name),
            Component::CurDir => {}
            Component::ParentDir => {
                if !whole.pop() {
                    return None;
                }
            }
            Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    Some(whole)
}

/// The lines without comments.
fn lines_of(text: &str) -> impl Iterator<Item = &str> {
    text.lines().map(|line| {
        let mut signs = line.match_indices('#').map(|(at, _)| at);
        let end = signs.find(|&at| line[..at].is_empty() || line[..at].ends_with([' ', '\t']));
        &line[..end.unwrap_or(line.len())]
    })
}

/// Each word that can be the name of a package. A version and a hash are none, so a list with other
/// versions names the same.
fn names_in(text: &str) -> impl Iterator<Item = &str> {
    let is_part = |sign: char| sign.is_alphanumeric() || matches!(sign, '_' | '-' | '.');
    let words = lines_of(text).flat_map(move |line| line.split(move |sign| !is_part(sign)));
    let words = words.map(|word| word.trim_start_matches('-'));
    words.filter(|word| {
        let is_hash = word.len() >= 32 && word.bytes().all(|byte| byte.is_ascii_hexdigit());
        word.starts_with(|sign: char| sign.is_alphanumeric() || sign == '_')
            && !is_hash
            && !is_number(word)
    })
}

/// The words in a version, and the letters in a number.
#[rustfmt::skip]
const OF_VERSIONS: &[&str] = &[
    "a", "alpha", "b", "beta", "c", "dev", "e", "final", "post", "pre", "preview", "r", "rc", "rev",
    "v", "x",
];

/// True for `2.0rc1` and `0x1F`, but not for the package `3to2`.
fn is_number(word: &str) -> bool {
    let is_digit = |sign: char| sign.is_ascii_digit();
    if !word.starts_with(is_digit) {
        return false;
    }
    let mut letters = word.split(|sign: char| !sign.is_alphabetic());
    word.starts_with("0x")
        || letters.all(|own| own.is_empty() || OF_VERSIONS.contains(&&*own.to_ascii_lowercase()))
}

/// Each word that can be a path. Whether a file stands there is open.
fn paths_in(text: &str) -> impl Iterator<Item = &str> {
    let is_end = |sign: char| sign.is_whitespace() || "'\"`,;:=()[]{}<>".contains(sign);
    let words = lines_of(text).flat_map(move |line| line.split(is_end));
    // Pip takes `-rdeps.txt` too.
    let words = words.map(|word| {
        let short = ["-r", "-c"].iter().find_map(|mark| word.strip_prefix(mark));
        short.unwrap_or(word)
    });
    words.filter(|word| !word.is_empty())
}

/// The files that the imports of a program may lead to. An import that only asks for the version of
/// the package says nothing about others.
fn imports_in(text: &str) -> Vec<String> {
    let text = lines_of(text).collect::<Vec<_>>().join("\n");
    // A line that ends so goes on with the next one.
    let text = text.replace("\\\n", " ");
    let mut modules: Vec<String> = called_in(&text).map(str::to_owned).collect();
    // Those of `import a`. What they are asked for stands elsewhere.
    let mut whole = Vec::new();
    let mut lines = text.lines();
    while let Some(line) = lines.next() {
        // `try: from a import b; import c` are two of them.
        for part in line.split([';', ':']).map(str::trim) {
            if let Some((module, first)) = from_import(part) {
                let brought = goes_on(first, &mut lines);
                let brought: Vec<&str> = first_words(&brought).collect();
                if brought.is_empty() || !brought.iter().all(|name| is_version(name)) {
                    modules.extend(brought.iter().map(|name| format!("{module}.{name}")));
                    modules.push(module.to_owned());
                }
            } else if let Some(first) = after_word(part, "import") {
                let names = goes_on(first, &mut lines);
                whole.extend(first_words(&names).map(str::to_owned));
            }
        }
    }
    if !whole.is_empty() {
        let asked = asked_for(&text);
        let is_open = |module: &String| asked.get(&**module) != Some(&true);
        modules.extend(whole.into_iter().filter(is_open));
    }
    let paths = modules.iter().flat_map(|module| {
        let path = module.trim_start_matches('.').replace('.', "/");
        [format!("{path}.py"), format!("{path}/__init__.py")]
    });
    paths.collect()
}

/// The module and what stands behind `import` in `from a import b`.
fn from_import(part: &str) -> Option<(&str, &str)> {
    let after = part.strip_prefix("from")?;
    let module = after.trim_start();
    let has_border = module.len() < after.len() || module.starts_with('.');
    let end = module.find(char::is_whitespace)?;
    let (module, rest) = module.split_at(end);
    let brought = after_word(rest.trim_start(), "import")?;
    has_border.then_some((module, brought))
}

/// What follows `word` in a text that starts with it and not with a longer one.
fn after_word<'a>(text: &'a str, word: &str) -> Option<&'a str> {
    let rest = text.strip_prefix(word)?;
    let is_longer = rest.starts_with(|sign: char| sign.is_alphanumeric() || sign == '_');
    (!is_longer).then_some(rest)
}

/// The rest of a statement that starts with `first`, up to its bracket.
fn goes_on<'a>(first: &'a str, lines: &mut impl Iterator<Item = &'a str>) -> String {
    let mut all = first.to_owned();
    while all.contains('(') && !all.contains(')') {
        let Some(line) = lines.next() else {
            break;
        };
        all.push(' ');
        all.push_str(line.trim());
    }
    all
}

/// The modules in calls such as `import_module('a')`.
fn called_in(text: &str) -> impl Iterator<Item = &str> {
    let calls = ["import_module", "__import__", "run_module"];
    let found = calls.into_iter().flat_map(move |name| {
        let places = text.match_indices(name);
        places.map(move |(at, _)| &text[at + name.len()..])
    });
    found.filter_map(|rest| {
        let rest = rest.trim_start().strip_prefix('(')?.trim_start();
        let quote = rest
            .chars()
            .next()
            .filter(|own| matches!(own, '\'' | '"'))?;
        let (module, _) = rest[1..].split_once(quote)?;
        // No name is as long as that.
        (module.len() < 256).then_some(module)
    })
}

/// `VERSION` and `get_version`, but not `conversions`.
fn is_version(name: &str) -> bool {
    name.starts_with("__") || words_of(name).any(|word| word == "version")
}

/// `a` and `b` of `(a as c, b)`.
fn first_words(names: &str) -> impl Iterator<Item = &str> {
    let all = names.split([',', '(', ')', '\\']);
    all.filter_map(|own| own.split_whitespace().next())
}

/// Whether a text asks each name only for a version: `a` in `a.__version__`.
fn asked_for(text: &str) -> HashMap<&str, bool> {
    let mut asked = HashMap::new();
    let is_part = |sign: char| sign.is_alphanumeric() || matches!(sign, '_' | '.');
    let words = lines_of(text).flat_map(|line| line.split(move |sign| !is_part(sign)));
    // No name is as long as that, and each of its points is looked at.
    for word in words.filter(|word| word.len() < 256) {
        for (at, _) in word.match_indices('.') {
            let name = word[at + 1..].split('.').next().unwrap_or_default();
            *asked.entry(&word[..at]).or_insert(true) &= is_version(name);
        }
    }
    asked
}
