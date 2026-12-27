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
mod tests {
    use super::*;

    const ENTRIES: [&str; 20] = [
        "2013. évi V. törvény a Polgári Törvénykönyvről 6:1000. §",
        "2013. évi V. törvény a Polgári Törvénykönyvről 2:52. §",
        "2013. évi V. törvény a Polgári Törvénykönyvről 6:142. §",
        "2013. évi V. törvény a Polgári Törvénykönyvről 2:51. §",
        "2013. évi V. törvény a Polgári Törvénykönyvről 6:519. § (10)",
        "2013. évi V. törvény a Polgári Törvénykönyvről 6:519. § (2) - 2025-04-15",
        "(2011. április 25.) Magyarország Alaptörvénye XXIV. cikk (1)",
        "(2011. április 25.) Magyarország Alaptörvénye IX. cikk (1) - 2022-04-11",
        "(2011. április 25.) Magyarország Alaptörvénye B. cikk (1)",
        "1952. évi III. törvény 339/B. §",
        "1952. évi III. törvény 86/E. §",
        "1952. évi III. törvény 87. §",
        "1952. évi III. törvény 86. §",
        "2004. cxl. törvény. 44. § 1a",
        "74/2020. Kormányrendelet 41. § (1)",
        "2018. évi CXXXIII. törvény",
        "2017. évi I. törvény - 2019-01-01",
        "1993. évi XCIII. törvény",
        "1993. évi XCIII. törvény 54. §",
        "valami, ami nem bontható 5. §-a",
    ];

    fn rebuilt(laws: &CitedLaws) -> BTreeSet<String> {
        laws.groups()
            .flat_map(|(law, sections)| match sections[..] {
                [] => vec![law.to_string()],
                _ => sections
                    .iter()
                    .map(|section| format!("{law} {section}").trim_end().to_string())
                    .collect(),
            })
            .collect()
    }

    #[test]
    fn every_entry_can_be_rebuilt() {
        let original: BTreeSet<String> = ENTRIES.map(String::from).into();
        assert_eq!(rebuilt(&CitedLaws::new(ENTRIES)), original);
    }

    #[test]
    fn sections_are_grouped_in_natural_order() {
        let json = serde_json::to_string(&CitedLaws::new(ENTRIES)).unwrap();
        for group in [
            r#""2013. évi V. törvény a Polgári Törvénykönyvről":["2:51. §","2:52. §","6:142. §","6:519. § (2) - 2025-04-15","6:519. § (10)","6:1000. §"]"#,
            r#""1952. évi III. törvény":["86. §","86/E. §","87. §","339/B. §"]"#,
            r#""(2011. április 25.) Magyarország Alaptörvénye":["IX. cikk (1) - 2022-04-11","XXIV. cikk (1)","B. cikk (1)"]"#,
            r#""2004. cxl. törvény.":["44. § 1a"]"#,
            r#""74/2020. Kormányrendelet":["41. § (1)"]"#,
            r#""2018. évi CXXXIII. törvény":[]"#,
            r#""2017. évi I. törvény":["- 2019-01-01"]"#,
            r#""1993. évi XCIII. törvény":["","54. §"]"#,
            r#""valami, ami nem bontható 5. §-a":[]"#,
        ] {
            assert!(json.contains(group), "{group} not in {json}");
        }
    }

    #[test]
    fn the_input_order_and_repeats_change_nothing() {
        let expected = serde_json::to_string(&CitedLaws::new(ENTRIES)).unwrap();
        // 7 and 20 share no factor, so this visits every entry in another order.
        let shuffled = (0..ENTRIES.len() * 2).map(|at| ENTRIES[at * 7 % ENTRIES.len()]);
        for input in [
            shuffled.collect::<Vec<_>>(),
            ENTRIES.into_iter().rev().collect(),
        ] {
            assert_eq!(
                serde_json::to_string(&CitedLaws::new(input)).unwrap(),
                expected
            );
        }
    }
}
