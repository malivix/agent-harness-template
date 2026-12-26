//! Statements. Each function here says whether control can pass the end of what it read: that
//! is how an arm of a `switch` knows whether it goes on into the next one.

use super::super::super::answer::Reason;
use super::super::super::facts::{
    Keyword, Node, NodeIndex, NodeKind, Operator, TokenKind, Visibility,
};
use super::Script;
use super::item::{Context, Naming};
use super::pattern::Target;
use super::word::Word;

impl Script<'_> {
    pub(super) fn statement(&mut self) -> Result<bool, Reason> {
        self.reader.enter()?;
        let passes = match self.reader.operator() {
            None if self.reader.kind() == TokenKind::Keyword => self.keyword_statement()?,
            None if self.reader.kind() == TokenKind::Name => self.name_statement()?,
            Some(Operator::BraceOpen) => {
                let node = self.reader.open(NodeKind::Block)?;
                let passes = self.block_inside()?;
                self.reader.close(node);
                passes
            }
            Some(Operator::Semicolon) => {
                self.reader.step()?;
                true
            }
            Some(Operator::At) => {
                let node = self.reader.open(NodeKind::Statement)?;
                self.decorators()?;
                self.statement()?;
                self.reader.close(node);
                true
            }
            _ => self.expression_statement()?,
        };
        self.reader.leave();
        Ok(passes)
    }

    fn expression_statement(&mut self) -> Result<bool, Reason> {
        let node = self.reader.open(NodeKind::Statement)?;
        self.expressions()?;
        self.end_statement()?;
        self.reader.close(node);
        Ok(true)
    }

    /// The statements of the block here. Its node is already open.
    pub(super) fn block_inside(&mut self) -> Result<bool, Reason> {
        let Some(mate) = self.enter_group()? else {
            return Ok(true);
        };
        let mut passes = true;
        while self.reader.place() < mate {
            let since = self.reader.place();
            passes &= self.statement()?;
            self.reader.moved(since)?;
        }
        self.leave_group(mate)?;
        Ok(passes)
    }

    /// The statement that an `if` or a loop runs, always as a `Block`.
    fn branch(&mut self, flags: u8) -> Result<bool, Reason> {
        let node = self.reader.open(NodeKind::Block)?;
        if let Some(node) = self.reader.node(node) {
            node.flags = flags;
        }
        let passes = if self.reader.is_operator(Operator::BraceOpen) {
            self.block_inside()?
        } else {
            self.statement()?
        };
        self.reader.close(node);
        Ok(passes)
    }

    fn keyword_statement(&mut self) -> Result<bool, Reason> {
        if self.starts_variables() {
            self.variables()?;
            return Ok(true);
        }
        match self.reader.keyword() {
            Some(Keyword::If) => return self.if_chain(),
            Some(Keyword::Return) => return self.leaving(NodeKind::Return),
            Some(Keyword::Throw) => return self.leaving(NodeKind::Throw),
            Some(Keyword::Break) => return self.jump(NodeKind::Break),
            Some(Keyword::Continue) => return self.jump(NodeKind::Continue),
            Some(Keyword::Switch) => return self.switch(),
            Some(Keyword::Try) => return self.try_statement(),
            Some(Keyword::For) => return self.for_loop(),
            Some(Keyword::While) => return self.while_loop(),
            Some(Keyword::Do) => return self.do_loop(),
            Some(Keyword::Function) => self.declared_function()?,
            Some(Keyword::Class) => self.declared_class()?,
            Some(Keyword::Enum | Keyword::Const) => self.enumeration()?,
            Some(Keyword::Export) => self.export()?,
            Some(Keyword::Import)
                if !self.is_operator_ahead(1, Operator::ParenOpen)
                    && !self.is_operator_ahead(1, Operator::Dot) =>
            {
                self.import()?;
            }
            Some(Keyword::With) => {
                let node = self.reader.open(NodeKind::Statement)?;
                self.reader.step()?;
                self.condition()?;
                self.reader.close(node);
                return self.branch(0);
            }
            Some(Keyword::Debugger) => {
                let node = self.reader.leaf(NodeKind::Statement)?;
                self.reader.step()?;
                self.end_statement()?;
                self.reader.close(node);
            }
            _ => return self.expression_statement(),
        }
        Ok(true)
    }

    /// Statements that begin with a word which is a name elsewhere.
    fn name_statement(&mut self) -> Result<bool, Reason> {
        if self.is_operator_ahead(1, Operator::Colon) {
            self.reader.step()?;
            self.reader.step()?;
            self.statement()?;
            // A `break` with this label ends here.
            return Ok(true);
        }
        let next = self.reader.ahead(1);
        let is_name = next.0 == TokenKind::Name && self.is_near(1);
        let is_keyword = next.0 == TokenKind::Keyword
            && next.1 != Keyword::In.code()
            && next.1 != Keyword::Instanceof.code()
            && self.is_near(1);
        match self.word_ahead(0) {
            Some(Word::Type) if is_name && self.is_alias() => self.alias()?,
            Some(Word::Interface) if is_name => self.interface()?,
            Some(Word::Namespace) if is_name => self.module()?,
            Some(Word::Module) if is_name || (next.0 == TokenKind::Text && self.is_near(1)) => {
                self.module()?;
            }
            Some(Word::Global) if self.is_operator_ahead(1, Operator::BraceOpen) => {
                self.module()?;
            }
            Some(Word::Declare | Word::Abstract) if is_name || is_keyword => {
                self.reader.step()?;
                return self.statement();
            }
            Some(Word::Async)
                if next == (TokenKind::Keyword, Keyword::Function.code()) && is_keyword =>
            {
                self.declared_function()?;
            }
            Some(Word::Using) if self.starts_variables() => self.variables()?,
            _ => return self.expression_statement(),
        }
        Ok(true)
    }

    fn is_alias(&self) -> bool {
        self.is_operator_ahead(2, Operator::Equal) || self.is_operator_ahead(2, Operator::Less)
    }

    fn declared_function(&mut self) -> Result<(), Reason> {
        let visibility = self.take_export();
        let token = self.reader.place();
        self.function_declaration(Naming {
            token,
            item: None,
            visibility,
        })
    }

    fn declared_class(&mut self) -> Result<(), Reason> {
        let visibility = self.take_export();
        let node = self.reader.open(NodeKind::Statement)?;
        let token = self.reader.place();
        // `export default @a class {}` comes here without a name.
        self.class(Some(Naming {
            token,
            item: None,
            visibility,
        }))?;
        self.reader.close(node);
        Ok(())
    }

    /// `return a;` and `throw a;`.
    fn leaving(&mut self, kind: NodeKind) -> Result<bool, Reason> {
        let node = self.reader.open(kind)?;
        self.reader.step()?;
        if self.is_near(0) && self.starts_operand(0) {
            self.expressions()?;
        }
        self.end_statement()?;
        self.reader.close(node);
        Ok(false)
    }

    fn jump(&mut self, kind: NodeKind) -> Result<bool, Reason> {
        let node = self.reader.leaf(kind)?;
        self.reader.step()?;
        if self.reader.kind() == TokenKind::Name && self.is_near(0) {
            if let Some(node) = self.reader.node(node) {
                node.flags = Node::LABELED;
            }
            self.reader.step()?;
        }
        if kind == NodeKind::Break {
            self.scope.has_break = true;
        }
        self.end_statement()?;
        Ok(false)
    }

    /// The nodes of a chain lie one inside the other and end together, so they wait in a list.
    fn if_chain(&mut self) -> Result<bool, Reason> {
        let base = self.ifs.len();
        let mut passes = false;
        loop {
            let node = self.reader.open(NodeKind::If)?;
            if let Some(node) = self.reader.node(node)
                && self.ifs.len() > base
            {
                node.flags = Node::CHAINED;
            }
            self.ifs.push(node);
            self.reader.step()?;
            self.condition()?;
            passes |= self.branch(0)?;
            if !self.reader.eat_keyword(Keyword::Else)? {
                passes = true;
                break;
            }
            if !self.reader.is_keyword(Keyword::If) {
                passes |= self.branch(Node::ELSE)?;
                break;
            }
        }
        self.close_all(base);
        Ok(passes)
    }

    fn try_statement(&mut self) -> Result<bool, Reason> {
        let node = self.reader.open(NodeKind::Try)?;
        self.reader.step()?;
        let mut passes = self.branch(0)?;
        let mut is_whole = false;
        if self.reader.is_keyword(Keyword::Catch) {
            is_whole = true;
            let handler = self.reader.open(NodeKind::Handler)?;
            self.reader.step()?;
            if self.reader.is_operator(Operator::ParenOpen) {
                self.caught()?;
            }
            passes |= self.branch(0)?;
            self.reader.close(handler);
        }
        if self.reader.is_keyword(Keyword::Finally) {
            is_whole = true;
            let last = self.reader.open(NodeKind::Finally)?;
            self.reader.step()?;
            passes &= self.branch(0)?;
            self.reader.close(last);
        }
        if !is_whole {
            self.unknown_here();
        }
        self.reader.close(node);
        Ok(passes)
    }

    /// `(error: unknown)`.
    fn caught(&mut self) -> Result<(), Reason> {
        let node = self.reader.open(NodeKind::Condition)?;
        if let Some(mate) = self.enter_group()? {
            self.target(Target::LOCAL)?;
            self.annotation()?;
            self.leave_group(mate)?;
        }
        self.reader.close(node);
        Ok(())
    }

    /// Reads the parts of a loop that run again. The result says whether a `break` leaves it.
    fn repeated(
        &mut self,
        parts: impl FnOnce(&mut Self) -> Result<(), Reason>,
    ) -> Result<bool, Reason> {
        let outer = self.scope;
        self.scope.loops = outer.loops.saturating_add(1);
        self.scope.has_break = false;
        parts(self)?;
        let has_break = self.scope.has_break;
        self.scope = outer;
        Ok(has_break)
    }

    fn while_loop(&mut self) -> Result<bool, Reason> {
        let node = self.reader.open(NodeKind::Loop)?;
        self.reader.step()?;
        let is_forever = self.reader.ahead(1) == (TokenKind::Keyword, Keyword::True.code())
            && self.is_operator_ahead(2, Operator::ParenClose);
        let has_break = self.repeated(|script| {
            script.condition()?;
            script.branch(0).map(drop)
        })?;
        self.reader.close(node);
        Ok(!is_forever || has_break)
    }

    fn do_loop(&mut self) -> Result<bool, Reason> {
        let node = self.reader.open(NodeKind::Loop)?;
        self.set_flags(node, Node::AFTER);
        self.reader.step()?;
        self.repeated(|script| {
            script.branch(0)?;
            if !script.reader.eat_keyword(Keyword::While)? {
                script.unknown_here();
                return Ok(());
            }
            script.condition()
        })?;
        // The language puts a semicolon here by itself, also on the same line.
        self.reader.eat_operator(Operator::Semicolon)?;
        self.reader.close(node);
        Ok(true)
    }

    fn for_loop(&mut self) -> Result<bool, Reason> {
        let node = self.reader.open(NodeKind::Loop)?;
        self.reader.step()?;
        let is_waiting = self.reader.is_keyword(Keyword::Await);
        let waits = is_waiting.then(|| self.reader.place());
        if is_waiting {
            self.reader.step()?;
        }
        if !self.reader.is_operator(Operator::ParenOpen) {
            self.unknown_here();
            self.reader.close(node);
            return Ok(true);
        }
        let Some(mate) = self.enter_group()? else {
            self.reader.close(node);
            return Ok(true);
        };
        let mut is_forever = false;
        let has_break = if self.has_semicolon(mate)? {
            self.first_part()?;
            is_forever = self.reader.is_operator(Operator::Semicolon);
            if is_forever {
                self.set_flags(node, Node::ENDLESS);
            }
            self.repeated(|script| {
                script.counting_parts(mate)?;
                script.branch(0).map(drop)
            })?
        } else {
            let head = self.reader.open(NodeKind::Condition)?;
            if let Some(token) = waits {
                let leaf = self.reader.leaf(NodeKind::Await)?;
                if let Some(leaf) = self.reader.node(leaf) {
                    leaf.token = token;
                }
            }
            self.each_part()?;
            self.leave_group(mate)?;
            self.reader.close(head);
            self.repeated(|script| script.branch(0).map(drop))?
        };
        self.reader.close(node);
        Ok(!is_forever || has_break)
    }

    /// The head up to `mate` has the three parts of a counting loop.
    fn has_semicolon(&mut self, mate: u32) -> Result<bool, Reason> {
        let mut place = self.reader.place();
        while place < mate {
            self.reader.fuel().draw(1)?;
            if self.is_at(place, Operator::Semicolon) {
                return Ok(true);
            }
            place = self.mate_of(place).unwrap_or(place) + 1;
        }
        Ok(false)
    }

    /// `let i = 0;`.
    fn first_part(&mut self) -> Result<(), Reason> {
        if !self.reader.is_operator(Operator::Semicolon) {
            let node = self.reader.open(NodeKind::Statement)?;
            if self.starts_variables() {
                self.declarators()?;
            } else {
                self.expressions()?;
            }
            self.reader.close(node);
        }
        self.expect(Operator::Semicolon)
    }

    /// `i < n; i++)`.
    fn counting_parts(&mut self, mate: u32) -> Result<(), Reason> {
        if !self.reader.is_operator(Operator::Semicolon) {
            let node = self.reader.open(NodeKind::Condition)?;
            self.expressions()?;
            self.reader.close(node);
        }
        self.expect(Operator::Semicolon)?;
        if self.reader.place() < mate {
            let node = self.reader.open(NodeKind::Statement)?;
            self.set_flags(node, Node::UPDATE);
            self.expressions()?;
            self.reader.close(node);
        }
        self.leave_group(mate)
    }

    /// `const a of list` and `key in object`.
    fn each_part(&mut self) -> Result<(), Reason> {
        if self.starts_variables() {
            let target = self.variable_word(Visibility::Private)?;
            self.target(target)?;
        } else {
            self.target(Target::WRITTEN)?;
        }
        if !self.eat_word(Word::Of)? && !self.reader.eat_keyword(Keyword::In)? {
            self.unknown_here();
        }
        self.expression(Context::PLAIN)?;
        while self.reader.eat_operator(Operator::Comma)? {
            self.expression(Context::PLAIN)?;
        }
        Ok(())
    }

    fn set_flags(&mut self, node: NodeIndex, flags: u8) {
        if let Some(node) = self.reader.node(node) {
            node.flags = flags;
        }
    }
}
