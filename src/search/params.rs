//! Parameters of `search_rulings`, as Claude sees them.

use crate::catalog::Catalog;
use rmcp::schemars::{JsonSchema, generate::SchemaSettings};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize, Serialize, JsonSchema)]
#[schemars(inline)]
#[serde(rename_all = "snake_case")]
pub enum Match {
    #[default]
    AllWords,
    Adjacent,
    Exact,
}

impl Match {
    pub fn site_value(self) -> &'static str {
        match self {
            Self::AllWords => "Osszes",
            Self::Adjacent => "Kifejezes",
            Self::Exact => "Pontos",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize, Serialize, JsonSchema)]
#[schemars(inline)]
#[serde(rename_all = "snake_case")]
pub enum TextIn {
    #[default]
    FullText,
    Principle,
}

#[derive(Clone, Debug, Default, Deserialize, JsonSchema)]
#[schemars(inline)]
#[serde(deny_unknown_fields)]
pub struct TextRule {
    /// Hungarian search words, with correct accents.
    pub words: String,
    /// `all_words` is anywhere in the text.
    #[serde(default, rename = "match")]
    pub matching: Match,
    /// `principle` is the ruling's summary of principle.
    #[serde(default, rename = "in")]
    pub within: TextIn,
}

#[derive(Clone, Debug, Default, Deserialize, JsonSchema)]
#[schemars(inline)]
#[serde(deny_unknown_fields)]
pub struct LawReference {
    /// Abbreviation, title or citation, e.g. `Ptk` or `2013. évi V. törvény`.
    pub law: String,
    /// e.g. `6:519`
    pub section: Option<String>,
    /// Paragraph within the section, e.g. `1`.
    pub subsection: Option<String>,
    /// YYYY-MM-DD
    pub in_force_from: Option<String>,
    /// YYYY-MM-DD
    pub in_force_to: Option<String>,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, JsonSchema)]
#[schemars(inline)]
pub enum LegalArea {
    #[serde(rename = "büntetés-végrehajtási ügy")]
    PrisonLaw,
    #[serde(rename = "büntetőjog")]
    Criminal,
    #[serde(rename = "büntetőjog, polgári jog")]
    CriminalCivil,
    #[serde(rename = "gazdasági jog")]
    Commercial,
    #[serde(rename = "katonai büntetőjog")]
    MilitaryCriminal,
    #[serde(rename = "közigazgatási jog")]
    Administrative,
    #[serde(rename = "közigazgatási jog, gazdasági jog, munkaügy, polgári jog")]
    Mixed,
    #[serde(rename = "közigazgatási jog, polgári jog")]
    AdministrativeCivil,
    #[serde(rename = "munkaügy")]
    Labour,
    #[serde(rename = "polgári jog")]
    Civil,
    #[serde(rename = "szabálysértési jog")]
    PettyOffence,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, JsonSchema)]
#[schemars(inline)]
pub enum Division {
    #[serde(rename = "büntető")]
    Criminal,
    #[serde(rename = "gazdasági")]
    Commercial,
    #[serde(rename = "közigazgatási")]
    Administrative,
    #[serde(rename = "munkaügyi")]
    Labour,
    #[serde(rename = "polgári")]
    Civil,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, JsonSchema)]
#[schemars(inline)]
pub enum RulingType {
    #[serde(rename = "Egyéb")]
    Other,
    #[serde(rename = "Ítélet")]
    Judgment,
    #[serde(rename = "Végzés")]
    Order,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, JsonSchema)]
#[schemars(inline)]
pub enum Category {
    #[serde(rename = "egyéb határozatok")]
    Other,
    #[serde(rename = "egyedi érdemi határozatok")]
    Individual,
    #[serde(rename = "elvi bírósági határozatok")]
    PrincipleRulings,
    #[serde(rename = "elvi döntések")]
    PrincipleDecisions,
    #[serde(rename = "jogegységi határozatok")]
    Uniformity,
    #[serde(rename = "kollégiumi állásfoglalások")]
    DivisionPositions,
    #[serde(rename = "kollégiumi vélemények")]
    DivisionOpinions,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, JsonSchema)]
#[schemars(inline)]
#[serde(rename_all = "snake_case")]
pub enum Sort {
    CourtLevel,
    Newest,
    Oldest,
    #[default]
    RecentlyPublished,
    FirstPublished,
}

