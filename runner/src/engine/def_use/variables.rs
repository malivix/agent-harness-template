//! Which variable each name means. Two scopes can use one name for two variables, and a write of
//! the inner one does not touch the outer one.

use std::collections::{HashMap, HashSet};

use super::super::facts::{
    KeptFunction, Keyword, NameId, Node, NodeKind, Operator, SourceLanguage, TokenKind, Tokens,
};
use super::super::flow::{Layout, Write, WriteForm, is_bare_return, results};

/// How the name at a token is used.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Use {
    /// The variable, when it is one of the function.
    pub(super) variable: Option<u32>,
    pub(super) reads: bool,
    pub(super) scope: ScopeUse,
}

/// A name in a closure can belong to that closure or to an outer scope.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum ScopeUse {
    #[default]
    Direct,
    Captured,
    Inner,
}

/// The variables of a function.
#[derive(Debug, Default)]
pub(super) struct Variables {
    /// The name of each.
    pub(super) names: Vec<NameId>,
    /// For each token.
    pub(super) uses: Vec<Use>,
    /// For each write.
    pub(super) written: Vec<Option<u32>>,
    /// The parameters with the tokens that declare them.
    pub(super) parameters: Vec<(u32, u32)>,
    /// Reads without a name of their own: the token and the variable, sorted by token. A text of
    /// Rust reads the names in it, and a `return` alone the results of Go.
    pub(super) silent: Vec<(u32, u32)>,
    /// The names that an assignment writes, inside of closures too.
    pub(super) assigned: HashSet<u32>,
}

/// A name between two tokens.
#[derive(Clone, Copy, Debug)]
struct Declared {
    from: u32,
    to: u32,
    name: NameId,
    /// The node of its scope.
    scope: usize,
    /// It belongs to a closure or a comprehension.
    is_inner: bool,
    /// The row of the write that declares it.
    write: Option<usize>,
}

/// The parts around a node.
#[derive(Clone, Copy, Debug)]
struct Scope {
    node: usize,
    after: usize,
    is_inner: bool,
}

/// Finds the variable of each name. Linear, but for the sort of the names by their first token.
pub(super) fn variables(
    function: &KeptFunction,
    layout: &Layout<'_>,
    writes: &[Write],
) -> Variables {
    let mut made = Variables {
        uses: vec![Use::default(); layout.count() as usize],
        written: vec![None; writes.len()],
        ..Variables::default()
    };
    let mut declared = parameters(function, layout);
    let own_parameters = declared.len();
    declared.extend(made_names(layout, writes));
    let mut numbers: HashMap<(NameId, usize), u32> = HashMap::new();
    let mut rows = Vec::with_capacity(declared.len());
    let mut is_inner = Vec::new();
    for (index, own) in declared.iter().enumerate() {
        let next = u32::try_from(made.names.len()).unwrap_or(u32::MAX);
        let number = *numbers.entry((own.name, own.scope)).or_insert(next);
        if number == next {
            made.names.push(own.name);
            is_inner.push(own.is_inner);
        }
        if let Some(write) = own.write {
            made.written[write] = (!own.is_inner).then_some(number);
        }
        if index < own_parameters {
            made.parameters.push((number, own.from));
        }
        let from = if index < own_parameters { 0 } else { own.from };
        rows.push((from, own.to, number));
    }
    rows.sort_by_key(|&(from, ..)| from);
    let marks = Marks::new(function, layout, writes);
    let mut sweep = Sweep {
        rows: &rows,
        next: 0,
        open: HashMap::new(),
    };
    let mut closure_end = 0;
    let mut closures = marks.closures.iter().peekable();
    for token in 0..layout.count() {
        while let Some(&(_, end)) = closures.next_if(|&&(first, _)| first <= token) {
            closure_end = closure_end.max(end);
        }
        sweep.open_until(token, &made.names);
        if marks.returns.contains(&token) {
            let names = results(layout).map(|own| NameId::new(layout.value(own)));
            let found = names.filter_map(|name| sweep.find(name, token));
            made.silent.extend(found.map(|own| (token, own)));
        }
        for name in texts(layout.tokens, token) {
            let found = sweep.find(name, token);
            let found = found.filter(|&own| !is_inner[own as usize]);
            made.silent.extend(found.map(|own| (token, own)));
        }
        let Some(name) = name_at(function, layout, token) else {
            continue;
        };
        let found = sweep.find(name, token);
        let is_free = marks.made.contains(&token) || is_key(layout, token);
        made.uses[token as usize] = Use {
            variable: found.filter(|&own| !is_inner[own as usize]),
            reads: !is_free,
            scope: if token >= closure_end {
                ScopeUse::Direct
            } else if found.is_some_and(|own| is_inner[own as usize]) {
                ScopeUse::Inner
            } else {
                ScopeUse::Captured
            },
        };
    }
    late_reads(layout, writes, &mut made);
    let assigned = layout.nodes.iter();
    let assigned = assigned.filter(|own| own.kind == NodeKind::Assign);
    made.assigned = assigned.map(|own| own.token).collect();
    for (write, variable) in writes.iter().zip(&mut made.written) {
        let own = layout.nodes[write.node as usize];
        if own.kind == NodeKind::Assign {
            *variable = made.uses[own.token as usize].variable;
        }
    }
    made
}

