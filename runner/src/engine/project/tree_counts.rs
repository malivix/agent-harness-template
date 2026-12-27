//! Counts the nodes of each function.

use super::super::facts::{Counts, FileText, Keyword, Node, NodeKind, SourceLanguage, TokenKind};
use super::outline::Outline;

/// A node with nodes below it.
struct Level {
    /// The first node behind it.
    end: usize,
    kind: NodeKind,
    /// The function that its inside belongs to.
    row: Option<u32>,
    /// Open branches and loops.
    depth: u16,
    /// The points that a branch in it gets for being inside.
    nesting: u32,
    /// A switch that covers every value, and no case for the rest was seen in it yet.
    has_last_arm: bool,
}

/// Adds the counts of the tree to `counts`, by row.
///
/// - A node belongs to the innermost function whose tokens hold it. So the default value of a
///   parameter counts for its function, wherever the reader puts its node.
/// - `depth` counts an `if`, a loop, a switch and a `try` each as one, with all of their parts. A
///   chain of `else if` is one. Inside of a closure it starts again at 0.
/// - `cognitive` gives a branch, loop, switch, handler and ternary one point and one more for each
///   of them around it, also through a closure. An `else`, a chained `if`, a run of equal `&&` or
///   `||` and a jump to a named loop get one point. A function that calls itself gets none here:
///   that needs the links.
pub(in crate::engine) fn add_tree_counts(
    file: &FileText<'_>,
    outline: &Outline,
    counts: &mut [Counts],
) {
    let mut finder = outline.finder();
    let mut open: Vec<Level> = Vec::new();
    for (index, &node) in file.tree.nodes.iter().enumerate() {
        while open.pop_if(|level| level.end <= index).is_some() {}
        // The name of a function that is a value stands before its first token.
        let row = if node.kind == NodeKind::Function {
            None
        } else if node.kind == NodeKind::Ternary {
            finder.row_around(node.token)
        } else {
            finder.row(node.token)
        };
        let around = open.last();
        let around_kind = around.map(|level| level.kind);
        let around = around.filter(|level| level.row == row);
        let (mut depth, mut nesting) = around.map_or((0, 0), |level| (level.depth, level.nesting));
        let own = row.and_then(|row| counts.get_mut(row as usize));
        if let Some(own) = own {
            add_node(own, node);
            own.last_arms = own
                .last_arms
                .saturating_add(u16::from(is_complete_switch(file, node)));
            own.cognitive = own
                .cognitive
                .saturating_add(points(node, around_kind, nesting));
            depth = depth.saturating_add(u16::from(opens_block(node)));
            own.depth = own.depth.max(depth);
        }
        if node.kind == NodeKind::DefaultArm {
            has_rest(open.last_mut(), counts);
        }
        let has_last_arm = is_complete_switch(file, node);
        if node.kind == NodeKind::Closure {
            depth = 0;
        }
        if deepens(node) {
            nesting = nesting.saturating_add(1);
        }
        if node.size > 0 {
            open.push(Level {
                end: index + 1 + node.size as usize,
                kind: node.kind,
                row,
                depth,
                nesting,
                has_last_arm,
            });
        }
    }
}

/// True for a switch with cases of which one is always taken, also without a case for the rest.
fn is_complete_switch(file: &FileText<'_>, node: Node) -> bool {
    if node.kind != NodeKind::Switch || node.count == 0 {
        return false;
    }
    match file.language {
        SourceLanguage::Rust => true,
        // It waits until a case can run. A `switch` goes on when no case fits.
        SourceLanguage::Go => {
            let tokens = file.tokens;
            let token = node.token as usize;
            tokens.kind.get(token) == Some(&TokenKind::Keyword)
                && tokens.value.get(token) == Some(&Keyword::Select.code())
        }
        SourceLanguage::Python
        | SourceLanguage::TypeScript
        | SourceLanguage::Script
        | SourceLanguage::JavaScript => false,
    }
}

/// Takes the last arm of a switch back: it has a case for the rest.
fn has_rest(switch: Option<&mut Level>, counts: &mut [Counts]) {
    let row = switch.and_then(|switch| {
        let had_last_arm = std::mem::take(&mut switch.has_last_arm);
        switch.row.filter(|_| had_last_arm)
    });
    if let Some(own) = row.and_then(|row| counts.get_mut(row as usize)) {
        own.last_arms = own.last_arms.saturating_sub(1);
    }
}

fn add_node(counts: &mut Counts, node: Node) {
    if node.kind == NodeKind::Loop && node.has(Node::ENDLESS) {
        counts.endless_loops = counts.endless_loops.saturating_add(1);
    }
    let count = match node.kind {
        NodeKind::If | NodeKind::Ternary => &mut counts.decisions,
        NodeKind::Arm => &mut counts.arms,
        NodeKind::And | NodeKind::Or | NodeKind::Coalesce => &mut counts.short_circuits,
        NodeKind::Loop | NodeKind::ListLoop | NodeKind::ListFilter => &mut counts.loops,
        NodeKind::Handler => &mut counts.handlers,
        NodeKind::Return if !node.has(Node::ON_ERROR) => &mut counts.returns,
        NodeKind::Return | NodeKind::Throw => &mut counts.error_exits,
        NodeKind::Call => &mut counts.calls,
        NodeKind::Assign | NodeKind::Define => &mut counts.assignments,
        NodeKind::Function
        | NodeKind::Closure
        | NodeKind::Switch
        | NodeKind::DefaultArm
        | NodeKind::Try
        | NodeKind::Finally
        | NodeKind::Block
        | NodeKind::Condition
        | NodeKind::Statement
        | NodeKind::Await
        | NodeKind::Break
        | NodeKind::Continue => return,
    };
    *count = count.saturating_add(1);
}

fn is_chained(node: Node) -> bool {
    node.kind == NodeKind::If && node.has(Node::CHAINED)
}

fn opens_block(node: Node) -> bool {
    let has_blocks = matches!(
        node.kind,
        NodeKind::If | NodeKind::Loop | NodeKind::Switch | NodeKind::Try
    );
    has_blocks && !is_chained(node)
}

/// True for what gets a point more for each one around it.
fn is_branch(node: Node) -> bool {
    let is_kind = matches!(
        node.kind,
        NodeKind::If | NodeKind::Loop | NodeKind::Switch | NodeKind::Handler | NodeKind::Ternary
    );
    is_kind && !is_chained(node)
}

fn deepens(node: Node) -> bool {
    is_branch(node) || node.kind == NodeKind::Closure
}

fn points(node: Node, around: Option<NodeKind>, nesting: u32) -> u32 {
    if is_branch(node) {
        return nesting.saturating_add(1);
    }
    // The `else` of a `try` runs when nothing went wrong, so it is no branch.
    let has_else = matches!(around, Some(NodeKind::If | NodeKind::Loop));
    let is_point = is_chained(node)
        || (node.kind == NodeKind::Block && node.has(Node::ELSE) && has_else)
        || (matches!(node.kind, NodeKind::And | NodeKind::Or) && node.has(Node::RUN_START))
        || (matches!(node.kind, NodeKind::Break | NodeKind::Continue) && node.has(Node::LABELED));
    u32::from(is_point)
}
