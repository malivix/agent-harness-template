//! Reconstruct the function from the verified source, never from reported edges.
use super::{Reason, Record, Report};
use crate::engine::facts::{
    ByteOrigin, Change, ChangeStatus, ChangedFile, FactGroup, FactSet, FileLook, SideSet,
    SourceFile, SourceLanguage, SourceSet,
};
use crate::engine::{ByteSource, Limits, ReadPlan, Work, read};
use crate::scaffold::lock;
use std::io::Read;
use std::path::Path;
use std::sync::Arc;

pub(super) fn verified(root: &Path, path: &str, hash: &str) -> Result<Vec<u8>, Reason> {
    if !lock::is_inside(path) || path.split('/').any(|p| p.is_empty() || p == ".") {
        return Err(Reason::UnknownForm);
    }
    let mut file = root.to_path_buf();
    for part in path.split('/') {
        file.push(part);
        if file.is_symlink() {
            return Err(Reason::Unreadable);
        }
    }
    if !file.is_file() {
        return Err(Reason::Unreadable);
    }
    let mut bytes = Vec::new();
    std::fs::File::open(file)
        .and_then(|f| {
            f.take(Limits::FILE_BYTES as u64 + 1)
                .read_to_end(&mut bytes)
        })
        .map_err(|_error| Reason::Unreadable)?;
    if bytes.len() > Limits::FILE_BYTES {
        return Err(Reason::TooLarge);
    }
    if crate::sha256::hex(&bytes) != hash {
        return Err(Reason::OtherTree);
    }
    Ok(bytes)
}

#[derive(Debug)]
struct Single(Vec<u8>);
impl ByteSource for Single {
    fn read(&self, _file: &SourceFile, into: &mut Vec<u8>) -> Result<(), Reason> {
        into.clear();
        into.extend_from_slice(&self.0);
        Ok(())
    }
}

fn sources(name: &str, size: u64) -> Result<SourceSet, Reason> {
    let path: Arc<Path> = Arc::from(Path::new(name));
    let language = SourceLanguage::of(&path).ok_or(Reason::UnknownForm)?;
    let file = SourceFile {
        path: Arc::clone(&path),
        language: Some(language),
        class: crate::engine::class_of_path(&path),
        new_class: None,
        hidden: false,
        side: SideSet::HEAD,
        origin: ByteOrigin::Disk,
        size,
        look: FileLook::Unknown,
    };
    let added = ChangedFile {
        path,
        old_path: None,
        status: ChangeStatus::Added,
        added: Vec::new(),
        removed: Vec::new(),
    };
    Ok(SourceSet {
        root: std::path::PathBuf::new(),
        files: vec![file],
        gaps: Vec::new(),
        modules: Vec::new(),
        change: Change {
            head: None,
            bases: Err(Reason::NoMergeBase),
            files: vec![added],
            commits: Vec::new(),
        },
    })
}

pub(super) fn observe(
    report: Report,
    bytes: Vec<u8>,
    walks: &[Vec<usize>],
    suite: &[u8],
) -> Result<Record, Reason> {
    let set = Arc::new(sources(&report.path, bytes.len() as u64)?);
    let limits = Limits {
        threads: 1,
        ..Limits::gate()
    };
    let needs = FactSet::of(&[FactGroup::Flow, FactGroup::DefUse]);
    let plan = ReadPlan {
        needs,
        units: &[],
        settings: Vec::new(),
    };
    let reading = read(&set, &Single(bytes), plan, &limits)?;
    let head = &reading.head;
    if !reading.gaps.files.is_empty()
        || !head.unkept().is_empty()
        || head.records().iter().any(|r| !r.gaps.is_empty())
    {
        return Err(Reason::PartUnread);
    }
    let events = walks.iter().map(Vec::len).sum::<usize>();
    // Each answer has its own limit. A hard rank or path count must not
    // erase a cheaper answer that uses the same validated walk.
    let allowance = (reading.counts.tokens + events as u64 + 1) * limits.steps_per_token;
    let work = Work::new(allowance, None, needs);
    let mut matches = head.kept(&work)?.iter().filter(|f| {
        head.function(f.row).is_some_and(|item| {
            item.lines.first == report.line && head.name(item.name) == report.function
        })
    });
    let function = matches.next().ok_or(Reason::UnknownForm)?;
    if matches.next().is_some() {
        return Err(Reason::UnclearLink);
    }
    let graph = head.flow(function.row, &work)?;
    for call in walks {
        work.draw(1 + call.len() as u64)?;
        super::super::basis::complete(graph.blocks.len(), &graph.edges, call)?;
    }
    let paths = graph
        .observed_segments(walks, &work.part(allowance))
        .map(|(total, visited)| super::Segments { total, visited });
    let basis = super::super::basis::of(
        graph.blocks.len(),
        &graph.edges,
        walks,
        &work.part(allowance),
    );
    let prime = super::super::prime::of(
        graph.blocks.len(),
        &graph.edges,
        walks,
        &work.part(allowance),
    );
    let linear = super::super::linear::coverage(function, graph, walks, &work.part(allowance));
    let data = super::super::data::coverage(function, graph, walks, &work.part(allowance));
    let loops = super::super::loops::coverage(function, graph, walks, &work.part(allowance));
    let decision = super::decision::read(&report, function, &graph.edges, walks, suite);
    let ledger = super::comparisons::ledger::read(&report, function, suite, walks);
    let comparisons = super::comparisons::read(&report, function, suite, walks);
    Ok(Record {
        decision,
        ledger,
        comparisons,
        loops,
        data,
        linear,
        prime,
        path: report.path,
        suite: report.suite,
        build: report.original.input.build,
        target: report.original.input.target,
        function: report.function,
        line: report.line,
        paths,
        basis,
    })
}
