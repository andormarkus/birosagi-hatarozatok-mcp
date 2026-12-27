//! Turns a cited law into what the site searches for: its internal ID or a text reference.

use crate::catalog::{Catalog, Law, matching};
use crate::search::params::LawReference;
use anyhow::{Context, bail, ensure};
use regex::Regex;
use serde::Serialize;
use std::sync::LazyLock;

static ACT: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"^(\d{4})\.\s*évi\.?\s+([ivxlcdm]+)\.\s*(?:törvény|tv\.)"));
static LAW_DECREE: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r"^(\d{4})\.\s*évi\.?\s+(\d+)\.\s*(?:törvényerejű\s+rendelet|tvr\.?)")
});
static DECREE: LazyLock<Regex> = LazyLock::new(|| {
    pattern(
        r"^(\d+)/(\d{4})\.\s*(?:\([^)]*\)\s*)?(.+?)[\s-]*(rendelet|határozat|utasítás)(?:\s|\.|$)",
    )
});
static DATE: LazyLock<Regex> = LazyLock::new(|| pattern(r"^\d{4}-\d{2}-\d{2}$"));

fn pattern(pattern: &str) -> Regex {
    Regex::new(&format!("(?i){pattern}")).expect("valid pattern")
}

#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "PascalCase")]
pub struct SiteLaw {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gyakori_jogszabaly_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub jogszabaly_hivatkozas: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub jogszabaly_ideje_tol: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub jogszabaly_ideje_ig: Option<String>,
}

/// The kinds of reference the search page can build.
enum Form {
    Constitution(&'static str),
    Statute(String),
}

impl Form {
    fn of(citation: &str) -> Option<Self> {
        if citation.contains("Alaptörvény") {
            return Some(Self::Constitution("alaptörvény"));
        }
        if citation.contains("Alkotmánya") || citation == "Alkotmány" {
            return Some(Self::Constitution("alkotmány"));
        }
        if let Some(act) = ACT.captures(citation) {
            return Some(Self::Statute(format!("{}.{}.törvény", &act[1], &act[2])));
        }
        if let Some(decree) = LAW_DECREE.captures(citation) {
            let (year, number) = (&decree[1], &decree[2]);
            return Some(Self::Statute(format!(
                "{year}.{number}.törvényerejű.rendelet"
            )));
        }
        let decree = DECREE.captures(citation)?;
        let (number, year, kind) = (&decree[1], &decree[2], decree[4].to_lowercase());
        let issuer = decree[3].replace("együttes", "");
        let issuer = issuer
            .split(|c: char| c.is_whitespace() || c == '-' || c == '.')
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join(".");
        let lower = issuer.to_lowercase();
        // Local decrees need the town and district, which a citation doesn't carry reliably.
        if lower.contains("önk") {
            return None;
        }
        Some(Self::Statute(match (lower.as_str(), kind.as_str()) {
            ("korm" | "kormány", "rendelet") => format!("{number}.{year}.kormányrendelet"),
            _ => format!("{number}.{year}.{issuer}.{kind}"),
        }))
    }

    fn text(&self, section: Option<&str>, subsection: Option<&str>) -> String {
        let (base, mark) = match self {
            Self::Constitution(base) => (*base, ""),
            Self::Statute(base) => (base.as_str(), ".§"),
        };
        let mut text = base.to_string();
        if let Some(section) = section {
            text = format!("{text}.{section}{mark}");
        }
        match subsection {
            Some(subsection) => text = format!("{text}.{subsection}"),
            None => text.push('*'),
        }
        text.to_lowercase()
    }
}

impl Catalog {
    pub fn law_reference(&self, reference: &LawReference, limit: usize) -> anyhow::Result<SiteLaw> {
        let section =
            Self::part(reference.section.as_deref()).map(|section| section.replace('/', "."));
        let subsection = Self::part(reference.subsection.as_deref());
        ensure!(
            subsection.is_none() || section.is_some(),
            "`subsection` needs a `section`. Add the section, or remove the subsection."
        );
        let known = self.find_law(&reference.law, limit)?;
        let citation = known.map_or(reference.law.trim(), |law| law.label.as_str());
        let mut site_law = SiteLaw {
            gyakori_jogszabaly_id: None,
            jogszabaly_hivatkozas: None,
            jogszabaly_ideje_tol: Self::date(reference.in_force_from.as_deref())?,
            jogszabaly_ideje_ig: Self::date(reference.in_force_to.as_deref())?,
        };
        // The site ignores the text when an ID is sent, so a section always uses the text form.
        match known {
            Some(law) if section.is_none() => site_law.gyakori_jogszabaly_id = Some(law.id.clone()),
            _ => {
                let form = Form::of(citation).with_context(|| match section {
                    Some(_) => format!(
                        "No section search can be built for `{citation}`. Leave out `section`, or \
                         search its number with `text` instead."
                    ),
                    None => format!(
                        "Unknown law `{citation}`. Use an abbreviation (lookup_filter_values, \
                         filter `law`) or a citation such as `2013. évi V. törvény` or \
                         `12/2001. (I. 31.) Korm. rendelet`."
                    ),
                })?;
                site_law.jogszabaly_hivatkozas =
                    Some(form.text(section.as_deref(), subsection.as_deref()));
            }
        }
        Ok(site_law)
    }

