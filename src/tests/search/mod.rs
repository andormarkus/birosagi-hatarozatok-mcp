mod cited;
mod law;
mod merge;
mod params;
mod response;

use crate::catalog::Catalog;
use crate::config::Settings;
use crate::search::hints::Hints;
use crate::search::merge::WordingTotal;
use crate::search::params::SearchParams;
use crate::search::request::SearchRequest;
use crate::search::response::{SearchResult, SiteAnswer};
use crate::search::{search, single_result};
use crate::site::Site;
use crate::tests::fixtures::{answer, catalog, site};
use axum::{Json, Router, extract::State, routing::post};
use serde_json::{Value, json};
use std::collections::HashSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

fn params(value: Value) -> SearchParams {
    serde_json::from_value(value).unwrap()
}

fn body(value: Value) -> anyhow::Result<Value> {
    let request = SearchRequest::build(&params(value), Some(&catalog()), &Settings::default())?;
    Ok(serde_json::to_value(request)?)
}

fn error(value: Value) -> String {
    body(value).unwrap_err().to_string()
}

#[test]
fn a_plain_call_sends_only_the_fixed_fields() {
    assert_eq!(
        body(json!({})).unwrap(),
        json!({
            "NemHivatkozhato": "nem", "Rendezes": "IndexelesIdejeCsokkeno",
            "ResultCount": 25, "ResultStartIndex": 0
        })
    );
}

