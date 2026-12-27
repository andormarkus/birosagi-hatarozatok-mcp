use crate::catalog::lookup::{Filter, Lookup, LookupParams};
use crate::config::Settings;
use crate::tests::fixtures::catalog;

fn lookup(filter: Filter, query: Option<&str>, parent: Option<&str>) -> Lookup {
    let params = LookupParams {
        filter,
        query: query.map(String::from),
        parent: parent.map(String::from),
        page: None,
    };
    catalog().lookup(&params, &Settings::default()).unwrap()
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

#[test]
fn a_query_and_a_parent_narrow_together() {
    let found = lookup(Filter::Subject, Some("adó"), Some("Adóügyek/Helyi adók"));
    assert_eq!(found.total_matches, 3, "{:?}", found.values);
    assert!(found.has_children.is_empty());
}

#[test]
fn every_list_is_read_in_pages_of_25() {
    let mut catalog = catalog();
    catalog.subjects = (0..60).map(|n| format!("Tárgy {n:02}")).collect();
    let page = |page| {
        let params = LookupParams {
            filter: Filter::Subject,
            query: None,
            parent: None,
            page: Some(page),
        };
        catalog.lookup(&params, &Settings::default())
    };
    let pages: Vec<Lookup> = (1..=3).map(|number| page(number).unwrap()).collect();
    assert_eq!(
        pages
            .iter()
            .map(|page| page.values.len())
            .collect::<Vec<_>>(),
        [25, 25, 10]
    );
    assert_eq!(
        pages.iter().map(|page| page.has_more).collect::<Vec<_>>(),
        [true, true, false]
    );
    assert!(
        pages[0]
            .hint
            .as_ref()
            .unwrap()
            .starts_with("2 more page(s)")
    );
    assert!(pages[2].hint.is_none() && pages[2].total_matches == 60);
    let read: Vec<String> = pages.into_iter().flat_map(|page| page.values).collect();
    assert_eq!(read, catalog.subjects);
    assert!(page(0).is_err());
}
