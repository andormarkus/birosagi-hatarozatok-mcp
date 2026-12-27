//! `lookup_filter_values`: valid values for one filter.

use crate::catalog::{Catalog, matching};
use crate::config::Settings;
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
}

#[derive(Debug, Serialize)]
pub struct Lookup {
    pub values: Vec<String>,
    pub total_matches: usize,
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

pub fn children<'a>(subjects: &'a [String], parent: &str) -> Vec<&'a str> {
    subjects
        .iter()
        .filter(|subject| parent_of(subjects, subject) == Some(parent))
        .map(String::as_str)
        .collect()
}

impl Catalog {
    pub fn lookup(&self, params: &LookupParams, settings: &Settings) -> anyhow::Result<Lookup> {
        let query = params
            .query
            .as_deref()
            .map(str::trim)
            .filter(|q| !q.is_empty());
        let parent = params
            .parent
            .as_deref()
            .map(str::trim)
            .filter(|p| !p.is_empty());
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
                laws = self
                    .laws
                    .iter()
                    .map(|law| format!("{} = {}", law.abbreviation, law.label))
                    .collect();
                &laws
            }
        };

        let parent = match parent {
            Some(parent) => Some(matching::unique(values, parent).with_context(|| {
                format!(
                    "No subject `{parent}`. Closest: {}",
                    matching::closest(values, parent, settings.suggestion_limit).join(" | ")
                )
            })?),
            None => None,
        };
        let mut found: Vec<&str> = match (query, parent) {
            (Some(query), _) => matching::search(values, query),
            (None, Some(_)) => values.iter().map(String::as_str).collect(),
            (None, None) if subject => values
                .iter()
                .filter(|value| parent_of(values, value).is_none())
                .map(String::as_str)
                .collect(),
            (None, None) => values.iter().map(String::as_str).collect(),
        };
        match parent {
            Some(parent) if query.is_some() => {
                found.retain(|value| value.starts_with(&format!("{parent}/")));
            }
            Some(parent) => found = children(values, parent),
            None => {}
        }

        if let (Filter::Law, Some(query)) = (params.filter, query) {
            let key = matching::abbreviation_key(query);
            let named: Vec<&str> = values
                .iter()
                .filter(|value| {
                    value.split_once(" = ").is_some_and(|(abbreviation, _)| {
                        matching::abbreviation_key(abbreviation) == key
                    })
                })
                .map(String::as_str)
                .collect();
            found.retain(|value| !named.contains(value));
            found.splice(0..0, named);
        }

        let total_matches = found.len();
        // Top-level subjects are a short, fixed overview, so they are never cut.
        let overview = subject && query.is_none() && parent.is_none();
        if !overview {
            found.truncate(settings.lookup_limit);
        }
        let hint = match query {
            Some(query) if total_matches == 0 => Some(format!(
                "Nothing contains `{query}`. Closest: {}",
                matching::closest(values, query, settings.suggestion_limit).join(" | ")
            )),
            _ if total_matches > found.len() => {
                Some("Not all matches are shown; give a more specific `query`.".into())
            }
            _ => None,
        };
        let has_children = if subject {
            found
                .iter()
                .filter(|value| !children(values, value).is_empty())
                .map(|value| value.to_string())
                .collect()
        } else {
            Vec::new()
        };
        Ok(Lookup {
            values: found.into_iter().map(String::from).collect(),
            total_matches,
            has_children,
            hint,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::parse::tests::fixture;

    fn lookup(filter: Filter, query: Option<&str>, parent: Option<&str>) -> Lookup {
        let params = LookupParams {
            filter,
            query: query.map(String::from),
            parent: parent.map(String::from),
        };
        fixture().lookup(&params, &Settings::default()).unwrap()
    }

    #[test]
    fn subjects_form_a_tree() {
        let roots = lookup(Filter::Subject, None, None);
        assert!(roots.values.contains(&"Adóügyek".to_string()));
        assert!(!roots.values.iter().any(|value| value.contains('/')));
        assert!(roots.has_children.contains(&"Adóügyek".to_string()));

        let local = lookup(Filter::Subject, None, Some("adougyek/helyi adok"));
        assert!(
            local
                .values
                .contains(&"Adóügyek/Helyi adók/Építményadó".to_string())
        );
    }

    #[test]
    fn a_query_ignores_accents() {
        assert_eq!(lookup(Filter::Court, Some("kuria"), None).values, ["Kúria"]);
        assert!(lookup(Filter::Law, Some("ptk"), None).values[0].starts_with("Ptk = 2013. évi V."));
    }

    #[test]
    fn a_law_is_found_by_any_way_of_writing_its_abbreviation() {
        for query in ["régi Ptk", "regi Ptk.", "Ptk (régi)"] {
            let values = lookup(Filter::Law, Some(query), None).values;
            assert!(values[0].starts_with("Ptk (régi) ="), "{query}: {values:?}");
        }
        assert!(lookup(Filter::Law, Some("Ptk."), None).values[0].starts_with("Ptk ="));
    }

    #[test]
    fn no_match_names_the_closest() {
        let result = lookup(Filter::Court, Some("Kurai"), None);
        assert_eq!(result.total_matches, 0);
        assert!(result.hint.unwrap().contains("Kúria"));
    }
}
