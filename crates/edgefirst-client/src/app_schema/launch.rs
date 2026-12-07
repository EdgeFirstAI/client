// SPDX-License-Identifier: Apache-2.0
// Copyright © 2025 Au-Zone Technologies. All Rights Reserved.

//! Construction of the `job.run` data object for an app launch.

use super::{AppSchema, ParameterIssue, catalogue::is_settable};
use crate::{
    AnnotationSetID, DatasetID, ExperimentID, Parameter, ProjectID, SchemaField, SchemaFieldType,
    TrainingSessionID,
};
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, HashMap, HashSet};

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
        place_widgets(self.fields(), &mut data, values);
        let mut applier = Applier::new(self.fields(), &mut data, &values.params);
        applier.run();
        let mut issues = applier.issues;
        apply_active(self.fields(), &mut data);
        insert_root_ids(&mut data, values);
        if issues.is_empty() {
            Ok(data)
        } else {
            issues.sort_by(|a, b| a.path.cmp(&b.path));
            Err(issues)
        }
    }
}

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

fn issue(path: &str, message: impl Into<String>) -> ParameterIssue {
    ParameterIssue {
        path: path.to_string(),
        message: message.into(),
    }
}

fn join(prefix: &str, name: &str) -> String {
    if prefix.is_empty() {
        name.to_string()
    } else {
        format!("{prefix}.{name}")
    }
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

fn to_json(p: &Parameter) -> Value {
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

fn option_key(p: &Parameter) -> String {
    match p {
        Parameter::String(s) => s.clone(),
        Parameter::Integer(i) => i.to_string(),
        Parameter::Real(f) => f.to_string(),
        Parameter::Boolean(b) => b.to_string(),
        other => to_json(other).to_string(),
    }
}

fn seed_fields(fields: &[SchemaField]) -> Map<String, Value> {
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

fn set_toggle(field: &SchemaField, name: &str, on: bool, out: &mut Map<String, Value>) {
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

fn has_option_children(field: &SchemaField) -> bool {
    !field.multi_select && field.options.iter().any(|o| !o.children.is_empty())
}

fn find_option<'f>(field: &'f SchemaField, key: &str) -> Option<&'f crate::SchemaOption> {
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
                    place_widgets(&field.children, m, values);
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

fn type_name(kind: Option<SchemaFieldType>) -> String {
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
struct Applier<'f, 'd> {
    fields: &'f [SchemaField],
    data: &'d mut Map<String, Value>,
    queue: BTreeMap<(usize, String), Parameter>,
    seen: HashSet<String>,
    toggles: HashMap<String, ToggleState>,
    issues: Vec<ParameterIssue>,
}

impl<'f, 'd> Applier<'f, 'd> {
    fn new(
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

    fn run(&mut self) {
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
    use crate::app_schema::App;

    const MODELPACK: &str = include_str!("../../tests/fixtures/apps/modelpack.json");
    const MODELPACK_GOLDEN: &str =
        include_str!("../../tests/fixtures/apps/modelpack.defaults.request.json");
    const FUSION: &str = include_str!("../../tests/fixtures/apps/fusion.json");
    const FUSION_GOLDEN: &str =
        include_str!("../../tests/fixtures/apps/fusion.defaults.request.json");
    const ULTRALYTICS: &str =
        include_str!("../../tests/fixtures/apps/edgefirst-studio-ultralytics.json");
    const ULTRALYTICS_GOLDEN: &str = include_str!(
        "../../tests/fixtures/apps/edgefirst-studio-ultralytics.defaults.request.json"
    );

    fn golden_values() -> LaunchValues {
        LaunchValues {
            job_name: "golden".into(),
            session_name: None,
            session_description: None,
            project_id: ProjectID::from(16),
            experiment_id: ExperimentID::from(32),
            dataset_id: DatasetID::from(48),
            dataset_project_id: ProjectID::from(17),
            annotation_set_id: AnnotationSetID::from(64),
            tag_name: Some("v2".into()),
            train_group: "train".into(),
            val_group: "val".into(),
            weights_session: None,
            weights_artifact: None,
            params: HashMap::new(),
        }
    }

    fn schema(raw: &str) -> AppSchema {
        serde_json::from_str::<App>(raw).unwrap().schema
    }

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

    fn s(v: &str) -> Parameter {
        Parameter::String(v.into())
    }

    fn build(
        app: &str,
        pairs: &[(&str, Parameter)],
    ) -> Result<Map<String, Value>, Vec<ParameterIssue>> {
        let mut values = golden_values();
        for (k, v) in pairs {
            values.params.insert((*k).to_string(), v.clone());
        }
        schema(app).build_launch_data(&values)
    }

    fn issues(app: &str, pairs: &[(&str, Parameter)]) -> Vec<ParameterIssue> {
        build(app, pairs).unwrap_err()
    }

    fn object(pairs: &[(&str, Parameter)]) -> Parameter {
        Parameter::Object(
            pairs
                .iter()
                .map(|(k, v)| ((*k).to_string(), v.clone()))
                .collect(),
        )
    }

    fn toggle_schema() -> AppSchema {
        serde_json::from_value(json!([{
            "name": "g", "type": "group", "children": [{
                "name": "t", "type": "bool", "default": true,
                "children": [
                    {"name": "on", "type": "int", "default": 1},
                    {"name": "off", "type": "int", "default": 2, "show_on_false": true}
                ]
            }]
        }]))
        .unwrap()
    }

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
        assert_eq!(found[0].path, "trainer.weights");
        assert!(found[0].message.contains("weights_session"), "{}", found[0]);

        let found = issues(
            MODELPACK,
            &[("source_dataset.dataset.dataset_id", Parameter::Integer(1))],
        );
        assert_eq!(found[0].path, "source_dataset.dataset");
        assert!(found[0].message.contains("dataset_id"), "{}", found[0]);

        let found = issues(MODELPACK, &[("session.session_name", s("x"))]);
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
    fn session_widgets_require_text_fields() {
        let schema: AppSchema = serde_json::from_value(json!([{
            "name": "session_name", "type": "group",
            "children": [{"name": "n", "type": "int", "default": 1}]
        }]))
        .unwrap();
        let data = schema.build_launch_data(&golden_values()).unwrap();
        assert_eq!(data["session_name"], json!({"n":1}));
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
