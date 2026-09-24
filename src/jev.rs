//! Jev client — port of envx.http_json/jev: browser-UA (Cloudflare
//! 1010 lesson), retryable-status backoff, per-request timeout.
//! `Jev` is a seam: compiler/tests inject `MockJev`.
use anyhow::Result;
use serde_json::{Map, Value};
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

pub const ENDPOINT_ENV: &str = "JEV_ENDPOINT";
pub const MODEL_ENV: &str = "JEV_MODEL";
const DEFAULT_ENDPOINT: &str = "https://api.typesafe.ai/v1/systemone";
const UA: &str = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 \
                  (KHTML, like Gecko) Chrome/126.0 Safari/537.36";
const RETRYABLE: &[u16] = &[429, 500, 502, 503, 529];

pub trait Jev: Send + Sync {
    fn call<'a>(
        &'a self,
        state: &'a Value,
        questions: &'a Map<String, Value>,
    ) -> Pin<Box<dyn Future<Output = Result<Value>> + Send + 'a>>;
}

pub struct HttpJev {
    client: reqwest::Client,
    key: String,
    endpoint: String,
    model: String,
}

impl HttpJev {
    pub fn new(key: String) -> Self {
        Self {
            client: reqwest::Client::new(),
            key,
            endpoint: std::env::var(ENDPOINT_ENV).unwrap_or_else(|_| DEFAULT_ENDPOINT.into()),
            model: std::env::var(MODEL_ENV).unwrap_or_else(|_| "jev-latest".into()),
        }
    }
}

impl Jev for HttpJev {
    fn call<'a>(
        &'a self,
        state: &'a Value,
        questions: &'a Map<String, Value>,
    ) -> Pin<Box<dyn Future<Output = Result<Value>> + Send + 'a>> {
        Box::pin(async move {
            let payload = serde_json::json!({
                "state": state,
                "model": self.model,
                "questions": questions,
            });
            let mut err: Option<anyhow::Error> = None;
            for attempt in 0..6 {
                let r = self
                    .client
                    .post(&self.endpoint)
                    .header("Authorization", format!("Bearer {}", self.key))
                    .header("User-Agent", UA)
                    .json(&payload)
                    .timeout(std::time::Duration::from_secs(180))
                    .send()
                    .await;
                match r {
                    Ok(resp) if resp.status().is_success() => {
                        return Ok(resp.json::<Value>().await?);
                    }
                    Ok(resp) => {
                        let code = resp.status().as_u16();
                        let body = resp.text().await.unwrap_or_default();
                        err = Some(anyhow::anyhow!("http {code}: {}", &body[..body.len().min(200)]));
                        if !RETRYABLE.contains(&code) {
                            return Err(err.unwrap());
                        }
                    }
                    Err(e) => err = Some(e.into()),
                }
                tokio::time::sleep(backoff(attempt)).await;
            }
            Err(err.unwrap())
        })
    }
}

/// Extract {label: p} from a Jev response's `answers` map.
pub fn noul_probs(resp: &Value, questions: &Map<String, Value>) -> Vec<(String, f64)> {
    questions
        .keys()
        .map(|k| {
            let p = resp["answers"]
                .get(k)
                .and_then(|a| a.get("noul"))
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0);
            (k.clone(), p)
        })
        .collect()
}

/// input/output token usage from a Jev response.
pub fn usage_of(resp: &Value) -> (i64, i64) {
    let u = &resp["usage"];
    let get = |a: &str, b: &str| {
        u.get(a).or_else(|| u.get(b)).and_then(|v| v.as_i64()).unwrap_or(0)
    };
    (get("input_tokens", "in"), get("output_tokens", "out"))
}

/// Backoff base 2s doubling to 30s cap — same as envx.http_json.
/// (kept as a named fn so the constant has one home)
pub fn backoff(attempt: u32) -> std::time::Duration {
    std::time::Duration::from_secs((2u64 << attempt).min(30))
}

/// Test double: canned probability per label key.
pub struct MockJev(pub Arc<dyn Fn(&str) -> f64 + Send + Sync>);

impl Jev for MockJev {
    fn call<'a>(
        &'a self,
        state: &'a Value,
        questions: &'a Map<String, Value>,
    ) -> Pin<Box<dyn Future<Output = Result<Value>> + Send + 'a>> {
        Box::pin(async move {
            let _ = state;
            let answers: Map<String, Value> = questions
                .keys()
                .map(|k| (k.clone(), serde_json::json!({"noul": (self.0)(k)})))
                .collect();
            Ok(serde_json::json!({"answers": answers,
                "usage": {"input_tokens": 0, "output_tokens": 0}}))
        })
    }
}
