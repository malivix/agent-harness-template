//! The module tree of a workspace member, read from its targets.
//!
//! A folder walk lets a stray `Cargo.toml` hide a folder, and it reads files that no target
//! compiles. This reader starts at the root file of each target that `cargo metadata` lists
//! and follows what the compiler follows: `mod x;` to `x.rs` or `x/mod.rs`, `#[path = ".."]`
//! (also inside `cfg_attr`) and inline `mod x { }` blocks. A file it cannot follow is an
//! [`Issue`], because the checks cannot read what it holds. So is an inline module with a
//! conditional path, a plain `mod x;` below a pathed inline module that finds no file, and a
//! `use` of an include macro, which a rename would hide from the call check.
//!
//! The reader takes its files from a [`Source`]: the working tree (`Disk`) or a commit. Each
//! file carries a [`FileContext`], from the attributes of the modules that lead to it and from
//! its own inner attributes, the crate root included.

use std::collections::BTreeSet;
use std::path::{Component, Path, PathBuf};

use proc_macro2::{TokenStream, TokenTree};
use syn::visit::Visit;

use crate::checks::members::Member;
use crate::exit::HarnessError;
use crate::syntax::{self, Parsed};

mod file_context;
pub use file_context::FileContext;

mod source;
pub use source::Source;

mod issue_kind;
pub use issue_kind::IssueKind;

mod issue;
pub use issue::Issue;

mod loaded;
pub use loaded::Tree;

/// One file of the tree.
#[derive(Debug)]
pub struct SourceFile {
    /// The path, relative to the root.
    pub path: PathBuf,
    /// The syntax tree, or why there is none.
    pub parsed: Parsed,
    /// What the modules that lead to the file say about it.
    pub context: FileContext,
}

/// The working tree under a root.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Disk<'a> {
    /// The checkout root.
    pub root: &'a Path,
}

impl Source for Disk<'_> {
    fn parse(&self, path: &Path) -> Result<Parsed, HarnessError> {
        syntax::read_file(&self.root.join(path))
    }

    fn is_file(&self, path: &Path) -> bool {
        self.root.join(path).is_file()
    }
}

struct Pending {
    path: PathBuf,
    /// True for a target root, `mod.rs` and a file named by `#[path]`: its child modules sit
    /// next to it. Any other file `a.rs` has them in `a/`.
    mod_rs: bool,
    context: FileContext,
}

/// Reads the module tree of `member` under `root`.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when a file cannot be read.
pub fn load(root: &Path, member: &Member) -> Result<Tree, HarnessError> {
    load_from(&Disk { root }, member)
}

/// Reads the module tree of `member` from `source`.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when a file cannot be read.
pub fn load_from(source: &dyn Source, member: &Member) -> Result<Tree, HarnessError> {
    let mut tree = Tree::default();
    let mut seen = BTreeSet::new();
    let mut pending: Vec<Pending> = member
        .targets
        .iter()
        .map(|path| Pending {
            path: path.clone(),
            mod_rs: true,
            context: FileContext::default(),
        })
        .collect();
    while let Some(mut next) = pending.pop() {
        if !seen.insert(next.path.clone()) {
            continue;
        }
        let parsed = source.parse(&next.path)?;
        if let Parsed::File(file) = &parsed {
            // The file's inner attributes, such as `#![cfg(any())]`, apply to all of it.
            next.context = next.context.enter(&file.attrs);
            let mut walker = Walker::new(source, member, &next);
            walker.visit_file(file);
            pending.extend(walker.found);
            tree.issues.extend(walker.issues);
        }
        tree.files.push(SourceFile {
            path: next.path,
            parsed,
            context: next.context,
        });
    }
    tree.files.sort_by(|left, right| left.path.cmp(&right.path));
    Ok(tree)
}

struct Walker<'a> {
    source: &'a dyn Source,
    member_dir: &'a Path,
    file: PathBuf,
    /// The folder of the child modules of the file itself.
    own_dir: PathBuf,
    /// The names of the inline modules around the item being visited.
    inline: Vec<String>,
    /// How many inline modules around the item carry a path attribute. A plain `mod x;`
    /// below one that finds no file is reported, since rustc may read another folder.
    pathed_inline: usize,
    /// The context of the file, then of each inline module around the item.
    contexts: Vec<FileContext>,
    /// The context a module file found next gets.
    child: FileContext,
    found: Vec<Pending>,
    issues: Vec<Issue>,
}

