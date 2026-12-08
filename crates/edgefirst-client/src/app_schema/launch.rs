// SPDX-License-Identifier: Apache-2.0
// Copyright © 2025 Au-Zone Technologies. All Rights Reserved.

//! Construction of the `job.run` data object for an app launch.

use super::{AppSchema, ParameterIssue, params::Applier, validate::validate};
use crate::{
    AnnotationSetID, DatasetID, ExperimentID, Parameter, ProjectID, SchemaField, SchemaFieldType,
    TrainingSessionID,
};
use serde_json::{Map, Value, json};
use std::collections::HashMap;

/// Values supplied for an app launch.
#[derive(Debug, Clone)]
pub struct LaunchValues {
    /// Job name.
    pub job_name: String,
    /// Training session name; the job name is used when `None`.
    pub session_name: Option<String>,
    /// Training session description.
    pub session_description: Option<String>,
    /// Project the session is filed under.
    pub project_id: ProjectID,
    /// Experiment the session belongs to.
    pub experiment_id: ExperimentID,
    /// Dataset to train on.
    pub dataset_id: DatasetID,
    /// Project that owns the dataset.
    pub dataset_project_id: ProjectID,
    /// Annotation set to train on.
    pub annotation_set_id: AnnotationSetID,
    /// Dataset version tag; `None` selects the dataset's current state.
    pub tag_name: Option<String>,
    /// Name of the training group.
    pub train_group: String,
    /// Name of the validation group.
    pub val_group: String,
    /// Session whose weights initialise the model.
    pub weights_session: Option<TrainingSessionID>,
    /// Weights artifact within `weights_session`.
    pub weights_artifact: Option<String>,
    /// Parameter overrides keyed by dotted path.
    pub params: HashMap<String, Parameter>,
}

impl AppSchema {
    /// Builds the `data` object of a `job.run` request for `values`.
    ///
    /// # Errors
    ///
    /// Returns the problems found in `values.params`.
    pub fn build_launch_data(
        &self,
        values: &LaunchValues,
    ) -> Result<Map<String, Value>, Vec<ParameterIssue>> {
        let mut data = seed_fields(self.fields());
        let mut applier = Applier::new(self.fields(), &mut data, &values.params);
        applier.run();
        let mut issues = applier.issues;
        place_widgets(self.fields(), &mut data, values);
        apply_active(self.fields(), &mut data);
        issues.extend(validate(self, &data, values));
        insert_root_ids(&mut data, values);
        if issues.is_empty() {
            Ok(data)
        } else {
            issues.sort_by(|a, b| a.path.cmp(&b.path));
            Err(issues)
        }
    }
}

pub(super) fn to_json(p: &Parameter) -> Value {
    serde_json::to_value(p).unwrap_or(Value::Null)
}

fn truthy(p: Option<&Parameter>) -> bool {
    match p {
        None => false,
        Some(Parameter::Boolean(b)) => *b,
        Some(Parameter::Integer(i)) => *i != 0,
        Some(Parameter::Real(f)) => *f != 0.0 && !f.is_nan(),
        Some(Parameter::String(s)) => !s.is_empty(),
        Some(Parameter::Array(_) | Parameter::Object(_)) => true,
    }
}

pub(super) fn option_key(p: &Parameter) -> String {
    match p {
        Parameter::String(s) => s.clone(),
        Parameter::Integer(i) => i.to_string(),
        Parameter::Real(f) => f.to_string(),
        Parameter::Boolean(b) => b.to_string(),
        other => to_json(other).to_string(),
    }
}

pub(super) fn seed_fields(fields: &[SchemaField]) -> Map<String, Value> {
    let mut out = Map::new();
    for field in fields {
        let Some(name) = field.name.as_deref() else {
            continue;
        };
        seed_field(field, name, &mut out);
    }
    out
}

