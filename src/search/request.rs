//! Builds the site's search body from the tool parameters, checking every value.

use crate::catalog::{Catalog, CatalogStore, matching};
use crate::config::Settings;
use crate::search::law::SiteLaw;
use crate::search::params::{Category, Division, LegalArea, RulingType, SearchParams, TextIn};
use anyhow::{Context, bail, ensure};
use regex::Regex;
use serde::Serialize;
use std::sync::{Arc, LazyLock};

const FIRST_YEAR: u16 = 1988;
/// The site can't page past this hit.
pub const HIT_LIMIT: u32 = 10_000;

static CASE_NUMBER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[^/]*\d[^/]*/\d{4}/[^/]+$").expect("valid pattern"));

/// One field of word rules: a single rule or parallel lists.
#[derive(Debug, Default)]
struct Words {
    single: Option<String>,
    operator: Option<&'static str>,
    list: Vec<String>,
    operators: Vec<&'static str>,
}

impl Words {
    fn new(params: &SearchParams, within: TextIn) -> anyhow::Result<Self> {
        let mut list = Vec::new();
        let mut operators = Vec::new();
        for rule in params.text.iter().filter(|rule| rule.within == within) {
            let words = rule.words.trim();
            ensure!(
                !words.is_empty(),
                "A `text` rule has empty `words`. Fill it in or remove the rule."
            );
            list.push(words.to_string());
            operators.push(rule.matching.site_value());
        }
        Ok(if list.len() == 1 {
            Self {
                single: list.pop(),
                operator: operators.pop(),
                ..Self::default()
            }
        } else {
            Self {
                list,
                operators,
                ..Self::default()
            }
        })
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct SearchRequest {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kereso_szo: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kereso_szo_operator: Option<&'static str>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub kereso_szavak: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub kereso_szo_operatorok: Vec<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rezume: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rezume_operator: Option<&'static str>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub rezume_szavak: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub rezume_szo_operatorok: Vec<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub azonosito: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub meghozo_birosag: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub meghozatal_ideje_tol: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub meghozatal_ideje_ig: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub jog_terulet: Option<LegalArea>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kollegium: Option<Division>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hatarozat_fajta: Option<RulingType>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hatarozat_tipus: Option<Category>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ugycsoport: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hierarchikus_pertargy: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub jogszabaly_helyek: Vec<SiteLaw>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub erintett_kozigazgatsai_szerv: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub befejezes_mod: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub itelkezesi_gyakorlat: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ugytargy: Option<String>,
    #[serde(rename = "EUJoganyag", skip_serializing_if = "Option::is_none")]
    pub eu_joganyag: Option<String>,
    #[serde(rename = "EJEBJoganyag", skip_serializing_if = "Option::is_none")]
    pub ejeb_joganyag: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub egyedi_azonosito: Option<String>,
    pub nem_hivatkozhato: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub nem_hivatkozhato_szoveg: Option<String>,
    pub rendezes: &'static str,
    pub result_count: u32,
    pub result_start_index: u32,
}

impl SearchRequest {
    pub fn build(
        params: &SearchParams,
        catalog: &CatalogStore,
        settings: &Settings,
    ) -> anyhow::Result<Self> {
        let text = Words::new(params, TextIn::FullText)?;
        let principle = Words::new(params, TextIn::Principle)?;
        let case_number = Self::case_number(params)?;
        Self::check_years(params)?;
        let page = params.page.unwrap_or(1);
        ensure!(page >= 1, "`page` starts at 1.");
        let start = (page - 1).saturating_mul(settings.page_size);
        ensure!(
            start < HIT_LIMIT,
            "Only the first {HIT_LIMIT} hits can be fetched. Narrow the search by year, court or \
             law section instead of going to page {page}."
        );

        let court = Self::filled(&params.court);
        let case_type = Self::filled(&params.case_type);
        let subject = Self::filled(&params.subject);
        let needs_catalog =
            court.is_some() || case_type.is_some() || subject.is_some() || !params.laws.is_empty();
        let loaded: Option<Arc<Catalog>> = if needs_catalog {
            Some(catalog.get()?)
        } else {
            catalog.get().ok()
        };
        let strict = |wanted: Option<String>, name: &str, list: fn(&Catalog) -> &Vec<String>| {
            Self::strict(loaded.as_deref(), wanted, name, list, settings)
        };
        let suggested = |value: &Option<String>, list: fn(&Catalog) -> &Vec<String>| {
            Self::suggested(loaded.as_deref().map(list), value)
        };
        let jogszabaly_helyek = match &loaded {
            Some(catalog) => params
                .laws
                .iter()
                .map(|law| catalog.law_reference(law, settings.suggestion_limit))
                .collect::<anyhow::Result<_>>()?,
            None => Vec::new(),
        };
        let note = Self::filled(&params.non_citable_note);
        // A case number names one ruling, so a "not citable" mark must not hide it.
        let all = params.include_non_citable || case_number.is_some() || note.is_some();

        Ok(Self {
            kereso_szo: text.single,
            kereso_szo_operator: text.operator,
            kereso_szavak: text.list,
            kereso_szo_operatorok: text.operators,
            rezume: principle.single,
            rezume_operator: principle.operator,
            rezume_szavak: principle.list,
            rezume_szo_operatorok: principle.operators,
            azonosito: case_number,
            meghozo_birosag: strict(court, "court", |c| &c.courts)?,
            meghozatal_ideje_tol: params.year_from.map(|year| year.to_string()),
            meghozatal_ideje_ig: params.year_to.map(|year| year.to_string()),
            jog_terulet: params.legal_area,
            kollegium: params.division,
            hatarozat_fajta: params.ruling_type,
            hatarozat_tipus: params.category,
            ugycsoport: strict(case_type, "case_type", |c| &c.case_types)?,
            hierarchikus_pertargy: strict(subject, "subject", |c| &c.subjects)?,
            jogszabaly_helyek,
            erintett_kozigazgatsai_szerv: suggested(&params.authority, |c| &c.authorities),
            befejezes_mod: suggested(&params.outcome, |c| &c.outcomes),
            itelkezesi_gyakorlat: suggested(&params.case_law, |c| &c.case_law),
            ugytargy: Self::filled(&params.case_subject),
            eu_joganyag: Self::filled(&params.eu_law),
            ejeb_joganyag: Self::filled(&params.echr_case_law),
            egyedi_azonosito: Self::filled(&params.unique_id),
            nem_hivatkozhato: if all { "igen" } else { "nem" },
            nem_hivatkozhato_szoveg: note,
            rendezes: params.sort.site_value(),
            result_count: settings.page_size,
            result_start_index: start,
        })
    }

    fn filled(value: &Option<String>) -> Option<String> {
        let value = value.as_deref()?.trim();
        (!value.is_empty()).then(|| value.to_string())
    }

    /// The given spelling if the site has it, else the first that folds to it, else as written.
    fn suggested(values: Option<&Vec<String>>, raw: &Option<String>) -> Option<String> {
        let wanted = Self::filled(raw)?;
        let Some(values) = values else {
            return Some(wanted);
        };
        let exact = values
            .iter()
            .find(|value| Some(*value) == raw.as_ref())
            .or_else(|| values.iter().find(|value| **value == wanted));
        Some(match exact {
            Some(value) => value.clone(),
            None => matching::spellings(values, &wanted)
                .first()
                .map_or(wanted.clone(), |value| value.to_string()),
        })
    }

    fn case_number(params: &SearchParams) -> anyhow::Result<Option<String>> {
        let number = Self::filled(&params.case_number);
        if let Some(number) = &number
            && !CASE_NUMBER.is_match(number)
        {
            bail!(
                "`{number}` is not a full case number. The last part is required, as in \
                 `Kfv.35187/2017/8`; without it, search the number with `text` instead."
            );
        }
        Ok(number)
    }

    fn check_years(params: &SearchParams) -> anyhow::Result<()> {
        for year in [params.year_from, params.year_to].into_iter().flatten() {
            ensure!(
                year >= FIRST_YEAR,
                "Rulings start in {FIRST_YEAR}; {year} is too early."
            );
        }
        if let (Some(from), Some(to)) = (params.year_from, params.year_to) {
            ensure!(
                from <= to,
                "`year_from` {from} is after `year_to` {to}. Swap them."
            );
        }
        Ok(())
    }

    /// A drop-down value in the site's spelling: the site answers a wrong one with 0 hits.
    fn strict(
        catalog: Option<&Catalog>,
        wanted: Option<String>,
        name: &str,
        list: fn(&Catalog) -> &Vec<String>,
        settings: &Settings,
    ) -> anyhow::Result<Option<String>> {
        let Some(wanted) = wanted else {
            return Ok(None);
        };
        let values = list(catalog.context("filter values not loaded")?);
        let value = matching::unique(values, &wanted).with_context(|| {
            format!(
                "`{wanted}` is not one {name}. Closest: {}. See lookup_filter_values, filter `{name}`.",
                matching::closest(values, &wanted, settings.suggestion_limit).join(" | ")
            )
        })?;
        Ok(Some(value.to_string()))
    }
}
