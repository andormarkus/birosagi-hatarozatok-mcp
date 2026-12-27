//! The laws a ruling cites, grouped by law in an order that doesn't depend on the site's.

use regex::Regex;
use serde::{Serialize, Serializer};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

/// Law, then its section: `… 6:519. § (1)`, `… 86/E. §` or `… IX. cikk (1)`.
static SECTION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"^(.+)\s+((?:(?:\d+:)?\d+(?:[-–]\d+)?(?:/[\p{L}\d]+)*\.?\s*§(?:[\s(].*)?",
        r"|(?:\d+|[IVXLCDM]+|\p{Lu})\.\s*[Cc]ikk.*))$"
    ))
    .expect("valid pattern")
});
static DATED_LAW: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^([^§]+) (- \d{4}-\d{2}-\d{2})$").expect("valid pattern"));
static ARTICLE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^([IVX]+)(\.\s*[Cc]ikk.*)$").expect("valid pattern"));

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Chunk {
    Number(u64),
    Words(String),
}

/// Text in natural order: numbers compare as numbers, the text itself breaks ties.
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Natural {
    key: Vec<Chunk>,
    text: String,
}

impl Natural {
    fn new(text: &str) -> Self {
        let mut key = Vec::new();
        let mut rest = text;
        // Articles of the Fundamental Law are numbered in Roman numerals.
        if let Some(article) = ARTICLE.captures(text) {
            key.push(Chunk::Number(Self::roman(&article[1])));
            rest = article.get(2).map_or("", |tail| tail.as_str());
        }
        while let Some(first) = rest.chars().next() {
            let digits = first.is_ascii_digit();
            let end = rest
                .find(|c: char| c.is_ascii_digit() != digits)
                .unwrap_or(rest.len());
            let (chunk, tail) = rest.split_at(end);
            key.push(match chunk.parse() {
                Ok(number) if digits => Chunk::Number(number),
                _ => Chunk::Words(chunk.to_string()),
            });
            rest = tail;
        }
        Self {
            key,
            text: text.to_string(),
        }
    }

    fn roman(numeral: &str) -> u64 {
        let digits: Vec<u64> = numeral
            .chars()
            .map(|c| match c {
                'I' => 1,
                'V' => 5,
                _ => 10,
            })
            .collect();
        let mut total = 0;
        for (at, digit) in digits.iter().enumerate() {
            if digits.get(at + 1).is_some_and(|next| next > digit) {
                total -= *digit as i64;
            } else {
                total += *digit as i64;
            }
        }
        total.unsigned_abs()
    }
}

/// An empty section stands for the law cited as a whole.
#[derive(Debug, Default)]
pub struct CitedLaws(BTreeMap<Natural, BTreeSet<Natural>>);

impl CitedLaws {
    pub fn new<'a>(entries: impl IntoIterator<Item = &'a str>) -> Self {
        let mut laws = Self::default();
        for entry in entries {
            let split = SECTION
                .captures(entry)
                .or_else(|| DATED_LAW.captures(entry));
            let (law, section) = match &split {
                Some(found) => (
                    found.get(1).map_or(entry, |law| law.as_str()),
                    found.get(2).map_or("", |section| section.as_str()),
                ),
                None => (entry, ""),
            };
            laws.0
                .entry(Natural::new(law))
                .or_default()
                .insert(Natural::new(section));
        }
        laws
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    fn groups(&self) -> impl Iterator<Item = (&str, Vec<&str>)> {
        self.0.iter().map(|(law, sections)| {
            let whole_only = sections.len() == 1 && sections.iter().all(|s| s.text.is_empty());
            let sections = if whole_only {
                Vec::new()
            } else {
                sections.iter().map(|s| s.text.as_str()).collect()
            };
            (law.text.as_str(), sections)
        })
    }
}

impl Serialize for CitedLaws {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_map(self.groups())
    }
}

#[cfg(test)]
mod tests;
