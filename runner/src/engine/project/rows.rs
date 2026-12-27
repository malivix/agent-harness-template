//! Turns the marks of a tree into the rows of a record: tokens become lines and names.

use super::super::answer::{LineRange, Reason};
use super::super::facts::{
    Argument, BodyKey, Call, CallForm, CallMark, Counts, FieldUse, FileRecord, FileText, Function,
    FunctionFlags, FunctionMark, Import, ImportName, ImportNameMark, Item, Literal, Load, Member,
    NameId, Node, Parameter, RowId, Rows, SourceLanguage, TokenKind, TokenSpan, TypeDecl,
};
use super::super::names::{Texts, TokenMarks};
use super::looped::looped;
use super::token_facts::TokenFacts;
use super::value_form::value_form;

/// Makes rows for one file.
pub(in crate::engine) struct RowMaker<'a, 'b, 'c> {
    pub(in crate::engine) file: &'a FileText<'a>,
    pub(in crate::engine) facts: &'a TokenFacts,
    pub(in crate::engine) marks: &'a TokenMarks,
    pub(in crate::engine) texts: &'b mut Texts<'c>,
}

impl RowMaker<'_, '_, '_> {
    /// Fills everything but the functions, the uses of names, the copy marks and the notes.
    pub(in crate::engine) fn fill(&mut self, record: &mut FileRecord) -> Result<(), Reason> {
        record.parameters = self.parameters()?;
        record.items = self.items()?;
        self.types(record)?;
        record.field_uses = self.field_uses()?;
        self.imports(record)?;
        self.calls(record)?;
        record.loads = self.loads()?;
        record.arguments = self.arguments()?;
        record.literals = self.literals()?;
        Ok(())
    }

    /// The row of a function.
    pub(in crate::engine) fn function(
        &mut self,
        mark: &FunctionMark,
        body: BodyKey,
        counts: Counts,
        more: FunctionFlags,
    ) -> Result<Function, Reason> {
        Ok(Function {
            name: self.texts.declared(mark.name)?,
            item: mark.item,
            owner: mark.owner.map(RowId::new),
            lines: self.lines(mark.span),
            body,
            parameters: mark.parameters,
            result: self.optional(mark.result)?,
            flags: mark.flags.with(more),
            counts,
        })
    }

    fn parameters(&mut self) -> Result<Box<[Parameter]>, Reason> {
        let marks = self.file.tree.parameters.iter();
        let rows = marks.map(|mark| {
            Ok(Parameter {
                name: mark.name.map(|name| self.texts.token(name)).transpose()?,
                written: self.optional(mark.written)?,
                kind: mark.kind,
            })
        });
        rows.collect()
    }

    fn items(&mut self) -> Result<Box<[Item]>, Reason> {
        let marks = self.file.tree.items.iter();
        let rows = marks.map(|mark| {
            Ok(Item {
                name: self.texts.declared(mark.name)?,
                kind: mark.kind,
                visibility: mark.visibility,
                signature: self.texts.written(mark.signature)?,
                owner: mark.owner.map(RowId::new),
                is_local: mark.is_local,
                lines: self.lines(mark.span),
            })
        });
        rows.collect()
    }

    fn types(&mut self, record: &mut FileRecord) -> Result<(), Reason> {
        let tree = self.file.tree;
        let types = tree.types.iter().map(|mark| TypeDecl {
            item: mark.item,
            form: mark.form,
            members: mark.members,
            bases: mark.bases,
        });
        record.types = types.collect();
        let members = tree.members.iter().map(|mark| {
            Ok(Member {
                name: self.texts.declared(mark.name)?,
                written: self.optional(mark.written)?,
                kind: mark.kind,
                line: self.line(mark.name),
            })
        });
        record.members = members.collect::<Result<_, Reason>>()?;
        let bases = tree.bases.iter().map(|&span| self.texts.written(span));
        record.bases = bases.collect::<Result<_, Reason>>()?;
        Ok(())
    }

    fn field_uses(&mut self) -> Result<Box<[FieldUse]>, Reason> {
        let marks = self.file.tree.field_uses.iter();
        let rows = marks.map(|mark| {
            Ok(FieldUse {
                function: mark.function.map(RowId::new),
                receiver: self.texts.shortened(mark.receiver)?,
                field: self.texts.token(mark.field)?,
                access: mark.access,
                line: self.line(mark.field),
            })
        });
        rows.collect()
    }

    fn imports(&mut self, record: &mut FileRecord) -> Result<(), Reason> {
        let tree = self.file.tree;
        record.import_names = self.brought(&tree.import_names)?;
        record.exports = self.brought(&tree.exports)?;
        let imports = tree.imports.iter().map(|mark| {
            Ok(Import {
                path: self.import_path(mark.path)?,
                names: mark.names,
                here: mark.here.map(|here| self.texts.token(here)).transpose()?,
                file: mark
                    .file
                    .map(|file| self.texts.unquoted(file))
                    .transpose()?,
                owner: mark.owner.map(RowId::new),
                level: mark.level,
                form: mark.form,
                kind: mark.kind,
                hands_on: mark.hands_on,
                is_global: mark.is_global,
                line: self.line(mark.token),
            })
        });
        record.imports = imports.collect::<Result<_, Reason>>()?;
        Ok(())
    }

    fn brought(&mut self, marks: &[ImportNameMark]) -> Result<Box<[ImportName]>, Reason> {
        let names = marks.iter().map(|mark| {
            let name = self.texts.token(mark.name)?;
            let here = mark.here.map(|here| self.texts.token(here)).transpose()?;
            Ok(ImportName {
                name,
                here: here.unwrap_or(name),
            })
        });
        names.collect()
    }

    fn import_path(&mut self, path: Rows) -> Result<NameId, Reason> {
        let tokens = path.of(&self.file.tree.segments);
        match (self.file.language, tokens) {
            (SourceLanguage::Rust, _) => self.texts.joined(tokens, "::"),
            (SourceLanguage::Python, _) => self.texts.joined(tokens, "."),
            (_, &[token]) => self.texts.unquoted(token),
            _ => self.texts.joined(tokens, "."),
        }
    }

    fn calls(&mut self, record: &mut FileRecord) -> Result<(), Reason> {
        let tree = self.file.tree;
        let mut names = Vec::with_capacity(tree.segments.len());
        let mut calls = Vec::with_capacity(tree.calls.len());
        for mark in &tree.calls {
            let start = position(names.len());
            for &token in mark.callee.of(&tree.segments) {
                names.push(self.texts.token(token)?);
            }
            let node = tree.nodes.get(mark.node.index());
            calls.push(Call {
                function: mark.function.map(RowId::new),
                callee: Rows {
                    start,
                    end: position(names.len()),
                },
                arguments: mark.arguments,
                line: node.map_or(1, |node| self.line(node.token)),
                loop_depth: mark.loop_depth,
                form: match node {
                    Some(node) if node.has(Node::MACRO) => CallForm::Macro,
                    _ if mark.is_partial => CallForm::Partial,
                    _ => CallForm::Whole,
                },
                is_awaited: mark.is_awaited,
            });
        }
        (record.calls, record.callee_names) = (calls.into(), names.into());
        Ok(())
    }

    fn loads(&mut self) -> Result<Box<[Load]>, Reason> {
        let (tree, tokens) = (self.file.tree, self.file.tokens);
        let loads = tree.calls.iter().filter_map(|call| {
            let arguments = call.arguments.of(&tree.arguments);
            let first = arguments.first()?;
            let place = tree.nodes.get(call.node.index())?.token;
            // `import_module(package=a, name=b)`: the order is free.
            let is_name = |token: u32| tokens.text(token, self.file.text) == b"name";
            let named = arguments.iter().find(|own| own.name.is_some_and(is_name));
            let path = named.or_else(|| first.name.is_none().then_some(first));
            self.is_load(call)
                .then_some((place, path.map(|own| own.value)))
        });
        let loads: Vec<(u32, Option<TokenSpan>)> = loads.collect();
        if loads.is_empty() {
            return Ok(Box::default());
        }
        // Where each function without a name starts, and how far those up to it reach.
        let mut closures: Vec<_> = tree.closures.iter().map(|own| own.span).collect();
        closures.sort_unstable_by_key(|span| span.first);
        let mut most = 0;
        for span in &mut closures {
            most = most.max(span.last);
            span.last = most;
        }
        let mut found = Vec::new();
        for (place, value) in loads {
            let before = closures.partition_point(|span| span.first <= place);
            if before > 0 && closures[before - 1].last >= place {
                continue;
            }
            let line = self.line(place);
            let Some(value) = value else {
                found.push(Load { path: None, line });
                continue;
            };
            let is_text = value.first == value.last
                && tokens.kind.get(value.first as usize) == Some(&TokenKind::Text);
            if is_text && self.file.language != SourceLanguage::Python {
                // It has its row as an import.
                continue;
            }
            let is_single = value.first == value.last;
            let names = if is_text {
                Some(vec![value.first])
            } else if is_single && self.file.language == SourceLanguage::Python {
                looped(self.file, value.first)
            } else {
                None
            };
            let names = names.filter(|names| names.iter().all(|name| self.is_module(*name)));
            let Some(names) = names else {
                found.push(Load { path: None, line });
                continue;
            };
            for name in names {
                let path = Some(self.texts.unquoted(name)?);
                found.push(Load { path, line });
            }
        }
        Ok(found.into())
    }

    /// True for a text in plain quotes with the whole name of a module. What `.a` starts from is
    /// another argument.
    fn is_module(&self, token: u32) -> bool {
        let is_part = |sign: &u8| sign.is_ascii_alphanumeric() || matches!(sign, b'_' | b'.');
        match self.file.tokens.text(token, self.file.text) {
            [b'"' | b'\'', name @ .., b'"' | b'\''] => {
                !matches!(name, [] | [b'.', ..]) && name.iter().all(is_part)
            }
            _ => false,
        }
    }

    /// True for a call that loads a module, and that stands in no function with a name.
    fn is_load(&self, call: &CallMark) -> bool {
        let tree = self.file.tree;
        if call.function.is_some() || call.is_partial {
            return false;
        }
        let text = |token: &u32| self.file.tokens.text(*token, self.file.text);
        let callee = call.callee.of(&tree.segments);
        match self.file.language {
            SourceLanguage::Python => match callee {
                [name] => matches!(text(name), b"import_module" | b"__import__"),
                [module, name] => text(module) == b"importlib" && text(name) == b"import_module",
                _ => false,
            },
            SourceLanguage::TypeScript | SourceLanguage::Script | SourceLanguage::JavaScript => {
                matches!(callee, [name] if matches!(text(name), b"require" | b"import"))
            }
            SourceLanguage::Rust | SourceLanguage::Go => false,
        }
    }

    fn arguments(&mut self) -> Result<Box<[Argument]>, Reason> {
        let marks = self.file.tree.arguments.iter();
        let rows = marks.map(|mark| {
            let (form, has_value) = value_form(self.file.tokens, self.marks, mark.value);
            let value = has_value.then(|| self.texts.shortened(mark.value));
            Ok(Argument {
                name: mark.name.map(|name| self.texts.token(name)).transpose()?,
                form,
                value: value.transpose()?,
            })
        });
        rows.collect()
    }

    fn literals(&mut self) -> Result<Box<[Literal]>, Reason> {
        // Equal numbers and texts have one number in the file, so each is hashed only once.
        let mut known: Vec<Option<NameId>> = vec![None; self.facts.codes.len()];
        let marks = self.file.tree.literals.iter();
        let rows = marks.map(|mark| {
            let index = mark.token as usize;
            let number = self.facts.number.get(index).copied();
            // The start of a template has the number of all templates.
            let is_template = self.file.tokens.kind.get(index) == Some(&TokenKind::TemplateStart);
            let number = number.filter(|_| !is_template);
            let known = number.and_then(|number| known.get_mut(number as usize));
            let text = match known {
                Some(&mut Some(text)) => text,
                Some(free) => *free.insert(self.texts.literal(mark.token)?),
                None => self.texts.literal(mark.token)?,
            };
            Ok(Literal {
                text,
                function: mark.function.map(RowId::new),
                line: self.line(mark.token),
                usage: mark.usage,
            })
        });
        rows.collect()
    }

    fn optional(&mut self, span: Option<TokenSpan>) -> Result<Option<NameId>, Reason> {
        span.map(|span| self.texts.written(span)).transpose()
    }

    fn line(&self, token: u32) -> u32 {
        let line = self.facts.line.get(token as usize);
        line.or(self.facts.line.last()).copied().unwrap_or(1)
    }

    /// From the line of the first token to the last line of the last one.
    fn lines(&self, span: TokenSpan) -> LineRange {
        let first = self.line(span.first);
        let mut last = span.last as usize;
        // A block of Python ends with tokens that nobody wrote, and they stand on the next line.
        while last > span.first as usize
            && self.facts.number.get(last) == Some(&TokenFacts::UNWRITTEN)
        {
            last -= 1;
        }
        let last = if last < self.facts.line.len() {
            self.facts.last_line(self.file.tokens, last)
        } else {
            self.line(span.last)
        };
        LineRange {
            first,
            last: last.max(first),
        }
    }
}

pub(super) fn position(length: usize) -> u32 {
    // A file has at most 2 million tokens, and each name is one.
    u32::try_from(length).unwrap_or(u32::MAX)
}
