use super::*;

pub fn fixture() -> Catalog {
    Catalog::parse(include_str!("../../../tests/fixtures/page.html")).unwrap()
}

#[test]
fn options_are_entity_decoded() {
    let catalog = fixture();
    assert_eq!(catalog.courts[0], "Kúria");
    assert!(
        catalog
            .subjects
            .contains(&"Adóügyek/Helyi adók".to_string())
    );
    assert_eq!(catalog.sorts.len(), 5);
}

#[test]
fn script_lists_are_read() {
    let catalog = fixture();
    assert!(catalog.laws.iter().any(|law| law.abbreviation == "Ptk"));
    assert!(catalog.case_law.contains(&"BH.2008.1".to_string()));
    assert!(!catalog.authorities.is_empty() && !catalog.outcomes.is_empty());
}

#[test]
fn a_page_without_lists_is_rejected() {
    assert!(Catalog::parse("<html></html>").is_err());
}
