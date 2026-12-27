//! Matching what Claude wrote against the site's exact spellings.

use std::collections::HashSet;

/// Lower case, no accents, single spaces.
pub fn fold(value: &str) -> String {
    let lower: String = value
        .to_lowercase()
        .chars()
        .map(|c| match c {
            'á' => 'a',
            'é' => 'e',
            'í' => 'i',
            'ó' | 'ö' | 'ő' => 'o',
            'ú' | 'ü' | 'ű' => 'u',
            other => other,
        })
        .collect();
    lower.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// An abbreviation without dots, brackets and word order: `régi Ptk.` is `Ptk (régi)`.
pub fn abbreviation_key(value: &str) -> String {
    let folded = fold(&value.replace(['.', '(', ')'], " "));
    let mut words: Vec<&str> = folded.split(' ').collect();
    words.sort_unstable();
    words.join(" ")
}

/// Every value that differs from the wanted one only in case, accents or spaces.
pub fn spellings<'a>(values: &'a [String], wanted: &str) -> Vec<&'a str> {
    let wanted = fold(wanted);
    let mut found: Vec<&str> = Vec::new();
    for value in values {
        if fold(value) == wanted && !found.contains(&value.as_str()) {
            found.push(value);
        }
    }
    found
}

/// The site's spelling, if exactly one value matches.
pub fn unique<'a>(values: &'a [String], wanted: &str) -> Option<&'a str> {
    if let Some(value) = values.iter().find(|value| *value == wanted) {
        return Some(value);
    }
    let wanted = fold(wanted);
    let mut matches = values.iter().filter(|value| fold(value) == wanted);
    match (matches.next(), matches.next()) {
        (Some(value), None) => Some(value),
        _ => None,
    }
}

/// Values containing the query, best first.
pub fn search<'a>(values: &'a [String], query: &str) -> Vec<&'a str> {
    let query = fold(query);
    let mut found: Vec<(u8, &str)> = values
        .iter()
        .filter_map(|value| {
            let folded = fold(value);
            let rank = match () {
                () if folded == query => 0,
                () if folded.starts_with(&query) => 1,
                () if folded.contains(&query) => 2,
                () => return None,
            };
            Some((rank, value.as_str()))
        })
        .collect();
    found.sort_by_key(|(rank, _)| *rank);
    found.into_iter().map(|(_, value)| value).collect()
}

pub fn closest<'a>(values: &'a [String], wanted: &str, limit: usize) -> Vec<&'a str> {
    let mut found = search(values, wanted);
    if found.is_empty() {
        let wanted = fold(wanted);
        let mut scored: Vec<(f64, &str)> = values
            .iter()
            .map(|value| (strsim::jaro_winkler(&wanted, &fold(value)), value.as_str()))
            .collect();
        scored.sort_by(|a, b| b.0.total_cmp(&a.0));
        found = scored.into_iter().map(|(_, value)| value).collect();
    }
    let mut seen = HashSet::new();
    found.retain(|value| seen.insert(fold(value)));
    found.truncate(limit);
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn courts() -> Vec<String> {
        [
            "Kúria",
            "Budapest Környéki Törvényszék",
            "Budapesti II. és III. Kerületi Bíróság",
            "Győri Törvényszék ",
        ]
        .map(String::from)
        .to_vec()
    }

    #[test]
    fn case_accents_and_spaces_are_ignored() {
        assert_eq!(unique(&courts(), " kuria"), Some("Kúria"));
        assert_eq!(
            unique(&courts(), "gyori   torvenyszek"),
            Some("Győri Törvényszék ")
        );
    }

    #[test]
    fn several_matches_are_not_unique() {
        assert_eq!(unique(&courts(), "Budapest"), None);
        assert_eq!(closest(&courts(), "Budapest", 5).len(), 2);
    }

    #[test]
    fn near_identical_spellings_count_once_among_the_closest() {
        let values = ["Járási Hivatal", "járási hivatal ", "Járási Ügyészség"].map(String::from);
        assert_eq!(spellings(&values, "jarasi hivatal").len(), 2);
        assert_eq!(
            closest(&values, "járási", 5),
            ["Járási Hivatal", "Járási Ügyészség"]
        );
    }

    #[test]
    fn typos_get_close_values() {
        assert_eq!(closest(&courts(), "Kurai", 1), ["Kúria"]);
    }
}
