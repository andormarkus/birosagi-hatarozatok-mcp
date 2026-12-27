use crate::search::merge::{merge, wordings};
use crate::search::response::{SiteAnswer, SiteRuling};
use std::sync::Arc;

fn answer(rulings: &[(&str, &str)]) -> Arc<SiteAnswer> {
    let list = rulings
        .iter()
        .map(|(id, published)| SiteRuling {
            index_id: Some(id.to_string()),
            indexeles_ideje: Some(published.to_string()),
            ..SiteRuling::default()
        })
        .collect();
    Arc::new(SiteAnswer {
        list: Some(list),
        ..SiteAnswer::default()
    })
}

fn ids(answers: &[Arc<SiteAnswer>]) -> Vec<String> {
    merge(answers).iter().map(|ruling| ruling.key()).collect()
}

#[test]
fn matches_then_publication_then_id_decide_the_order() {
    let first = answer(&[("old", "2020"), ("both", "2019"), ("b", "2024")]);
    let second = answer(&[
        ("a", "2024"),
        ("both", "2019"),
        ("new", "2025"),
        ("a", "2024"),
    ]);
    let expected = ["both", "new", "a", "b", "old"];
    assert_eq!(ids(&[first.clone(), second.clone()]), expected);
    assert_eq!(ids(&[second, first]), expected);
}

#[test]
fn empty_and_repeated_wordings_are_dropped() {
    let given = ["  egy  kettő ", "", "Egy Kettő", "három", "   "].map(String::from);
    assert_eq!(wordings(&given), ["egy kettő", "három"]);
}
