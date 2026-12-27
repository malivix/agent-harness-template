//! Counts the paths through each function, from the inside to the outside.
//!
//! What a path is here: a way from the start of a function to one of its ends, where a loop is
//! passed at most once. It is exact for branches and jumps that the tree shows,
//! but for a condition that mixes `&&` with `||` in brackets of its own: see [`RunOfNodes`]. A named `break` is
//! taken as one of the nearest loop. A closure counts as if it ran once where it stands, because
//! its nodes count for the function around it. Every `?` is one more end.

use super::super::facts::{Keyword, Node, NodeKind, SourceLanguage, TokenKind, Tokens, Tree};
use super::run_of_nodes::RunOfNodes;
use super::ways::{Exits, Ways, plus, times};

/// A node whose inside is being read.
struct Frame {
    node: Node,
    index: usize,
    /// The first node behind it.
    end: usize,
    run: RunOfNodes,
    /// What came before, which each kind uses in its own way.
    parts: Parts,
}

/// The parts of a node with branches.
struct Parts {
    /// The condition, or the pattern of an arm.
    condition: Ways,
    /// The block.
    body: Ways,
    /// The `else`, the second value of a ternary, or the `finally`.
    other: Ways,
    /// The statement before a loop, or the `else` of a `try`.
    first: Ways,
    /// The sum over arms or handlers.
    sum: Ways,
    /// Ways that fall from the last arm into the next one.
    falling: u64,
    /// How many values, arms or handlers there were.
    count: u32,
    has_default: bool,
}

impl Parts {
    const NEW: Self = Self {
        condition: Ways::PASS,
        body: Ways::PASS,
        other: Ways::PASS,
        first: Ways::PASS,
        sum: Ways::through(0),
        falling: 0,
        count: 0,
        has_default: false,
    };
}

/// The paths of each node of the kind `Function`, by the position of the node, rising.
///
/// It goes once over the nodes. The stack holds one frame for each level of the tree.
pub(in crate::engine) fn path_counts(
    language: SourceLanguage,
    tokens: &Tokens,
    tree: &Tree,
) -> Vec<(u32, u64)> {
    let mut found = Vec::with_capacity(tree.functions.len());
    let mut open: Vec<Frame> = Vec::new();
    for (index, &node) in tree.nodes.iter().enumerate() {
        close(&mut open, index, language, tokens, &mut found);
        let end = index + 1 + node.size as usize;
        open.push(Frame {
            node,
            index,
            // A size that sticks out of the node around it would mix up the stack.
            end: open.last().map_or(end, |around| end.min(around.end)),
            run: RunOfNodes::NEW,
            parts: Parts::NEW,
        });
    }
    close(&mut open, tree.nodes.len(), language, tokens, &mut found);
    found.sort_unstable();
    found
}

/// Ends all nodes that stop before `index` and adds each to the one around it.
fn close(
    open: &mut Vec<Frame>,
    index: usize,
    language: SourceLanguage,
    tokens: &Tokens,
    found: &mut Vec<(u32, u64)>,
) {
    while let Some(frame) = open.pop_if(|frame| frame.end <= index) {
        let (node, position) = (frame.node, frame.index);
        let mut ways = frame.ways(language, tokens);
        if node.kind == NodeKind::Function {
            found.push((u32::try_from(position).unwrap_or(u32::MAX), ways.all()));
            ways = Ways::PASS;
        }
        if let Some(around) = open.last_mut() {
            around.add(node, ways);
        }
    }
}

impl Frame {
    /// Adds a part that ended.
    fn add(&mut self, part: Node, ways: Ways) {
        let own = self.node.kind;
        if own == NodeKind::If {
            self.add_to_branch(part, ways);
        } else if own == NodeKind::Loop {
            self.add_to_loop(part, ways);
        } else if own == NodeKind::Switch {
            self.add_to_switch(part, ways);
        } else if own == NodeKind::Try {
            self.add_to_try(part, ways);
        } else if own == NodeKind::Ternary {
            self.add_to_ternary(part, ways);
        } else if part.kind == NodeKind::And {
            self.run.and();
        } else if part.kind == NodeKind::Or {
            self.run.or();
        } else if part.kind == NodeKind::Coalesce {
            self.run.coalesce();
        } else {
            self.run.add(ways);
        }
    }

