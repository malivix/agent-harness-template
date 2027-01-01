//! The `Layout` type.

use std::collections::HashSet;

use super::super::facts::{
    KeptFunction, Keyword, Node, NodeKind, Operator, RowRef, SourceLanguage,
};
use super::super::facts::{TokenKind, Tokens};

/// What the tree leaves out and the order of running needs: where a part of an expression ends.
/// Two passes over the tokens find it for all of them, so no later step has to search.
#[derive(Debug)]
pub(in crate::engine) struct Layout<'a> {
    pub(in crate::engine) function: RowRef,
    pub(in crate::engine) language: SourceLanguage,
    pub(in crate::engine) tokens: &'a Tokens,
    pub(in crate::engine) nodes: &'a [Node],
    places: Vec<Place>,
    /// The commas in `<A, B>`, which split no list of values.
    type_commas: HashSet<u32>,
    /// For each node the token behind its last one.
    ends: Vec<u32>,
}

/// What surrounds a token. "Next" means at or behind it, in the same bracket.
#[derive(Clone, Copy, Debug)]
struct Place {
    /// The bracket that it stands in, or [`Tokens::NONE`].
    around: u32,
    /// The next comma, or `end`.
    part: u32,
    /// The next semicolon or end of a line, or the closing bracket.
    end: u32,
    /// The next sign that assigns, or [`Tokens::NONE`]. A comma hides it where each part has a
    /// sign of its own.
    sign: u32,
    /// The next `&&`, `||` or `??` before the comma, or [`Tokens::NONE`].
    logic: u32,
}

impl<'a> Layout<'a> {
    /// How many tokens the types between `<` and `>` can have.
    const LONG_TYPE: u32 = 256;

    pub(in crate::engine) fn new(function: &'a KeptFunction) -> Self {
        let mut layout = Self {
            function: function.row,
            language: function.language,
            tokens: &function.tokens,
            nodes: &function.nodes,
            places: Vec::new(),
            type_commas: HashSet::new(),
            ends: Vec::new(),
        };
        layout.type_commas = layout.type_commas(|_, _| true);
        layout.places = layout.places();
        layout.ends = layout.ends();
        layout
    }

    fn places(&self) -> Vec<Place> {
        let count = self.count();
        let last = Place {
            around: Tokens::NONE,
            part: count - 1,
            end: count - 1,
            sign: Tokens::NONE,
            logic: Tokens::NONE,
        };
        let mut around = Tokens::NONE;
        let mut places = Vec::with_capacity(count as usize);
        for token in 0..count {
            if let Some(open) = self.opening(token) {
                around = places
                    .get(open as usize)
                    .map_or(around, |own: &Place| own.around);
            }
            places.push(Place { around, ..last });
            if self.closing(token).is_some() {
                around = token;
            }
        }
        // `||` opens a closure of Rust too. Only the tree knows.
        let logic = self.nodes.iter().filter(|node| is_logic(node.kind));
        for token in logic.map(|node| node.token) {
            if let Some(place) = places.get_mut(token as usize) {
                place.logic = token;
            }
        }
        let mut outer = Vec::new();
        let mut next = last;
        for token in (0..count).rev() {
            let place = &mut places[token as usize];
            let has_logic = place.logic == token;
            next = self.place_before(token, next, &mut outer);
            if has_logic {
                next.logic = token;
            }
            *place = Place {
                around: place.around,
                ..next
            };
        }
        places
    }

    fn type_commas(&self, include: impl Fn(u32, u32) -> bool) -> HashSet<u32> {
        let mut commas = HashSet::new();
        let has_types = self.is_script() || self.language == SourceLanguage::Rust;
        let mut token = 0;
        while has_types && token < self.count() {
            let end = self.types_end(token).filter(|&close| include(token, close));
            if let Some(end) = end {
                let inside = token..end;
                commas.extend(inside.filter(|&own| self.operator(own) == Some(Operator::Comma)));
            }
            token = end.unwrap_or(token) + 1;
        }
        commas
    }

