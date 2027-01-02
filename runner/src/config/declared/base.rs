//! Which declarations count: those of the merge bases before those of the change.

use std::collections::BTreeSet;

use super::{CriticalFunction, Declared};

fn functions(
    head: Vec<CriticalFunction>,
    bases: &[Declared],
    get: fn(&Declared) -> &Vec<CriticalFunction>,
) -> Vec<CriticalFunction> {
    counted(head, bases, get, |one| [&one.path, &one.function])
}

impl Declared {
    /// `self` as it counts beside the files at the merge bases. An entry of a base stays as it is
    /// there, also when the change edits or removes it. When two bases have different entries for
    /// one thing, both count, so the stricter one does. A limit of a base for all places, `*`, also
    /// holds for a place that the change names itself.
    pub(crate) fn beside(self, bases: &[Self]) -> Self {
        let all = |get: fn(&Self) -> bool| bases.iter().find(|base| get(base));
        let layers = all(|base| !base.layers.order.is_empty()).map(|base| base.layers.clone());
        let codes = bases.iter().find_map(|b| b.error_codes.clone());
        Self {
            layers: layers.unwrap_or(self.layers),
            libraries: shared_entries(bases, |d| &d.libraries),
            error_codes: codes.or(self.error_codes),
            criticals: functions(self.criticals, bases, |of| &of.criticals),
            bans: counted(
                self.bans,
                bases,
                |of| &of.bans,
                |one| [&one.path, one.kind.word()],
            ),
            log_wrappers: functions(self.log_wrappers, bases, |of| &of.log_wrappers),
            services: counted(
                self.services,
                bases,
                |of| &of.services,
                |one| [&one.name, ""],
            ),
            call_alerts: call_alerts(self.call_alerts, bases),
            tables: counted(self.tables, bases, |of| &of.tables, |one| [&one.name, ""]),
            queues: models(self.queues, bases, |d| &d.queues),
            quorums: models(self.quorums, bases, |d| &d.quorums),
            // The reader compares the whole current history with each base.
            privacy_ledgers: self.privacy_ledgers,
            combinations: self.combinations,
            column_rules: self.column_rules,
            messages: counted(self.messages, bases, |d| &d.messages, |m| [&m.name, ""]),
            databases: counted(self.databases, bases, |d| &d.databases, |db| [&db.name, ""]),
            small_tables: shared_entries(bases, |d| &d.small_tables),
            states: counted(self.states, bases, |of| &of.states, |one| [&one.name, ""]),
            erasure_stores: super::ErasureStore::merge(&self.erasure_stores, bases),
            personal: counted(
                self.personal,
                bases,
                |of| &of.personal,
                |one| [&one.field, ""],
            ),
            contrast: counted(
                self.contrast,
                bases,
                |d| &d.contrast,
                |c| [&c.file, &c.name],
            ),
            environments: counted(
                self.environments,
                bases,
                |of| &of.environments,
                |one| [&one.name, ""],
            ),
            options: counted(self.options, bases, |of| &of.options, |one| [&one.name, ""]),
            drift: shared_entries(bases, |d| &d.drift),
            plans: shared_entries(bases, |d| &d.plans),
            setups: shared_entries(bases, |d| &d.setups),
            named_tests: shared_entries(bases, |d| &d.named_tests),
            build_inputs: shared_entries(bases, |d| &d.build_inputs),
            build_targets: targets(self.build_targets, bases),
            reproducible: shared_entries(bases, |d| &d.reproducible),
            release_artifacts: shared_entries(bases, |d| &d.release_artifacts),
            maintenance_reports: shared_entries(bases, |d| &d.maintenance_reports),
            // Without the unit: another one must not make it a new limit.
            limits: counted(
                local_limits(self.limits, bases),
                bases,
                |of| &of.limits,
                |one| [&one.row, &one.place],
            ),
            store_totals: store_totals(self.store_totals, bases),
            rules: counted(
                self.rules,
                bases,
                |of| &of.rules,
                |one| [&one.store, &one.name],
            ),
            test_systems: in_each(bases, |of| &of.test_systems),
            inventory_exclude: shared_entries(bases, |d| &d.inventory_exclude),
            partners: in_each(bases, |of| &of.partners),
            licence_allow: shared_policy(bases),
            allowed: in_each(bases, |of| &of.allowed),
        }
    }
}

