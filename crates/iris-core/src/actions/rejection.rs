//! Why a call was turned away, and where in its arguments: the model reads both and can correct the one value instead of
//! sending everything again.

/// Why an action was rejected (the `reason` code of a rejected proposal).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reject {
    Malformed,
    UnknownAction,
    Text,
    Date,
    Time,
    Past,
    Duration,
    Number,
    Choice,
    Unsupported,
    /// An argument the action does not have, or a field an entry of a [`super::Kind::Objects`] list does not have.
    UnknownField,
    /// A required argument, or a required field of an entry, is missing (or `null`).
    MissingField,
    /// A list ([`super::Kind::Texts`], [`super::Kind::Lines`], [`super::Kind::Objects`]) is empty or has more entries than its `count`.
    Count,
    /// The arguments of a call are larger than [`crate::tool::MAX_ARGUMENTS_BYTES`], or a [`super::Kind::Markdown`] value
    /// is larger than its `max_bytes`: the content has to come in parts.
    TooLarge,
}

impl Reject {
    pub fn code(self) -> &'static str {
        match self {
            Reject::Malformed => "malformed",
            Reject::UnknownAction => "unknown_action",
            Reject::Text => "text",
            Reject::Date => "date",
            Reject::Time => "time",
            Reject::Past => "past",
            Reject::Duration => "duration",
            Reject::Number => "number",
            Reject::Choice => "choice",
            Reject::Unsupported => "unsupported",
            Reject::UnknownField => "unknown_field",
            Reject::MissingField => "missing_field",
            Reject::Count => "count",
            Reject::TooLarge => "too_large",
        }
    }
}

/// A reason and the place in the arguments it is about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rejection {
    pub reason: Reject,
    /// The argument (`seconds`), the entry of a list (`items[14]`) or the field of an entry (`items[14].unit`), counted
    /// from 0. `None` when the reason concerns the call as a whole. Only names and positions, never a value; the name of an
    /// unknown field is the model's own and cut at [`NAME_MAX`].
    pub at: Option<String>,
}

/// So much of an unknown field's name is said back. A model that mixes up name and content would otherwise read a whole
/// text again.
const NAME_MAX: usize = 64;

impl From<Reject> for Rejection {
    fn from(reason: Reject) -> Self {
        Self { reason, at: None }
    }
}

impl Rejection {
    /// The place seen from the object that holds the value under `name`.
    pub(super) fn in_field(self, name: &str) -> Self {
        // what a value knows about itself is at most a position in its list, which starts with a bracket
        let name: String = name.chars().take(NAME_MAX).collect();
        Self { at: Some(name + &self.at.unwrap_or_default()), ..self }
    }

    /// The place seen from the list that holds the value at `index`.
    pub(super) fn in_entry(self, index: usize) -> Self {
        let field = self.at.map(|field| format!(".{field}")).unwrap_or_default();
        Self { at: Some(format!("[{index}]{field}")), ..self }
    }
}

#[cfg(test)]
mod tests;
