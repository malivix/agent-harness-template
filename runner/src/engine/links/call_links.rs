//! The `CallLinks` type.

use super::super::answer::LinkCount;
use super::super::facts::{Link, RowRef};
use super::super::{Grouped, RowIndex};

/// Which call reaches which item.
#[derive(Clone, Debug)]
pub struct CallLinks {
    calls: RowIndex,
    targets: Vec<Link>,
    items: RowIndex,
    callers: Grouped<RowRef>,
    functions: RowIndex,
    calls_of: Grouped<u32>,
}

impl CallLinks {
    /// The join from its parts. `calls` has a link for each number of its index, `callers` a list
    /// for each item, and `calls_of` a list for each function.
    #[must_use]
    pub fn new(
        calls: (RowIndex, Vec<Link>),
        callers: (RowIndex, Grouped<RowRef>),
        calls_of: (RowIndex, Grouped<u32>),
    ) -> Self {
        Self {
            calls: calls.0,
            targets: calls.1,
            items: callers.0,
            callers: callers.1,
            functions: calls_of.0,
            calls_of: calls_of.1,
        }
    }

    /// Where a row of `FileRecord::calls` leads. [`Link::Missing`] for a row that is not there.
    #[must_use]
    pub fn target(&self, call: RowRef) -> Link {
        let number = self.calls.number(call);
        let link = number.and_then(|number| self.targets.get(number as usize));
        link.copied().unwrap_or(Link::Missing)
    }

    /// How sure the targets of all calls are. A call of a local value or of a package counts as
    /// certain: it leads to no item here.
    #[must_use]
    pub fn count(&self) -> LinkCount {
        let mut count = LinkCount::default();
        for target in &self.targets {
            match target {
                Link::Certain(_) | Link::Local | Link::Outside(_) => count.certain += 1,
                Link::Doubtful { .. } => count.doubtful += 1,
                Link::Missing => count.missing += 1,
            }
        }
        count
    }

    /// The functions with a certain call of this row of `FileRecord::items`. A call at the top of
    /// a file is [`RowRef::top`].
    ///
    /// An empty list does not say that nobody calls it: ask [`NameUses::users`](super::NameUses::users)
    /// too. It has the doubtful calls and those inside a macro of Rust, which have no row.
    #[must_use]
    pub fn callers(&self, item: RowRef) -> &[RowRef] {
        let number = self.items.number(item);
        number.map_or(&[], |number| self.callers.of(number))
    }

    /// The calls inside this row of `FileRecord::functions`, as rows of `FileRecord::calls` of
    /// the same file.
    #[must_use]
    pub fn calls_of(&self, function: RowRef) -> &[u32] {
        let number = self.functions.number(function);
        number.map_or(&[], |number| self.calls_of.of(number))
    }
}
