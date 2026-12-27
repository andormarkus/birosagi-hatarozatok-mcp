use super::*;
use crate::catalog::parse::tests::fixture;

#[test]
fn enums_match_the_page() {
    assert_eq!(changed_enums(&fixture()), Vec::<&str>::new());
}

#[test]
fn a_new_value_on_the_page_is_noticed() {
    let mut catalog = fixture();
    catalog.divisions.push("új".into());
    assert_eq!(changed_enums(&catalog), ["division"]);
}