    /// The common law meant, `None` if the citation is not among the common ones.
    fn find_law(&self, wanted: &str, limit: usize) -> anyhow::Result<Option<&Law>> {
        let wanted = matching::fold(wanted);
        ensure!(
            !wanted.is_empty(),
            "`law` is empty. Name the law, e.g. `Ptk`."
        );
        // A citation must match whole words: `2013. évi V. törvény` is not `…évi VI. törvény`.
        let prefix = format!("{wanted} ");
        let key = matching::abbreviation_key(&wanted);
        let tests: [&dyn Fn(&Law) -> bool; 4] = [
            &|law| matching::abbreviation_key(&law.abbreviation) == key,
            &|law| matching::fold(&law.label) == wanted,
            &|law| matching::fold(&law.label).starts_with(&prefix),
            &|law| matching::fold(&law.label).contains(&wanted),
        ];
        for (rank, test) in tests.iter().enumerate() {
            // A citation we don't know must not match inside another law's title.
            if rank == 3 && wanted.starts_with(|c: char| c.is_ascii_digit()) {
                break;
            }
            let found: Vec<&Law> = self.laws.iter().filter(|law| test(law)).collect();
            match found[..] {
                [] => {}
                [law] => return Ok(Some(law)),
                _ => bail!(
                    "`{wanted}` matches {} laws. Use the citation of one: {}",
                    found.len(),
                    found
                        .iter()
                        .take(limit)
                        .map(|law| law.label.as_str())
                        .collect::<Vec<_>>()
                        .join(" | ")
                ),
            }
        }
        Ok(None)
    }

    /// A section or subsection without `§`, brackets, spaces and closing dots.
    fn part(value: Option<&str>) -> Option<String> {
        let value: String = value?
            .chars()
            .filter(|c| !c.is_whitespace() && !"§()".contains(*c))
            .collect();
        let value = value.trim_end_matches('.');
        (!value.is_empty()).then(|| value.to_string())
    }

    fn date(value: Option<&str>) -> anyhow::Result<Option<String>> {
        let Some(value) = value.map(str::trim).filter(|value| !value.is_empty()) else {
            return Ok(None);
        };
        ensure!(
            DATE.is_match(value),
            "`{value}` is not a date. Write it as YYYY-MM-DD."
        );
        Ok(Some(value.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::parse::tests::fixture;

    fn reference(law: &str, section: Option<&str>, subsection: Option<&str>) -> LawReference {
        LawReference {
            law: law.into(),
            section: section.map(String::from),
            subsection: subsection.map(String::from),
            ..LawReference::default()
        }
    }

    fn text(law: &str, section: &str, subsection: Option<&str>) -> String {
        fixture()
            .law_reference(&reference(law, Some(section), subsection), 5)
            .unwrap()
            .jogszabaly_hivatkozas
            .unwrap()
    }

    #[test]
    fn a_whole_common_law_uses_its_id() {
        let law = fixture()
            .law_reference(&reference("ptk", None, None), 5)
            .unwrap();
        assert_eq!(
            law.gyakori_jogszabaly_id.as_deref(),
            Some("e7ff25bb-8663-484e-b183-8804ff480d15")
        );
        assert_eq!(law.jogszabaly_hivatkozas, None);
    }

    #[test]
    fn abbreviations_ignore_dots_brackets_and_word_order() {
        let catalog = fixture();
        let label = |law| {
            catalog
                .find_law(law, 5)
                .unwrap()
                .map(|law| law.abbreviation.as_str())
        };
        for name in ["Ptk.", "ptk"] {
            assert_eq!(label(name), Some("Ptk"), "{name}");
        }
        assert_eq!(label("Btk."), Some("Btk"));
        for name in ["régi Ptk", "regi Ptk.", "Ptk (régi)"] {
            assert_eq!(label(name), Some("Ptk (régi)"), "{name}");
        }
        assert_eq!(label("2013. évi VI. törvény"), None);
        assert_eq!(
            label("2013. évi V. törvény"),
            Some("Ptk"),
            "a citation names one act"
        );
    }

    #[test]
    fn a_section_uses_the_text_form() {
        assert_eq!(text("Ptk", "6:519. §", None), "2013.v.törvény.6:519.§*");
        assert_eq!(
            text("2013. évi V. törvény", "6:519", Some("(1)")),
            "2013.v.törvény.6:519.§.1"
        );
        assert_eq!(text("Alaptörvény", "IX", None), "alaptörvény.ix*");
        assert_eq!(
            text("Alaptörvény", "XXVIII", Some("1")),
            "alaptörvény.xxviii.1"
        );
        assert_eq!(
            text("Csjté", "3", None),
            "1952.23.törvényerejű.rendelet.3.§*"
        );
    }

    #[test]
    fn decrees_are_built_from_their_citation() {
        assert_eq!(
            text("168/1997. (X. 6.) Korm. rendelet", "1", None),
            "168.1997.kormányrendelet.1.§*"
        );
        assert_eq!(text("KRESZ", "3", None), "1.1975.kpm.bm.rendelet.3.§*");
        assert_eq!(text("Büsz", "2", None), "14.2002.im.rendelet.2.§*");
    }

    #[test]
    fn an_unknown_citation_is_built_from_itself() {
        let law = fixture()
            .law_reference(&reference("1993. évi LXXVIII. törvény", None, None), 5)
            .unwrap();
        assert_eq!(
            law.jogszabaly_hivatkozas.as_deref(),
            Some("1993.lxxviii.törvény*")
        );
    }

    #[test]
    fn ambiguous_and_unknown_names_are_errors() {
        let catalog = fixture();
        let error = |law| {
            catalog
                .law_reference(&reference(law, None, None), 5)
                .unwrap_err()
                .to_string()
        };
        assert!(error("Ptké").contains("matches 2 laws"));
        assert!(error("valami törvény").contains("Unknown law"));
    }
}
