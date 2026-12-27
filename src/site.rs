//! HTTP client for the court website: one request at a time, with a pause and one retry.

use crate::config::Settings;
use crate::search::request::SearchRequest;
use crate::search::response::SiteAnswer;
use anyhow::anyhow;
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use reqwest::RequestBuilder;
use std::{
    collections::HashMap,
    sync::{Arc, Mutex as StdMutex},
    time::Duration,
};
use tokio::{sync::Mutex, time::Instant};

const SEARCH_PATH: &str = "/AnonimizaltHatarozat/Search?Area=";
const PAGE_PATH: &str = "/anonimizalt-hatarozatok";
const PDF_PATH: &str = "/anonimizalt-hatarozat-pdf/";
const QUERY: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'.')
    .remove(b'_')
    .remove(b'~');

/// Recent search answers, so that paging through a merged search stays consistent.
struct AnswerCache {
    ttl: Duration,
    capacity: usize,
    entries: StdMutex<HashMap<String, (Instant, Arc<SiteAnswer>)>>,
}

impl AnswerCache {
    fn get(&self, request: &str) -> Option<Arc<SiteAnswer>> {
        let entries = self.entries.lock().expect("cache lock");
        let (stored, answer) = entries.get(request)?;
        (stored.elapsed() < self.ttl).then(|| answer.clone())
    }

    fn put(&self, request: String, answer: Arc<SiteAnswer>) {
        let mut entries = self.entries.lock().expect("cache lock");
        entries.retain(|_, (stored, _)| stored.elapsed() < self.ttl);
        entries.insert(request, (Instant::now(), answer));
        while entries.len() > self.capacity {
            let oldest = entries.iter().min_by_key(|(_, (stored, _))| *stored);
            let Some(oldest) = oldest.map(|(request, _)| request.clone()) else {
                break;
            };
            entries.remove(&oldest);
        }
    }
}

#[derive(Clone)]
pub struct Site {
    answers: Arc<AnswerCache>,
    client: reqwest::Client,
    base_url: String,
    pause: Duration,
    last_request: Arc<Mutex<Option<Instant>>>,
}

impl Site {
    pub fn new(settings: &Settings) -> anyhow::Result<Self> {
        // The site's root CA signs with ECDSA P-521, which the default `ring` provider lacks.
        // An error only means a provider is already installed.
        let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
        Ok(Self {
            client: reqwest::Client::builder()
                .user_agent(&settings.user_agent)
                .timeout(settings.request_timeout())
                .build()?,
            base_url: settings.base_url.trim_end_matches('/').to_string(),
            pause: settings.request_pause(),
            last_request: Arc::default(),
            answers: Arc::new(AnswerCache {
                ttl: Duration::from_secs(settings.search_cache_secs),
                capacity: settings.search_cache_entries,
                entries: StdMutex::default(),
            }),
        })
    }

    pub async fn search(&self, request: &SearchRequest) -> anyhow::Result<Arc<SiteAnswer>> {
        let key = serde_json::to_string(request)?;
        if let Some(answer) = self.answers.get(&key) {
            return Ok(answer);
        }
        let url = format!("{}{SEARCH_PATH}", self.base_url);
        let body = self.send(self.client.post(url).json(request)).await?;
        let answer: SiteAnswer = serde_json::from_slice(&body).map_err(|error| {
            tracing::warn!(%error, "unreadable search answer");
            anyhow!("The court website returned an unreadable search answer. Try again later.")
        })?;
        let answer = Arc::new(answer);
        if answer.success {
            self.answers.put(key, answer.clone());
        }
        Ok(answer)
    }

    pub async fn page(&self) -> anyhow::Result<String> {
        let url = format!("{}{PAGE_PATH}", self.base_url);
        let body = self.send(self.client.get(url)).await?;
        Ok(String::from_utf8(body)?)
    }

    pub fn pdf_url(&self, id: &str, court: &str, case_number: &str) -> String {
        let encode = |value| utf8_percent_encode(value, QUERY);
        format!(
            "{}{PDF_PATH}?birosagName={}&ugyszam={}&azonosito={}",
            self.base_url,
            encode(court),
            encode(case_number),
            encode(id)
        )
    }

    async fn send(&self, request: RequestBuilder) -> anyhow::Result<Vec<u8>> {
        let mut last_request = self.last_request.lock().await;
        let retry = request.try_clone();
        let mut result = self.attempt(&mut last_request, request).await;
        if let (Err((error, true)), Some(retry)) = (&result, retry) {
            tracing::warn!(?error, "retrying a request to the court website");
            result = self.attempt(&mut last_request, retry).await;
        }
        result.map_err(|(error, _)| {
            tracing::warn!(?error, "request to the court website failed");
            anyhow!("The court website did not answer properly. Try again in a few minutes.")
        })
    }

    /// The error's flag says whether a retry makes sense.
    async fn attempt(
        &self,
        last_request: &mut Option<Instant>,
        request: RequestBuilder,
    ) -> Result<Vec<u8>, (reqwest::Error, bool)> {
        if let Some(last) = *last_request {
            tokio::time::sleep_until(last + self.pause).await;
        }
        let result = Self::receive(request).await;
        *last_request = Some(Instant::now());
        result.map_err(|error| {
            let retry = error.status().is_none_or(|status| status.is_server_error());
            (error, retry)
        })
    }

    async fn receive(request: RequestBuilder) -> Result<Vec<u8>, reqwest::Error> {
        let response = request.send().await?.error_for_status()?;
        Ok(response.bytes().await?.to_vec())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cache_forgets_old_and_surplus_answers() {
        let cache = |ttl, capacity| AnswerCache {
            ttl: Duration::from_secs(ttl),
            capacity,
            entries: StdMutex::default(),
        };
        let small = cache(600, 2);
        for request in ["a", "b", "c"] {
            small.put(request.into(), Arc::default());
            std::thread::sleep(Duration::from_millis(2));
        }
        assert!(small.get("a").is_none());
        assert!(small.get("b").is_some() && small.get("c").is_some());

        let expired = cache(0, 2);
        expired.put("a".into(), Arc::default());
        assert!(expired.get("a").is_none());
    }

    #[test]
    fn pdf_url_is_percent_encoded() {
        let site = Site::new(&Settings::default()).unwrap();
        assert_eq!(
            site.pdf_url("ab-1", "Győri Törvényszék", "P.1/2023/4&x"),
            "https://eakta.birosag.hu/anonimizalt-hatarozat-pdf/?birosagName=Gy%C5%91ri%20T%C3%B6rv%C3%A9nysz%C3%A9k\
             &ugyszam=P.1%2F2023%2F4%26x&azonosito=ab-1"
        );
    }
}
