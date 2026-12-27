//! `any_of`: one search per wording, merged into a single list in a fixed order.

use crate::catalog::matching::single_spaces;
use crate::search::response::{SiteAnswer, SiteRuling};
use serde::Serialize;
use std::cmp::Reverse;
use std::collections::{BTreeMap, HashSet};
use std::sync::Arc;

/// How many hits of each wording take part: the most the site gives at once.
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
        .map(|words| single_spaces(words))
        .filter(|words| !words.is_empty() && seen.insert(words.to_lowercase()))
        .collect()
}

/// Most wordings matched first, then the latest publication, then the site's ID.
pub fn merge(answers: &[Arc<SiteAnswer>]) -> Vec<&SiteRuling> {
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
    ranked.into_iter().map(|(_, ruling)| ruling).collect()
}

#[cfg(test)]
mod tests;
