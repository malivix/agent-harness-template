//! Flatten public examples to field paths, types and key lines. No values escape.
use super::{Node, Value, fuel_for_names, lines};
use crate::engine::answer::Reason;
use crate::engine::{Fuel, Work};
use crate::formats::{FormatFile, yaml};
use std::collections::{BTreeMap, HashSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SettingType {
    Text,
    Number,
    Boolean,
    Null,
    Date,
    Map,
    List,
}
impl SettingType {
    pub(crate) fn word(self) -> &'static str {
        match self {
            Text => "text",
            Number => "number",
            Boolean => "boolean",
            Null => "null",
            Date => "date",
            Map => "table",
            List => "list",
        }
    }
}
type Keys = BTreeMap<String, (u32, SettingType)>;
use SettingType::{Boolean, Date, List, Map, Null, Number, Text};

fn plain(text: &str) -> SettingType {
    match text {
        "" | "null" | "Null" | "NULL" | "~" => Null,
        "true" | "false" | "True" | "False" | "TRUE" | "FALSE" => Boolean,
        _ if text.parse::<f64>().is_ok() => Number,
        _ => Text,
    }
}

struct Fields {
    entries: Keys,
    fuel: Fuel,
}
impl Fields {
    fn add(&mut self, path: String, line: u32, kind: SettingType) -> Result<(), Reason> {
        if path.is_empty()
            || path.len() > 1024
            || path.chars().any(char::is_control)
            || self.entries.insert(path, (line, kind)).is_some()
        {
            return Err(Reason::UnknownForm);
        }
        Ok(())
    }
    fn path(&mut self, prefix: &str, key: &str) -> Result<String, Reason> {
        if key.is_empty() {
            return Err(Reason::UnknownForm);
        }
        self.fuel.draw((prefix.len() + key.len() + 1) as u64)?;
        if prefix.is_empty() {
            Ok(key.to_owned())
        } else {
            Ok(format!("{prefix}.{key}"))
        }
    }
    fn walk(&mut self, node: &Node<'_>, path: String) -> Result<(), Reason> {
        let kind = match &node.value {
            Value::Table(items) if items.is_empty() && !path.is_empty() => Map,
            Value::List(items) if items.is_empty() => List,
            Value::Table(items) => {
                let mut names = HashSet::new();
                for (key, value) in items {
                    if !names.insert(key) {
                        return Err(Reason::UnknownForm);
                    }
                    let child = self.path(&path, key)?;
                    self.walk(value, child)?;
                }
                return Ok(());
            }
            Value::List(items) => {
                for (i, value) in items.iter().enumerate() {
                    let child = self.path(&path, &i.to_string())?;
                    self.walk(value, child)?;
                }
                return Ok(());
            }
            Value::Text(_) => Text,
            Value::Plain(value) => match plain(value) {
                Text => Date,
                kind @ (Number | Boolean | Null | Date | Map | List) => kind,
            },
        };
        self.add(path, node.line, kind)
    }
    fn yaml(&mut self, file: &FormatFile<'_>, work: &Work) -> Result<(), Reason> {
        use yaml::Form;
        let (tree, forms) = yaml::with_forms(file, work)?;
        let mut paths = Vec::<String>::new();
        let mut counts = vec![0usize; tree.nodes.len()];
        let mut seen = HashSet::new();
        for (i, node) in tree.nodes.iter().enumerate() {
            if node.tag.is_some() {
                return Err(Reason::UnknownForm);
            }
            let Some(parent) = node.parent.map(|n| n as usize) else {
                if i != 0 || forms[i] != Form::Map {
                    return Err(Reason::UnknownForm);
                }
                paths.push(String::new());
                continue;
            };
            let key = match node.key.as_deref() {
                Some("<<") => return Err(Reason::UnknownForm),
                Some(key) => key.to_owned(),
                None => counts[parent].to_string(),
            };
            counts[parent] += 1;
            let path = self.path(&paths[parent], &key)?;
            if !seen.insert(path.clone()) {
                return Err(Reason::UnknownForm);
            }
            paths.push(path);
        }
        for (i, node) in tree.nodes.iter().enumerate().skip(1) {
            if counts[i] != 0 {
                continue;
            }
            let kind = match forms[i] {
                Form::List => List,
                Form::Map => Map,
                Form::Text => Text,
                Form::Plain => plain(node.value.as_ref().ok_or(Reason::UnknownForm)?.reveal()),
            };
            self.add(std::mem::take(&mut paths[i]), node.line, kind)?;
        }
        Ok(())
    }
}

pub(crate) fn setting_types(file: &FormatFile<'_>, work: &Work) -> Result<Keys, Reason> {
    let mut fields = Fields {
        entries: Keys::new(),
        fuel: fuel_for_names(file.text),
    };
    let ext = file
        .path
        .extension()
        .and_then(|e| e.to_str())
        .ok_or(Reason::UnknownForm)?;
    match ext {
        "toml" | "json" => {
            let node = if ext == "toml" {
                super::toml(file.text)?
            } else {
                super::json(file.text)?
            };
            if !matches!(node.value, Value::Table(_)) {
                return Err(Reason::UnknownForm);
            }
            fields.walk(&node, String::new())?;
        }
        "yaml" | "yml" => fields.yaml(file, work)?,
        _ => {
            let list = match ext {
                "properties" => lines::properties(file.text)?,
                "ini" | "cfg" => lines::ini(file.text, fuel_for_names(file.text))?,
                "env" | "example" | "template" | "sample" => lines::env(file.text)?,
                _ => return Err(Reason::UnknownForm),
            };
            for entry in list {
                fields.add(entry.name, entry.line, Text)?;
            }
        }
    }
    work.draw(fields.fuel.spent() + fields.entries.len() as u64)?;
    Ok(fields.entries)
}
