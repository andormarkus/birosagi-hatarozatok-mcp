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
/// A section without spaces: `6:519`, `86/E.§`, `IX.cikk` or `B)cikk`, maybe with its paragraph: `6:519.§(1)bekezdés`.
static SECTION: LazyLock<Regex> = LazyLock::new(|| {
    pattern(concat!(
        r"^§?((?:\d+:)?\d+(?:/[\p{L}\d]+)*|[ivxlcdm]+|\p{L})[.)]?",
        r"(?:(?:§|paragrafus|cikk)(?:-?\p{L}+)?\.?)?",
        r"(?:\((\d+/?\p{L}?)\)(?:bek\p{L}*\.?)?)?$"
    ))
});
/// A paragraph without spaces: `1`, `(1)`, `1a` or `(1)bekezdés`.
static SUBSECTION: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"^\(?(\d+/?\p{L}?)\)?\.?(?:bek\p{L}*\.?)?$"));
static DATE: LazyLock<Regex> = LazyLock::new(|| pattern(r"^\d{4}-\d{2}-\d{2}$"));

/// Shorter text is an abbreviation we don't know, not a part of a title.
const SHORTEST_TITLE_PART: usize = 6;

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
        let base = match self {
            Self::Constitution(base) => base,
            Self::Statute(base) => base.as_str(),
        };
        let Some(section) = section else {
            return format!("{base}*").to_lowercase();
        };
        // The site files one article both as `ix.1` and `ix.cikk.1`, and `i*` would also find `ix`.
        let text = match (self, subsection) {
            (Self::Constitution(_), Some(subsection)) => format!("{base}.{section}.*{subsection}"),
            (Self::Constitution(_), None) => format!("{base}.{section}.*"),
            (Self::Statute(_), Some(subsection)) => format!("{base}.{section}.§.{subsection}"),
            (Self::Statute(_), None) => format!("{base}.{section}.§*"),
        };
        text.to_lowercase()
    }
}

impl Catalog {
    pub fn law_reference(&self, reference: &LawReference, limit: usize) -> anyhow::Result<SiteLaw> {
        let (section, subsection) = Self::place(reference)?;
        let known = self.find_law(&reference.law, limit)?;
        let citation = known.map_or(reference.law.trim(), |law| law.label.as_str());
        let mut site_law = SiteLaw {
            gyakori_jogszabaly_id: None,
            jogszabaly_hivatkozas: None,
            jogszabaly_ideje_tol: Self::date(&reference.in_force_from)?,
            jogszabaly_ideje_ig: Self::date(&reference.in_force_to)?,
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
        let word_start = format!(" {wanted}");
        let key = matching::abbreviation_key(&wanted);
        let tests: [&dyn Fn(&Law) -> bool; 4] = [
            &|law| matching::abbreviation_key(&law.abbreviation) == key,
            &|law| {
                [&law.label, &law.full_name()]
                    .map(|name| matching::fold(name))
                    .contains(&wanted)
            },
            &|law| matching::fold(&law.label).starts_with(&prefix),
            &|law| matching::fold(&law.label).contains(&word_start),
        ];
        for (rank, test) in tests.iter().enumerate() {
            // A citation or abbreviation we don't know must not match inside another law's title.
            let title_part = wanted.chars().count() >= SHORTEST_TITLE_PART
                && !wanted.starts_with(|c: char| c.is_ascii_digit());
            if rank == 3 && !title_part {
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

    /// Section and paragraph as the site writes them; the section may hold both: `6:519. § (1)`.
    fn place(reference: &LawReference) -> anyhow::Result<(Option<String>, Option<String>)> {
        let compact = |value: &Option<String>| {
            matching::filled(value).map(|value| value.split_whitespace().collect::<String>())
        };
        let given = match compact(&reference.subsection) {
            None => None,
            Some(value) => {
                let found = SUBSECTION.captures(&value).with_context(|| {
                    format!(
                        "`subsection` `{value}` can't be read. Give only the paragraph's number, \
                         e.g. `1`; points such as `a)` can't be searched."
                    )
                })?;
                Some(found[1].to_string())
            }
        };
        let Some(value) = compact(&reference.section) else {
            ensure!(
                given.is_none(),
                "`subsection` needs a `section`. Add the section, or remove the subsection."
            );
            return Ok((None, None));
        };
        let found = SECTION.captures(&value).with_context(|| {
            format!(
                "`section` `{value}` can't be read. Give one section, e.g. `6:519`, `86/E` or `IX`, \
                 and its paragraph's number in `subsection`."
            )
        })?;
        let inside = found.get(2).map(|paragraph| paragraph.as_str().to_string());
        ensure!(
            inside.is_none() || given.is_none() || inside == given,
            "`section` `{value}` and `subsection` name different paragraphs. Keep one."
        );
        Ok((Some(found[1].replace('/', ".")), given.or(inside)))
    }

    fn date(value: &Option<String>) -> anyhow::Result<Option<String>> {
        let Some(value) = matching::filled(value) else {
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
mod tests;
