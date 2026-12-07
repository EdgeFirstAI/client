// SPDX-License-Identifier: Apache-2.0
// Copyright © 2025 Au-Zone Technologies. All Rights Reserved.

//! Validation of a launch value tree against the app schema.

use super::launch::{option_key, to_json};
use super::params::type_name;
use super::{AppSchema, LaunchValues, ParameterIssue, issue, join};
use crate::{SchemaField, SchemaFieldType, SchemaOption};
use serde_json::{Map, Value};

pub(super) fn validate(
    schema: &AppSchema,
    data: &Map<String, Value>,
    values: &LaunchValues,
) -> Vec<ParameterIssue> {
    let mut out = Vec::new();
    walk(&mut schema.fields().iter(), data, "", &mut out);
    check_weights(schema, data, values, &mut out);
    out
}

fn walk(
    fields: &mut dyn Iterator<Item = &SchemaField>,
    node: &Map<String, Value>,
    prefix: &str,
    out: &mut Vec<ParameterIssue>,
) {
    use SchemaFieldType::{
        Artifacts, Bool, Env, Group, Select, Selection, Snapshot, Trainer, Unknown, Upload,
    };
    let empty = Map::new();
    for field in fields {
        let Some(name) = field.name.as_deref() else {
            continue;
        };
        let path = join(prefix, name);
        match field.field_type {
            Some(Group) => walk(
                &mut field.children.iter(),
                child_map(node, name, &empty),
                &path,
                out,
            ),
            Some(Bool) if !field.children.is_empty() => {
                if node.get(name).is_some_and(Value::is_object) {
                    let mut children = field.children.iter().filter(|c| !c.show_on_false);
                    walk(&mut children, child_map(node, name, &empty), &path, out);
                } else {
                    let mut children = field.children.iter().filter(|c| c.show_on_false);
                    let off = format!("{name}__on_false");
                    walk(&mut children, child_map(node, &off, &empty), &path, out);
                }
            }
            Some(Select) => check_select(field, node, name, &path, out),
            Some(Trainer | Upload | Snapshot | Env | Selection | Artifacts | Unknown) => {
                if field.required {
                    out.push(issue(
                        &path,
                        format!(
                            "is required but this client cannot set a {} field",
                            type_name(field.field_type)
                        ),
                    ));
                }
            }
            _ if super::catalogue::is_settable(field) => {
                check_leaf(field, node.get(name), &path, out);
            }
            _ => {}
        }
    }
}

fn child_map<'m>(
    node: &'m Map<String, Value>,
    key: &str,
    empty: &'m Map<String, Value>,
) -> &'m Map<String, Value> {
    node.get(key).and_then(Value::as_object).unwrap_or(empty)
}

fn is_empty(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null) => true,
        Some(Value::String(s)) => s.is_empty(),
        Some(Value::Array(a)) => a.is_empty(),
        Some(Value::Object(o)) => o.is_empty(),
        Some(_) => false,
    }
}

fn check_leaf(
    field: &SchemaField,
    value: Option<&Value>,
    path: &str,
    out: &mut Vec<ParameterIssue>,
) {
    if field.required && is_empty(value) {
        out.push(issue(path, "is required"));
        return;
    }
    if !matches!(
        field.field_type,
        Some(SchemaFieldType::Slider | SchemaFieldType::Int | SchemaFieldType::Float)
    ) {
        return;
    }
    let Some(n) = value.and_then(Value::as_f64) else {
        return;
    };
    if let Some(min) = field.min
        && n < min
    {
        out.push(issue(path, format!("{n} is below the minimum {min}")));
    }
    if let Some(max) = field.max
        && n > max
    {
        out.push(issue(path, format!("{n} is above the maximum {max}")));
    }
}

fn same_value(a: &Value, b: &Value) -> bool {
    a == b
        || match (a.as_f64(), b.as_f64()) {
            (Some(x), Some(y)) => x == y,
            _ => false,
        }
}