fn seed_field(field: &SchemaField, name: &str, out: &mut Map<String, Value>) {
    use SchemaFieldType::{Bool, Float, Group, Int, Select, Slider, Weights};
    match field.field_type {
        Some(Group) => {
            out.insert(
                name.to_string(),
                Value::Object(seed_fields(&field.children)),
            );
        }
        Some(Slider | Int | Float) => {
            if let Some(d) = &field.default {
                out.insert(name.to_string(), to_json(d));
            }
        }
        Some(Select) => seed_select(field, name, out),
        Some(Bool) => seed_bool(field, name, out),
        Some(Weights) => {
            out.insert(name.to_string(), json!({}));
        }
        _ => {}
    }
}

fn seed_select(field: &SchemaField, name: &str, out: &mut Map<String, Value>) {
    let Some(default) = &field.default else {
        return;
    };
    if field.multi_select || field.options.iter().all(|o| o.children.is_empty()) {
        out.insert(name.to_string(), to_json(default));
        return;
    }
    let key = option_key(default);
    let children = field
        .options
        .iter()
        .find(|o| o.name.as_ref().map(option_key).as_deref() == Some(key.as_str()))
        .map(|o| o.children.as_slice())
        .unwrap_or_default();
    let mut wrapper = Map::new();
    wrapper.insert(key, Value::Object(seed_fields(children)));
    out.insert(name.to_string(), Value::Object(wrapper));
}

fn on_children(field: &SchemaField) -> Vec<SchemaField> {
    field
        .children
        .iter()
        .filter(|c| !c.show_on_false)
        .cloned()
        .collect()
}

fn off_children(field: &SchemaField) -> Vec<SchemaField> {
    field
        .children
        .iter()
        .filter(|c| c.show_on_false)
        .cloned()
        .collect()
}

fn seed_bool(field: &SchemaField, name: &str, out: &mut Map<String, Value>) {
    let on = truthy(field.default.as_ref());
    if field.children.is_empty() {
        out.insert(name.to_string(), Value::Bool(on));
    } else {
        set_toggle(field, name, on, out);
    }
}

pub(super) fn set_toggle(field: &SchemaField, name: &str, on: bool, out: &mut Map<String, Value>) {
    let off_key = format!("{name}__on_false");
    if on {
        out.remove(&off_key);
        if !out.get(name).is_some_and(Value::is_object) {
            out.insert(
                name.to_string(),
                Value::Object(seed_fields(&on_children(field))),
            );
        }
    } else {
        out.remove(name);
        let off = off_children(field);
        if !off.is_empty() && !out.get(&off_key).is_some_and(Value::is_object) {
            out.insert(off_key, Value::Object(seed_fields(&off)));
        }
    }
}

pub(super) fn has_option_children(field: &SchemaField) -> bool {
    !field.multi_select && field.options.iter().any(|o| !o.children.is_empty())
}

pub(super) fn find_option<'f>(
    field: &'f SchemaField,
    key: &str,
) -> Option<&'f crate::SchemaOption> {
    field
        .options
        .iter()
        .find(|o| o.name.as_ref().map(option_key).as_deref() == Some(key))
}

