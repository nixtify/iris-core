//! How the requests to the language model leave the core: the app carries them ([`Http`]) and adds the API key for the
//! provider's host. API keys never cross this boundary.

use std::collections::BTreeMap;
use std::sync::Arc;

#[derive(uniffi::Record)]
pub struct HttpHeader {
    pub name: String,
    pub value: String,
}

#[derive(uniffi::Record)]
pub struct HttpRequest {
    pub method: String,
    pub url: String,
    pub headers: Vec<HttpHeader>,
    pub body: Vec<u8>,
}

#[derive(uniffi::Record)]
pub struct HttpResponse {
    pub status: u16,
    pub headers: Vec<HttpHeader>,
    pub body: Vec<u8>,
}

/// Carries the requests to the language model. Implemented by the app.
#[uniffi::export(callback_interface)]
pub trait Http: Send + Sync {
    /// Adds the API key of the provider whose host the URL names, and only for that host. Status 0: transport
    /// failure; 499: cancelled. Bound reads to 8 MiB, disable redirects, keep TLS validation.
    fn execute(&self, request: HttpRequest) -> HttpResponse;

    /// The same as `execute`, but hands the body to `sink` as it arrives (each read, in order) and returns the
    /// status and headers with an empty body. Stop reading and return when `sink.chunk` answers false. A host that
    /// cannot stream may read the whole body and hand it over in one piece.
    fn stream(&self, request: HttpRequest, sink: Arc<HttpSink>) -> HttpResponse;
}

/// Takes the body of a streamed response piece by piece ([`Http::stream`]).
#[derive(uniffi::Object)]
pub struct HttpSink(iris_cloud::Chunks);

#[uniffi::export]
impl HttpSink {
    /// The next bytes of the body. False: stop reading.
    pub fn chunk(&self, bytes: Vec<u8>) -> bool {
        (self.0)(&bytes)
    }
}

fn status(status: u16) -> iris_cloud::Result<()> {
    match status {
        0 => Err(iris_cloud::Error::Network),
        499 => Err(iris_cloud::Error::Cancelled),
        _ => Ok(()),
    }
}

fn request(r: iris_agent::HttpRequest) -> HttpRequest {
    HttpRequest { method: r.method, url: r.url, body: r.body, headers: r.headers.into_iter().map(|(name, value)| HttpHeader { name, value }).collect() }
}

fn response(r: HttpResponse) -> iris_agent::HttpResponse {
    iris_agent::HttpResponse { status: r.status, body: r.body, headers: r.headers.into_iter().map(|h| (h.name, h.value)).collect::<BTreeMap<_, _>>() }
}

pub(crate) struct HttpBridge(pub(crate) Arc<dyn Http>);

impl iris_agent::Transport for HttpBridge {
    fn execute(&self, r: iris_agent::HttpRequest) -> iris_cloud::Result<iris_agent::HttpResponse> {
        let r = self.0.execute(request(r));
        status(r.status)?;
        Ok(response(r))
    }

    fn stream(&self, r: iris_agent::HttpRequest, on_chunk: iris_cloud::Chunks) -> iris_cloud::Result<iris_agent::HttpResponse> {
        let r = self.0.stream(request(r), Arc::new(HttpSink(on_chunk)));
        status(r.status)?;
        Ok(response(r))
    }
}