impl<'a> Walker<'a> {
    fn new(source: &'a dyn Source, member: &'a Member, file: &Pending) -> Self {
        let parent = file.path.parent().unwrap_or(Path::new("")).to_path_buf();
        let own_dir = match (file.mod_rs, file.path.file_stem()) {
            (false, Some(stem)) => parent.join(stem),
            _ => parent,
        };
        Self {
            source,
            member_dir: &member.dir,
            file: file.path.clone(),
            own_dir,
            inline: Vec::new(),
            pathed_inline: 0,
            contexts: vec![file.context],
            child: file.context,
            found: Vec::new(),
            issues: Vec::new(),
        }
    }

    /// The folder where the child modules of the current item sit.
    fn child_dir(&self) -> PathBuf {
        self.inline
            .iter()
            .fold(self.own_dir.clone(), |dir, name| dir.join(name))
    }

    /// The folder a `#[path]` is relative to.
    fn path_base(&self) -> PathBuf {
        if self.inline.is_empty() {
            self.file.parent().unwrap_or(Path::new("")).to_path_buf()
        } else {
            self.child_dir()
        }
    }

    fn issue(&mut self, line: Option<u32>, kind: IssueKind, detail: &str) {
        self.issues.push(Issue {
            path: self.file.clone(),
            line,
            kind,
            detail: detail.to_owned(),
        });
    }

    /// Follows a `#[path]` value. True when it found a file or reported an issue.
    fn follow_path(&mut self, value: &str, line: Option<u32>) -> bool {
        let joined = self.path_base().join(value);
        let Some(resolved) = normalize(&joined) else {
            self.issue(line, IssueKind::PathOutside, value);
            return true;
        };
        let rust = resolved
            .extension()
            .is_some_and(|extension| extension == "rs");
        let mut reported = true;
        if !resolved.starts_with(self.member_dir) {
            self.issue(line, IssueKind::PathOutside, value);
        } else if !rust {
            self.issue(line, IssueKind::PathNotRust, value);
        } else {
            reported = false;
        }
        let found = rust && self.source.is_file(&resolved);
        if found {
            self.found.push(Pending {
                path: resolved,
                mod_rs: true,
                context: self.child,
            });
        }
        found || reported
    }

    /// Reports an inline module whose `#[path]` leaves the crate folder.
    fn check_inline_path(&mut self, value: &str, line: Option<u32>) {
        let inside = normalize(&self.child_dir().join(value))
            .is_some_and(|resolved| resolved.starts_with(self.member_dir));
        if !inside {
            self.issue(line, IssueKind::PathOutside, value);
        }
    }

    /// Follows `mod name;` to its default files. True when one exists.
    fn follow_default(&mut self, name: &str) -> bool {
        let dir = self.child_dir();
        let mut found = false;
        for (file, mod_rs) in [
            (format!("{name}.rs").into(), false),
            (Path::new(name).join("mod.rs"), true),
        ] {
            let Some(path) = normalize(&dir.join(file)) else {
                continue;
            };
            if self.source.is_file(&path) {
                self.found.push(Pending {
                    path,
                    mod_rs,
                    context: self.child,
                });
                found = true;
            }
        }
        found
    }

    /// Follows a non-inline module by its path values, or its default files. True when a
    /// file was found or an issue was reported.
    fn follow_module(
        &mut self,
        name: &str,
        paths: (&[String], &[String]),
        line: Option<u32>,
    ) -> bool {
        let (plain, conditional) = paths;
        let mut resolved = false;
        for value in plain.iter().chain(conditional) {
            resolved |= self.follow_path(value, line);
        }
        if plain.is_empty() {
            resolved |= self.follow_default(name);
        }
        resolved
    }

    /// Reads the tokens of a macro call, a macro definition or an attribute for includes and
    /// for `mod name;`, which it follows.
    fn scan_tokens(&mut self, stream: TokenStream) {
        let trees: Vec<TokenTree> = stream.into_iter().collect();
        for (index, tree) in trees.iter().enumerate() {
            match tree {
                TokenTree::Group(group) => self.scan_tokens(group.stream()),
                TokenTree::Ident(ident) => {
                    let name = syntax::ident_name(ident);
                    let line = syntax::line_of(ident.span());
                    let at = |offset: usize| trees.get(index.saturating_add(offset));
                    let bang =
                        matches!(at(1), Some(TokenTree::Punct(punct)) if punct.as_char() == '!');
                    if bang && let Some(TokenTree::Group(group)) = at(2) {
                        self.include_call(&name, group.stream(), line);
                    }
                    if ident == "mod" {
                        self.mod_token(&trees, index, line);
                    }
                    let renamed = matches!(at(1), Some(TokenTree::Ident(word)) if word == "as");
                    if renamed && INCLUDES.contains(&name.as_str()) {
                        self.issue(line, IssueKind::Include, &format!("use of {name}!"));
                    }
                }
                TokenTree::Punct(_) | TokenTree::Literal(_) => {}
            }
        }
    }

