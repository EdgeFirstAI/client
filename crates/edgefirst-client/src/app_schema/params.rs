// SPDX-License-Identifier: Apache-2.0
// Copyright © 2025 Au-Zone Technologies. All Rights Reserved.

//! Dotted-path parameter resolution, coercion and application.

use super::launch::{
    find_option, has_option_children, option_key, seed_fields, set_toggle, to_json,
};
use super::{ParameterIssue, catalogue::is_settable, issue, join};
use crate::{Parameter, SchemaField, SchemaFieldType};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, HashMap, HashSet};

/// Nests dotted keys into objects without consulting a schema.
///
/// Each key is split on `.` and its value placed at that location, so
/// `trainer.epochs = 1` becomes `{"trainer": {"epochs": 1}}`.
///
/// # Errors
///
/// Returns an issue for each key with an empty segment and for each key
/// that is also the prefix of another key, located at the shorter key.
///
/// # Examples
///
/// ```
/// use edgefirst_client::{Parameter, nest_dotted_params};
/// use std::collections::HashMap;
///
/// let params = HashMap::from([("trainer.epochs".to_string(), Parameter::Integer(1))]);
/// let nested = nest_dotted_params(&params).unwrap();
/// assert_eq!(nested["trainer"]["epochs"], 1);
/// ```
pub fn nest_dotted_params(
    params: &HashMap<String, Parameter>,
) -> Result<Map<String, Value>, Vec<ParameterIssue>> {
    let mut keys: Vec<&String> = params.keys().collect();
    keys.sort();
    let mut issues = Vec::new();
    for key in &keys {
        if key.split('.').any(str::is_empty) {
            issues.push(issue(key, "contains an empty name"));
        }
        let longer = keys.iter().find(|k| {
            k.len() > key.len() && k.starts_with(key.as_str()) && k[key.len()..].starts_with('.')
        });
        if let Some(longer) = longer {
            issues.push(issue(key, format!("conflicts with '{longer}'")));
        }
    }
    if !issues.is_empty() {
        return Err(issues);
    }
    let mut out = Map::new();
    for key in keys {
        let segments: Vec<&str> = key.split('.').collect();
        let (last, parents) = segments.split_last().unwrap_or((&"", &[]));
        let parents: Vec<String> = parents.iter().map(|p| (*p).to_string()).collect();
        container(&mut out, &parents).insert((*last).to_string(), to_json(&params[key]));
    }
    Ok(out)
}

fn container<'m>(root: &'m mut Map<String, Value>, keys: &[String]) -> &'m mut Map<String, Value> {
    let mut node = root;
    for key in keys {
        let value = node
            .entry(key.clone())
            .or_insert_with(|| Value::Object(Map::new()));
        if !value.is_object() {
            *value = Value::Object(Map::new());
        }
        let Value::Object(next) = value else {
            unreachable!()
        };
        node = next;
    }
    node
}

fn lookup<'m>(root: &'m Map<String, Value>, keys: &[String]) -> Option<&'m Map<String, Value>> {
    keys.iter()
        .try_fold(root, |node, key| node.get(key).and_then(Value::as_object))
}

pub(super) fn type_name(kind: Option<SchemaFieldType>) -> String {
    kind.and_then(|k| serde_json::to_value(k).ok())
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_else(|| "untyped".to_string())
}

fn unsettable_message(field: &SchemaField) -> String {
    use SchemaFieldType::{Dataset, Experiment, Text, Weights};
    match field.field_type {
        Some(Dataset) => "set by the launch arguments dataset_id, annotation_set_id, tag_name, \
                          train_group, val_group"
            .to_string(),
        Some(Experiment) => "set by the launch argument experiment_id".to_string(),
        Some(Weights) => {
            "set by the launch arguments weights_session, weights_artifact".to_string()
        }
        Some(Text) => format!(
            "set by the {} argument",
            field.name.as_deref().unwrap_or_default()
        ),
        kind => format!(
            "cannot be set: {} fields are not supported",
            type_name(kind)
        ),
    }
}