/// `[y for x in a if (y := f(x))]` runs its value behind the write. The blocks have the order of
/// the text, so such a read counts as one of which nobody knows when it runs.
fn late_reads(layout: &Layout<'_>, writes: &[Write], made: &mut Variables) {
    let lists = layout.nodes.iter();
    let lists = lists.filter(|own| own.kind == NodeKind::ListLoop);
    let mut first_loop: HashMap<u32, u32> = HashMap::new();
    for own in lists {
        first_loop
            .entry(layout.around(own.token))
            .or_insert(own.token);
    }
    if first_loop.is_empty() {
        return;
    }
    for write in writes.iter().filter(|own| own.form != WriteForm::InList) {
        let token = layout.nodes[write.node as usize].token;
        let mut bracket = layout.around(token);
        while bracket != Tokens::NONE {
            let end = first_loop.get(&bracket).copied().unwrap_or(bracket);
            let end = if token > end { end } else { bracket };
            for place in bracket..end {
                let same = made.uses[token as usize].variable;
                let own = &mut made.uses[place as usize];
                if own.reads && same.is_some() && own.variable == same {
                    own.scope = ScopeUse::Captured;
                }
            }
            bracket = layout.around(bracket);
        }
    }
}

/// Opens names as the tokens pass.
struct Sweep<'a> {
    rows: &'a [(u32, u32, u32)],
    next: usize,
    /// For each name the variables around, the inner one last, with their ends.
    open: HashMap<NameId, Vec<(u32, u32)>>,
}

impl Sweep<'_> {
    fn open_until(&mut self, token: u32, names: &[NameId]) {
        while let Some(&(_, end, number)) = self
            .rows
            .get(self.next)
            .filter(|&&(from, ..)| from <= token)
        {
            self.next += 1;
            let open = self.open.entry(names[number as usize]).or_default();
            if open.last().is_none_or(|&(_, last)| last != number) {
                open.push((end, number));
            }
        }
    }

    fn find(&mut self, name: NameId, token: u32) -> Option<u32> {
        let open = self.open.get_mut(&name)?;
        while open.pop_if(|&mut (end, _)| end <= token).is_some() {}
        open.last().map(|&(_, number)| number)
    }
}

/// What the nodes say of tokens.
struct Marks {
    /// Names that are written here and not read, or name something else.
    made: HashSet<u32>,
    /// The first and the last token of each closure.
    closures: Vec<(u32, u32)>,
    /// Each `return` of the function itself without a value.
    returns: HashSet<u32>,
}

impl Marks {
    fn new(function: &KeptFunction, layout: &Layout<'_>, writes: &[Write]) -> Self {
        let mut marks = Self {
            made: HashSet::new(),
            closures: Vec::new(),
            returns: HashSet::new(),
        };
        let mut closure = 0;
        for (node, own) in layout.nodes.iter().enumerate().skip(1) {
            if own.kind == NodeKind::Function {
                marks.made.insert(own.token);
            }
            if matches!(own.kind, NodeKind::Function | NodeKind::Closure) {
                marks.closures.push((own.token, layout.end(node)));
                marks.made.extend(parameter_tokens(layout, node));
                closure = closure.max(layout.after(node));
            } else if own.kind == NodeKind::Return
                && node >= closure
                && is_bare_return(layout, node)
            {
                marks.returns.insert(own.token);
            }
        }
        marks.closures.sort_unstable();
        for write in writes {
            let own = layout.nodes[write.node as usize];
            if !own.has(Node::READS) {
                marks.made.insert(own.token);
            }
        }
        if layout.language == SourceLanguage::Python {
            // `a: int` reads and writes nothing.
            let steps = layout.nodes.iter();
            let steps = steps.filter(|own| own.kind == NodeKind::Statement);
            let types = steps.filter(|own| layout.operator(own.token + 1) == Some(Operator::Colon));
            marks.made.extend(types.map(|own| own.token));
        }
        let own = parameters(function, layout).into_iter();
        marks.made.extend(own.map(|own| own.from));
        marks
    }
}

