//! Blocks and edges while they grow, and where a jump leads.

use super::super::Graph;
use super::super::Work;
use super::super::answer::Reason;
use super::super::facts::{NodeIndex, RowRef, Rows};
use super::{EdgeKind, FlowBlock, FlowEdge, FlowGraph, Write};

/// What a block does with names, in the order in which it runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::engine) struct Piece {
    pub(in crate::engine) block: u32,
    pub(in crate::engine) act: Act,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::engine) enum Act {
    /// It runs the tokens from the first up to the second.
    Tokens(u32, u32),
    /// It does the write at this position of the writes.
    Write(u32),
}

/// A part of the function that a jump can leave.
#[derive(Debug)]
pub(super) struct Frame {
    /// Its first token. A label stands before it or, in Rust, at it.
    pub(super) token: u32,
    /// Token following the construct for a break.
    pub(super) end: u32,
    pub(super) kind: FrameKind,
    /// The block behind it.
    pub(super) after: u32,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum FrameKind {
    /// Block and token for a continue.
    Loop(u32, u32),
    Switch,
    Block,
    /// `async {}` of Rust: `return` and `?` leave only it.
    Async,
    /// A `try` with the block that looks for a handler.
    Try(u32),
    /// A `try` with the first block of its `finally`, and what waits behind it.
    Finally(u32, Vec<Exit>),
}

/// Where control goes when it leaves something.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Exit {
    /// To the block, when only so many frames are left.
    To(u32, usize, EdgeKind),
    /// To the next handler or `finally`, or out of the function.
    Raise,
}

/// Blocks have numbers in the order in which they are thought of. At the end they get those in
/// which they were filled, which is the order of the text.
#[derive(Debug, Default)]
pub(super) struct Maker {
    /// The rows in `steps`.
    blocks: Vec<Rows>,
    /// The blocks in the order in which they were filled.
    order: Vec<u32>,
    steps: Vec<NodeIndex>,
    edges: Vec<FlowEdge>,
    pieces: Vec<Piece>,
    pub(super) frames: Vec<Frame>,
    /// Issuing block, jump token and target token.
    pub(super) jumps: Vec<(u32, u32, u32)>,
    /// How many frames can stop an error.
    guards: u32,
    /// All ways into the current block come from blocks that lead to the same handler. So the
    /// handler sees the names as they were before it.
    is_covered: bool,
    /// The current block was started when an error led elsewhere.
    is_outside: bool,
    /// For each block whether a way from the entry leads to it. When a block is started, all ways
    /// into it are known, but for those back to it and the `goto` of Go.
    is_live: Vec<bool>,
    pub(super) current: u32,
}

impl Maker {
    pub(super) const ENTRY: u32 = 0;
    pub(super) const EXIT: u32 = 1;

    pub(super) fn new() -> Self {
        let mut maker = Self::default();
        maker.block();
        maker.block();
        maker.start(Self::ENTRY);
        maker.cut();
        maker
    }

    /// A new block that nothing leads to yet.
    pub(super) fn block(&mut self) -> u32 {
        self.blocks.push(Rows::default());
        self.is_live.push(self.blocks.len() == 1);
        number(self.blocks.len() - 1)
    }

    /// Fills `block` from now on.
    ///
    /// Each block below a `try` has a way to its handler, and holds one step there. So a handler
    /// sees the names as they are before and after each step.
    pub(super) fn start(&mut self, block: u32) {
        let place = number(self.steps.len());
        self.blocks[block as usize] = Rows {
            start: place,
            end: place,
        };
        self.order.push(block);
        self.current = block;
        self.is_covered = false;
        self.is_outside = false;
        if self.guards > 0 {
            self.exit(Exit::Raise);
        }
    }

    /// Goes on in a new block.
    pub(super) fn cut(&mut self) {
        let next = self.block();
        self.edge(next, EdgeKind::Next);
        let is_covered = !self.is_outside;
        self.start(next);
        self.is_covered = is_covered;
    }

    /// Goes on in a block that nothing leads to.
    pub(super) fn start_dead(&mut self) {
        let next = self.block();
        self.start(next);
    }

    /// Says that a way from the current block to this one will come.
    pub(super) fn foresee(&mut self, block: u32) {
        self.is_live[block as usize] |= self.is_live[self.current as usize];
    }

    pub(super) fn edge(&mut self, to: u32, kind: EdgeKind) {
        self.edge_from(self.current, to, kind);
    }

    pub(super) fn edge_from(&mut self, from: u32, to: u32, kind: EdgeKind) {
        self.edges.push(FlowEdge { from, to, kind });
        self.is_live[to as usize] |= self.is_live[from as usize];
    }

    pub(super) fn step(&mut self, node: usize) {
        let rows = self.blocks[self.current as usize];
        if self.guards > 0 && !(rows.is_empty() && self.is_covered) {
            self.cut();
        }
        self.steps.push(NodeIndex(number(node)));
        self.blocks[self.current as usize].end = number(self.steps.len());
    }

