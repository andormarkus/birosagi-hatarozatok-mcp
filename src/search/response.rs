//! The site's search answer and the trimmed form Claude gets.

use crate::search::cited::CitedLaws;
use crate::search::merge::WordingTotal;
use crate::site::Site;
use anyhow::bail;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

static BREAK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)<\s*/?\s*br\s*/?\s*>").expect("valid pattern"));
static MARK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)</?strong>|Ⓝ").expect("valid pattern"));

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct SiteAnswer {
    pub azonosito_format_not_valid: bool,
    pub list: Option<Vec<SiteRuling>>,
    pub count: u32,
    pub success: bool,
    pub message: Option<String>,
}

impl SiteAnswer {
    /// The site reports failures inside a successful response.
    pub fn check(&self) -> anyhow::Result<()> {
        if self.azonosito_format_not_valid {
            bail!(
                "The site rejects this case number's format. Write it like `Kfv.35187/2017/8`, or \
                 search it with `text`."
            );
        }
        if !self.success {
            bail!(
                "The court website refused the search: {}",
                self.message.as_deref().unwrap_or("no reason given")
            );
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct SiteRuling {
    pub azonosito: Option<String>,
    pub meghozo_birosag: Option<String>,
    pub kollegium: Option<String>,
    pub jog_terulet: Option<String>,
    pub kapcsolodo_hatarozatok: Option<Vec<SiteRelated>>,
    pub jogszabalyhelyek: Option<String>,
    pub hatarozat_eve: Option<u16>,
    pub szoveg: Option<String>,
    pub rezume: Option<String>,
    pub rezume_szoveg_kornyezet: Option<String>,
    pub egyedi_azonosito: Option<String>,
    pub nem_hivatkozhato_szoveg: Option<String>,
    pub index_id: Option<String>,
    pub indexeles_ideje: Option<String>,
}

impl SiteRuling {
    /// What makes two hits the same ruling.
    pub fn key(&self) -> String {
        match &self.index_id {
            Some(id) => id.clone(),
            None => format!("{:?} {:?}", self.azonosito, self.meghozo_birosag),
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct SiteRelated {
    pub kapcsolodo_ugyszam: Option<String>,
    pub kapcsolodo_birosag: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct Ruling {
    #[serde(skip_serializing_if = "String::is_empty")]
    pub case_number: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub court: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub division: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub legal_area: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub year: Option<u16>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub unique_id: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub principle: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub snippet: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub related_rulings: Vec<String>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub non_citable_note: String,
    #[serde(skip_serializing_if = "CitedLaws::is_empty")]
    pub laws: CitedLaws,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub pdf_url: String,
}

#[derive(Debug, Serialize)]
pub struct SearchResult {
    pub total: u32,
    pub total_is_capped: bool,
    pub page: u32,
    pub has_more: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub wordings: Vec<WordingTotal>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub hints: Vec<String>,
    pub rulings: Vec<Ruling>,
}

impl Ruling {
    pub fn new(found: SiteRuling, site: &Site, with_laws: bool) -> Self {
        // Court and case number go back to the site exactly as it sent them.
        let id = found.index_id.unwrap_or_default();
        let case_number = found.azonosito.unwrap_or_default();
        let court = found.meghozo_birosag.unwrap_or_default();
        let pdf_url = if id.is_empty() {
            String::new()
        } else {
            site.pdf_url(&id, &court, &case_number)
        };
        let snippet = Self::clean(found.szoveg);
        Self {
            pdf_url,
            case_number,
            court,
            division: Self::clean(found.kollegium),
            legal_area: Self::clean(found.jog_terulet),
            year: found.hatarozat_eve,
            unique_id: Self::clean(found.egyedi_azonosito),
            principle: Self::clean(found.rezume),
            snippet: if snippet.is_empty() {
                Self::clean(found.rezume_szoveg_kornyezet)
            } else {
                snippet
            },
            related_rulings: found
                .kapcsolodo_hatarozatok
                .into_iter()
                .flatten()
                .map(Self::related)
                .filter(|related| !related.is_empty())
                .collect(),
            non_citable_note: Self::clean(found.nem_hivatkozhato_szoveg),
            laws: if with_laws {
                Self::laws(found.jogszabalyhelyek)
            } else {
                CitedLaws::default()
            },
        }
    }

    fn clean(value: Option<String>) -> String {
        let value = value.unwrap_or_default();
        let value = BREAK.replace_all(&value, " ");
        let value = MARK.replace_all(&value, "");
        value.split_whitespace().collect::<Vec<_>>().join(" ")
    }

    fn related(related: SiteRelated) -> String {
        let number = Self::clean(related.kapcsolodo_ugyszam);
        match Self::clean(related.kapcsolodo_birosag) {
            court if court.is_empty() || number.is_empty() => number,
            court => format!("{number} ({court})"),
        }
    }

    fn laws(value: Option<String>) -> CitedLaws {
        let value = Self::clean(value);
        CitedLaws::new(
            value
                .split(';')
                .map(str::trim)
                .filter(|law| !law.is_empty()),
        )
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::config::Settings;

    pub fn answer() -> SiteAnswer {
        serde_json::from_str(include_str!("../../tests/fixtures/search.json")).unwrap()
    }

    #[test]
    fn markup_and_line_breaks_are_removed() {
        let site = Site::new(&Settings::default()).unwrap();
        let ruling = Ruling::new(answer().list.unwrap().remove(0), &site, true);
        assert!(ruling.snippet.contains("sérelemdíj kötelezését. [4] Az"));
        assert!(!ruling.snippet.contains('<') && !ruling.principle.ends_with('\n'));
        let laws = serde_json::to_string(&ruling.laws).unwrap();
        assert!(
            laws.contains(r#"perrendtartásról":["407. § (1) - 2022-04-11","427. § (1)"#)
                && !laws.contains("br>")
        );
        assert!(ruling.pdf_url.contains("birosagName=K%C3%BAria"));
        assert!(!serde_json::to_string(&ruling).unwrap().contains("\"id\""));
    }

    #[test]
    fn empty_fields_are_left_out() {
        let site = Site::new(&Settings::default()).unwrap();
        let ruling = Ruling::new(SiteRuling::default(), &site, false);
        assert_eq!(serde_json::to_string(&ruling).unwrap(), "{}");
    }
}