fn addressable(field: &SchemaField) -> bool {
    field.name.is_some()
        && (is_settable(field)
            || (field.field_type == Some(SchemaFieldType::Group)
                && field.children.iter().any(addressable)))
}

fn levenshtein(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut diag = row[0];
        row[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let above = row[j + 1];
            row[j + 1] = (above + 1)
                .min(row[j] + 1)
                .min(diag + usize::from(ca != *cb));
            diag = above;
        }
    }
    row[b.len()]
}

fn find_descendant(fields: &[SchemaField], prefix: &str, name: &str) -> Option<String> {
    fields.iter().find_map(|field| {
        let own = field.name.as_deref()?;
        let path = join(prefix, own);
        if is_settable(field) && own.eq_ignore_ascii_case(name) {
            return Some(path);
        }
        if field.field_type == Some(SchemaFieldType::Select) {
            return field
                .options
                .iter()
                .find_map(|o| find_descendant(&o.children, &path, name));
        }
        find_descendant(&field.children, &path, name)
    })
}

fn unknown_message(fields: &[SchemaField], parent: &str, segment: &str) -> String {
    let names: Vec<&str> = fields
        .iter()
        .filter(|f| addressable(f))
        .filter_map(|f| f.name.as_deref())
        .collect();
    if names.is_empty() {
        return format!("unknown parameter; '{parent}' has no nested parameters");
    }
    let level = if parent.is_empty() {
        "the top level"
    } else {
        parent
    };
    let mut message = format!(
        "unknown parameter; valid names at {level}: {}",
        names.join(", ")
    );
    let wanted = segment.to_lowercase();
    let closest = names
        .iter()
        .map(|n| (levenshtein(&wanted, &n.to_lowercase()), *n))
        .filter(|(d, _)| *d <= 3)
        .min_by_key(|(d, _)| *d)
        .map(|(_, n)| n.to_string())
        .or_else(|| find_descendant(fields, parent, segment));
    if let Some(closest) = closest {
        message.push_str(&format!("; did you mean '{closest}'?"));
    }
    message
}

fn as_object(value: &Parameter) -> Option<HashMap<String, Parameter>> {
    match value {
        Parameter::Object(m) => Some(m.clone()),
        Parameter::String(s) if s.trim_start().starts_with('{') => match serde_json::from_str(s) {
            Ok(Parameter::Object(m)) => Some(m),
            _ => None,
        },
        _ => None,
    }
}

fn select_value(field: &SchemaField, value: &Parameter) -> Parameter {
    find_option(field, &option_key(value))
        .and_then(|o| o.name.clone())
        .unwrap_or_else(|| value.clone())
}

fn coerce(field: &SchemaField, value: &Parameter) -> Result<Parameter, &'static str> {
    use SchemaFieldType::{Bool, Date, Float, Int, Project, Select, Slider, Text};
    match (field.field_type, value) {
        (Some(Slider | Float), Parameter::Integer(_)) => Ok(value.clone()),
        (Some(Slider | Float), Parameter::Real(f)) if f.is_finite() => Ok(value.clone()),
        (Some(Slider | Float), Parameter::String(s)) => {
            let s = s.trim();
            if let Ok(i) = s.parse::<i64>() {
                Ok(Parameter::Integer(i))
            } else {
                s.parse::<f64>()
                    .ok()
                    .filter(|f| f.is_finite())
                    .map(Parameter::Real)
                    .ok_or("expected a number")
            }
        }
        (Some(Slider | Float), _) => Err("expected a number"),
        (Some(Int), Parameter::Integer(_)) => Ok(value.clone()),
        (Some(Int), Parameter::String(s)) => s
            .trim()
            .parse::<i64>()
            .map(Parameter::Integer)
            .map_err(|_| "expected an integer"),
        (Some(Int), _) => Err("expected an integer"),
        (Some(Bool), Parameter::Boolean(_)) => Ok(value.clone()),
        (Some(Bool), Parameter::String(s)) => match s.trim().to_ascii_lowercase().as_str() {
            "true" | "1" | "yes" | "on" => Ok(Parameter::Boolean(true)),
            "false" | "0" | "no" | "off" => Ok(Parameter::Boolean(false)),
            _ => Err("expected true or false"),
        },
        (Some(Bool), _) => Err("expected true or false"),
        (Some(Select), _) if field.multi_select => {
            let items = match value {
                Parameter::Array(items) => items.clone(),
                Parameter::String(s) => match serde_json::from_str(s) {
                    Ok(Parameter::Array(items)) => items,
                    _ => return Err("expected a JSON array"),
                },
                _ => return Err("expected a JSON array"),
            };
            Ok(Parameter::Array(
                items
                    .into_iter()
                    .map(|item| select_value(field, &item))
                    .collect(),
            ))
        }
        (
            Some(Select),
            Parameter::String(_)
            | Parameter::Integer(_)
            | Parameter::Real(_)
            | Parameter::Boolean(_),
        ) => Ok(select_value(field, value)),
        (Some(Select), _) => Err("expected a single option"),
        (Some(Text | Date), Parameter::String(_)) => Ok(value.clone()),
        (Some(Text | Date), _) => Err("expected text"),
        (Some(Project), Parameter::String(_) | Parameter::Integer(_)) => Ok(value.clone()),
        (Some(Project), _) => Err("expected a project id"),
        _ => Err("cannot be set"),
    }
}

