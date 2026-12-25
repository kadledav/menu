//! What a page sends in a request.

use serde::{Deserialize, Deserializer};

/// For a field that says something also when it is null: `None` when it was not sent.
pub fn also_null<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    value: D,
) -> Result<Option<Option<T>>, D::Error> {
    Option::deserialize(value).map(Some)
}
