use crate::search::cited::CitedLaws;
use std::collections::BTreeSet;

const ENTRIES: [&str; 20] = [
    "2013. évi V. törvény a Polgári Törvénykönyvről 6:1000. §",
    "2013. évi V. törvény a Polgári Törvénykönyvről 2:52. §",
    "2013. évi V. törvény a Polgári Törvénykönyvről 6:142. §",
    "2013. évi V. törvény a Polgári Törvénykönyvről 2:51. §",
    "2013. évi V. törvény a Polgári Törvénykönyvről 6:519. § (10)",
    "2013. évi V. törvény a Polgári Törvénykönyvről 6:519. § (2) - 2025-04-15",
    "(2011. április 25.) Magyarország Alaptörvénye XXIV. cikk (1)",
    "(2011. április 25.) Magyarország Alaptörvénye IX. cikk (1) - 2022-04-11",
    "(2011. április 25.) Magyarország Alaptörvénye B. cikk (1)",
    "1952. évi III. törvény 339/B. §",
    "1952. évi III. törvény 86/E. §",
    "1952. évi III. törvény 87. §",
    "1952. évi III. törvény 86. §",
    "2004. cxl. törvény. 44. § 1a",
    "74/2020. Kormányrendelet 41. § (1)",
    "2018. évi CXXXIII. törvény",
    "2017. évi I. törvény - 2019-01-01",
    "1993. évi XCIII. törvény",
    "1993. évi XCIII. törvény 54. §",
    "valami, ami nem bontható 5. §-a",
];

fn rebuilt(laws: &CitedLaws) -> BTreeSet<String> {
    laws.groups()
        .flat_map(|(law, sections)| match sections[..] {
            [] => vec![law.to_string()],
            _ => sections
                .iter()
                .map(|section| format!("{law} {section}").trim_end().to_string())
                .collect(),
        })
        .collect()
}

#[test]
fn every_entry_can_be_rebuilt() {
    let original: BTreeSet<String> = ENTRIES.map(String::from).into();
    assert_eq!(rebuilt(&CitedLaws::new(ENTRIES)), original);
}

#[test]
fn sections_are_grouped_in_natural_order() {
    let json = serde_json::to_string(&CitedLaws::new(ENTRIES)).unwrap();
    for group in [
        r#""2013. évi V. törvény a Polgári Törvénykönyvről":["2:51. §","2:52. §","6:142. §","6:519. § (2) - 2025-04-15","6:519. § (10)","6:1000. §"]"#,
        r#""1952. évi III. törvény":["86. §","86/E. §","87. §","339/B. §"]"#,
        r#""(2011. április 25.) Magyarország Alaptörvénye":["IX. cikk (1) - 2022-04-11","XXIV. cikk (1)","B. cikk (1)"]"#,
        r#""2004. cxl. törvény.":["44. § 1a"]"#,
        r#""74/2020. Kormányrendelet":["41. § (1)"]"#,
        r#""2018. évi CXXXIII. törvény":[]"#,
        r#""2017. évi I. törvény":["- 2019-01-01"]"#,
        r#""1993. évi XCIII. törvény":["","54. §"]"#,
        r#""valami, ami nem bontható 5. §-a":[]"#,
    ] {
        assert!(json.contains(group), "{group} not in {json}");
    }
}

#[test]
fn the_input_order_and_repeats_change_nothing() {
    let expected = serde_json::to_string(&CitedLaws::new(ENTRIES)).unwrap();
    // 7 and 20 share no factor, so this visits every entry in another order.
    let shuffled = (0..ENTRIES.len() * 2).map(|at| ENTRIES[at * 7 % ENTRIES.len()]);
    for input in [
        shuffled.collect::<Vec<_>>(),
        ENTRIES.into_iter().rev().collect(),
    ] {
        assert_eq!(
            serde_json::to_string(&CitedLaws::new(input)).unwrap(),
            expected
        );
    }
}