    fn add_to_branch(&mut self, part: Node, ways: Ways) {
        let place = if part.kind == NodeKind::Condition {
            &mut self.parts.condition
        } else if part.kind == NodeKind::Block && !part.has(Node::ELSE) {
            &mut self.parts.body
        } else {
            &mut self.parts.other
        };
        *place = ways;
    }

    fn add_to_loop(&mut self, part: Node, ways: Ways) {
        let place = if part.kind == NodeKind::Condition {
            &mut self.parts.condition
        } else if part.kind == NodeKind::Statement && part.has(Node::UPDATE) {
            // The update runs after the block. It stands before it, so it waits here.
            &mut self.parts.sum
        } else if part.kind == NodeKind::Block && part.has(Node::ELSE) {
            &mut self.parts.other
        } else if part.kind == NodeKind::Block {
            &mut self.parts.body
        } else {
            &mut self.parts.first
        };
        *place = ways;
    }

    fn add_to_switch(&mut self, part: Node, ways: Ways) {
        if !matches!(part.kind, NodeKind::Arm | NodeKind::DefaultArm) {
            self.parts.condition = ways;
            return;
        }
        let parts = &mut self.parts;
        let entries = plus(1, parts.falling);
        let on = times(ways.on, entries);
        parts.count = parts.count.saturating_add(1);
        parts.has_default |= part.kind == NodeKind::DefaultArm;
        parts.sum.exits = parts.sum.exits.plus(ways.exits.times(entries));
        if part.has(Node::FALLS_THROUGH) {
            parts.falling = on;
        } else {
            parts.falling = 0;
            parts.sum.on = plus(parts.sum.on, on);
        }
    }

    fn add_to_try(&mut self, part: Node, ways: Ways) {
        let parts = &mut self.parts;
        if part.kind == NodeKind::Handler {
            parts.sum.on = plus(parts.sum.on, ways.on);
            parts.sum.exits = parts.sum.exits.plus(ways.exits);
        } else if part.kind == NodeKind::Finally {
            parts.other = ways;
        } else if part.has(Node::ELSE) {
            parts.first = ways;
        } else {
            parts.body = ways;
        }
    }

    fn add_to_ternary(&mut self, part: Node, ways: Ways) {
        let parts = &mut self.parts;
        if part.has(Node::TESTED) {
            parts.condition = ways;
        } else if parts.count == 0 {
            parts.count = 1;
            parts.body = ways;
        } else {
            parts.other = ways;
        }
    }

    /// The ways through the whole node.
    fn ways(self, language: SourceLanguage, tokens: &Tokens) -> Ways {
        let run = self.run;
        match self.node.kind {
            NodeKind::If | NodeKind::Ternary => self.parts.branch(),
            NodeKind::Loop => self.parts.round(self.node),
            NodeKind::Switch => {
                let mut parts = self.parts;
                // `select` waits until one of its arms fits.
                parts.has_default |= is_select(tokens, self.node.token);
                parts.choice(language)
            }
            NodeKind::Try => self.parts.guarded(),
            // Its ends lead back to where it was called.
            NodeKind::Closure => Ways::through(run.end().all()),
            NodeKind::Return if self.node.has(Node::ON_ERROR) => {
                let ways = run.end();
                let end = Exits {
                    end: ways.on,
                    ..Exits::default()
                };
                Ways {
                    exits: ways.exits.plus(end),
                    ..ways
                }
            }
            NodeKind::Return | NodeKind::Throw => {
                let ways = run.end();
                let end = Exits {
                    end: ways.on,
                    ..Exits::default()
                };
                Ways::leaving(ways.exits.plus(end))
            }
            NodeKind::Break => Ways::leaving(self.jump(Exits {
                out: 1,
                ..Exits::default()
            })),
            NodeKind::Continue => Ways::leaving(self.jump(Exits {
                round: 1,
                ..Exits::default()
            })),
            NodeKind::Function
            | NodeKind::Arm
            | NodeKind::DefaultArm
            | NodeKind::Handler
            | NodeKind::Finally
            | NodeKind::Block
            | NodeKind::Condition
            | NodeKind::Statement
            | NodeKind::Assign
            | NodeKind::Define
            | NodeKind::Call
            | NodeKind::Await
            | NodeKind::And
            | NodeKind::Or
            | NodeKind::Coalesce
            | NodeKind::ListLoop
            | NodeKind::ListFilter => run.end(),
        }
    }

