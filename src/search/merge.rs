//! `any_of`: one search per wording, merged into a single list in a fixed order.

use crate::search::response::{SiteAnswer, SiteRuling};
use serde::Serialize;
use std::cmp::Reverse;
use std::collections::{BTreeMap, HashSet};
use std::sync::Arc;

/// The site's largest page; only this many hits of a wording take part.
pub const HITS_PER_WORDING: u32 = 100;

#[derive(Debug, PartialEq, Serialize)]
pub struct WordingTotal {
    pub words: String,
    pub total: u32,
}

/// Wordings trimmed to single spaces, without empty ones and repeats.
pub fn wordings(any_of: &[String]) -> Vec<String> {
    let mut seen = HashSet::new();
    any_of
        .iter()
        .map(|words| words.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|words| !words.is_empty() && seen.insert(words.to_lowercase()))
        .collect()
}

/// Most wordings matched first, then the latest publication, then the site's ID.
pub fn merge(answers: &[Arc<SiteAnswer>]) -> Vec<SiteRuling> {
    let mut found: BTreeMap<String, (usize, &SiteRuling)> = BTreeMap::new();
    for answer in answers {
        let mut seen = HashSet::new();
        for ruling in answer.list.iter().flatten() {
            let key = ruling.key();
            if seen.insert(key.clone()) {
                found.entry(key).or_insert((0, ruling)).0 += 1;
            }
        }
    }
    let mut ranked: Vec<(usize, &SiteRuling)> = found.into_values().collect();
    // The sort is stable and the map is ordered by ID, which settles ties.
    ranked.sort_by_key(|(matched, ruling)| {
        (
            Reverse(*matched),
            Reverse(ruling.indexeles_ideje.as_deref()),
        )
    });
    ranked
        .into_iter()
        .map(|(_, ruling)| ruling.clone())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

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
        merge(answers).iter().map(SiteRuling::key).collect()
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
}
