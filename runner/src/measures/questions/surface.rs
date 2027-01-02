//! Compare the names made public on each side with the words of the task.
use super::{Answers, Finding, NAME, Place, Prompts, Reason, SURFACE, View};
use crate::engine::Project;
use crate::engine::answer::{BaseMatch, LineRange};
use crate::engine::facts::{PathClass, SideSet, SourceLanguage, TypeForm, Visibility};
use crate::formats::{Formats, SqlKind};
use crate::measures::{changed, settings, word_list::words_of};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;

type Key = (&'static str, Option<Arc<Path>>, String);

#[derive(Default)]
struct Surface {
    names: BTreeMap<Key, Place>,
    gaps: Vec<Place>,
}

impl Surface {
    fn add(&mut self, kind: &'static str, name: &str, path: &Arc<Path>, line: u32) {
        let place = Place::lines(path, LineRange::one(line));
        if name.is_empty() || name.chars().any(char::is_control) {
            self.gaps.push(place);
            return;
        }
        let module = (kind == "dependency").then(|| Arc::clone(path));
        self.names
            .entry((kind, module, name.to_owned()))
            .or_insert(place);
    }

    fn code(&mut self, view: &View<'_>, project: &Project) -> Result<(), Reason> {
        for record in project.records() {
            view.work()
                .draw(1 + (record.types.len() + record.items.len() + record.notes.len()) as u64)?;
            let file = view.sources().file(record.file).ok_or(Reason::PartUnread)?;
            if file.class != PathClass::Product {
                continue;
            }
            if file.hidden || !record.gaps.is_empty() {
                self.gaps.push(Place::lines(&file.path, LineRange::one(1)));
                continue;
            }
            let extensions: HashMap<_, _> = record
                .types
                .iter()
                .filter(|t| t.form == TypeForm::Extension)
                .map(|t| (t.item, !t.bases.is_empty()))
                .collect();
            for (row, item) in (0u32..).zip(&record.items) {
                if item.is_local
                    || item.visibility != Visibility::Public
                    || extensions.contains_key(&row)
                    // A Rust trait supplies the public name. Implementing
                    // its method adds no new declaration of that name.
                    || (record.language == SourceLanguage::Rust
                        && item.owner.is_some_and(|parent| extensions.get(&parent.row())==Some(&true)))
                {
                    continue;
                }
                let owner = item.owner.and_then(|id| record.items.get(id.index()));
                if owner.is_some_and(|parent| parent.visibility != Visibility::Public) {
                    continue;
                }
                let name = project.name(item.name);
                let full = owner.map_or_else(
                    || name.to_owned(),
                    |parent| format!("{}.{name}", project.name(parent.name)),
                );
                let path = if record.language == SourceLanguage::Go {
                    Arc::from(file.path.parent().unwrap_or(&file.path))
                } else {
                    Arc::clone(&file.path)
                };
                let at = Place::lines(&file.path, LineRange::one(item.lines.first)).named(&full);
                self.names
                    .entry(("public name", Some(path), full))
                    .or_insert(at);
            }
            let mut source = None;
            for n in record.notes_of(NAME) {
                let name = n.name.map_or("", |id| project.name(id));
                let Some(kind) = settings::surface_kind(n, name) else {
                    continue;
                };
                if kind != "query" {
                    self.add(kind, name, &file.path, n.line);
                    continue;
                }
                let location = || Place::lines(&file.path, LineRange::one(n.line));
                if n.value == 0 {
                    self.gaps.push(location());
                    continue;
                }
                let parsed = settings::inline_sql(view, file, &mut source, n)?;
                if !parsed.gaps.is_empty() {
                    self.gaps.push(location());
                }
                for statement in &parsed.statements {
                    self.creation(statement, &file.path, n.line);
                }
            }
        }
        Ok(())
    }

    fn creation(&mut self, s: &crate::formats::SqlStatement, path: &Arc<Path>, line: u32) {
        if s.kind != SqlKind::Create {
            return;
        }
        let kind = s.text.split_whitespace().find(|word| {
            ["table", "view", "index"]
                .iter()
                .any(|k| word.eq_ignore_ascii_case(k))
        });
        if kind.is_some_and(|k| k.eq_ignore_ascii_case("table"))
            && let Some(table) = s.tables.first()
        {
            self.add("table", table, path, line);
        }
    }

    fn formats(&mut self, view: &View<'_>, side: SideSet, data: &Formats) -> Result<(), Reason> {
        view.work().draw(view.sources().files.len() as u64)?;
        let files = view.indexed_files(side);
        let include = |path: &Path| {
            files
                .get(path)
                .is_some_and(|(_, f)| !f.hidden && f.class != PathClass::Test)
        };
        for m in &data.manifests {
            view.work().draw(1 + m.dependencies.len() as u64)?;
            if include(&m.path) {
                for dep in &m.dependencies {
                    self.add("dependency", &dep.name, &m.path, dep.line);
                }
            }
        }
        for f in &data.settings {
            view.work().draw(1 + f.entries.len() as u64)?;
            let file = f
                .path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or_default();
            if include(&f.path)
                && (file.starts_with("config.")
                    || file.starts_with("settings.")
                    || file
                        .split('.')
                        .any(|p| matches!(p, "example" | "sample" | "template")))
            {
                for e in &f.entries {
                    self.add("setting", &e.name, &f.path, e.line);
                }
            }
        }
        for c in &data.contracts {
            view.work().draw(1 + c.operations.len() as u64)?;
            if include(&c.path) {
                for op in &c.operations {
                    self.add("route", &op.name, &c.path, op.line);
                }
            }
        }
        for s in &data.statements {
            view.work().draw(1 + s.tables.len() as u64)?;
            if include(&s.path) {
                self.creation(s, &s.path, s.lines.first);
            }
        }
        Ok(())
    }
}

pub(super) fn answer(
    view: &View<'_>,
    out: &mut Answers<'_>,
    prompts: &mut Prompts,
) -> Result<(), Reason> {
    let task = &view.task()?.text;
    view.work().draw(task.len() as u64)?;
    let words: HashSet<_> = words_of(task).collect();
    if words.is_empty() {
        return Err(Reason::NoTaskText);
    }
    let ([base], [formats]) = (view.bases()?, view.base_formats()?) else {
        return Err(Reason::NoMergeBase);
    };
    view.change()?;
    let mut before = Surface::default();
    let mut after = Surface::default();
    before.code(view, base)?;
    before.formats(view, SideSet::base(0), formats)?;
    after.code(view, view.head())?;
    after.formats(view, SideSet::HEAD, view.formats()?)?;
    for gap in before.gaps.iter().chain(&after.gaps) {
        out.unknown(SURFACE, gap.gap(Reason::PartUnread));
    }
    let old: HashMap<_, _> = changed::moves(view.sources())
        .map(|(from, to)| (to.as_ref(), Arc::<Path>::from(from)))
        .collect();
    out.looked(SURFACE, after.names.len() as u64);
    for ((kind, module, name), mut place) in after.names {
        view.work().draw(1 + name.len() as u64)?;
        let prior = module
            .as_ref()
            .and_then(|p| old.get(p.as_ref()))
            .cloned()
            .or(module);
        if before.names.contains_key(&(kind, prior, name.clone()))
            || words_of(&name).all(|word| words.contains(&word))
        {
            continue;
        }
        // Show the location without copying a route, setting or command into the report.
        if place.name.is_none() {
            place = place.named(&format!(
                "{kind} {}",
                &crate::sha256::hex(name.as_bytes())[..12]
            ));
        }
        let text =
            format!("The task does not name this new {kind} in full. Does the task require it?");
        let mut hit = Finding::new(place, text);
        hit.at_base.push(BaseMatch::NotThere);
        prompts.add(SURFACE, hit, None);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use crate::engine::answer::Outcome;
    use crate::measures::{Catalog, UNITS};
    use crate::parsers::facts::{Beside, Case};

    fn check(text: &str, task: Option<&str>) -> Outcome {
        compare("", text, task)
    }

    fn compare(old: &str, text: &str, task: Option<&str>) -> Outcome {
        compare_file("app.py", old, text, task)
    }

    fn compare_file(path: &str, old: &str, text: &str, task: Option<&str>) -> Outcome {
        let case = Case {
            files: [(path.to_owned(), text.to_owned())].into_iter().collect(),
            base: Some([(path.to_owned(), old.to_owned())].into_iter().collect()),
            task: task.map(str::to_owned),
            ..Case::default()
        };
        let catalog = Catalog::load().unwrap();
        let row = catalog.find("unasked-surface").unwrap();
        let entry = UNITS
            .iter()
            .find(|entry| entry.unit.name() == row.unit)
            .unwrap();
        case.judge(row, entry.unit, Beside::NOTHING)
            .unwrap()
            .outcome
    }

    #[test]
    fn implementing_a_trait_adds_no_public_method_of_its_own() {
        let old = "pub struct Paint;\npub trait Brush { fn draw(&self); }\n";
        let now = format!(
            "{old}impl Brush for Paint {{ fn draw(&self) {{}} }}\nimpl Paint {{ pub fn rinse(&self) {{}} }}\n"
        );
        let got = compare_file("lib.rs", old, &now, Some("tune colors"));
        let Outcome::Found { rows, .. } = got else {
            panic!("{got:?}")
        };
        assert_eq!(rows.len(), 1, "{rows:?}");
        assert_eq!(rows[0].0.place.name.as_deref(), Some("Paint.rinse"));
    }

    #[test]
    fn system_directories_are_not_new_project_settings() {
        for key in ["USERPROFILE", "RUNNER_TEMP"] {
            let code = format!("fn path() {{ std::env::var_os(\"{key}\"); }}\n");
            let got = compare_file("lib.rs", "", &code, Some("fix display"));
            assert!(!matches!(got, Outcome::Found { .. }), "{got:?}");
            let custom = code.replace(key, "PROJECT_TEMP");
            assert!(matches!(
                compare_file("lib.rs", "", &custom, Some("fix display")),
                Outcome::Found { .. }
            ));
        }
    }

    #[test]
    fn missing_words_differ_from_a_missing_task_or_a_dynamic_query() {
        for task in [None, Some("  ")] {
            let got = check("def read(): return 42\n", task);
            assert!(matches!(got, Outcome::Unknown { .. }), "{got:?}");
        }
        let got = check("def _run(sql): db.execute(sql)\n", Some("date"));
        assert!(matches!(got, Outcome::Unknown { .. }), "{got:?}");
    }

    #[test]
    fn the_question_omits_a_literal_route_and_the_task_text() {
        let got = check(
            "router.get('/draft-invoices', handler)\n",
            Some("fix display"),
        );
        let Outcome::Found { rows, .. } = got else {
            panic!("{got:?}")
        };
        assert_eq!(rows.len(), 1);
        let hit = &rows[0].0;
        assert!(hit.text.contains("route"));
        let report = format!("{hit:?}");
        assert!(!report.contains("draft-invoices") && !report.contains("display"));
    }

    #[test]
    fn new_methods_and_embedded_table_declarations_are_distinct() {
        let get = "router.get('/bills', read)\n";
        let create = "def _init(): db.execute('CREATE TABLE hidden (id INT)')\n";
        let task = Some("fix date");
        for (old, now) in [
            (get, format!("{get}router.post('/bills', write)\n")),
            ("", create.to_owned()),
        ] {
            let got = compare(old, &now, task);
            assert!(
                matches!(&got,Outcome::Found{rows,..} if rows.len()==1),
                "{got:?}"
            );
        }
        for (old, now) in [
            (get, get.replace("read", "load")),
            (create, create.replace("INT", "TEXT")),
            (
                "",
                "def _load(): db.query('SELECT id FROM hidden')\n".to_owned(),
            ),
            (
                "",
                "def _index(): db.execute('CREATE INDEX by_id ON hidden (id)')\n".to_owned(),
            ),
        ] {
            let got = compare(old, &now, task);
            assert!(
                matches!(got, Outcome::Clear { .. } | Outcome::NotHere),
                "{got:?}"
            );
        }
    }
}
