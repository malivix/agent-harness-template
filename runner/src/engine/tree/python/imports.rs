//! Imports.

use super::super::super::answer::Reason;
use super::super::super::facts::{
    ImportKind, ImportMark, ImportNameMark, Keyword, Operator, Rows, TokenKind,
};
use super::context::Scope;
use super::{Python, rows};

impl Python<'_> {
    /// `import a.b as c, d`: one mark for each path.
    pub(super) fn import(&mut self) -> Result<(), Reason> {
        let token = self.reader.place();
        self.reader.step()?;
        loop {
            let path = self.path()?;
            if path.is_empty() {
                self.unknown();
                return Ok(());
            }
            let here = self.other_name()?;
            let mark = self.import_mark(token, path);
            self.reader.tree().imports.push(ImportMark { here, ..mark });
            if !self.eat(Operator::Comma)? {
                return Ok(());
            }
        }
    }

    /// `from ..a.b import c as d, e`.
    pub(super) fn import_from(&mut self) -> Result<(), Reason> {
        let token = self.reader.place();
        self.reader.step()?;
        let mut level: u16 = 0;
        loop {
            let dots = if self.eat(Operator::Dot)? {
                1
            } else if self.eat(Operator::Ellipsis)? {
                3
            } else {
                break;
            };
            level = level.saturating_add(dots);
        }
        let path = self.path()?;
        if (path.is_empty() && level == 0) || !self.reader.eat_keyword(Keyword::Import)? {
            self.unknown();
            return Ok(());
        }
        let start = self.reader.tree().import_names.len();
        match self.reader.mate() {
            Some(end) if self.is(Operator::ParenOpen) => {
                self.reader.step()?;
                self.imported_names()?;
                self.leave_group(end)?;
            }
            _ => {
                self.imported_names()?;
                // Only in brackets a comma can be the last.
                if self.is_after(Operator::Comma) {
                    self.unknown();
                }
            }
        }
        let names = rows(start, self.reader.tree().import_names.len());
        if names.is_empty() {
            self.unknown();
        }
        let mark = self.import_mark(token, path);
        self.reader.tree().imports.push(ImportMark {
            names,
            level,
            ..mark
        });
        Ok(())
    }

    fn import_mark(&self, token: u32, path: Rows) -> ImportMark {
        let kind = self.context.imports;
        ImportMark {
            owner: self.context.owner,
            // Each name at the top of a file can be imported from it, also one that it imported.
            hands_on: self.context.scope == Scope::Module && kind != ImportKind::Late,
            ..ImportMark::new(token, path, kind)
        }
    }

    /// Names with dots between them.
    fn path(&mut self) -> Result<Rows, Reason> {
        let start = self.reader.tree().segments.len();
        while self.reader.kind() == TokenKind::Name {
            let name = self.reader.place();
            self.reader.tree().segments.push(name);
            self.reader.step()?;
            if !self.eat(Operator::Dot)? {
                break;
            }
            if self.reader.kind() != TokenKind::Name {
                self.unknown();
            }
        }
        Ok(rows(start, self.reader.tree().segments.len()))
    }

    /// `a as b, c`, or a star.
    fn imported_names(&mut self) -> Result<(), Reason> {
        loop {
            let name = self.reader.place();
            if self.reader.kind() == TokenKind::Name {
                self.reader.step()?;
            } else if !self.eat(Operator::Star)? {
                return Ok(());
            }
            let here = self.other_name()?;
            let names = &mut self.reader.tree().import_names;
            names.push(ImportNameMark { name, here });
            if !self.eat(Operator::Comma)? {
                return Ok(());
            }
        }
    }

    /// The name after `as`.
    fn other_name(&mut self) -> Result<Option<u32>, Reason> {
        if !self.reader.eat_keyword(Keyword::As)? {
            return Ok(None);
        }
        if self.reader.kind() != TokenKind::Name {
            self.unknown();
            return Ok(None);
        }
        let name = self.reader.place();
        self.reader.step()?;
        Ok(Some(name))
    }
}