/// The name at `token`. `self` of Rust is a word of the language and a parameter.
pub(super) fn name_at(function: &KeptFunction, layout: &Layout<'_>, token: u32) -> Option<NameId> {
    if layout.kind(token) == TokenKind::Name {
        return Some(NameId::new(layout.value(token)));
    }
    let is_self = layout.keyword(token) == Some(Keyword::SelfValue)
        && layout.operator(token + 1) != Some(Operator::PathSeparator);
    let first = function.parameters.first().copied();
    first.filter(|_| is_self)
}

/// True when the name is a field, the name of an argument or a part of a path.
fn is_key(layout: &Layout<'_>, token: u32) -> bool {
    let before = layout.operator_before(token);
    let after = layout.operator(token + 1);
    if matches!(
        before,
        Some(Operator::Dot | Operator::OptionalDot | Operator::PathSeparator)
    ) || after == Some(Operator::PathSeparator)
    {
        return true;
    }
    let is_first = matches!(before, Some(Operator::BraceOpen | Operator::Comma));
    let around = layout.operator(layout.around(token));
    match layout.language {
        SourceLanguage::Python => {
            after == Some(Operator::Equal)
                && around == Some(Operator::ParenOpen)
                && matches!(before, Some(Operator::ParenOpen | Operator::Comma))
        }
        // `Point{x: 1}` names a field, and `map[string]int{x: 1}` reads `x`. A read is the safe
        // answer.
        SourceLanguage::Go => false,
        SourceLanguage::Rust => {
            is_first && after == Some(Operator::Colon) && around == Some(Operator::BraceOpen)
        }
        SourceLanguage::TypeScript | SourceLanguage::Script | SourceLanguage::JavaScript => {
            // `{ a?: A; b: B }` is a type.
            let is_optional = after == Some(Operator::Question)
                && layout.operator(token + 2) == Some(Operator::Colon);
            (is_first || before == Some(Operator::Semicolon))
                && (is_optional || after == Some(Operator::Colon))
                && around == Some(Operator::BraceOpen)
        }
    }
}

fn texts(tokens: &Tokens, token: u32) -> impl Iterator<Item = NameId> + '_ {
    let is_text = tokens.kind.get(token as usize) == Some(&TokenKind::Text);
    let names = if is_text { &tokens.text_names[..] } else { &[] };
    let first = names.partition_point(|own| own.token < token);
    let own = names[first..]
        .iter()
        .take_while(move |own| own.token == token);
    own.map(|own| NameId::new(own.name))
}

/// The names in the brackets before the body, or the one before `=>`.
fn parameter_tokens(layout: &Layout<'_>, function: usize) -> Vec<u32> {
    let body = layout.children(function).last();
    let first = layout.nodes[function].token;
    let limit = body.map_or(first, |body| layout.end(body));
    let mut found = Vec::new();
    let mut place = first;
    // The receiver of Go has brackets of its own, before the name.
    while place < limit && layout.operator(place) != Some(Operator::BraceOpen) {
        let next = layout.operator(place + 1);
        if layout.kind(place) == TokenKind::Name && next == Some(Operator::FatArrow) {
            found.push(place);
            break;
        }
        if matches!(
            layout.operator(place),
            Some(Operator::FatArrow | Operator::ThinArrow)
        ) {
            break;
        }
        let Some(close) = layout.closing(place) else {
            place += 1;
            continue;
        };
        if layout.operator(place) == Some(Operator::ParenOpen) {
            let inside = place + 1..close;
            found.extend(
                inside
                    .filter(|&token| layout.around(token) == place && is_parameter(layout, token)),
            );
        }
        place = close + 1;
    }
    found
}

/// True when the part of the list up to `token` holds only signs and words.
fn is_parameter(layout: &Layout<'_>, token: u32) -> bool {
    let is_name =
        layout.kind(token) == TokenKind::Name || layout.keyword(token) == Some(Keyword::SelfValue);
    let mut before = token;
    while is_name && before > 0 {
        before -= 1;
        match layout.operator(before) {
            Some(Operator::ParenOpen | Operator::Comma) => return true,
            Some(Operator::Star | Operator::Power | Operator::Ellipsis | Operator::BitAnd) => {}
            None if matches!(layout.keyword(before), Some(Keyword::Mut | Keyword::Ref))
                || layout.kind(before) == TokenKind::Lifetime => {}
            // `private a: A` of TypeScript.
            None if layout.is_script() && layout.kind(before) == TokenKind::Name => {}
            _ => return false,
        }
    }
    false
}

