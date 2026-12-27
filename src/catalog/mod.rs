//! The site's filter values: loaded from disk or the site, refreshed in the background.

pub mod lookup;
pub mod matching;
pub mod parse;

use crate::config::Settings;
use crate::search::params;
use crate::site::Site;
use anyhow::ensure;
pub use parse::{Catalog, Law};
use std::{path::PathBuf, sync::Arc, time::Duration};
use tokio::sync::watch;

pub const NOT_LOADED: &str = "The filter values could not be loaded from the court website yet; the \
    server keeps retrying. Try again shortly, or search without court, case_type, subject and laws.";

#[derive(Clone)]
pub struct CatalogStore {
    current: Arc<watch::Sender<Option<Arc<Catalog>>>>,
    path: PathBuf,
    first_load: Duration,
    refresh: Duration,
    retry: Duration,
    min_ratio: f64,
}

impl CatalogStore {
    /// Starts with the disk copy, if there is a readable one.
    pub fn new(settings: &Settings) -> Self {
        let path = settings.data_dir.join("catalog.json");
        let saved = std::fs::read(&path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok());
        Self {
            current: Arc::new(watch::Sender::new(saved.map(Arc::new))),
            first_load: Duration::from_secs(settings.catalog_first_load_secs),
            path,
            refresh: Duration::from_secs(settings.catalog_refresh_secs),
            retry: Duration::from_secs(settings.catalog_retry_secs),
            min_ratio: settings.catalog_min_ratio,
        }
    }

    /// Returns at once when the values are there, else after the first load or a while.
    pub async fn wait_for_first_load(&self) {
        let mut values = self.current.subscribe();
        // Running out of time is fine: `get` then has nothing, and the caller says so.
        let _ = tokio::time::timeout(self.first_load, values.wait_for(Option::is_some)).await;
    }

    pub fn get(&self) -> Option<Arc<Catalog>> {
        self.current.borrow().clone()
    }

    pub async fn keep_fresh(self, site: Site) {
        loop {
            let wait = match self.update(&site).await {
                Ok(()) => self.refresh,
                Err(error) => {
                    tracing::warn!("filter values not refreshed: {error:#}");
                    self.retry
                }
            };
            tokio::time::sleep(wait).await;
        }
    }

    async fn update(&self, site: &Site) -> anyhow::Result<()> {
        let page = site.page().await?;
        let catalog = Catalog::parse(&page)?;
        self.accept(catalog).await
    }

    async fn accept(&self, catalog: Catalog) -> anyhow::Result<()> {
        if let Some(previous) = self.get() {
            let lists = catalog.long_lists().into_iter().zip(previous.long_lists());
            for ((name, new), (_, old)) in lists {
                ensure!(
                    new as f64 >= old as f64 * self.min_ratio,
                    "list {name} shrank from {old} to {new}"
                );
            }
        }
        for name in params::changed_enums(&catalog) {
            tracing::warn!(
                "the site's {name} values differ from the server's; update the tool schema"
            );
        }
        let bytes = serde_json::to_vec(&catalog)?;
        self.current.send_replace(Some(Arc::new(catalog)));
        // The new values are in use, so a full disk is no reason to load them again soon.
        if let Err(error) = self.save(&bytes).await {
            tracing::warn!(%error, "filter values not saved to {}", self.path.display());
        }
        Ok(())
    }

    async fn save(&self, bytes: &[u8]) -> std::io::Result<()> {
        let temporary = self.path.with_extension("tmp");
        tokio::fs::write(&temporary, bytes).await?;
        tokio::fs::rename(&temporary, &self.path).await
    }
}

#[cfg(test)]
mod tests;
