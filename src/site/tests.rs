use super::*;

/// A client for the real address; tests with it send nothing.
pub fn site() -> Site {
    Site::new(&Settings::default()).unwrap()
}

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
    assert_eq!(
        site().pdf_url("ab-1", "Győri Törvényszék", "P.1/2023/4&x"),
        "https://eakta.birosag.hu/anonimizalt-hatarozat-pdf/?birosagName=Gy%C5%91ri%20T%C3%B6rv%C3%A9nysz%C3%A9k\
         &ugyszam=P.1%2F2023%2F4%26x&azonosito=ab-1"
    );
}
