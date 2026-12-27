use super::*;
use crate::site::tests::site;

pub fn answer() -> SiteAnswer {
    serde_json::from_str(include_str!("../../../tests/fixtures/search.json")).unwrap()
}

#[test]
fn markup_and_line_breaks_are_removed() {
    let ruling = Ruling::new(answer().list.unwrap().remove(0), &site(), true);
    assert!(ruling.snippet.contains("sérelemdíj kötelezését. [4] Az"));
    assert!(!ruling.snippet.contains('<') && !ruling.principle.ends_with('\n'));
    let laws = serde_json::to_string(&ruling.laws).unwrap();
    assert!(
        laws.contains(r#"perrendtartásról":["407. § (1) - 2022-04-11","427. § (1)"#)
            && !laws.contains("br>")
    );
    assert!(ruling.pdf_url.contains("birosagName=K%C3%BAria"));
    assert!(!serde_json::to_string(&ruling).unwrap().contains("\"id\""));
}

#[test]
fn empty_fields_are_left_out() {
    let ruling = Ruling::new(SiteRuling::default(), &site(), false);
    assert_eq!(serde_json::to_string(&ruling).unwrap(), "{}");
}
