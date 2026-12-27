//! `search_rulings`: check the parameters, ask the site, trim the answer.

pub mod cited;
pub mod hints;
pub mod law;
pub mod merge;
pub mod params;
pub mod request;
pub mod response;

use crate::catalog::CatalogStore;
use crate::config::Settings;
use crate::site::Site;
use anyhow::{anyhow, ensure};
use hints::Hints;
use merge::{HITS_PER_WORDING, WordingTotal};
use params::{SearchParams, TextRule};
use request::{HIT_LIMIT, SearchRequest};
use response::{Ruling, SearchResult, SiteAnswer};
use std::sync::Arc;

pub async fn search(
    params: &SearchParams,
    site: &Site,
    catalog: &CatalogStore,
    settings: &Settings,
) -> anyhow::Result<SearchResult> {
    let request = SearchRequest::build(params, catalog, settings)?;
    let wordings = merge::wordings(&params.any_of);
    ensure!(
        params.any_of.is_empty() || !wordings.is_empty(),
        "`any_of` holds only empty wordings. Fill them in or leave it out."
    );
    ensure!(
        wordings.len() <= settings.any_of_max,
        "`any_of` takes at most {} wordings; split them over several calls.",
        settings.any_of_max
    );
    let answers = if wordings.is_empty() {
        vec![site.search(&request).await?]
    } else {
        let mut answers = Vec::new();
        for words in &wordings {
            let answer = search_wording(params, words, site, catalog, settings)
                .await
                .map_err(|error| {
                    anyhow!("The search for `{words}` failed, so nothing was merged: {error}")
                })?;
            answers.push(answer);
        }
        answers
    };
    let catalog = catalog.get().ok();
    let hints = Hints {
        params,
        request: &request,
        catalog: catalog.as_deref(),
        settings,
    };
    if wordings.is_empty() {
        result(&answers[0], &hints, site)
    } else {
        Ok(merged_result(wordings, &answers, &hints, site))
    }
}

async fn search_wording(
    params: &SearchParams,
    words: &str,
    site: &Site,
    catalog: &CatalogStore,
    settings: &Settings,
) -> anyhow::Result<Arc<SiteAnswer>> {
    let mut params = params.clone();
    params.page = None;
    params.text.push(TextRule {
        words: words.to_string(),
        ..TextRule::default()
    });
    let mut request = SearchRequest::build(&params, catalog, settings)?;
    request.result_count = HITS_PER_WORDING;
    let answer = site.search(&request).await?;
    answer.check()?;
    Ok(answer)
}

fn result(answer: &SiteAnswer, hints: &Hints, site: &Site) -> anyhow::Result<SearchResult> {
    answer.check()?;
    let page = hints.params.page.unwrap_or(1);
    let end = page.saturating_mul(hints.settings.page_size);
    let with_laws = hints.params.include_laws;
    let has_more = end < answer.count.min(HIT_LIMIT);
    Ok(SearchResult {
        total: answer.count,
        total_is_capped: answer.count >= HIT_LIMIT,
        page,
        has_more,
        wordings: Vec::new(),
        hints: hints.collect(answer.count, has_more, &[]),
        rulings: answer
            .list
            .iter()
            .flatten()
            .map(|ruling| Ruling::new(ruling.clone(), site, with_laws))
            .collect(),
    })
}