fn call_alerts(head: Vec<super::CallAlert>, bases: &[Declared]) -> Vec<super::CallAlert> {
    counted(head, bases, |d| &d.call_alerts, |r| [&r.caller, &r.to])
}

fn store_totals(head: Vec<super::StoreTotal>, bases: &[Declared]) -> Vec<super::StoreTotal> {
    counted(head, bases, |d| &d.store_totals, |r| [&r.name, &r.fault])
}

fn local_limits(
    limits: Vec<super::DeclaredLimit>,
    bases: &[Declared],
) -> Vec<super::DeclaredLimit> {
    let is_for_all = |row: &str| {
        let mut prior = bases.iter().flat_map(|base| &base.limits);
        prior.any(|limit| limit.row == row && limit.place == "*")
    };
    let mut own_limits = limits;
    own_limits.retain(|limit| !is_for_all(&limit.row));
    own_limits
}

fn targets(head: Vec<super::BuildTarget>, bases: &[Declared]) -> Vec<super::BuildTarget> {
    counted(
        head,
        bases,
        |d| &d.build_targets,
        |v| [&v.manifest, &v.target],
    )
}

fn shared_policy(bases: &[Declared]) -> Vec<String> {
    let Some((first, rest)) = bases.split_first() else {
        return Vec::new();
    };
    if rest
        .iter()
        .all(|other| other.licence_allow == first.licence_allow)
    {
        first.licence_allow.clone()
    } else {
        Vec::new()
    }
}

/// The entries of all bases, each once, and those of the change that no base has under this key.
fn counted<T: Clone + PartialEq>(
    head: Vec<T>,
    bases: &[Declared],
    list: impl Fn(&Declared) -> &Vec<T>,
    key: impl Fn(&T) -> [&str; 2],
) -> Vec<T> {
    let mut all: Vec<T> = Vec::new();
    for (at, base) in bases.iter().enumerate() {
        let before = &bases[..at];
        let is_new = |one: &&T| !before.iter().any(|older| list(older).contains(one));
        all.extend(list(base).iter().filter(is_new).cloned());
    }
    let known: BTreeSet<[&str; 2]> = bases.iter().flat_map(&list).map(&key).collect();
    all.extend(head.into_iter().filter(|one| !known.contains(&key(one))));
    all
}

/// The entries that every base has. They free something, so a change cannot bring one, and one
/// that only a part of the bases has is in doubt.
fn in_each<T: Clone + PartialEq>(
    bases: &[Declared],
    list: impl Fn(&Declared) -> &Vec<T>,
) -> Vec<T> {
    let Some((first, others)) = bases.split_first() else {
        return Vec::new();
    };
    let is_in_all = |one: &&T| others.iter().all(|base| list(base).contains(one));
    list(first).iter().filter(is_in_all).cloned().collect()
}

/// Keep the order of the first base and index the other lists only once.
fn shared_entries<T: Clone + Eq + std::hash::Hash>(
    bases: &[Declared],
    list: impl Fn(&Declared) -> &[T],
) -> Vec<T> {
    let Some((first, rest)) = bases.split_first() else {
        return Vec::new();
    };
    let values = list(first);
    if values.is_empty() {
        return Vec::new();
    }
    let others: Vec<std::collections::HashSet<_>> =
        rest.iter().map(|b| list(b).iter().collect()).collect();
    values
        .iter()
        .filter(|item| others.iter().all(|index| index.contains(*item)))
        .cloned()
        .collect()
}

/// Use the latest inputs without relaxing an earlier promise by editing or
/// deleting its declaration. Leave conflicting or duplicate entries visible.
fn models<T: super::recovery::Promise>(
    mut head: Vec<T>,
    bases: &[Declared],
    get: fn(&Declared) -> &Vec<T>,
) -> Vec<T> {
    let old = counted(Vec::new(), bases, get, |item| [item.name(), ""]);
    let mut index = std::collections::BTreeMap::new();
    for (i, t) in head.iter().enumerate() {
        index.insert(t.name().to_owned(), i);
    }
    for earlier in old {
        if let Some(i) = index.remove(earlier.name()) {
            head[i].keep(&earlier);
        } else {
            head.push(earlier);
        }
    }
    head
}
