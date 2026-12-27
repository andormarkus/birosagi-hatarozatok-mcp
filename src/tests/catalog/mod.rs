mod lookup;
mod matching;
mod parse;

use crate::catalog::CatalogStore;
use crate::config::Settings;
use crate::tests::fixtures::catalog;
use std::path::PathBuf;

/// A data folder of its own for one test, removed at the end.
struct DataDir(PathBuf);

impl DataDir {
    fn new(test: &str) -> Self {
        let name = format!("birosagi-hatarozatok-{test}-{}", std::process::id());
        let path = std::env::temp_dir().join(name);
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn store(&self) -> CatalogStore {
        store_in(&self.0)
    }
}

impl Drop for DataDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn store_in(data_dir: impl Into<PathBuf>) -> CatalogStore {
    CatalogStore::new(&Settings {
        data_dir: data_dir.into(),
        ..Settings::default()
    })
}

/// A store that can't save anything.
fn unsaved_store() -> CatalogStore {
    store_in("/nonexistent")
}

#[tokio::test]
async fn an_early_call_waits_for_the_first_load() {
    let data = DataDir::new("first-load");
    let store = data.store();
    let loading = store.clone();
    let load = tokio::spawn(async move {
        tokio::task::yield_now().await;
        loading.accept(catalog()).await.unwrap();
    });
    store.wait_for_first_load().await;
    assert!(store.get().is_some());
    load.await.unwrap();
}

#[tokio::test]
async fn the_wait_gives_up_when_the_site_is_down() {
    let store = CatalogStore::new(&Settings {
        data_dir: "/nonexistent".into(),
        catalog_first_load_secs: 0,
        ..Settings::default()
    });
    store.wait_for_first_load().await;
    assert!(store.get().is_none());
}

#[tokio::test]
async fn a_much_smaller_refresh_is_rejected_and_the_copy_survives() {
    let data = DataDir::new("refresh");
    let store = data.store();
    assert!(store.get().is_none());
    store.accept(catalog()).await.unwrap();

    let mut smaller = catalog();
    smaller.courts.truncate(1);
    assert!(store.accept(smaller).await.is_err());
    let reloaded = data.store().get().unwrap();
    assert_eq!(reloaded.courts, catalog().courts);
}

#[tokio::test]
async fn a_short_list_may_lose_a_value() {
    let store = unsaved_store();
    store.accept(catalog()).await.unwrap();
    let mut changed = catalog();
    changed.ruling_types.pop();
    changed.courts.push("Új Bíróság".into());
    store.accept(changed).await.unwrap();
    let courts = &store.get().unwrap().courts;
    assert!(courts.contains(&"Új Bíróság".to_string()));
}

/// Else the whole page would be loaded again after the short retry time.
#[tokio::test]
async fn values_that_cannot_be_saved_still_count_as_refreshed() {
    let store = unsaved_store();
    assert!(store.accept(catalog()).await.is_ok());
    assert!(store.get().is_some());
}
