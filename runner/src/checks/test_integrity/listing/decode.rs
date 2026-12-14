//! Read only the fields used for discovery. A repeated key can hide a removal.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::marker::PhantomData;
use std::rc::Rc;

use serde::de::{
    Deserialize, Deserializer, Error, MapAccess, Visitor, value::MapAccessDeserializer,
};

use super::Listed;
use crate::exit::HarnessError;

#[derive(serde::Deserialize)]
struct Report {
    #[serde(rename = "rust-suites")]
    suites: Option<Named<Suite>>,
    #[serde(rename = "test-count", default, deserialize_with = "present")]
    total: Option<usize>,
}

#[derive(serde::Deserialize)]
struct Suite {
    #[serde(rename = "package-name", default, deserialize_with = "present")]
    package: Option<String>,
    testcases: Named<Case>,
}

#[derive(serde::Deserialize)]
struct Case {
    #[serde(rename = "filter-match")]
    filter: Option<Object<Filter>>,
}

#[derive(serde::Deserialize)]
struct Filter {
    status: String,
}

// Allow an omitted field in a minimal list. Reject an explicit null.
fn present<'de, T: Deserialize<'de>, D: Deserializer<'de>>(
    input: D,
) -> Result<Option<T>, D::Error> {
    T::deserialize(input).map(Some)
}

// Derived structs also accept positional arrays. Require JSON objects at each level.
struct Object<T>(T);

impl<'de, T: Deserialize<'de>> Deserialize<'de> for Object<T> {
    fn deserialize<D: Deserializer<'de>>(input: D) -> Result<Self, D::Error> {
        struct Fields<T>(PhantomData<T>);

        impl<'de, T: Deserialize<'de>> Visitor<'de> for Fields<T> {
            type Value = Object<T>;

            fn expecting(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
                out.write_str("a nextest object")
            }

            fn visit_map<M: MapAccess<'de>>(self, map: M) -> Result<Self::Value, M::Error> {
                T::deserialize(MapAccessDeserializer::new(map)).map(Object)
            }
        }

        input.deserialize_map(Fields(PhantomData))
    }
}

struct Named<T>(BTreeMap<String, T>);

impl<'de, T: Deserialize<'de>> Deserialize<'de> for Named<T> {
    fn deserialize<D: Deserializer<'de>>(input: D) -> Result<Self, D::Error> {
        input.deserialize_map(Self(BTreeMap::new()))
    }
}

impl<'de, T: Deserialize<'de>> Visitor<'de> for Named<T> {
    type Value = Self;

    fn expecting(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str("a nextest object with unique names")
    }

    fn visit_map<M: MapAccess<'de>>(mut self, mut map: M) -> Result<Self, M::Error> {
        while let Some((name, Object(value))) = map.next_entry::<String, Object<T>>()? {
            if self.0.insert(name, value).is_some() {
                return Err(M::Error::custom("duplicate suite or test name"));
            }
        }
        Ok(self)
    }
}

pub(super) fn invalid(problem: &str) -> HarnessError {
    HarnessError::Environment {
        what: format!(
            "test-inventory: cargo nextest list {problem}\nhelp: check the list at this revision"
        ),
        install: "run cargo nextest list --locked --workspace --message-format json".to_owned(),
    }
}

pub(in crate::checks::test_integrity) fn running(
    text: &str,
) -> Result<BTreeSet<Listed>, HarnessError> {
    // A type error can include the supplied field value. Only report its location.
    let Object(report) = serde_json::from_str::<Object<Report>>(text).map_err(|error| {
        invalid(&format!(
            "printed an invalid list at line {} column {}",
            error.line(),
            error.column()
        ))
    })?;
    let Named(suites) = report
        .suites
        .ok_or_else(|| invalid("has no `rust-suites` object"))?;
    // Nextest counts all cases, including ignored tests and filter mismatches.
    if let Some(total) = report.total {
        let count = suites
            .values()
            .map(|suite| suite.testcases.0.len())
            .sum::<usize>();
        if total != count {
            return Err(invalid(
                "has a `test-count` that disagrees with the test cases",
            ));
        }
    }
    let mut found = BTreeSet::new();
    for (binary, suite) in suites {
        let binary = Rc::<str>::from(binary);
        let package = suite
            .package
            .map_or_else(|| Rc::clone(&binary), Rc::<str>::from);
        for (name, case) in suite.testcases.0 {
            let Object(filter) = case
                .filter
                .ok_or_else(|| invalid("has no `filter-match` object"))?;
            match filter.status.as_str() {
                "matches" => {
                    found.insert(Listed {
                        binary: Rc::clone(&binary),
                        name,
                        package: Rc::clone(&package),
                    });
                }
                "mismatch" => {}
                _ => return Err(invalid("has an unknown `filter-match` status")),
            }
        }
    }
    Ok(found)
}