fn display(value: &Value) -> String {
    match value {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

fn check_member(field: &SchemaField, value: &Value, path: &str, out: &mut Vec<ParameterIssue>) {
    let known = field.options.iter().any(|o| {
        o.name
            .as_ref()
            .is_some_and(|n| same_value(&to_json(n), value))
    });
    if !known {
        let names: Vec<String> = field
            .options
            .iter()
            .filter_map(|o| o.name.as_ref().map(option_key))
            .collect();
        out.push(issue(
            path,
            format!("'{}' is not one of: {}", display(value), names.join(", ")),
        ));
    }
}

fn check_select(
    field: &SchemaField,
    node: &Map<String, Value>,
    name: &str,
    path: &str,
    out: &mut Vec<ParameterIssue>,
) {
    let value = node.get(name);
    if !matches!(value, Some(Value::Null)) && field.required && is_empty(value) {
        out.push(issue(path, "is required"));
        return;
    }
    match value {
        None => {}
        Some(Value::Object(chosen)) if !field.multi_select => {
            for (key, inner) in chosen {
                let option: Option<&SchemaOption> = field
                    .options
                    .iter()
                    .find(|o| o.name.as_ref().map(option_key).as_deref() == Some(key));
                match option {
                    Some(option) => {
                        if let Some(inner) = inner.as_object() {
                            walk(&mut option.children.iter(), inner, path, out);
                        }
                    }
                    None => check_member(field, &Value::String(key.clone()), path, out),
                }
            }
        }
        Some(Value::Array(items)) if field.multi_select => {
            for item in items {
                check_member(field, item, path, out);
            }
        }
        Some(single) => check_member(field, single, path, out),
    }
}

/// A weights field with its dotted path and, when it sits in an inactive
/// branch, the branch that disables it.
struct WeightsSite<'f> {
    field: &'f SchemaField,
    path: String,
    inactive: Option<String>,
}

fn weights_sites<'f>(
    fields: &mut dyn Iterator<Item = &'f SchemaField>,
    node: Option<&Map<String, Value>>,
    prefix: &str,
    inactive: Option<&str>,
    out: &mut Vec<WeightsSite<'f>>,
) {
    use SchemaFieldType::{Bool, Group, Select, Weights};
    for field in fields {
        let Some(name) = field.name.as_deref() else {
            continue;
        };
        let path = join(prefix, name);
        let child = node.and_then(|n| n.get(name)).and_then(Value::as_object);
        match field.field_type {
            Some(Weights) => out.push(WeightsSite {
                field,
                path,
                inactive: inactive.map(str::to_string),
            }),
            Some(Group) => weights_sites(&mut field.children.iter(), child, &path, inactive, out),
            Some(Bool) => {
                let off_key = format!("{name}__on_false");
                let off = node
                    .and_then(|n| n.get(&off_key))
                    .and_then(Value::as_object);
                let (on_reason, off_reason) = if child.is_some() {
                    (None, Some(format!("'{path}', which is on")))
                } else {
                    (Some(format!("'{path}', which is off")), None)
                };
                weights_sites(
                    &mut field.children.iter().filter(|c| !c.show_on_false),
                    child,
                    &path,
                    inactive.or(on_reason.as_deref()),
                    out,
                );
                weights_sites(
                    &mut field.children.iter().filter(|c| c.show_on_false),
                    off,
                    &path,
                    inactive.or(off_reason.as_deref()),
                    out,
                );
            }
            Some(Select) => {
                for option in &field.options {
                    let Some(key) = option.name.as_ref().map(option_key) else {
                        continue;
                    };
                    let chosen = child.and_then(|m| m.get(&key)).and_then(Value::as_object);
                    let reason = chosen
                        .is_none()
                        .then(|| format!("option '{key}' of '{path}', which is not chosen"));
                    weights_sites(
                        &mut option.children.iter(),
                        chosen,
                        &path,
                        inactive.or(reason.as_deref()),
                        out,
                    );
                }
            }
            _ => {}
        }
    }
}

