//! All settings, read from environment variables of the same name in upper case.

use serde::Deserialize;
use std::{path::PathBuf, time::Duration};

/// The released version, given at build time; Cargo.toml's in other builds.
pub const VERSION: &str = match option_env!("APP_VERSION") {
    Some(version) if !version.is_empty() => version,
    _ => env!("CARGO_PKG_VERSION"),
};

#[derive(Clone, Debug, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub port: u16,
    pub public_host: String,
    pub base_url: String,
    pub user_agent: String,
    pub data_dir: PathBuf,
    pub page_size: u32,
    pub request_pause_ms: u64,
    pub request_timeout_secs: u64,
    pub catalog_refresh_secs: u64,
    pub catalog_retry_secs: u64,
    pub catalog_first_load_secs: u64,
    pub catalog_min_ratio: f64,
    pub search_cache_secs: u64,
    pub search_cache_entries: usize,
    pub any_of_max: usize,
    pub lookup_limit: usize,
    pub suggestion_limit: usize,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            port: 23819,
            public_host: "localhost".into(),
            base_url: "https://eakta.birosag.hu".into(),
            user_agent: format!("birosagi-hatarozatok-mcp/{VERSION}"),
            data_dir: "/data".into(),
            page_size: 25,
            request_pause_ms: 1000,
            request_timeout_secs: 90,
            catalog_refresh_secs: 24 * 60 * 60,
            catalog_retry_secs: 5 * 60,
            catalog_first_load_secs: 20,
            catalog_min_ratio: 0.8,
            search_cache_secs: 10 * 60,
            search_cache_entries: 200,
            any_of_max: 10,
            lookup_limit: 30,
            suggestion_limit: 5,
        }
    }
}

impl Settings {
    pub fn from_env() -> anyhow::Result<Self> {
        Ok(envy::from_env()?)
    }

    pub fn request_pause(&self) -> Duration {
        Duration::from_millis(self.request_pause_ms)
    }

    pub fn request_timeout(&self) -> Duration {
        Duration::from_secs(self.request_timeout_secs)
    }
}