    /// Handles a `mod` token inside a macro. An inline module is fine. `mod name;` is
    /// reported and followed. Any other form, such as `mod $name;`, is reported only, because
    /// the walker cannot tell which file it names.
    fn mod_token(&mut self, trees: &[TokenTree], index: usize, line: Option<u32>) {
        let at = |offset: usize| trees.get(index.saturating_add(offset));
        match (at(1), at(2)) {
            (Some(TokenTree::Ident(_)), Some(TokenTree::Group(group)))
                if group.delimiter() == proc_macro2::Delimiter::Brace => {}
            (Some(TokenTree::Ident(module)), Some(TokenTree::Punct(punct)))
                if punct.as_char() == ';' =>
            {
                let module = syntax::ident_name(module);
                self.macro_mod(&module, trees.get(..index).unwrap_or_default(), line);
            }
            (next, _) => {
                let detail = next.map_or_default(ToString::to_string);
                self.issue(line, IssueKind::MacroMod, &detail);
            }
        }
    }

    /// Reports `mod name;` inside a macro and follows it, with the attributes before it.
    fn macro_mod(&mut self, name: &str, before: &[TokenTree], line: Option<u32>) {
        let (plain, conditional) = attribute_paths(before);
        self.issue(line, IssueKind::MacroMod, name);
        self.child = self.contexts.last().copied().unwrap_or_default();
        let resolved = self.follow_module(name, (&plain, &conditional), line);
        let attributed = !plain.is_empty() || !conditional.is_empty();
        if attributed && !resolved {
            self.issue(line, IssueKind::Unresolved, name);
        }
    }

    /// Records the call `name!(args)` when it is an include that hides code.
    fn include_call(&mut self, name: &str, args: TokenStream, line: Option<u32>) {
        let hides = match name {
            "include" => true,
            "include_str" | "include_bytes" => {
                let mut tokens = args.into_iter();
                match (tokens.next(), tokens.next()) {
                    (Some(TokenTree::Literal(literal)), None) => {
                        let text = literal.to_string();
                        Path::new(text.trim_end_matches('"'))
                            .extension()
                            .is_some_and(|extension| extension == "rs")
                    }
                    _ => true,
                }
            }
            _ => false,
        };
        if hides {
            self.issue(line, IssueKind::Include, &format!("{name}!"));
        }
    }
}

/// The include macros. A `use` of one can rename it, and the rename then hides the call.
const INCLUDES: &[&str] = &["include", "include_str", "include_bytes"];

/// The idents that the leaves of a `use` tree import, before any rename.
fn use_leaves<'a>(tree: &'a syn::UseTree, out: &mut Vec<&'a syn::Ident>) {
    match tree {
        syn::UseTree::Path(path) => use_leaves(&path.tree, out),
        syn::UseTree::Name(name) => out.push(&name.ident),
        syn::UseTree::Rename(rename) => out.push(&rename.ident),
        syn::UseTree::Glob(_) => {}
        syn::UseTree::Group(group) => {
            for item in &group.items {
                use_leaves(item, out);
            }
        }
    }
}

/// Removes `.` and `..` from `path` without touching the disk. `None` when the path leaves the
/// root or is absolute.
fn normalize(path: &Path) -> Option<PathBuf> {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Normal(part) => out.push(part),
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    return None;
                }
            }
            Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    Some(out)
}

/// The `path = ".."` values in `stream`, inside any depth of groups.
fn collect_paths(stream: TokenStream, values: &mut Vec<String>) {
    let trees: Vec<TokenTree> = stream.into_iter().collect();
    for (index, tree) in trees.iter().enumerate() {
        if let TokenTree::Group(group) = tree {
            collect_paths(group.stream(), values);
        }
        if let [
            TokenTree::Ident(name),
            TokenTree::Punct(eq),
            TokenTree::Literal(text),
        ] = trees
            .get(index..index.saturating_add(3))
            .unwrap_or_default()
            && syntax::ident_name(name) == "path"
            && eq.as_char() == '='
            && let Ok(literal) = syn::parse_str::<syn::LitStr>(&text.to_string())
        {
            values.push(literal.value());
        }
    }
}

