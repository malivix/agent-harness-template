//! Which file a path of TypeScript or JavaScript means.

use super::super::super::facts::{FileId, SourceLanguage};
use super::packages::{Family, Packages};
use super::places::{Places, ROOT, Spot};

/// The endings that TypeScript tries, in its order, then those of the bundlers
/// (<https://www.typescriptlang.org/docs/handbook/modules/reference.html#file-extension-substitution>,
/// <https://vite.dev/config/shared-options.html#resolve-extensions>).
const TYPED: [&str; 8] = [
    ".ts", ".tsx", ".d.ts", ".js", ".jsx", ".mjs", ".mts", ".json",
];
/// Node takes `.js` and `.json` (<https://nodejs.org/api/modules.html#all-together>), and the
/// bundlers the others.
const PLAIN: [&str; 8] = [
    ".js", ".jsx", ".mjs", ".json", ".ts", ".tsx", ".mts", ".d.ts",
];

/// The files that a written ending can mean: in TypeScript `./a.js` names the output of `a.ts`.
const WRITTEN: [(&str, &[&str]); 4] = [
    (".js", &[".ts", ".tsx", ".d.ts"]),
    (".jsx", &[".tsx", ".ts", ".d.ts"]),
    (".mjs", &[".mts", ".d.mts"]),
    (".cjs", &[".cts", ".d.cts"]),
];

/// Types without code, and the code that they describe.
const TYPES: [(&str, &[&str]); 3] = [
    (".d.ts", &[".js", ".jsx"]),
    (".d.mts", &[".mjs"]),
    (".d.cts", &[".cjs"]),
];

/// Finds files by the rules of the importing file.
#[derive(Clone, Copy)]
pub(super) struct ScriptFiles<'t> {
    pub(super) places: &'t Places<'t>,
    pub(super) packages: &'t Packages<'t>,
    /// The importing file is TypeScript.
    pub(super) is_typed: bool,
}

impl ScriptFiles<'_> {
    /// True when the ending says that TypeScript's rules hold. `.tsx` shares its reader with
    /// JavaScript, so the language does not tell.
    pub(super) fn is_typed(language: SourceLanguage, name: &str) -> bool {
        language == SourceLanguage::TypeScript || name.strip_suffix(".tsx").is_some()
    }

    /// The file that `path` means from `folder`: a file, then with an ending, then a folder.
    pub(super) fn find(self, folder: u32, path: &str) -> Option<Spot> {
        let found = self.find_exact(folder, path);
        // `./icon.svg?raw` is a note to the bundler, and a file name can have the sign too.
        found.or_else(|| self.find_exact(folder, path.split_once('?')?.0))
    }

    fn find_exact(self, folder: u32, path: &str) -> Option<Spot> {
        let (above, name) = path.rsplit_once('/').unwrap_or(("", path));
        let above = self.places.walk(folder, above)?;
        // `./a/` and `..` can only be folders.
        if matches!(name, "" | "." | "..") {
            return self.start(self.places.walk(above, name)?);
        }
        let file = self.file(above, name);
        file.or_else(|| self.start(self.places.below(above, name.as_bytes())?))
    }

    fn file(self, folder: u32, name: &str) -> Option<Spot> {
        let exact = || self.places.file(folder, name);
        let written = || {
            let mut endings = WRITTEN.iter();
            endings
                .find_map(|(ending, others)| self.first(folder, name.strip_suffix(ending)?, others))
        };
        let found = if self.is_typed {
            written().or_else(exact)
        } else {
            exact().or_else(written)
        };
        found.or_else(|| self.first(folder, name, self.endings()))
    }

    fn endings(self) -> &'static [&'static str] {
        if self.is_typed { &TYPED } else { &PLAIN }
    }

    fn first(self, folder: u32, stem: &str, endings: &[&str]) -> Option<Spot> {
        let mut names = endings.iter().map(|ending| format!("{stem}{ending}"));
        names.find_map(|name| self.places.file(folder, &name))
    }

    /// The file where a folder starts: the one that its `package.json` names, or `index`.
    pub(super) fn start(self, folder: u32) -> Option<Spot> {
        let around = self.packages.around(Family::Script, folder);
        let own = around.filter(|&own| self.packages.folder(own) == Some(folder));
        let entries = own.and_then(|own| self.packages.get(own)).into_iter();
        let mut entries = entries.flat_map(|package| &package.entries);
        let named = entries.find_map(|entry| {
            let entry = entry.path.to_str()?;
            let (above, name) = entry.rsplit_once('/').unwrap_or(("", entry));
            self.file(self.places.walk(ROOT, above)?, name)
        });
        named.or_else(|| self.first(folder, "index", self.endings()))
    }

    /// Puts a file into `files`, and with a file of types also the code that it describes. The
    /// type checker reads the one and the program runs the other. False when it is a doubt.
    pub(super) fn push(self, spot: Spot, name: &str, files: &mut Vec<FileId>) -> bool {
        if !spot.is_sure {
            return false;
        }
        files.push(spot.file);
        let folder = self.places.folder_of(spot.file);
        let mut types = TYPES.iter();
        let code = types
            .find_map(|(ending, others)| self.first(folder, name.strip_suffix(ending)?, others));
        files.extend(code.filter(|code| code.is_sure).map(|code| code.file));
        true
    }
}