/// The parameters. Each reaches the whole function.
fn parameters(function: &KeptFunction, layout: &Layout<'_>) -> Vec<Declared> {
    let tokens = parameter_tokens(layout, 0);
    let mut by_name: HashMap<NameId, u32> = HashMap::new();
    for &token in &tokens {
        if let Some(name) = name_at(function, layout, token) {
            by_name.entry(name).or_insert(token);
        }
    }
    // In Go, a short declaration can reuse a parameter only in the
    // function body itself. An inner block or header has a fresh scope.
    let scope = if layout.language == SourceLanguage::Go {
        layout
            .children(0)
            .find(|&node| layout.nodes[node].kind == NodeKind::Block)
            .unwrap_or(0)
    } else {
        0
    };
    let names = function.parameters.iter();
    let found = names.map(|&name| Declared {
        // Without its token the name counts from the start.
        from: by_name.get(&name).copied().unwrap_or(0),
        to: layout.count(),
        name,
        scope,
        is_inner: false,
        write: None,
    });
    found.collect()
}

/// The names that `Define` nodes make, and the parameters of the functions inside.
fn made_names(layout: &Layout<'_>, writes: &[Write]) -> Vec<Declared> {
    let mut row_of = vec![None; layout.nodes.len()];
    for (row, write) in writes.iter().enumerate() {
        row_of[write.node as usize] = Some(row);
    }
    let mut found = Vec::new();
    let mut open = vec![Scope {
        node: 0,
        after: layout.nodes.len(),
        is_inner: false,
    }];
    for (node, own) in layout.nodes.iter().enumerate().skip(1) {
        while open.len() > 1 && open.last().is_some_and(|scope| scope.after <= node) {
            open.pop();
        }
        let is_inner = open.last().is_some_and(|scope| scope.is_inner);
        let is_function = matches!(own.kind, NodeKind::Function | NodeKind::Closure);
        if is_function || is_scope(layout, own.kind) {
            open.push(Scope {
                node,
                after: layout.after(node),
                is_inner: is_inner || is_function,
            });
        }
        if own.kind == NodeKind::Function {
            found.extend(
                parameter_tokens(layout, node)
                    .into_iter()
                    .map(|token| Declared {
                        from: own.token,
                        to: layout.end(node),
                        name: NameId::new(layout.value(token)),
                        scope: node,
                        is_inner: true,
                        write: None,
                    }),
            );
        }
        let row = row_of[node].filter(|_| own.kind == NodeKind::Define);
        if let Some(row) = row {
            found.push(declared(layout, &open, &writes[row], row));
        }
    }
    found
}

fn is_scope(layout: &Layout<'_>, kind: NodeKind) -> bool {
    layout.language != SourceLanguage::Python
        && matches!(
            kind,
            NodeKind::Block
                | NodeKind::If
                | NodeKind::Loop
                | NodeKind::Switch
                | NodeKind::Arm
                | NodeKind::DefaultArm
                | NodeKind::Handler
        )
}

fn declared(layout: &Layout<'_>, open: &[Scope], write: &Write, row: usize) -> Declared {
    let token = layout.nodes[write.node as usize].token;
    if write.form == WriteForm::InList {
        return Declared {
            from: write.at,
            to: layout.closing(write.at).unwrap_or(layout.count()),
            name: NameId::new(layout.value(token)),
            // No node has this number.
            scope: layout.nodes.len() + write.at as usize,
            is_inner: true,
            write: Some(row),
        };
    }
    let around = write.around as usize;
    let first = layout.nodes[around].token;
    let is_var = layout.is_script() && layout.keyword(first) == Some(Keyword::Var);
    let is_own = |scope: &&Scope| {
        let kind = layout.nodes[scope.node].kind;
        !is_var || matches!(kind, NodeKind::Function | NodeKind::Closure)
    };
    let scope = open.iter().rev().find(is_own).unwrap_or(&open[0]);
    let own = layout.nodes[scope.node];
    let is_early = layout.is_script() || layout.language == SourceLanguage::Python;
    let is_parameter = matches!(own.kind, NodeKind::Closure)
        || layout.children(scope.node).next() == Some(around) && first < own.token;
    let mut made = Declared {
        from: if is_early {
            own.token.min(first)
        } else if is_parameter {
            token + 1
        } else {
            write.at
        },
        to: layout.end(scope.node),
        name: NameId::new(layout.value(token)),
        // A Rust let introduces a new binding even in the same block.
        // Its lifetime still starts after evaluating the initializer.
        scope: if layout.language == SourceLanguage::Rust
            && layout.nodes[around].kind == NodeKind::Statement
        {
            around
        } else {
            scope.node
        },
        is_inner: scope.is_inner,
        write: Some(row),
    };
    if own.kind == NodeKind::If && layout.language == SourceLanguage::Rust {
        // `else` does not see the names of the pattern.
        let block = layout.children(scope.node).nth(1);
        made.to = block.map_or(made.to, |block| layout.end(block));
    }
    made
}
