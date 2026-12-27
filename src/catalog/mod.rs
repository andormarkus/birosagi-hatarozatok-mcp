//! The site's filter values: loaded from disk or the site, refreshed in the background.

pub mod lookup;
pub mod matching;
pub mod parse;

use crate::config::Settings;
use crate::search::params;
use crate::site::Site;
use anyhow::{Context, ensure};
pub use parse::{Catalog, Law};
use std::{path::PathBuf, sync::Arc, time::Duration};
use tokio::sync::watch;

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
        // Running out of time is fine: `get` then says what is wrong.
        let _ = tokio::time::timeout(self.first_load, values.wait_for(Option::is_some)).await;
    }

    pub fn get(&self) -> anyhow::Result<Arc<Catalog>> {
        self.current
            .borrow()
            .clone()
            .context(
                "The filter values could not be loaded from the court website yet; the server keeps \
                 retrying. Try again shortly, or search without court, case_type, subject and laws.",
            )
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
        if let Ok(previous) = self.get() {
            for ((name, new), (_, old)) in catalog.sizes().into_iter().zip(previous.sizes()) {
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
        let temporary = self.path.with_extension("tmp");
        tokio::fs::write(&temporary, bytes).await?;
        tokio::fs::rename(&temporary, &self.path).await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn an_early_call_waits_for_the_first_load() {
        let data_dir = std::env::temp_dir().join(format!(
            "birosagi-hatarozatok-first-load-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&data_dir).unwrap();
        let store = CatalogStore::new(&Settings {
            data_dir: data_dir.clone(),
            ..Settings::default()
        });
        let loading = store.clone();
        let load = tokio::spawn(async move {
            tokio::task::yield_now().await;
            loading.accept(parse::tests::fixture()).await.unwrap();
        });
        store.wait_for_first_load().await;
        assert!(store.get().is_ok());
        load.await.unwrap();
        std::fs::remove_dir_all(data_dir).unwrap();
    }

    #[tokio::test]
    async fn the_wait_gives_up_when_the_site_is_down() {
        let store = CatalogStore::new(&Settings {
            data_dir: "/nonexistent".into(),
            catalog_first_load_secs: 0,
            ..Settings::default()
        });
        store.wait_for_first_load().await;
        assert!(
            store
                .get()
                .unwrap_err()
                .to_string()
                .contains("could not be loaded")
        );
    }

    #[tokio::test]
    async fn a_much_smaller_refresh_is_rejected_and_the_copy_survives() {
        let data_dir = std::env::temp_dir().join(format!(
            "birosagi-hatarozatok-catalog-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&data_dir).unwrap();
        let settings = Settings {
            data_dir: data_dir.clone(),
            ..Settings::default()
        };
        let store = CatalogStore::new(&settings);
        assert!(store.get().is_err());
        store.accept(parse::tests::fixture()).await.unwrap();

        let mut smaller = parse::tests::fixture();
        smaller.courts.truncate(1);
        assert!(store.accept(smaller).await.is_err());
        let reloaded = CatalogStore::new(&settings).get().unwrap();
        assert_eq!(reloaded.courts, parse::tests::fixture().courts);
        std::fs::remove_dir_all(data_dir).unwrap();
    }
}
