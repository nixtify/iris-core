//! The colour of a list or a tag.

use crate::refusal::{Refusal, Result};

const MAX: usize = 20;

/// A colour is the key of a palette, such as `red` or `teal`, and empty for none: the app picks a light and a dark shade
/// for it. Which keys there are is up to the palette; that it is a key and no `#ff0000` is checked here.
pub(crate) fn clean(key: &str) -> Result<&str> {
    if key.len() > MAX || !key.chars().all(|c| c.is_ascii_lowercase()) {
        return Err(Refusal::invalid("color").into());
    }
    Ok(key)
}
