//! Functions with and without a name, and their parameters.

use super::super::super::answer::Reason;
use super::super::super::facts::{
    ClosureMark, FunctionFlags, FunctionMark, ItemKind, NameMark, NameReach, NodeIndex, NodeKind,
    Operator, ParameterKind, ParameterMark, Rows, TokenKind, TokenSpan, Visibility,
};
use super::{Go, Scope, length};

/// What stands between the name and the body.
#[derive(Clone, Copy)]
pub(super) struct Signature {
    parameters: Rows,
    /// The results when they have names. Their rows are taken off after the body has started.
    named_results: Rows,
    result: Option<TokenSpan>,
}

impl Go<'_> {
    /// `func (t T) Name[P any](a int) error { ... }`.
    pub(super) fn function(&mut self) -> Result<(), Reason> {
        let Some(name) = self.function_name() else {
            return Ok(());
        };
        let first = self.reader.place();
        let node = self.reader.open(NodeKind::Function)?;
        self.change(node, name, 0);
        self.reader.step()?;
        let start = length(&self.reader.tree().parameters);
        let mut owner = None;
        if self.reader.is_operator(Operator::ParenOpen) {
            self.receiver()?;
            owner = self.type_of_receiver(start)?;
        }
        let row = self.function_mark(node, name, first, owner);
        let outer = self.scope;
        self.scope = Scope {
            function: Some(row),
            item: self.item_of(row),
            loops: 0,
            is_local: true,
        };
        self.reader.step()?;
        if self.reader.is_operator(Operator::BracketOpen) {
            self.type_parameters(NameReach::Function)?;
        }
        let mut signature = self.signature()?;
        signature.parameters.start = start;
        let signature_end = self.reader.last();
        let mut flags = FunctionFlags::NO_BODY;
        if self.reader.is_operator(Operator::BraceOpen) {
            flags = FunctionFlags::default();
            self.block(signature.named_results)?;
        }
        self.take_off(signature.named_results.start);
        self.finish_function(row, signature, signature_end, flags);
        self.reader.close(node);
        self.scope = outer;
        Ok(())
    }

    /// The name of the function that starts here, when it has one.
    fn function_name(&self) -> Option<u32> {
        let mut name = self.reader.place() + 1;
        let tokens = self.reader.tokens();
        if self.reader.ahead(1) == (TokenKind::Operator, Operator::ParenOpen.code()) {
            // Without a partner this is larger than each place.
            name = tokens.mate.get(name as usize)?.checked_add(1)?;
        }
        (tokens.kind.get(name as usize) == Some(&TokenKind::Name)).then_some(name)
    }

    /// Writes the mark and the item of a function. [`Go::finish_function`] fills in the rest.
    fn function_mark(&mut self, node: NodeIndex, name: u32, first: u32, owner: Option<u32>) -> u32 {
        let span = TokenSpan { first, last: name };
        let item = self.item(name, ItemKind::Function, span);
        let tree = self.reader.tree();
        if let Some(own) = tree.items.get_mut(item as usize) {
            own.owner = owner;
            own.signature.first = first;
        }
        tree.functions.push(FunctionMark {
            node,
            name,
            span,
            owner,
            item,
            parameters: Rows::default(),
            result: None,
            flags: FunctionFlags::default(),
        });
        length(&tree.functions) - 1
    }

    fn item_of(&mut self, function: u32) -> Option<u32> {
        let functions = &self.reader.tree().functions;
        functions.get(function as usize).map(|own| own.item)
    }

    fn finish_function(
        &mut self,
        row: u32,
        signature: Signature,
        signature_end: u32,
        mut flags: FunctionFlags,
    ) {
        if self.is_test(row, signature) {
            flags = flags.with(FunctionFlags::TEST);
        }
        let last = self.reader.last();
        let tree = self.reader.tree();
        let Some(own) = tree.functions.get_mut(row as usize) else {
            return;
        };
        own.span.last = last;
        own.parameters = signature.parameters;
        own.result = signature.result;
        let node = own.node;
        if let Some(item) = tree.items.get_mut(own.item as usize) {
            item.span.last = last;
            item.signature.last = signature_end;
            if item.visibility == Visibility::Public {
                flags = flags.with(FunctionFlags::PUBLIC);
            }
        }
        own.flags = flags;
        self.set_count(node, signature.parameters.len());
    }

    /// What `go test` runs: `TestX`, `BenchmarkX` and `FuzzX` with their parameter, and `ExampleX`
    /// without one.
    fn is_test(&mut self, row: u32, signature: Signature) -> bool {
        let tree = self.reader.tree();
        let Some(own) = tree.functions.get(row as usize) else {
            return false;
        };
        let (name, is_method) = (own.name, own.owner.is_some());
        let parameters = signature.parameters.of(&tree.parameters);
        let written = parameters.first().and_then(|first| first.written);
        let count = parameters.len();
        let text = self.reader.text(name);
        let is_name = |prefix: &[u8]| {
            let rest = text.strip_prefix(prefix);
            rest.is_some_and(|rest| !rest.first().is_some_and(u8::is_ascii_lowercase))
        };
        if is_method || signature.result.is_some() {
            return false;
        }
        if count == 0 {
            return is_name(b"Example");
        }
        let Some(span) = written.filter(|span| count == 1 && span.last == span.first + 3) else {
            return false;
        };
        (is_name(b"Test") || is_name(b"Benchmark") || is_name(b"Fuzz"))
            && self.reader.text(span.first) == b"*"
            && self.reader.text(span.first + 1) == b"testing"
    }

    fn receiver(&mut self) -> Result<(), Reason> {
        let rows = self.parameters()?;
        let parameters = &mut self.reader.tree().parameters;
        // More than one is wrong, and the others would count as real parameters.
        parameters.truncate(rows.start as usize + 1);
        if let Some(own) = parameters.get_mut(rows.start as usize) {
            own.kind = ParameterKind::Receiver;
        }
        Ok(())
    }

    /// The item for the type of the receiver at this row: the name behind `*` and round brackets.
    fn type_of_receiver(&mut self, row: u32) -> Result<Option<u32>, Reason> {
        let own = self.reader.tree().parameters.get(row as usize).copied();
        let Some(span) = own.and_then(|own| own.written) else {
            return Ok(None);
        };
        self.reader
            .fuel()
            .draw(u64::from(span.last - span.first) + 1)?;
        let tokens = self.reader.tokens();
        let marks = [Operator::Star.code(), Operator::ParenOpen.code()];
        let mut places = (span.first..=span.last).map(|place| place as usize);
        let name = places.find(|&place| {
            let is_mark =
                tokens.kind[place] == TokenKind::Operator && marks.contains(&tokens.value[place]);
            !is_mark
        });
        let Some(name) = name.filter(|&name| tokens.kind[name] == TokenKind::Name) else {
            return Ok(None);
        };
        let dot = (TokenKind::Operator, Operator::Dot.code());
        if (tokens.kind[name + 1], tokens.value[name + 1]) == dot {
            // A type of another package has no methods here.
            return Ok(None);
        }
        // In `List[K, V]` the names are new ones.
        let first = u32::try_from(name).unwrap_or(u32::MAX);
        for (token, kind) in (first..=span.last).zip(&tokens.kind[name..]).skip(1) {
            if *kind == TokenKind::Name {
                self.reader.tree().names.push(NameMark {
                    token,
                    reach: NameReach::Function,
                });
            }
        }
        Ok(Some(self.owner_of_methods(first)))
    }

    /// A method of an interface: a function without a body. It stands at its name.
    pub(super) fn interface_method(&mut self, owner: u32) -> Result<(), Reason> {
        let name = self.reader.place();
        let node = self.reader.open(NodeKind::Function)?;
        let row = self.function_mark(node, name, name, Some(owner));
        self.reader.step()?;
        let signature = self.signature()?;
        let end = self.reader.last();
        self.take_off(signature.named_results.start);
        self.finish_function(row, signature, end, FunctionFlags::NO_BODY);
        self.reader.close(node);
        Ok(())
    }

    /// A function in an expression, or only its type. The keyword is here.
    pub(super) fn closure_or_type(&mut self) -> Result<(), Reason> {
        let first = self.reader.place();
        self.reader.step()?;
        let signature = self.signature()?;
        let start = signature.parameters.start;
        if !self.reader.is_operator(Operator::BraceOpen) {
            self.take_off(start);
            return Ok(());
        }
        let node = self.reader.open(NodeKind::Closure)?;
        self.change(node, first, 0);
        self.set_count(node, signature.parameters.len());
        let function = self.scope.function;
        let closures = &mut self.reader.tree().closures;
        let row = closures.len();
        closures.push(ClosureMark {
            node,
            span: TokenSpan { first, last: first },
            function,
        });
        let outer = self.scope;
        self.scope.is_local = true;
        let is_header = std::mem::take(&mut self.is_header);
        self.block(Rows {
            start,
            end: signature.named_results.end,
        })?;
        self.take_off(start);
        self.is_header = is_header;
        self.scope = outer;
        self.reader.close(node);
        let last = self.reader.last();
        if let Some(closure) = self.reader.tree().closures.get_mut(row) {
            closure.span.last = last;
        }
        Ok(())
    }

    /// `(a int) (n int, err error)`. The rows of both stay at the end of `Tree::parameters`, and
    /// the caller takes off what it does not keep.
    pub(super) fn signature(&mut self) -> Result<Signature, Reason> {
        let parameters = self.parameters()?;
        let first = self.reader.place();
        let mut named_results = Rows {
            start: parameters.end,
            end: parameters.end,
        };
        if self.reader.is_operator(Operator::ParenOpen) {
            named_results = self.parameters()?;
        } else if self.starts_type() {
            self.any_type()?;
        }
        let last = self.reader.last();
        Ok(Signature {
            parameters,
            named_results,
            result: (last >= first).then_some(TokenSpan { first, last }),
        })
    }

    /// Takes off all rows of `Tree::parameters` from `start` on.
    pub(super) fn take_off(&mut self, start: u32) {
        self.reader.tree().parameters.truncate(start as usize);
    }

    /// The parameters in the type of a function. Their names only explain it.
    pub(super) fn parameters_of_type(&mut self) -> Result<(), Reason> {
        let rows = self.parameters()?;
        let tree = self.reader.tree();
        let names = rows.of(&tree.parameters).iter().filter_map(|own| own.name);
        tree.names.extend(names.map(|token| NameMark {
            token,
            reach: NameReach::Nowhere,
        }));
        self.take_off(rows.start);
        Ok(())
    }

    /// `(a, b int, c ...string)` or `(int, string)`.
    pub(super) fn parameters(&mut self) -> Result<Rows, Reason> {
        let start = length(&self.reader.tree().parameters);
        let Some(end) = self.open_group()? else {
            return Ok(Rows { start, end: start });
        };
        let mut has_names = false;
        while self.reader.place() < end {
            has_names |= self.parameter()?;
            if !self.reader.eat_operator(Operator::Comma)? {
                break;
            }
        }
        self.close_group(end)?;
        if has_names {
            self.share_types(start);
        }
        Ok(Rows {
            start,
            end: length(&self.reader.tree().parameters),
        })
    }

    /// True when it has a name and a type. A name alone looks like a type.
    fn parameter(&mut self) -> Result<bool, Reason> {
        let mut name = None;
        if self.is_name_before_type() {
            name = Some(self.reader.place());
            self.reader.step()?;
        }
        let first = self.reader.place();
        let kind = if self.reader.eat_operator(Operator::Ellipsis)? {
            ParameterKind::Rest
        } else {
            ParameterKind::Needed
        };
        self.any_type()?;
        let last = self.reader.last();
        self.reader.tree().parameters.push(ParameterMark {
            name,
            written: (last >= first).then_some(TokenSpan { first, last }),
            kind,
        });
        Ok(name.is_some())
    }

    /// In `a, b int` the first one was read as a type. When one parameter has a name, all do.
    fn share_types(&mut self, start: u32) {
        let mut written = None;
        let parameters = self.reader.tree().parameters.iter_mut();
        for own in parameters.skip(start as usize).rev() {
            if own.name.is_some() {
                written = own.written;
            } else {
                own.name = own.written.map(|span| span.first);
                own.written = written;
            }
        }
    }

    /// Writes a `Define` for each name in these rows, below one `Statement`.
    pub(super) fn made_names(&mut self, rows: Rows) -> Result<(), Reason> {
        let mut statement = None;
        for row in rows.numbers() {
            let own = self.reader.tree().parameters.get(row as usize).copied();
            let Some(name) = own.and_then(|own| own.name) else {
                continue;
            };
            if self.is_blank(name) {
                continue;
            }
            if statement.is_none() {
                let node = self.reader.open(NodeKind::Statement)?;
                self.change(node, name, 0);
                statement = Some(node);
            }
            self.name_node(NodeKind::Define, name, 0)?;
        }
        if let Some(node) = statement {
            self.reader.close(node);
        }
        Ok(())
    }
}