fn check_weights(
    schema: &AppSchema,
    data: &Map<String, Value>,
    values: &LaunchValues,
    out: &mut Vec<ParameterIssue>,
) {
    let session = values.weights_session.is_some();
    let artifact = values.weights_artifact.as_deref();
    let given = session || artifact.is_some();
    let mut sites = Vec::new();
    weights_sites(
        &mut schema.fields().iter(),
        Some(data),
        "",
        None,
        &mut sites,
    );
    let weights = match sites.iter().find(|site| site.inactive.is_none()) {
        Some(site) => site.field,
        None => {
            if !given {
                return;
            }
            let message = match sites.first() {
                Some(WeightsSite {
                    path,
                    inactive: Some(branch),
                    ..
                }) => format!("is not used: '{path}' is inside {branch}"),
                _ => {
                    let app = schema
                        .info()
                        .and_then(|i| i.name.as_deref())
                        .unwrap_or("this app");
                    format!("app '{app}' does not accept weights")
                }
            };
            out.push(issue("weights_session", message));
            return;
        }
    };
    if session && artifact.is_none() {
        out.push(issue(
            "weights_artifact",
            "is required with weights_session",
        ));
    }
    if let Some(artifact) = artifact {
        if !session {
            out.push(issue(
                "weights_session",
                "is required with weights_artifact",
            ));
        }
        check_artifact_filter(weights, artifact, out);
    }
}

fn check_artifact_filter(weights: &SchemaField, artifact: &str, out: &mut Vec<ParameterIssue>) {
    let Some(filter) = weights
        .extra
        .get("artifacts_filter")
        .and_then(Value::as_array)
    else {
        return;
    };
    let extensions: Vec<&str> = filter.iter().filter_map(Value::as_str).collect();
    if extensions.is_empty() {
        return;
    }
    let lower = artifact.to_lowercase();
    if extensions
        .iter()
        .any(|e| lower.ends_with(&e.to_lowercase()))
    {
        return;
    }
    let message = match extensions.as_slice() {
        [one] => format!("must be a {one} file"),
        many => format!("must be one of: {} files", many.join(", ")),
    };
    out.push(issue("weights_artifact", message));
}

#[cfg(test)]
mod tests {
    use super::super::test_util::*;
    use super::*;
    use crate::Parameter;
    use serde_json::json;

    fn p(path: &str, message: &str) -> ParameterIssue {
        ParameterIssue {
            path: path.into(),
            message: message.into(),
        }
    }

    fn inline(schema: Value) -> AppSchema {
        serde_json::from_value(schema).unwrap()
    }

    #[test]
    fn range_is_enforced_with_the_schema_limits() {
        let found = issues(
            MODELPACK,
            &[("trainer.train.epochs", Parameter::Integer(900))],
        );
        assert_eq!(
            found,
            [p("trainer.train.epochs", "900 is above the maximum 500")]
        );
        let found = issues(
            MODELPACK,
            &[("trainer.train.epochs", Parameter::Integer(0))],
        );
        assert_eq!(
            found,
            [p("trainer.train.epochs", "0 is below the minimum 1")]
        );
    }

    #[test]
    fn step_is_not_enforced() {
        build(MODELPACK, &[("augment.random_hsv", Parameter::Integer(33))]).unwrap();
    }

