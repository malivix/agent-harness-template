//! Date an exact surviving branch line only when its addition is unambiguous.
use super::{BTreeMap, HashMap, NameId, Reason, Site, View};
use std::path::Path;

#[derive(Default)]
pub(in crate::measures::settings) struct Added {
    when: Option<u64>,
    multiple: bool,
}
impl Added {
    pub(in crate::measures::settings) fn add(&mut self, when: u64) {
        if self.when.replace(when).is_some() {
            self.multiple = true;
        }
    }
    pub(in crate::measures::settings) fn age(&self, now: u64) -> Option<u64> {
        if self.multiple {
            return None;
        }
        Some(now.checked_sub(self.when?)? / 86_400)
    }
}

#[derive(Default)]
struct Line {
    at: Vec<NameId>,
    copies: u32,
    added: Added,
}
type Lines<'a> = HashMap<&'a Path, HashMap<String, Line>>;

fn wanted<'a>(view: &View<'a>, sites: &BTreeMap<NameId, Site>) -> Result<Lines<'a>, Reason> {
    let mut files = BTreeMap::<_, HashMap<u32, Vec<NameId>>>::new();
    for (&id, site) in sites {
        files
            .entry(site.file)
            .or_default()
            .entry(site.line)
            .or_default()
            .push(id);
    }
    let mut wanted = Lines::new();
    for (file, mut numbers) in files {
        let file = view.sources().file(file).ok_or(Reason::PartUnread)?;
        let text = view.read_text(file)?;
        let mut lines = HashMap::<String, Line>::new();
        for (i, text_line) in (1u32..).zip(text.lines()) {
            if let Some(at) = numbers.remove(&i) {
                lines.entry(text_line.to_owned()).or_default().at.extend(at);
            }
        }
        for text_line in text.lines() {
            if let Some(line) = lines.get_mut(text_line) {
                line.copies += 1;
            }
        }
        lines.retain(|_, line| line.copies == 1);
        wanted.insert(&file.path, lines);
    }
    Ok(wanted)
}

pub(super) fn ages(
    view: &View<'_>,
    sites: &BTreeMap<NameId, Site>,
    now: u64,
) -> Result<HashMap<NameId, u64>, Reason> {
    let history = view.year()?;
    history.is_whole()?;
    if !history.has_lines() {
        return Err(Reason::PartialClone);
    }
    let mut ages = HashMap::new();
    if sites.is_empty() || history.commits.is_empty() {
        return Ok(ages);
    }
    let mut lines = wanted(view, sites)?;
    let paths = lines.keys().copied().collect();
    view.branch_lines(&paths, &mut |index, patch| {
        let commit = history.commits.get(index).ok_or(Reason::PartUnread)?;
        for (path, old, new) in patch {
            view.work().draw(1 + (old.len() + new.len()) as u64)?;
            let Some(selected) = lines.get_mut(path.as_path()) else {
                continue;
            };
            for removed in old.lines() {
                if let Some(line) = selected.get_mut(removed) {
                    line.added.multiple = true;
                }
            }
            for added in new.lines() {
                if let Some(line) = selected.get_mut(added) {
                    line.added
                        .add(u64::try_from(commit.time).unwrap_or(u64::MAX));
                }
            }
        }
        Ok(())
    })?;
    for line in lines.into_values().flat_map(HashMap::into_values) {
        if let Some(days) = line.added.age(now) {
            for id in line.at {
                ages.insert(id, days);
            }
        }
    }
    Ok(ages)
}