    /// The `>` of the types that open at `token`. `f(a < b, c > d)` has none: a value follows.
    fn types_end(&self, token: u32) -> Option<u32> {
        let is_open = self.operator(token) == Some(Operator::Less)
            && (self.kind(token.checked_sub(1)?) == TokenKind::Name
                || self.operator_before(token) == Some(Operator::PathSeparator));
        if !is_open {
            return None;
        }
        let mut depth = 0_u32;
        let mut place = token;
        // Longer types are not written by hand, and a `<` that compares must not cost more.
        while place < (token + Self::LONG_TYPE).min(self.count()) {
            let closes = match self.operator(place) {
                Some(Operator::Less) => {
                    depth += 1;
                    0
                }
                Some(Operator::Greater) => 1,
                Some(Operator::ShiftRight) => 2,
                Some(Operator::ShiftRightZero) => 3,
                Some(Operator::And | Operator::Or | Operator::Semicolon) => return None,
                Some(own) if own.is_closing() || assigns(own) => return None,
                _ => 0,
            };
            depth = depth.saturating_sub(closes);
            if depth == 0 {
                let after = self.kind(place + 1);
                let is_value =
                    matches!(after, TokenKind::Name | TokenKind::Number | TokenKind::Text);
                return (!is_value).then_some(place);
            }
            place = self.closing(place).unwrap_or(place) + 1;
        }
        None
    }

    /// The places of `token`, from those of the token behind it.
    fn place_before(&self, token: u32, mut next: Place, outer: &mut Vec<Place>) -> Place {
        let operator = self.operator(token);
        let ended = Place {
            part: token,
            end: token,
            sign: Tokens::NONE,
            logic: Tokens::NONE,
            ..next
        };
        if self.opening(token).is_some() {
            outer.push(next);
            return ended;
        }
        if self.closing(token).is_some() {
            return outer.pop().unwrap_or(next);
        }
        if operator == Some(Operator::Semicolon) || self.kind(token) == TokenKind::LineEnd {
            return ended;
        }
        if operator == Some(Operator::Comma) && !self.type_commas.contains(&token) {
            next.part = token;
            next.logic = Tokens::NONE;
            if self.is_script() {
                next.sign = Tokens::NONE;
            }
        } else if operator.is_some_and(assigns) {
            next.sign = token;
        }
        next
    }

    /// From the last node to the first: the end of most is that of their last child.
    fn ends(&self) -> Vec<u32> {
        let mut ends = vec![0; self.nodes.len()];
        for node in (0..self.nodes.len()).rev() {
            self.limit_values(node, &mut ends);
            ends[node] = self.end_of(node, &ends);
        }
        ends
    }

    /// The ends of the conditions below `node` for which the place decides.
    fn limit_values(&self, node: usize, ends: &mut [u32]) {
        let own = self.nodes[node];
        let has_values = matches!(
            own.kind,
            NodeKind::Ternary | NodeKind::Function | NodeKind::Closure
        );
        let is_after = own.kind == NodeKind::Loop && own.has(Node::AFTER);
        if !has_values && !is_after {
            return;
        }
        let is_condition = |&child: &usize| self.nodes[child].kind == NodeKind::Condition;
        for child in self.children(node).filter(is_condition) {
            let token = self.nodes[child].token;
            if has_values {
                // Such a value has no comma of its own.
                ends[child] = ends[child].min(self.part_end(token));
            } else if let Some(close) = self.closing(token) {
                // `do {} while (a)` can stand without a semicolon.
                ends[child] = close + 1;
            }
        }
    }

    fn end_of(&self, node: usize, ends: &[u32]) -> u32 {
        let own = self.nodes[node];
        let last = self.children(node).last();
        let inner = last.map_or(own.token + 1, |child| ends[child]);
        let next = self.nodes.get(self.after(node)).map(|next| next.token);
        let next = next.filter(|&next| next > own.token);
        let limit = next.unwrap_or(self.count() - 1);
        match own.kind {
            NodeKind::Block => match self.brace(own.token) {
                Some(brace) => self.closing(brace).map_or(limit, |close| close + 1),
                None if self.language == SourceLanguage::Python => limit,
                None => inner.min(limit),
            },
            NodeKind::Switch => last
                .and_then(|arm| self.closing(self.around(self.nodes[arm].token)))
                .filter(|_| self.language != SourceLanguage::Python)
                .map_or(inner, |close| close + 1),
            // `if x := f(); x > 1 {` has a semicolon inside.
            NodeKind::Condition if self.language == SourceLanguage::Go => {
                next.unwrap_or_else(|| self.full_end(own.token))
            }
            NodeKind::Statement | NodeKind::Condition | NodeKind::Return | NodeKind::Throw => {
                self.full_end(own.token).min(limit)
            }
            NodeKind::Function | NodeKind::Closure | NodeKind::Ternary => {
                last.map_or(limit, |child| ends[child]).min(limit)
            }
            NodeKind::If
            | NodeKind::Loop
            | NodeKind::Arm
            | NodeKind::DefaultArm
            | NodeKind::Try
            | NodeKind::Handler
            | NodeKind::Finally
            | NodeKind::And
            | NodeKind::Or
            | NodeKind::Coalesce
            | NodeKind::Assign
            | NodeKind::Define
            | NodeKind::Call
            | NodeKind::Await
            | NodeKind::Break
            | NodeKind::Continue
            | NodeKind::ListLoop
            | NodeKind::ListFilter => inner,
        }
    }

