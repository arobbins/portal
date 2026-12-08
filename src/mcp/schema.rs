use schemars::Schema;
use serde_json::{Map, Value};

use crate::api::openapi::without_meta;

const DEFINITIONS: &str = "$defs";
const REFERENCE: &str = "$ref";
const LOCAL_PREFIX: &str = "#/$defs/";
const MAX_DEPTH: usize = 32;

pub(super) fn self_contained(schema: &Schema) -> Value {
    let mut value = without_meta(schema);
    let definitions = value
        .as_object_mut()
        .and_then(|root| root.remove(DEFINITIONS))
        .unwrap_or(Value::Null);
    inline(&mut value, &definitions, 0);
    value
}

fn inline(value: &mut Value, definitions: &Value, depth: usize) {
    if depth > MAX_DEPTH {
        return;
    }
    match value {
        Value::Object(object) => {
            let mut expansions = 0;
            while let Some(definition) = referenced(object, definitions) {
                object.remove(REFERENCE);
                for (key, field) in definition {
                    object.entry(key).or_insert(field);
                }
                expansions += 1;
                if expansions > MAX_DEPTH {
                    break;
                }
            }
            for field in object.values_mut() {
                inline(field, definitions, depth + 1);
            }
        }
        Value::Array(items) => {
            for item in items {
                inline(item, definitions, depth + 1);
            }
        }
        _ => {}
    }
}

fn referenced(object: &Map<String, Value>, definitions: &Value) -> Option<Map<String, Value>> {
    let name = object
        .get(REFERENCE)?
        .as_str()?
        .strip_prefix(LOCAL_PREFIX)?;
    definitions.get(name)?.as_object().cloned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn references_are_replaced_by_their_definitions() {
        let schema: Schema = serde_json::from_value(json!({
            "$schema": "https://json-schema.org/draft/2020-12/schema",
            "type": "object",
            "properties": {
                "plan": { "$ref": "#/$defs/Plan", "description": "The plan." },
                "plans": { "type": "array", "items": { "$ref": "#/$defs/Plan" } },
                "maybe": { "anyOf": [{ "$ref": "#/$defs/Alias" }, { "type": "null" }] },
            },
            "$defs": {
                "Plan": {
                    "type": "object",
                    "description": "A plan.",
                    "properties": { "period": { "$ref": "#/$defs/Period" } },
                },
                "Period": { "type": "string", "enum": ["month", "year"] },
                "Alias": { "$ref": "#/$defs/Period" },
            },
        }))
        .unwrap();

        let inlined = self_contained(&schema);
        let text = inlined.to_string();

        assert!(!text.contains("$ref") && !text.contains("$defs"), "{text}");
        assert_eq!(inlined["properties"]["plan"]["description"], "The plan.");
        assert_eq!(
            inlined["properties"]["plans"]["items"]["properties"]["period"]["enum"],
            json!(["month", "year"])
        );
        assert_eq!(inlined["properties"]["maybe"]["anyOf"][0]["type"], "string");
        assert!(inlined.get("$schema").is_none());
    }
}
