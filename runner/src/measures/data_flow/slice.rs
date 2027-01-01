//! Backward slices for the values a function returns.
mod control;
pub(super) use control::parents;
mod outputs;

use super::{MeasureId, Metric, span};
use crate::engine::answer::{Amount, Reason, Value};
use crate::engine::facts::{KeptFunction, RowRef};
use crate::engine::{BitSet, DefUse, FlowGraph, Project, Work};

pub(super) struct Scores {
    tightness: f64,
    coverage: f64,
    overlap: f64,
    least: f64,
    most: f64,
    count: usize,
}

impl Metric for Scores {
    fn value(&self, _row: MeasureId) -> Value {
        Value::exact(Amount::Number(self.tightness))
    }
    fn detail(&self, _row: MeasureId) -> Option<String> {
        let number = Amount::Number;
        let noun = if self.count == 1 { "output" } else { "outputs" };
        Some(format!(
            "{} {noun}, coverage {} (min {}, max {}), overlap {}",
            self.count,
            number(self.coverage),
            number(self.least),
            number(self.most),
            number(self.overlap)
        ))
    }
}

struct Slices {
    size: usize,
    statement: Vec<usize>,
    dependencies: Vec<Vec<usize>>,
    outputs: outputs::Outputs,
}

impl Slices {
    fn new(f: &KeptFunction, work: &Work) -> Result<Self, Reason> {
        work.draw(10 * f.tokens.len() as u64 + 6 * f.nodes.len() as u64)?;
        let mut size = 0;
        let statement: Vec<_> = span::statements(f)
            .into_iter()
            .map(|start| {
                size += usize::from(start);
                size.checked_sub(1).unwrap_or(usize::MAX)
            })
            .collect();
        let outputs = outputs::find(f, &statement)?;
        if size == 0 || outputs.returns.iter().any(|&i| i >= size) {
            return Err(Reason::UnknownForm);
        }
        let mut dependencies = vec![Vec::new(); size + outputs.count];
        for root in &mut dependencies[size..] {
            work.draw(outputs.returns.len() as u64)?;
            root.extend(&outputs.returns);
        }
        Ok(Self {
            size,
            statement,
            dependencies,
            outputs,
        })
    }

    fn values(&mut self, uses: &DefUse, work: &Work) -> Result<(), Reason> {
        work.draw(uses.reads.len() as u64)?;
        for (i, read) in uses.reads.iter().enumerate() {
            let at = read.token as usize;
            if read.is_captured || self.statement[at] >= self.size {
                return Err(Reason::UnknownForm);
            }
            let owner = self.outputs.slot[at].map_or(self.statement[at], |n| self.size + n);
            let definitions = uses.definitions_of(i, work)?;
            if definitions.is_empty() {
                return Err(Reason::UnknownForm);
            }
            for d in definitions {
                let origin = uses.definitions[d as usize];
                if origin.is_parameter {
                    continue;
                }
                let position = self.statement[origin.token as usize];
                if position >= self.size {
                    return Err(Reason::UnknownForm);
                }
                self.dependencies[owner].push(position);
            }
        }
        Ok(())
    }

    fn decisions(&mut self, f: &KeptFunction, flow: &FlowGraph, work: &Work) -> Result<(), Reason> {
        work.draw((flow.steps.len() + flow.edges.len() + flow.blocks.len()) as u64)?;
        let mut next = vec![vec![]; flow.blocks.len()];
        for e in &flow.edges {
            next[e.from as usize].push(e.to as usize);
        }
        let guards = control::guards(&next, work)?;
        let offset = self.dependencies.len();
        self.dependencies
            .resize_with(offset + flow.blocks.len(), Vec::new);
        let at =
            |n: crate::engine::facts::NodeIndex| self.statement[f.nodes[n.index()].token as usize];
        for (i, block) in flow.blocks.iter().enumerate() {
            for &step in block.steps.of(&flow.steps) {
                let statement = at(step);
                if statement < self.size {
                    self.dependencies[statement].push(offset + i);
                }
            }
            for &guard in &guards[i] {
                let steps = flow.blocks[guard].steps.of(&flow.steps);
                let from = at(*steps.last().ok_or(Reason::UnknownForm)?);
                if from >= self.size {
                    return Err(Reason::UnknownForm);
                }
                self.dependencies[offset + i].push(from);
            }
        }
        Ok(())
    }

    fn reach(&self, root: usize, work: &Work) -> Result<BitSet, Reason> {
        let length = u32::try_from(self.dependencies.len()).map_err(|_size| Reason::TooLarge)?;
        work.draw(u64::from(length))?;
        let mut seen = BitSet::with_room(length);
        let mut stack = vec![root];
        while let Some(at) = stack.pop() {
            if seen.insert(u32::try_from(at).map_err(|_size| Reason::TooLarge)?) {
                let deps = &self.dependencies[at];
                work.draw(deps.len() as u64)?;
                stack.extend(deps);
            }
        }
        Ok(seen)
    }

    fn scores(&self, work: &Work) -> Result<Scores, Reason> {
        let mut common = vec![true; self.size];
        let count = self.outputs.count;
        let mut sizes = Vec::new();
        for index in 0..count {
            let reached = self.reach(self.size + index, work)?;
            let mut size = 0.;
            for (at, shared) in (0u32..).zip(&mut common) {
                let included = reached.contains(at);
                *shared &= included;
                size += f64::from(included);
            }
            sizes.push(size);
        }
        let total = common.iter().map(|_| 1.).sum::<f64>();
        let intersection = common.iter().filter(|&&v| v).map(|_| 1.).sum::<f64>();
        let n = sizes.iter().map(|_| 1.).sum::<f64>();
        Ok(Scores {
            count,
            tightness: intersection / total,
            coverage: sizes.iter().sum::<f64>() / (total * n),
            least: sizes.iter().copied().fold(total, f64::min) / total,
            most: sizes.iter().copied().fold(0., f64::max) / total,
            overlap: sizes.iter().map(|v| intersection / v).sum::<f64>() / n,
        })
    }
}

pub(super) fn count(project: &Project, row: RowRef, work: &Work) -> Result<Scores, Reason> {
    let f = super::function(project, row, work)?;
    let mut slices = Slices::new(f, work)?;
    slices.decisions(f, project.flow(row, work)?, work)?;
    if slices.outputs.count == 1 {
        return Ok(Scores {
            count: 1,
            tightness: 1.,
            coverage: 1.,
            overlap: 1.,
            least: 1.,
            most: 1.,
        });
    }
    slices.values(project.def_use(row, work)?, work)?;
    slices.scores(work)
}
