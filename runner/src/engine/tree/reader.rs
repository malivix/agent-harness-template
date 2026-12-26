//! The `TreeReader` type.

use super::super::answer::Reason;
use super::super::facts::{
    Keyword, Node, NodeIndex, NodeKind, Operator, TokenGap, TokenKind, TokenSpan, Tokens, Tree,
};
use super::super::{Fuel, Limits};
use super::Moment;

/// Moves over the tokens of a file and writes its tree. All tree readers use it.
///
/// Three rules make every reader end, whatever the tokens are:
///
/// - Every function that can call itself starts with [`TreeReader::enter`] and ends with
///   [`TreeReader::leave`]. Chains such as `else if` and `a + b + c` are loops.
/// - Every loop over statements or items ends each round with [`TreeReader::moved`].
/// - Every error is returned at once.
///
/// The last token is [`TokenKind::End`], and the reader stays there.
#[derive(Debug)]
pub struct TreeReader<'a> {
    text: &'a [u8],
    tokens: &'a Tokens,
    fuel: &'a mut Fuel,
    tree: &'a mut Tree,
    place: u32,
    depth: u32,
}

impl<'a> TreeReader<'a> {
    /// Starts at the first token. It empties `tree`.
    #[must_use]
    pub fn new(text: &'a [u8], tokens: &'a Tokens, fuel: &'a mut Fuel, tree: &'a mut Tree) -> Self {
        tree.clear();
        Self {
            text,
            tokens,
            fuel,
            tree,
            place: 0,
            depth: 0,
        }
    }

    /// The number of the next token.
    #[inline]
    #[must_use]
    pub fn place(&self) -> u32 {
        self.place
    }

    /// The number of the token before it. It ends a span that was just read.
    #[must_use]
    pub fn last(&self) -> u32 {
        self.place.saturating_sub(1)
    }

    /// What the next token is.
    #[inline]
    #[must_use]
    pub fn kind(&self) -> TokenKind {
        self.ahead(0).0
    }

    /// The value of the next token. See [`TokenKind`].
    #[inline]
    #[must_use]
    pub fn value(&self) -> u32 {
        self.ahead(0).1
    }

    /// Kind and value of the token `offset` places after the next one. Beyond eight, draw fuel.
    #[inline]
    #[must_use]
    pub fn ahead(&self, offset: u32) -> (TokenKind, u32) {
        let index = self.place.saturating_add(offset) as usize;
        match (self.tokens.kind.get(index), self.tokens.value.get(index)) {
            (Some(&kind), Some(&value)) => (kind, value),
            _ => (TokenKind::End, 0),
        }
    }

    /// True at the last token.
    #[must_use]
    pub fn at_end(&self) -> bool {
        self.kind() == TokenKind::End
    }

    /// True when a line break stands before the next token.
    #[must_use]
    pub fn is_after_break(&self) -> bool {
        self.tokens.is_after_break(self.place)
    }

    /// True when the next token is this keyword.
    #[inline]
    #[must_use]
    pub fn is_keyword(&self, keyword: Keyword) -> bool {
        self.ahead(0) == (TokenKind::Keyword, keyword.code())
    }

    /// True when the next token is this operator.
    #[inline]
    #[must_use]
    pub fn is_operator(&self, operator: Operator) -> bool {
        self.ahead(0) == (TokenKind::Operator, operator.code())
    }

    /// The keyword here, for a `match` over many.
    #[must_use]
    pub fn keyword(&self) -> Option<Keyword> {
        match self.ahead(0) {
            (TokenKind::Keyword, code) => Keyword::from_code(code),
            _ => None,
        }
    }

    /// The operator here, for a `match` over many.
    #[must_use]
    pub fn operator(&self) -> Option<Operator> {
        match self.ahead(0) {
            (TokenKind::Operator, code) => Operator::from_code(code),
            _ => None,
        }
    }

