// SPDX-License-Identifier: Apache-2.0
// Copyright © 2025 Au-Zone Technologies. All Rights Reserved.

use super::App;
use super::{LaunchValues, ParameterIssue};
use crate::{AnnotationSetID, AppSchema, DatasetID, ExperimentID, Parameter, ProjectID};
use serde_json::{Map, Value, json};
use std::collections::HashMap;

pub(super) const MODELPACK: &str = include_str!("../../tests/fixtures/apps/modelpack.json");
pub(super) const MODELPACK_GOLDEN: &str =
    include_str!("../../tests/fixtures/apps/modelpack.defaults.request.json");
pub(super) const FUSION: &str = include_str!("../../tests/fixtures/apps/fusion.json");
pub(super) const FUSION_GOLDEN: &str =
    include_str!("../../tests/fixtures/apps/fusion.defaults.request.json");
pub(super) const ULTRALYTICS: &str =
    include_str!("../../tests/fixtures/apps/edgefirst-studio-ultralytics.json");
pub(super) const ULTRALYTICS_GOLDEN: &str =
    include_str!("../../tests/fixtures/apps/edgefirst-studio-ultralytics.defaults.request.json");

pub(super) fn golden_values() -> LaunchValues {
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

pub(super) fn schema(raw: &str) -> AppSchema {
    serde_json::from_str::<App>(raw).unwrap().schema
}

pub(super) fn s(v: &str) -> Parameter {
    Parameter::String(v.into())
}

pub(super) fn build(
    app: &str,
    pairs: &[(&str, Parameter)],
) -> Result<Map<String, Value>, Vec<ParameterIssue>> {
    let mut values = golden_values();
    for (k, v) in pairs {
        values.params.insert((*k).to_string(), v.clone());
    }
    schema(app).build_launch_data(&values)
}

pub(super) fn issues(app: &str, pairs: &[(&str, Parameter)]) -> Vec<ParameterIssue> {
    build(app, pairs).unwrap_err()
}

pub(super) fn object(pairs: &[(&str, Parameter)]) -> Parameter {
    Parameter::Object(
        pairs
            .iter()
            .map(|(k, v)| ((*k).to_string(), v.clone()))
            .collect(),
    )
}

pub(super) fn toggle_schema() -> AppSchema {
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
