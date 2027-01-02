//! Opt-in Venice text inference: encrypted (E2EE) and, in [plain], private or anonymized models.
//! The host supplies cancellable HTTPS transport;
//! policy, attestation, cryptography, stream framing and response authentication stay in Rust.
//! No request is retried as plaintext, and no unauthenticated partial reply is released.
//!
//! The encrypted path is the feature `e2ee` (on by default): attestation and its cryptography bring most of this
//! crate's dependencies. A host that only needs the transport types and the plaintext models builds without it.
#![forbid(unsafe_code)]
#[cfg(feature = "e2ee")]
mod attestation;
#[cfg(feature = "e2ee")]
mod crypto;
#[cfg(feature = "e2ee")]
mod e2ee;
#[cfg(feature = "e2ee")]
mod stream;
pub mod organize;
pub mod memory;
pub mod research;
pub mod plain;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{collections::BTreeMap, sync::Arc};
// what the files of the encrypted path take from here (`use super::*`)
#[cfg(feature = "e2ee")]
use {
    serde_json::json,
    sha2::{Digest, Sha256},
    zeroize::Zeroizing,
};

pub const DEFAULT_MODEL: &str = "e2ee-gemma-4-26b-a4b-uncensored-p";
pub const API: &str = "https://api.venice.ai/api/v1";
pub const MAX_HTTP_BYTES: usize = 8 * 1024 * 1024;
pub const MAX_REPLY_BYTES: usize = 128 * 1024;
pub type Result<T> = std::result::Result<T, Error>;

/// Deliberately contains no provider text, secret, prompt, URL, or crypto diagnostic.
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
    #[error("model")]
    Model,
    #[error("attestation")]
    Attestation,
    #[error("trust_required")]
    TrustRequired,
    #[error("enclave_changed")]
    EnclaveChanged,
    #[error("encryption")]
    Encryption,
    #[error("decryption")]
    Decryption,
    #[error("signature")]
    Signature,
    #[error("protocol")]
    Protocol,
    #[error("limit")]
    Limit,
}

/// No Debug implementation: the request can contain encrypted private conversation data.
pub struct HttpRequest {
    pub method: String,
    pub url: String,
    pub headers: BTreeMap<String, String>,
    pub body: Vec<u8>,
}
pub struct HttpResponse {
    pub status: u16,
    pub headers: BTreeMap<String, String>,
    pub body: Vec<u8>,
}
/// The frontend authenticates ONLY requests to API, never collateral requests. It must
/// disable redirects, bound response reads, retain TLS validation and implement cancellation.
pub trait Transport: Send + Sync {
    fn execute(&self, request: HttpRequest) -> Result<HttpResponse>;

    /// The same request, its body handed to `on_chunk` piece by piece as it arrives; the returned response carries
    /// the status and headers and an empty body. `on_chunk` returns `false` when reading should stop. A transport
    /// that cannot stream hands over the whole body at once.
    fn stream(&self, request: HttpRequest, on_chunk: Chunks) -> Result<HttpResponse> {
        let response = self.execute(request)?;
        on_chunk(&response.body);
        Ok(HttpResponse { body: Vec::new(), ..response })
    }
}

/// Takes the pieces of a streamed body ([`Transport::stream`]).
pub type Chunks = std::sync::Arc<dyn Fn(&[u8]) -> bool + Send + Sync>;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Model {
    pub id: String,
    pub name: String,
    pub context_tokens: u64,
}

/// Public, non-secret measurement fingerprint. Confirm it out of band before pinning it.
/// First-use approval establishes trust in that runtime; Intel attestation alone does not
/// establish that the application is audited, benign, or running the advertised weights.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct EnclaveIdentity {
    pub model: String,
    pub fingerprint: String,
    pub mrtd: String,
    pub rtmrs: Vec<String>,
    pub tcb_status: String,
}

#[derive(Serialize, Deserialize)]
pub struct Completion {
    pub text: String,
    pub model: String,
    pub request_id: String,
    /// The model stopped at the token limit: the text is complete as far as it goes, and authenticated.
    pub truncated: bool,
}

pub struct Client {
    transport: Arc<dyn Transport>,
}
impl Client {
    pub fn new(transport: Arc<dyn Transport>) -> Self {
        Self { transport }
    }

    /// Every online text model with how Venice handles it (E2EE, private, anonymized).
    pub fn catalog(&self) -> Result<Vec<plain::CatalogModel>> {
        plain::parse_catalog(&self.get("models?type=text")?)
    }

    /// A plaintext request to a private or anonymized model: one call, no attestation, no
    /// signature round trip. Refuses E2EE models, which only take encrypted requests.
    pub fn complete_plain(
        &self,
        model: &str,
        system: &str,
        history: &str,
        user: &str,
        options: plain::Options,
    ) -> Result<Completion> {
        let body = plain::request_body(model, system, history, user, options)?;
        let reply = plain::send(self.transport.as_ref(), body)?;
        let (text, truncated, request_id) = plain::parse_reply(&reply)?;
        Ok(Completion {
            text,
            model: model.into(),
            request_id,
            truncated,
        })
    }

    fn get(&self, path: &str) -> Result<Value> {
        let response = self.http(HttpRequest {
            method: "GET".into(),
            url: format!("{API}/{path}"),
            headers: BTreeMap::new(),
            body: vec![],
        })?;
        serde_json::from_slice(&response.body).map_err(|_| Error::Protocol)
    }
    fn http(&self, request: HttpRequest) -> Result<HttpResponse> {
        let response = self.transport.execute(request)?;
        if response.body.len() > MAX_HTTP_BYTES {
            return Err(Error::Limit);
        }
        match response.status {
            200..=299 => Ok(response),
            400 | 422 => Err(Error::Protocol),
            401 | 403 => Err(Error::Authentication),
            402 => Err(Error::Credits),
            429 => Err(Error::RateLimit),
            _ => Err(Error::Network),
        }
    }
}

fn validate_model_id(id: &str) -> Result<()> {
    if !id.starts_with("e2ee-")
        || id.len() > 200
        || !id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
    {
        return Err(Error::Model);
    }
    Ok(())
}
