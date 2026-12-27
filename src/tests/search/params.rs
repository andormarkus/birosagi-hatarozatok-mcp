use crate::search::params::changed_enums;
use crate::tests::fixtures::catalog;

#[test]
fn enums_match_the_page() {
    assert_eq!(changed_enums(&catalog()), Vec::<&str>::new());
}

#[test]
fn a_new_value_on_the_page_is_noticed() {
    let mut catalog = catalog();
    catalog.divisions.push("új".into());
    assert_eq!(changed_enums(&catalog), ["division"]);
}