fn place_widgets(fields: &[SchemaField], node: &mut Map<String, Value>, values: &LaunchValues) {
    use SchemaFieldType::{Bool, Dataset, Experiment, Group, Select, Text, Weights};
    for field in fields {
        let Some(name) = field.name.as_deref() else {
            continue;
        };
        match field.field_type {
            Some(Text) if name == "session_name" => {
                let v = values.session_name.as_ref().unwrap_or(&values.job_name);
                node.insert(name.to_string(), json!(v));
            }
            Some(Text) if name == "session_description" => {
                if let Some(d) = &values.session_description {
                    node.insert(name.to_string(), json!(d));
                }
            }
            Some(Dataset) => {
                node.insert(
                    name.to_string(),
                    json!({
                        "dataset_id": values.dataset_id.value(),
                        "project_id": values.dataset_project_id.value(),
                        "tag_name": values.tag_name.clone().unwrap_or_default(),
                        "annotation_set_id": values.annotation_set_id.value(),
                        "train_group_name": values.train_group,
                        "val_group_name": values.val_group,
                    }),
                );
            }
            Some(Experiment) => {
                node.insert(name.to_string(), json!(values.experiment_id.value()));
            }
            Some(Weights) => {
                let widget = match &values.weights_session {
                    Some(session) => json!({
                        "weights_session": session.to_string(),
                        "weights_artifact": values.weights_artifact,
                    }),
                    None => json!({}),
                };
                node.insert(name.to_string(), widget);
            }
            Some(Group) => {
                let child = node
                    .entry(name.to_string())
                    .or_insert_with(|| Value::Object(Map::new()));
                if let Value::Object(m) = child {
                    place_widgets(&field.children, m, values);
                }
            }
            Some(Bool) => {
                if let Some(Value::Object(m)) = node.get_mut(name) {
                    place_widgets(&on_children(field), m, values);
                }
                if let Some(Value::Object(m)) = node.get_mut(&format!("{name}__on_false")) {
                    place_widgets(&off_children(field), m, values);
                }
            }
            Some(Select) => {
                if let Some(Value::Object(m)) = node.get_mut(name) {
                    for option in &field.options {
                        let Some(key) = option.name.as_ref().map(option_key) else {
                            continue;
                        };
                        if let Some(Value::Object(c)) = m.get_mut(&key) {
                            place_widgets(&option.children, c, values);
                        }
                    }
                }
            }
            _ => {}
        }
    }
}