/// A boolean toggle crossed on the way to a child field.
struct Crossing<'f> {
    field: &'f SchemaField,
    path: String,
    keys: Vec<String>,
    on: bool,
}

/// A schema field located by a dotted path, with the keys of its parent
/// object in the value tree.
struct Target<'f> {
    field: &'f SchemaField,
    name: &'f str,
    keys: Vec<String>,
    crossings: Vec<Crossing<'f>>,
}

#[derive(Default)]
struct ToggleState {
    explicit: Option<bool>,
    implied: Option<(bool, String)>,
}

/// Applies dotted-path parameters to a seeded value tree, shallowest path
/// first and lexicographically within a depth.
pub(super) struct Applier<'f, 'd> {
    fields: &'f [SchemaField],
    data: &'d mut Map<String, Value>,
    queue: BTreeMap<(usize, String), Parameter>,
    seen: HashSet<String>,
    toggles: HashMap<String, ToggleState>,
    pub(super) issues: Vec<ParameterIssue>,
}

impl<'f, 'd> Applier<'f, 'd> {
    pub(super) fn new(
        fields: &'f [SchemaField],
        data: &'d mut Map<String, Value>,
        params: &HashMap<String, Parameter>,
    ) -> Self {
        let queue = params
            .iter()
            .map(|(k, v)| ((k.split('.').count(), k.clone()), v.clone()))
            .collect();
        Self {
            fields,
            data,
            queue,
            seen: HashSet::new(),
            toggles: HashMap::new(),
            issues: Vec::new(),
        }
    }

    pub(super) fn run(&mut self) {
        while let Some(((_, path), value)) = self.queue.pop_first() {
            self.seen.insert(path.clone());
            if let Err(e) = self.apply(&path, &value) {
                self.issues.push(e);
            }
        }
    }

    fn push(&mut self, path: String, value: Parameter) {
        let key = (path.split('.').count(), path);
        if self.seen.contains(&key.1) || self.queue.contains_key(&key) {
            self.issues.push(issue(&key.1, "is given more than once"));
        } else {
            self.queue.insert(key, value);
        }
    }

    fn expand(&mut self, path: &str, object: HashMap<String, Parameter>) {
        for (key, value) in object {
            self.push(join(path, &key), value);
        }
    }

