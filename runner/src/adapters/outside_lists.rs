//! The adapter `outside_lists`.

use super::NotBuiltAdapter;

/// The adapter.
pub(super) const ADAPTER: NotBuiltAdapter = NotBuiltAdapter("outside_lists");
mod fetch;
mod versions;
pub(crate) use fetch::fetch_lists;