    pub(super) fn act(&mut self, act: Act) {
        self.pieces.push(Piece {
            block: self.current,
            act,
        });
    }

    /// True when a handler has to see the names as they are before the next write.
    pub(super) fn needs_cut(&self) -> bool {
        self.guards > 0 && !self.is_covered
    }

    /// Says that the current block has written.
    pub(super) fn wrote(&mut self) {
        self.is_covered = false;
    }

    pub(super) fn push(&mut self, frame: Frame) {
        self.guards += u32::from(is_guard(&frame.kind));
        self.is_outside |= is_guard(&frame.kind);
        self.frames.push(frame);
    }

    pub(super) fn pop(&mut self) -> Option<Frame> {
        let frame = self.frames.pop()?;
        self.guards -= u32::from(is_guard(&frame.kind));
        self.is_outside |= is_guard(&frame.kind);
        Some(frame)
    }

    /// Leads the current block to `exit`, through each `finally` on the way.
    pub(super) fn exit(&mut self, exit: Exit) {
        let left = match exit {
            Exit::To(_, left, _) => left,
            Exit::Raise => 0,
        };
        let is_stop = |frame: &Frame| match frame.kind {
            FrameKind::Finally(..) => true,
            FrameKind::Try(_) => exit == Exit::Raise,
            FrameKind::Loop(..) | FrameKind::Switch | FrameKind::Block | FrameKind::Async => false,
        };
        let is_live = self.is_live[self.current as usize];
        let stop = self.frames[left..]
            .iter_mut()
            .rev()
            .find(|own| is_stop(own));
        let (to, kind) = match (stop.map(|stop| &mut stop.kind), exit) {
            (Some(FrameKind::Finally(first, waiting)), _) => {
                // Few: one for each part around it that a jump can leave.
                if is_live && !waiting.contains(&exit) {
                    waiting.push(exit);
                }
                let is_error = exit == Exit::Raise;
                let kind = if is_error {
                    EdgeKind::Error
                } else {
                    EdgeKind::Next
                };
                (*first, kind)
            }
            (Some(FrameKind::Try(caught)), _) => (*caught, EdgeKind::Error),
            (_, Exit::To(block, _, kind)) => (block, kind),
            (_, Exit::Raise) => (Self::EXIT, EdgeKind::Error),
        };
        self.edge(to, kind);
    }

    /// Gives the blocks their numbers. A block that nothing reaches stays when it has steps, but
    /// no way leads from it to one that is reached: what it writes never gets there.
    pub(super) fn finish(
        mut self,
        function: RowRef,
        writes: Vec<Write>,
        work: &Work,
    ) -> Result<FlowGraph, Reason> {
        self.start(Self::EXIT);
        let count = number(self.blocks.len());
        work.draw(u64::from(count) + self.edges.len() as u64 * 4 + self.pieces.len() as u64)?;
        let ways: Vec<(u32, u32)> = self.edges.iter().map(|edge| (edge.from, edge.to)).collect();
        let seen = Graph::from_edges(count, &ways)?.reach_from(&[Self::ENTRY], work)?;
        let mut numbers = vec![None; count as usize];
        let mut blocks = Vec::new();
        for &block in &self.order {
            let steps = self.blocks[block as usize];
            if block == Self::EXIT || seen.contains(block) || !steps.is_empty() {
                numbers[block as usize] = Some(number(blocks.len()));
                blocks.push(FlowBlock { steps });
            }
        }
        let edges = self.edges.iter().filter_map(|edge| {
            let is_lost = !seen.contains(edge.from) && seen.contains(edge.to);
            let is_kept = !is_lost && (seen.contains(edge.from) || edge.to != Self::EXIT);
            Some(FlowEdge {
                from: numbers[edge.from as usize]?,
                to: numbers[edge.to as usize]?,
                kind: is_kept.then_some(edge.kind)?,
            })
        });
        let mut edges: Vec<FlowEdge> = edges.collect();
        edges.sort_unstable();
        edges.dedup();
        let pieces = self.pieces.iter().filter_map(|piece| {
            let block = numbers[piece.block as usize]?;
            Some(Piece { block, ..*piece })
        });
        let pieces = pieces.collect();
        let jumps = self
            .jumps
            .into_iter()
            .filter(|&(block, ..)| seen.contains(block))
            .map(|(_, from, to)| (from, to))
            .collect();
        Ok(FlowGraph {
            jumps,
            blocks,
            steps: self.steps,
            edges,
            function,
            pieces,
            writes,
        })
    }
}

fn is_guard(kind: &FrameKind) -> bool {
    matches!(kind, FrameKind::Try(_) | FrameKind::Finally(..))
}

/// The lists here are never longer than the tokens and nodes of a function by more than a small
/// factor, and those have 32 bits.
pub(super) fn number(index: usize) -> u32 {
    u32::try_from(index).unwrap_or(u32::MAX)
}