    fn apply(&mut self, path: &str, value: &Parameter) -> Result<(), ParameterIssue> {
        use SchemaFieldType::{Bool, Group, Select};
        let target = self.resolve(path)?;
        let field = target.field;
        if field.field_type == Some(Group) {
            let object = as_object(value).ok_or_else(|| issue(path, "expected an object"))?;
            self.expand(path, object);
            return Ok(());
        }
        let toggle = field.field_type == Some(Bool) && !field.children.is_empty();
        let object = if toggle { as_object(value) } else { None };
        let coerced = match object {
            Some(_) => Parameter::Boolean(true),
            None => coerce(field, value).map_err(|m| issue(path, m))?,
        };
        self.check_crossings(path, &target.crossings)?;
        self.enter_crossings(path, &target.crossings);
        let node = container(self.data, &target.keys);
        if toggle {
            let on = matches!(coerced, Parameter::Boolean(true));
            set_toggle(field, target.name, on, node);
            self.toggles.entry(path.to_string()).or_default().explicit = Some(on);
            if let Some(object) = object {
                self.expand(path, object);
            }
        } else if field.field_type == Some(Select) && has_option_children(field) {
            let key = option_key(&coerced);
            let current = node.get(target.name).and_then(Value::as_object);
            if !current.is_some_and(|m| m.len() == 1 && m.contains_key(&key)) {
                let children = find_option(field, &key)
                    .map(|o| seed_fields(&o.children))
                    .unwrap_or_default();
                let mut wrapper = Map::new();
                wrapper.insert(key, Value::Object(children));
                node.insert(target.name.to_string(), Value::Object(wrapper));
            }
        } else {
            node.insert(target.name.to_string(), to_json(&coerced));
        }
        Ok(())
    }

