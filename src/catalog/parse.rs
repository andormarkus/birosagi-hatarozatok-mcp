//! Reads the drop-down and suggestion values embedded in the search page.

use anyhow::ensure;
use regex::Regex;
use scraper::{Html, Selector};
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

static COMMON_LAW: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"gyakoriJogszabalyok\.push\(\{ "label": "(.*?)", "id": '(.*?)', "rovidites": "(.*?)" \}\);"#)
        .expect("valid pattern")
});
static SUGGESTION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(itelkezesiGyakorlatok|erintettKozigazgatasiSzervek|befejezesiModok)\.push\('(.*)'\);",
    )
    .expect("valid pattern")
});

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Law {
    pub label: String,
    pub id: String,
    pub abbreviation: String,
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Catalog {
    pub courts: Vec<String>,
    pub case_types: Vec<String>,
    pub subjects: Vec<String>,
    pub legal_areas: Vec<String>,
    pub divisions: Vec<String>,
    pub ruling_types: Vec<String>,
    pub categories: Vec<String>,
    pub sorts: Vec<String>,
    pub laws: Vec<Law>,
    pub authorities: Vec<String>,
    pub outcomes: Vec<String>,
    pub case_law: Vec<String>,
}

impl Catalog {
    pub fn parse(page: &str) -> anyhow::Result<Self> {
        let document = Html::parse_document(page);
        let mut catalog = Self {
            courts: Self::options(&document, "MeghozoBirosag"),
            case_types: Self::options(&document, "Ugycsoport"),
            subjects: Self::options(&document, "HierarchikusPertargy"),
            legal_areas: Self::options(&document, "JogTerulet"),
            divisions: Self::options(&document, "Kollegium"),
            ruling_types: Self::options(&document, "HatarozatFajta"),
            categories: Self::options(&document, "HatarozatTipus"),
            sorts: Self::options(&document, "Rendezes"),
            ..Self::default()
        };
        catalog.laws = COMMON_LAW
            .captures_iter(page)
            .map(|law| Law {
                label: law[1].to_string(),
                id: law[2].to_string(),
                abbreviation: law[3].to_string(),
            })
            .collect();
        for suggestion in SUGGESTION.captures_iter(page) {
            let list = match &suggestion[1] {
                "itelkezesiGyakorlatok" => &mut catalog.case_law,
                "erintettKozigazgatasiSzervek" => &mut catalog.authorities,
                _ => &mut catalog.outcomes,
            };
            list.push(suggestion[2].to_string());
        }
        ensure!(
            catalog.sizes().iter().all(|(_, size)| *size > 0),
            "the search page lacks some value lists: {:?}",
            catalog.sizes()
        );
        Ok(catalog)
    }

    pub fn sizes(&self) -> [(&'static str, usize); 12] {
        [
            ("courts", self.courts.len()),
            ("case_types", self.case_types.len()),
            ("subjects", self.subjects.len()),
            ("legal_areas", self.legal_areas.len()),
            ("divisions", self.divisions.len()),
            ("ruling_types", self.ruling_types.len()),
            ("categories", self.categories.len()),
            ("sorts", self.sorts.len()),
            ("laws", self.laws.len()),
            ("authorities", self.authorities.len()),
            ("outcomes", self.outcomes.len()),
            ("case_law", self.case_law.len()),
        ]
    }

    fn options(document: &Html, field: &str) -> Vec<String> {
        let selector = Selector::parse(&format!(r#"select[data-filter-field="{field}"] option"#))
            .expect("valid selector");
        document
            .select(&selector)
            .filter_map(|option| option.value().attr("value"))
            .filter(|value| !value.is_empty())
            .map(String::from)
            .collect()
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn fixture() -> Catalog {
        Catalog::parse(include_str!("../../tests/fixtures/page.html")).unwrap()
    }

    #[test]
    fn options_are_entity_decoded() {
        let catalog = fixture();
        assert_eq!(catalog.courts[0], "Kúria");
        assert!(
            catalog
                .subjects
                .contains(&"Adóügyek/Helyi adók".to_string())
        );
        assert_eq!(catalog.sorts.len(), 5);
    }

    #[test]
    fn script_lists_are_read() {
        let catalog = fixture();
        assert!(catalog.laws.iter().any(|law| law.abbreviation == "Ptk"));
        assert!(catalog.case_law.contains(&"BH.2008.1".to_string()));
        assert!(!catalog.authorities.is_empty() && !catalog.outcomes.is_empty());
    }

    #[test]
    fn a_page_without_lists_is_rejected() {
        assert!(Catalog::parse("<html></html>").is_err());
    }
}
