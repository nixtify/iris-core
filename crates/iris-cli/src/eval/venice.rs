//! The real model of `eval --record`: requests to Venice over a blocking HTTP client, only with the `record` feature.
//! Redirects are off and TLS is checked against the system's certificates, as the app does.

use super::cassette::Upstream;
use iris_ffi::HttpRequest;
use std::io::Read;
use std::time::Duration;

pub struct Venice {
    agent: ureq::Agent,
}

impl Venice {
    pub fn new() -> Self {
        let tls = ureq::tls::TlsConfig::builder().root_certs(ureq::tls::RootCerts::PlatformVerifier).build();
        let config = ureq::Agent::config_builder().tls_config(tls).http_status_as_error(false).max_redirects(0).timeout_global(Some(Duration::from_secs(180))).build();
        Self { agent: config.into() }
    }
}

impl Upstream for Venice {
    fn send(&self, request: &HttpRequest, on_chunk: &mut dyn FnMut(&[u8]) -> bool) -> Result<u16, String> {
        let mut builder = ureq::http::Request::builder().method(request.method.as_str()).uri(request.url.as_str());
        for h in &request.headers {
            builder = builder.header(h.name.as_str(), h.value.as_str());
        }
        let outgoing = builder.body(request.body.clone()).map_err(|e| e.to_string())?;
        let mut response = self.agent.run(outgoing).map_err(|e| e.to_string())?;
        let status = response.status().as_u16();
        let mut reader = response.body_mut().as_reader();
        let mut buffer = [0u8; 8192];
        loop {
            let n = reader.read(&mut buffer).map_err(|e| e.to_string())?;
            if n == 0 || !on_chunk(&buffer[..n]) {
                return Ok(status);
            }
        }
    }
}
