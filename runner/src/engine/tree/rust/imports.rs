//! `use`, `extern crate` and modules in files of their own.
//!
//! The token of a mark is its keyword. The last name of a `use` stands in the names and the ones
//! before it in the path.

use super::super::super::facts::{
    ImportForm, ImportKind, ImportMark, ImportNameMark, Keyword, Operator, Rows, TokenKind,
    Visibility,
};
use super::{Done, Reader, position, rows, words};

/// What all paths of one `use` share, and the mark that takes the next name.
struct Paths {
    token: u32,
    hands_on: bool,
    is_global: bool,
    /// The last mark, while the path has not changed since.
    open: Option<usize>,
}

impl Reader<'_> {
    pub(super) fn use_item(&mut self, visibility: Visibility) -> Done {
        let mut paths = Paths {
            token: self.on.place(),
            hands_on: visibility != Visibility::Private,
            is_global: false,
            open: None,
        };
        self.on.step()?;
        let base = self.names.len();
        self.import_tree(&mut paths, base, 0)?;
        self.names.truncate(base);
        self.expect(Operator::Semicolon)?;
        Ok(())
    }

    /// One path, or a list of them in `{}`. Its first names stand in `names` from `base` on.
    fn import_tree(&mut self, paths: &mut Paths, base: usize, up: u16) -> Done {
        self.on.enter()?;
        let mut up = up;
        let start = self.on.place();
        let was_global = paths.is_global;
        paths.is_global |= self.on.eat_operator(Operator::PathSeparator)?;
        while self.operator_ahead(1) == Some(Operator::PathSeparator) && self.is_path_name() {
            let is_only_self = self.names.len() == base
                || self.names.len() == base + 1
                    && self.token(self.names[base])
                        == (TokenKind::Keyword, Keyword::SelfValue.code());
            if self.on.is_keyword(Keyword::Super) && is_only_self {
                up = up.saturating_add(1);
            } else {
                self.names.push(self.on.place());
            }
            self.on.step()?;
            self.on.step()?;
        }
        let has_own_path = self.on.place() > start;
        if has_own_path {
            paths.open = None;
        }
        if self.on.is_operator(Operator::BraceOpen) {
            if let Some(end) = self.open_group()? {
                let length = self.names.len();
                while self.on.place() < end {
                    self.import_tree(paths, base, up)?;
                    self.names.truncate(length);
                    self.next_in_list(end)?;
                }
                self.close_group(end)?;
            }
        } else if self.is_path_name() || self.on.is_operator(Operator::Star) {
            self.imported_name(paths, base, up)?;
        } else {
            self.unexpected();
        }
        if has_own_path {
            paths.open = None;
        }
        paths.is_global = was_global;
        self.on.leave();
        Ok(())
    }

    fn imported_name(&mut self, paths: &mut Paths, base: usize, up: u16) -> Done {
        let name = self.on.place();
        self.on.step()?;
        let here = self.other_name()?;
        let mark = if let Some(mark) = paths.open {
            mark
        } else {
            self.on.fuel().draw((self.names.len() - base) as u64)?;
            let (kind, owner) = (self.import_kind(), self.scope.owner);
            let tree = self.on.tree();
            let start = tree.segments.len();
            tree.segments.extend_from_slice(&self.names[base..]);
            let first = position(tree.import_names.len());
            let path = rows(start, tree.segments.len());
            tree.imports.push(ImportMark {
                names: Rows {
                    start: first,
                    end: first,
                },
                owner,
                level: up,
                hands_on: paths.hands_on,
                is_global: paths.is_global,
                ..ImportMark::new(paths.token, path, kind)
            });
            paths.open = Some(tree.imports.len() - 1);
            tree.imports.len() - 1
        };
        let tree = self.on.tree();
        tree.import_names.push(ImportNameMark { name, here });
        if let Some(mark) = tree.imports.get_mut(mark) {
            mark.names.end += 1;
        }
        Ok(())
    }

    /// The name behind `as`.
    fn other_name(&mut self) -> Done<Option<u32>> {
        if !self.on.eat_keyword(Keyword::As)? {
            return Ok(None);
        }
        let name = self.on.place();
        self.item_name()?;
        Ok((self.on.place() > name).then_some(name))
    }

    fn import_kind(&self) -> ImportKind {
        if self.scope.is_test {
            ImportKind::TestOnly
        } else {
            ImportKind::Normal
        }
    }

    /// A name or one of `self`, `Self`, `super` and `crate`.
    pub(super) fn is_path_name(&self) -> bool {
        match self.on.ahead(0) {
            (TokenKind::Name, word) => word != words::UNDERSCORE,
            (TokenKind::Keyword, code) => matches!(
                Keyword::from_code(code),
                Some(Keyword::SelfValue | Keyword::SelfType | Keyword::Super | Keyword::Crate)
            ),
            _ => false,
        }
    }

    /// `extern crate a;` and `extern crate a as b;`.
    pub(super) fn extern_crate(&mut self, visibility: Visibility) -> Done {
        let token = self.on.place();
        self.skip_words(Keyword::Crate)?;
        self.whole_module(token, ImportForm::Package, visibility)
    }

    /// `mod a;`: the module is another file.
    pub(super) fn outside_module(&mut self, visibility: Visibility) -> Done {
        self.whole_module(self.on.last(), ImportForm::Module, visibility)
    }

    fn whole_module(&mut self, token: u32, form: ImportForm, visibility: Visibility) -> Done {
        let name = self.on.place();
        if self.is_path_name() {
            self.on.step()?;
            let here = self.other_name()?;
            let kind = self.import_kind();
            let (owner, file) = (self.scope.owner, self.scope.file);
            let tree = self.on.tree();
            let start = tree.segments.len();
            tree.segments.push(name);
            let path = rows(start, tree.segments.len());
            tree.imports.push(ImportMark {
                here,
                file,
                owner,
                form,
                hands_on: visibility != Visibility::Private,
                ..ImportMark::new(token, path, kind)
            });
        } else {
            self.unexpected();
        }
        self.expect(Operator::Semicolon)?;
        Ok(())
    }
}