impl Sort {
    pub fn site_value(self) -> &'static str {
        match self {
            Self::CourtLevel => "BirosagiSzint",
            Self::Newest => "HatarozatEveCsokkeno",
            Self::Oldest => "HatarozatEveNovekvo",
            Self::RecentlyPublished => "IndexelesIdejeCsokkeno",
            Self::FirstPublished => "IndexelesIdejeNovekvo",
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct SearchParams {
    pub text: Vec<TextRule>,
    /// 1-10 alternative wordings of 2-3 words, each searched as `all_words` with all other filters and
    /// merged, most matches first. Only each wording's first 100 hits (by `sort`) take part.
    pub any_of: Vec<String>,
    /// Full number including its last part, e.g. `Kfv.35187/2017/8`.
    pub case_number: Option<String>,
    /// e.g. `Kúria`. Lookup: `court`
    pub court: Option<String>,
    /// Year of the ruling, 1988 or later.
    pub year_from: Option<u16>,
    /// Last year to include.
    pub year_to: Option<u16>,
    pub legal_area: Option<LegalArea>,
    pub division: Option<Division>,
    pub ruling_type: Option<RulingType>,
    pub category: Option<Category>,
    /// Letter code in the case number, e.g. `Pfv`. Lookup: `case_type`
    pub case_type: Option<String>,
    /// Full path, e.g. `Adóügyek/Helyi adók`. Excludes sub-subjects. Lookup: `subject`
    pub subject: Option<String>,
    /// Laws cited by the ruling.
    pub laws: Vec<LawReference>,
    /// Public authority involved, exact wording. Lookup: `authority`
    pub authority: Option<String>,
    /// How the case ended, exact wording. Lookup: `outcome`
    pub outcome: Option<String>,
    /// Case-law reference, e.g. `BH.2008.1`. Lookup: `case_law`
    pub case_law: Option<String>,
    /// Free-text subject of the case; whole words.
    pub case_subject: Option<String>,
    /// e.g. `93/13/EGK` or `C-260/18`; rarely filled in.
    pub eu_law: Option<String>,
    /// Rarely matches; search the case name with `text` instead.
    pub echr_case_law: Option<String>,
    /// e.g. `K-KJ-2020-683`; a prefix also matches.
    pub unique_id: Option<String>,
    /// Also return rulings marked as not citable.
    pub include_non_citable: bool,
    /// Text of the "not citable" note.
    pub non_citable_note: Option<String>,
    /// Only `recently_published` and `first_published` page stably. With `any_of` it picks which 100
    /// hits per wording are merged.
    pub sort: Sort,
    /// Add the cited laws to each result as `{law: [sections]}`; much longer.
    pub include_laws: bool,
    /// Default 1. Every page holds 25 rulings.
    #[schemars(range(min = 1))]
    pub page: Option<u32>,
}

impl SearchParams {
    pub fn page_number(&self) -> u32 {
        self.page.unwrap_or(1)
    }

    /// Whether a filter is set whose value is checked or corrected with the site's lists.
    pub fn uses_catalog(&self) -> bool {
        let looked_up = [
            &self.court,
            &self.case_type,
            &self.subject,
            &self.authority,
            &self.outcome,
            &self.case_law,
        ];
        !self.laws.is_empty() || looked_up.into_iter().any(Option::is_some)
    }
}

fn values<T: JsonSchema>() -> Vec<String> {
    let schema = SchemaSettings::draft2020_12()
        .into_generator()
        .into_root_schema_for::<T>();
    let values = schema.get("enum").and_then(|values| values.as_array());
    values
        .into_iter()
        .flatten()
        .filter_map(|value| value.as_str())
        .map(String::from)
        .collect()
}

fn differs(mut ours: Vec<String>, theirs: &[String]) -> bool {
    let mut theirs = theirs.to_vec();
    ours.sort();
    theirs.sort();
    ours != theirs
}

/// Names of the short drop-downs that no longer match the enums above.
pub fn changed_enums(catalog: &Catalog) -> Vec<&'static str> {
    let sorts = [
        Sort::CourtLevel,
        Sort::Newest,
        Sort::Oldest,
        Sort::RecentlyPublished,
        Sort::FirstPublished,
    ]
    .map(|sort| sort.site_value().to_string())
    .to_vec();
    [
        (
            "legal_area",
            differs(values::<LegalArea>(), &catalog.legal_areas),
        ),
        (
            "division",
            differs(values::<Division>(), &catalog.divisions),
        ),
        (
            "ruling_type",
            differs(values::<RulingType>(), &catalog.ruling_types),
        ),
        (
            "category",
            differs(values::<Category>(), &catalog.categories),
        ),
        ("sort", differs(sorts, &catalog.sorts)),
    ]
    .into_iter()
    .filter_map(|(name, changed)| changed.then_some(name))
    .collect()
}

#[cfg(test)]
mod tests;