    /// How many tokens there are, with the last one. At least 1.
    pub(in crate::engine) fn count(&self) -> u32 {
        u32::try_from(self.tokens.len()).unwrap_or(u32::MAX).max(1)
    }

    pub(in crate::engine) fn is_script(&self) -> bool {
        matches!(
            self.language,
            SourceLanguage::TypeScript | SourceLanguage::Script | SourceLanguage::JavaScript
        )
    }

    pub(in crate::engine) fn kind(&self, token: u32) -> TokenKind {
        let kind = self.tokens.kind.get(token as usize);
        kind.copied().unwrap_or(TokenKind::End)
    }

    pub(in crate::engine) fn value(&self, token: u32) -> u32 {
        self.tokens.value.get(token as usize).copied().unwrap_or(0)
    }

    pub(in crate::engine) fn operator(&self, token: u32) -> Option<Operator> {
        let is_operator = self.kind(token) == TokenKind::Operator;
        is_operator.then(|| Operator::from_code(self.value(token)))?
    }

    pub(in crate::engine) fn keyword(&self, token: u32) -> Option<Keyword> {
        let is_keyword = self.kind(token) == TokenKind::Keyword;
        is_keyword.then(|| Keyword::from_code(self.value(token)))?
    }

    pub(in crate::engine) fn operator_before(&self, token: u32) -> Option<Operator> {
        self.operator(token.checked_sub(1)?)
    }

    pub(in crate::engine) fn keyword_before(&self, token: u32) -> Option<Keyword> {
        self.keyword(token.checked_sub(1)?)
    }

    fn mate(&self, token: u32) -> Option<u32> {
        let mate = self.tokens.mate.get(token as usize).copied()?;
        (mate < self.count()).then_some(mate)
    }

    /// The bracket that closes the one here.
    pub(in crate::engine) fn closing(&self, token: u32) -> Option<u32> {
        self.mate(token).filter(|&mate| mate > token)
    }

    /// The bracket that opens the one that closes here.
    pub(in crate::engine) fn opening(&self, token: u32) -> Option<u32> {
        self.mate(token).filter(|&mate| mate < token)
    }

    fn place(&self, token: u32) -> Place {
        let last = self.places.len().saturating_sub(1);
        self.places[(token as usize).min(last)]
    }

    pub(in crate::engine) fn around(&self, token: u32) -> u32 {
        self.place(token).around
    }

    /// Where the part of a list that holds `token` ends.
    pub(in crate::engine) fn part_end(&self, token: u32) -> u32 {
        self.place(token).part
    }

    /// Where the statement, or all that stands in the same bracket, ends.
    pub(in crate::engine) fn full_end(&self, token: u32) -> u32 {
        self.place(token).end
    }

    pub(in crate::engine) fn next_sign(&self, token: u32) -> Option<u32> {
        let sign = self.place(token).sign;
        (sign != Tokens::NONE).then_some(sign)
    }

    /// The next operator that splits a condition, in the same bracket and part of a list.
    pub(in crate::engine) fn next_logic(&self, token: u32) -> Option<u32> {
        let logic = self.place(token).logic;
        (logic != Tokens::NONE).then_some(logic)
    }

    /// The token behind the last one of `node`.
    pub(in crate::engine) fn end(&self, node: usize) -> u32 {
        self.ends[node]
    }

