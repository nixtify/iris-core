//! What Venice's model catalog (`GET /models`) says about a model: its price (`model_spec.pricing`: USD per million
//! input and output tokens) and how it can think. Read once before a recording and kept in the cassette, so a
//! played-back recording shows its cost too. Without a price in the catalog no cost is shown: nothing is estimated.

use super::cassette::Upstream;
use iris_ffi::{HttpHeader, HttpRequest};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// USD per million tokens.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Price {
    pub input_usd: f64,
    pub output_usd: f64,
}

impl Price {
    /// The cost of `input` and `output` tokens in USD.
    pub fn cost(&self, (input, output): (u64, u64)) -> f64 {
        (input as f64 * self.input_usd + output as f64 * self.output_usd) / 1_000_000.0
    }
}

/// A model as the catalog lists it.
#[derive(Clone, Debug, PartialEq)]
pub struct Listed {
    pub price: Option<Price>,
    /// It can think, and that can be switched off.
    pub thinks: bool,
    pub levels: Vec<String>,
}

/// `model` in a catalog response; `None` when it is not on offer for the agent.
fn listed(catalog: &Value, model: &str) -> Option<Listed> {
    let entry = iris_cloud::plain::parse_catalog(catalog).ok()?.into_iter().find(|m| m.id == model)?;
    Some(Listed { price: from_catalog(catalog, model), thinks: entry.reasoning, levels: entry.effort_options })
}

/// The price of `model` in a catalog response, if the catalog gives one.
pub fn from_catalog(catalog: &Value, model: &str) -> Option<Price> {
    let entry = catalog.get("data")?.as_array()?.iter().find(|m| m.get("id").and_then(Value::as_str) == Some(model))?;
    let usd = |side: &str| entry.pointer(&format!("/model_spec/pricing/{side}/usd"))?.as_f64().filter(|p| p.is_finite() && *p >= 0.0);
    Some(Price { input_usd: usd("input")?, output_usd: usd("output")? })
}

/// Asks the catalog for `model`. The request carries the key: it goes to Venice's own host only.
pub fn fetch(upstream: &dyn Upstream, key: &str, model: &str) -> Result<Listed, String> {
    let request = HttpRequest {
        method: "GET".into(),
        url: format!("{}/models", iris_cloud::API),
        headers: vec![HttpHeader { name: "Accept".into(), value: "application/json".into() }, HttpHeader { name: "Authorization".into(), value: format!("Bearer {key}") }],
        body: Vec::new(),
    };
    let mut body = Vec::new();
    let status = upstream.send(&request, &mut |bytes| {
        body.extend_from_slice(bytes);
        body.len() <= iris_cloud::MAX_HTTP_BYTES
    })?;
    if status != 200 {
        return Err(format!("the model catalog answered {status}"));
    }
    let catalog: Value = serde_json::from_slice(&body).map_err(|e| format!("the model catalog is no JSON: {e}"))?;
    listed(&catalog, model).ok_or_else(|| format!("the model catalog has no {model}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_price_comes_from_the_catalog_or_not_at_all() {
        let catalog = json!({"data": [
            {"id": "some-model", "model_spec": {"pricing": {"input": {"usd": 0.5, "diem": 0.5}, "output": {"usd": 2.0, "diem": 2.0}}}},
            {"id": "no-price", "model_spec": {}}
        ]});
        let price = from_catalog(&catalog, "some-model").unwrap();
        assert_eq!(price, Price { input_usd: 0.5, output_usd: 2.0 });
        // 2,000 tokens in at 0.50 and 100 out at 2.00 per million
        assert!((price.cost((2000, 100)) - 0.0012).abs() < 1e-12);
        assert_eq!(from_catalog(&catalog, "no-price"), None);
        assert_eq!(from_catalog(&catalog, "missing"), None);
        assert_eq!(from_catalog(&json!({}), "some-model"), None);
    }

    struct Catalog(std::sync::Mutex<Vec<String>>);

    impl Upstream for Catalog {
        fn send(&self, request: &HttpRequest, on_chunk: &mut dyn FnMut(&[u8]) -> bool) -> Result<u16, String> {
            self.0.lock().unwrap().push(format!("{} {} {:?}", request.method, request.url, request.headers.iter().map(|h| &h.value).collect::<Vec<_>>()));
            on_chunk(json!({"data": [{"id": "m", "model_spec": {"privacy": "private", "pricing": {"input": {"usd": 0.2}, "output": {"usd": 0.9}},
                "capabilities": {"supportsReasoning": true, "supportsReasoningEffort": true, "reasoningEffortOptions": ["low", "high"]}}}]}).to_string().as_bytes());
            Ok(200)
        }
    }

    #[test]
    fn the_catalog_is_asked_at_venice() {
        let catalog = Catalog(std::sync::Mutex::default());
        let price = Some(Price { input_usd: 0.2, output_usd: 0.9 });
        assert_eq!(fetch(&catalog, "k", "m").unwrap(), Listed { price, thinks: true, levels: vec!["low".into(), "high".into()] });
        assert!(fetch(&catalog, "k", "other").unwrap_err().contains("no other"));
        assert_eq!(catalog.0.lock().unwrap()[0], "GET https://api.venice.ai/api/v1/models [\"application/json\", \"Bearer k\"]");
    }
}
