//! A tiny language for tests: enough of Rust to write a record test as code and not as numbers.
//!
//! The real readers are other packages. This one writes the shapes of `NodeKind` by hand, for
//! `use`, `fn`, `if`, `while`, `loop`, `match`, `return`, `break`, `continue`, `let`, calls,
//! closures, `?`, `&&` and `||`.

use super::super::answer::Reason;
use super::super::facts::{
    ArgumentMark, CallMark, ClosureMark, FunctionFlags, FunctionMark, ImportKind, ImportMark,
    ItemKind, ItemMark, Keyword, LiteralMark, LiteralUse, Node, NodeIndex, NodeKind, Operator,
    ParameterKind, ParameterMark, Rows, SourceLanguage, TokenKind, TokenSpan, Tokens, Tree,
    Visibility,
};
use super::super::read::Steps;
use super::super::{Fuel, LineBreaks, Scanner, TreeReader};

type Done = Result<(), Reason>;

/// Reads a file of the small language. It has the form that `read` takes.
pub(in crate::engine) fn parse(
    language: SourceLanguage,
    text: &[u8],
    tokens: &mut Tokens,
    tree: &mut Tree,
) -> Result<Steps, Reason> {
    let mut lexer = Fuel::for_text(text.len());
    lex(language, text, &mut lexer, tokens)?;
    let mut fuel = Fuel::for_tree(tokens.len());
    let mut small = Small {
        reader: TreeReader::new(text, tokens, &mut fuel, tree),
        function: None,
        loops: 0,
    };
    small.file()?;
    Ok(Steps {
        lexer: lexer.spent(),
        tree: fuel.spent(),
    })
}

#[expect(clippy::panic_in_result_fn, reason = "the fault that tests plant")]
fn lex(language: SourceLanguage, text: &[u8], fuel: &mut Fuel, into: &mut Tokens) -> Done {
    // A panic of a reader is a case of its own.
    assert!(!text.starts_with(b"PANIC"), "a planted fault");
    let mut scanner = Scanner::new(language, text, &[], fuel, into)?;
    while let Some(byte) = scanner.peek() {
        let start = scanner.place();
        match byte {
            b' ' | b'\n' => scanner.bump(1)?,
            b'/' if scanner.ahead(1) == Some(b'/') => {
                scanner.skip_line()?;
                scanner.comment(start);
            }
            b'"' => {
                scanner.bump(1)?;
                if scanner.quoted(b'"', LineBreaks::Pass)? {
                    scanner.emit(TokenKind::Text, 0, start)?;
                } else {
                    scanner.gap(start, Reason::UnknownForm);
                }
            }
            b'0'..=b'9' => {
                scanner.take_while(|next| next.is_ascii_alphanumeric())?;
                scanner.emit(TokenKind::Number, 0, start)?;
            }
            _ if byte.is_ascii_alphabetic() || byte == b'_' => {
                scanner.take_while(|next| next.is_ascii_alphanumeric() || next == b'_')?;
                scanner.word(start)?;
            }
            _ if scanner.operator()?.is_some() => {}
            _ => scanner.unknown_byte()?,
        }
    }
    scanner.finish()
}

struct Small<'a> {
    reader: TreeReader<'a>,
    function: Option<u32>,
    loops: u8,
}

fn count(length: usize) -> u32 {
    u32::try_from(length).unwrap()
}

