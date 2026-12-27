//! `lookup_filter_values`: valid values for one filter.

use crate::catalog::{Catalog, Law, matching};
use crate::config::Settings;
use crate::paging;
use anyhow::{Context, bail};
use rmcp::schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Filter {
    Court,
    CaseType,
    Subject,
    Law,
    Authority,
    Outcome,
    CaseLaw,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LookupParams {
    pub filter: Filter,
    /// Part of the value; case and accents don't matter.
    pub query: Option<String>,
    /// `subject` only: list what is directly under this path.
    pub parent: Option<String>,
    /// Default 1. Every page holds 25 values.
    #[schemars(range(min = 1))]
    pub page: Option<u32>,
}

#[derive(Debug, Serialize)]
pub struct Lookup {
    pub values: Vec<String>,
    pub total_matches: u32,
    pub page: u32,
    pub has_more: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub has_children: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
}

/// The nearest ancestor of a subject that is itself a subject.
fn parent_of<'a>(subjects: &[String], subject: &'a str) -> Option<&'a str> {
    subject
        .rmatch_indices('/')
        .map(|(at, _)| &subject[..at])
        .find(|prefix| subjects.iter().any(|other| other == prefix))
}

/// The subjects directly under a parent, or the top-level ones.
pub fn children<'a>(subjects: &'a [String], parent: Option<&str>) -> Vec<&'a str> {
    subjects
        .iter()
        .filter(|subject| parent_of(subjects, subject) == parent)
        .map(String::as_str)
        .collect()
}

fn is_under(subject: &str, parent: &str) -> bool {
    subject
        .strip_prefix(parent)
        .is_some_and(|rest| rest.starts_with('/'))
}

impl Catalog {
    pub fn lookup(&self, params: &LookupParams, settings: &Settings) -> anyhow::Result<Lookup> {
        let page = paging::number(params.page)?;
        let query = matching::filled(&params.query);
        let parent = matching::filled(&params.parent);
        let subject = matches!(params.filter, Filter::Subject);
        if parent.is_some() && !subject {
            bail!("`parent` works only with filter `subject`. Remove it, or use `query`.");
        }
        let laws: Vec<String>;
        let values = match params.filter {
            Filter::Court => &self.courts,
            Filter::CaseType => &self.case_types,
            Filter::Subject => &self.subjects,
            Filter::Authority => &self.authorities,
            Filter::Outcome => &self.outcomes,
            Filter::CaseLaw => &self.case_law,
            Filter::Law => {
                laws = self.laws.iter().map(Law::full_name).collect();
                &laws
            }
        };

        let parent = match parent {
            Some(parent) => Some(matching::unique(values, parent).with_context(|| {
                format!(
                    "No subject `{parent}`. {}",
                    matching::suggest(values, parent, settings.suggestion_limit)
                )
            })?),
            None => None,
        };
        let mut found: Vec<&str> = match query {
            Some(query) => matching::search(values, query),
            None if subject => children(values, parent),
            None => values.iter().map(String::as_str).collect(),
        };
        if let Some(parent) = parent {
            found.retain(|value| is_under(value, parent));
        }

        if let (Filter::Law, Some(query)) = (params.filter, query) {
            let key = matching::abbreviation_key(query);
            let named: Vec<&str> = values
                .iter()
                .zip(&self.laws)
                .filter(|(_, law)| matching::abbreviation_key(&law.abbreviation) == key)
                .map(|(value, _)| value.as_str())
                .collect();
            found.retain(|value| !named.contains(value));
            found.splice(0..0, named);
        }

        let total_matches = found.len() as u32;
        let found = paging::cut(found, page);
        let left = paging::left(page, total_matches);
        let hint = match query {
            Some(query) if total_matches == 0 => Some(format!(
                "Nothing contains `{query}`. {}",
                matching::suggest(values, query, settings.suggestion_limit)
            )),
            _ if left > 0 => Some(format!(
                "{left} more page(s) of values: read them with `page`, or give a more specific \
                 `query`."
            )),
            _ => None,
        };
        let has_children = found
            .iter()
            .filter(|value| subject && values.iter().any(|other| is_under(other, value)))
            .map(|value| value.to_string())
            .collect();
        Ok(Lookup {
            values: found.into_iter().map(String::from).collect(),
            total_matches,
            page,
            has_more: left > 0,
            has_children,
            hint,
        })
    }
}

#[cfg(test)]
mod tests;
