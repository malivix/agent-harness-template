//! The `StoredRows` type.

use std::ops::Range;

use super::{Context, Key, Kind, StoredTable};

/// The rows of all tables of one kind and context, sorted by key.
#[derive(Clone, Debug)]
pub struct StoredRows {
    kind: Kind,
    context: Context,
    generation: Option<String>,
    tables: Vec<Vec<u8>>,
    rows: Vec<Row>,
    clashes: u64,
}

#[derive(Clone, Debug)]
struct Row {
    key: Key,
    table: usize,
    place: Range<usize>,
}

impl StoredRows {
    /// The union of `tables`. Equal rows count once. A key with two values is left out and
    /// counted.
    #[must_use]
    pub fn new(kind: Kind, context: Context, generation: String, tables: Vec<StoredTable>) -> Self {
        let mut rows = Vec::new();
        let mut bytes = Vec::with_capacity(tables.len());
        for (number, table) in tables.into_iter().enumerate() {
            let all = &table.bytes;
            let sound = table
                .rows
                .into_iter()
                .filter(|(_, at)| all.get(at.clone()).is_some());
            rows.extend(sound.map(|(key, place)| Row {
                key,
                table: number,
                place,
            }));
            bytes.push(table.bytes);
        }
        rows.sort_by_key(|row| row.key);
        let mut clashes = 0;
        let mut kept: Vec<Row> = Vec::with_capacity(rows.len());
        for group in rows.chunk_by(|left, right| left.key == right.key) {
            let value = |row: &Row| &bytes[row.table][row.place.clone()];
            if group.iter().all(|row| value(row) == value(&group[0])) {
                kept.push(group[0].clone());
            } else {
                clashes += 1;
            }
        }
        Self {
            kind,
            context,
            generation: Some(generation),
            tables: bytes,
            rows: kept,
            clashes,
        }
    }

    /// No rows and no generation, because there is no store.
    #[must_use]
    pub fn none(kind: Kind, context: Context) -> Self {
        Self {
            kind,
            context,
            generation: None,
            tables: Vec::new(),
            rows: Vec::new(),
            clashes: 0,
        }
    }

    /// The kind that was asked for.
    #[must_use]
    pub fn kind(&self) -> Kind {
        self.kind
    }

    /// The context that was asked for.
    #[must_use]
    pub fn context(&self) -> &Context {
        &self.context
    }

    /// The generation that was read. New rows go there, even when a newer one exists by then, so
    /// a false row cannot come back.
    #[must_use]
    pub fn generation(&self) -> Option<&str> {
        self.generation.as_deref()
    }

    /// The value of `key`.
    #[must_use]
    pub fn get(&self, key: &Key) -> Option<&[u8]> {
        let found = self.rows.binary_search_by(|row| row.key.cmp(key)).ok()?;
        Some(self.value(&self.rows[found]))
    }

    /// All rows, by rising key.
    pub fn iter(&self) -> impl Iterator<Item = (&Key, &[u8])> + '_ {
        self.rows.iter().map(|row| (&row.key, self.value(row)))
    }

    /// How many rows there are.
    #[must_use]
    pub fn len(&self) -> usize {
        self.rows.len()
    }

    /// True without a row.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// How many keys had two values.
    #[must_use]
    pub fn clashes(&self) -> u64 {
        self.clashes
    }

    fn value(&self, row: &Row) -> &[u8] {
        &self.tables[row.table][row.place.clone()]
    }
}