#[test]
fn a_full_call_is_translated() {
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
        body(call).unwrap(),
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

#[test]
fn a_case_number_searches_all_rulings() {
    let body = body(json!({"case_number": "Kfv.35187/2017/8"})).unwrap();
    assert_eq!(body["NemHivatkozhato"], "igen");
}

#[test]
fn mistakes_say_how_to_fix_them() {
    let court = error(json!({"court": "Budapest"}));
    assert!(court.contains("Budapest Környéki Törvényszék"), "{court}");
    assert!(error(json!({"case_number": "Kfv.35187/2017"})).contains("last part is required"));
    assert!(error(json!({"year_from": 2020, "year_to": 2015})).contains("Swap"));
    assert_eq!(
        body(json!({"page": 400})).unwrap()["ResultStartIndex"],
        9975
    );
    assert!(error(json!({"page": 401})).contains("10000"));
    assert!(serde_json::from_value::<SearchParams>(json!({"nincs": 1})).is_err());
}

fn respond(params: &SearchParams, answer: SiteAnswer, catalog: &Catalog) -> SearchResult {
    let settings = Settings::default();
    let request = SearchRequest::build(params, Some(catalog), &settings).unwrap();
    let hints = Hints {
        params,
        request: &request,
        catalog: Some(catalog),
        settings: &settings,
    };
    single_result(&answer, &hints, &site())
}

#[test]
fn empty_results_give_advice() {
    let params = params(json!({
        "text": [{"words": "berleti dij"}], "outcome": "helybenhag",
        "subject": "Adóügyek/Helyi adók"
    }));
    let hints = respond(&params, nothing(), &catalog()).hints.join("\n");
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

#[test]
fn a_single_filter_without_hits_still_gets_a_hint() {
    let catalog = catalog();
    for call in [
        json!({"eu_law": "GDPR"}),
        json!({"text": [{"words": "sérelemdíj"}]}),
        json!({"year_from": 1988}),
        json!({}),
    ] {
        let result = respond(&params(call.clone()), nothing(), &catalog);
        assert!(!result.hints.is_empty(), "{call}");
    }
}

#[test]
fn spellings_the_site_counts_apart_are_named() {
    let mut catalog = catalog();
    catalog.authorities = ["Járási Hivatal", "járási hivatal", "Járási  Hivatal "]
        .map(String::from)
        .to_vec();
    let sent = |value: &str| {
        let call = params(json!({ "authority": value }));
        SearchRequest::build(&call, Some(&catalog), &Settings::default())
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
    let hints = respond(&call, found, &catalog).hints.join("\n");
    assert!(
        hints.contains(r#""Járási Hivatal" | "Járási  Hivatal ""#),
        "{hints}"
    );
}

fn hints_for(call: Value, count: u32) -> Vec<String> {
    let mut found = answer();
    found.count = count;
    respond(&params(call), found, &catalog()).hints
}

#[test]
fn hints_appear_only_when_they_apply() {
    let narrow = json!({
        "text": [{"words": "szó", "match": "exact"}], "division": "polgári",
        "subject": "Adóügyek/Helyi adók"
    });
    let hints = hints_for(narrow.clone(), 60);
    assert_eq!(hints.len(), 3, "{hints:?}");
    assert!(hints[0].contains("try `any_of`"));
    assert!(hints[1].starts_with("2 more page(s)"));
    assert!(hints[2].contains("`adjacent` and `exact`"));

    let division = hints_for(json!({"division": "polgári"}), 3);
    assert_eq!(division.len(), 1);
    assert!(division[0].contains("prefer `legal_area`"));

    let mut second = narrow;
    second["page"] = json!(2);
    let hints = hints_for(second, 60);
    assert_eq!(hints, ["1 more page(s) of results: read them with `page`."]);

    assert!(hints_for(json!({}), 3).is_empty());
    for call in [
        json!({"case_number": "Kfv.35187/2017/8", "division": "polgári"}),
        json!({"unique_id": "K-KJ-2022", "text": [{"words": "szó", "match": "exact"}]}),
    ] {
        assert!(hints_for(call, 60).is_empty());
    }
}

#[test]
fn empty_wordings_are_named_before_more_pages() {
    let wordings: Vec<WordingTotal> = [("egy", 0), ("kettő", 40), ("három", 0)]
        .into_iter()
        .map(|(words, total)| WordingTotal {
            words: words.into(),
            total,
        })
        .collect();
    let catalog = catalog();
    let hints = |call: Value, total| {
        let params = params(call);
        let settings = Settings::default();
        let request = SearchRequest::build(&params, Some(&catalog), &settings).unwrap();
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

#[test]
fn a_capped_total_is_reported_and_laws_are_added_on_request() {
    let mut capped = answer();
    capped.count = 10_000;
    let catalog = catalog();
    let result = respond(&params(json!({"include_laws": true})), capped, &catalog);
    assert!(result.total_is_capped && result.has_more);
    assert!(result.rulings.iter().all(|ruling| !ruling.laws.is_empty()));

    let result = respond(&params(json!({"page": 400})), answer(), &catalog);
    assert!(!result.has_more && result.rulings[0].laws.is_empty());
}

#[tokio::test]
#[ignore = "asks the real site"]
async fn live_search_finds_rulings() {
    let settings = Settings::default();
    let site = Site::new(&settings).unwrap();
    let params = params(json!({"text": [{"words": "sérelemdíj"}], "court": "Kúria"}));
    let result = search(&params, &site, Some(&catalog()), &settings)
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
    let mut ids = Vec::new();
    for page in 1..=3 {
        let call = params(json!({"any_of": ["alma", "körte", " Alma "], "page": page}));
        let result = search(&call, &site, None, &settings).await.unwrap();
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
    let past = search(&past, &site, None, &settings).await.unwrap();
    assert!(past.rulings.is_empty() && !past.has_more);
}

#[tokio::test]
async fn a_failing_wording_or_too_many_of_them_fail_the_call() {
    let (site, settings, requests) = fake_site().await;
    let error = |call: Value| async {
        let call = params(call);
        let error = search(&call, &site, None, &settings).await;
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

#[test]
fn values_are_needed_only_by_filters_that_use_them() {
    for call in [
        json!({"text": [{"words": "kaució"}], "year_from": 2020, "legal_area": "polgári jog"}),
        json!({"any_of": ["kaució"], "case_number": "Kfv.35187/2017/8"}),
    ] {
        assert!(!params(call.clone()).uses_catalog(), "{call}");
        SearchRequest::build(&params(call), None, &Settings::default()).unwrap();
    }
    for call in [
        json!({"court": "Kúria"}),
        json!({"laws": [{"law": "Ptk"}]}),
        json!({"outcome": "helybenhagyás"}),
    ] {
        assert!(params(call.clone()).uses_catalog(), "{call}");
    }
    let without = SearchRequest::build(
        &params(json!({"court": "Kúria"})),
        None,
        &Settings::default(),
    );
    let error = without.unwrap_err().to_string();
    assert!(error.contains("could not be loaded"), "{error}");
}