    fn check_crossings(
        &self,
        path: &str,
        crossings: &[Crossing<'_>],
    ) -> Result<(), ParameterIssue> {
        for crossing in crossings {
            let Some(state) = self.toggles.get(&crossing.path) else {
                continue;
            };
            if let Some(explicit) = state.explicit
                && explicit != crossing.on
            {
                return Err(issue(
                    path,
                    format!("cannot be set while '{}' is {explicit}", crossing.path),
                ));
            }
            if let Some((implied, other)) = &state.implied
                && *implied != crossing.on
            {
                return Err(issue(
                    path,
                    format!("cannot be set together with '{other}'"),
                ));
            }
        }
        Ok(())
    }

    fn enter_crossings(&mut self, path: &str, crossings: &[Crossing<'_>]) {
        for crossing in crossings {
            let state = self.toggles.entry(crossing.path.clone()).or_default();
            if state.implied.is_none() {
                state.implied = Some((crossing.on, path.to_string()));
            }
            let name = crossing.field.name.as_deref().unwrap_or_default();
            set_toggle(
                crossing.field,
                name,
                crossing.on,
                container(self.data, &crossing.keys),
            );
        }
    }

    fn resolve(&self, path: &str) -> Result<Target<'f>, ParameterIssue> {
        use SchemaFieldType::{Bool, Group, Select};
        let segments: Vec<&str> = path.split('.').collect();
        let mut fields = self.fields;
        let mut keys = Vec::new();
        let mut crossings = Vec::new();
        let mut prefix = String::new();
        for (i, segment) in segments.iter().enumerate() {
            let here = join(&prefix, segment);
            let Some((field, name)) = fields
                .iter()
                .find_map(|f| f.name.as_deref().filter(|n| n == segment).map(|n| (f, n)))
            else {
                return Err(issue(&here, unknown_message(fields, &prefix, segment)));
            };
            if field.field_type != Some(Group) && !is_settable(field) {
                return Err(issue(&here, unsettable_message(field)));
            }
            let Some(next) = segments.get(i + 1) else {
                return Ok(Target {
                    field,
                    name,
                    keys,
                    crossings,
                });
            };
            match field.field_type {
                Some(Group) => {
                    keys.push(name.to_string());
                    fields = &field.children;
                }
                Some(Bool) => {
                    if let Some(child) = field
                        .children
                        .iter()
                        .find(|c| c.name.as_deref() == Some(next))
                    {
                        let on = !child.show_on_false;
                        crossings.push(Crossing {
                            field,
                            path: here.clone(),
                            keys: keys.clone(),
                            on,
                        });
                        keys.push(if on {
                            name.to_string()
                        } else {
                            format!("{name}__on_false")
                        });
                    }
                    fields = &field.children;
                }
                Some(Select) if has_option_children(field) => {
                    let chosen = self.chosen_option(field, name, &keys);
                    keys.push(name.to_string());
                    fields = match chosen {
                        Some(option) => {
                            keys.push(option.name.as_ref().map(option_key).unwrap_or_default());
                            &option.children
                        }
                        None => &[],
                    };
                }
                _ => fields = &[],
            }
            prefix = here;
        }
        unreachable!("a path has at least one segment")
    }

    fn chosen_option(
        &self,
        field: &'f SchemaField,
        name: &str,
        keys: &[String],
    ) -> Option<&'f crate::SchemaOption> {
        let current = lookup(self.data, keys)
            .and_then(|node| node.get(name))
            .and_then(Value::as_object)
            .filter(|m| m.len() == 1)
            .and_then(|m| m.keys().next());
        match current {
            Some(key) => find_option(field, key),
            None => find_option(field, &option_key(field.default.as_ref()?)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app_schema::test_util::*;
    use serde_json::json;

    #[test]
    fn modelpack_train_epochs_sets_the_toggle_child() {
        let data = build(MODELPACK, &[("trainer.train.epochs", s("100"))]).unwrap();
        assert_eq!(
            data["trainer"]["train"],
            json!({"epochs":100,"batch_size":16})
        );
    }

    #[test]
    fn ultralytics_child_turns_the_toggle_on() {
        let data = build(
            ULTRALYTICS,
            &[("trainer.train.epochs", Parameter::Integer(20))],
        )
        .unwrap();
        assert_eq!(
            data["trainer"]["train"],
            json!({
                "epochs": 20, "batch": 16, "optimizer": "auto", "lr0": 0.01, "lrf": 0.01,
                "cos_lr": false, "momentum": 0.937, "weight_decay": 0.0005,
                "warmup_epochs": 3, "cameraadaptor": "rgb"
            })
        );
        assert!(
            !data["trainer"]["train"]
                .as_object()
                .unwrap()
                .contains_key("tiling")
        );
    }

    #[test]
    fn fusion_camera_false_removes_the_key() {
        let data = build(FUSION, &[("input.camera", s("false"))]).unwrap();
        let input = data["input"].as_object().unwrap();
        assert!(!input.contains_key("camera"));
        assert!(input.contains_key("radar"));
    }

    #[test]
    fn fusion_module_option_child_follows_the_chosen_option() {
        let pairs = [
            ("input.radar.module", s("DRVEGRD-171")),
            ("input.radar.module.mode", s("long")),
        ];
        let forward = build(FUSION, &pairs).unwrap();
        assert_eq!(
            forward["input"]["radar"]["module"],
            json!({"DRVEGRD-171":{"mode":"long"}})
        );
        let reversed: Vec<_> = pairs.iter().rev().cloned().collect();
        assert_eq!(build(FUSION, &reversed).unwrap(), forward);
    }

    #[test]
    fn fusion_mode_under_the_default_option() {
        let data = build(FUSION, &[("input.radar.module.mode", s("short"))]).unwrap();
        assert_eq!(
            data["input"]["radar"]["module"],
            json!({"DRVEGRD-169":{"mode":"short"}})
        );
    }

    #[test]
    fn select_string_is_stored_as_the_option_type() {
        let data = build(MODELPACK, &[("export.opset", s("12"))]).unwrap();
        assert_eq!(data["export"]["opset"], json!(12));
        let data = build(FUSION, &[("output.grid_scale", s("2"))]).unwrap();
        assert_eq!(data["output"]["grid_scale"], json!(2));
        let data = build(MODELPACK, &[("export.opset", Parameter::Real(11.0))]).unwrap();
        assert_eq!(data["export"]["opset"], json!(11));
    }

    #[test]
    fn group_object_merges_as_dotted_paths() {
        let nested = object(&[("train", object(&[("epochs", Parameter::Integer(7))]))]);
        let data = build(MODELPACK, &[("trainer", nested)]).unwrap();
        assert_eq!(data["trainer"]["train"]["epochs"], json!(7));

        let wrong = object(&[("epochs", Parameter::Integer(100))]);
        let found = issues(MODELPACK, &[("trainer", wrong)]);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].path, "trainer.epochs");
        assert!(found[0].message.contains("did you mean"), "{}", found[0]);
    }

    #[test]
    fn unknown_path_suggests_the_closest_name() {
        let found = issues(MODELPACK, &[("model.model_sise", s("small"))]);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].path, "model.model_sise");
        assert!(found[0].message.contains("model_size"), "{}", found[0]);
    }

    #[test]
    fn widget_paths_point_at_the_argument() {
        let found = issues(MODELPACK, &[("trainer.weights", object(&[]))]);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].path, "trainer.weights");
        assert!(found[0].message.contains("weights_session"), "{}", found[0]);

        let found = issues(
            MODELPACK,
            &[("source_dataset.dataset.dataset_id", Parameter::Integer(1))],
        );
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].path, "source_dataset.dataset");
        assert!(found[0].message.contains("dataset_id"), "{}", found[0]);

        let found = issues(MODELPACK, &[("session.session_name", s("x"))]);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].path, "session.session_name");
        assert!(
            found[0].message.contains("session_name argument"),
            "{}",
            found[0]
        );
    }

    #[test]
    fn toggle_off_with_a_child_conflicts() {
        let found = issues(
            MODELPACK,
            &[
                ("trainer.train", Parameter::Boolean(false)),
                ("trainer.train.epochs", Parameter::Integer(5)),
            ],
        );
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].path, "trainer.train.epochs");
    }

    #[test]
    fn option_name_segment_is_an_unknown_path() {
        let found = issues(
            FUSION,
            &[("input.radar.module.DRVEGRD-169.mode", s("short"))],
        );
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].path, "input.radar.module.DRVEGRD-169");
        assert!(found[0].message.contains("mode"), "{}", found[0]);
    }

    #[test]
    fn coercion_failures_name_the_type() {
        let found = issues(MODELPACK, &[("trainer.train.epochs", s("many"))]);
        assert_eq!(found[0].message, "expected a number");
        let found = issues(MODELPACK, &[("input.letterbox", s("maybe"))]);
        assert_eq!(found[0].message, "expected true or false");
        let found = issues(MODELPACK, &[("input.letterbox", Parameter::Integer(1))]);
        assert_eq!(found[0].message, "expected true or false");
        let data = build(MODELPACK, &[("input.letterbox", s("Off"))]).unwrap();
        assert_eq!(data["input"]["letterbox"], json!(false));
    }

    #[test]
    fn show_on_false_child_turns_the_toggle_off() {
        let mut values = golden_values();
        values.params.insert("g.t.off".into(), s("5"));
        let data = toggle_schema().build_launch_data(&values).unwrap();
        assert_eq!(data["g"], json!({"t__on_false":{"off":5}}));

        values.params.insert("g.t".into(), Parameter::Boolean(true));
        let found = toggle_schema().build_launch_data(&values).unwrap_err();
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].path, "g.t.off");

        values.params.remove("g.t");
        values.params.insert("g.t.on".into(), Parameter::Integer(3));
        let found = toggle_schema().build_launch_data(&values).unwrap_err();
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].path, "g.t.on");
    }

    #[test]
    fn a_path_given_twice_conflicts() {
        let nested = object(&[("train", object(&[("epochs", Parameter::Integer(7))]))]);
        let found = issues(
            MODELPACK,
            &[
                ("trainer", nested),
                ("trainer.train.epochs", Parameter::Integer(8)),
            ],
        );
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].path, "trainer.train.epochs");
    }

    #[test]
    fn nest_dotted_params_builds_objects() {
        let params: HashMap<String, Parameter> = [
            ("trainer.epochs".to_string(), Parameter::Integer(1)),
            ("epochs".to_string(), Parameter::Integer(2)),
        ]
        .into();
        assert_eq!(
            Value::Object(nest_dotted_params(&params).unwrap()),
            json!({"trainer":{"epochs":1},"epochs":2})
        );

        let params: HashMap<String, Parameter> = [
            ("a".to_string(), Parameter::Integer(1)),
            ("a.b".to_string(), Parameter::Integer(2)),
        ]
        .into();
        let found = nest_dotted_params(&params).unwrap_err();
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].path, "a");
    }
}
