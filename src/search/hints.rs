//! Advice added to a search result so Claude can improve the next call.

use crate::catalog::lookup::children;
use crate::catalog::{Catalog, matching};
use crate::config::Settings;
use crate::search::merge::{HITS_PER_WORDING, WordingTotal};
use crate::search::params::{Match, SearchParams};
use crate::search::request::{HIT_LIMIT, SearchRequest};
use std::collections::HashSet;

const MAX_HINTS: usize = 3;
const MAX_NAMED_EMPTY: usize = 3;
const ACCENTED: &str = "áéíóöőúüűÁÉÍÓÖŐÚÜŰ";

pub struct Hints<'a> {
    pub params: &'a SearchParams,
    pub request: &'a SearchRequest,
    pub catalog: Option<&'a Catalog>,
    pub settings: &'a Settings,
}

impl Hints<'_> {
    /// At most `MAX_HINTS`, the most useful first; advice that stays true is given on page 1 only.
    pub fn collect(&self, total: u32, has_more: bool, wordings: &[WordingTotal]) -> Vec<String> {
        let mut hints = Vec::new();
        let first = self.params.page.unwrap_or(1) == 1;
        // A lookup of one known ruling needs no advice on searching wider.
        let search = self.request.azonosito.is_none() && self.request.egyedi_azonosito.is_none();
        if total == 0 {
            self.accents(&mut hints);
            self.suggestions(&mut hints);
        }
        if first {
            Self::empty_wordings(wordings, &mut hints);
        }
        if total == 0 {
            self.filters(&mut hints);
        }
        if first {
            self.other_spellings(&mut hints);
            Self::cut_wordings(wordings, &mut hints);
            if total >= HIT_LIMIT {
                hints.push(format!(
                    "Only {HIT_LIMIT} hits can be counted and fetched. Narrow by year or court."
                ));
            }
            if search && !self.params.text.is_empty() && self.params.any_of.is_empty() {
                hints.push("Other wordings may find more: try `any_of`.".into());
            }
        }
        if search && has_more {
            self.pages_left(total, &mut hints);
        }
        if first {
            if search {
                self.narrowing(&mut hints);
            }
            self.sub_subjects(&mut hints);
        }
        let mut seen = HashSet::new();
        hints.retain(|hint| seen.insert(hint.clone()));
        hints.truncate(MAX_HINTS);
        hints
    }

    fn empty_wordings(wordings: &[WordingTotal], hints: &mut Vec<String>) {
        let empty: Vec<String> = wordings
            .iter()
            .filter(|wording| wording.total == 0)
            .take(MAX_NAMED_EMPTY)
            .map(|wording| format!("`{}`", wording.words))
            .collect();
        if !empty.is_empty() {
            hints.push(format!(
                "No hits for: {}. Shorten them to the 2-3 essential words.",
                empty.join(", ")
            ));
        }
    }

    fn cut_wordings(wordings: &[WordingTotal], hints: &mut Vec<String>) {
        let cut: Vec<String> = wordings
            .iter()
            .filter(|wording| wording.total > HITS_PER_WORDING)
            .map(|wording| format!("`{}` ({})", wording.words, wording.total))
            .collect();
        if !cut.is_empty() {
            hints.push(format!(
                "Only the first {HITS_PER_WORDING} hits (by `sort`) were merged for: {}. Narrower \
                 wordings reach the rest.",
                cut.join(", ")
            ));
        }
    }

    fn pages_left(&self, total: u32, hints: &mut Vec<String>) {
        let pages = total.min(HIT_LIMIT).div_ceil(self.settings.page_size);
        let left = pages.saturating_sub(self.params.page.unwrap_or(1));
        hints.push(format!(
            "{left} more page(s) of results: read them with `page`."
        ));
    }

    fn narrowing(&self, hints: &mut Vec<String>) {
        if self
            .params
            .text
            .iter()
            .any(|rule| rule.matching != Match::AllWords)
        {
            hints.push("`adjacent` and `exact` hide rulings that phrase it differently.".into());
        }
        if self.request.kollegium.is_some() {
            hints.push("`division` hides rulings filed elsewhere; prefer `legal_area`.".into());
        }
    }

    fn accents(&self, hints: &mut Vec<String>) {
        let plain: Vec<&str> = self
            .params
            .text
            .iter()
            .map(|rule| &rule.words)
            .chain(&self.params.any_of)
            .flat_map(|words| words.split_whitespace())
            .filter(|word| word.chars().all(char::is_alphabetic))
            .filter(|word| !word.chars().any(|c| ACCENTED.contains(c)))
            .collect();
        if !plain.is_empty() {
            hints.push(format!(
                "Search words are accent-sensitive; check the accents of: {}.",
                plain.join(", ")
            ));
        }
    }

    /// The fields with suggestions: name, the value sent and the site's suggestions.
    fn suggested(&self) -> Vec<(&'static str, &str, &[String])> {
        let Some(catalog) = self.catalog else {
            return Vec::new();
        };
        let request = self.request;
        [
            (
                "authority",
                &request.erintett_kozigazgatsai_szerv,
                &catalog.authorities,
            ),
            ("outcome", &request.befejezes_mod, &catalog.outcomes),
            ("case_law", &request.itelkezesi_gyakorlat, &catalog.case_law),
        ]
        .into_iter()
        .filter_map(|(name, sent, values)| Some((name, sent.as_deref()?, values.as_slice())))
        .collect()
    }

    fn suggestions(&self, hints: &mut Vec<String>) {
        for (name, sent, values) in self.suggested() {
            if !values.iter().any(|value| value == sent) {
                hints.push(format!(
                    "`{name}` needs the exact wording. Closest: {}",
                    matching::closest(values, sent, self.settings.suggestion_limit).join(" | ")
                ));
            }
        }
    }

    fn other_spellings(&self, hints: &mut Vec<String>) {
        for (name, sent, values) in self.suggested() {
            let others: Vec<String> = matching::spellings(values, sent)
                .into_iter()
                .filter(|value| *value != sent)
                .map(|value| format!("\"{value}\""))
                .collect();
            if !others.is_empty() {
                hints.push(format!(
                    "The site counts spellings of `{name}` separately; \"{sent}\" was searched. \
                     Also search: {}",
                    others.join(" | ")
                ));
            }
        }
    }

    fn filters(&self, hints: &mut Vec<String>) {
        let request = self.request;
        let used: Vec<&str> = [
            ("text", !self.params.text.is_empty()),
            ("any_of", !self.params.any_of.is_empty()),
            ("case_number", request.azonosito.is_some()),
            ("court", request.meghozo_birosag.is_some()),
            ("year_from", request.meghozatal_ideje_tol.is_some()),
            ("year_to", request.meghozatal_ideje_ig.is_some()),
            ("legal_area", request.jog_terulet.is_some()),
            ("division", request.kollegium.is_some()),
            ("ruling_type", request.hatarozat_fajta.is_some()),
            ("category", request.hatarozat_tipus.is_some()),
            ("case_type", request.ugycsoport.is_some()),
            ("subject", request.hierarchikus_pertargy.is_some()),
            ("laws", !request.jogszabaly_helyek.is_empty()),
            ("authority", request.erintett_kozigazgatsai_szerv.is_some()),
            ("outcome", request.befejezes_mod.is_some()),
            ("case_law", request.itelkezesi_gyakorlat.is_some()),
            ("case_subject", request.ugytargy.is_some()),
            ("eu_law", request.eu_joganyag.is_some()),
            ("echr_case_law", request.ejeb_joganyag.is_some()),
            ("unique_id", request.egyedi_azonosito.is_some()),
            (
                "non_citable_note",
                request.nem_hivatkozhato_szoveg.is_some(),
            ),
        ]
        .into_iter()
        .filter_map(|(name, set)| set.then_some(name))
        .collect();
        hints.push(match used[..] {
            // `empty_wordings` already says it.
            ["any_of"] => return,
            [] => "No ruling matches. Set `include_non_citable` or search with other words.".into(),
            ["text"] => "No ruling matches these words. Try fewer or other words, or \
                                  `match` `all_words`."
                .into(),
            [name] => format!(
                "No ruling matches `{name}`. Check how it is written, or search for it with `text`."
            ),
            _ => format!(
                "All filters are combined with AND. Try dropping one of: {}.",
                used.join(", ")
            ),
        });
    }

    fn sub_subjects(&self, hints: &mut Vec<String>) {
        let (Some(catalog), Some(subject)) = (self.catalog, &self.request.hierarchikus_pertargy)
        else {
            return;
        };
        let children = children(&catalog.subjects, subject);
        if !children.is_empty() {
            hints.push(format!(
                "Rulings under sub-subjects are not included. Sub-subjects: {}",
                children.join(" | ")
            ));
        }
    }
}
