//! The agent loop of Iris (docs/adr/0007).
//!
//! A request goes to a language model with the actions of the registry as native tools ([`iris_core::tool`]). The
//! model's tool calls are checked against the typed arguments before anything happens; a call whose risk needs the
//! user's confirmation (sending, deleting, paying) ends the turn with a question that stays open ([`Desk`]) until the
//! user ticks it or answers in words; the results go back to the model until it answers in text.
//!
//! Nothing here talks to the network by itself: the host carries every request ([`Transport`], the same one the
//! Venice client uses), adds the API key for the provider's own host and keeps TLS. API keys never reach this crate.
//! No word of a spoken language is written in the code: the system prompt is the persona pack (`core/personas/`,
//! [`persona`]) followed by the language data in `core/lang/agent/<code>.toml` and the modules' [`guidance`].
#![forbid(unsafe_code)]

mod agent;
pub mod budget;
mod confirm;
pub mod conversation;
mod cut;
mod days;
pub mod digest;
pub mod events;
pub mod guidance;
mod history;
mod inbox;
pub mod model;
pub mod persona;
pub mod prompt;
pub mod provider;
pub mod recall;
pub mod router;
mod say;
pub mod select;
mod shorten;
pub mod stored;
pub mod stream;
mod thinking;
pub mod tokens;
mod usage;
mod veil;

pub use agent::{Agent, Asked, Begun, Closed, Desk, Done, DraftRef, Drafts, Executor, Outcome, Prepared, Proposed, Request, DRAFT};
pub use confirm::{Question, Refused};
pub use events::Events;
pub use history::{Earlier, MAX_HISTORY};
pub use inbox::{Inbox, Said};
pub use iris_cloud::{Chunks, HttpRequest, HttpResponse, Transport};
pub use model::{Level, ModelRef, Thinking};
pub use provider::{FunctionCall, Message, Options, Provider, Reply, ToolCall};
pub use usage::{Parts, Spent, Usage};
pub use veil::Privacy;

/// What went wrong with a request to a model. The codes are stable; the host words them for the user. Deliberately
/// without provider text, prompt or key.
#[derive(Debug, thiserror::Error, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    #[error("authentication")]
    Authentication,
    #[error("credits")]
    Credits,
    #[error("rate_limit")]
    RateLimit,
    #[error("network")]
    Network,
    #[error("cancelled")]
    Cancelled,
    /// The model does not exist, is down, or no endpoint offers it (with tools or with the privacy asked for).
    #[error("model")]
    Model,
    /// The provider or the address is not usable (a custom address that is neither https nor on a local network).
    #[error("provider")]
    Provider,
    #[error("protocol")]
    Protocol,
    /// A request or reply is larger than allowed.
    #[error("limit")]
    Limit,
    /// The model kept calling tools without answering.
    #[error("steps")]
    Steps,
}

impl Error {
    /// The error a stable code names (the `error` of [`Outcome::Failed`]).
    pub fn from_code(code: &str) -> Option<Self> {
        [
            Self::Authentication,
            Self::Credits,
            Self::RateLimit,
            Self::Network,
            Self::Cancelled,
            Self::Model,
            Self::Provider,
            Self::Protocol,
            Self::Limit,
            Self::Steps,
        ]
        .into_iter()
        .find(|e| e.to_string() == code)
    }
}

impl From<iris_cloud::Error> for Error {
    fn from(e: iris_cloud::Error) -> Self {
        match e {
            iris_cloud::Error::Network => Error::Network,
            iris_cloud::Error::Cancelled => Error::Cancelled,
            iris_cloud::Error::Limit => Error::Limit,
            iris_cloud::Error::Authentication => Error::Authentication,
            iris_cloud::Error::Credits => Error::Credits,
            iris_cloud::Error::RateLimit => Error::RateLimit,
            iris_cloud::Error::Model => Error::Model,
            _ => Error::Protocol,
        }
    }
}

pub type Result<T> = std::result::Result<T, Error>;
