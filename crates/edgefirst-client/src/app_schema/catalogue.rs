// SPDX-License-Identifier: Apache-2.0
// Copyright © 2025 Au-Zone Technologies. All Rights Reserved.

//! Flat catalogue of the settable parameters of an app schema.

use super::AppSchema;
use crate::{Parameter, SchemaField, SchemaFieldType};
use serde::Serialize;

/// The condition under which a parameter is shown.
#[derive(Serialize, Debug, Clone, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ParameterCondition {
    /// Shown while the boolean parameter at `path` equals `on`.
    Toggle {
        /// Dotted path of the boolean parameter.
        path: String,
        /// Boolean value that reveals the parameter.
        on: bool,
    },
    /// Shown while the select parameter at `path` equals `value`.
    Option {
        /// Dotted path of the select parameter.
        path: String,
        /// Option value that reveals the parameter.
        value: Parameter,
    },
}

/// A settable parameter of an app, addressed by its dotted path.
#[derive(Serialize, Debug, Clone)]
pub struct AppParameter {
    /// Dotted path of the parameter.
    pub path: String,
    /// Kind of input.
    pub kind: SchemaFieldType,
    /// Display label.
    pub label: std::option::Option<String>,
    /// Longer description.
    pub description: std::option::Option<String>,
    /// Default value.
    pub default: std::option::Option<Parameter>,
    /// Minimum value.
    pub min: std::option::Option<f64>,
    /// Maximum value.
    pub max: std::option::Option<f64>,
    /// Step size.
    pub step: std::option::Option<f64>,
    /// Option values of a select parameter.
    pub options: Vec<Parameter>,
    /// Whether several options may be chosen.
    pub multi_select: bool,
    /// Whether a value is required.
    pub required: bool,
    /// Condition under which the parameter applies.
    pub condition: std::option::Option<ParameterCondition>,
}

impl AppSchema {
    /// Lists every settable parameter in schema order.
    #[must_use]
    pub fn parameters(&self) -> Vec<AppParameter> {
        let mut out = Vec::new();
        walk(self.fields(), "", None, &mut out);
        out
    }
}

pub(crate) fn is_settable(field: &SchemaField) -> bool {
    use SchemaFieldType::{Bool, Date, Float, Int, Project, Select, Slider, Text};
    match field.field_type {
        Some(Text) => !matches!(
            field.name.as_deref(),
            Some("session_name" | "session_description")
        ),
        Some(Slider | Int | Float | Select | Date | Project | Bool) => true,
        _ => false,
    }
}

fn join(prefix: &str, name: &str) -> String {
    if prefix.is_empty() {
        name.to_string()
    } else {
        format!("{prefix}.{name}")
    }
}

fn walk(
    fields: &[SchemaField],
    prefix: &str,
    condition: std::option::Option<&ParameterCondition>,
    out: &mut Vec<AppParameter>,
) {
    for field in fields {
        let Some(name) = field.name.as_deref() else {
            continue;
        };
        if field.field_type == Some(SchemaFieldType::Group) {
            walk(&field.children, &join(prefix, name), condition, out);
            continue;
        }
        if !is_settable(field) {
            continue;
        }
        let Some(kind) = field.field_type else {
            continue;
        };
        let path = join(prefix, name);
        out.push(AppParameter {
            path: path.clone(),
            kind,
            label: field.label.clone(),
            description: field.description.clone(),
            default: field.default.clone(),
            min: field.min,
            max: field.max,
            step: field.step,
            options: field
                .options
                .iter()
                .filter_map(|o| o.name.clone())
                .collect(),
            multi_select: field.multi_select,
            required: field.required,
            condition: condition.cloned(),
        });

        match kind {
            SchemaFieldType::Bool => {
                for child in &field.children {
                    let cond = ParameterCondition::Toggle {
                        path: path.clone(),
                        on: !child.show_on_false,
                    };
                    walk(std::slice::from_ref(child), &path, Some(&cond), out);
                }
            }
            SchemaFieldType::Select => {
                for option in &field.options {
                    let Some(value) = option.name.clone() else {
                        continue;
                    };
                    let cond = ParameterCondition::Option {
                        path: path.clone(),
                        value,
                    };
                    walk(&option.children, &path, Some(&cond), out);
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::App;
    use serde_json::json;

    const MODELPACK: &str = include_str!("../../tests/fixtures/apps/modelpack.json");
    const FUSION: &str = include_str!("../../tests/fixtures/apps/fusion.json");
    const ULTRALYTICS: &str =
        include_str!("../../tests/fixtures/apps/edgefirst-studio-ultralytics.json");

    fn params(raw: &str) -> Vec<AppParameter> {
        serde_json::from_str::<App>(raw)
            .unwrap()
            .schema
            .parameters()
    }

    #[test]
    fn modelpack_catalogue_lists_dotted_leaves() {
        let list = params(MODELPACK);
        let has = |p: &str| list.iter().any(|a| a.path == p);
        for p in [
            "input.size",
            "trainer.train",
            "trainer.train.epochs",
            "export.opset",
        ] {
            assert!(has(p), "missing {p}");
        }
        for p in [
            "session.session_name",
            "source_dataset.dataset",
            "destination_experiment.experiment_id",
            "trainer.weights",
            "modelpack",
            "input",
        ] {
            assert!(!has(p), "unexpected {p}");
        }
        let epochs = list
            .iter()
            .find(|a| a.path == "trainer.train.epochs")
            .unwrap();
        assert_eq!(epochs.kind, SchemaFieldType::Slider);
        assert_eq!(epochs.min, Some(1.0));
        assert_eq!(epochs.max, Some(500.0));
        assert_eq!(epochs.default, Some(Parameter::Integer(50)));
        assert_eq!(
            epochs.condition,
            Some(ParameterCondition::Toggle {
                path: "trainer.train".into(),
                on: true
            })
        );
    }

    #[test]
    fn fusion_option_children_are_listed_per_option() {
        let list = params(FUSION);
        let modes: Vec<_> = list
            .iter()
            .filter(|a| a.path == "input.radar.module.mode")
            .collect();
        assert_eq!(modes.len(), 2);
        let names = |m: &AppParameter| {
            m.options
                .iter()
                .map(|o| match o {
                    Parameter::String(s) => s.clone(),
                    other => panic!("{other:?}"),
                })
                .collect::<Vec<_>>()
        };
        let find = |v: &str| {
            modes
                .iter()
                .find(|m| {
                    m.condition
                        == Some(ParameterCondition::Option {
                            path: "input.radar.module".into(),
                            value: Parameter::String(v.into()),
                        })
                })
                .unwrap()
        };
        assert_eq!(
            names(find("DRVEGRD-169")),
            ["ultra-short", "short", "medium", "long"]
        );
        assert_eq!(names(find("DRVEGRD-171")), ["short", "medium", "long"]);
    }

    #[test]
    fn ultralytics_custom_size_is_settable_text() {
        let list = params(ULTRALYTICS);
        let p = list.iter().find(|a| a.path == "input.custom_size").unwrap();
        assert_eq!(p.kind, SchemaFieldType::Text);
    }

    #[test]
    fn condition_serializes_tagged() {
        let c = ParameterCondition::Toggle {
            path: "a".into(),
            on: true,
        };
        assert_eq!(
            serde_json::to_value(c).unwrap(),
            json!({"kind":"toggle","path":"a","on":true})
        );
    }
}