fn apply_active(fields: &[SchemaField], node: &mut Map<String, Value>) {
    use SchemaFieldType::{Bool, Group, Select};
    for field in fields {
        let Some(name) = field.name.as_deref() else {
            continue;
        };
        match field.field_type {
            Some(Group) => {
                if let Some(Value::Object(m)) = node.get_mut(name) {
                    apply_active(&field.children, m);
                }
            }
            Some(Bool) => {
                if node.contains_key(name) {
                    node.remove(&format!("{name}__on_false"));
                    if let Some(Value::Object(m)) = node.get_mut(name) {
                        apply_active(&field.children, m);
                    }
                }
            }
            Some(Select) => {
                if let Some(Value::Object(m)) = node.get_mut(name) {
                    let chosen = if m.len() == 1 {
                        m.keys().next().cloned()
                    } else {
                        field.default.as_ref().map(option_key)
                    };
                    if has_option_children(field)
                        && let Some(chosen) = &chosen
                    {
                        m.retain(|k, _| k == chosen);
                    }
                    for option in &field.options {
                        let Some(key) = option.name.as_ref().map(option_key) else {
                            continue;
                        };
                        if let Some(Value::Object(c)) = m.get_mut(&key) {
                            apply_active(&option.children, c);
                        }
                    }
                }
            }
            _ => {}
        }
    }
}
fn insert_root_ids(data: &mut Map<String, Value>, values: &LaunchValues) {
    data.insert("project_id".into(), json!(values.project_id.value()));
    data.insert("experiment_id".into(), json!(values.experiment_id.value()));
    data.insert("dataset_id".into(), json!(values.dataset_id.value()));
    data.insert(
        "annotation_set_id".into(),
        json!(values.annotation_set_id.value()),
    );
    data.insert("train_group_name".into(), json!(values.train_group));
    data.insert("val_group_name".into(), json!(values.val_group));
    if let Some(tag) = values.tag_name.as_deref().filter(|t| !t.is_empty()) {
        data.insert("dataset_tag".into(), json!(tag));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app_schema::test_util::*;

    fn check_golden(app: &str, golden: &str) {
        let golden: Value = serde_json::from_str(golden).unwrap();
        let data = schema(app).build_launch_data(&golden_values()).unwrap();
        assert_eq!(Value::Object(data), golden["data"]);
    }

    #[test]
    fn modelpack_defaults_match_the_ui_payload() {
        check_golden(MODELPACK, MODELPACK_GOLDEN);
    }

    #[test]
    fn fusion_defaults_match_the_ui_payload() {
        check_golden(FUSION, FUSION_GOLDEN);
    }

    #[test]
    fn ultralytics_defaults_match_the_ui_payload() {
        check_golden(ULTRALYTICS, ULTRALYTICS_GOLDEN);
    }

    #[test]
    fn head_sends_an_empty_widget_tag_and_no_root_tag() {
        let mut values = golden_values();
        values.tag_name = None;
        let data = schema(MODELPACK).build_launch_data(&values).unwrap();
        assert_eq!(data["source_dataset"]["dataset"]["tag_name"], json!(""));
        assert!(!data.contains_key("dataset_tag"));
    }

    #[test]
    fn weights_widget_carries_session_and_artifact() {
        let mut values = golden_values();
        values.weights_session = Some(TrainingSessionID::from(0xabc));
        values.weights_artifact = Some("best.keras".into());
        let data = schema(MODELPACK).build_launch_data(&values).unwrap();
        assert_eq!(
            data["trainer"]["weights"],
            json!({"weights_session":"t-abc","weights_artifact":"best.keras"})
        );
    }

    #[test]
    fn session_fields_follow_the_request() {
        let mut values = golden_values();
        values.session_name = Some("run 1".into());
        values.session_description = Some("d".into());
        let data = schema(MODELPACK).build_launch_data(&values).unwrap();
        assert_eq!(
            data["session"],
            json!({"session_name":"run 1","session_description":"d"})
        );
    }

    #[test]
    fn show_on_false_children_are_seeded_while_off() {
        let build = |default: bool| {
            let schema: AppSchema = serde_json::from_value(json!([{
                "name": "g", "type": "group", "children": [{
                    "name": "t", "type": "bool", "default": default,
                    "children": [
                        {"name": "on", "type": "int", "default": 1},
                        {"name": "off", "type": "int", "default": 2, "show_on_false": true}
                    ]
                }]
            }]))
            .unwrap();
            schema.build_launch_data(&golden_values()).unwrap()
        };
        assert_eq!(build(false)["g"], json!({"t__on_false":{"off":2}}));
        assert_eq!(build(true)["g"], json!({"t":{"on":1}}));
    }

    fn weights_values() -> LaunchValues {
        let mut values = golden_values();
        values.weights_session = Some(TrainingSessionID::from(0xabc));
        values.weights_artifact = Some("best.keras".into());
        values
    }

    fn toggled_weights_schema(show_on_false: bool) -> AppSchema {
        serde_json::from_value(json!([{
            "name": "trainer", "type": "group", "children": [{
                "name": "train", "type": "bool", "default": false,
                "children": [
                    {"name": "epochs", "type": "int", "default": 10},
                    {"name": "weights", "type": "weights", "show_on_false": show_on_false}
                ]
            }]
        }]))
        .unwrap()
    }

    #[test]
    fn widgets_are_placed_under_a_toggle_switched_on_by_a_param() {
        let mut values = weights_values();
        values
            .params
            .insert("trainer.train.epochs".into(), Parameter::Integer(3));
        let data = toggled_weights_schema(false)
            .build_launch_data(&values)
            .unwrap();
        assert_eq!(
            data["trainer"],
            json!({"train":{
                "epochs":3,
                "weights":{"weights_session":"t-abc","weights_artifact":"best.keras"}
            }})
        );
    }

    #[test]
    fn widgets_are_placed_under_an_off_branch() {
        let data = toggled_weights_schema(true)
            .build_launch_data(&weights_values())
            .unwrap();
        assert_eq!(
            data["trainer"],
            json!({"train__on_false":{
                "weights":{"weights_session":"t-abc","weights_artifact":"best.keras"}
            }})
        );
    }

    #[test]
    fn session_widgets_require_text_fields() {
        let schema: AppSchema = serde_json::from_value(json!([{
            "name": "session_name", "type": "group",
            "children": [{"name": "n", "type": "int", "default": 1}]
        }]))
        .unwrap();
        let data = schema.build_launch_data(&golden_values()).unwrap();
        assert_eq!(data["session_name"], json!({"n":1}));
    }
}
