use crate::catalog::CatalogStore;
use crate::config::Settings;
use crate::mcp::{CourtRulings, GUIDE};
use crate::search::params::{SearchParams, TextRule};
use crate::search::response::{Ruling, SiteRelated};
use crate::tests::fixtures::{answer, site};
use rmcp::ServerHandler;
use serde_json::{Map, Value, json};
use std::collections::HashSet;
use std::sync::Arc;

fn count_defaults(value: &Value) -> usize {
    match value {
        Value::Object(map) => {
            usize::from(map.contains_key("default"))
                + map.values().map(count_defaults).sum::<usize>()
        }
        Value::Array(items) => items.iter().map(count_defaults).sum(),
        _ => 0,
    }
}

fn defaults(properties: &Value) -> Vec<(String, Value)> {
    let properties = properties.as_object().into_iter().flatten();
    properties
        .filter_map(|(name, schema)| Some((name.clone(), schema.get("default")?.clone())))
        .collect()
}

#[test]
fn every_advertised_default_is_accepted() {
    let tools = CourtRulings::tool_router().list_all();
    let mut checked = 0;
    for tool in &tools {
        let schema = json!(tool.input_schema);
        for (name, default) in defaults(&schema["properties"]) {
            let call = Value::Object(Map::from_iter([(name.clone(), default)]));
            serde_json::from_value::<SearchParams>(call)
                .unwrap_or_else(|error| panic!("{name}: {error}"));
            checked += 1;
        }
        for (name, default) in defaults(&schema["properties"]["text"]["items"]["properties"]) {
            let mut rule = Map::from_iter([("words".to_string(), json!("szó"))]);
            rule.insert(name.clone(), default);
            serde_json::from_value::<TextRule>(Value::Object(rule))
                .unwrap_or_else(|error| panic!("{name}: {error}"));
            checked += 1;
        }
    }
    let all: usize = tools
        .iter()
        .map(|tool| count_defaults(&json!(tool.input_schema)))
        .sum();
    assert_eq!(checked, all, "a default sits where this test doesn't look");
    assert!(checked >= 3);
}

fn server() -> CourtRulings {
    let settings = Arc::new(Settings {
        data_dir: "/nonexistent".into(),
        ..Settings::default()
    });
    CourtRulings {
        site: site(),
        catalog: CatalogStore::new(&settings),
        settings,
    }
}

#[test]
fn the_instructions_are_short_and_point_to_the_guide() {
    let instructions = server().get_info().instructions.unwrap();
    assert!(instructions.chars().count() < 512, "{instructions}");
    assert!(instructions.contains("Call search_guide first"));
}

/// Every property name and enum value anywhere in a schema.
fn names(schema: &Value, found: &mut HashSet<String>) {
    match schema {
        Value::Object(map) => {
            if let Some(properties) = map.get("properties").and_then(Value::as_object) {
                found.extend(properties.keys().cloned());
            }
            let values = map.get("enum").and_then(Value::as_array);
            let values = values.into_iter().flatten().filter_map(Value::as_str);
            found.extend(values.map(String::from));
            map.values().for_each(|value| names(value, found));
        }
        Value::Array(items) => items.iter().for_each(|item| names(item, found)),
        _ => {}
    }
}

#[test]
fn the_guide_names_only_what_exists() {
    let mut known = HashSet::new();
    for tool in CourtRulings::tool_router().list_all() {
        known.insert(tool.name.to_string());
        names(&json!(tool.input_schema), &mut known);
    }
    let mut found = answer().list.unwrap().remove(0);
    found.kapcsolodo_hatarozatok = Some(vec![SiteRelated {
        kapcsolodo_ugyszam: Some("B.1/2020/2".into()),
        kapcsolodo_birosag: None,
    }]);
    let result = json!(Ruling::new(found, &site(), true));
    known.extend(result.as_object().unwrap().keys().cloned());

    let named: Vec<&str> = GUIDE.split('`').skip(1).step_by(2).collect();
    assert!(named.len() > 10);
    for name in named {
        assert!(known.contains(name), "`{name}` is in the guide only");
    }
}