impl Small<'_> {
    fn file(&mut self) -> Done {
        while !self.reader.at_end() {
            let since = self.reader.place();
            match self.reader.keyword() {
                Some(Keyword::Use) => self.import()?,
                Some(Keyword::Fn) => self.declared()?,
                Some(Keyword::Const) => {
                    self.reader.step()?;
                    self.simple()?;
                }
                _ => {}
            }
            self.reader.moved(since)?;
        }
        Ok(())
    }

    fn import(&mut self) -> Done {
        let token = self.reader.place();
        self.reader.step()?;
        let start = count(self.reader.tree().segments.len());
        while self.reader.kind() == TokenKind::Name {
            let name = self.reader.place();
            self.reader.tree().segments.push(name);
            self.reader.step()?;
            self.reader.eat_operator(Operator::PathSeparator)?;
        }
        let end = count(self.reader.tree().segments.len());
        self.reader.tree().imports.push(ImportMark::new(
            token,
            Rows { start, end },
            ImportKind::Normal,
        ));
        self.reader.eat_operator(Operator::Semicolon)?;
        Ok(())
    }

    fn declared(&mut self) -> Done {
        let first = self.reader.place();
        self.reader.step()?;
        let node = self.reader.open(NodeKind::Function)?;
        let name = self.reader.place();
        self.reader.step()?;
        let row = count(self.reader.tree().functions.len());
        let item = count(self.reader.tree().items.len());
        let own = TokenSpan { first, last: first };
        self.reader.tree().items.push(ItemMark {
            name,
            kind: ItemKind::Function,
            visibility: Visibility::Private,
            signature: own,
            span: own,
            is_local: self.function.is_some(),
            owner: None,
        });
        self.reader.tree().functions.push(FunctionMark {
            node,
            name,
            span: own,
            owner: None,
            item,
            parameters: Rows::default(),
            result: None,
            flags: FunctionFlags::default(),
        });
        let parameters = self.parameters(Operator::ParenOpen, Operator::ParenClose)?;
        let around = (self.function.replace(row), std::mem::take(&mut self.loops));
        self.block(0)?;
        (self.function, self.loops) = around;
        self.reader.close(node);
        let span = TokenSpan {
            first,
            last: self.reader.last(),
        };
        let tree = self.reader.tree();
        tree.functions[row as usize].span = span;
        tree.functions[row as usize].parameters = parameters;
        tree.items[item as usize].span = span;
        Ok(())
    }

    fn parameters(&mut self, open: Operator, close: Operator) -> Result<Rows, Reason> {
        let start = count(self.reader.tree().parameters.len());
        self.reader.eat_operator(open)?;
        while self.reader.kind() == TokenKind::Name {
            let name = self.reader.place();
            self.reader.tree().parameters.push(ParameterMark {
                name: Some(name),
                written: None,
                kind: ParameterKind::Needed,
            });
            self.reader.step()?;
            self.reader.eat_operator(Operator::Comma)?;
        }
        self.reader.eat_operator(close)?;
        let end = count(self.reader.tree().parameters.len());
        Ok(Rows { start, end })
    }

    fn block(&mut self, flags: u8) -> Done {
        self.reader.enter()?;
        let node = self.reader.open(NodeKind::Block)?;
        self.flag(node, flags);
        if self.reader.eat_operator(Operator::BraceOpen)? {
            while !self.reader.is_operator(Operator::BraceClose) && !self.reader.at_end() {
                let since = self.reader.place();
                self.statement()?;
                self.reader.moved(since)?;
            }
            self.reader.eat_operator(Operator::BraceClose)?;
        }
        self.reader.close(node);
        self.reader.leave();
        Ok(())
    }

    fn flag(&mut self, node: NodeIndex, flags: u8) {
        self.reader.node(node).unwrap().flags |= flags;
    }

    fn statement(&mut self) -> Done {
        match self.reader.keyword() {
            Some(Keyword::Fn) => self.declared(),
            Some(Keyword::If) => self.branch(),
            Some(Keyword::While | Keyword::Loop) => self.round(),
            Some(Keyword::Match) => self.choice(),
            Some(Keyword::Return) => self.leaving(NodeKind::Return),
            Some(Keyword::Break) => self.leaving(NodeKind::Break),
            Some(Keyword::Continue) => self.leaving(NodeKind::Continue),
            _ => self.simple(),
        }
    }

    fn branch(&mut self) -> Done {
        let mut open = Vec::new();
        loop {
            let node = self.reader.open(NodeKind::If)?;
            self.flag(node, if open.is_empty() { 0 } else { Node::CHAINED });
            open.push(node);
            self.reader.step()?;
            self.condition()?;
            self.block(0)?;
            if !self.reader.eat_keyword(Keyword::Else)? {
                break;
            }
            if !self.reader.is_keyword(Keyword::If) {
                self.block(Node::ELSE)?;
                break;
            }
        }
        for node in open.into_iter().rev() {
            self.reader.close(node);
        }
        Ok(())
    }

    fn round(&mut self) -> Done {
        let node = self.reader.open(NodeKind::Loop)?;
        let is_endless = self.reader.is_keyword(Keyword::Loop);
        self.reader.step()?;
        if is_endless {
            self.flag(node, Node::ENDLESS);
        } else {
            self.condition()?;
        }
        self.loops += 1;
        self.block(0)?;
        self.loops -= 1;
        self.reader.close(node);
        Ok(())
    }

    /// `match a { b {} c {} _ {} }`.
    fn choice(&mut self) -> Done {
        let node = self.reader.open(NodeKind::Switch)?;
        self.reader.step()?;
        self.condition()?;
        self.reader.eat_operator(Operator::BraceOpen)?;
        while matches!(self.reader.kind(), TokenKind::Name | TokenKind::Number) {
            let place = self.reader.place();
            let kind = if self.reader.text(place) == b"_" {
                NodeKind::DefaultArm
            } else {
                NodeKind::Arm
            };
            let arm = self.reader.open(kind)?;
            self.reader.leaf(NodeKind::Condition)?;
            self.reader.step()?;
            self.block(0)?;
            self.reader.close(arm);
        }
        self.reader.eat_operator(Operator::BraceClose)?;
        self.reader.close(node);
        Ok(())
    }

    fn leaving(&mut self, kind: NodeKind) -> Done {
        let node = self.reader.open(kind)?;
        self.reader.step()?;
        self.expression()?;
        self.reader.eat_operator(Operator::Semicolon)?;
        self.reader.close(node);
        Ok(())
    }

    fn condition(&mut self) -> Done {
        let node = self.reader.open(NodeKind::Condition)?;
        self.expression()?;
        self.reader.close(node);
        Ok(())
    }

    fn simple(&mut self) -> Done {
        let node = self.reader.open(NodeKind::Statement)?;
        let is_new = self.reader.eat_keyword(Keyword::Let)?;
        if self.reader.kind() == TokenKind::Name
            && self.reader.ahead(1) == (TokenKind::Operator, Operator::Equal.code())
        {
            self.reader.leaf(if is_new {
                NodeKind::Define
            } else {
                NodeKind::Assign
            })?;
            self.reader.step()?;
            self.reader.step()?;
        }
        self.expression()?;
        self.reader.eat_operator(Operator::Semicolon)?;
        self.reader.close(node);
        Ok(())
    }

    /// Parts with operators between them.
    fn expression(&mut self) -> Done {
        let mut last = None;
        loop {
            self.part()?;
            let operator = self.reader.operator();
            let kind = match operator {
                Some(Operator::And) => Some(NodeKind::And),
                Some(Operator::Or) => Some(NodeKind::Or),
                Some(Operator::Plus | Operator::Minus | Operator::Less | Operator::Same) => None,
                _ => return Ok(()),
            };
            if let Some(kind) = kind {
                let node = self.reader.leaf(kind)?;
                self.flag(
                    node,
                    if last == Some(kind) {
                        0
                    } else {
                        Node::RUN_START
                    },
                );
                last = Some(kind);
            }
            self.reader.step()?;
        }
    }

    fn part(&mut self) -> Done {
        match (self.reader.kind(), self.reader.operator()) {
            (TokenKind::Number | TokenKind::Text, _) => {
                let mark = LiteralMark {
                    token: self.reader.place(),
                    function: self.function,
                    usage: LiteralUse::Other,
                };
                self.reader.tree().literals.push(mark);
                self.reader.step()?;
            }
            (TokenKind::Name, _) => self.chain()?,
            (_, Some(Operator::BitOr)) => self.closure()?,
            (_, Some(Operator::ParenOpen)) => {
                self.reader.enter()?;
                self.reader.step()?;
                self.expression()?;
                self.reader.eat_operator(Operator::ParenClose)?;
                self.reader.leave();
            }
            _ => return Ok(()),
        }
        while self.reader.is_operator(Operator::Question) {
            let node = self.reader.leaf(NodeKind::Return)?;
            self.flag(node, Node::ON_ERROR);
            self.reader.step()?;
        }
        Ok(())
    }

    fn chain(&mut self) -> Done {
        let start = count(self.reader.tree().segments.len());
        loop {
            let name = self.reader.place();
            self.reader.tree().segments.push(name);
            self.reader.step()?;
            if !self.reader.eat_operator(Operator::Dot)? {
                break;
            }
        }
        if !self.reader.is_operator(Operator::ParenOpen) {
            self.reader.tree().segments.truncate(start as usize);
            return Ok(());
        }
        let callee = Rows {
            start,
            end: count(self.reader.tree().segments.len()),
        };
        self.call(callee)
    }

    fn call(&mut self, callee: Rows) -> Done {
        self.reader.enter()?;
        let node = self.reader.open(NodeKind::Call)?;
        let name = self.reader.last();
        self.reader.node(node).unwrap().token = name;
        let row = self.reader.tree().calls.len();
        self.reader.tree().calls.push(CallMark {
            node,
            function: self.function,
            callee,
            is_partial: false,
            arguments: Rows::default(),
            loop_depth: self.loops,
            is_awaited: false,
        });
        self.reader.step()?;
        let mut arguments = Vec::new();
        while !self.reader.is_operator(Operator::ParenClose) && !self.reader.at_end() {
            let first = self.reader.place();
            self.expression()?;
            self.reader.moved(first)?;
            arguments.push(ArgumentMark {
                name: None,
                value: TokenSpan {
                    first,
                    last: self.reader.last(),
                },
            });
            self.reader.eat_operator(Operator::Comma)?;
        }
        self.reader.eat_operator(Operator::ParenClose)?;
        self.reader.close(node);
        let tree = self.reader.tree();
        let start = count(tree.arguments.len());
        tree.arguments.extend(arguments);
        let end = count(tree.arguments.len());
        tree.calls[row].arguments = Rows { start, end };
        self.reader.leave();
        Ok(())
    }

    fn closure(&mut self) -> Done {
        let first = self.reader.place();
        let node = self.reader.open(NodeKind::Closure)?;
        self.parameters(Operator::BitOr, Operator::BitOr)?;
        self.block(0)?;
        self.reader.close(node);
        let mark = ClosureMark {
            node,
            span: TokenSpan {
                first,
                last: self.reader.last(),
            },
            function: self.function,
        };
        self.reader.tree().closures.push(mark);
        Ok(())
    }
}
