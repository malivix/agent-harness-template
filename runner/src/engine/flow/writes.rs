//! When a name gets its value. The tree has a node where the name stands, and that is before the
//! value is computed: in `x = x + 1` the read comes first.

use super::super::facts::{Keyword, NodeKind, Operator, SourceLanguage, Tokens};
use super::Layout;
use super::left_out::can_be_left_out;
use super::maker::number;

/// A `Define` or `Assign` of the function.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::engine) struct Write {
    /// Its position in the nodes.
    pub(in crate::engine) node: u32,
    /// The name has its value from this token on.
    pub(in crate::engine) at: u32,
    /// The part of the tree that computes the value.
    pub(in crate::engine) around: u32,
    pub(in crate::engine) form: WriteForm,
    /// It can be left out while what stands around it runs. The block does not show that.
    pub(in crate::engine) is_unsure: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::engine) enum WriteForm {
    /// Each time.
    Always,
    /// Only when the pattern around it fits, or while a loop has a next value.
    OnMatch,
    /// It belongs to a comprehension of Python and ends with it. No step does it, and `at` is
    /// the bracket of the comprehension.
    InList,
}

/// What a `Condition` is asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::engine) enum Role {
    /// Only for its value.
    Value,
    /// Whether it holds.
    Test,
    /// For the next value of a loop.
    Each,
    /// Whether the pattern of an arm fits.
    Arm,
    /// Whether a handler takes the error.
    Caught,
}

impl Role {
    pub(in crate::engine) fn of(layout: &Layout<'_>, parent: usize, node: usize) -> Self {
        let own = layout.nodes[node];
        match layout.nodes[parent].kind {
            NodeKind::Loop if is_each(layout, own.token) => Self::Each,
            NodeKind::If | NodeKind::Loop => Self::Test,
            NodeKind::Arm | NodeKind::DefaultArm => Self::Arm,
            NodeKind::Handler => Self::Caught,
            NodeKind::Ternary if own.flags != 0 => Self::Test,
            NodeKind::Ternary
            | NodeKind::Function
            | NodeKind::Closure
            | NodeKind::Switch
            | NodeKind::Try
            | NodeKind::Finally
            | NodeKind::And
            | NodeKind::Or
            | NodeKind::Coalesce
            | NodeKind::Block
            | NodeKind::Condition
            | NodeKind::Statement
            | NodeKind::Assign
            | NodeKind::Define
            | NodeKind::Call
            | NodeKind::Await
            | NodeKind::Return
            | NodeKind::Throw
            | NodeKind::Break
            | NodeKind::Continue
            | NodeKind::ListLoop
            | NodeKind::ListFilter => Self::Value,
        }
    }
}

/// True for `for x in y`, `for (x of y)` and `for x := range y`, whose head starts at `token`.
pub(super) fn is_each(layout: &Layout<'_>, token: u32) -> bool {
    let end = layout.full_end(token);
    match layout.language {
        SourceLanguage::Rust | SourceLanguage::Python => {
            layout.keyword_before(token) == Some(Keyword::For)
        }
        SourceLanguage::Go => {
            // `for range c`, `for k := range m`, `for a.b, c[d] = range m`.
            let mut place = token;
            while place < end && layout.keyword(place) != Some(Keyword::Range) {
                place = layout.closing(place).unwrap_or(place) + 1;
            }
            place < end && layout.keyword_before(token) == Some(Keyword::For)
        }
        SourceLanguage::TypeScript | SourceLanguage::Script | SourceLanguage::JavaScript => {
            // Behind `for (` and with no semicolon in it.
            let is_first = layout.operator_before(token) == Some(Operator::ParenOpen);
            let head = token.saturating_sub(1);
            let is_for = layout.keyword_before(head) == Some(Keyword::For)
                || layout.keyword_before(head) == Some(Keyword::Await);
            is_first && is_for && layout.operator(end) == Some(Operator::ParenClose)
        }
    }
}

/// The `if` between the pattern of an arm and its guard.
pub(in crate::engine) fn guard(layout: &Layout<'_>, condition: usize) -> Option<u32> {
    let mut token = layout.nodes[condition].token;
    let end = layout.end(condition);
    while token < end {
        if layout.keyword(token) == Some(Keyword::If) {
            return Some(token);
        }
        token = layout.closing(token).unwrap_or(token) + 1;
    }
    None
}

/// All writes, by node.
pub(in crate::engine) fn writes(layout: &Layout<'_>) -> Vec<Write> {
    let mut found = Vec::new();
    // The nodes around, each with its end, and the part of the text that holds the writes.
    let mut open: Vec<(usize, usize)> = Vec::new();
    let mut text: Vec<Text> = Vec::new();
    for (node, own) in layout.nodes.iter().enumerate() {
        while open.pop_if(|(_, end)| *end <= node).is_some() {}
        while let Some(done) = text.pop_if(|text| text.end <= node) {
            done.settle(&mut found, done.last);
        }
        let parent = open.last().map(|&(parent, _)| parent);
        open.push((node, layout.after(node)));
        let starts = matches!(
            own.kind,
            NodeKind::Statement | NodeKind::Condition | NodeKind::Return | NodeKind::Throw
        );
        if starts {
            text.push(Text::new(layout, parent, node, found.len()));
        } else if matches!(own.kind, NodeKind::Define | NodeKind::Assign) {
            found.push(write(layout, node, text.last()));
        } else if let Some(text) = text.last_mut() {
            if own.kind == NodeKind::ListLoop {
                text.list = Some(node);
            } else if own.kind == NodeKind::And {
                text.and(layout, own.token, &mut found);
            }
        }
    }
    while let Some(done) = text.pop() {
        done.settle(&mut found, done.last);
    }
    found
}

