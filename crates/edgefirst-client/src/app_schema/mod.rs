// SPDX-License-Identifier: Apache-2.0
// Copyright © 2025 Au-Zone Technologies. All Rights Reserved.

//! Studio app records and their parameter schemas.

use crate::{SchemaField, SchemaFieldType};
use serde::{Deserialize, Serialize};
use std::fmt;

mod catalogue;
mod launch;
mod params;
#[cfg(test)]
mod test_util;
mod validate;
pub use catalogue::{AppParameter, ParameterCondition};
pub use launch::LaunchValues;
pub use params::nest_dotted_params;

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

/// A Studio app record as returned by `app.get` and `app.list`.
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct App {
    /// Numeric app identifier.
    #[serde(default)]
    pub id: u64,
    /// Unique app name.
    #[serde(default)]
    pub name: String,
    /// App version string.
    #[serde(default)]
    pub version: String,
    /// App type (e.g. `trainer`).
    #[serde(rename = "type", default)]
    pub app_type: String,
    /// Display title.
    #[serde(default)]
    pub title: String,
    /// App author.
    #[serde(default)]
    pub author: String,
    /// Documentation URL.
    #[serde(default)]
    pub docs: String,
    /// Short description.
    #[serde(default)]
    pub description: String,
    /// Whether the app is hidden from listings.
    #[serde(default)]
    pub is_hidden: bool,
    /// Whether users may launch the app.
    #[serde(default)]
    pub user_launchable: bool,
    /// Parameter schema.
    #[serde(default)]
    pub schema: AppSchema,
}

/// The parameter schema of an [`App`].
#[derive(Serialize, Deserialize, Debug, Clone, Default)]
#[serde(transparent)]
pub struct AppSchema(Vec<SchemaField>);

impl AppSchema {
    /// Creates a schema from its top-level fields.
    #[must_use]
    pub fn new(fields: Vec<SchemaField>) -> Self {
        Self(fields)
    }

    /// Returns the top-level fields.
    #[must_use]
    pub fn fields(&self) -> &[SchemaField] {
        &self.0
    }

    /// Returns the first top-level field of type `info`.
    #[must_use]
    pub fn info(&self) -> Option<&SchemaField> {
        self.0
            .iter()
            .find(|f| f.field_type == Some(SchemaFieldType::Info))
    }
}

/// A validated training launch, as returned by
/// [`Client::preview_training_session`](crate::Client::preview_training_session).
#[derive(Serialize, Debug, Clone)]
pub struct TrainingLaunchPlan {
    /// The app that runs the session; `None` for a user-managed launch.
    pub app: Option<App>,
    /// RPC method that submits the launch: `job.run` or `cloud.server.start`.
    pub method: String,
    /// Exact RPC parameters submitted by `method`.
    pub request: serde_json::Value,
    /// Dataset version tag the session trains on; `None` is HEAD.
    pub dataset_tag: Option<String>,
    /// Problems that do not prevent the launch.
    pub warnings: Vec<String>,
}

/// A problem found in a parameter value, located by `path`.
#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct ParameterIssue {
    /// Dotted path of the offending parameter.
    pub path: String,
    /// Description of the problem.
    pub message: String,
}

impl fmt::Display for ParameterIssue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.path, self.message)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const MODELPACK: &str = include_str!("../../tests/fixtures/apps/modelpack.json");
    const FUSION: &str = include_str!("../../tests/fixtures/apps/fusion.json");
    const ULTRALYTICS: &str =
        include_str!("../../tests/fixtures/apps/edgefirst-studio-ultralytics.json");

    fn find<'a>(
        fields: &'a [crate::SchemaField],
        group: &str,
        name: &str,
    ) -> &'a crate::SchemaField {
        let g = fields
            .iter()
            .find(|f| f.name.as_deref() == Some(group))
            .unwrap();
        g.children
            .iter()
            .find(|f| f.name.as_deref() == Some(name))
            .unwrap()
    }

    #[test]
    fn decodes_live_app_records() {
        for raw in [MODELPACK, FUSION, ULTRALYTICS] {
            let app: App = serde_json::from_str(raw).unwrap();
            assert_eq!(app.app_type, "trainer");
            assert!(app.user_launchable);
        }
    }

    #[test]
    fn info_exposes_batch_keys() {
        let app: App = serde_json::from_str(MODELPACK).unwrap();
        let info = app.schema.info().unwrap();
        assert_eq!(info.extra["job-q"], json!("example-training-queue"));
        assert!(info.extra.contains_key("job-def"));

        let app: App = serde_json::from_str(FUSION).unwrap();
        let info = app.schema.info().unwrap();
        assert_eq!(info.extra["model_type"], json!("fusion"));
    }

    #[test]
    fn widget_types_decode() {
        let app: App = serde_json::from_str(MODELPACK).unwrap();
        let weights = find(app.schema.fields(), "trainer", "weights");
        assert_eq!(weights.field_type, Some(SchemaFieldType::Weights));
        assert_eq!(weights.extra["artifacts_filter"], json!([".keras"]));
        let exp = find(
            app.schema.fields(),
            "destination_experiment",
            "experiment_id",
        );
        assert_eq!(exp.field_type, Some(SchemaFieldType::Experiment));
    }

    #[test]
    fn show_on_false_decodes() {
        let field: crate::SchemaField = serde_json::from_value(json!({
            "name": "a",
            "type": "bool",
            "children": [{"name": "b", "type": "int", "show_on_false": true}]
        }))
        .unwrap();
        assert!(field.children[0].show_on_false);
        assert!(!field.show_on_false);
    }

    #[test]
    fn schema_field_round_trips_extra() {
        let app: App = serde_json::from_str(MODELPACK).unwrap();
        let info = app.schema.info().unwrap();
        let again: crate::SchemaField =
            serde_json::from_str(&serde_json::to_string(info).unwrap()).unwrap();
        assert_eq!(again.extra, info.extra);
    }
}
