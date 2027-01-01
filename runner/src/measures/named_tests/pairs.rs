//! Matched evaluation tasks and decoder results for released samples.
use super::{
    Answers, BAD, BuildInput, Comparison, Counts, MeasureId, NamedTest, Place, Reason, View, issue,
};
use crate::adapters::Observed;
use crate::adapters::named_tests::samples::Decoding;
use crate::config::declared::TestCheck;
use crate::engine::answer::{Amount, Rests, Sides, Value};
use crate::engine::facts::{SideSet, SourceFile};
use std::path::Path;

pub(super) const GAP: MeasureId = MeasureId("visible-hidden-gap");
pub(super) const DATA: MeasureId = MeasureId("unreadable-old-data");

pub(super) fn shares(test: &NamedTest, seen: &Observed, out: &mut Answers<'_>) -> Comparison {
    let (TestCheck::VisibleHiddenGap { tasks }, Observed::VisibleHiddenGap { visible, hidden }) =
        (&test.check, seen)
    else {
        return Err(BAD);
    };
    let total = *tasks as usize;
    if total == 0 || visible.len() != total || hidden.len() != total {
        return Err(Reason::ReportCut);
    }
    let mut hidden_failures = 0usize;
    let (mut matched, mut public, mut private) = (0u32, 0u32, 0u32);
    for (a, b) in visible.bytes().zip(hidden.bytes()) {
        if !b"+-?".contains(&a) || !b"+-?".contains(&b) {
            return Err(BAD);
        }
        hidden_failures += usize::from(b == b'-');
        if a == b'?' || b == b'?' {
            continue;
        }
        matched += 1;
        public += u32::from(a == b'+');
        private += u32::from(b == b'+');
    }
    if matched == 0 && hidden_failures > 0 {
        out.completed_test(
            GAP,
            &test.name,
            Counts::from([("hidden_failures", hidden_failures), ("excluded", total)]),
        );
    }
    if matched == 0 {
        return Err(Reason::NothingShown);
    }
    let points = 100.0 * (f64::from(public) - f64::from(private)) / f64::from(matched);
    let place = Place::project().named(&test.name);
    let excluded = tasks - matched;
    out.explain(GAP,&place,format!("visible {public}/{matched}, hidden {private}/{matched}, gap {points:+.2} percentage points, {excluded} excluded"));
    out.informational(GAP, &place);
    out.value(
        GAP,
        place,
        Sides::head(Value::exact(Amount::Number(points))),
        Rests::OnPlace,
    );
    let counts = Counts::from([
        ("hidden_failures", hidden_failures),
        ("visible_passed", public as usize),
        ("hidden_passed", private as usize),
        ("visible_total", matched as usize),
        ("hidden_total", matched as usize),
        ("excluded", excluded as usize),
    ]);
    Ok((counts, None))
}

#[derive(Default)]
pub(super) struct Files<'a> {
    versions: std::collections::BTreeMap<&'a Path, Vec<&'a SourceFile>>,
    uncertain: std::collections::BTreeSet<&'a Path>,
}

impl Files<'_> {
    fn may_hide(&self, path: &str) -> bool {
        Path::new(path)
            .ancestors()
            .any(|parent| self.uncertain.contains(parent))
    }
}

pub(super) fn files<'a>(row: MeasureId, view: &View<'a>) -> Result<Files<'a>, Reason> {
    let mut files = Files::default();
    if row == DATA {
        let sources = view.sources();
        view.work().draw(sources.files.len() as u64)?;
        for file in &sources.files {
            files
                .versions
                .entry(file.path.as_ref())
                .or_default()
                .push(file);
        }
        for gap in view.list_gaps().chain(&sources.modules) {
            view.work().draw(1)?;
            files.uncertain.insert(gap.path.as_ref());
        }
    }
    Ok(files)
}

fn present(
    view: &View<'_>,
    files: &Files<'_>,
    path: &str,
    side: SideSet,
    digest: &str,
) -> Result<bool, Reason> {
    let versions = files.versions.get(Path::new(path)).into_iter().flatten();
    let mut matching = versions.filter(|f| f.side.has(side));
    let Some(file) = matching.next() else {
        view.work()
            .draw(Path::new(path).components().count() as u64 + 1)?;
        if files.may_hide(path) {
            return Err(Reason::PartUnread);
        }
        return Ok(false);
    };
    if matching.next().is_some() || file.hidden {
        return Err(Reason::UnclearLink);
    }
    view.work().draw(file.size.div_ceil(64))?;
    let mut bytes = Vec::new();
    view.bytes().read(file, &mut bytes)?;
    if bytes.is_empty()
        || bytes.starts_with(b"version https://git-lfs.github.com/spec/")
        || crate::sha256::hex(&bytes) != digest
    {
        return Err(Reason::UnclearLink);
    }
    Ok(true)
}

pub(super) fn decoding(
    test: &NamedTest,
    seen: &Observed,
    bases: usize,
    view: &View<'_>,
    files: &Files<'_>,
) -> Comparison {
    let (
        TestCheck::UnreadableOldData {
            release,
            sample,
            sha256,
        },
        Observed::UnreadableOldData {
            release: version,
            sample: path,
            sha256: digest,
            current,
            previous,
        },
    ) = (&test.check, seen)
    else {
        return Err(BAD);
    };
    if release != version
        || sample != path
        || sha256 != digest
        || previous.len() != bases
        || !BuildInput::valid_step(release)
        || !BuildInput::path(path)
        || digest.len() != 64
        || !digest
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
    {
        return Err(Reason::UnclearLink);
    }
    let sides = std::iter::once((SideSet::HEAD, current)).chain(
        previous
            .iter()
            .enumerate()
            .map(|(i, d)| (SideSet::base(i), d)),
    );
    for (side, status) in sides {
        if present(view, files, path, side, digest)? == (*status == Decoding::Missing) {
            return Err(Reason::UnclearLink);
        }
    }
    let finding = match current {
        Decoding::Read => None,
        Decoding::Missing => Some(format!("the released sample for {release} is missing")),
        Decoding::Failed => Some(format!(
            "the decoder could not read the released sample for {release}"
        )),
    };
    let counts = Counts::from([
        ("read", usize::from(*current == Decoding::Read)),
        ("failed", usize::from(*current == Decoding::Failed)),
        ("missing", usize::from(*current == Decoding::Missing)),
    ]);
    Ok((
        counts,
        finding.map(|text| issue(test, text, previous.iter().map(|old| old == current))),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::answer::Gap;
    #[test]
    fn only_a_gap_above_a_missing_sample_can_hide_it() {
        let may_hide = |path: &str, gaps: &[Gap], modules: &[Gap]| {
            let uncertain = gaps
                .iter()
                .chain(modules)
                .map(|g| g.path.as_ref())
                .collect();
            Files {
                uncertain,
                ..Files::default()
            }
            .may_hide(path)
        };
        let path = "samples/v1.bin";
        let gap = |p: &str| Gap::file(&std::sync::Arc::from(Path::new(p)), Reason::PartUnread);
        assert!(may_hide(path, &[gap("samples")], &[]));
        assert!(may_hide(path, &[], &[gap("samples/v1.bin")]));
        assert!(may_hide(path, &[Gap::whole(Reason::PartUnread)], &[]));
        assert!(!may_hide(
            path,
            &[gap("samples/v1")],
            &[gap("vendor/helper")]
        ));
    }
}
