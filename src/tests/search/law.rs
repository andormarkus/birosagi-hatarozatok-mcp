use crate::search::params::LawReference;
use crate::tests::fixtures::catalog;

fn reference(law: &str, section: Option<&str>, subsection: Option<&str>) -> LawReference {
    LawReference {
        law: law.into(),
        section: section.map(String::from),
        subsection: subsection.map(String::from),
        ..LawReference::default()
    }
}

fn text(law: &str, section: &str, subsection: Option<&str>) -> String {
    catalog()
        .law_reference(&reference(law, Some(section), subsection), 5)
        .unwrap()
        .jogszabaly_hivatkozas
        .unwrap()
}

#[test]
fn a_whole_common_law_uses_its_id() {
    let law = catalog()
        .law_reference(&reference("ptk", None, None), 5)
        .unwrap();
    assert_eq!(
        law.gyakori_jogszabaly_id.as_deref(),
        Some("e7ff25bb-8663-484e-b183-8804ff480d15")
    );
    assert_eq!(law.jogszabaly_hivatkozas, None);
}

#[test]
fn abbreviations_ignore_dots_brackets_and_word_order() {
    let catalog = catalog();
    let label = |law| {
        catalog
            .find_law(law, 5)
            .unwrap()
            .map(|law| law.abbreviation.as_str())
    };
    for name in ["Ptk.", "ptk"] {
        assert_eq!(label(name), Some("Ptk"), "{name}");
    }
    assert_eq!(label("Btk."), Some("Btk"));
    for name in ["régi Ptk", "regi Ptk.", "Ptk (régi)"] {
        assert_eq!(label(name), Some("Ptk (régi)"), "{name}");
    }
    assert_eq!(label("2013. évi VI. törvény"), None);
    assert_eq!(
        label("2013. évi V. törvény"),
        Some("Ptk"),
        "a citation names one act"
    );
}

#[test]
fn a_section_uses_the_text_form() {
    assert_eq!(text("Ptk", "6:519. §", None), "2013.v.törvény.6:519.§*");
    assert_eq!(
        text("2013. évi V. törvény", "6:519", Some("(1)")),
        "2013.v.törvény.6:519.§.1"
    );
    assert_eq!(text("Alaptörvény", "IX", None), "alaptörvény.ix.*");
    assert_eq!(
        text("Alaptörvény", "XXVIII", Some("1")),
        "alaptörvény.xxviii.*1"
    );
    assert_eq!(
        text("Csjté", "3", None),
        "1952.23.törvényerejű.rendelet.3.§*"
    );
}

#[test]
fn decrees_are_built_from_their_citation() {
    assert_eq!(
        text("168/1997. (X. 6.) Korm. rendelet", "1", None),
        "168.1997.kormányrendelet.1.§*"
    );
    assert_eq!(text("KRESZ", "3", None), "1.1975.kpm.bm.rendelet.3.§*");
    assert_eq!(text("Büsz", "2", None), "14.2002.im.rendelet.2.§*");
}

#[test]
fn an_unknown_citation_is_built_from_itself() {
    let law = catalog()
        .law_reference(&reference("1993. évi LXXVIII. törvény", None, None), 5)
        .unwrap();
    assert_eq!(
        law.jogszabaly_hivatkozas.as_deref(),
        Some("1993.lxxviii.törvény*")
    );
}

#[test]
fn ambiguous_and_unknown_names_are_errors() {
    let catalog = catalog();
    let error = |law| {
        catalog
            .law_reference(&reference(law, None, None), 5)
            .unwrap_err()
            .to_string()
    };
    assert!(error("Ptké").contains("matches 2 laws"));
    assert!(error("valami törvény").contains("Unknown law"));
}

#[test]
fn sections_are_read_as_lawyers_write_them() {
    for (law, section, subsection, expected) in [
        ("Ptk", "6:519. § (1)", None, "2013.v.törvény.6:519.§.1"),
        (
            "Ptk",
            "6:519.§ (1) bekezdés",
            None,
            "2013.v.törvény.6:519.§.1",
        ),
        (
            "Ptk",
            "6:519. §-a",
            Some("(1) bekezdés"),
            "2013.v.törvény.6:519.§.1",
        ),
        ("Ptk", "6:519. § (1)", Some("1"), "2013.v.törvény.6:519.§.1"),
        ("Ptk", "§ 6:519", None, "2013.v.törvény.6:519.§*"),
        (
            "Ptk (régi)",
            "339/B. §",
            Some("1a"),
            "1959.iv.törvény.339.b.§.1a",
        ),
        ("Alaptörvény", "IX. cikk (1)", None, "alaptörvény.ix.*1"),
        ("Alaptörvény", "I. cikk", None, "alaptörvény.i.*"),
        ("Alaptörvény", "C) cikk", None, "alaptörvény.c.*"),
        ("Alaptörvény", "28. cikk", None, "alaptörvény.28.*"),
        ("Alkotmány", "57. § (1)", None, "alkotmány.57.*1"),
    ] {
        assert_eq!(text(law, section, subsection), expected, "{section}");
    }
}

#[test]
fn a_place_that_cannot_be_read_is_an_error() {
    let error = |section, subsection| {
        catalog()
            .law_reference(&reference("Ptk", section, subsection), 5)
            .unwrap_err()
            .to_string()
    };
    for section in ["6:519-6:520", "3.89. §", "hatodik könyv", "86E"] {
        let message = error(Some(section), None);
        assert!(message.contains("can't be read"), "{section}: {message}");
    }
    assert!(error(Some("6:519"), Some("1 a) pont")).contains("can't be read"));
    assert!(error(Some("6:519. § (1)"), Some("2")).contains("different paragraphs"));
    assert!(error(None, Some("1")).contains("needs a `section`"));
}

#[test]
fn a_law_is_taken_as_the_lookup_lists_it() {
    let catalog = catalog();
    for law in &catalog.laws {
        let found = catalog.find_law(&law.full_name(), 5).unwrap().unwrap();
        assert_eq!(found.id, law.id);
    }
}

#[test]
fn an_unknown_abbreviation_does_not_match_inside_a_title() {
    let catalog = catalog();
    // `KPM-BM` and `szabályairól` begin with these letters.
    for unknown in ["Kp", "Szab", "törvénykönyvről szóló rendelet"] {
        assert!(catalog.find_law(unknown, 5).unwrap().is_none(), "{unknown}");
    }
    let title = catalog.find_law("közúti közlekedés szabályai", 5).unwrap();
    assert_eq!(title.unwrap().abbreviation, "KRESZ");
}
