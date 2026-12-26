//! The other names of items: `export { a as b }`, `pub use a as b` and `from a import b as c`.

use super::super::super::answer::Reason;
use super::super::super::facts::NameId;
use super::super::super::{BitSet, Grouped};
use super::lookup::{Lookup, is_script};
use super::meaning::Meaning;

/// Each name has a group: itself, or all names that imports without a file give to each other.
/// Who uses one of them behind a dot can mean an item with any of them.
#[derive(Debug)]
pub(super) struct NewNames {
    /// By name: the number of its group, which is that of one of its names.
    groups: Vec<u32>,
    /// By item: the groups of its other names, each once.
    pub(super) of_items: Grouped<u32>,
    /// The groups that an item without that name can have.
    given: BitSet,
}

impl NewNames {
    /// Follows each import and export with a new name to its items.
    pub(super) fn new(lookup: &Lookup<'_>) -> Result<Self, Reason> {
        let project = lookup.project;
        let equal = project.find("=");
        // `export = a` is the default too.
        let default = project.find("default").or(project.find("import"));
        let known = |name: NameId| default.filter(|_| equal == Some(name)).unwrap_or(name);
        let mut own = Self {
            groups: (0..project.names().len()).collect(),
            of_items: Grouped::new(0, &[]),
            given: BitSet::with_room(project.names().len()),
        };
        let mut pairs: Vec<(u32, NameId)> = Vec::new();
        let mut meaning = Meaning::default();
        for record in project.records() {
            lookup.draw(record.import_names.len() + record.exports.len())?;
            for (row, import) in (0..).zip(&record.imports) {
                // Another file can ask for the new name. In a script that takes an `export`.
                let is_open = import.hands_on || !is_script(record.language);
                let names = import.names.of(&record.import_names).iter();
                for name in names.filter(|name| name.name != name.here) {
                    lookup.brought_by((record.file, row), name.here, &mut meaning)?;
                    add(lookup, &meaning, name.here, &mut pairs);
                    meaning.open = meaning.open.filter(|_| is_open);
                    own.join_unknown(&meaning, known(name.name), name.here);
                }
            }
            for name in &record.exports {
                meaning.clear();
                lookup.exported(record.file, name.name, &mut meaning)?;
                add(lookup, &meaning, known(name.here), &mut pairs);
                own.join_unknown(&meaning, name.name, known(name.here));
            }
        }
        let mut groups: Vec<(u32, u32)> = Vec::with_capacity(pairs.len());
        for (item, name) in pairs {
            let group = own.group(name);
            own.given.insert(group);
            groups.push((item, group));
        }
        groups.sort_unstable();
        groups.dedup();
        own.of_items = Grouped::new(lookup.items.len(), &groups);
        for name in 0..project.names().len() {
            let group = own.group(NameId::new(name));
            own.groups[name as usize] = group;
            if group != name {
                own.given.insert(group);
            }
        }
        Ok(own)
    }

    /// The number of the group of `name`.
    pub(super) fn of(&self, name: NameId) -> u32 {
        let group = self.groups.get(name.index());
        group.copied().unwrap_or(name.number())
    }

    /// True when an item can have a name of this group beside its own one.
    pub(super) fn is_given(&self, group: u32) -> bool {
        self.given.contains(group)
    }

    /// Puts two names into one group when nobody knows which item the first one is.
    fn join_unknown(&mut self, meaning: &Meaning, one: NameId, two: NameId) {
        if meaning.open.is_none() {
            return;
        }
        let (one, two) = (self.group(one), self.group(two));
        // The smaller number stays, so the order of the files does not matter.
        self.groups[one.max(two) as usize] = one.min(two);
    }

    /// Goes to the name that stands for the group, and makes the way half as long.
    fn group(&mut self, name: NameId) -> u32 {
        let mut own = name.number();
        while self.groups[own as usize] != own {
            let above = self.groups[own as usize];
            self.groups[own as usize] = self.groups[above as usize];
            own = above;
        }
        own
    }
}

fn add(lookup: &Lookup<'_>, meaning: &Meaning, name: NameId, into: &mut Vec<(u32, NameId)>) {
    let items = meaning.items.iter();
    let items = items.filter_map(|&item| lookup.items.number(item));
    into.extend(items.map(|item| (item, name)));
}
