//! The `Checkpoint` type.

use super::super::facts::Tree;

/// A place in the tokens with the length of each list of the tree at that moment.
#[derive(Clone, Debug)]
pub struct Checkpoint {
    pub(super) place: u32,
    pub(super) depth: u32,
    pub(super) nodes: usize,
    pub(super) functions: usize,
    pub(super) calls: usize,
    others: [usize; 13],
}

impl Checkpoint {
    pub(super) fn new(tree: &Tree, place: u32, depth: u32) -> Self {
        Self {
            place,
            depth,
            nodes: tree.nodes.len(),
            functions: tree.functions.len(),
            calls: tree.calls.len(),
            others: [
                tree.items.len(),
                tree.types.len(),
                tree.members.len(),
                tree.bases.len(),
                tree.parameters.len(),
                tree.field_uses.len(),
                tree.imports.len(),
                tree.import_names.len(),
                tree.arguments.len(),
                tree.segments.len(),
                tree.literals.len(),
                tree.gaps.len(),
                tree.closures.len(),
            ],
        }
    }

    /// Cuts each list back to its length at that moment.
    pub(super) fn cut(&self, tree: &mut Tree) {
        tree.nodes.truncate(self.nodes);
        tree.functions.truncate(self.functions);
        tree.calls.truncate(self.calls);
        tree.items.truncate(self.others[0]);
        tree.types.truncate(self.others[1]);
        tree.members.truncate(self.others[2]);
        tree.bases.truncate(self.others[3]);
        tree.parameters.truncate(self.others[4]);
        tree.field_uses.truncate(self.others[5]);
        tree.imports.truncate(self.others[6]);
        tree.import_names.truncate(self.others[7]);
        tree.arguments.truncate(self.others[8]);
        tree.segments.truncate(self.others[9]);
        tree.literals.truncate(self.others[10]);
        tree.gaps.truncate(self.others[11]);
        tree.closures.truncate(self.others[12]);
    }
}