fn merged_result(
    wordings: Vec<String>,
    answers: &[Arc<SiteAnswer>],
    hints: &Hints,
    site: &Site,
) -> SearchResult {
    let found = merge::merge(answers);
    let total = found.len() as u32;
    let page = hints.params.page.unwrap_or(1);
    let size = hints.settings.page_size;
    let start = (page - 1).saturating_mul(size);
    let wordings: Vec<WordingTotal> = wordings
        .into_iter()
        .zip(answers)
        .map(|(words, answer)| WordingTotal {
            words,
            total: answer.count,
        })
        .collect();
    let has_more = start.saturating_add(size) < total;
    let advice = hints.collect(total, has_more, &wordings);
    SearchResult {
        total,
        total_is_capped: false,
        page,
        has_more,
        wordings,
        hints: advice,
        rulings: found
            .into_iter()
            .skip(start as usize)
            .take(size as usize)
            .map(|ruling| Ruling::new(ruling, site, hints.params.include_laws))
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::Catalog;
    use crate::catalog::parse::tests::fixture;
    use axum::{Json, Router, extract::State, routing::post};
    use response::tests::answer;
    use serde_json::{Value, json};
    use std::collections::HashSet;
    use std::sync::atomic::{AtomicUsize, Ordering};

    async fn store() -> CatalogStore {
        store_of(&fixture()).await
    }

    async fn store_of(catalog: &Catalog) -> CatalogStore {
        let data_dir = std::env::temp_dir().join(format!(
            "birosagi-hatarozatok-search-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        std::fs::create_dir_all(&data_dir).unwrap();
        std::fs::write(
            data_dir.join("catalog.json"),
            serde_json::to_vec(catalog).unwrap(),
        )
        .unwrap();
        let settings = Settings {
            data_dir: data_dir.clone(),
            ..Settings::default()
        };
        let store = CatalogStore::new(&settings);
        std::fs::remove_dir_all(data_dir).unwrap();
        store
    }

    fn params(value: Value) -> SearchParams {
        serde_json::from_value(value).unwrap()
    }

    async fn body(value: Value) -> anyhow::Result<Value> {
        let request = SearchRequest::build(&params(value), &store().await, &Settings::default())?;
        Ok(serde_json::to_value(request)?)
    }

    async fn error(value: Value) -> String {
        body(value).await.unwrap_err().to_string()
    }

    #[tokio::test]
    async fn a_plain_call_sends_only_the_fixed_fields() {
        assert_eq!(
            body(json!({})).await.unwrap(),
            json!({
                "NemHivatkozhato": "nem", "Rendezes": "IndexelesIdejeCsokkeno",
                "ResultCount": 25, "ResultStartIndex": 0
            })
        );
    }

    #[tokio::test]
    async fn a_full_call_is_translated() {
        let call = json!({
            "text": [
                {"words": "sérelemdíj"},
                {"words": "bérleti díj", "match": "exact", "in": "principle"},
                {"words": "kaució", "match": "adjacent", "in": "principle"}
            ],
            "court": "kuria", "year_from": 2020, "year_to": 2024,
            "legal_area": "polgári jog", "division": "polgári", "ruling_type": "Ítélet",
            "category": "elvi döntések", "case_type": "pfv", "subject": "adougyek/helyi adok",
            "laws": [{"law": "Ptk", "section": "2:52", "in_force_from": "2020-01-01"}],
            "authority": "valami hivatal", "case_law": "bh.2008.1", "eu_law": " ",
            "sort": "newest", "page": 3
        });
        assert_eq!(
            body(call).await.unwrap(),
            json!({
                "KeresoSzo": "sérelemdíj", "KeresoSzoOperator": "Osszes",
                "RezumeSzavak": ["bérleti díj", "kaució"],
                "RezumeSzoOperatorok": ["Pontos", "Kifejezes"],
                "MeghozoBirosag": "Kúria",
                "MeghozatalIdejeTol": "2020", "MeghozatalIdejeIg": "2024",
                "JogTerulet": "polgári jog", "Kollegium": "polgári", "HatarozatFajta": "Ítélet",
                "HatarozatTipus": "elvi döntések", "Ugycsoport": "Pfv",
                "HierarchikusPertargy": "Adóügyek/Helyi adók",
                "JogszabalyHelyek": [{
                    "JogszabalyHivatkozas": "2013.v.törvény.2:52.§*",
                    "JogszabalyIdejeTol": "2020-01-01"
                }],
                "ErintettKozigazgatsaiSzerv": "valami hivatal",
                "ItelkezesiGyakorlat": "BH.2008.1",
                "NemHivatkozhato": "nem", "Rendezes": "HatarozatEveCsokkeno",
                "ResultCount": 25, "ResultStartIndex": 50
            })
        );
    }

    #[tokio::test]
    async fn a_case_number_searches_all_rulings() {
        let body = body(json!({"case_number": "Kfv.35187/2017/8"}))
            .await
            .unwrap();
        assert_eq!(body["NemHivatkozhato"], "igen");
    }

    #[tokio::test]
    async fn mistakes_say_how_to_fix_them() {
        let court = error(json!({"court": "Budapest"})).await;
        assert!(court.contains("Budapest Környéki Törvényszék"), "{court}");
        assert!(
            error(json!({"case_number": "Kfv.35187/2017"}))
                .await
                .contains("last part is required")
        );
        assert!(
            error(json!({"year_from": 2020, "year_to": 2015}))
                .await
                .contains("Swap")
        );
        assert_eq!(
            body(json!({"page": 400})).await.unwrap()["ResultStartIndex"],
            9975
        );
        assert!(error(json!({"page": 401})).await.contains("10000"));
        assert!(serde_json::from_value::<SearchParams>(json!({"nincs": 1})).is_err());
    }

    fn respond(params: &SearchParams, answer: SiteAnswer, catalog: &CatalogStore) -> SearchResult {
        let settings = Settings::default();
        let request = SearchRequest::build(params, catalog, &settings).unwrap();
        let catalog = catalog.get().unwrap();
        let hints = Hints {
            params,
            request: &request,
            catalog: Some(&catalog),
            settings: &settings,
        };
        result(&answer, &hints, &Site::new(&settings).unwrap()).unwrap()
    }

    #[tokio::test]
    async fn empty_results_give_advice() {
        let params = params(json!({
            "text": [{"words": "berleti dij"}], "outcome": "helybenhag",
            "subject": "Adóügyek/Helyi adók"
        }));
        let answer = SiteAnswer {
            success: true,
            ..SiteAnswer::default()
        };
        let hints = respond(&params, answer, &store().await).hints.join("\n");
        for expected in [
            "accent-sensitive",
            "exact wording",
            "helybenhagy",
            "dropping one of: text, subject, outcome",
        ] {
            assert!(hints.contains(expected), "{expected} missing in {hints}");
        }
    }

    fn nothing() -> SiteAnswer {
        SiteAnswer {
            success: true,
            ..SiteAnswer::default()
        }
    }

    #[tokio::test]
    async fn a_single_filter_without_hits_still_gets_a_hint() {
        let store = store().await;
        for call in [
            json!({"eu_law": "GDPR"}),
            json!({"text": [{"words": "sérelemdíj"}]}),
            json!({"year_from": 1988}),
            json!({}),
        ] {
            let result = respond(&params(call.clone()), nothing(), &store);
            assert!(!result.hints.is_empty(), "{call}");
        }
    }

    #[tokio::test]
    async fn spellings_the_site_counts_apart_are_named() {
        let mut catalog = fixture();
        catalog.authorities = ["Járási Hivatal", "járási hivatal", "Járási  Hivatal "]
            .map(String::from)
            .to_vec();
        let store = store_of(&catalog).await;
        let sent = |value: &str| {
            let call = params(json!({ "authority": value }));
            SearchRequest::build(&call, &store, &Settings::default())
                .unwrap()
                .erintett_kozigazgatsai_szerv
                .unwrap()
        };
        assert_eq!(sent("jarasi hivatal"), "Járási Hivatal");
        assert_eq!(sent("járási hivatal"), "járási hivatal");
        assert_eq!(sent("Járási  Hivatal "), "Járási  Hivatal ");

        let mut found = answer();
        found.count = 3;
        let call = params(json!({"authority": "járási hivatal"}));
        let hints = respond(&call, found, &store).hints.join("\n");
        assert!(
            hints.contains(r#""Járási Hivatal" | "Járási  Hivatal ""#),
            "{hints}"
        );
    }

    async fn hints_for(call: Value, count: u32) -> Vec<String> {
        let mut found = answer();
        found.count = count;
        respond(&params(call), found, &store().await).hints
    }

    #[tokio::test]
    async fn hints_appear_only_when_they_apply() {
        let narrow = json!({
            "text": [{"words": "szó", "match": "exact"}], "division": "polgári",
            "subject": "Adóügyek/Helyi adók"
        });
        let hints = hints_for(narrow.clone(), 60).await;
        assert_eq!(hints.len(), 3, "{hints:?}");
        assert!(hints[0].contains("try `any_of`"));
        assert!(hints[1].starts_with("2 more page(s)"));
        assert!(hints[2].contains("`adjacent` and `exact`"));

        let division = hints_for(json!({"division": "polgári"}), 3).await;
        assert_eq!(division.len(), 1);
        assert!(division[0].contains("prefer `legal_area`"));

        let mut second = narrow;
        second["page"] = json!(2);
        let hints = hints_for(second, 60).await;
        assert_eq!(hints, ["1 more page(s) of results: read them with `page`."]);

        assert!(hints_for(json!({}), 3).await.is_empty());
        for call in [
            json!({"case_number": "Kfv.35187/2017/8", "division": "polgári"}),
            json!({"unique_id": "K-KJ-2022", "text": [{"words": "szó", "match": "exact"}]}),
        ] {
            assert!(hints_for(call, 60).await.is_empty());
        }
    }

    #[tokio::test]
    async fn empty_wordings_are_named_before_more_pages() {
        let wordings: Vec<WordingTotal> = [("egy", 0), ("kettő", 40), ("három", 0)]
            .into_iter()
            .map(|(words, total)| WordingTotal {
                words: words.into(),
                total,
            })
            .collect();
        let store = store().await;
        let hints = |call: Value, total| {
            let params = params(call);
            let settings = Settings::default();
            let request = SearchRequest::build(&params, &store, &settings).unwrap();
            Hints {
                params: &params,
                request: &request,
                catalog: None,
                settings: &settings,
            }
            .collect(total, total > 0, &wordings)
        };
        let call = json!({"any_of": ["egy", "kettő", "három"]});
        let found = hints(call.clone(), 40);
        assert!(found[0].starts_with("No hits for: `egy`, `három`. Shorten"));
        assert!(found[1].contains("more page(s)"), "{found:?}");
        let none = hints(call, 0).join("\n");
        assert!(
            none.contains("No hits for") && !none.contains("`match`"),
            "{none}"
        );
    }

    #[tokio::test]
    async fn a_capped_total_is_reported_and_laws_are_added_on_request() {
        let mut capped = answer();
        capped.count = 10_000;
        let store = store().await;
        let result = respond(&params(json!({"include_laws": true})), capped, &store);
        assert!(result.total_is_capped && result.has_more);
        assert!(result.rulings.iter().all(|ruling| !ruling.laws.is_empty()));

        let result = respond(&params(json!({"page": 400})), answer(), &store);
        assert!(!result.has_more && result.rulings[0].laws.is_empty());
    }

    #[tokio::test]
    #[ignore = "asks the real site"]
    async fn live_search_finds_rulings() {
        let settings = Settings::default();
        let site = Site::new(&settings).unwrap();
        let params = params(json!({"text": [{"words": "sérelemdíj"}], "court": "Kúria"}));
        let result = search(&params, &site, &store().await, &settings)
            .await
            .unwrap();
        assert!(result.total > 0 && result.rulings[0].court == "Kúria");
    }

    /// Answers each wording with its own hits, counting the requests.
    async fn fake_search(
        State(requests): State<Arc<AtomicUsize>>,
        Json(body): Json<Value>,
    ) -> Json<Value> {
        requests.fetch_add(1, Ordering::SeqCst);
        assert_eq!(
            (&body["ResultCount"], &body["ResultStartIndex"]),
            (&json!(100), &json!(0))
        );
        let words = body["KeresoSzo"].as_str().unwrap_or_default();
        let (from, to, count) = match words {
            "alma" => (0, 40, 40),
            "körte" => (30, 60, 250),
            _ => return Json(json!({"Success": false, "Message": "hiba"})),
        };
        let list: Vec<Value> = (from..to)
            .map(|id| json!({"IndexId": format!("{id:03}"), "IndexelesIdeje": "2024"}))
            .collect();
        Json(json!({"Success": true, "Count": count, "List": list}))
    }

    async fn fake_site() -> (Site, Settings, Arc<AtomicUsize>) {
        let requests = Arc::new(AtomicUsize::new(0));
        let router = Router::new()
            .route("/AnonimizaltHatarozat/Search", post(fake_search))
            .with_state(requests.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let settings = Settings {
            base_url: format!("http://{}", listener.local_addr().unwrap()),
            request_pause_ms: 0,
            ..Settings::default()
        };
        tokio::spawn(async move { axum::serve(listener, router).await });
        (Site::new(&settings).unwrap(), settings, requests)
    }

    #[tokio::test]
    async fn wordings_are_merged_paged_and_asked_once() {
        let (site, settings, requests) = fake_site().await;
        let store = store().await;
        let mut ids = Vec::new();
        for page in 1..=3 {
            let call = params(json!({"any_of": ["alma", "körte", " Alma "], "page": page}));
            let result = search(&call, &site, &store, &settings).await.unwrap();
            assert_eq!(result.total, 60);
            assert_eq!(result.has_more, page < 3);
            assert_eq!(
                result.wordings,
                [("alma", 40), ("körte", 250)].map(|(words, total)| WordingTotal {
                    words: words.into(),
                    total
                })
            );
            let cut = result.hints.iter().any(|h| h.contains("`körte` (250)"));
            assert_eq!(cut, page == 1);
            ids.extend(result.rulings.iter().map(|ruling| ruling.pdf_url.clone()));
        }
        assert_eq!(requests.load(Ordering::SeqCst), 2);
        // The ten found by both wordings lead, and no ruling is listed twice.
        assert!(ids[0].ends_with("=030") && ids[9].ends_with("=039") && ids[10].ends_with("=000"));
        assert_eq!(ids.iter().collect::<HashSet<_>>().len(), 60);

        let past = params(json!({"any_of": ["alma"], "page": 9}));
        let past = search(&past, &site, &store, &settings).await.unwrap();
        assert!(past.rulings.is_empty() && !past.has_more);
    }

    #[tokio::test]
    async fn a_failing_wording_or_too_many_of_them_fail_the_call() {
        let (site, settings, requests) = fake_site().await;
        let store = store().await;
        let error = |call: Value| async {
            let call = params(call);
            let error = search(&call, &site, &store, &settings).await;
            error.unwrap_err().to_string()
        };
        assert!(
            error(json!({"any_of": ["alma", "szilva"]}))
                .await
                .contains("`szilva` failed")
        );
        let many: Vec<String> = (0..11).map(|n| format!("szó{n}")).collect();
        assert!(
            error(json!({ "any_of": many }))
                .await
                .contains("at most 10")
        );
        assert!(error(json!({"any_of": [" "]})).await.contains("only empty"));
        assert_eq!(requests.load(Ordering::SeqCst), 2);
    }
}
