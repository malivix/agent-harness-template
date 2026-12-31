//! The `NameUses` type.

use super::super::answer::LinkCount;
use super::super::facts::{Link, NameId, RowRef};
use super::super::{Grouped, RowIndex};
use super::items::lookup::Tables;

/// Who declares a name and who uses an item.
///
/// A name behind a dot can mean every item with that name. Such users are kept once for the name
/// and not for each item, because `new` can have thousands of both.
#[derive(Clone, Debug)]
pub struct NameUses {
    declarations: Grouped<RowRef>,
    items: RowIndex,
    /// The group of the name of each item. Most names are a group of their own.
    groups: Vec<u32>,
    /// By item: the groups of the names that files give to it for everybody else.
    new_names: Grouped<u32>,
    certain: Grouped<RowRef>,
    doubtful: Grouped<RowRef>,
    /// By group of names.
    by_name: Grouped<RowRef>,
    /// Sorted by the block.
    extended: Vec<(RowRef, Link)>,
    /// What the join of calls searches too.
    tables: Tables,
}

impl NameUses {
    /// The join from its parts. `declarations` has a list for each `NameId`, and `items` numbers
    /// the rows of `FileRecord::items`, whose names are in `groups`. `users` are the certain and the
    /// doubtful users of one item, by its number, and then those of every item with a name.
    pub(super) fn new(
        declarations: Grouped<RowRef>,
        (items, groups, new_names): (RowIndex, Vec<u32>, Grouped<u32>),
        [certain, doubtful, by_name]: [Grouped<RowRef>; 3],
        tables: Tables,
        extended: Vec<(RowRef, Link)>,
    ) -> Self {
        Self {
            declarations,
            items,
            groups,
            new_names,
            certain,
            doubtful,
            by_name,
            extended,
            tables,
        }
    }

    /// The lists of `by_name` that count for an item.
    pub(super) fn groups_of(&self, number: u32) -> impl Iterator<Item = u32> + Clone + '_ {
        let own = self.groups.get(number as usize).copied();
        let new = self.new_names.of(number).iter().copied();
        own.into_iter()
            .chain(new.filter(move |&new| Some(new) != own))
    }

    /// The rows of `FileRecord::items` that declare `name`. Those of one file stand together. A
    /// block that adds methods to a type, such as `impl`, declares nothing.
    #[must_use]
    pub fn declarations(&self, name: NameId) -> &[RowRef] {
        self.declarations.of(name.number())
    }

    /// The functions that use an item, and how sure that is: first the certain ones, as many as
    /// `LinkCount::certain` says, and then the doubtful ones. A function can be in both. A use at
    /// the top of a file is [`RowRef::top`]. `None` when there is no such item.
    ///
    /// `LinkCount::missing` is always 0: a name that leads nowhere is a doubtful use of every item
    /// with that name.
    #[must_use]
    pub fn users(&self, item: RowRef) -> Option<(impl Iterator<Item = RowRef> + '_, LinkCount)> {
        let number = self.items.number(item)?;
        let certain = self.certain.of(number);
        let doubtful = self.doubtful.of(number);
        let groups = self.groups_of(number);
        let by_names: usize = groups.clone().map(|own| self.by_name.of(own).len()).sum();
        let count = LinkCount {
            certain: certain.len() as u64,
            doubtful: (doubtful.len() + by_names) as u64,
            missing: 0,
        };
        let by_name = groups.flat_map(|own| self.by_name.of(own));
        let all = certain.iter().chain(doubtful).chain(by_name);
        Some((all.copied(), count))
    }

    /// Uses stored for one declaration, without the common list for its
    /// name. A pass over all declarations must also visit `shared_users` once.
    pub(crate) fn direct_users(&self, item: RowRef) -> Option<(&[RowRef], &[RowRef])> {
        let number = self.items.number(item)?;
        Some((self.certain.of(number), self.doubtful.of(number)))
    }

    /// Possible uses indexed by the name that stands for a group of aliases.
    pub(crate) fn shared_users(&self) -> &Grouped<RowRef> {
        &self.by_name
    }

    /// Whether a use of the name could refer to this item or another with the same spelling.
    pub(crate) fn has_shared_user(&self, item: RowRef) -> bool {
        self.items.number(item).is_some_and(|number| {
            self.groups_of(number)
                .any(|group| !self.by_name.of(group).is_empty())
        })
    }

    /// How sure the uses of all items are. A name that can mean several items counts once.
    #[must_use]
    pub fn count(&self) -> LinkCount {
        let of = |users: &Grouped<RowRef>| users.values().len() as u64;
        LinkCount {
            certain: of(&self.certain),
            doubtful: of(&self.doubtful) + of(&self.by_name),
            missing: 0,
        }
    }

    /// The type that a block of methods is for: `block` is the item of a
    /// [`TypeForm::Extension`](super::super::facts::TypeForm::Extension). Such a block is no user
    /// of the type, else no dead type could be found.
    #[must_use]
    pub fn extended(&self, block: RowRef) -> Link {
        let found = self.extended.binary_search_by_key(&block, |own| own.0);
        found.map_or(Link::Missing, |index| self.extended[index].1)
    }

    /// The numbers of the items.
    pub(crate) fn items(&self) -> &RowIndex {
        &self.items
    }

    /// What a search needs beside the declared names.
    pub(super) fn tables(&self) -> &Tables {
        &self.tables
    }

    /// The items of all names.
    pub(super) fn all_declarations(&self) -> &Grouped<RowRef> {
        &self.declarations
    }
}