    /// The bytes of a token.
    #[must_use]
    pub fn text(&self, token: u32) -> &'a [u8] {
        self.tokens.text(token, self.text)
    }

    /// All tokens, for a look that this type does not offer.
    #[must_use]
    pub fn tokens(&self) -> &'a Tokens {
        self.tokens
    }

    /// The tree, to add marks. Nodes are written only through this reader.
    pub fn tree(&mut self) -> &mut Tree {
        self.tree
    }

    /// The fuel, for tokens that a reader looks at without moving.
    pub fn fuel(&mut self) -> &mut Fuel {
        self.fuel
    }

    /// Moves over one token. At the last one it stays.
    ///
    /// # Errors
    ///
    /// [`Reason::OutOfFuel`].
    #[inline]
    pub fn step(&mut self) -> Result<(), Reason> {
        self.fuel.draw(1)?;
        if !self.at_end() {
            self.place += 1;
        }
        Ok(())
    }

    /// Moves over this keyword when it is here.
    ///
    /// # Errors
    ///
    /// [`Reason::OutOfFuel`].
    #[inline]
    pub fn eat_keyword(&mut self, keyword: Keyword) -> Result<bool, Reason> {
        let is_here = self.is_keyword(keyword);
        if is_here {
            self.step()?;
        }
        Ok(is_here)
    }

    /// Moves over this operator when it is here.
    ///
    /// # Errors
    ///
    /// [`Reason::OutOfFuel`].
    #[inline]
    pub fn eat_operator(&mut self, operator: Operator) -> Result<bool, Reason> {
        let is_here = self.is_operator(operator);
        if is_here {
            self.step()?;
        }
        Ok(is_here)
    }

    /// The closing partner of the bracket or template here. `None` for a closing one and for one
    /// without a partner.
    #[must_use]
    pub fn mate(&self) -> Option<u32> {
        let mate = *self.tokens.mate.get(self.place as usize)?;
        (mate != Tokens::NONE && mate > self.place).then_some(mate)
    }

    /// Moves behind the closing partner, over all between. Without a partner it moves over the
    /// one token.
    ///
    /// # Errors
    ///
    /// [`Reason::OutOfFuel`].
    pub fn skip_group(&mut self) -> Result<(), Reason> {
        if let Some(mate) = self.mate() {
            self.fuel.draw(1)?;
            self.place = mate;
        }
        self.step()
    }

    /// Starts a node at the next token. [`TreeReader::close`] ends it.
    ///
    /// # Errors
    ///
    /// [`Reason::OutOfFuel`].
    pub fn open(&mut self, kind: NodeKind) -> Result<NodeIndex, Reason> {
        self.fuel.draw(1)?;
        let index = self.next_node();
        self.tree.nodes.push(Node {
            kind,
            flags: 0,
            count: 0,
            token: self.place,
            size: 0,
        });
        Ok(index)
    }

    /// Ends a node: all nodes written since [`TreeReader::open`] are below it.
    pub fn close(&mut self, node: NodeIndex) {
        let below = self.next_node().0.saturating_sub(node.0 + 1);
        if let Some(node) = self.tree.nodes.get_mut(node.index()) {
            node.size = below;
        }
    }

    /// Ends a node as [`TreeReader::close`], or takes it back when nothing is below it.
    pub fn close_or_drop(&mut self, node: NodeIndex) {
        if self.tree.nodes.len() == node.index() + 1 {
            self.tree.nodes.pop();
        } else {
            self.close(node);
        }
    }

    /// Writes a node with nothing below, at the next token.
    ///
    /// # Errors
    ///
    /// [`Reason::OutOfFuel`].
    pub fn leaf(&mut self, kind: NodeKind) -> Result<NodeIndex, Reason> {
        self.open(kind)
    }

    /// A node that was written, to set its flags, count or token.
    pub fn node(&mut self, node: NodeIndex) -> Option<&mut Node> {
        self.tree.nodes.get_mut(node.index())
    }

    /// This moment, for [`TreeReader::wrap`].
    #[inline]
    #[must_use]
    pub fn moment(&self) -> Moment {
        Moment {
            place: self.place,
            nodes: self.tree.nodes.len(),
            functions: self.tree.functions.len(),
            calls: self.tree.calls.len(),
            closures: self.tree.closures.len(),
        }
    }

    /// Starts a node around everything written since `start`, for a form that shows only later
    /// what it is, such as `a ? b : c`. Close it as any other. No node opened since `start` may
    /// still be open.
    ///
    /// It moves those nodes and all marks that point at them, and draws a step for each node.
    ///
    /// # Errors
    ///
    /// [`Reason::OutOfFuel`].
    pub fn wrap(&mut self, start: Moment, kind: NodeKind) -> Result<NodeIndex, Reason> {
        let [node] = self.wrap_in(start, [kind])?;
        Ok(node)
    }

    /// The same with several nodes, each inside the one before it. All move at once.
    ///
    /// # Errors
    ///
    /// [`Reason::OutOfFuel`].
    pub fn wrap_in<const N: usize>(
        &mut self,
        start: Moment,
        kinds: [NodeKind; N],
    ) -> Result<[NodeIndex; N], Reason> {
        let moved = self.tree.nodes.len().saturating_sub(start.nodes);
        self.fuel.draw(moved as u64)?;
        let by = u32::try_from(moved).unwrap_or(u32::MAX);
        let mut opened = [NodeIndex(0); N];
        for (kind, index) in kinds.into_iter().zip(&mut opened) {
            let last = self.open(kind)?;
            if let Some(node) = self.node(last) {
                node.token = start.place;
            }
            *index = NodeIndex(last.0.saturating_sub(by));
        }
        if let Some(nodes) = self.tree.nodes.get_mut(start.nodes..) {
            nodes.rotate_right(N.min(nodes.len()));
        }
        let Tree {
            functions,
            calls,
            closures,
            ..
        } = &mut *self.tree;
        let functions = functions.iter_mut().skip(start.functions);
        let calls = calls.iter_mut().skip(start.calls);
        let closures = closures.iter_mut().skip(start.closures);
        let marks = functions
            .map(|mark| &mut mark.node)
            .chain(calls.map(|mark| &mut mark.node))
            .chain(closures.map(|mark| &mut mark.node));
        for node in marks {
            // The fuel of a file allows far fewer nodes than an index can count.
            node.0 = node.0.saturating_add(u32::try_from(N).unwrap_or(u32::MAX));
        }
        Ok(opened)
    }

    /// One level deeper.
    ///
    /// # Errors
    ///
    /// [`Reason::TooDeep`] below [`Limits::DEPTH`], or [`Reason::OutOfFuel`].
    #[inline]
    pub fn enter(&mut self) -> Result<(), Reason> {
        self.fuel.draw(1)?;
        if self.depth >= Limits::DEPTH {
            return Err(Reason::TooDeep);
        }
        self.depth += 1;
        Ok(())
    }

    /// The next [`TreeReader::enter`] fails. A look ahead asks, because what it tries can be wrong
    /// and then says nothing about the file.
    #[must_use]
    pub fn is_deepest(&self) -> bool {
        self.depth >= Limits::DEPTH
    }

    /// Back from one level. After an error it does not matter.
    #[inline]
    pub fn leave(&mut self) {
        self.depth = self.depth.saturating_sub(1);
    }

    /// Writes that the tokens from `first` to `last` were not understood.
    pub fn gap(&mut self, first: u32, last: u32, reason: Reason) {
        let span = TokenSpan { first, last };
        self.tree.gaps.push(TokenGap { span, reason });
    }

    /// Makes sure that a loop moves on. When the reader still stands at `since`, the token there
    /// becomes a gap and is skipped.
    ///
    /// # Errors
    ///
    /// [`Reason::OutOfFuel`].
    pub fn moved(&mut self, since: u32) -> Result<(), Reason> {
        if self.place > since || self.at_end() {
            return Ok(());
        }
        self.gap(since, since, Reason::UnknownForm);
        self.step()
    }

    fn next_node(&self) -> NodeIndex {
        // The fuel of a file allows far fewer.
        NodeIndex(u32::try_from(self.tree.nodes.len()).unwrap_or(u32::MAX))
    }
}
