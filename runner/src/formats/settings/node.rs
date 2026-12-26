//! The `Node` type.

use std::borrow::Cow;

/// A value of TOML or JSON with its line, so one reader serves both.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::formats) struct Node<'a> {
    pub(in crate::formats) value: Value<'a>,
    /// The line of its key, or of itself when it has none.
    pub(in crate::formats) line: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::formats) enum Value<'a> {
    Text(Cow<'a, str>),
    /// A number, a date, `true`, `false` or `null`, as written.
    Plain(Cow<'a, str>),
    List(Vec<Node<'a>>),
    /// In the order of the file.
    Table(Vec<(Cow<'a, str>, Node<'a>)>),
}

impl<'a> Node<'a> {
    /// The value at `path`, each part a key. Of two equal keys the last counts, as in JSON.
    pub(in crate::formats) fn at(&self, path: &[&str]) -> Option<&Self> {
        path.iter().try_fold(self, |node, key| {
            let mut fields = node.fields().iter().rev();
            fields.find(|(name, _)| name == key).map(|(_, value)| value)
        })
    }

    pub(in crate::formats) fn text(&self) -> Option<&str> {
        match &self.value {
            Value::Text(text) => Some(text),
            Value::Plain(_) | Value::List(_) | Value::Table(_) => None,
        }
    }

    /// The text at `path`.
    pub(in crate::formats) fn text_at(&self, path: &[&str]) -> Option<&str> {
        self.at(path)?.text()
    }

    /// `true` or `false` at `path`.
    pub(in crate::formats) fn flag_at(&self, path: &[&str]) -> Option<bool> {
        match &self.at(path)?.value {
            Value::Plain(text) if text == "true" => Some(true),
            Value::Plain(text) if text == "false" => Some(false),
            Value::Text(_) | Value::Plain(_) | Value::List(_) | Value::Table(_) => None,
        }
    }

    /// The fields of a table. Nothing for another value.
    pub(in crate::formats) fn fields(&self) -> &[(Cow<'a, str>, Self)] {
        match &self.value {
            Value::Table(fields) => fields,
            Value::Text(_) | Value::Plain(_) | Value::List(_) => &[],
        }
    }

    /// The fields of the table at `path`.
    pub(in crate::formats) fn fields_at(&self, path: &[&str]) -> &[(Cow<'a, str>, Self)] {
        self.at(path).map_or(&[], Self::fields)
    }

    /// The items of the list at `path`.
    pub(in crate::formats) fn items_at(&self, path: &[&str]) -> &[Self] {
        match self.at(path).map(|node| &node.value) {
            Some(Value::List(items)) => items,
            _ => &[],
        }
    }
}
