//! Sample data shared by the tests.

use crate::catalog::Catalog;
use crate::config::Settings;
use crate::search::response::SiteAnswer;
use crate::site::Site;

/// The filter values of a shortened search page.
pub fn catalog() -> Catalog {
    Catalog::parse(include_str!("fixtures/page.html")).unwrap()
}

/// The site's answer to one search.
pub fn answer() -> SiteAnswer {
    serde_json::from_str(include_str!("fixtures/search.json")).unwrap()
}

/// A client for the real address; tests with it send nothing.
pub fn site() -> Site {
    Site::new(&Settings::default()).unwrap()
}