/// A statement or condition while its nodes are read.
#[derive(Clone, Copy)]
struct Text {
    node: usize,
    /// The first node behind it.
    end: usize,
    /// The first token, and the one behind its pattern.
    first: u32,
    last: u32,
    role: Role,
    /// The `for` of a comprehension that was seen last.
    list: Option<usize>,
    /// The first write that waits for its pattern.
    waiting: usize,
}

impl Text {
    fn new(layout: &Layout<'_>, parent: Option<usize>, node: usize, waiting: usize) -> Self {
        let is_condition = layout.nodes[node].kind == NodeKind::Condition;
        let role = match parent {
            Some(parent) if is_condition => Role::of(layout, parent, node),
            _ => Role::Value,
        };
        let guard = (role == Role::Arm).then(|| guard(layout, node)).flatten();
        Self {
            node,
            end: layout.after(node),
            first: layout.nodes[node].token,
            last: guard.unwrap_or_else(|| layout.end(node)),
            role,
            list: None,
            waiting,
        }
    }

    /// In `if let a = b && c` the name is there for `c`.
    fn and(&mut self, layout: &Layout<'_>, token: u32, found: &mut [Write]) {
        if self.role == Role::Test && layout.around(token) == layout.around(self.first) {
            self.settle(found, token);
            self.waiting = found.len();
        }
    }

    fn settle(&self, found: &mut [Write], at: u32) {
        let waiting = found.iter_mut().skip(self.waiting);
        for write in waiting.filter(|write| write.form == WriteForm::OnMatch && write.at == 0) {
            write.at = at;
        }
    }
}

fn write(layout: &Layout<'_>, node: usize, text: Option<&Text>) -> Write {
    let own = layout.nodes[node];
    let around = number(text.map_or(node, |text| text.node));
    let list = text.and_then(|text| list_bracket(layout, own.token, text));
    let is_walrus = layout.operator(own.token + 1) == Some(Operator::Define);
    if let Some(at) = list.filter(|_| !is_walrus) {
        return Write {
            node: number(node),
            at,
            // No step opens it.
            around: u32::MAX,
            form: WriteForm::InList,
            is_unsure: false,
        };
    }
    let role = text.map_or(Role::Value, |text| text.role);
    let is_match = match role {
        Role::Each | Role::Arm | Role::Caught => {
            !is_walrus || layout.language == SourceLanguage::Go
        }
        Role::Test => layout.language == SourceLanguage::Rust && own.kind == NodeKind::Define,
        Role::Value => false,
    };
    let first = text.map_or(own.token, |text| text.first);
    let (at, form) = if is_match {
        // The end of the pattern sets it.
        (0, WriteForm::OnMatch)
    } else {
        let end = value_end(layout, own.token, first);
        // Without semicolons the tokens do not say where a statement ends.
        let last = text.map_or(end, |text| layout.end(text.node));
        (end.min(last), WriteForm::Always)
    };
    Write {
        node: number(node),
        at,
        around,
        form,
        is_unsure: form == WriteForm::Always && can_be_left_out(layout, own.token, first),
    }
}

/// For the `x` of `[x for x in y]` the bracket: it stands behind a `for`, in the same bracket or
/// deeper.
fn list_bracket(layout: &Layout<'_>, token: u32, text: &Text) -> Option<u32> {
    let list = layout.nodes[text.list?].token;
    let (bracket, mut own) = (layout.around(list), token);
    // A target such as `(a, (b, c))` is never deep.
    while layout.around(own) != bracket && layout.around(own) != Tokens::NONE {
        own = layout.around(own);
    }
    (layout.around(own) == bracket && token > list).then_some(bracket)
}

/// Where the value of the name at `token` is complete: behind what follows the sign that writes
/// it. A name without a sign has it at once.
fn value_end(layout: &Layout<'_>, token: u32, first: u32) -> u32 {
    let mut sign = layout.next_sign(token + 1);
    // `[a, { b }] = c` writes all names with the last sign.
    let mut bracket = layout.around(token);
    while bracket != Tokens::NONE && bracket >= first && is_pattern(layout, bracket) {
        let behind = layout.closing(bracket).map_or(bracket, |close| close + 1);
        let is_typed = layout.operator(behind) == Some(Operator::Colon)
            && matches!(
                layout.keyword_before(bracket),
                Some(Keyword::Const | Keyword::Let | Keyword::Var)
            );
        if layout.operator(behind).is_some_and(super::layout::assigns) {
            sign = Some(behind);
        } else if is_typed {
            sign = layout.next_sign(behind).or(sign);
        } else if layout.language == SourceLanguage::Python
            || layout.language == SourceLanguage::Rust
        {
            // `(a, b), c = d` and `let Some(x): T = y`.
            sign = layout.next_sign(behind).or(sign);
        }
        bracket = layout.around(bracket);
    }
    let Some(sign) = sign else {
        return token + 1;
    };
    let is_in_list = match layout.language {
        SourceLanguage::Python => layout.around(sign) != Tokens::NONE,
        SourceLanguage::Go => layout.operator(layout.around(sign)) != Some(Operator::BraceOpen),
        SourceLanguage::Rust
        | SourceLanguage::TypeScript
        | SourceLanguage::Script
        | SourceLanguage::JavaScript => true,
    };
    if is_in_list {
        layout.part_end(sign + 1)
    } else {
        layout.full_end(sign + 1)
    }
}

/// The index in `a[i]` is no pattern.
fn is_pattern(layout: &Layout<'_>, bracket: u32) -> bool {
    let is_index = layout.operator(bracket) == Some(Operator::BracketOpen)
        && bracket > 0
        && (layout.kind(bracket - 1) == super::super::facts::TokenKind::Name
            || layout.opening(bracket - 1).is_some());
    !is_index
}
