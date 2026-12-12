// SPDX-License-Identifier: AGPL-3.0-or-later
//! Lossless factoring of generated JSON Schema constraints.
//!
//! Keep descriptions, defaults, names and validation limits. Only remove a type
//! already implied by string/boolean/null enum values, or move constraints shared
//! by every object alternative to their parent. Do not visit example/default data.
use serde_json::Value;
use std::collections::BTreeSet;

pub(crate) fn factor(schema: &mut Value) {
    factor_inner(schema, false);
}

/// Compatibility option for clients that require explicit enum/const types.
/// Object-union factoring still applies; no descriptions or defaults change.
pub(crate) fn factor_preserving_enum_types(schema: &mut Value) {
    factor_inner(schema, true);
}

fn factor_inner(schema: &mut Value, preserve_enum_types: bool) {
    let Some(object) = schema.as_object_mut() else {
        return;
    };
    for key in [
        "$defs",
        "properties",
        "patternProperties",
        "dependentSchemas",
    ] {
        if let Some(Value::Object(map)) = object.get_mut(key) {
            for child in map.values_mut() {
                factor_inner(child, preserve_enum_types);
            }
        }
    }
    for key in ["oneOf", "anyOf", "allOf", "prefixItems"] {
        if let Some(Value::Array(items)) = object.get_mut(key) {
            for child in items {
                factor_inner(child, preserve_enum_types);
            }
        }
    }
    for key in [
        "items",
        "additionalProperties",
        "contains",
        "propertyNames",
        "not",
        "if",
        "then",
        "else",
        "unevaluatedProperties",
        "unevaluatedItems",
    ] {
        if let Some(child) = object.get_mut(key) {
            factor_inner(child, preserve_enum_types);
        }
    }
    // No numeric shortcut: JSON Schema's numeric equality and Rust's JSON
    // number representation differ. A small, proven rule is enough here.
    let implied = |value: &Value, kind: &str| match kind {
        "string" => value.is_string(),
        "boolean" => value.is_boolean(),
        "null" => value.is_null(),
        _ => false,
    };
    let redundant_type = object
        .get("type")
        .and_then(Value::as_str)
        .is_some_and(|kind| {
            if let Some(value) = object.get("const") {
                implied(value, kind)
            } else if let Some(Value::Array(values)) = object.get("enum") {
                !values.is_empty() && values.iter().all(|value| implied(value, kind))
            } else {
                false
            }
        });
    if redundant_type && !preserve_enum_types {
        object.remove("type");
    }

    for key in ["oneOf", "anyOf"] {
        // Keeping an existing incompatible parent type is important. Moving an
        // object type over it would turn an impossible schema into a valid one.
        if object.get("type").is_some_and(|kind| kind != "object") {
            continue;
        }
        let Some(Value::Array(branches)) = object.get(key) else {
            continue;
        };
        if branches.is_empty()
            || !branches
                .iter()
                .all(|branch| branch.get("type").is_some_and(|kind| kind == "object"))
        {
            continue;
        }
        let mut common: BTreeSet<String> = branches[0]
            .get("required")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect();
        for branch in branches.iter().skip(1) {
            let names: BTreeSet<String> = branch
                .get("required")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect();
            common.retain(|name| names.contains(name));
        }
        object.insert("type".into(), Value::String("object".into()));
        if !common.is_empty() {
            let mut required: BTreeSet<String> = object
                .get("required")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect();
            required.extend(common.iter().cloned());
            object.insert(
                "required".into(),
                Value::Array(required.into_iter().map(Value::String).collect()),
            );
        }
        let Some(Value::Array(branches)) = object.get_mut(key) else {
            unreachable!()
        };
        for branch in branches {
            let branch = branch.as_object_mut().expect("object schema");
            branch.remove("type");
            if let Some(Value::Array(required)) = branch.get_mut("required") {
                required.retain(|name| !name.as_str().is_some_and(|name| common.contains(name)));
                if required.is_empty() {
                    branch.remove("required");
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn equivalent(mut schema: Value, values: &[Value]) {
        let original = schema.clone();
        factor(&mut schema);
        for value in values {
            assert_eq!(
                crate::schema::check(&original, value, &original, "original").is_ok(),
                crate::schema::check(&schema, value, &schema, "factored").is_ok(),
                "value {value}, original {original}, factored {schema}"
            );
        }
    }
    #[test]
    fn factoring_keeps_object_union_types_required_fields_and_annotations() {
        for key in ["oneOf", "anyOf"] {
            let schema = json!({key:[
                {"type":"object","properties":{"op":{"type":"string","const":"a"},"id":{"type":"string"}},"required":["op","id"]},
                {"type":"object","properties":{"op":{"type":"string","const":"b"}},"required":["op"]}
            ],"description":"All words stay.","default":{"type":"string","const":"example"}});
            let mut compact = schema.clone();
            factor(&mut compact);
            assert_eq!(compact["description"], schema["description"]);
            assert_eq!(compact["default"], schema["default"]);
            assert_eq!(compact["type"], "object");
            assert_eq!(compact["required"], json!(["op"]));
            assert!(compact[key][0].get("type").is_none());
            assert_eq!(compact[key][0]["required"], json!(["id"]));
            assert!(compact[key][1].get("required").is_none());
            equivalent(
                schema,
                &[
                    json!(null),
                    json!(false),
                    json!(2),
                    json!("a"),
                    json!([]),
                    json!({}),
                    json!({"op":"a"}),
                    json!({"op":"a","id":"x"}),
                    json!({"op":"a","id":null}),
                    json!({"op":"b"}),
                    json!({"op":"c"}),
                ],
            );
        }
    }
    #[test]
    fn enum_types_are_removed_only_when_implied_without_touching_data() {
        for schema in [
            json!({"type":"string","enum":["a","b"]}),
            json!({"type":"boolean","const":true}),
            json!({"type":"null","const":null}),
        ] {
            let mut got = schema.clone();
            factor(&mut got);
            assert!(got.get("type").is_none());
            equivalent(
                schema,
                &[
                    json!(null),
                    json!(true),
                    json!(false),
                    json!(1),
                    json!(1.0),
                    json!("a"),
                    json!("b"),
                    json!({}),
                    json!([]),
                ],
            );
        }
        for schema in [
            json!({"type":"integer","const":1}),
            json!({"type":"string","enum":[]}),
            json!({"type":"string","const":null}),
            json!({"type":"string","enum":["a",null]}),
            json!({"type":"number","enum":[1,2]}),
        ] {
            let mut got = schema.clone();
            factor(&mut got);
            assert_eq!(got, schema);
        }
        let mut schema = json!({"type":"object","examples":[{"type":"string","const":"keep"}],"properties":{"choice":{"type":"string","enum":["x","y"],"default":"x"}}});
        let original = schema.clone();
        factor(&mut schema);
        assert_eq!(schema["examples"], original["examples"]);
        assert_eq!(schema["properties"]["choice"]["default"], "x");
    }
    #[test]
    fn incompatible_or_mixed_types_and_noncommon_requirements_stay_exact() {
        for schema in [
            json!({"type":"string","oneOf":[{"type":"object","required":["op"]},{"type":"object","required":["op"]}]}),
            json!({"oneOf":[{"type":"object","required":["a"]},{"type":"string"}]}),
            json!({"oneOf":[]}),
        ] {
            let mut got = schema.clone();
            factor(&mut got);
            assert_eq!(got, schema);
        }
        let schema = json!({"type":"object","required":["outer"],"oneOf":[{"type":"object","properties":{"outer":{},"a":{}},"required":["a"]},{"type":"object","properties":{"outer":{},"b":{}},"required":["b"]}]});
        equivalent(
            schema,
            &[
                json!({}),
                json!({"a":1}),
                json!({"outer":0,"a":1}),
                json!({"outer":0,"b":1}),
                json!({"outer":0,"a":1,"b":1}),
                json!(null),
            ],
        );
    }
    #[test]
    fn factoring_oneof_overlap_stays_invalid_and_ref_branches_block_hoisting() {
        let original = json!({"oneOf":[
            {"type":"object","properties":{"op":{"type":"string","const":"a"}},"required":["op"]},
            {"type":"object","properties":{"op":{"type":"string","const":"a"}},"required":["op"]}
        ]});
        equivalent(
            original.clone(),
            &[json!({"op":"a"}), json!({"op":"b"}), json!(null)],
        );
        let mut factored = original;
        factor(&mut factored);
        assert!(crate::schema::check(&factored, &json!({"op":"a"}), &factored, "overlap").is_err());
        let mut referenced = json!({"$defs":{"S":{"type":"object","properties":{"op":{"type":"string","const":"a"}},"required":["op"]}},"oneOf":[{"$ref":"#/$defs/S"},{"type":"object","properties":{"op":{"type":"string","const":"b"}},"required":["op"]}]});
        let original = referenced.clone();
        factor(&mut referenced);
        assert!(referenced.get("type").is_none());
        assert_eq!(referenced["oneOf"][1]["type"], "object");
        equivalent(
            original,
            &[
                json!({"op":"a"}),
                json!({"op":"b"}),
                json!({"op":"c"}),
                json!(null),
            ],
        );
        let old_draft = json!({"definitions":{"S":{"type":"string","const":"x"}}});
        let mut unchanged = old_draft.clone();
        factor(&mut unchanged);
        assert_eq!(old_draft, unchanged);
    }

    #[test]
    fn shared_required_already_in_parent_is_neither_duplicated_nor_lost() {
        let original = json!({"type":"object","required":["outer","op"],"oneOf":[
            {"type":"object","properties":{"op":{"type":"string","const":"a"},"left":{}},"required":["op","left"]},
            {"type":"object","properties":{"op":{"type":"string","const":"b"},"right":{}},"required":["op","right"]}
        ]});
        for preserve in [false, true] {
            let mut factored = original.clone();
            if preserve {
                factor_preserving_enum_types(&mut factored);
            } else {
                factor(&mut factored);
            }
            assert_eq!(factored["required"], json!(["op", "outer"]));
            assert_eq!(factored["oneOf"][0]["required"], json!(["left"]));
            assert_eq!(factored["oneOf"][1]["required"], json!(["right"]));
            for value in [
                json!({}),
                json!({"op":"a","left":1}),
                json!({"outer":0,"op":"a","left":1}),
                json!({"outer":0,"op":"b","right":1}),
                json!({"outer":0,"op":"b"}),
                json!(null),
            ] {
                assert_eq!(
                    crate::schema::check(&original, &value, &original, "original").is_ok(),
                    crate::schema::check(&factored, &value, &factored, "factored").is_ok()
                );
            }
        }
    }

    #[test]
    fn explicit_enum_type_fallback_keeps_types_without_touching_annotations() {
        let original = json!({"type":"object","properties":{"op":{"type":"string","const":"a","description":"Kept"},"choice":{"type":"string","enum":["x","y"],"default":"x"}}});
        let mut preserved = original.clone();
        factor_preserving_enum_types(&mut preserved);
        assert_eq!(preserved, original);
        let mut compact = original;
        factor(&mut compact);
        assert!(compact["properties"]["op"].get("type").is_none());
        assert_eq!(
            preserved["properties"]["op"]["description"],
            compact["properties"]["op"]["description"]
        );
    }
}