/// The path values of the attributes of a module: a plain `#[path]`, and any `path` inside a
/// `cfg_attr` at any depth.
fn path_values(attrs: &[syn::Attribute]) -> (Vec<String>, Vec<String>) {
    let (mut plain, mut conditional) = (Vec::new(), Vec::new());
    for attr in attrs {
        match &attr.meta {
            syn::Meta::NameValue(pair) if syntax::path_is(&pair.path, "path") => {
                if let syn::Expr::Lit(expr) = &pair.value
                    && let syn::Lit::Str(text) = &expr.lit
                {
                    plain.push(text.value());
                }
            }
            syn::Meta::List(list) if syntax::path_is(&list.path, "cfg_attr") => {
                collect_paths(list.tokens.clone(), &mut conditional);
            }
            syn::Meta::Path(_) | syn::Meta::NameValue(_) | syn::Meta::List(_) => {}
        }
    }
    (plain, conditional)
}

/// The path values of the attributes `#[path = ".."]` and `#[cfg_attr(..)]` that stand right
/// before the end of `before`, in a token stream.
fn attribute_paths(before: &[TokenTree]) -> (Vec<String>, Vec<String>) {
    let (mut plain, mut conditional) = (Vec::new(), Vec::new());
    let mut end = before.len();
    while let Some(start) = end.checked_sub(2)
        && let Some([TokenTree::Punct(pound), TokenTree::Group(group)]) = before.get(start..end)
        && pound.as_char() == '#'
        && group.delimiter() == proc_macro2::Delimiter::Bracket
    {
        let stream = group.stream();
        let first = stream.clone().into_iter().next();
        match first {
            Some(TokenTree::Ident(name)) if syntax::ident_name(&name) == "path" => {
                collect_paths(stream, &mut plain);
            }
            Some(TokenTree::Ident(name)) if syntax::ident_name(&name) == "cfg_attr" => {
                collect_paths(stream, &mut conditional);
            }
            _ => {}
        }
        end = start;
    }
    (plain, conditional)
}

/// True when the attributes hold `path` or `cfg_attr`.
fn has_path_attribute(attrs: &[syn::Attribute]) -> bool {
    attrs.iter().any(|attr| {
        syntax::path_is(attr.path(), "path") || syntax::path_is(attr.path(), "cfg_attr")
    })
}

impl<'ast> Visit<'ast> for Walker<'_> {
    fn visit_item_mod(&mut self, node: &'ast syn::ItemMod) {
        let name = syntax::ident_name(&node.ident);
        let line = node
            .attrs
            .iter()
            .find(|attr| {
                syntax::path_is(attr.path(), "path") || syntax::path_is(attr.path(), "cfg_attr")
            })
            .map_or_else(
                || syntax::line_of(node.ident.span()),
                |attr| syntax::line_of(attr.pound_token.span),
            );
        let (plain, conditional) = path_values(&node.attrs);
        let outer = self.contexts.last().copied().unwrap_or_default();
        self.child = outer.enter(&node.attrs);
        if node.content.is_some() {
            for value in plain.iter().take(1).chain(&conditional) {
                self.check_inline_path(value, line);
            }
            if !conditional.is_empty() {
                // The folder of the child modules depends on the predicate, which the walker
                // cannot decide, so it fails closed.
                self.issue(line, IssueKind::Unresolved, &name);
            }
            let pathed = has_path_attribute(&node.attrs);
            self.pathed_inline = self.pathed_inline.saturating_add(usize::from(pathed));
            self.inline.push(plain.first().cloned().unwrap_or(name));
            self.contexts.push(self.child);
            syn::visit::visit_item_mod(self, node);
            self.contexts.pop();
            self.inline.pop();
            self.pathed_inline = self.pathed_inline.saturating_sub(usize::from(pathed));
        } else if has_path_attribute(&node.attrs) {
            if !self.follow_module(&name, (&plain, &conditional), line) {
                self.issue(line, IssueKind::Unresolved, &name);
            }
        } else if !self.follow_default(&name) && self.pathed_inline > 0 {
            self.issue(line, IssueKind::Unresolved, &name);
        }
    }

    fn visit_item_use(&mut self, node: &'ast syn::ItemUse) {
        let mut names = Vec::new();
        use_leaves(&node.tree, &mut names);
        for ident in names {
            if INCLUDES.contains(&syntax::ident_name(ident).as_str()) {
                self.issue(
                    syntax::line_of(ident.span()),
                    IssueKind::Include,
                    &format!("use of {ident}!"),
                );
            }
        }
        syn::visit::visit_item_use(self, node);
    }

    fn visit_macro(&mut self, node: &'ast syn::Macro) {
        if let Some(last) = node.path.segments.last() {
            self.include_call(
                &syntax::ident_name(&last.ident),
                node.tokens.clone(),
                syntax::line_of(last.ident.span()),
            );
        }
        self.scan_tokens(node.tokens.clone());
        syn::visit::visit_macro(self, node);
    }
}