    /// The first node that is not below `node`.
    pub(in crate::engine) fn after(&self, node: usize) -> usize {
        let size = self.nodes.get(node).map_or(0, |own| own.size as usize);
        (node + 1 + size).min(self.nodes.len())
    }

    /// The nodes directly below `node`.
    pub(in crate::engine) fn children(&self, node: usize) -> impl Iterator<Item = usize> + '_ {
        let end = self.after(node);
        let first = Some(node + 1).filter(|&first| first < end);
        std::iter::successors(first, move |&child| {
            Some(self.after(child)).filter(|&next| next < end)
        })
    }

    /// The `{` of a block, behind a label and words such as `unsafe`. The block of a function in
    /// script starts at its parameters.
    fn brace(&self, first: u32) -> Option<u32> {
        if self.language == SourceLanguage::Python {
            return None;
        }
        if self.is_script() && self.operator(first) == Some(Operator::ParenOpen) {
            return self.body_brace(first);
        }
        let is_word = |token: &u32| {
            self.kind(*token) == TokenKind::Lifetime
                || self.operator(*token) == Some(Operator::Colon)
                || matches!(
                    self.keyword(*token),
                    Some(Keyword::Unsafe | Keyword::Const | Keyword::Async | Keyword::Move)
                )
        };
        // At most a label, its colon and two words.
        let words = if self.language == SourceLanguage::Rust {
            4
        } else {
            0
        };
        let brace = (first..first + words).find(|token| !is_word(token));
        let brace = brace.unwrap_or(first);
        (self.operator(brace) == Some(Operator::BraceOpen)).then_some(brace)
    }

    fn body_brace(&self, first: u32) -> Option<u32> {
        let mut token = first;
        while token < self.full_end(first) {
            let close = self.closing(token);
            if self.operator(token) == Some(Operator::BraceOpen) {
                // The type `{ a: b }` of the result has the body right behind it.
                let next = close? + 1;
                let is_type = self.operator(next) == Some(Operator::BraceOpen);
                return Some(if is_type { next } else { token });
            }
            token = close.unwrap_or(token) + 1;
        }
        None
    }
}

/// True for the operators that split a condition.
pub(in crate::engine) fn is_logic(kind: NodeKind) -> bool {
    matches!(kind, NodeKind::And | NodeKind::Or | NodeKind::Coalesce)
}

/// True for `=`, `:=` and `+=` with its kind.
pub(super) fn assigns(operator: Operator) -> bool {
    decides(operator)
        || matches!(
            operator,
            Operator::Equal
                | Operator::Define
                | Operator::PlusEqual
                | Operator::MinusEqual
                | Operator::StarEqual
                | Operator::SlashEqual
                | Operator::PercentEqual
                | Operator::BitAndEqual
                | Operator::BitOrEqual
                | Operator::CaretEqual
                | Operator::AtEqual
                | Operator::ShiftLeftEqual
                | Operator::ShiftRightEqual
                | Operator::PowerEqual
                | Operator::FloorDivideEqual
                | Operator::AndNotEqual
                | Operator::ShiftRightZeroEqual
        )
}

/// True for `&&=`, `||=` and `??=`, which write only when the value asks for it.
pub(super) fn decides(operator: Operator) -> bool {
    matches!(
        operator,
        Operator::AndEqual | Operator::OrEqual | Operator::CoalesceEqual
    )
}

impl KeptFunction {
    /// End token of each syntax node, using the same expression boundaries as flow.
    pub(crate) fn node_ends(&self) -> Vec<u32> {
        Layout::new(self).ends
    }

    /// Keep type argument commas distinct from expression separators.
    pub(crate) fn node_boundaries(&self) -> (Vec<u32>, HashSet<u32>) {
        let layout = Layout::new(self);
        // In expressions Rust requires :: before generic arguments.
        // In script, a sign after > can start a comparison operand.
        let commas = layout.type_commas(|open, close| {
            if layout.language == SourceLanguage::Rust {
                layout.operator_before(open) == Some(Operator::PathSeparator)
            } else {
                let after = close + 1;
                let pair = (layout.kind(after), layout.value(after));
                layout.operator(after) == Some(Operator::ParenOpen)
                    || pair.0 == TokenKind::TemplateStart
                    || !crate::engine::tree::starts_operand(pair)
            }
        });
        (layout.ends, commas)
    }
}
