//! `search_rulings`: check the parameters, ask the site, trim the answer.

pub mod cited;
pub mod hints;
pub mod law;
pub mod merge;
pub mod params;
pub mod request;
pub mod response;

use crate::catalog::Catalog;
use crate::config::Settings;
use crate::paging;
use crate::site::Site;
use anyhow::{anyhow, ensure};
use hints::Hints;
use merge::{HITS_PER_WORDING, WordingTotal};
use params::{SearchParams, TextRule};
use request::{HIT_LIMIT, SearchRequest};
use response::{Ruling, SearchResult, SiteAnswer, SiteRuling};
use std::sync::Arc;

pub async fn search(
    params: &SearchParams,
    site: &Site,
    catalog: Option<&Catalog>,
    settings: &Settings,
) -> anyhow::Result<SearchResult> {
    let request = SearchRequest::build(params, catalog, settings)?;
    let wordings = merge::wordings(&params.any_of);
    ensure!(
        params.any_of.is_empty() || !wordings.is_empty(),
        "`any_of` holds only empty wordings. Fill them in or leave it out."
    );
    ensure!(
        wordings.len() <= settings.any_of_max,
        "`any_of` takes at most {} wordings; split them over several calls.",
        settings.any_of_max
    );
    let hints = Hints {
        params,
        request: &request,
        catalog,
        settings,
    };
    if wordings.is_empty() {
        let answer = site.search(&request).await?;
        return Ok(single_result(&answer, &hints, site));
    }

    let mut answers = Vec::new();
    for words in &wordings {
        let request = wording_request(params, words, catalog, settings)?;
        let answer = site.search(&request).await.map_err(|error| {
            anyhow!("The search for `{words}` failed, so nothing was merged: {error}")
        })?;
        answers.push(answer);
    }
    Ok(merged_result(wordings, &answers, &hints, site))
}

fn wording_request(
    params: &SearchParams,
    words: &str,
    catalog: Option<&Catalog>,
    settings: &Settings,
) -> anyhow::Result<SearchRequest> {
    let mut params = params.clone();
    params.page = None;
    params.text.push(TextRule {
        words: words.to_string(),
        ..TextRule::default()
    });
    let mut request = SearchRequest::build(&params, catalog, settings)?;
    request.result_count = HITS_PER_WORDING;
    Ok(request)
}

fn single_result(answer: &SiteAnswer, hints: &Hints, site: &Site) -> SearchResult {
    let rulings = answer.list.iter().flatten();
    result(answer.count, Vec::new(), rulings, hints, site)
}

fn merged_result(
    wordings: Vec<String>,
    answers: &[Arc<SiteAnswer>],
    hints: &Hints,
    site: &Site,
) -> SearchResult {
    let wordings = wordings
        .into_iter()
        .zip(answers)
        .map(|(words, answer)| WordingTotal {
            words,
            total: answer.count,
        })
        .collect();
    let found = merge::merge(answers);
    let total = found.len() as u32;
    let rulings = paging::cut(found, hints.params.page_number());
    result(total, wordings, rulings.into_iter(), hints, site)
}

/// `rulings` are those of the asked page only.
fn result<'a>(
    total: u32,
    wordings: Vec<WordingTotal>,
    rulings: impl Iterator<Item = &'a SiteRuling>,
    hints: &Hints,
    site: &Site,
) -> SearchResult {
    let page = hints.params.page_number();
    let has_more = paging::left(page, total.min(HIT_LIMIT)) > 0;
    SearchResult {
        total,
        total_is_capped: total >= HIT_LIMIT,
        page,
        has_more,
        hints: hints.collect(total, has_more, &wordings),
        wordings,
        rulings: rulings
            .map(|ruling| Ruling::new(ruling.clone(), site, hints.params.include_laws))
            .collect(),
    }
}

#[cfg(test)]
mod tests;