    fn jump(&self, near: Exits) -> Exits {
        if self.node.has(Node::LABELED) {
            return Exits {
                far: 1,
                ..Exits::default()
            };
        }
        near
    }
}

impl Parts {
    fn branch(self) -> Ways {
        let Self {
            condition,
            body,
            other,
            ..
        } = self;
        let on = plus(times(condition.yes, body.on), times(condition.no, other.on));
        let exits = condition.exits.plus(body.exits.times(condition.yes));
        Ways {
            exits: exits.plus(other.exits.times(condition.no)),
            ..Ways::through(on)
        }
    }

    fn round(self, node: Node) -> Ways {
        let Self {
            condition,
            body,
            other,
            first,
            sum: update,
            ..
        } = self;
        let update = update.on.max(1);
        let round = times(plus(body.on, body.exits.round), update);
        let leaving = plus(body.exits.out, body.exits.far);
        let mut end = body.exits.end;
        let on = if node.has(Node::ENDLESS) && leaving == 0 {
            // Nobody comes out, so a round is the end of the path.
            end = plus(end, round);
            0
        } else if node.has(Node::ENDLESS) {
            plus(leaving, round)
        } else if node.has(Node::AFTER) {
            end = plus(end, times(round, condition.exits.end));
            plus(leaving, times(round, condition.no))
        } else {
            let done = plus(condition.no, times(condition.yes, round));
            let own = Exits {
                end: plus(condition.exits.end, times(condition.yes, end)),
                ..Exits::default()
            };
            let exits = own.plus(other.exits.times(done));
            let left = times(condition.yes, leaving);
            return Ways {
                exits: first.exits.plus(exits.times(first.on)),
                ..Ways::through(times(first.on, plus(times(done, other.on), left)))
            };
        };
        let own = Exits {
            end,
            ..Exits::default()
        };
        Ways {
            exits: first.exits.plus(own.times(first.on)),
            ..Ways::through(times(first.on, on))
        }
    }

    fn choice(self, language: SourceLanguage) -> Ways {
        let mut on = plus(self.sum.on, self.falling);
        let mut exits = self.sum.exits;
        // `match` in Rust covers every value. Elsewhere a value can fit no arm.
        let is_covered = self.has_default || language == SourceLanguage::Rust;
        if !is_covered || self.count == 0 {
            on = plus(on, 1);
        }
        // There a `break` leaves the switch, and here the loop around it.
        if !matches!(language, SourceLanguage::Rust | SourceLanguage::Python) {
            on = plus(on, exits.out);
            exits.out = 0;
        }
        Ways {
            exits: self.condition.exits.plus(exits.times(self.condition.on)),
            ..Ways::through(times(self.condition.on, on))
        }
    }

    fn guarded(self) -> Ways {
        let Self {
            body,
            other: last,
            first: rest,
            sum: handlers,
            ..
        } = self;
        let on = plus(times(body.on, rest.on), handlers.on);
        let exits = body.exits.plus(rest.exits.times(body.on));
        let exits = exits.plus(handlers.exits).times(last.on);
        Ways {
            exits: exits.plus(last.exits),
            ..Ways::through(times(on, last.on))
        }
    }
}

fn is_select(tokens: &Tokens, token: u32) -> bool {
    let index = token as usize;
    tokens.kind.get(index) == Some(&TokenKind::Keyword)
        && tokens.value.get(index) == Some(&Keyword::Select.code())
}
