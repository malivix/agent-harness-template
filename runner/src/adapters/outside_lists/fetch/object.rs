//! Serde accepts an array for a struct by default. Require field names
//! so that stability and withdrawal can never trade places silently.
use super::Release;
use serde::de::{Deserialize, Deserializer, MapAccess, Visitor, value::MapAccessDeserializer};
use std::fmt;
use std::marker::PhantomData;

#[derive(serde::Serialize)]
#[serde(transparent)]
pub(in crate::adapters::outside_lists) struct Object<T>(pub(in crate::adapters::outside_lists) T);

struct Named<T>(PhantomData<T>);

impl<'de, T: Deserialize<'de>> Visitor<'de> for Named<T> {
    type Value = Object<T>;

    fn expecting(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str("an object with named fields")
    }

    fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Self::Value, A::Error> {
        T::deserialize(MapAccessDeserializer::new(map)).map(Object)
    }
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for Object<T> {
    fn deserialize<D: Deserializer<'de>>(input: D) -> Result<Self, D::Error> {
        input.deserialize_map(Named(PhantomData))
    }
}

pub(super) fn releases<'de, D: Deserializer<'de>>(input: D) -> Result<Vec<Release>, D::Error> {
    let records = Vec::<Object<Release>>::deserialize(input)?;
    Ok(records.into_iter().map(|Object(release)| release).collect())
}