    #[test]
    fn option_membership_uses_the_chosen_option() {
        let found = issues(
            FUSION,
            &[
                ("input.radar.module", s("DRVEGRD-171")),
                ("input.radar.module.mode", s("ultra-short")),
            ],
        );
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].path, "input.radar.module.mode");
        assert!(
            found[0]
                .message
                .starts_with("'ultra-short' is not one of: short, medium, long"),
            "{}",
            found[0]
        );
    }

    #[test]
    fn select_value_matching_no_option_is_rejected() {
        let found = issues(MODELPACK, &[("export.opset", Parameter::Real(f64::NAN))]);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].path, "export.opset");
        assert!(found[0].message.contains("is not one of"), "{}", found[0]);
        let found = issues(MODELPACK, &[("export.opset", s("99"))]);
        assert_eq!(found.len(), 1, "{found:?}");
    }

    #[test]
    fn multi_select_coercion() {
        let schema = inline(json!([{
            "name": "m", "type": "select", "multi_select": true,
            "options": [{"name": "a"}, {"name": "b"}, {"name": "c"}]
        }]));
        let run = |v: &str| {
            let mut values = golden_values();
            values.params.insert("m".into(), s(v));
            schema.build_launch_data(&values)
        };
        assert_eq!(run(r#"["a","c"]"#).unwrap()["m"], json!(["a", "c"]));
        assert_eq!(run("a").unwrap_err(), [p("m", "expected a JSON array")]);
        let found = run(r#"["a","z"]"#).unwrap_err();
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].path, "m");
        assert!(found[0].message.contains("'z'"), "{}", found[0]);
    }

    #[test]
    fn required_walks_the_active_branch() {
        let schema = |default: bool| {
            inline(json!([{
                "name": "t", "type": "bool", "default": default,
                "children": [{"name": "x", "type": "text", "required": true}]
            }]))
        };
        let found = schema(true)
            .build_launch_data(&golden_values())
            .unwrap_err();
        assert_eq!(found, [p("t.x", "is required")]);
        schema(false).build_launch_data(&golden_values()).unwrap();
    }

    #[test]
    fn required_follows_the_off_branch() {
        let schema = inline(json!([{
            "name": "t", "type": "bool", "default": false,
            "children": [{"name": "y", "type": "text", "required": true, "show_on_false": true}]
        }]));
        let found = schema.build_launch_data(&golden_values()).unwrap_err();
        assert_eq!(found, [p("t.y", "is required")]);
    }

    #[test]
    fn required_unsupported_type_is_reported() {
        let schema = inline(json!([{"name": "u", "type": "upload", "required": true}]));
        let found = schema.build_launch_data(&golden_values()).unwrap_err();
        assert_eq!(
            found,
            [p(
                "u",
                "is required but this client cannot set a upload field"
            )]
        );
    }

    #[test]
    fn weights_need_both_parts() {
        let mut values = golden_values();
        values.weights_session = Some(crate::TrainingSessionID::from(1));
        let found = schema(MODELPACK).build_launch_data(&values).unwrap_err();
        assert_eq!(
            found,
            [p("weights_artifact", "is required with weights_session")]
        );

        let mut values = golden_values();
        values.weights_artifact = Some("best.keras".into());
        let found = schema(MODELPACK).build_launch_data(&values).unwrap_err();
        assert!(
            found.contains(&p("weights_session", "is required with weights_artifact")),
            "{found:?}"
        );

        let mut values = golden_values();
        values.weights_session = Some(crate::TrainingSessionID::from(1));
        values.weights_artifact = Some("best.pt".into());
        let found = schema(FUSION).build_launch_data(&values).unwrap_err();
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].path, "weights_session");
        assert!(
            found[0].message.contains("does not accept weights"),
            "{}",
            found[0]
        );
    }

    #[test]
    fn weights_artifact_must_match_the_filter() {
        let mut values = golden_values();
        values.weights_session = Some(crate::TrainingSessionID::from(1));
        values.weights_artifact = Some("best.pt".into());
        let found = schema(MODELPACK).build_launch_data(&values).unwrap_err();
        assert_eq!(found, [p("weights_artifact", "must be a .keras file")]);

        values.weights_artifact = Some("BEST.KERAS".into());
        schema(MODELPACK).build_launch_data(&values).unwrap();

        values.weights_artifact = Some("best.keras".into());
        schema(MODELPACK).build_launch_data(&values).unwrap();

        values.weights_artifact = Some("best.onnx".into());
        let found = schema(ULTRALYTICS).build_launch_data(&values).unwrap_err();
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].message.starts_with("must be a "), "{}", found[0]);
    }

    #[test]
    fn several_extensions_are_listed() {
        let schema = inline(json!([{
            "name": "w", "type": "weights", "artifacts_filter": [".a", ".b"]
        }]));
        let mut values = golden_values();
        values.weights_session = Some(crate::TrainingSessionID::from(1));
        values.weights_artifact = Some("x.c".into());
        let found = schema.build_launch_data(&values).unwrap_err();
        assert_eq!(
            found,
            [p("weights_artifact", "must be one of: .a, .b files")]
        );
    }

    fn weights_values(pairs: &[(&str, Parameter)]) -> LaunchValues {
        let mut values = golden_values();
        values.weights_session = Some(crate::TrainingSessionID::from(1));
        values.weights_artifact = Some("best.keras".into());
        for (k, v) in pairs {
            values.params.insert((*k).to_string(), v.clone());
        }
        values
    }

    fn toggled_weights(default: bool, show_on_false: bool) -> AppSchema {
        inline(json!([{
            "name": "trainer", "type": "group", "children": [{
                "name": "train", "type": "bool", "default": default,
                "children": [
                    {"name": "epochs", "type": "int", "default": 10},
                    {"name": "weights", "type": "weights", "show_on_false": show_on_false}
                ]
            }]
        }]))
    }

    #[test]
    fn weights_under_an_off_toggle_are_not_used() {
        let found = toggled_weights(false, false)
            .build_launch_data(&weights_values(&[]))
            .unwrap_err();
        assert_eq!(
            found,
            [p(
                "weights_session",
                "is not used: 'trainer.train.weights' is inside 'trainer.train', which is off"
            )]
        );

        toggled_weights(true, false)
            .build_launch_data(&weights_values(&[]))
            .unwrap();
        toggled_weights(false, false)
            .build_launch_data(&weights_values(&[(
                "trainer.train",
                Parameter::Boolean(true),
            )]))
            .unwrap();
    }

    #[test]
    fn weights_under_an_off_branch_are_not_used_while_on() {
        let found = toggled_weights(false, true)
            .build_launch_data(&weights_values(&[(
                "trainer.train",
                Parameter::Boolean(true),
            )]))
            .unwrap_err();
        assert_eq!(
            found,
            [p(
                "weights_session",
                "is not used: 'trainer.train.weights' is inside 'trainer.train', which is on"
            )]
        );
        toggled_weights(false, true)
            .build_launch_data(&weights_values(&[]))
            .unwrap();
    }

    #[test]
    fn weights_under_an_unchosen_option_are_not_used() {
        let schema = inline(json!([{
            "name": "mode", "type": "select", "default": "scratch",
            "options": [
                {"name": "scratch", "children": [{"name": "epochs", "type": "int", "default": 1}]},
                {"name": "finetune", "children": [{"name": "weights", "type": "weights"}]}
            ]
        }]));
        let found = schema.build_launch_data(&weights_values(&[])).unwrap_err();
        assert_eq!(
            found,
            [p(
                "weights_session",
                "is not used: 'mode.weights' is inside option 'finetune' of 'mode', which is not chosen"
            )]
        );
        let data = schema
            .build_launch_data(&weights_values(&[("mode", s("finetune"))]))
            .unwrap();
        assert_eq!(
            data["mode"],
            json!({"finetune":{"weights":{"weights_session":"t-1","weights_artifact":"best.keras"}}})
        );
    }

    #[test]
    fn every_issue_is_reported_at_once() {
        let found = issues(
            MODELPACK,
            &[
                ("trainer.train.epochs", Parameter::Integer(900)),
                ("model.model_sise", s("small")),
                ("input.letterbox", s("maybe")),
            ],
        );
        let paths: Vec<_> = found.iter().map(|i| i.path.as_str()).collect();
        assert_eq!(
            paths,
            [
                "input.letterbox",
                "model.model_sise",
                "trainer.train.epochs"
            ]
        );
    }
}
