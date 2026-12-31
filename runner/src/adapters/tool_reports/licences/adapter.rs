//! Supply only the requested package versions from a checkout's own export.
use super::export::{ROW, Records, parse};
use crate::adapters::{Adapter, Evidence, LeftOut, Request, Room, project_root};
use crate::engine::{answer::Reason, read_plain};
use crate::exit::HarnessError;
use std::path::Path;

pub(in crate::adapters) const ADAPTER: Licences = Licences;

#[derive(Debug)]
pub(in crate::adapters) struct Licences;

fn read(folder: &Path, day: &str, revision: &str) -> Result<Records, Reason> {
    if !folder.symlink_metadata().is_ok_and(|info| info.is_dir()) {
        return Err(Reason::NotRecorded);
    }
    let file = folder.join("licences.json");
    if !file.symlink_metadata().is_ok_and(|info| info.is_file()) {
        return Err(Reason::NotRecorded);
    }
    parse(&read_plain(&file)?, day, revision)
}

fn example(root: &Path) -> Result<Records, Reason> {
    read(&root.join("example"), "2025-01-01", "example")
}

fn load(request: &Request) -> Result<Records, Reason> {
    let root = project_root(request);
    if request.tree.is_empty() && root == Path::new(&request.folder) {
        return example(root);
    }
    if !crate::git::is_checkout_root(root).unwrap_or(false) {
        return Err(Reason::OtherTree);
    }
    let git = crate::git::own_dir(root).map_err(|_error| Reason::Unreadable)?;
    let revision = crate::git::commit_of(root, "HEAD")
        .map_err(|_error| Reason::Unreadable)?
        .ok_or(Reason::OtherTree)?;
    let stamp = crate::clock::utc_time(crate::clock::now());
    read(&git.join("harness"), &stamp[..10], &revision)
}

impl Adapter for Licences {
    fn name(&self) -> &'static str {
        "licences"
    }

    fn run(&self, request: &Request, _room: &Room) -> Result<Evidence, HarnessError> {
        let records = load(request);
        let version = records.as_ref().map_or("unavailable", |r| r.version);
        let mut answer = Evidence::begin(request, "cargo-deny", version);
        let mut done = Vec::new();
        for key in request.items.get(ROW).into_iter().flatten() {
            match records
                .as_ref()
                .map_err(|r| *r)
                .and_then(|items| items.items.get(key).ok_or(Reason::ItemLeftOut))
            {
                Ok(fact) => {
                    answer.facts.push(fact.clone());
                    done.push(key.clone());
                }
                Err(why) => answer.left_out.push(LeftOut::new(ROW, key, why)),
            }
        }
        answer.done.insert(ROW.into(), done);
        for probe in &request.probes {
            if probe.row == ROW
                && let Ok(items) = example(&Path::new(&request.folder).join(&probe.folder))
            {
                let facts = items
                    .items
                    .into_values()
                    .map(|mut fact| {
                        fact.item.clone_from(&probe.id);
                        fact
                    })
                    .collect();
                answer.probe_facts.insert(probe.id.clone(), facts);
            }
        }
        Ok(answer)
    }
}
