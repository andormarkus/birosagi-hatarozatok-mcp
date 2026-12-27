//! Matching what Claude wrote against the site's exact spellings.

use std::collections::HashSet;

/// The trimmed text, `None` if nothing is left.
pub fn filled(value: &Option<String>) -> Option<&str> {
    value
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
}

pub fn single_spaces(value: &str) -> String {
    value.split_whitespace().collect::<Vec<_>>().join(" ")
}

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
    single_spaces(&lower)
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

/// The site's spelling, if only one matches or one is written just like that.
pub fn unique<'a>(values: &'a [String], wanted: &str) -> Option<&'a str> {
    let found = spellings(values, wanted);
    match found[..] {
        [only] => Some(only),
        _ => found.into_iter().find(|value| *value == wanted),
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

/// The closest values as the end of a message.
pub fn suggest(values: &[String], wanted: &str, limit: usize) -> String {
    format!("Closest: {}", closest(values, wanted, limit).join(" | "))
}

fn closest<'a>(values: &'a [String], wanted: &str, limit: usize) -> Vec<&'a str> {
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
mod tests;
