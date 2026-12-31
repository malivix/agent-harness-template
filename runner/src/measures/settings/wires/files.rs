//! Pair public declarations and literal SQL with their product peers.
use super::{Answers, Kind, LineRange, Names, Place, ROW, Reason, Side, SideSet, View, identifier};
use crate::engine::facts::PathClass;
use crate::formats::{FormatFile, FormatKind, Formats, SqlKind, SqlStatement, setting_types};
use std::path::Path;
use std::sync::Arc;

fn translation(path: &Path) -> bool {
    path.iter().any(|name| {
        matches!(
            name.to_str(),
            Some("locale" | "locales" | "translations" | "i18n" | "lang" | "messages")
        )
    })
}
fn source(path: &Path) -> Option<Kind> {
    let file = path.file_name()?.to_str()?;
    if file == ".env"
        || file.starts_with(".env.")
            && !matches!(
                file.rsplit('.').next(),
                Some("sample" | "example" | "template")
            )
    {
        return None;
    }
    if translation(path) {
        return Some(Kind::Translation);
    }
    let mut parts = file.split('.');
    if parts.any(|part| matches!(part, "sample" | "example" | "template")) {
        return Some(Kind::Setting);
    }
    None
}

impl Names {
    pub(super) fn incomplete_sql(&mut self, site: &Place) {
        for kind in [Kind::Table, Kind::Column] {
            for side in [Side::Read, Side::Write] {
                self.add(kind, side, None, site.clone());
            }
        }
    }
    fn statement(&mut self, s: &SqlStatement, at: Place) {
        let side = match s.kind {
            SqlKind::Select => Side::Read,
            SqlKind::Insert | SqlKind::Update | SqlKind::Create | SqlKind::Alter => Side::Write,
            SqlKind::Other | SqlKind::Delete | SqlKind::Drop => return,
        };
        for name in &s.tables {
            self.add(Kind::Table, side, Some(name), at.clone());
        }
        if s.columns.is_empty() {
            return;
        }
        // Reject an unusable qualifier once, before copying it into every column.
        if let [table] = s.tables.as_slice()
            && identifier(table)
            && table.len() + 1 < super::KEY_BYTES
        {
            let room = super::KEY_BYTES - table.len() - 1;
            for name in &s.columns {
                let key = (name.len() <= room).then(|| format!("{table}.{name}"));
                self.add(Kind::Column, side, key.as_deref(), at.clone());
            }
        } else {
            self.add(Kind::Column, side, None, at);
        }
    }
    pub(super) fn embedded(&mut self, view: &View<'_>, sql: &str, at: &Place) {
        let path = Arc::from(Path::new("inline.sql"));
        let mut parsed = Formats::default();
        parsed.read(
            &FormatFile {
                path: &path,
                text: sql,
            },
            view.work(),
        );
        if !parsed.gaps.is_empty() {
            self.incomplete_sql(at);
        }
        for statement in &parsed.statements {
            self.statement(statement, at.clone());
        }
    }
    fn vars(&mut self, nodes: &[crate::formats::YamlNode], path: &Arc<Path>) {
        for node in nodes {
            let parent = node.parent.and_then(|id| nodes.get(id as usize));
            let container = parent.and_then(|n| n.key.as_deref());
            let value = node.value.as_ref().map(crate::formats::SettingText::reveal);
            let key = if matches!(
                container,
                Some("env" | "environment" | "variables" | "stringData")
            ) {
                node.key
                    .as_deref()
                    .or_else(|| value.and_then(|s| s.split_once('=').map(|p| p.0)))
            } else if super::super::inputs::in_env(nodes, node) {
                value
            } else {
                None
            };
            if let Some(key) = key.filter(|s| identifier(s)) {
                self.add(
                    Kind::Setting,
                    Side::Write,
                    Some(key),
                    Place::lines(path, LineRange::one(node.line)),
                );
            }
        }
    }
    fn infrastructure(&mut self, parsed: &Formats) {
        for block in &parsed.blocks {
            if block.kind != "resource" {
                continue;
            }
            let Some(label) = block.labels.first() else {
                continue;
            };
            let kind = match label.as_str() {
                "aws_sns_topic" | "aws_sqs_queue" | "google_pubsub_topic" | "kafka_topic" => {
                    Kind::Topic
                }
                "aws_dynamodb_table" | "google_bigquery_table" => Kind::Table,
                _ => continue,
            };
            for entry in &block.entries {
                if matches!(entry.name.as_str(), "name" | "table_id") {
                    let key = entry.value.reveal();
                    let at = Place::lines(&block.path, LineRange::one(entry.line));
                    self.add(kind, Side::Write, identifier(key).then_some(key), at);
                }
            }
        }
    }
    fn flags(
        &mut self,
        view: &View<'_>,
        file: &crate::engine::facts::SourceFile,
        known: &super::Declared,
    ) -> Result<(), Reason> {
        let path = &file.path;
        let flags = known
            .options
            .iter()
            .filter(|o| super::super::stale::switch(o))
            .map(|o| o.name.as_str())
            .collect::<std::collections::BTreeSet<_>>();
        if flags.is_empty() {
            return Ok(());
        }
        let text = view.read_text(file)?;
        let parsed = super::super::inputs::parse(view, file, &text)?;
        for entry in parsed.settings.iter().flat_map(|f| &f.entries) {
            let key = entry.value.reveal();
            if !entry.name.starts_with("option.")
                || entry.name.rsplit('.').next() != Some("name")
                || !flags.contains(key)
            {
                continue;
            }
            self.add(
                Kind::Flag,
                Side::Write,
                Some(key),
                Place::lines(path, LineRange::one(entry.line)),
            );
        }
        Ok(())
    }
    pub(super) fn files(
        &mut self,
        view: &View<'_>,
        side: SideSet,
        declared: Option<&super::Declared>,
        out: &mut Answers<'_>,
    ) -> Result<(), Reason> {
        for (id, file) in view.sources().numbered() {
            view.work().draw(1)?;
            if !file.side.has(side)
                || !file.class.may_get_finding()
                || file.class == PathClass::Test
                || file.look.is_link()
            {
                continue;
            }
            let path = &file.path;
            let kind = FormatKind::of(path);
            match kind {
                Some(FormatKind::Setting)
                    if path.as_ref() == Path::new("harness/declared.toml") =>
                {
                    let Some(known) = declared else { continue };
                    self.flags(view, file, known)?;
                }
                Some(FormatKind::Setting | FormatKind::Yaml) if source(path).is_some() => {
                    let text = view.read_text(file)?;
                    let input = FormatFile { path, text: &text };
                    let namespace = source(path).ok_or(Reason::UnknownForm)?;
                    for (key, (line, _)) in setting_types(&input, view.work())? {
                        self.add(
                            namespace,
                            Side::Write,
                            Some(&key),
                            Place::lines(path, LineRange::one(line)),
                        );
                    }
                }
                Some(FormatKind::Sql | FormatKind::Hcl | FormatKind::Yaml) => {
                    let text = view.read_text(file)?;
                    let parsed = super::super::inputs::parse(view, file, &text)?;
                    for s in &parsed.statements {
                        self.statement(s, Place::lines(path, LineRange::one(s.lines.first)));
                    }
                    for tree in &parsed.yaml {
                        self.vars(&tree.nodes, path);
                    }
                    self.infrastructure(&parsed);
                }
                _ => continue,
            }
            out.inspected(ROW, side, id);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn columns(table: &str, fields: &[&str]) -> Names {
        let mut names = Names::default();
        let statement = SqlStatement {
            path: Arc::from(Path::new("schema.sql")),
            lines: LineRange::one(1),
            kind: SqlKind::Select,
            tables: vec![table.to_owned()],
            columns: fields.iter().map(|name| (*name).to_owned()).collect(),
            text: String::new(),
        };
        names.statement(&statement, Place::project());
        names
    }

    #[test]
    fn one_invalid_table_leaves_one_gap_for_all_its_columns() {
        let names = columns(&"a".repeat(257), &["first", "second", "third"]);
        assert_eq!(names.examined, 2);
        assert!(names.pairs.is_empty());
        assert!(names.gaps.contains_key(&(Kind::Table, Side::Read)));
        assert!(names.gaps.contains_key(&(Kind::Column, Side::Read)));
    }

    #[test]
    fn a_long_column_does_not_hide_a_name_that_fits_exactly() {
        let table = "a".repeat(254);
        let names = columns(&table, &["xy", "x"]);
        assert!(
            names
                .pairs
                .contains_key(&(Kind::Column, format!("{table}.x")))
        );
        assert!(names.gaps.contains_key(&(Kind::Column, Side::Read)));
    }
}
