//! Model tiers: the user picks one model per tier, the router picks the tier for a request.

use crate::provider::Provider;
use serde::{Deserialize, Serialize};

/// How capable (and how fast or costly) a model is meant to be.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tier {
    /// Fast and cheap: one clear action.
    Blitz,
    /// The everyday model.
    Standard,
    /// The strongest model: several steps, data to look up and combine.
    Max,
    /// A model whose provider keeps no prompts (Venice "private" models).
    Private,
}

/// One model the user chose, with what its provider says about privacy.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelRef {
    pub provider: Provider,
    pub model: String,
    /// The provider keeps no prompts of this model (from the provider's catalog, never from the name).
    #[serde(default)]
    pub private: bool,
}
