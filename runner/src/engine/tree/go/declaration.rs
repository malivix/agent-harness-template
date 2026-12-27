//! `import`, `const`, `var` and `type`.

use super::super::super::answer::Reason;
use super::super::super::facts::{
    ImportKind, ImportMark, ImportNameMark, ItemKind, ItemMark, Keyword, NameReach, NodeKind,
    Operator, Rows, TokenKind, TokenSpan, TypeForm, TypeMark, Visibility,
};
use super::{Go, length};

impl Go<'_> {
    /// Reads `const`, `var` or `type`. False when none of them is here.
    pub(super) fn declaration(&mut self) -> Result<bool, Reason> {
        match self.reader.keyword() {
            Some(Keyword::Const) => self.each_spec(Self::constants)?,
            Some(Keyword::Var) => self.each_spec(Self::variables)?,
            Some(Keyword::Type) => self.each_spec(Self::type_)?,
            _ => return Ok(false),
        }
        Ok(true)
    }

    /// Reads what follows the keyword here: one `spec`, or several in brackets. Each gets the
    /// token at which it starts.
    pub(super) fn each_spec(
        &mut self,
        spec: fn(&mut Self, u32) -> Result<(), Reason>,
    ) -> Result<(), Reason> {
        let keyword = self.reader.place();
        self.reader.step()?;
        if !self.reader.is_operator(Operator::ParenOpen) {
            return spec(self, keyword);
        }
        let Some(end) = self.open_group()? else {
            return Ok(());
        };
        while self.reader.place() < end {
            let since = self.reader.place();
            if self.is_separator() {
                self.reader.step()?;
                continue;
            }
            spec(self, since)?;
            self.end_statement()?;
            self.reader.moved(since)?;
        }
        self.close_group(end)
    }

    /// `"path"`, `name "path"`, `. "path"` or `_ "path"`.
    pub(super) fn import(&mut self, first: u32) -> Result<(), Reason> {
        let is_dot = self.reader.is_operator(Operator::Dot);
        let mut here = None;
        if is_dot || self.reader.kind() == TokenKind::Name {
            here = Some(self.reader.place());
            self.reader.step()?;
        }
        if self.reader.kind() != TokenKind::Text {
            self.missing();
            return Ok(());
        }
        let path = self.reader.place();
        self.reader.step()?;
        let tree = self.reader.tree();
        let (names, segments) = (length(&tree.import_names), length(&tree.segments));
        if let Some(here) = here {
            // The dot brings all names, as a star does elsewhere. Any other name is one for the
            // whole package, which has only its path in the other file.
            tree.import_names.push(if is_dot {
                ImportNameMark {
                    name: here,
                    here: None,
                }
            } else {
                ImportNameMark {
                    name: path,
                    here: Some(here),
                }
            });
        }
        tree.segments.push(path);
        let written = Rows {
            start: segments,
            end: segments + 1,
        };
        tree.imports.push(ImportMark {
            names: Rows {
                start: names,
                end: length(&tree.import_names),
            },
            ..ImportMark::new(first, written, ImportKind::Normal)
        });
        Ok(())
    }

    fn constants(&mut self, first: u32) -> Result<(), Reason> {
        self.values(first, ItemKind::Constant)
    }

    fn variables(&mut self, first: u32) -> Result<(), Reason> {
        self.values(first, ItemKind::Variable)
    }

    /// `a, b int = 1, 2`.
    fn values(&mut self, first: u32, kind: ItemKind) -> Result<(), Reason> {
        let statement = self.reader.open(NodeKind::Statement)?;
        self.change(statement, first, 0);
        let start = length(&self.reader.tree().items);
        while let Some(name) = self.expect_name()? {
            if self.scope.is_local {
                self.name_node(NodeKind::Define, name, 0)?;
            } else if !self.is_blank(name) {
                self.item(name, kind, TokenSpan { first, last: name });
            }
            if !self.reader.eat_operator(Operator::Comma)? {
                break;
            }
        }
        let end = length(&self.reader.tree().items);
        let mut type_end = None;
        if !self.is_stop() && !self.reader.is_operator(Operator::Equal) {
            self.any_type()?;
            type_end = Some(self.reader.last());
        }
        if self.reader.eat_operator(Operator::Equal)? {
            self.expressions()?;
        } else if type_end.is_none() && kind == ItemKind::Variable {
            self.missing();
        }
        self.reader.close(statement);
        let last = self.reader.last();
        let items = &mut self.reader.tree().items;
        for item in items.iter_mut().take(end as usize).skip(start as usize) {
            item.span.last = last;
            item.signature.last = type_end.unwrap_or(item.name);
        }
        Ok(())
    }

    /// `T[P any] = struct { ... }`.
    fn type_(&mut self, first: u32) -> Result<(), Reason> {
        let statement = self.reader.open(NodeKind::Statement)?;
        self.change(statement, first, 0);
        if let Some(name) = self.expect_name()? {
            let item = self.item(name, ItemKind::Type, TokenSpan { first, last: name });
            if !self.scope.is_local {
                self.remember_type(name, item);
            }
            let names = self.reader.tree().names.len();
            self.type_body(item)?;
            let last = self.reader.last();
            self.reader.tree().end_names(names, last);
            if let Some(item) = self.reader.tree().items.get_mut(item as usize) {
                item.signature.last = last;
                item.span.last = last;
            }
        }
        self.reader.close(statement);
        Ok(())
    }

    fn type_body(&mut self, item: u32) -> Result<(), Reason> {
        if self.declares_type_parameters()? {
            self.type_parameters(NameReach::Until(0))?;
        }
        let is_alias = self.reader.eat_operator(Operator::Equal)?;
        let (members, bases) = self.member_counts();
        let form = match self.reader.keyword() {
            Some(Keyword::Struct) => {
                self.struct_type(Some(item))?;
                TypeForm::Record
            }
            Some(Keyword::Interface) => {
                self.interface_type(Some(item))?;
                TypeForm::Interface
            }
            _ => {
                self.any_type()?;
                TypeForm::Alias
            }
        };
        let tree = self.reader.tree();
        tree.types.push(TypeMark {
            item,
            form: if is_alias { TypeForm::Alias } else { form },
            members: Rows {
                start: members,
                end: length(&tree.members),
            },
            bases: Rows {
                start: bases,
                end: length(&tree.bases),
            },
        });
        Ok(())
    }

    fn member_counts(&mut self) -> (u32, u32) {
        let tree = self.reader.tree();
        (length(&tree.members), length(&tree.bases))
    }

    /// Writes an item at `name`. Its signature starts there, and both spans end later.
    pub(super) fn item(&mut self, name: u32, kind: ItemKind, span: TokenSpan) -> u32 {
        let visibility = if self.scope.is_local {
            Visibility::Private
        } else if self.starts_large(name) {
            Visibility::Public
        } else {
            Visibility::Package
        };
        let (owner, is_local) = (self.scope.item, self.scope.is_local);
        let items = &mut self.reader.tree().items;
        items.push(ItemMark {
            name,
            kind,
            visibility,
            signature: TokenSpan {
                first: name,
                last: name,
            },
            span,
            is_local,
            owner,
        });
        length(items) - 1
    }

    /// Go hands on exactly the names that start with a large letter.
    fn starts_large(&self, name: u32) -> bool {
        let text = self.reader.text(name);
        match text.first() {
            Some(first) if first.is_ascii() => first.is_ascii_uppercase(),
            // The lexer has checked that the file is UTF-8.
            _ => std::str::from_utf8(text)
                .is_ok_and(|text| text.chars().next().is_some_and(char::is_uppercase)),
        }
    }

    /// Keeps the item of a type at the top of the file for the methods below it.
    fn remember_type(&mut self, name: u32, item: u32) {
        let tokens = self.reader.tokens();
        let number = tokens.value.get(name as usize).copied().unwrap_or(0);
        if self.type_items.is_empty() {
            self.type_items.resize(tokens.names.len() as usize, None);
        }
        if let Some(own) = self.type_items.get_mut(number as usize) {
            *own = Some(item);
        }
    }

    /// The item for the methods of the type `name`: the type itself when it is declared above,
    /// else one [`TypeForm::Extension`] for all of its methods in this file.
    pub(super) fn owner_of_methods(&mut self, name: u32) -> u32 {
        let number = self.reader.tokens().value.get(name as usize);
        let known = number.and_then(|&number| self.type_items.get(number as usize));
        if let Some(&Some(item)) = known {
            return item;
        }
        let span = TokenSpan {
            first: name,
            last: name,
        };
        let item = self.item(name, ItemKind::Type, span);
        self.remember_type(name, item);
        let (members, bases) = self.member_counts();
        self.reader.tree().types.push(TypeMark {
            item,
            form: TypeForm::Extension,
            members: Rows {
                start: members,
                end: members,
            },
            bases: Rows {
                start: bases,
                end: bases,
            },
        });
        item
    }
}
