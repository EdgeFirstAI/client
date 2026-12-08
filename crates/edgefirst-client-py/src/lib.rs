// SPDX-License-Identifier: Apache-2.0
// Copyright © 2025 Au-Zone Technologies. All Rights Reserved.

use pyo3::{
    prelude::*,
    types::{PyDateTime, PyDict},
};
use std::{collections::HashMap, fmt::Display, path::PathBuf, str::FromStr, sync::Arc};
use tokio::sync::mpsc;
use url::form_urlencoded;

/// Emit a deprecation warning for uid() methods.
///
/// This function calls Python's warnings.warn() to notify users that the
/// uid() method is deprecated and will be removed in a future version.
fn warn_uid_deprecated(py: Python<'_>, type_name: &str) -> PyResult<()> {
    let warnings = py.import("warnings")?;
    let message = format!(
        "{}.uid is deprecated and will be removed in a future version. \
         Use str({}.id) instead.",
        type_name, type_name
    );
    warnings.call_method1(
        "warn",
        (
            message,
            py.get_type::<pyo3::exceptions::PyDeprecationWarning>(),
        ),
    )?;
    Ok(())
}

/// Emit a `DeprecationWarning` pointing a renamed attribute at its replacement.
fn warn_renamed_deprecated(py: Python<'_>, old: &str, new: &str) -> PyResult<()> {
    let warnings = py.import("warnings")?;
    warnings.call_method1(
        "warn",
        (
            format!(
                "Annotation.{old} is deprecated and will be removed in a future version. Use Annotation.{new} instead."
            ),
            py.get_type::<pyo3::exceptions::PyDeprecationWarning>(),
        ),
    )?;
    Ok(())
}

/// Emit a `DeprecationWarning` with the given message.
fn warn_deprecated(py: Python<'_>, message: &str) -> PyResult<()> {
    py.import("warnings")?.call_method1(
        "warn",
        (
            message,
            py.get_type::<pyo3::exceptions::PyDeprecationWarning>(),
        ),
    )?;
    Ok(())
}

/// Emit a deprecation warning for methods that take client as a parameter.
///
/// This function calls Python's warnings.warn() to notify users that passing
/// `client` to a method is deprecated. The new API embeds the client reference
/// internally.
fn warn_method_deprecated(py: Python<'_>, type_name: &str, method_name: &str) -> PyResult<()> {
    let warnings = py.import("warnings")?;
    let message = format!(
        "{}.{}(client, ...) is deprecated and will be removed in v3.0.0. \
         Use {}.{}(...) without the client parameter instead.",
        type_name, method_name, type_name, method_name
    );
    warnings.call_method1(
        "warn",
        (
            message,
            py.get_type::<pyo3::exceptions::PyDeprecationWarning>(),
        ),
    )?;
    Ok(())
}

#[cfg(feature = "polars")]
use pyo3_polars::PyDataFrame;

pub enum Error {
    Error(edgefirst_client::Error),
    PyErr(pyo3::PyErr),
    TypeError(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Error(err) => write!(f, "{:?}", err),
            Error::PyErr(err) => write!(f, "PyErr: {:?}", err),
            Error::TypeError(msg) => write!(f, "TypeError: {}", msg),
        }
    }
}

impl From<edgefirst_client::Error> for Error {
    fn from(err: edgefirst_client::Error) -> Self {
        Error::Error(err)
    }
}

impl From<pyo3::PyErr> for Error {
    fn from(err: pyo3::PyErr) -> Self {
        Error::PyErr(err)
    }
}

/// Maps a client-side validation failure to `ValueError`; other errors keep
/// the generic conversion.
fn invalid_as_value_error(err: edgefirst_client::Error) -> Error {
    match err {
        edgefirst_client::Error::InvalidParameters(msg) => {
            Error::PyErr(pyo3::exceptions::PyValueError::new_err(msg))
        }
        other => other.into(),
    }
}

/// Python arguments of `Client.restore_snapshot` and `Snapshot.restore`.
struct RestoreArgs<'py> {
    topics: Option<Vec<String>>,
    autolabel: Option<Vec<String>>,
    autodepth: bool,
    dataset_name: Option<String>,
    dataset_description: Option<String>,
    dataset_id: Option<Bound<'py, PyAny>>,
    annotation_set_id: Option<Bound<'py, PyAny>>,
    preferred_topic: Option<String>,
    fps: Option<i64>,
    model_session: Option<Bound<'py, PyAny>>,
    model_artifact: Option<String>,
}

fn value_error(msg: impl Into<String>) -> Error {
    Error::PyErr(pyo3::exceptions::PyValueError::new_err(msg.into()))
}

/// Converts an ID argument given as an ID object, a prefixed string or an
/// integer. A malformed string or a negative integer raises `ValueError`, any
/// other type `TypeError`.
fn id_arg<W, R>(name: &str, value: &Bound<'_, PyAny>, unwrap: fn(W) -> R) -> Result<R, Error>
where
    W: for<'a, 'py> FromPyObject<'a, 'py>,
    R: FromStr<Err = edgefirst_client::Error> + From<u64>,
{
    if let Ok(id) = value.extract::<W>() {
        return Ok(unwrap(id));
    }
    if let Ok(s) = value.extract::<String>() {
        return s
            .parse::<R>()
            .map_err(|err| value_error(format!("{name}: invalid ID {s:?}: {err}")));
    }
    if let Ok(id) = value.extract::<u64>() {
        return Ok(R::from(id));
    }
    if value.is_instance_of::<pyo3::types::PyInt>() {
        return Err(value_error(format!("{name}: an ID cannot be negative")));
    }
    Err(Error::PyErr(pyo3::exceptions::PyTypeError::new_err(
        format!("{name} must be a str, an int or an ID object"),
    )))
}

/// Maps the Python restore arguments onto `SnapshotRestoreOptions`, raising
/// `ValueError` for a combination the options cannot express.
fn restore_options(
    args: RestoreArgs<'_>,
) -> Result<edgefirst_client::SnapshotRestoreOptions, Error> {
    use edgefirst_client::{RestoreAnnotations, RestoreDestination, SnapshotRestoreOptions};

    let destination = match &args.dataset_id {
        Some(dataset_id) => {
            let given = |value: &Option<String>| value.as_deref().is_some_and(|v| !v.is_empty());
            if given(&args.dataset_name) || given(&args.dataset_description) {
                return Err(value_error(
                    "dataset_name and dataset_description apply only to a new dataset and cannot be combined with dataset_id",
                ));
            }
            RestoreDestination::ExistingDataset {
                dataset_id: id_arg("dataset_id", dataset_id, |id: DatasetID| id.0)?,
                annotation_set_id: args
                    .annotation_set_id
                    .as_ref()
                    .map(|id| id_arg("annotation_set_id", id, |id: AnnotationSetID| id.0))
                    .transpose()?,
            }
        }
        None if args.annotation_set_id.is_some() => {
            return Err(value_error("annotation_set_id requires dataset_id"));
        }
        None => RestoreDestination::NewDataset {
            name: args.dataset_name,
            description: args.dataset_description,
        },
    };
    let autolabel = args.autolabel.unwrap_or_default();
    let annotations = match (&args.model_session, args.model_artifact) {
        (Some(_), Some(_)) if !autolabel.is_empty() => {
            return Err(value_error(
                "autolabel cannot be combined with model_session and model_artifact",
            ));
        }
        (Some(session), Some(artifact)) => RestoreAnnotations::Model {
            session: id_arg("model_session", session, |id: TrainingSessionID| id.0)?,
            artifact,
        },
        (None, None) if autolabel.is_empty() => RestoreAnnotations::FromSnapshot,
        (None, None) => RestoreAnnotations::Coco(autolabel),
        _ => {
            return Err(value_error(
                "model_session and model_artifact must be given together",
            ));
        }
    };
    let mut options = SnapshotRestoreOptions::new()
        .with_destination(destination)
        .with_topics(args.topics.unwrap_or_default())
        .with_annotations(annotations)
        .with_autodepth(args.autodepth);
    if let Some(topic) = args.preferred_topic {
        options = options.with_preferred_topic(topic);
    }
    if let Some(fps) = args.fps {
        let fps = u64::try_from(fps).map_err(|_| value_error("fps cannot be negative"))?;
        options = options.with_fps(fps);
    }
    Ok(options)
}

pyo3::create_exception!(
    edgefirst_client,
    ParameterValidationError,
    pyo3::exceptions::PyValueError,
    "A training launch failed validation. ``issues`` lists a ``(path, message)`` pair for every problem found, at the parameter path or request field it concerns."
);

/// Builds a `ParameterValidationError` carrying the issues as `(path, message)`
/// tuples.
fn parameter_validation_error(
    message: String,
    issues: &[edgefirst_client::ParameterIssue],
) -> PyErr {
    Python::attach(|py| {
        let err = ParameterValidationError::new_err(message);
        let pairs: Vec<(String, String)> = issues
            .iter()
            .map(|issue| (issue.path.clone(), issue.message.clone()))
            .collect();
        match err.value(py).setattr("issues", pairs) {
            Ok(()) => err,
            Err(set_err) => set_err,
        }
    })
}

impl From<Error> for PyErr {
    fn from(err: Error) -> PyErr {
        match err {
            Error::PyErr(err) => err,
            Error::Error(edgefirst_client::Error::ParameterValidation(issues)) => {
                let message =
                    edgefirst_client::Error::ParameterValidation(issues.clone()).to_string();
                parameter_validation_error(message, &issues)
            }
            err => pyo3::exceptions::PyRuntimeError::new_err(format!("{}", err)),
        }
    }
}

/// Whether a progress callback accepts `(current, total, status)` rather
/// than `(current, total)`. Callables without an inspectable signature are
/// called with all three.
fn progress_takes_status(callback: &Bound<'_, PyAny>) -> PyResult<bool> {
    let py = callback.py();
    match py.import("inspect")?.call_method1("signature", (callback,)) {
        Ok(signature) => Ok(signature.call_method1("bind", (0, 0, py.None())).is_ok()),
        Err(err)
            if err.is_instance_of::<pyo3::exceptions::PyValueError>(py)
                || err.is_instance_of::<pyo3::exceptions::PyTypeError>(py) =>
        {
            Ok(true)
        }
        Err(err) => Err(err),
    }
}

/// Passes a worker thread's progress updates to a Python callback taking
/// `(current, total, status)` or `(current, total)`, then joins the worker.
///
/// An exception raised by the callback stops progress reporting and is
/// returned, unchanged, once the worker has finished.
fn forward_progress<T, E>(
    progress: &Py<PyAny>,
    mut rx: tokio::sync::mpsc::Receiver<edgefirst_client::Progress>,
    task: std::thread::JoinHandle<Result<T, E>>,
) -> Result<T, Error>
where
    Error: From<E>,
{
    let mut failure = Python::attach(|py| progress_takes_status(progress.bind(py)))
        .and_then(|takes_status| {
            while let Some(status) = rx.blocking_recv() {
                Python::attach(|py| {
                    if takes_status {
                        progress.call1(py, (status.current, status.total, status.status))
                    } else {
                        progress.call1(py, (status.current, status.total))
                    }
                })?;
            }
            Ok(())
        })
        .err();
    drop(rx);
    let output = task.join().map_err(|_| {
        Error::PyErr(pyo3::exceptions::PyRuntimeError::new_err(
            "worker thread panicked",
        ))
    })?;
    match failure.take() {
        Some(err) => Err(Error::PyErr(err)),
        None => Ok(output?),
    }
}

#[pyclass(from_py_object)]
#[derive(Clone, Debug)]
pub enum Parameter {
    Integer(i64),
    Real(f64),
    Boolean(bool),
    String(String),
    Array(Vec<Parameter>),
    Object(HashMap<String, Parameter>),
}

#[pymethods]
impl Parameter {
    /// Create an Integer parameter
    #[staticmethod]
    fn integer(value: i64) -> Self {
        Parameter::Integer(value)
    }

    /// Create a Real (float) parameter
    #[staticmethod]
    fn real(value: f64) -> Self {
        Parameter::Real(value)
    }

    /// Create a Boolean parameter
    #[staticmethod]
    fn boolean(value: bool) -> Self {
        Parameter::Boolean(value)
    }

    /// Create a String parameter
    #[staticmethod]
    fn string(value: String) -> Self {
        Parameter::String(value)
    }

    /// Create an Array parameter from a Python list
    #[staticmethod]
    fn array(values: Vec<Bound<'_, PyAny>>) -> PyResult<Self> {
        let mut vec = Vec::with_capacity(values.len());
        for item in values {
            vec.push(
                item.try_into()
                    .map_err(|e: Error| pyo3::exceptions::PyTypeError::new_err(format!("{}", e)))?,
            );
        }
        Ok(Parameter::Array(vec))
    }

    /// Create an Object (dict) parameter from a Python dict
    #[staticmethod]
    fn object(values: HashMap<String, Bound<'_, PyAny>>) -> PyResult<Self> {
        let mut map = HashMap::with_capacity(values.len());
        for (k, item) in values {
            map.insert(
                k,
                item.try_into()
                    .map_err(|e: Error| pyo3::exceptions::PyTypeError::new_err(format!("{}", e)))?,
            );
        }
        Ok(Parameter::Object(map))
    }

    /// Check if this is an Integer parameter
    fn is_integer(&self) -> bool {
        matches!(self, Parameter::Integer(_))
    }

    /// Check if this is a Real parameter
    fn is_real(&self) -> bool {
        matches!(self, Parameter::Real(_))
    }

    /// Check if this is a Boolean parameter
    fn is_boolean(&self) -> bool {
        matches!(self, Parameter::Boolean(_))
    }

    /// Check if this is a String parameter
    fn is_string(&self) -> bool {
        matches!(self, Parameter::String(_))
    }

    /// Check if this is an Array parameter
    fn is_array(&self) -> bool {
        matches!(self, Parameter::Array(_))
    }

    /// Check if this is an Object parameter
    fn is_object(&self) -> bool {
        matches!(self, Parameter::Object(_))
    }

    /// Get the variant type name
    fn type_name(&self) -> &'static str {
        match self {
            Parameter::Integer(_) => "Integer",
            Parameter::Real(_) => "Real",
            Parameter::Boolean(_) => "Boolean",
            Parameter::String(_) => "String",
            Parameter::Array(_) => "Array",
            Parameter::Object(_) => "Object",
        }
    }

    /// Get the integer value (returns None if not an Integer)
    fn as_integer(&self) -> Option<i64> {
        match self {
            Parameter::Integer(v) => Some(*v),
            _ => None,
        }
    }

    /// Get the real value (returns None if not a Real)
    fn as_real(&self) -> Option<f64> {
        match self {
            Parameter::Real(v) => Some(*v),
            _ => None,
        }
    }

    /// Get the boolean value (returns None if not a Boolean)
    fn as_boolean(&self) -> Option<bool> {
        match self {
            Parameter::Boolean(v) => Some(*v),
            _ => None,
        }
    }

    /// Get the string value (returns None if not a String)
    fn as_string(&self) -> Option<String> {
        match self {
            Parameter::String(v) => Some(v.clone()),
            _ => None,
        }
    }

    /// Get the variant type name ("Integer", "Real", "Boolean", "String",
    /// "Array", "Object")
    fn variant_type(&self) -> &str {
        match self {
            Parameter::Integer(_) => "Integer",
            Parameter::Real(_) => "Real",
            Parameter::Boolean(_) => "Boolean",
            Parameter::String(_) => "String",
            Parameter::Array(_) => "Array",
            Parameter::Object(_) => "Object",
        }
    }

    /// Helper to convert a Parameter to a Python object recursively
    fn to_pyobject(&self, py: Python<'_>) -> PyResult<Py<PyAny>> {
        match self {
            Parameter::Integer(i) => Ok((*i).into_pyobject(py)?.into_any().unbind()),
            Parameter::Real(r) => Ok((*r).into_pyobject(py)?.into_any().unbind()),
            Parameter::Boolean(b) => Ok((*b).into_pyobject(py)?.to_owned().into_any().unbind()),
            Parameter::String(s) => Ok(s.as_str().into_pyobject(py)?.into_any().unbind()),
            Parameter::Array(_) => self
                .as_array(py)
                .ok_or_else(|| pyo3::exceptions::PyValueError::new_err("Failed to convert array")),
            Parameter::Object(_) => self
                .as_object(py)
                .ok_or_else(|| pyo3::exceptions::PyValueError::new_err("Failed to convert object")),
        }
    }

    /// Get the array as a Python list with native Python types (returns None if
    /// not an Array)
    fn as_array(&self, py: Python<'_>) -> Option<Py<PyAny>> {
        match self {
            Parameter::Array(v) => {
                let list = pyo3::types::PyList::empty(py);
                for item in v {
                    let py_value = match item {
                        Parameter::Integer(i) => (*i).into_pyobject(py).ok()?.into_any().unbind(),
                        Parameter::Real(r) => (*r).into_pyobject(py).ok()?.into_any().unbind(),
                        Parameter::Boolean(b) => {
                            (*b).into_pyobject(py).ok()?.to_owned().into_any().unbind()
                        }
                        Parameter::String(s) => {
                            s.as_str().into_pyobject(py).ok()?.into_any().unbind()
                        }
                        Parameter::Array(_) => item.as_array(py)?,
                        Parameter::Object(_) => item.as_object(py)?,
                    };
                    list.append(py_value).ok()?;
                }
                Some(list.unbind().into_any())
            }
            _ => None,
        }
    }

    /// Get the object as a Python dict with native Python types (returns None
    /// if not an Object)
    fn as_object(&self, py: Python<'_>) -> Option<Py<PyAny>> {
        match self {
            Parameter::Object(v) => {
                let dict = pyo3::types::PyDict::new(py);
                for (k, item) in v {
                    let py_value = match item {
                        Parameter::Integer(i) => (*i).into_pyobject(py).ok()?.into_any().unbind(),
                        Parameter::Real(r) => (*r).into_pyobject(py).ok()?.into_any().unbind(),
                        Parameter::Boolean(b) => {
                            (*b).into_pyobject(py).ok()?.to_owned().into_any().unbind()
                        }
                        Parameter::String(s) => {
                            s.as_str().into_pyobject(py).ok()?.into_any().unbind()
                        }
                        Parameter::Array(_) => item.as_array(py)?,
                        Parameter::Object(_) => item.as_object(py)?,
                    };
                    dict.set_item(k, py_value).ok()?;
                }
                Some(dict.unbind().into_any())
            }
            _ => None,
        }
    }

    /// Convert to Python int
    fn __int__(&self) -> PyResult<i64> {
        match self {
            Parameter::Integer(v) => Ok(*v),
            Parameter::Real(v) => Ok(*v as i64),
            Parameter::Boolean(v) => Ok(if *v { 1 } else { 0 }),
            _ => Err(pyo3::exceptions::PyTypeError::new_err(
                "Cannot convert to int",
            )),
        }
    }

    /// Convert to Python float
    fn __float__(&self) -> PyResult<f64> {
        match self {
            Parameter::Real(v) => Ok(*v),
            Parameter::Integer(v) => Ok(*v as f64),
            Parameter::Boolean(v) => Ok(if *v { 1.0 } else { 0.0 }),
            _ => Err(pyo3::exceptions::PyTypeError::new_err(
                "Cannot convert to float",
            )),
        }
    }

    /// Convert to Python bool
    fn __bool__(&self) -> PyResult<bool> {
        match self {
            Parameter::Boolean(v) => Ok(*v),
            Parameter::Integer(v) => Ok(*v != 0),
            Parameter::Real(v) => Ok(*v != 0.0),
            Parameter::String(v) => Ok(!v.is_empty()),
            Parameter::Array(v) => Ok(!v.is_empty()),
            Parameter::Object(v) => Ok(!v.is_empty()),
        }
    }

    /// Convert to Python str
    fn __str__(&self) -> String {
        match self {
            Parameter::String(v) => v.clone(),
            _ => self.to_string(),
        }
    }

    /// Python repr
    fn __repr__(&self) -> String {
        self.to_string()
    }

    /// Get item by key with optional default (Object only)
    #[pyo3(signature = (key, default=None))]
    fn get(&self, py: Python<'_>, key: String, default: Option<Py<PyAny>>) -> PyResult<Py<PyAny>> {
        match self {
            Parameter::Object(v) => {
                if let Some(value) = v.get(&key) {
                    value.to_pyobject(py)
                } else if let Some(default_value) = default {
                    Ok(default_value)
                } else {
                    Ok(py.None())
                }
            }
            _ => Err(pyo3::exceptions::PyTypeError::new_err(
                "get() is only available for Object parameters",
            )),
        }
    }

    /// Get dictionary keys (Object only)
    fn keys(&self, py: Python<'_>) -> PyResult<Py<PyAny>> {
        match self {
            Parameter::Object(v) => {
                let keys: Vec<String> = v.keys().cloned().collect();
                Ok(keys.into_pyobject(py)?.into_any().unbind())
            }
            _ => Err(pyo3::exceptions::PyTypeError::new_err(
                "keys() is only available for Object parameters",
            )),
        }
    }

    /// Get dictionary values (Object only)
    fn values(&self, py: Python<'_>) -> PyResult<Py<PyAny>> {
        match self {
            Parameter::Object(v) => {
                let list = pyo3::types::PyList::empty(py);
                for value in v.values() {
                    list.append(value.to_pyobject(py)?)?;
                }
                Ok(list.unbind().into_any())
            }
            _ => Err(pyo3::exceptions::PyTypeError::new_err(
                "values() is only available for Object parameters",
            )),
        }
    }

    /// Get dictionary items as (key, value) tuples (Object only)
    fn items(&self, py: Python<'_>) -> PyResult<Py<PyAny>> {
        match self {
            Parameter::Object(v) => {
                let list = pyo3::types::PyList::empty(py);
                for (k, value) in v.iter() {
                    let tuple = pyo3::types::PyTuple::new(
                        py,
                        &[
                            k.as_str().into_pyobject(py)?.into_any().unbind(),
                            value.to_pyobject(py)?,
                        ],
                    )?;
                    list.append(tuple)?;
                }
                Ok(list.unbind().into_any())
            }
            _ => Err(pyo3::exceptions::PyTypeError::new_err(
                "items() is only available for Object parameters",
            )),
        }
    }

    /// Equality comparison with type coercion
    fn __eq__(&self, other: &Bound<'_, PyAny>) -> PyResult<bool> {
        match self {
            Parameter::Real(v) => {
                // Try float comparison with tolerance
                if let Ok(other_f) = other.extract::<f64>() {
                    const EPSILON: f64 = 1e-9;
                    return Ok((v - other_f).abs() <= EPSILON);
                }
                // Try int comparison
                if let Ok(other_i) = other.extract::<i64>() {
                    const EPSILON: f64 = 1e-9;
                    return Ok((v - other_i as f64).abs() <= EPSILON);
                }
                Ok(false)
            }
            Parameter::Integer(v) => {
                // Try int comparison
                if let Ok(other_i) = other.extract::<i64>() {
                    return Ok(*v == other_i);
                }
                // Try float comparison with tolerance
                if let Ok(other_f) = other.extract::<f64>() {
                    const EPSILON: f64 = 1e-9;
                    return Ok((*v as f64 - other_f).abs() <= EPSILON);
                }
                Ok(false)
            }
            Parameter::Boolean(v) => {
                if let Ok(other_b) = other.extract::<bool>() {
                    Ok(*v == other_b)
                } else {
                    Ok(false)
                }
            }
            Parameter::String(v) => {
                if let Ok(other_s) = other.extract::<String>() {
                    Ok(v == &other_s)
                } else {
                    Ok(false)
                }
            }
            // Arrays and Objects can't be compared to Python primitives
            _ => Ok(false),
        }
    }
}

// Note: __getitem__, __len__, and __contains__ magic methods cannot be
// implemented for this enum due to PyO3 limitations. Enum tuple variants
// wrapping Vec<T> and HashMap<K,V> automatically get PyO3's default sequence/
// mapping protocol implementations that cannot be overridden.
//
// Instead, use the explicit methods:
// - For Object: .get(key, default=None), .keys(), .values(), .items()
// - For Array: .as_array() to convert to native Python list
//
// This is actually a common Python pattern - many APIs use .get() as the
// primary access method (e.g., os.environ.get('KEY')).

impl From<edgefirst_client::Parameter> for Parameter {
    fn from(param: edgefirst_client::Parameter) -> Self {
        match param {
            edgefirst_client::Parameter::Integer(v) => Parameter::Integer(v),
            edgefirst_client::Parameter::Real(v) => Parameter::Real(v),
            edgefirst_client::Parameter::Boolean(v) => Parameter::Boolean(v),
            edgefirst_client::Parameter::String(v) => Parameter::String(v),
            edgefirst_client::Parameter::Array(v) => {
                Parameter::Array(v.into_iter().map(Into::into).collect())
            }
            edgefirst_client::Parameter::Object(v) => {
                Parameter::Object(v.into_iter().map(|(k, v)| (k, v.into())).collect())
            }
        }
    }
}

impl From<Parameter> for edgefirst_client::Parameter {
    fn from(val: Parameter) -> Self {
        match val {
            Parameter::Integer(v) => edgefirst_client::Parameter::Integer(v),
            Parameter::Real(v) => edgefirst_client::Parameter::Real(v),
            Parameter::Boolean(v) => edgefirst_client::Parameter::Boolean(v),
            Parameter::String(v) => edgefirst_client::Parameter::String(v),
            Parameter::Array(v) => {
                edgefirst_client::Parameter::Array(v.into_iter().map(Into::into).collect())
            }
            Parameter::Object(v) => edgefirst_client::Parameter::Object(
                v.into_iter().map(|(k, v)| (k, v.into())).collect(),
            ),
        }
    }
}

impl<'py> TryFrom<Bound<'py, PyAny>> for Parameter {
    type Error = Error;

    fn try_from(value: Bound<'py, PyAny>) -> Result<Self, Self::Error> {
        // First check if it's already a Parameter object
        if let Ok(param) = value.extract::<Parameter>() {
            return Ok(param);
        }

        // Check bool FIRST because in Python, bool is a subclass of int
        if let Ok(v) = value.extract::<bool>() {
            return Ok(Parameter::Boolean(v));
        }

        // Check int BEFORE float because int can be extracted as float
        if let Ok(v) = value.extract::<i64>() {
            return Ok(Parameter::Integer(v));
        }

        if let Ok(v) = value.extract::<f64>() {
            return Ok(Parameter::Real(v));
        }

        if let Ok(v) = value.extract::<String>() {
            return Ok(Parameter::String(v));
        }

        if let Ok(v) = value.extract::<Vec<Bound<'py, PyAny>>>() {
            let mut vec = Vec::with_capacity(v.len());
            for item in v {
                vec.push(item.try_into()?);
            }
            return Ok(Parameter::Array(vec));
        }

        if let Ok(v) = value.extract::<HashMap<String, Bound<'py, PyAny>>>() {
            let mut map = HashMap::with_capacity(v.len());
            for (k, item) in v {
                map.insert(k, item.try_into()?);
            }
            return Ok(Parameter::Object(map));
        }

        Err(Error::TypeError(
            "Parameter must be int, float, bool, str, list, or dict".into(),
        ))
    }
}

impl Display for Parameter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Parameter::Integer(v) => write!(f, "Integer({})", v),
            Parameter::Real(v) => write!(f, "Real({})", v),
            Parameter::Boolean(v) => write!(f, "Boolean({})", v),
            Parameter::String(v) => write!(f, "String({})", v),
            Parameter::Array(v) => {
                let items: Vec<String> = v.iter().map(|item| format!("{}", item)).collect();
                write!(f, "[{}]", items.join(", "))
            }
            Parameter::Object(v) => {
                let items: Vec<String> = v
                    .iter()
                    .map(|(k, item)| format!("{}: {}", k, item))
                    .collect();
                write!(f, "{{{}}}", items.join(", "))
            }
        }
    }
}

// Individual ID wrapper types for Python
#[pyclass(module = "edgefirst_client", from_py_object)]
#[derive(Clone, Copy, Eq, PartialEq)]
pub struct ProjectID(edgefirst_client::ProjectID);

impl Display for ProjectID {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl FromStr for ProjectID {
    type Err = Error;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let project_id = s
            .parse::<edgefirst_client::ProjectID>()
            .map_err(|e| Error::TypeError(format!("Invalid project ID: {:?}", e)))?;
        Ok(ProjectID(project_id))
    }
}

impl<'py> TryFrom<Bound<'py, PyAny>> for ProjectID {
    type Error = Error;

    fn try_from(value: Bound<'py, PyAny>) -> Result<Self, Self::Error> {
        // Try to extract as our ProjectID type first
        if let Ok(project_id) = value.extract::<ProjectID>() {
            return Ok(project_id);
        }

        // Try to extract as string
        if let Ok(s) = value.extract::<String>() {
            return s.parse();
        }

        // Try to extract as integer
        if let Ok(id_val) = value.extract::<u64>() {
            let project_id = edgefirst_client::ProjectID::from(id_val);
            return Ok(ProjectID(project_id));
        }

        Err(Error::TypeError(
            "ProjectID must be str, int, or ProjectID".into(),
        ))
    }
}

#[pymethods]
impl ProjectID {
    #[new]
    fn new(value: Bound<'_, PyAny>) -> Result<Self, Error> {
        Self::try_from(value)
    }

    fn __int__(&self) -> u64 {
        self.0.value()
    }

    #[staticmethod]
    fn from_str(s: &str) -> Result<Self, Error> {
        Ok(Self(s.parse()?))
    }

    #[getter]
    pub fn value(&self) -> u64 {
        self.0.value()
    }

    fn __str__(&self) -> String {
        self.0.to_string()
    }

    fn __repr__(&self) -> String {
        format!("ProjectID('{}')", self.0)
    }

    fn __eq__(&self, other: &Self) -> bool {
        self.0 == other.0
    }

    fn __hash__(&self) -> u64 {
        self.0.value()
    }
}

#[pyclass(module = "edgefirst_client", from_py_object)]
#[derive(Clone, Copy, Eq, PartialEq)]
pub struct DatasetID(edgefirst_client::DatasetID);

impl Display for DatasetID {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl FromStr for DatasetID {
    type Err = Error;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let dataset_id = s
            .parse::<edgefirst_client::DatasetID>()
            .map_err(|e| Error::TypeError(format!("Invalid dataset ID: {:?}", e)))?;
        Ok(DatasetID(dataset_id))
    }
}

impl<'py> TryFrom<Bound<'py, PyAny>> for DatasetID {
    type Error = Error;

    fn try_from(value: Bound<'py, PyAny>) -> Result<Self, Self::Error> {
        if let Ok(dataset_id) = value.extract::<DatasetID>() {
            return Ok(dataset_id);
        }
        if let Ok(s) = value.extract::<String>() {
            return s.parse();
        }
        if let Ok(id_val) = value.extract::<u64>() {
            let dataset_id = edgefirst_client::DatasetID::from(id_val);
            return Ok(DatasetID(dataset_id));
        }
        Err(Error::TypeError(
            "DatasetID must be str, int, or DatasetID".into(),
        ))
    }
}

#[pymethods]
impl DatasetID {
    #[new]
    fn new(value: Bound<'_, PyAny>) -> Result<Self, Error> {
        Self::try_from(value)
    }

    fn __int__(&self) -> u64 {
        self.0.value()
    }

    #[staticmethod]
    fn from_str(s: &str) -> Result<Self, Error> {
        Ok(Self(s.parse()?))
    }

    #[getter]
    pub fn value(&self) -> u64 {
        self.0.value()
    }

    fn __str__(&self) -> String {
        self.0.to_string()
    }

    fn __repr__(&self) -> String {
        format!("DatasetID('{}')", self.0)
    }

    fn __eq__(&self, other: &Self) -> bool {
        self.0 == other.0
    }

    fn __hash__(&self) -> u64 {
        self.0.value()
    }
}

#[pyclass(module = "edgefirst_client", from_py_object)]
#[derive(Clone, Copy, Eq, PartialEq)]
pub struct ExperimentID(edgefirst_client::ExperimentID);

impl Display for ExperimentID {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl FromStr for ExperimentID {
    type Err = Error;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let experiment_id = s
            .parse::<edgefirst_client::ExperimentID>()
            .map_err(|e| Error::TypeError(format!("Invalid experiment ID: {:?}", e)))?;
        Ok(ExperimentID(experiment_id))
    }
}

impl<'py> TryFrom<Bound<'py, PyAny>> for ExperimentID {
    type Error = Error;

    fn try_from(value: Bound<'py, PyAny>) -> Result<Self, Self::Error> {
        if let Ok(experiment_id) = value.extract::<ExperimentID>() {
            return Ok(experiment_id);
        }
        if let Ok(s) = value.extract::<String>() {
            return s.parse();
        }
        if let Ok(id_val) = value.extract::<u64>() {
            let experiment_id = edgefirst_client::ExperimentID::from(id_val);
            return Ok(ExperimentID(experiment_id));
        }
        Err(Error::TypeError(
            "ExperimentID must be str, int, or ExperimentID".into(),
        ))
    }
}

#[pymethods]
impl ExperimentID {
    #[new]
    fn new(value: Bound<'_, PyAny>) -> Result<Self, Error> {
        Self::try_from(value)
    }

    fn __int__(&self) -> u64 {
        self.0.value()
    }

    #[staticmethod]
    fn from_str(s: &str) -> Result<Self, Error> {
        Ok(Self(s.parse()?))
    }

    #[getter]
    pub fn value(&self) -> u64 {
        self.0.value()
    }

    fn __str__(&self) -> String {
        self.0.to_string()
    }

    fn __repr__(&self) -> String {
        format!("ExperimentID('{}')", self.0)
    }

    fn __eq__(&self, other: &Self) -> bool {
        self.0 == other.0
    }

    fn __hash__(&self) -> u64 {
        self.0.value()
    }
}

#[pyclass(module = "edgefirst_client", from_py_object)]
#[derive(Clone, Copy, Eq, PartialEq)]
pub struct OrganizationID(edgefirst_client::OrganizationID);

impl Display for OrganizationID {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl FromStr for OrganizationID {
    type Err = Error;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let org_id = edgefirst_client::OrganizationID::try_from(s)
            .map_err(|e| Error::TypeError(format!("Invalid organization ID: {:?}", e)))?;
        Ok(OrganizationID(org_id))
    }
}

impl<'py> TryFrom<Bound<'py, PyAny>> for OrganizationID {
    type Error = Error;

    fn try_from(value: Bound<'py, PyAny>) -> Result<Self, Self::Error> {
        if let Ok(org_id) = value.extract::<OrganizationID>() {
            return Ok(org_id);
        }
        if let Ok(s) = value.extract::<String>() {
            return s.parse();
        }
        if let Ok(id_val) = value.extract::<u64>() {
            let org_id = edgefirst_client::OrganizationID::from(id_val);
            return Ok(OrganizationID(org_id));
        }
        Err(Error::TypeError(
            "OrganizationID must be str, int, or OrganizationID".into(),
        ))
    }
}

#[pymethods]
impl OrganizationID {
    #[new]
    fn new(value: Bound<'_, PyAny>) -> Result<Self, Error> {
        Self::try_from(value)
    }

    fn __int__(&self) -> u64 {
        self.0.value()
    }

    #[staticmethod]
    fn from_str(s: &str) -> Result<Self, Error> {
        Ok(Self(s.parse()?))
    }

    #[getter]
    pub fn value(&self) -> u64 {
        self.0.value()
    }

    fn __str__(&self) -> String {
        self.0.to_string()
    }

    fn __repr__(&self) -> String {
        format!("OrganizationID('{}')", self.0)
    }

    fn __eq__(&self, other: &Self) -> bool {
        self.0 == other.0
    }

    fn __hash__(&self) -> u64 {
        self.0.value()
    }
}

#[pyclass(module = "edgefirst_client", from_py_object)]
#[derive(Clone, Copy, Eq, PartialEq)]
pub struct SampleID(edgefirst_client::SampleID);

impl Display for SampleID {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl FromStr for SampleID {
    type Err = Error;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let sample_id = edgefirst_client::SampleID::try_from(s)
            .map_err(|e| Error::TypeError(format!("Invalid sample ID: {:?}", e)))?;
        Ok(SampleID(sample_id))
    }
}

impl<'py> TryFrom<Bound<'py, PyAny>> for SampleID {
    type Error = Error;

    fn try_from(value: Bound<'py, PyAny>) -> Result<Self, Self::Error> {
        if let Ok(sample_id) = value.extract::<SampleID>() {
            return Ok(sample_id);
        }
        if let Ok(s) = value.extract::<String>() {
            return s.parse();
        }
        if let Ok(id_val) = value.extract::<u64>() {
            let sample_id = edgefirst_client::SampleID::from(id_val);
            return Ok(SampleID(sample_id));
        }
        Err(Error::TypeError(
            "SampleID must be str, int, or SampleID".into(),
        ))
    }
}

#[pymethods]
impl SampleID {
    #[new]
    fn new(value: Bound<'_, PyAny>) -> Result<Self, Error> {
        Self::try_from(value)
    }

    fn __int__(&self) -> u64 {
        self.0.value()
    }

    #[staticmethod]
    fn from_str(s: &str) -> Result<Self, Error> {
        Ok(Self(s.parse()?))
    }

    #[getter]
    pub fn value(&self) -> u64 {
        self.0.value()
    }

    fn __str__(&self) -> String {
        self.0.to_string()
    }

    fn __repr__(&self) -> String {
        format!("SampleID('{}')", self.0)
    }

    fn __eq__(&self, other: &Self) -> bool {
        self.0 == other.0
    }

    fn __hash__(&self) -> u64 {
        self.0.value()
    }
}

#[pyclass(module = "edgefirst_client", from_py_object)]
#[derive(Clone, Copy, Eq, PartialEq)]
pub struct AnnotationSetID(edgefirst_client::AnnotationSetID);

impl Display for AnnotationSetID {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl FromStr for AnnotationSetID {
    type Err = Error;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let annotation_set_id = s
            .parse::<edgefirst_client::AnnotationSetID>()
            .map_err(|e| Error::TypeError(format!("Invalid annotation set ID: {:?}", e)))?;
        Ok(AnnotationSetID(annotation_set_id))
    }
}

impl<'py> TryFrom<Bound<'py, PyAny>> for AnnotationSetID {
    type Error = Error;

    fn try_from(value: Bound<'py, PyAny>) -> Result<Self, Self::Error> {
        if let Ok(annotation_set_id) = value.extract::<AnnotationSetID>() {
            return Ok(annotation_set_id);
        }
        if let Ok(s) = value.extract::<String>() {
            return s.parse();
        }
        if let Ok(id_val) = value.extract::<u64>() {
            let annotation_set_id = edgefirst_client::AnnotationSetID::from(id_val);
            return Ok(AnnotationSetID(annotation_set_id));
        }
        Err(Error::TypeError(
            "AnnotationSetID must be str, int, or AnnotationSetID".into(),
        ))
    }
}

#[pymethods]
impl AnnotationSetID {
    #[new]
    fn new(value: Bound<'_, PyAny>) -> Result<Self, Error> {
        Self::try_from(value)
    }

    fn __int__(&self) -> u64 {
        self.0.value()
    }

    #[staticmethod]
    fn from_str(s: &str) -> Result<Self, Error> {
        Ok(Self(s.parse()?))
    }

    #[getter]
    pub fn value(&self) -> u64 {
        self.0.value()
    }

    fn __str__(&self) -> String {
        self.0.to_string()
    }

    fn __repr__(&self) -> String {
        format!("AnnotationSetID('{}')", self.0)
    }

    fn __eq__(&self, other: &Self) -> bool {
        self.0 == other.0
    }

    fn __hash__(&self) -> u64 {
        self.0.value()
    }
}

#[pyclass(module = "edgefirst_client", from_py_object)]
#[derive(Clone, Copy, Eq, PartialEq)]
pub struct TaskID(edgefirst_client::TaskID);

impl Display for TaskID {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl FromStr for TaskID {
    type Err = Error;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let task_id = s
            .parse::<edgefirst_client::TaskID>()
            .map_err(|e| Error::TypeError(format!("Invalid task ID: {:?}", e)))?;
        Ok(TaskID(task_id))
    }
}

impl<'py> TryFrom<Bound<'py, PyAny>> for TaskID {
    type Error = Error;

    fn try_from(value: Bound<'py, PyAny>) -> Result<Self, Self::Error> {
        if let Ok(task_id) = value.extract::<TaskID>() {
            return Ok(task_id);
        }
        if let Ok(s) = value.extract::<String>() {
            return s.parse();
        }
        if let Ok(id_val) = value.extract::<u64>() {
            let task_id = edgefirst_client::TaskID::from(id_val);
            return Ok(TaskID(task_id));
        }
        Err(Error::TypeError(
            "TaskID must be str, int, or TaskID".into(),
        ))
    }
}

#[pymethods]
impl TaskID {
    #[new]
    fn new(value: Bound<'_, PyAny>) -> Result<Self, Error> {
        Self::try_from(value)
    }

    fn __int__(&self) -> u64 {
        self.0.value()
    }

    #[staticmethod]
    fn from_str(s: &str) -> Result<Self, Error> {
        Ok(Self(s.parse()?))
    }

    #[getter]
    pub fn value(&self) -> u64 {
        self.0.value()
    }

    fn __str__(&self) -> String {
        self.0.to_string()
    }

    fn __repr__(&self) -> String {
        format!("TaskID('{}')", self.0)
    }

    fn __eq__(&self, other: &Self) -> bool {
        self.0 == other.0
    }

    fn __hash__(&self) -> u64 {
        self.0.value()
    }
}

#[pyclass(module = "edgefirst_client", from_py_object)]
#[derive(Clone, Copy, Eq, PartialEq)]
pub struct TrainingSessionID(edgefirst_client::TrainingSessionID);

impl Display for TrainingSessionID {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl FromStr for TrainingSessionID {
    type Err = Error;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let training_session_id = s
            .parse::<edgefirst_client::TrainingSessionID>()
            .map_err(|e| Error::TypeError(format!("Invalid training session ID: {:?}", e)))?;
        Ok(TrainingSessionID(training_session_id))
    }
}

impl<'py> TryFrom<Bound<'py, PyAny>> for TrainingSessionID {
    type Error = Error;

    fn try_from(value: Bound<'py, PyAny>) -> Result<Self, Self::Error> {
        if let Ok(training_session_id) = value.extract::<TrainingSessionID>() {
            return Ok(training_session_id);
        }
        if let Ok(s) = value.extract::<String>() {
            return s.parse();
        }
        if let Ok(id_val) = value.extract::<u64>() {
            let training_session_id = edgefirst_client::TrainingSessionID::from(id_val);
            return Ok(TrainingSessionID(training_session_id));
        }
        Err(Error::TypeError(
            "TrainingSessionID must be str, int, or TrainingSessionID".into(),
        ))
    }
}

#[pymethods]
impl TrainingSessionID {
    #[new]
    fn new(value: Bound<'_, PyAny>) -> Result<Self, Error> {
        Self::try_from(value)
    }

    fn __int__(&self) -> u64 {
        self.0.value()
    }

    #[staticmethod]
    fn from_str(s: &str) -> Result<Self, Error> {
        Ok(Self(s.parse()?))
    }

    #[getter]
    pub fn value(&self) -> u64 {
        self.0.value()
    }

    fn __str__(&self) -> String {
        self.0.to_string()
    }

    fn __repr__(&self) -> String {
        format!("TrainingSessionID('{}')", self.0)
    }

    fn __eq__(&self, other: &Self) -> bool {
        self.0 == other.0
    }

    fn __hash__(&self) -> u64 {
        self.0.value()
    }
}

#[pyclass(module = "edgefirst_client", from_py_object)]
#[derive(Clone, Copy, Eq, PartialEq)]
pub struct ValidationSessionID(edgefirst_client::ValidationSessionID);

impl Display for ValidationSessionID {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl FromStr for ValidationSessionID {
    type Err = Error;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let validation_session_id = edgefirst_client::ValidationSessionID::try_from(s)
            .map_err(|e| Error::TypeError(format!("Invalid validation session ID: {:?}", e)))?;
        Ok(ValidationSessionID(validation_session_id))
    }
}

impl<'py> TryFrom<Bound<'py, PyAny>> for ValidationSessionID {
    type Error = Error;

    fn try_from(value: Bound<'py, PyAny>) -> Result<Self, Self::Error> {
        if let Ok(validation_session_id) = value.extract::<ValidationSessionID>() {
            return Ok(validation_session_id);
        }
        if let Ok(s) = value.extract::<String>() {
            return s.parse();
        }
        if let Ok(id_val) = value.extract::<u64>() {
            let validation_session_id = edgefirst_client::ValidationSessionID::from(id_val);
            return Ok(ValidationSessionID(validation_session_id));
        }
        Err(Error::TypeError(
            "ValidationSessionID must be str, int, or ValidationSessionID".into(),
        ))
    }
}

#[pymethods]
impl ValidationSessionID {
    #[new]
    fn new(value: Bound<'_, PyAny>) -> Result<Self, Error> {
        Self::try_from(value)
    }

    fn __int__(&self) -> u64 {
        self.0.value()
    }

    #[staticmethod]
    fn from_str(s: &str) -> Result<Self, Error> {
        Ok(Self(s.parse()?))
    }

    #[getter]
    pub fn value(&self) -> u64 {
        self.0.value()
    }

    fn __str__(&self) -> String {
        self.0.to_string()
    }

    fn __repr__(&self) -> String {
        format!("ValidationSessionID('{}')", self.0)
    }

    fn __eq__(&self, other: &Self) -> bool {
        self.0 == other.0
    }

    fn __hash__(&self) -> u64 {
        self.0.value()
    }
}

#[pyclass(module = "edgefirst_client", from_py_object)]
#[derive(Clone, Copy, Eq, PartialEq)]
pub struct SnapshotID(edgefirst_client::SnapshotID);

impl Display for SnapshotID {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl FromStr for SnapshotID {
    type Err = Error;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let snapshot_id = edgefirst_client::SnapshotID::try_from(s)
            .map_err(|e| Error::TypeError(format!("Invalid snapshot ID: {:?}", e)))?;
        Ok(SnapshotID(snapshot_id))
    }
}

impl<'py> TryFrom<Bound<'py, PyAny>> for SnapshotID {
    type Error = Error;

    fn try_from(value: Bound<'py, PyAny>) -> Result<Self, Self::Error> {
        if let Ok(snapshot_id) = value.extract::<SnapshotID>() {
            return Ok(snapshot_id);
        }
        if let Ok(s) = value.extract::<String>() {
            return s.parse();
        }
        if let Ok(id_val) = value.extract::<u64>() {
            let snapshot_id = edgefirst_client::SnapshotID::from(id_val);
            return Ok(SnapshotID(snapshot_id));
        }
        Err(Error::TypeError(
            "SnapshotID must be str, int, or SnapshotID".into(),
        ))
    }
}

#[pymethods]
impl SnapshotID {
    #[new]
    fn new(value: Bound<'_, PyAny>) -> Result<Self, Error> {
        Self::try_from(value)
    }

    fn __int__(&self) -> u64 {
        self.0.value()
    }

    #[staticmethod]
    fn from_str(s: &str) -> Result<Self, Error> {
        Ok(Self(s.parse()?))
    }

    #[getter]
    pub fn value(&self) -> u64 {
        self.0.value()
    }

    fn __str__(&self) -> String {
        self.0.to_string()
    }

    fn __repr__(&self) -> String {
        format!("SnapshotID('{}')", self.0)
    }

    fn __eq__(&self, other: &Self) -> bool {
        self.0 == other.0
    }

    fn __hash__(&self) -> u64 {
        self.0.value()
    }
}

/// The `bt-` rendering of a background task id, as Studio apps receive it.
///
/// Same identity as `TaskID`; see `to_task_id()` to convert for use with the
/// task APIs.
#[pyclass(module = "edgefirst_client", from_py_object)]
#[derive(Clone, Copy, Eq, PartialEq)]
pub struct BackgroundTaskID(edgefirst_client::BackgroundTaskID);

impl Display for BackgroundTaskID {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl FromStr for BackgroundTaskID {
    type Err = Error;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let id = edgefirst_client::BackgroundTaskID::try_from(s)
            .map_err(|e| Error::TypeError(format!("Invalid background task ID: {:?}", e)))?;
        Ok(BackgroundTaskID(id))
    }
}

impl<'py> TryFrom<Bound<'py, PyAny>> for BackgroundTaskID {
    type Error = Error;

    fn try_from(value: Bound<'py, PyAny>) -> Result<Self, Self::Error> {
        if let Ok(id) = value.extract::<BackgroundTaskID>() {
            return Ok(id);
        }
        if let Ok(s) = value.extract::<String>() {
            return s.parse();
        }
        if let Ok(id_val) = value.extract::<u64>() {
            return Ok(BackgroundTaskID(edgefirst_client::BackgroundTaskID::from(
                id_val,
            )));
        }
        Err(Error::TypeError(
            "BackgroundTaskID must be str, int, or BackgroundTaskID".into(),
        ))
    }
}

#[pymethods]
impl BackgroundTaskID {
    #[new]
    fn new(value: Bound<'_, PyAny>) -> Result<Self, Error> {
        Self::try_from(value)
    }

    fn __int__(&self) -> u64 {
        self.0.value()
    }

    #[staticmethod]
    fn from_str(s: &str) -> Result<Self, Error> {
        Ok(Self(s.parse()?))
    }

    /// Converts to the `task-` form the task APIs accept.
    ///
    /// This is what replaces the hand-rolled `int(task_id[3:], 16)` decode in
    /// apps: parse the environment value into a `BackgroundTaskID`, convert,
    /// and pass the result to `task_info` and friends.
    #[allow(clippy::wrong_self_convention)]
    fn to_task_id(&self) -> TaskID {
        TaskID(edgefirst_client::TaskID::from(self.0))
    }

    #[getter]
    pub fn value(&self) -> u64 {
        self.0.value()
    }

    fn __str__(&self) -> String {
        self.0.to_string()
    }

    fn __repr__(&self) -> String {
        format!("BackgroundTaskID('{}')", self.0)
    }

    fn __eq__(&self, other: &Self) -> bool {
        self.0 == other.0
    }

    fn __hash__(&self) -> u64 {
        self.0.value()
    }
}

#[pyclass(module = "edgefirst_client", from_py_object)]
#[derive(Clone, Copy, Eq, PartialEq)]
pub struct ImageId(edgefirst_client::ImageId);

impl Display for ImageId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl FromStr for ImageId {
    type Err = Error;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let image_id = edgefirst_client::ImageId::try_from(s)
            .map_err(|e| Error::TypeError(format!("Invalid image ID: {:?}", e)))?;
        Ok(ImageId(image_id))
    }
}

impl<'py> TryFrom<Bound<'py, PyAny>> for ImageId {
    type Error = Error;

    fn try_from(value: Bound<'py, PyAny>) -> Result<Self, Self::Error> {
        if let Ok(image_id) = value.extract::<ImageId>() {
            return Ok(image_id);
        }
        if let Ok(s) = value.extract::<String>() {
            return s.parse();
        }
        if let Ok(id_val) = value.extract::<u64>() {
            let image_id = edgefirst_client::ImageId::from(id_val);
            return Ok(ImageId(image_id));
        }
        Err(Error::TypeError(
            "ImageId must be str, int, or ImageId".into(),
        ))
    }
}

#[pymethods]
impl ImageId {
    #[new]
    fn new(value: Bound<'_, PyAny>) -> Result<Self, Error> {
        Self::try_from(value)
    }

    fn __int__(&self) -> u64 {
        self.0.value()
    }

    #[staticmethod]
    fn from_str(s: &str) -> Result<Self, Error> {
        Ok(Self(s.parse()?))
    }

    #[getter]
    pub fn value(&self) -> u64 {
        self.0.value()
    }

    fn __str__(&self) -> String {
        self.0.to_string()
    }

    fn __repr__(&self) -> String {
        format!("ImageId('{}')", self.0)
    }

    fn __eq__(&self, other: &Self) -> bool {
        self.0 == other.0
    }

    fn __hash__(&self) -> u64 {
        self.0.value()
    }
}

#[pyclass(module = "edgefirst_client", from_py_object)]
#[derive(Clone, Copy, Eq, PartialEq)]
pub struct SequenceId(edgefirst_client::SequenceId);

impl Display for SequenceId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl FromStr for SequenceId {
    type Err = Error;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let sequence_id = edgefirst_client::SequenceId::try_from(s)
            .map_err(|e| Error::TypeError(format!("Invalid sequence ID: {:?}", e)))?;
        Ok(SequenceId(sequence_id))
    }
}

impl<'py> TryFrom<Bound<'py, PyAny>> for SequenceId {
    type Error = Error;

    fn try_from(value: Bound<'py, PyAny>) -> Result<Self, Self::Error> {
        if let Ok(sequence_id) = value.extract::<SequenceId>() {
            return Ok(sequence_id);
        }
        if let Ok(s) = value.extract::<String>() {
            return s.parse();
        }
        if let Ok(id_val) = value.extract::<u64>() {
            let sequence_id = edgefirst_client::SequenceId::from(id_val);
            return Ok(SequenceId(sequence_id));
        }
        Err(Error::TypeError(
            "SequenceId must be str, int, or SequenceId".into(),
        ))
    }
}

#[pymethods]
impl SequenceId {
    #[new]
    fn new(value: Bound<'_, PyAny>) -> Result<Self, Error> {
        Self::try_from(value)
    }

    fn __int__(&self) -> u64 {
        self.0.value()
    }

    #[staticmethod]
    fn from_str(s: &str) -> Result<Self, Error> {
        Ok(Self(s.parse()?))
    }

    #[getter]
    pub fn value(&self) -> u64 {
        self.0.value()
    }

    fn __str__(&self) -> String {
        self.0.to_string()
    }

    fn __repr__(&self) -> String {
        format!("SequenceId('{}')", self.0)
    }

    fn __eq__(&self, other: &Self) -> bool {
        self.0 == other.0
    }

    fn __hash__(&self) -> u64 {
        self.0.value()
    }
}

#[pyclass(module = "edgefirst_client", from_py_object)]
#[derive(Clone, Copy, Eq, PartialEq)]
pub struct AppId(edgefirst_client::AppId);

impl Display for AppId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl FromStr for AppId {
    type Err = Error;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let app_id = edgefirst_client::AppId::try_from(s)
            .map_err(|e| Error::TypeError(format!("Invalid app ID: {:?}", e)))?;
        Ok(AppId(app_id))
    }
}

impl<'py> TryFrom<Bound<'py, PyAny>> for AppId {
    type Error = Error;

    fn try_from(value: Bound<'py, PyAny>) -> Result<Self, Self::Error> {
        if let Ok(app_id) = value.extract::<AppId>() {
            return Ok(app_id);
        }
        if let Ok(s) = value.extract::<String>() {
            return s.parse();
        }
        if let Ok(id_val) = value.extract::<u64>() {
            let app_id = edgefirst_client::AppId::from(id_val);
            return Ok(AppId(app_id));
        }
        Err(Error::TypeError("AppId must be str, int, or AppId".into()))
    }
}

#[pymethods]
impl AppId {
    #[new]
    fn new(value: Bound<'_, PyAny>) -> Result<Self, Error> {
        Self::try_from(value)
    }

    fn __int__(&self) -> u64 {
        self.0.value()
    }

    #[staticmethod]
    fn from_str(s: &str) -> Result<Self, Error> {
        Ok(Self(s.parse()?))
    }

    #[getter]
    pub fn value(&self) -> u64 {
        self.0.value()
    }

    fn __str__(&self) -> String {
        self.0.to_string()
    }

    fn __repr__(&self) -> String {
        format!("AppId('{}')", self.0)
    }

    fn __eq__(&self, other: &Self) -> bool {
        self.0 == other.0
    }

    fn __hash__(&self) -> u64 {
        self.0.value()
    }
}

#[pyclass(module = "edgefirst_client", from_py_object)]
#[derive(Debug, Clone, Copy)]
pub enum FileType {
    Image,
    LidarPcd,
    LidarDepth,
    LidarReflect,
    RadarPcd,
    RadarCube,
    /// All sensor types - expands to all known file types
    All,
}

#[pyclass(module = "edgefirst_client", from_py_object)]
#[derive(Clone, Eq, PartialEq, Debug)]
pub enum AnnotationType {
    Box2d,
    Box3d,
    Polygon,
    Mask,
}

#[pyclass(module = "edgefirst_client")]
pub struct Box2d(edgefirst_client::Box2d);

#[pymethods]
impl Box2d {
    #[new]
    pub fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Box2d(edgefirst_client::Box2d::new(x, y, width, height))
    }

    #[getter]
    pub fn width(&self) -> f32 {
        self.0.width()
    }

    #[getter]
    pub fn height(&self) -> f32 {
        self.0.height()
    }

    #[getter]
    pub fn left(&self) -> f32 {
        self.0.left()
    }

    #[getter]
    pub fn top(&self) -> f32 {
        self.0.top()
    }

    #[getter]
    pub fn cx(&self) -> f32 {
        self.0.cx()
    }

    #[getter]
    pub fn cy(&self) -> f32 {
        self.0.cy()
    }
}

#[pyclass(module = "edgefirst_client")]
pub struct Box3d(edgefirst_client::Box3d);

#[pymethods]
impl Box3d {
    #[new]
    pub fn new(cx: f32, cy: f32, cz: f32, width: f32, height: f32, length: f32) -> Self {
        Box3d(edgefirst_client::Box3d::new(
            cx, cy, cz, width, height, length,
        ))
    }

    #[getter]
    pub fn width(&self) -> f32 {
        self.0.width()
    }

    #[getter]
    pub fn height(&self) -> f32 {
        self.0.height()
    }

    #[getter]
    pub fn length(&self) -> f32 {
        self.0.length()
    }

    #[getter]
    pub fn cx(&self) -> f32 {
        self.0.cx()
    }

    #[getter]
    pub fn cy(&self) -> f32 {
        self.0.cy()
    }

    #[getter]
    pub fn cz(&self) -> f32 {
        self.0.cz()
    }

    #[getter]
    pub fn left(&self) -> f32 {
        self.0.left()
    }

    #[getter]
    pub fn top(&self) -> f32 {
        self.0.top()
    }

    #[getter]
    pub fn front(&self) -> f32 {
        self.0.front()
    }
}

#[pyclass(module = "edgefirst_client")]
pub struct Polygon(edgefirst_client::Polygon);

#[pymethods]
impl Polygon {
    #[new]
    pub fn new(rings: Vec<Vec<(f32, f32)>>) -> Self {
        Polygon(edgefirst_client::Polygon::new(rings))
    }

    #[getter]
    pub fn rings(&self) -> &Vec<Vec<(f32, f32)>> {
        &self.0.rings
    }
}

#[pyclass(module = "edgefirst_client")]
pub struct GpsData(edgefirst_client::GpsData);

#[pymethods]
impl GpsData {
    #[new]
    pub fn new(lat: f64, lon: f64) -> PyResult<Self> {
        let gps = edgefirst_client::GpsData { lat, lon };
        gps.validate()
            .map_err(pyo3::exceptions::PyValueError::new_err)?;
        Ok(GpsData(gps))
    }

    #[getter]
    pub fn lat(&self) -> f64 {
        self.0.lat
    }

    #[getter]
    pub fn lon(&self) -> f64 {
        self.0.lon
    }
}

#[pyclass(module = "edgefirst_client")]
pub struct ImuData(edgefirst_client::ImuData);

#[pymethods]
impl ImuData {
    #[new]
    pub fn new(roll: f64, pitch: f64, yaw: f64) -> PyResult<Self> {
        let imu = edgefirst_client::ImuData { roll, pitch, yaw };
        imu.validate()
            .map_err(pyo3::exceptions::PyValueError::new_err)?;
        Ok(ImuData(imu))
    }

    #[getter]
    pub fn roll(&self) -> f64 {
        self.0.roll
    }

    #[getter]
    pub fn pitch(&self) -> f64 {
        self.0.pitch
    }

    #[getter]
    pub fn yaw(&self) -> f64 {
        self.0.yaw
    }
}

#[pyclass(module = "edgefirst_client")]
pub struct Organization(edgefirst_client::Organization);

#[pymethods]
impl Organization {
    #[getter]
    pub fn id(&self) -> OrganizationID {
        OrganizationID(self.0.id())
    }

    #[getter]
    pub fn name(&self) -> &str {
        self.0.name()
    }

    #[getter]
    pub fn credits(&self) -> f64 {
        self.0.credits()
    }
}

#[pyclass(module = "edgefirst_client")]
pub struct Project {
    inner: edgefirst_client::Project,
    client: Option<Arc<edgefirst_client::Client>>,
}

impl Project {
    fn with_client(
        inner: edgefirst_client::Project,
        client: Arc<edgefirst_client::Client>,
    ) -> Self {
        Self {
            inner,
            client: Some(client),
        }
    }
}

impl Display for Project {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}", self.inner)
    }
}

#[pymethods]
impl Project {
    #[getter]
    pub fn id(&self) -> ProjectID {
        ProjectID(self.inner.id())
    }

    #[getter]
    pub fn uid(&self, py: Python<'_>) -> PyResult<String> {
        warn_uid_deprecated(py, "Project")?;
        Ok(self.inner.id().to_string())
    }

    #[getter]
    pub fn name(&self) -> &str {
        self.inner.name()
    }

    #[getter]
    pub fn description(&self) -> &str {
        self.inner.description()
    }

    /// Get datasets for this project.
    ///
    /// New API (v2.6.0+): `project.datasets()` - uses embedded client reference
    /// Deprecated API: `project.datasets(client)` - passing client explicitly
    #[pyo3(signature = (client_or_name=None, name=None))]
    #[tokio_wrap::sync]
    pub fn datasets(
        &self,
        py: Python<'_>,
        client_or_name: Option<&Bound<'_, PyAny>>,
        name: Option<&str>,
    ) -> Result<Vec<Dataset>, Error> {
        // Handle deprecated API: datasets(client, name)
        if let Some(arg) = client_or_name {
            if let Ok(client) = arg.extract::<PyRef<Client>>() {
                warn_method_deprecated(py, "Project", "datasets")?;
                let client_arc = Arc::new(client.0.clone());
                let datasets = client.0.datasets(self.inner.id(), name).await?;
                return Ok(datasets
                    .into_iter()
                    .map(|d| Dataset::with_client(d, Arc::clone(&client_arc)))
                    .collect());
            }
            // First arg is name string
            if let Ok(name_str) = arg.extract::<String>() {
                let client_ref = self.client.as_ref().ok_or_else(|| {
                    Error::TypeError(
                        "Project has no client reference. Use client.datasets(project.id) instead."
                            .to_string(),
                    )
                })?;
                let datasets = client_ref
                    .datasets(self.inner.id(), Some(&name_str))
                    .await?;
                return Ok(datasets
                    .into_iter()
                    .map(|d| Dataset::with_client(d, Arc::clone(client_ref)))
                    .collect());
            }
        }

        // New API: datasets() or datasets(name=...)
        let client_ref = self.client.as_ref().ok_or_else(|| {
            Error::TypeError(
                "Project has no client reference. Use client.datasets(project.id) instead."
                    .to_string(),
            )
        })?;
        let datasets = client_ref.datasets(self.inner.id(), name).await?;
        Ok(datasets
            .into_iter()
            .map(|d| Dataset::with_client(d, Arc::clone(client_ref)))
            .collect())
    }

    /// Get experiments for this project.
    ///
    /// New API (v2.6.0+): `project.experiments()` - uses embedded client
    /// reference Deprecated API: `project.experiments(client)` - passing
    /// client explicitly
    #[pyo3(signature = (client_or_name=None, name=None))]
    #[tokio_wrap::sync]
    pub fn experiments(
        &self,
        py: Python<'_>,
        client_or_name: Option<&Bound<'_, PyAny>>,
        name: Option<&str>,
    ) -> Result<Vec<Experiment>, Error> {
        if let Some(arg) = client_or_name {
            if let Ok(client) = arg.extract::<PyRef<Client>>() {
                warn_method_deprecated(py, "Project", "experiments")?;
                let client_arc = Arc::new(client.0.clone());
                let experiments = client.0.experiments(self.inner.id(), name).await?;
                return Ok(experiments
                    .into_iter()
                    .map(|e| Experiment::with_client(e, Arc::clone(&client_arc)))
                    .collect());
            }
            if let Ok(name_str) = arg.extract::<String>() {
                let client_ref = self.client.as_ref().ok_or_else(|| {
                    Error::TypeError(
                        "Project has no client reference. Use client.experiments(project.id) instead."
                            .to_string(),
                    )
                })?;
                let client_arc = Arc::new((**client_ref).clone());
                let experiments = client_ref
                    .experiments(self.inner.id(), Some(&name_str))
                    .await?;
                return Ok(experiments
                    .into_iter()
                    .map(|e| Experiment::with_client(e, Arc::clone(&client_arc)))
                    .collect());
            }
        }

        let client_ref = self.client.as_ref().ok_or_else(|| {
            Error::TypeError(
                "Project has no client reference. Use client.experiments(project.id) instead."
                    .to_string(),
            )
        })?;
        let client_arc = Arc::new((**client_ref).clone());
        let experiments = client_ref.experiments(self.inner.id(), name).await?;
        Ok(experiments
            .into_iter()
            .map(|e| Experiment::with_client(e, Arc::clone(&client_arc)))
            .collect())
    }

    /// Get validation sessions for this project.
    ///
    /// New API (v2.6.0+): `project.validation_sessions()` - uses embedded
    /// client reference Deprecated API:
    /// `project.validation_sessions(client)` - passing client explicitly
    #[pyo3(signature = (client=None))]
    #[tokio_wrap::sync]
    pub fn validation_sessions(
        &self,
        py: Python<'_>,
        client: Option<&Client>,
    ) -> Result<Vec<ValidationSession>, Error> {
        if let Some(c) = client {
            warn_method_deprecated(py, "Project", "validation_sessions")?;
            let client_arc = Arc::new(c.0.clone());
            let sessions = c.0.validation_sessions(self.inner.id()).await?;
            return Ok(sessions
                .into_iter()
                .map(|s| ValidationSession::with_client(s, Arc::clone(&client_arc)))
                .collect());
        }

        let client_ref = self.client.as_ref().ok_or_else(|| {
            Error::TypeError(
                "Project has no client reference. Use client.validation_sessions(project.id) instead."
                    .to_string(),
            )
        })?;
        let sessions = client_ref.validation_sessions(self.inner.id()).await?;
        Ok(sessions
            .into_iter()
            .map(|s| ValidationSession::with_client(s, Arc::clone(client_ref)))
            .collect())
    }
}

#[pyclass(module = "edgefirst_client")]
pub struct Dataset {
    inner: edgefirst_client::Dataset,
    client: Option<Arc<edgefirst_client::Client>>,
}

impl Dataset {
    /// Create a Dataset with a client reference (for new ergonomic API)
    fn with_client(
        inner: edgefirst_client::Dataset,
        client: Arc<edgefirst_client::Client>,
    ) -> Self {
        Self {
            inner,
            client: Some(client),
        }
    }

    /// Create a Dataset without a client reference (legacy)
    #[allow(dead_code)]
    fn without_client(inner: edgefirst_client::Dataset) -> Self {
        Self {
            inner,
            client: None,
        }
    }
}

impl Display for Dataset {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}", self.inner)
    }
}

#[pymethods]
impl Dataset {
    #[getter]
    pub fn id(&self) -> DatasetID {
        DatasetID(self.inner.id())
    }

    #[getter]
    pub fn uid(&self, py: Python<'_>) -> PyResult<String> {
        warn_uid_deprecated(py, "Dataset")?;
        Ok(self.inner.id().to_string())
    }

    #[getter]
    pub fn project_id(&self) -> ProjectID {
        ProjectID(self.inner.project_id())
    }

    #[getter]
    pub fn name(&self) -> &str {
        self.inner.name()
    }

    #[getter]
    pub fn description(&self) -> &str {
        self.inner.description()
    }

    #[getter]
    pub fn created(&self, py: Python<'_>) -> PyResult<Py<PyDateTime>> {
        Ok(self.inner.created().into_pyobject(py)?.into())
    }

    #[getter]
    pub fn tag_id(&self) -> Option<u64> {
        self.inner.tag_id()
    }

    #[getter]
    pub fn tag(&self) -> &str {
        self.inner.tag()
    }

    #[getter]
    pub fn tag_description(&self) -> &str {
        self.inner.tag_description()
    }

    /// Get labels for this dataset.
    ///
    /// New API (v2.6.0+): `dataset.labels()` - uses embedded client reference
    /// Deprecated API: `dataset.labels(client)` - passing client explicitly
    ///
    /// If the Dataset was created without a client reference (legacy code),
    /// use `client.labels(dataset.id)` instead.
    #[pyo3(signature = (client=None, version=None))]
    #[tokio_wrap::sync]
    pub fn labels(
        &self,
        py: Python<'_>,
        client: Option<&Client>,
        version: Option<&str>,
    ) -> Result<Vec<Label>, Error> {
        // If client is passed, emit deprecation warning and use it
        if let Some(c) = client {
            warn_method_deprecated(py, "Dataset", "labels")?;
            let labels = c.0.labels(self.inner.id(), version).await?;
            return Ok(labels.into_iter().map(Label).collect());
        }

        // Use stored client reference (new API)
        let client_ref = self.client.as_ref().ok_or_else(|| {
            Error::TypeError(
                "Dataset has no client reference. Use client.labels(dataset.id) instead."
                    .to_string(),
            )
        })?;
        let labels = client_ref.labels(self.inner.id(), version).await?;
        Ok(labels.into_iter().map(Label).collect())
    }

    /// Add a label to this dataset, optionally preserving its source index.
    ///
    /// New API (v2.6.0+): ``dataset.add_label(name)`` or
    /// ``dataset.add_label(name, index=N)`` — uses the embedded client.
    /// Deprecated API: ``dataset.add_label(client, name)`` — passing the
    /// client explicitly (will be removed in v3.0.0).
    ///
    /// When ``index`` is ``None``, the server assigns the next available
    /// ``label_index``. When set, the index is pinned via a two-pass
    /// ``label.update`` — use this to preserve COCO ``category_id`` or
    /// other source indices across round-trips.
    ///
    /// Args:
    ///     name: Label name (new API, first positional argument).
    ///     index: Optional source-faithful ``label_index`` to assign.
    ///
    /// Raises:
    ///     TypeError: If the dataset has no embedded client reference.
    ///     Error: If the requested index is already held by a different label.
    ///
    /// Example:
    ///     >>> dataset.add_label("person")
    ///     >>> dataset.add_label("car", index=3)
    #[pyo3(signature = (name_or_client, name=None, index=None))]
    #[tokio_wrap::sync]
    pub fn add_label(
        &self,
        py: Python<'_>,
        name_or_client: &Bound<'_, PyAny>,
        name: Option<String>,
        index: Option<u64>,
    ) -> Result<(), Error> {
        // Try to extract as Client first (deprecated API)
        if let Ok(client) = name_or_client.extract::<PyRef<Client>>() {
            warn_method_deprecated(py, "Dataset", "add_label")?;
            let label_name = name.ok_or_else(|| {
                Error::TypeError("add_label(client, name) requires name parameter".to_string())
            })?;
            match index {
                None => client.0.add_label(self.inner.id(), &label_name).await?,
                Some(i) => {
                    client
                        .0
                        .add_label_with_index(self.inner.id(), &label_name, i)
                        .await?
                }
            }
            return Ok(());
        }

        // Try to extract as string (new API)
        if let Ok(label_name) = name_or_client.extract::<String>() {
            let client_ref = self.client.as_ref().ok_or_else(|| {
                Error::TypeError(
                    "Dataset has no client reference. Use client.add_label(dataset.id, name) instead."
                        .to_string(),
                )
            })?;
            match index {
                None => client_ref.add_label(self.inner.id(), &label_name).await?,
                Some(i) => {
                    client_ref
                        .add_label_with_index(self.inner.id(), &label_name, i)
                        .await?
                }
            }
            return Ok(());
        }

        Err(Error::TypeError(
            "add_label() first argument must be a string (label name) or Client (deprecated)"
                .to_string(),
        ))
    }

    /// Remove a label from this dataset by name.
    ///
    /// New API (v2.6.0+): `dataset.remove_label("name")` - uses embedded client
    /// reference Deprecated API: `dataset.remove_label(client, "name")` -
    /// passing client explicitly
    #[pyo3(signature = (name_or_client, name=None))]
    #[tokio_wrap::sync]
    pub fn remove_label(
        &self,
        py: Python<'_>,
        name_or_client: &Bound<'_, PyAny>,
        name: Option<String>,
    ) -> Result<(), Error> {
        // Try to extract as Client first (deprecated API)
        if let Ok(client) = name_or_client.extract::<PyRef<Client>>() {
            warn_method_deprecated(py, "Dataset", "remove_label")?;
            let label_name = name.ok_or_else(|| {
                Error::TypeError("remove_label(client, name) requires name parameter".to_string())
            })?;
            let labels = client.0.labels(self.inner.id(), None).await?;
            let label = labels
                .iter()
                .find(|l| l.name() == label_name)
                .ok_or_else(|| {
                    Error::Error(edgefirst_client::Error::MissingLabel(label_name.clone()))
                })?;
            client.0.remove_label(label.id()).await?;
            return Ok(());
        }

        // Try to extract as string (new API)
        if let Ok(label_name) = name_or_client.extract::<String>() {
            let client_ref = self.client.as_ref().ok_or_else(|| {
                Error::TypeError(
                    "Dataset has no client reference. Use client.remove_label(label.id) instead."
                        .to_string(),
                )
            })?;
            let labels = client_ref.labels(self.inner.id(), None).await?;
            let label = labels
                .iter()
                .find(|l| l.name() == label_name)
                .ok_or_else(|| {
                    Error::Error(edgefirst_client::Error::MissingLabel(label_name.clone()))
                })?;
            client_ref.remove_label(label.id()).await?;
            return Ok(());
        }

        Err(Error::TypeError(
            "remove_label() first argument must be a string (label name) or Client (deprecated)"
                .to_string(),
        ))
    }

    /// Download this dataset to a local directory.
    ///
    /// New API (v2.6.0+): `dataset.download(output, ...)` - uses embedded
    /// client reference
    ///
    /// Note: For downloading multiple samples, this is the recommended approach
    /// as it uses batch downloading for far higher performance compared to
    /// downloading samples individually.
    ///
    /// Args:
    ///     output: Local directory path to save downloaded files
    ///     groups: Filter by sample groups (e.g., ["train", "val"])
    ///     types: File types to download (default: [FileType.Image])
    ///     flatten: If True, download all files to a flat directory structure
    ///     progress: Optional callback for download progress. Supports two
    ///         signatures:
    ///         - `callback(current, total)` - basic progress (backwards
    ///           compatible)
    ///         - `callback(current, total, status)` - with status message
    ///           (v2.8.0+)
    ///
    /// Progress:
    ///     This operation has two phases with distinct progress reporting:
    ///
    ///     1. **Fetching metadata** (status=None): Retrieves sample information
    ///        from the server. Progress counts samples fetched.
    ///     2. **Downloading files** (status="Downloading"): Downloads actual
    ///        files to disk. Progress counts samples completed.
    ///
    ///     Applications should detect the status change to reset their progress
    ///     bar for the second phase.
    ///
    /// If the Dataset was created without a client reference (legacy code),
    /// use `client.download_dataset(dataset.id, ...)` instead.
    #[pyo3(signature = (output, groups = vec![], types = vec![FileType::Image], flatten = false, progress = None, version = None))]
    pub fn download(
        &self,
        output: PathBuf,
        groups: Vec<String>,
        types: Vec<FileType>,
        flatten: bool,
        progress: Option<Py<PyAny>>,
        version: Option<String>,
    ) -> Result<(), Error> {
        let client_ref = self.client.as_ref().ok_or_else(|| {
            Error::TypeError(
                "Dataset has no client reference. Use client.download_dataset(dataset.id, ...) instead."
                    .to_string(),
            )
        })?;

        let types_converted: Vec<edgefirst_client::FileType> = types
            .into_iter()
            .map(|x| match x {
                FileType::Image => edgefirst_client::FileType::Image,
                FileType::LidarPcd => edgefirst_client::FileType::LidarPcd,
                FileType::LidarDepth => edgefirst_client::FileType::LidarDepth,
                FileType::LidarReflect => edgefirst_client::FileType::LidarReflect,
                FileType::RadarPcd => edgefirst_client::FileType::RadarPcd,
                FileType::RadarCube => edgefirst_client::FileType::RadarCube,
                FileType::All => edgefirst_client::FileType::All,
            })
            .collect();
        // Expand All to all sensor types
        let types_converted = edgefirst_client::FileType::expand_types(&types_converted);

        match progress {
            Some(progress) => {
                let (tx, rx) = mpsc::channel(1);
                let client = client_ref.clone();
                let dataset_id = self.inner.id();
                let groups_clone = groups.clone();
                let types_clone = types_converted.clone();
                let output_clone = output.clone();
                let version_clone = version.clone();

                let task = std::thread::spawn(move || {
                    let rt = tokio::runtime::Runtime::new().unwrap();
                    rt.block_on(async {
                        client
                            .download_dataset(
                                dataset_id,
                                &groups_clone,
                                &types_clone,
                                output_clone,
                                flatten,
                                Some(tx),
                                version_clone.as_deref(),
                            )
                            .await
                    })
                });

                Ok(forward_progress(&progress, rx, task)?)
            }
            None => {
                let client = client_ref.clone();
                let dataset_id = self.inner.id();
                let rt = tokio::runtime::Runtime::new().unwrap();
                rt.block_on(async {
                    client
                        .download_dataset(
                            dataset_id,
                            &groups,
                            &types_converted,
                            output,
                            flatten,
                            None,
                            version.as_deref(),
                        )
                        .await
                })?;
                Ok(())
            }
        }
    }

    /// Get samples for this dataset.
    ///
    /// New API (v2.6.0+): `dataset.samples(...)` - uses embedded client
    /// reference
    ///
    /// Args:
    ///     annotation_set_id: Optional annotation set to include annotations
    ///         from
    ///     annotation_types: Filter by annotation types
    ///     groups: Filter by sample groups (e.g., ["train", "val"])
    ///     types: File types to include (default: [FileType.Image])
    ///     progress: Optional callback for fetch progress. Supports two
    ///         signatures:
    ///         - `callback(current, total)` - basic progress (backwards
    ///           compatible)
    ///         - `callback(current, total, status)` - with status message
    ///           (v2.8.0+)
    ///
    /// Progress:
    ///     Reports progress with status=None as samples are fetched from the
    ///     server in paginated batches. Progress unit is samples fetched.
    ///
    /// Returns:
    ///     List of Sample objects
    ///
    /// If the Dataset was created without a client reference (legacy code),
    /// use `client.samples(dataset.id, ...)` instead.
    #[pyo3(signature = (annotation_set_id = None, annotation_types = vec![], groups = vec![], types = vec![FileType::Image], progress = None, version = None))]
    pub fn samples<'py>(
        &self,
        annotation_set_id: Option<Bound<'py, PyAny>>,
        annotation_types: Vec<AnnotationType>,
        groups: Vec<String>,
        types: Vec<FileType>,
        progress: Option<Py<PyAny>>,
        version: Option<String>,
    ) -> Result<Vec<Sample>, Error> {
        let client_ref = self.client.as_ref().ok_or_else(|| {
            Error::TypeError(
                "Dataset has no client reference. Use client.samples(dataset.id, ...) instead."
                    .to_string(),
            )
        })?;

        let annotation_set_id: Option<AnnotationSetID> = match annotation_set_id {
            Some(id) => Some(id.try_into()?),
            None => None,
        };

        let annotation_types_converted: Vec<edgefirst_client::AnnotationType> = annotation_types
            .into_iter()
            .map(|x| match x {
                AnnotationType::Box2d => edgefirst_client::AnnotationType::Box2d,
                AnnotationType::Box3d => edgefirst_client::AnnotationType::Box3d,
                AnnotationType::Polygon => edgefirst_client::AnnotationType::Polygon,
                AnnotationType::Mask => edgefirst_client::AnnotationType::Mask,
            })
            .collect();

        let types_converted: Vec<edgefirst_client::FileType> = types
            .into_iter()
            .map(|x| match x {
                FileType::Image => edgefirst_client::FileType::Image,
                FileType::LidarPcd => edgefirst_client::FileType::LidarPcd,
                FileType::LidarDepth => edgefirst_client::FileType::LidarDepth,
                FileType::LidarReflect => edgefirst_client::FileType::LidarReflect,
                FileType::RadarPcd => edgefirst_client::FileType::RadarPcd,
                FileType::RadarCube => edgefirst_client::FileType::RadarCube,
                FileType::All => edgefirst_client::FileType::All,
            })
            .collect();
        let types_converted = edgefirst_client::FileType::expand_types(&types_converted);

        let client_arc = Arc::clone(client_ref);
        let samples = match progress {
            Some(progress) => {
                let (tx, rx) = mpsc::channel(1);
                let client = client_ref.clone();
                let dataset_id = self.inner.id();
                let groups_clone = groups.clone();
                let annotation_types_clone = annotation_types_converted.clone();
                let types_clone = types_converted.clone();
                let version_clone = version.clone();

                let task = std::thread::spawn(move || {
                    let rt = tokio::runtime::Runtime::new().unwrap();
                    rt.block_on(async {
                        client
                            .samples(
                                dataset_id,
                                annotation_set_id.map(|x| x.0),
                                &annotation_types_clone,
                                &groups_clone,
                                &types_clone,
                                Some(tx),
                                version_clone.as_deref(),
                            )
                            .await
                    })
                });

                forward_progress(&progress, rx, task)?
            }
            None => {
                let client = client_ref.clone();
                let dataset_id = self.inner.id();
                let rt = tokio::runtime::Runtime::new().unwrap();
                rt.block_on(async {
                    client
                        .samples(
                            dataset_id,
                            annotation_set_id.map(|x| x.0),
                            &annotation_types_converted,
                            &groups,
                            &types_converted,
                            None,
                            version.as_deref(),
                        )
                        .await
                })?
            }
        };

        Ok(samples
            .into_iter()
            .map(|s| Sample::with_client(s, Arc::clone(&client_arc)))
            .collect())
    }

    /// Get annotation sets for this dataset.
    ///
    /// New API (v2.6.0+): `dataset.annotation_sets()` - uses embedded client
    /// reference
    ///
    /// Returns:
    ///     List of AnnotationSet objects associated with this dataset
    ///
    /// If the Dataset was created without a client reference (legacy code),
    /// use `client.annotation_sets(dataset.id)` instead.
    #[pyo3(signature = (version = None))]
    #[tokio_wrap::sync]
    pub fn annotation_sets(&self, version: Option<&str>) -> Result<Vec<AnnotationSet>, Error> {
        let client_ref = self.client.as_ref().ok_or_else(|| {
            Error::TypeError(
                "Dataset has no client reference. Use client.annotation_sets(dataset.id) instead."
                    .to_string(),
            )
        })?;

        let client_arc = Arc::clone(client_ref);
        let annotation_sets = client_ref.annotation_sets(self.inner.id(), version).await?;
        Ok(annotation_sets
            .into_iter()
            .map(|a| AnnotationSet::with_client(a, Arc::clone(&client_arc)))
            .collect())
    }

    /// Create a new annotation set on this dataset.
    ///
    /// Returns the new annotation set ID as a string.
    #[pyo3(signature = (name, description=None))]
    #[tokio_wrap::sync]
    pub fn create_annotation_set(
        &self,
        name: &str,
        description: Option<&str>,
    ) -> Result<String, Error> {
        let client_ref = self.client.as_ref().ok_or_else(|| {
            Error::TypeError(
                "Dataset has no client reference. Use client.create_annotation_set(dataset.id, name) instead."
                    .to_string(),
            )
        })?;
        let id = client_ref
            .create_annotation_set(self.inner.id(), name, description)
            .await?;
        Ok(id.to_string())
    }

    /// List all groups in this dataset.
    ///
    /// See `Client.group_summary` for per-group counts.
    #[tokio_wrap::sync]
    pub fn groups(&self) -> Result<Vec<Group>, Error> {
        let client_ref = self.client.as_ref().ok_or_else(|| {
            Error::TypeError(
                "Dataset has no client reference. Use client.groups(dataset.id) instead."
                    .to_string(),
            )
        })?;
        Ok(client_ref
            .groups(self.inner.id())
            .await?
            .into_iter()
            .map(Group)
            .collect())
    }

    /// Delete this dataset from EdgeFirst Studio.
    ///
    /// After deletion the dataset object is no longer valid; any further
    /// method calls will fail with a server-side "not found" error.
    #[tokio_wrap::sync]
    pub fn delete(&self) -> Result<(), Error> {
        let client_ref = self.client.as_ref().ok_or_else(|| {
            Error::TypeError(
                "Dataset has no client reference. Use client.delete_dataset(dataset.id) instead."
                    .to_string(),
            )
        })?;
        Ok(client_ref.delete_dataset(self.inner.id()).await?)
    }

    /// Delete one or more samples (images) from this dataset.
    ///
    /// Annotations belonging to the deleted samples are removed
    /// automatically by the server (cascade delete) — no separate step is
    /// needed. The underlying RPC is asynchronous on the server: it returns
    /// once the request is accepted, before the delete has actually
    /// completed. Callers needing to observe the effect must poll
    /// `samples()`/`samples_count()`.
    ///
    /// Args:
    ///     sample_ids: Sample IDs (image IDs) to delete.
    ///
    /// If the Dataset was created without a client reference (legacy code),
    /// use `client.delete_samples(dataset.id, sample_ids)` instead.
    #[tokio_wrap::sync]
    pub fn delete_samples<'py>(&self, sample_ids: Vec<Bound<'py, PyAny>>) -> Result<(), Error> {
        let client_ref = self.client.as_ref().ok_or_else(|| {
            Error::TypeError(
                "Dataset has no client reference. Use client.delete_samples(dataset.id, sample_ids) instead."
                    .to_string(),
            )
        })?;
        let sample_ids: Result<Vec<edgefirst_client::SampleID>, Error> = sample_ids
            .into_iter()
            .map(|id| Ok(SampleID::try_from(id)?.0))
            .collect();
        Ok(client_ref
            .delete_samples(self.inner.id(), &sample_ids?)
            .await?)
    }

    /// Get the count of samples in this dataset.
    ///
    /// New API (v2.6.0+): `dataset.samples_count()` - uses embedded client
    /// reference
    ///
    /// Args:
    ///     annotation_set_id: Optional annotation set to filter by
    ///     annotation_types: Filter by annotation types
    ///     groups: Filter by sample groups (e.g., ["train", "val"])
    ///     types: File types to count (default: [FileType.Image])
    ///
    /// Returns:
    ///     SamplesCountResult with train/val/test counts
    ///
    /// If the Dataset was created without a client reference (legacy code),
    /// use `client.samples_count(dataset.id, ...)` instead.
    #[pyo3(signature = (annotation_set_id = None, annotation_types = vec![], groups = vec![], types = vec![FileType::Image], version = None))]
    #[tokio_wrap::sync]
    pub fn samples_count<'py>(
        &self,
        annotation_set_id: Option<Bound<'py, PyAny>>,
        annotation_types: Vec<AnnotationType>,
        groups: Vec<String>,
        types: Vec<FileType>,
        version: Option<&str>,
    ) -> Result<SamplesCountResult, Error> {
        let client_ref = self.client.as_ref().ok_or_else(|| {
            Error::TypeError(
                "Dataset has no client reference. Use client.samples_count(dataset.id, ...) instead."
                    .to_string(),
            )
        })?;

        let annotation_set_id: Option<AnnotationSetID> = match annotation_set_id {
            Some(id) => Some(id.try_into()?),
            None => None,
        };

        let annotation_types_converted: Vec<edgefirst_client::AnnotationType> = annotation_types
            .into_iter()
            .map(|x| match x {
                AnnotationType::Box2d => edgefirst_client::AnnotationType::Box2d,
                AnnotationType::Box3d => edgefirst_client::AnnotationType::Box3d,
                AnnotationType::Polygon => edgefirst_client::AnnotationType::Polygon,
                AnnotationType::Mask => edgefirst_client::AnnotationType::Mask,
            })
            .collect();

        let types_converted: Vec<edgefirst_client::FileType> = types
            .into_iter()
            .map(|x| match x {
                FileType::Image => edgefirst_client::FileType::Image,
                FileType::LidarPcd => edgefirst_client::FileType::LidarPcd,
                FileType::LidarDepth => edgefirst_client::FileType::LidarDepth,
                FileType::LidarReflect => edgefirst_client::FileType::LidarReflect,
                FileType::RadarPcd => edgefirst_client::FileType::RadarPcd,
                FileType::RadarCube => edgefirst_client::FileType::RadarCube,
                FileType::All => edgefirst_client::FileType::All,
            })
            .collect();
        let types_converted = edgefirst_client::FileType::expand_types(&types_converted);

        Ok(SamplesCountResult(
            client_ref
                .samples_count(
                    self.inner.id(),
                    annotation_set_id.map(|x| x.0),
                    &annotation_types_converted,
                    &groups,
                    &types_converted,
                    version,
                )
                .await?,
        ))
    }

    // -----------------------------------------------------------------------
    // Version management methods
    // -----------------------------------------------------------------------

    /// Create a new version tag for this dataset.
    ///
    /// Args:
    ///     name: The name for the version tag.
    ///     description: Optional description for the tag.
    ///
    /// Returns:
    ///     VersionTag: The newly created version tag.
    ///
    /// If the Dataset was created without a client reference (legacy code),
    /// use `client.version_tag_create(dataset.id, ...)` instead.
    #[pyo3(signature = (name, description = None))]
    #[tokio_wrap::sync]
    pub fn version_tag_create(
        &self,
        name: &str,
        description: Option<&str>,
    ) -> Result<VersionTag, Error> {
        let client_ref = self.client.as_ref().ok_or_else(|| {
            Error::TypeError(
                "Dataset has no client reference. Use client.version_tag_create(dataset.id, ...) instead."
                    .to_string(),
            )
        })?;
        Ok(VersionTag(
            client_ref
                .version_tag_create(self.inner.id(), name, description)
                .await?,
        ))
    }

    /// Get a specific version tag by name.
    ///
    /// Args:
    ///     name: The name of the version tag to retrieve.
    ///
    /// Returns:
    ///     VersionTag: The requested version tag.
    ///
    /// If the Dataset was created without a client reference (legacy code),
    /// use `client.version_tag_get(dataset.id, ...)` instead.
    #[tokio_wrap::sync]
    pub fn version_tag_get(&self, name: &str) -> Result<VersionTag, Error> {
        let client_ref = self.client.as_ref().ok_or_else(|| {
            Error::TypeError(
                "Dataset has no client reference. Use client.version_tag_get(dataset.id, ...) instead."
                    .to_string(),
            )
        })?;
        Ok(VersionTag(
            client_ref.version_tag_get(self.inner.id(), name).await?,
        ))
    }

    /// List all version tags for this dataset.
    ///
    /// Returns:
    ///     List[VersionTag]: All version tags for the dataset.
    ///
    /// If the Dataset was created without a client reference (legacy code),
    /// use `client.version_tag_list(dataset.id)` instead.
    #[tokio_wrap::sync]
    pub fn version_tag_list(&self) -> Result<Vec<VersionTag>, Error> {
        let client_ref = self.client.as_ref().ok_or_else(|| {
            Error::TypeError(
                "Dataset has no client reference. Use client.version_tag_list(dataset.id) instead."
                    .to_string(),
            )
        })?;
        Ok(client_ref
            .version_tag_list(self.inner.id())
            .await?
            .into_iter()
            .map(VersionTag)
            .collect())
    }

    /// Delete a version tag from this dataset.
    ///
    /// Args:
    ///     name: The name of the version tag to delete.
    ///
    /// Returns:
    ///     str: Confirmation message.
    ///
    /// If the Dataset was created without a client reference (legacy code),
    /// use `client.version_tag_delete(dataset.id, ...)` instead.
    #[tokio_wrap::sync]
    pub fn version_tag_delete(&self, name: &str) -> Result<String, Error> {
        let client_ref = self.client.as_ref().ok_or_else(|| {
            Error::TypeError(
                "Dataset has no client reference. Use client.version_tag_delete(dataset.id, ...) instead."
                    .to_string(),
            )
        })?;
        Ok(client_ref.version_tag_delete(self.inner.id(), name).await?)
    }

    /// Restore this dataset to a specific version tag.
    ///
    /// Args:
    ///     name: The name of the version tag to restore to.
    ///
    /// Returns:
    ///     RestoreResult: Result of the restore operation.
    ///
    /// If the Dataset was created without a client reference (legacy code),
    /// use `client.version_tag_restore(dataset.id, ...)` instead.
    #[tokio_wrap::sync]
    pub fn version_tag_restore(&self, name: &str) -> Result<RestoreResult, Error> {
        let client_ref = self.client.as_ref().ok_or_else(|| {
            Error::TypeError(
                "Dataset has no client reference. Use client.version_tag_restore(dataset.id, ...) instead."
                    .to_string(),
            )
        })?;
        Ok(RestoreResult(
            client_ref
                .version_tag_restore(self.inner.id(), name)
                .await?,
        ))
    }

    /// Get the changelog for this dataset between two versions.
    ///
    /// Args:
    ///     from_version: Optional starting version tag name.
    ///     to_version: Optional ending version tag name.
    ///     entity_types: Optional filter for entity types.
    ///     limit: Optional limit on the number of entries.
    ///     continue_token: Optional continuation token for pagination.
    ///
    /// Returns:
    ///     ChangelogResponse: Paginated changelog entries.
    ///
    /// If the Dataset was created without a client reference (legacy code),
    /// use `client.version_changelog(dataset.id, ...)` instead.
    #[pyo3(signature = (from_version = None, to_version = None, entity_types = None, limit = None, continue_token = None))]
    #[tokio_wrap::sync]
    pub fn version_changelog(
        &self,
        from_version: Option<&str>,
        to_version: Option<&str>,
        entity_types: Option<Vec<String>>,
        limit: Option<u64>,
        continue_token: Option<&str>,
    ) -> Result<ChangelogResponse, Error> {
        let client_ref = self.client.as_ref().ok_or_else(|| {
            Error::TypeError(
                "Dataset has no client reference. Use client.version_changelog(dataset.id, ...) instead."
                    .to_string(),
            )
        })?;
        Ok(ChangelogResponse(
            client_ref
                .version_changelog(
                    self.inner.id(),
                    from_version,
                    to_version,
                    entity_types.as_deref(),
                    limit,
                    continue_token,
                )
                .await?,
        ))
    }

    /// Get the count of changelog entries for this dataset between two versions.
    ///
    /// Args:
    ///     from_version: Optional starting version tag name.
    ///     to_version: Optional ending version tag name.
    ///     entity_types: Optional filter for entity types.
    ///
    /// Returns:
    ///     int: The number of changelog entries.
    ///
    /// If the Dataset was created without a client reference (legacy code),
    /// use `client.version_changelog_count(dataset.id, ...)` instead.
    #[pyo3(signature = (from_version = None, to_version = None, entity_types = None))]
    #[tokio_wrap::sync]
    pub fn version_changelog_count(
        &self,
        from_version: Option<&str>,
        to_version: Option<&str>,
        entity_types: Option<Vec<String>>,
    ) -> Result<u64, Error> {
        let client_ref = self.client.as_ref().ok_or_else(|| {
            Error::TypeError(
                "Dataset has no client reference. Use client.version_changelog_count(dataset.id, ...) instead."
                    .to_string(),
            )
        })?;
        Ok(client_ref
            .version_changelog_count(
                self.inner.id(),
                from_version,
                to_version,
                entity_types.as_deref(),
            )
            .await?)
    }

    /// Get the current version information for this dataset.
    ///
    /// Returns:
    ///     VersionCurrentResponse: Current version state.
    ///
    /// If the Dataset was created without a client reference (legacy code),
    /// use `client.version_current(dataset.id)` instead.
    #[tokio_wrap::sync]
    pub fn version_current(&self) -> Result<VersionCurrentResponse, Error> {
        let client_ref = self.client.as_ref().ok_or_else(|| {
            Error::TypeError(
                "Dataset has no client reference. Use client.version_current(dataset.id) instead."
                    .to_string(),
            )
        })?;
        Ok(VersionCurrentResponse(
            client_ref.version_current(self.inner.id()).await?,
        ))
    }

    /// Get the version summary for this dataset.
    ///
    /// Returns:
    ///     DatasetSummary: Summary metrics for the dataset.
    ///
    /// If the Dataset was created without a client reference (legacy code),
    /// use `client.version_summary(dataset.id)` instead.
    #[tokio_wrap::sync]
    pub fn version_summary(&self) -> Result<DatasetSummary, Error> {
        let client_ref = self.client.as_ref().ok_or_else(|| {
            Error::TypeError(
                "Dataset has no client reference. Use client.version_summary(dataset.id) instead."
                    .to_string(),
            )
        })?;
        Ok(DatasetSummary(
            client_ref.version_summary(self.inner.id()).await?,
        ))
    }

    /// Recalculate the version summary for this dataset.
    ///
    /// Returns:
    ///     DatasetSummary: Recalculated summary metrics.
    ///
    /// If the Dataset was created without a client reference (legacy code),
    /// use `client.version_summary_recalculate(dataset.id)` instead.
    #[tokio_wrap::sync]
    pub fn version_summary_recalculate(&self) -> Result<DatasetSummary, Error> {
        let client_ref = self.client.as_ref().ok_or_else(|| {
            Error::TypeError(
                "Dataset has no client reference. Use client.version_summary_recalculate(dataset.id) instead."
                    .to_string(),
            )
        })?;
        Ok(DatasetSummary(
            client_ref
                .version_summary_recalculate(self.inner.id())
                .await?,
        ))
    }
}

#[pyclass(module = "edgefirst_client", from_py_object)]
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Label(edgefirst_client::Label);

#[pymethods]
impl Label {
    #[getter]
    pub fn id(&self) -> u64 {
        self.0.id()
    }

    #[getter]
    pub fn name(&self) -> &str {
        self.0.name()
    }

    #[getter]
    pub fn index(&self) -> u64 {
        self.0.index()
    }

    /// Dataset ID this label belongs to. `None` if this label was fetched
    /// via a tag-scoped query where the server omitted `dataset_id` and no
    /// backfill was available.
    #[getter]
    pub fn dataset_id(&self) -> Option<DatasetID> {
        self.0.dataset_id().map(DatasetID)
    }

    /// The label's display color as a packed RGB integer, if the server
    /// returned one. Populated on both HEAD and tag-scoped reads.
    #[getter]
    pub fn color(&self) -> Option<u64> {
        self.0.color()
    }

    #[allow(deprecated)]
    #[tokio_wrap::sync]
    pub fn remove(&self, client: &Client) -> Result<(), Error> {
        Ok(self.0.remove(&client.0).await?)
    }

    #[allow(deprecated)]
    #[tokio_wrap::sync]
    pub fn set_name(&mut self, client: &Client, name: &str) -> Result<(), Error> {
        Ok(self.0.set_name(&client.0, name).await?)
    }

    #[allow(deprecated)]
    #[tokio_wrap::sync]
    pub fn set_index(&mut self, client: &Client, index: u64) -> Result<(), Error> {
        Ok(self.0.set_index(&client.0, index).await?)
    }

    pub fn __repr__(&self) -> String {
        format!(
            "Label(id={}, index={}, name='{}')",
            self.id(),
            self.index(),
            self.name()
        )
    }

    pub fn __str__(&self) -> String {
        format!("{}", self)
    }
}

impl Display for Label {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}", self.name())
    }
}

/// A dataset group for organizing samples into logical subsets.
///
/// Groups partition samples within a dataset for purposes such as training,
/// validation, and testing. Common group names include "train", "val", and
/// "test", following conventions from datasets like COCO and ImageNet.
///
/// Each sample can belong to at most one group. Groups are managed at the
/// dataset level and can be created, listed, and assigned to samples through
/// the Client.
///
/// Example:
///     >>> groups = client.groups(dataset_id)
///     >>> for group in groups:
///     ...     print(f"{group.name}: {group.id}")
///     train: 1
///     val: 2
#[pyclass(module = "edgefirst_client", from_py_object)]
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Group(edgefirst_client::Group);

#[pymethods]
impl Group {
    /// The unique numeric identifier for this group.
    ///
    /// This ID is used when assigning samples to groups via
    /// `set_sample_group_id()`.
    #[getter]
    pub fn id(&self) -> u64 {
        self.0.id
    }

    /// The human-readable name of the group (e.g., "train", "val", "test").
    ///
    /// Group names are unique within a dataset.
    #[getter]
    pub fn name(&self) -> &str {
        &self.0.name
    }

    pub fn __repr__(&self) -> String {
        format!("Group(id={}, name='{}')", self.id(), self.name())
    }

    pub fn __str__(&self) -> String {
        self.name().to_string()
    }
}

/// Billing usage summary for an organization.
#[pyclass(module = "edgefirst_client")]
pub struct UsageSummary(edgefirst_client::UsageSummary);

#[pymethods]
impl UsageSummary {
    /// The organization's available credits.
    #[getter]
    pub fn credits(&self) -> f64 {
        self.0.credits()
    }

    /// The organization's available funds.
    #[getter]
    pub fn funds(&self) -> f64 {
        self.0.funds()
    }

    /// Total spendable balance (credits + funds).
    #[getter]
    pub fn total(&self) -> f64 {
        self.0.total()
    }
}

/// An item in the recycle bin, from :py:meth:`Client.recycle_bin`.
///
/// Deleted items count against the organization's quota until they are
/// purged with :py:meth:`Client.purge_recycle_bin`.
#[pyclass(module = "edgefirst_client")]
pub struct RecycleBinItem(edgefirst_client::RecycleBinItem);

#[pymethods]
impl RecycleBinItem {
    /// The item's prefixed ID, such as ``"ds-1a"`` or ``"p-2"``.
    #[getter]
    pub fn id(&self) -> String {
        self.0.id().to_string()
    }

    /// The item's name. Validation sessions have no name, so this is their
    /// description.
    #[getter]
    pub fn name(&self) -> &str {
        self.0.name()
    }

    /// When the item was deleted.
    #[getter]
    pub fn deleted(&self, py: Python<'_>) -> PyResult<Py<PyDateTime>> {
        Ok(self.0.deleted().into_pyobject(py)?.into())
    }

    fn __repr__(&self) -> String {
        format!("RecycleBinItem('{}', '{}')", self.0.id(), self.0.name())
    }
}

/// Converts one Python recycle bin item reference: a prefixed ID string or
/// one of the ID classes. A bare int is rejected because it does not say
/// which kind of item it is.
fn recycle_bin_item_id(
    value: &Bound<'_, PyAny>,
) -> Result<edgefirst_client::RecycleBinItemID, Error> {
    if let Ok(s) = value.extract::<String>() {
        return Ok(s.parse()?);
    }
    if let Ok(id) = value.extract::<ProjectID>() {
        return Ok(id.0.into());
    }
    if let Ok(id) = value.extract::<DatasetID>() {
        return Ok(id.0.into());
    }
    if let Ok(id) = value.extract::<AnnotationSetID>() {
        return Ok(id.0.into());
    }
    if let Ok(id) = value.extract::<ExperimentID>() {
        return Ok(id.0.into());
    }
    if let Ok(id) = value.extract::<TrainingSessionID>() {
        return Ok(id.0.into());
    }
    if let Ok(id) = value.extract::<ValidationSessionID>() {
        return Ok(id.0.into());
    }
    Err(Error::TypeError(
        "recycle bin item must be a prefixed ID string or a ProjectID, DatasetID, \
         AnnotationSetID, ExperimentID, TrainingSessionID or ValidationSessionID"
            .into(),
    ))
}

/// Group membership count within a :class:`GroupSummary`.
#[pyclass(module = "edgefirst_client", skip_from_py_object)]
#[derive(Clone, Debug)]
pub struct GroupCount(edgefirst_client::GroupCount);

#[pymethods]
impl GroupCount {
    /// The group ID.
    #[getter]
    pub fn id(&self) -> u64 {
        self.0.id
    }

    /// The group name.
    #[getter]
    pub fn name(&self) -> &str {
        &self.0.name
    }

    /// Number of images assigned to the group.
    #[getter]
    pub fn images(&self) -> u64 {
        self.0.images
    }

    /// Number of distinct sequences with at least one image in the group.
    #[getter]
    pub fn sequences(&self) -> u64 {
        self.0.sequences
    }

    pub fn __repr__(&self) -> String {
        format!(
            "GroupCount(id={}, name={:?}, images={}, sequences={})",
            self.0.id, self.0.name, self.0.images, self.0.sequences
        )
    }
}

/// Group membership counts for a dataset.
#[pyclass(module = "edgefirst_client", skip_from_py_object)]
#[derive(Clone, Debug)]
pub struct GroupSummary(edgefirst_client::GroupSummary);

#[pymethods]
impl GroupSummary {
    /// Total number of images in the dataset.
    #[getter]
    pub fn total(&self) -> u64 {
        self.0.total
    }

    /// Number of images that belong to no group.
    #[getter]
    pub fn ungrouped(&self) -> u64 {
        self.0.ungrouped
    }

    /// Counts for each group in the dataset.
    #[getter]
    pub fn groups(&self) -> Vec<GroupCount> {
        self.0.groups.iter().cloned().map(GroupCount).collect()
    }

    /// Number of sequences whose images are spread over more than one group.
    #[getter]
    pub fn mixed_sequences(&self) -> u64 {
        self.0.mixed_sequences
    }

    pub fn __repr__(&self) -> String {
        format!(
            "GroupSummary(total={}, ungrouped={}, groups={}, mixed_sequences={})",
            self.0.total,
            self.0.ungrouped,
            self.0.groups.len(),
            self.0.mixed_sequences
        )
    }
}

/// The outcome of a split for one target group.
#[pyclass(module = "edgefirst_client", skip_from_py_object)]
#[derive(Clone, Debug)]
pub struct SplitGroupResult(edgefirst_client::SplitGroupResult);

#[pymethods]
impl SplitGroupResult {
    /// The group ID, or None if the group does not exist (a dry run, or a
    /// split that moved no image at all).
    #[getter]
    pub fn id(&self) -> Option<u64> {
        self.0.id
    }

    /// The group name.
    #[getter]
    pub fn name(&self) -> &str {
        &self.0.name
    }

    /// Whether this call created the group.
    #[getter]
    pub fn created(&self) -> bool {
        self.0.created
    }

    /// The requested share, as a percentage of the split samples.
    #[getter]
    pub fn target_percent(&self) -> f64 {
        self.0.target_percent
    }

    /// The share actually achieved, as a percentage of the split samples.
    #[getter]
    pub fn achieved_percent(&self) -> f64 {
        self.0.achieved_percent
    }

    /// Number of images assigned to the group by the split.
    #[getter]
    pub fn images(&self) -> u64 {
        self.0.images
    }

    /// Number of sequences assigned to the group by the split.
    #[getter]
    pub fn sequences(&self) -> u64 {
        self.0.sequences
    }

    pub fn __repr__(&self) -> String {
        format!(
            "SplitGroupResult(id={}, name={:?}, created={}, target_percent={}, \
             achieved_percent={}, images={}, sequences={})",
            self.0
                .id
                .map_or_else(|| "None".to_string(), |id| id.to_string()),
            self.0.name,
            if self.0.created { "True" } else { "False" },
            self.0.target_percent,
            self.0.achieved_percent,
            self.0.images,
            self.0.sequences
        )
    }
}

/// The result of :meth:`Client.split_groups`.
#[pyclass(module = "edgefirst_client", skip_from_py_object)]
#[derive(Clone, Debug)]
pub struct SplitReport(edgefirst_client::SplitReport);

#[pymethods]
impl SplitReport {
    /// The seed used; pass it back to reproduce the same assignment.
    #[getter]
    pub fn seed(&self) -> &str {
        &self.0.seed
    }

    /// The scope the server applied.
    #[getter]
    pub fn scope(&self) -> &str {
        &self.0.scope
    }

    /// Target groups in request order, followed by any non-target group that
    /// ungrouped frames joined.
    #[getter]
    pub fn groups(&self) -> Vec<SplitGroupResult> {
        self.0
            .groups
            .iter()
            .cloned()
            .map(SplitGroupResult)
            .collect()
    }

    /// Number of images left without a group.
    #[getter]
    pub fn ungrouped(&self) -> u64 {
        self.0.ungrouped
    }

    /// Number of sequences skipped because their images already span several
    /// groups.
    #[getter]
    pub fn skipped_mixed_sequences(&self) -> u64 {
        self.0.skipped_mixed_sequences
    }

    pub fn __repr__(&self) -> String {
        format!(
            "SplitReport(seed={:?}, scope={:?}, groups={}, ungrouped={}, \
             skipped_mixed_sequences={})",
            self.0.seed,
            self.0.scope,
            self.0.groups.len(),
            self.0.ungrouped,
            self.0.skipped_mixed_sequences
        )
    }
}

impl Display for Group {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}", self.name())
    }
}

/// A legacy free-form tag on a dataset (`tags.list_dataset`).
///
/// Unrelated to dataset version tags (see `VersionTag`) — this is the
/// older, simple string-tagging feature.
#[pyclass(module = "edgefirst_client")]
pub struct Tag(edgefirst_client::Tag);

#[pymethods]
impl Tag {
    #[getter]
    pub fn id(&self) -> u64 {
        self.0.id
    }

    #[getter]
    pub fn name(&self) -> String {
        self.0.name.clone()
    }

    #[getter]
    pub fn dataset_id(&self) -> u64 {
        self.0.dataset_id
    }
}

#[pyclass(module = "edgefirst_client")]
pub struct AnnotationSet {
    inner: edgefirst_client::AnnotationSet,
    client: Option<Arc<edgefirst_client::Client>>,
}

impl AnnotationSet {
    fn with_client(
        inner: edgefirst_client::AnnotationSet,
        client: Arc<edgefirst_client::Client>,
    ) -> Self {
        Self {
            inner,
            client: Some(client),
        }
    }
}

impl Display for AnnotationSet {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}", self.inner)
    }
}

#[pymethods]
impl AnnotationSet {
    #[getter]
    pub fn id(&self) -> AnnotationSetID {
        AnnotationSetID(self.inner.id())
    }

    #[getter]
    pub fn uid(&self, py: Python<'_>) -> PyResult<String> {
        warn_uid_deprecated(py, "AnnotationSet")?;
        Ok(self.inner.id().to_string())
    }

    /// Dataset ID this annotation set belongs to. `None` if this
    /// annotation set was fetched via a tag-scoped query where the server
    /// omitted `dataset_id` and no backfill was available.
    #[getter]
    pub fn dataset_id(&self) -> Option<DatasetID> {
        self.inner.dataset_id().map(DatasetID)
    }

    #[getter]
    pub fn name(&self) -> &str {
        self.inner.name()
    }

    #[getter]
    pub fn description(&self) -> &str {
        self.inner.description()
    }

    /// Creation timestamp, or `None` if this annotation set was fetched
    /// via a tag-scoped query (the server's tag snapshot does not retain
    /// a creation timestamp).
    #[getter]
    pub fn created(&self, py: Python<'_>) -> PyResult<Option<Py<PyDateTime>>> {
        self.inner
            .created()
            .map(|dt| Ok(dt.into_pyobject(py)?.into()))
            .transpose()
    }

    /// Get annotations for this annotation set.
    ///
    /// Args:
    ///     groups: List of dataset groups (train, val, test)
    ///     annotation_types: List of annotation types to filter
    ///     progress: Optional callback for fetch progress. Supports two
    ///         signatures:
    ///         - `callback(current, total)` - basic progress (backwards
    ///           compatible)
    ///         - `callback(current, total, status)` - with status message
    ///           (v2.8.0+)
    ///
    /// Progress:
    ///     Reports progress with status=None as samples are fetched and
    ///     processed for their annotations. Progress unit is samples
    ///     processed (not individual annotations).
    ///
    /// Returns:
    ///     List[Annotation]: Annotations in this set
    #[pyo3(signature = (groups = vec![], annotation_types = vec![], progress = None, version = None))]
    #[tokio_wrap::sync]
    pub fn annotations(
        &self,
        groups: Vec<String>,
        annotation_types: Vec<AnnotationType>,
        progress: Option<Py<PyAny>>,
        version: Option<String>,
    ) -> Result<Vec<Annotation>, Error> {
        let client_ref = self.client.as_ref().ok_or_else(|| {
            Error::TypeError(
                "AnnotationSet has no client reference. Use client.annotations(annotation_set.id, ...) instead."
                    .to_string(),
            )
        })?;

        let annotation_types_converted: Vec<edgefirst_client::AnnotationType> = annotation_types
            .into_iter()
            .map(|x| match x {
                AnnotationType::Box2d => edgefirst_client::AnnotationType::Box2d,
                AnnotationType::Box3d => edgefirst_client::AnnotationType::Box3d,
                AnnotationType::Polygon => edgefirst_client::AnnotationType::Polygon,
                AnnotationType::Mask => edgefirst_client::AnnotationType::Mask,
            })
            .collect();

        match progress {
            Some(progress) => {
                let (tx, rx) = mpsc::channel(1);
                let client = client_ref.clone();
                let annotation_set_id = self.inner.id();
                let groups_clone = groups.clone();
                let annotation_types_clone = annotation_types_converted.clone();
                let version_clone = version.clone();

                let task = std::thread::spawn(move || {
                    let rt = tokio::runtime::Runtime::new().unwrap();
                    rt.block_on(async {
                        client
                            .annotations(
                                annotation_set_id,
                                &groups_clone,
                                &annotation_types_clone,
                                Some(tx),
                                version_clone.as_deref(),
                            )
                            .await
                    })
                });

                Ok(forward_progress(&progress, rx, task)?
                    .into_iter()
                    .map(Annotation)
                    .collect())
            }
            None => {
                let annotations = client_ref
                    .annotations(
                        self.inner.id(),
                        &groups,
                        &annotation_types_converted,
                        None,
                        version.as_deref(),
                    )
                    .await?;
                Ok(annotations.into_iter().map(Annotation).collect())
            }
        }
    }

    /// Delete this annotation set.
    ///
    /// Requires an embedded client reference (annotation sets returned by the
    /// client methods automatically have one).
    ///
    /// If the AnnotationSet was created without a client reference, use
    /// `client.delete_annotation_set(annotation_set.id)` instead.
    #[tokio_wrap::sync]
    pub fn delete(&self) -> Result<(), Error> {
        let client_ref = self.client.as_ref().ok_or_else(|| {
            Error::TypeError(
                "AnnotationSet has no client reference. Use client.delete_annotation_set(annotation_set.id) instead."
                    .to_string(),
            )
        })?;
        Ok(client_ref.delete_annotation_set(self.inner.id()).await?)
    }
}

#[pyclass(module = "edgefirst_client")]
pub struct Experiment {
    inner: edgefirst_client::Experiment,
    client: Option<Arc<edgefirst_client::Client>>,
}

impl Experiment {
    fn with_client(
        inner: edgefirst_client::Experiment,
        client: Arc<edgefirst_client::Client>,
    ) -> Self {
        Self {
            inner,
            client: Some(client),
        }
    }
}

impl Display for Experiment {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}", self.inner)
    }
}

#[pymethods]
impl Experiment {
    #[getter]
    pub fn id(&self) -> ExperimentID {
        ExperimentID(self.inner.id())
    }

    #[getter]
    pub fn uid(&self, py: Python<'_>) -> PyResult<String> {
        warn_uid_deprecated(py, "Experiment")?;
        Ok(self.inner.id().to_string())
    }

    #[getter]
    pub fn name(&self) -> &str {
        self.inner.name()
    }

    #[getter]
    pub fn description(&self) -> &str {
        self.inner.description()
    }

    /// Get training sessions for this experiment.
    #[pyo3(signature = (name = None))]
    #[tokio_wrap::sync]
    pub fn training_sessions(&self, name: Option<&str>) -> Result<Vec<TrainingSession>, Error> {
        let client_ref = self.client.as_ref().ok_or_else(|| {
            Error::TypeError(
                "Experiment has no client reference. Use client.training_sessions(experiment.id) instead."
                    .to_string(),
            )
        })?;
        let client_arc = Arc::new((**client_ref).clone());
        let sessions = client_ref.training_sessions(self.inner.id(), name).await?;
        Ok(sessions
            .into_iter()
            .map(|s| TrainingSession::with_client(s, Arc::clone(&client_arc)))
            .collect())
    }
}

#[pyclass(module = "edgefirst_client")]
pub struct TrainingSession {
    inner: edgefirst_client::TrainingSession,
    client: Option<Arc<edgefirst_client::Client>>,
}

impl TrainingSession {
    /// Create a TrainingSession with a client reference (for new ergonomic API)
    fn with_client(
        inner: edgefirst_client::TrainingSession,
        client: Arc<edgefirst_client::Client>,
    ) -> Self {
        Self {
            inner,
            client: Some(client),
        }
    }

    /// Create a TrainingSession without a client reference (legacy)
    #[allow(dead_code)]
    fn without_client(inner: edgefirst_client::TrainingSession) -> Self {
        Self {
            inner,
            client: None,
        }
    }
}

impl Display for TrainingSession {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}", self.inner)
    }
}

#[pymethods]
impl TrainingSession {
    #[getter]
    pub fn id(&self) -> TrainingSessionID {
        TrainingSessionID(self.inner.id())
    }

    #[getter]
    pub fn uid(&self, py: Python<'_>) -> PyResult<String> {
        warn_uid_deprecated(py, "TrainingSession")?;
        Ok(self.inner.id().to_string())
    }

    #[getter]
    pub fn experiment_id(&self) -> ExperimentID {
        ExperimentID(self.inner.experiment_id())
    }

    #[getter]
    pub fn model(&self) -> &str {
        self.inner.model()
    }

    #[getter]
    pub fn name(&self) -> &str {
        self.inner.name()
    }

    #[getter]
    pub fn description(&self) -> &str {
        self.inner.description()
    }

    #[getter]
    pub fn model_params<'py>(&self, py: Python<'py>) -> Result<Py<PyDict>, Error> {
        let params = PyDict::new(py);

        for (key, value) in self.inner.model_params() {
            let value = Parameter::from(value.clone());
            params.set_item(key, value.into_pyobject(py)?)?;
        }

        Ok(params.into())
    }

    #[getter]
    pub fn dataset_params(&self) -> DatasetParams {
        DatasetParams(self.inner.dataset_params().clone())
    }

    #[getter]
    pub fn task(&self) -> Task {
        Task(self.inner.task())
    }

    /// Get metrics for this training session.
    ///
    /// New API (v2.6.0+): `session.metrics()` - uses embedded client reference
    /// Deprecated API: `session.metrics(client)` - passing client explicitly
    #[pyo3(signature = (client=None))]
    #[tokio_wrap::sync]
    pub fn metrics<'py>(
        &self,
        py: Python<'py>,
        client: Option<&Client>,
    ) -> Result<Py<PyDict>, Error> {
        let client_ref = if let Some(c) = client {
            warn_method_deprecated(py, "TrainingSession", "metrics")?;
            &c.0
        } else {
            self.client.as_ref().ok_or_else(|| {
                Error::TypeError(
                    "TrainingSession has no client reference. Use session.metrics(client) instead."
                        .to_string(),
                )
            })?
        };

        let metrics = PyDict::new(py);
        for (key, value) in self.inner.metrics(client_ref).await? {
            let value = Parameter::from(value.clone());
            metrics.set_item(key, value.into_pyobject(py)?)?;
        }

        Ok(metrics.into())
    }

    /// Set metrics for this training session.
    ///
    /// New API (v2.6.0+): `session.set_metrics(metrics)` - uses embedded client
    /// reference Deprecated API: `session.set_metrics(client, metrics)` -
    /// passing client explicitly
    #[pyo3(signature = (metrics_or_client, metrics=None))]
    #[tokio_wrap::sync]
    pub fn set_metrics<'py>(
        &self,
        py: Python<'py>,
        metrics_or_client: &Bound<'py, PyAny>,
        metrics: Option<HashMap<String, Bound<'py, PyAny>>>,
    ) -> Result<(), Error> {
        // Try to extract as Client first (deprecated API)
        if let Ok(client) = metrics_or_client.extract::<PyRef<Client>>() {
            warn_method_deprecated(py, "TrainingSession", "set_metrics")?;
            let metrics = metrics.ok_or_else(|| {
                Error::TypeError(
                    "set_metrics() requires 'metrics' argument when using deprecated API"
                        .to_string(),
                )
            })?;
            let mut map = HashMap::<String, edgefirst_client::Parameter>::new();
            for (key, value) in metrics {
                let value: Parameter = value.try_into()?;
                map.insert(key, value.into());
            }
            return Ok(self.inner.set_metrics(&client.0, map).await?);
        }

        // Try to extract as dict (new API)
        if let Ok(metrics_dict) = metrics_or_client.extract::<HashMap<String, Bound<'py, PyAny>>>()
        {
            let client_ref = self.client.as_ref().ok_or_else(|| {
                Error::TypeError(
                    "TrainingSession has no client reference. Use session.set_metrics(client, metrics) instead."
                        .to_string(),
                )
            })?;
            let mut map = HashMap::<String, edgefirst_client::Parameter>::new();
            for (key, value) in metrics_dict {
                let value: Parameter = value.try_into()?;
                map.insert(key, value.into());
            }
            return Ok(self.inner.set_metrics(client_ref.as_ref(), map).await?);
        }

        Err(Error::TypeError(
            "set_metrics() first argument must be a dict (metrics) or Client (deprecated)"
                .to_string(),
        ))
    }

    /// Get artifacts for this training session.
    ///
    /// New API (v2.6.0+): `session.artifacts()` - uses embedded client
    /// reference Deprecated API: `session.artifacts(client)` - passing
    /// client explicitly
    #[pyo3(signature = (client=None))]
    #[tokio_wrap::sync]
    pub fn artifacts(
        &self,
        py: Python<'_>,
        client: Option<&Client>,
    ) -> Result<Vec<Artifact>, Error> {
        let client_ref = if let Some(c) = client {
            warn_method_deprecated(py, "TrainingSession", "artifacts")?;
            &c.0
        } else {
            self.client.as_ref().ok_or_else(|| {
                Error::TypeError(
                    "TrainingSession has no client reference. Use session.artifacts(client) instead."
                        .to_string(),
                )
            })?
        };

        let artifacts = client_ref
            .artifacts(self.inner.id())
            .await?
            .into_iter()
            .map(Artifact)
            .collect();
        Ok(artifacts)
    }

    /// Download an artifact file from the training session.
    ///
    /// New API (v2.6.0+): `session.download_artifact(filename)` - uses embedded
    /// client reference Deprecated API: `session.download_artifact(client,
    /// filename)` - passing client explicitly
    #[pyo3(signature = (filename_or_client, filename=None))]
    #[tokio_wrap::sync]
    pub fn download_artifact(
        &self,
        py: Python<'_>,
        filename_or_client: &Bound<'_, PyAny>,
        filename: Option<String>,
    ) -> Result<Vec<u8>, Error> {
        // Try to extract as Client first (deprecated API)
        if let Ok(client) = filename_or_client.extract::<PyRef<Client>>() {
            warn_method_deprecated(py, "TrainingSession", "download_artifact")?;
            let filename = filename.ok_or_else(|| {
                Error::TypeError(
                    "download_artifact() requires 'filename' argument when using deprecated API"
                        .to_string(),
                )
            })?;
            return Ok(self.inner.download_artifact(&client.0, &filename).await?);
        }

        // Try to extract as filename string (new API)
        if let Ok(fname) = filename_or_client.extract::<String>() {
            let client_ref = self.client.as_ref().ok_or_else(|| {
                Error::TypeError(
                    "TrainingSession has no client reference. Use session.download_artifact(client, filename) instead."
                        .to_string(),
                )
            })?;
            return Ok(self
                .inner
                .download_artifact(client_ref.as_ref(), &fname)
                .await?);
        }

        Err(Error::TypeError(
            "download_artifact() first argument must be a string (filename) or Client (deprecated)"
                .to_string(),
        ))
    }

    /// Upload an artifact file to the training session.
    ///
    /// New API (v2.6.0+): `session.upload_artifact(filename, path)` - uses
    /// embedded client reference Deprecated API:
    /// `session.upload_artifact(client, filename, path)` - passing client
    /// explicitly
    #[pyo3(signature = (filename_or_client, filename_or_path=None, path=None))]
    #[tokio_wrap::sync]
    pub fn upload_artifact(
        &self,
        py: Python<'_>,
        filename_or_client: &Bound<'_, PyAny>,
        filename_or_path: Option<&Bound<'_, PyAny>>,
        path: Option<PathBuf>,
    ) -> Result<(), Error> {
        // Try to extract as Client first (deprecated API)
        if let Ok(client) = filename_or_client.extract::<PyRef<Client>>() {
            warn_method_deprecated(py, "TrainingSession", "upload_artifact")?;
            let filename = filename_or_path
                .ok_or_else(|| {
                    Error::TypeError(
                        "upload_artifact() requires 'filename' argument when using deprecated API"
                            .to_string(),
                    )
                })?
                .extract::<String>()?;
            let path = path.unwrap_or_else(|| PathBuf::from(&filename));
            return Ok(self
                .inner
                .upload_artifact(&client.0, &filename, path)
                .await?);
        }

        // Try to extract as filename string (new API)
        if let Ok(fname) = filename_or_client.extract::<String>() {
            let client_ref = self.client.as_ref().ok_or_else(|| {
                Error::TypeError(
                    "TrainingSession has no client reference. Use session.upload_artifact(client, filename, path) instead."
                        .to_string(),
                )
            })?;
            // In new API: filename_or_path is the path, and path is unused
            let file_path = filename_or_path
                .map(|p| p.extract::<PathBuf>())
                .transpose()?
                .unwrap_or_else(|| PathBuf::from(&fname));
            return Ok(self
                .inner
                .upload_artifact(client_ref.as_ref(), &fname, file_path)
                .await?);
        }

        Err(Error::TypeError(
            "upload_artifact() first argument must be a string (filename) or Client (deprecated)"
                .to_string(),
        ))
    }

    /// Download a checkpoint file from the training session.
    ///
    /// New API (v2.6.0+): `session.download_checkpoint(filename)` - uses
    /// embedded client reference Deprecated API:
    /// `session.download_checkpoint(client, filename)` - passing client
    /// explicitly
    #[pyo3(signature = (filename_or_client, filename=None))]
    #[tokio_wrap::sync]
    pub fn download_checkpoint(
        &self,
        py: Python<'_>,
        filename_or_client: &Bound<'_, PyAny>,
        filename: Option<String>,
    ) -> Result<Vec<u8>, Error> {
        // Try to extract as Client first (deprecated API)
        if let Ok(client) = filename_or_client.extract::<PyRef<Client>>() {
            warn_method_deprecated(py, "TrainingSession", "download_checkpoint")?;
            let filename = filename.ok_or_else(|| {
                Error::TypeError(
                    "download_checkpoint() requires 'filename' argument when using deprecated API"
                        .to_string(),
                )
            })?;
            return Ok(self.inner.download_checkpoint(&client.0, &filename).await?);
        }

        // Try to extract as filename string (new API)
        if let Ok(fname) = filename_or_client.extract::<String>() {
            let client_ref = self.client.as_ref().ok_or_else(|| {
                Error::TypeError(
                    "TrainingSession has no client reference. Use session.download_checkpoint(client, filename) instead."
                        .to_string(),
                )
            })?;
            return Ok(self
                .inner
                .download_checkpoint(client_ref.as_ref(), &fname)
                .await?);
        }

        Err(Error::TypeError(
            "download_checkpoint() first argument must be a string (filename) or Client (deprecated)"
                .to_string(),
        ))
    }

    /// Upload a checkpoint file to the training session.
    ///
    /// New API (v2.6.0+): `session.upload_checkpoint(filename, path)` - uses
    /// embedded client reference Deprecated API:
    /// `session.upload_checkpoint(client, filename, path)` - passing client
    /// explicitly
    #[pyo3(signature = (filename_or_client, filename_or_path=None, path=None))]
    #[tokio_wrap::sync]
    pub fn upload_checkpoint(
        &self,
        py: Python<'_>,
        filename_or_client: &Bound<'_, PyAny>,
        filename_or_path: Option<&Bound<'_, PyAny>>,
        path: Option<PathBuf>,
    ) -> Result<(), Error> {
        // Try to extract as Client first (deprecated API)
        if let Ok(client) = filename_or_client.extract::<PyRef<Client>>() {
            warn_method_deprecated(py, "TrainingSession", "upload_checkpoint")?;
            let filename = filename_or_path
                .ok_or_else(|| {
                    Error::TypeError(
                        "upload_checkpoint() requires 'filename' argument when using deprecated API"
                            .to_string(),
                    )
                })?
                .extract::<String>()?;
            let path = path.unwrap_or_else(|| PathBuf::from(&filename));
            return Ok(self
                .inner
                .upload_checkpoint(&client.0, &filename, path)
                .await?);
        }

        // Try to extract as filename string (new API)
        if let Ok(fname) = filename_or_client.extract::<String>() {
            let client_ref = self.client.as_ref().ok_or_else(|| {
                Error::TypeError(
                    "TrainingSession has no client reference. Use session.upload_checkpoint(client, filename, path) instead."
                        .to_string(),
                )
            })?;
            // In new API: filename_or_path is the path, and path is unused
            let file_path = filename_or_path
                .map(|p| p.extract::<PathBuf>())
                .transpose()?
                .unwrap_or_else(|| PathBuf::from(&fname));
            return Ok(self
                .inner
                .upload_checkpoint(client_ref.as_ref(), &fname, file_path)
                .await?);
        }

        Err(Error::TypeError(
            "upload_checkpoint() first argument must be a string (filename) or Client (deprecated)"
                .to_string(),
        ))
    }

    /// Upload files to the training session.
    ///
    /// New API (v2.6.0+): `session.upload(files)` - uses embedded client
    /// reference Deprecated API: `session.upload(client, files)` - passing
    /// client explicitly
    ///
    /// Args:
    ///     files_or_client: Either List[Tuple[str, Path]] (new API) or Client
    /// (deprecated)     files: List[Tuple[str, Path]] when using deprecated
    /// API
    #[pyo3(signature = (files_or_client, files=None))]
    #[tokio_wrap::sync]
    pub fn upload(
        &self,
        py: Python<'_>,
        files_or_client: &Bound<'_, PyAny>,
        files: Option<Vec<(String, PathBuf)>>,
    ) -> Result<(), Error> {
        // Try to extract as Client first (deprecated API)
        if let Ok(client) = files_or_client.extract::<PyRef<Client>>() {
            warn_method_deprecated(py, "TrainingSession", "upload")?;
            let files = files.ok_or_else(|| {
                Error::TypeError(
                    "upload() requires 'files' argument when using deprecated API".to_string(),
                )
            })?;
            return Ok(self.inner.upload(&client.0, &files).await?);
        }

        // Try to extract as files list (new API)
        if let Ok(files_list) = files_or_client.extract::<Vec<(String, PathBuf)>>() {
            let client_ref = self.client.as_ref().ok_or_else(|| {
                Error::TypeError(
                    "TrainingSession has no client reference. Use session.upload(client, files) instead."
                        .to_string(),
                )
            })?;
            return Ok(self.inner.upload(client_ref.as_ref(), &files_list).await?);
        }

        Err(Error::TypeError(
            "upload() first argument must be a list of (str, Path) tuples or Client (deprecated)"
                .to_string(),
        ))
    }

    /// Download a file from the training session.
    ///
    /// New API (v2.6.0+): `session.download(filename)` - uses embedded client
    /// reference Deprecated API: `session.download(client, filename)` -
    /// passing client explicitly
    ///
    /// Args:
    ///     filename_or_client: Either str filename (new API) or Client
    /// (deprecated)     filename: str filename when using deprecated API
    #[pyo3(signature = (filename_or_client, filename=None))]
    #[tokio_wrap::sync]
    pub fn download(
        &self,
        py: Python<'_>,
        filename_or_client: &Bound<'_, PyAny>,
        filename: Option<String>,
    ) -> Result<String, Error> {
        // Try to extract as Client first (deprecated API)
        if let Ok(client) = filename_or_client.extract::<PyRef<Client>>() {
            warn_method_deprecated(py, "TrainingSession", "download")?;
            let filename = filename.ok_or_else(|| {
                Error::TypeError(
                    "download() requires 'filename' argument when using deprecated API".to_string(),
                )
            })?;
            return Ok(self.inner.download(&client.0, &filename).await?);
        }

        // Try to extract as filename string (new API)
        if let Ok(fname) = filename_or_client.extract::<String>() {
            let client_ref = self.client.as_ref().ok_or_else(|| {
                Error::TypeError(
                    "TrainingSession has no client reference. Use session.download(client, filename) instead."
                        .to_string(),
                )
            })?;
            return Ok(self.inner.download(client_ref.as_ref(), &fname).await?);
        }

        Err(Error::TypeError(
            "download() first argument must be a string (filename) or Client (deprecated)"
                .to_string(),
        ))
    }
}

/// Result of `Client.start_validation_session`.
///
/// `task_id` is the backing BackgroundTask row id (passable to
/// `task_info` etc.); `session_id` is the freshly-minted
/// `ValidationSessionID` for downstream data ops and the matching
/// `delete_validation_sessions` call in test teardown. The session_id
/// is optional because the underlying `cloud.server.start` endpoint
/// also returns non-validation tasks; for a user-managed validation
/// session this is always populated.
#[pyclass(module = "edgefirst_client")]
pub struct NewValidationSession {
    inner: edgefirst_client::NewValidationSession,
}

#[pymethods]
impl NewValidationSession {
    #[getter]
    pub fn task_id(&self) -> TaskID {
        TaskID(self.inner.task_id)
    }

    #[getter]
    pub fn session_id(&self) -> Option<ValidationSessionID> {
        self.inner.session_id.map(ValidationSessionID)
    }

    pub fn __repr__(&self) -> String {
        format!(
            "NewValidationSession(task_id={}, session_id={})",
            self.inner.task_id,
            self.inner
                .session_id
                .map(|id| id.to_string())
                .unwrap_or_else(|| "None".to_string()),
        )
    }
}

#[pyclass(module = "edgefirst_client")]
pub struct ValidationSession {
    inner: edgefirst_client::ValidationSession,
    client: Option<Arc<edgefirst_client::Client>>,
}

impl ValidationSession {
    /// Create a ValidationSession with a client reference (for new ergonomic
    /// API)
    fn with_client(
        inner: edgefirst_client::ValidationSession,
        client: Arc<edgefirst_client::Client>,
    ) -> Self {
        Self {
            inner,
            client: Some(client),
        }
    }

    /// Create a ValidationSession without a client reference (legacy)
    #[allow(dead_code)]
    fn without_client(inner: edgefirst_client::ValidationSession) -> Self {
        Self {
            inner,
            client: None,
        }
    }
}

#[pymethods]
impl ValidationSession {
    #[getter]
    pub fn id(&self) -> ValidationSessionID {
        ValidationSessionID(self.inner.id())
    }

    #[getter]
    pub fn uid(&self, py: Python<'_>) -> PyResult<String> {
        warn_uid_deprecated(py, "ValidationSession")?;
        Ok(self.inner.id().to_string())
    }

    #[getter]
    pub fn name(&self) -> &str {
        self.inner.name()
    }

    #[getter]
    pub fn description(&self) -> &str {
        self.inner.description()
    }

    #[getter]
    pub fn dataset_id(&self) -> DatasetID {
        DatasetID(self.inner.dataset_id())
    }

    #[getter]
    pub fn experiment_id(&self) -> ExperimentID {
        ExperimentID(self.inner.experiment_id())
    }

    #[getter]
    pub fn training_session_id(&self) -> TrainingSessionID {
        TrainingSessionID(self.inner.training_session_id())
    }

    #[getter]
    pub fn annotation_set_id(&self) -> AnnotationSetID {
        AnnotationSetID(self.inner.annotation_set_id())
    }

    #[getter]
    pub fn params<'py>(&self, py: Python<'py>) -> Result<Py<PyDict>, Error> {
        let params = PyDict::new(py);

        for (key, value) in self.inner.params() {
            let value = Parameter::from(value.clone());
            params.set_item(key, value.into_pyobject(py)?)?;
        }

        Ok(params.into())
    }

    #[getter]
    pub fn task(&self) -> Task {
        Task(self.inner.task().clone())
    }

    /// Get metrics for this validation session.
    ///
    /// New API (v2.6.0+): `session.metrics()` - uses embedded client reference
    /// Deprecated API: `session.metrics(client)` - passing client explicitly
    #[pyo3(signature = (client=None))]
    #[tokio_wrap::sync]
    pub fn metrics<'py>(
        &self,
        py: Python<'py>,
        client: Option<&Client>,
    ) -> Result<Py<PyDict>, Error> {
        let client_ref = if let Some(c) = client {
            warn_method_deprecated(py, "ValidationSession", "metrics")?;
            &c.0
        } else {
            self.client.as_ref().ok_or_else(|| {
                Error::TypeError(
                    "ValidationSession has no client reference. Use session.metrics(client) instead."
                        .to_string(),
                )
            })?
        };

        let metrics = PyDict::new(py);
        for (key, value) in self.inner.metrics(client_ref).await? {
            let value = Parameter::from(value.clone());
            metrics.set_item(key, value.into_pyobject(py)?)?;
        }

        Ok(metrics.into())
    }

    /// Set metrics for this validation session.
    ///
    /// New API (v2.6.0+): `session.set_metrics(metrics)` - uses embedded client
    /// reference Deprecated API: `session.set_metrics(client, metrics)` -
    /// passing client explicitly
    #[pyo3(signature = (metrics_or_client, metrics=None))]
    #[tokio_wrap::sync]
    pub fn set_metrics<'py>(
        &self,
        py: Python<'py>,
        metrics_or_client: &Bound<'py, PyAny>,
        metrics: Option<HashMap<String, Bound<'py, PyAny>>>,
    ) -> Result<(), Error> {
        // Try to extract as Client first (deprecated API)
        if let Ok(client) = metrics_or_client.extract::<PyRef<Client>>() {
            warn_method_deprecated(py, "ValidationSession", "set_metrics")?;
            let metrics = metrics.ok_or_else(|| {
                Error::TypeError(
                    "set_metrics() requires 'metrics' argument when using deprecated API"
                        .to_string(),
                )
            })?;
            let mut map = HashMap::<String, edgefirst_client::Parameter>::new();
            for (key, value) in metrics {
                let value: Parameter = value.try_into()?;
                map.insert(key, value.into());
            }
            return Ok(self.inner.set_metrics(&client.0, map).await?);
        }

        // Try to extract as dict (new API)
        if let Ok(metrics_dict) = metrics_or_client.extract::<HashMap<String, Bound<'py, PyAny>>>()
        {
            let client_ref = self.client.as_ref().ok_or_else(|| {
                Error::TypeError(
                    "ValidationSession has no client reference. Use session.set_metrics(client, metrics) instead."
                        .to_string(),
                )
            })?;
            let mut map = HashMap::<String, edgefirst_client::Parameter>::new();
            for (key, value) in metrics_dict {
                let value: Parameter = value.try_into()?;
                map.insert(key, value.into());
            }
            return Ok(self.inner.set_metrics(client_ref.as_ref(), map).await?);
        }

        Err(Error::TypeError(
            "set_metrics() first argument must be a dict (metrics) or Client (deprecated)"
                .to_string(),
        ))
    }

    /// Record the platform this validation ran on.
    ///
    /// `platform` is the `platform.yaml` document as a dict, or as JSON or
    /// YAML text. Any other type raises `TypeError`; a dict holding values
    /// JSON cannot represent raises the `json` module's `TypeError` or
    /// `ValueError`.
    #[tokio_wrap::sync]
    pub fn set_platform<'py>(&self, py: Python<'py>, platform: &Bound<'py, PyAny>) -> PyResult<()> {
        let platform = if let Ok(text) = platform.extract::<String>() {
            serde_json::Value::String(text)
        } else if platform.is_instance_of::<PyDict>() {
            // `allow_nan=False` rejects NaN and infinity in Python, where the
            // error names the value, rather than in serde_json.
            let kwargs = PyDict::new(py);
            kwargs.set_item("allow_nan", false)?;
            let text: String = py
                .import("json")?
                .call_method("dumps", (platform,), Some(&kwargs))?
                .extract()?;
            serde_json::from_str(&text)
                .map_err(|e| pyo3::exceptions::PyValueError::new_err(e.to_string()))?
        } else {
            return Err(pyo3::exceptions::PyTypeError::new_err(format!(
                "set_platform() platform must be a dict or str, not {}",
                platform.get_type().name()?
            )));
        };
        let client = self.client.as_ref().ok_or_else(|| {
            Error::TypeError("ValidationSession has no client reference.".to_string())
        })?;
        self.inner
            .set_platform(client.as_ref(), platform)
            .await
            .map_err(Error::from)?;
        Ok(())
    }

    /// Get artifacts for this validation session.
    ///
    /// New API (v2.6.0+): `session.artifacts()` - uses embedded client
    /// reference Deprecated API: `session.artifacts(client)` - passing
    /// client explicitly
    ///
    /// Note: Returns artifacts from the associated training session.
    #[pyo3(signature = (client=None))]
    #[tokio_wrap::sync]
    pub fn artifacts(
        &self,
        py: Python<'_>,
        client: Option<&Client>,
    ) -> Result<Vec<Artifact>, Error> {
        let client_ref = if let Some(c) = client {
            warn_method_deprecated(py, "ValidationSession", "artifacts")?;
            &c.0
        } else {
            self.client.as_ref().ok_or_else(|| {
                Error::TypeError(
                    "ValidationSession has no client reference. Use session.artifacts(client) instead."
                        .to_string(),
                )
            })?
        };

        // ValidationSession uses its associated training_session_id for artifacts
        let artifacts = client_ref
            .artifacts(self.inner.training_session_id())
            .await?
            .into_iter()
            .map(Artifact)
            .collect();
        Ok(artifacts)
    }

    /// Upload files to this validation session's data folder.
    ///
    /// Args:
    ///     client: The authenticated `Client` instance.
    ///     files: List of ``(filename, path)`` tuples to upload.
    ///     folder: Optional logical subdirectory under the session data root.
    ///     progress: Optional callback for upload progress. Supports two
    ///         signatures:
    ///         - ``callback(current, total)`` - basic progress (backwards
    ///           compatible)
    ///         - ``callback(current, total, status)`` - with status message
    ///
    /// Progress:
    ///     Emits byte-level progress as data is streamed to the server.
    ///     ``total`` equals the sum of all file sizes; ``current`` tracks
    ///     aggregate bytes sent across all files.
    ///
    /// Raises:
    ///     RuntimeError: If the upload fails.
    #[pyo3(signature = (client, files, folder=None, progress=None))]
    pub fn upload_data(
        &self,
        client: &Client,
        files: Vec<(String, PathBuf)>,
        folder: Option<String>,
        progress: Option<Py<PyAny>>,
    ) -> Result<(), Error> {
        match progress {
            Some(progress) => {
                let (tx, rx) = mpsc::channel(32);
                let inner = self.inner.clone();
                let client_inner = client.0.clone();
                let folder_clone = folder.clone();
                let task = std::thread::spawn(move || {
                    let rt = tokio::runtime::Runtime::new().unwrap();
                    rt.block_on(async {
                        inner
                            .upload_data(&client_inner, &files, folder_clone.as_deref(), Some(tx))
                            .await
                    })
                });
                Ok(forward_progress(&progress, rx, task)?)
            }
            None => {
                let rt = tokio::runtime::Runtime::new().unwrap();
                rt.block_on(
                    self.inner
                        .upload_data(&client.0, &files, folder.as_deref(), None),
                )?;
                Ok(())
            }
        }
    }

    /// Download a file from this validation session's data folder.
    ///
    /// Args:
    ///     client: The authenticated `Client` instance.
    ///     filename: Name of the file to download.
    ///     output_path: Local path to write the downloaded file.
    ///     progress: Optional callback for download progress. Supports two
    ///         signatures:
    ///         - ``callback(current, total)`` - basic progress (backwards
    ///           compatible)
    ///         - ``callback(current, total, status)`` - with status message
    ///
    /// Raises:
    ///     RuntimeError: If the download fails.
    #[pyo3(signature = (client, filename, output_path, progress=None))]
    pub fn download_data(
        &self,
        client: &Client,
        filename: &str,
        output_path: PathBuf,
        progress: Option<Py<PyAny>>,
    ) -> Result<(), Error> {
        match progress {
            Some(progress) => {
                let (tx, rx) = mpsc::channel(32);
                let inner = self.inner.clone();
                let client_inner = client.0.clone();
                let filename_owned = filename.to_owned();
                let task = std::thread::spawn(move || {
                    let rt = tokio::runtime::Runtime::new().unwrap();
                    rt.block_on(async {
                        inner
                            .download_data(&client_inner, &filename_owned, &output_path, Some(tx))
                            .await
                    })
                });
                Ok(forward_progress(&progress, rx, task)?)
            }
            None => {
                let rt = tokio::runtime::Runtime::new().unwrap();
                rt.block_on(
                    self.inner
                        .download_data(&client.0, filename, &output_path, None),
                )?;
                Ok(())
            }
        }
    }

    /// List files attached to this validation session's data folder.
    ///
    /// Args:
    ///     client: The authenticated `Client` instance.
    ///
    /// Returns:
    ///     list[str]: Flat list of relative file paths (e.g. ``"folder/file.txt"``),
    ///     sorted lexicographically.
    ///
    /// Raises:
    ///     RuntimeError: If the request fails.
    #[tokio_wrap::sync]
    pub fn data_list(&self, client: &Client) -> Result<Vec<String>, Error> {
        Ok(self.inner.data_list(&client.0).await?)
    }

    /// Download an artifact file from the associated training session.
    ///
    /// Returns the file content as bytes.
    ///
    /// Args:
    ///     filename: Name of the artifact file to download (e.g., ``"labels.txt"``)
    ///
    /// Returns:
    ///     bytes: The downloaded file content
    #[tokio_wrap::sync]
    pub fn download_artifact(&self, filename: &str) -> Result<Vec<u8>, Error> {
        let client_ref = self.client.as_ref().ok_or_else(|| {
            Error::TypeError(
                "ValidationSession has no client reference. Obtain the session via the client API."
                    .to_string(),
            )
        })?;
        let training_session_id = self.inner.training_session_id();
        let encoded_filename: String =
            form_urlencoded::byte_serialize(filename.as_bytes()).collect();
        Ok(client_ref
            .fetch(&format!(
                "download_model?training_session_id={}&file={}",
                training_session_id.value(),
                encoded_filename
            ))
            .await?)
    }

    /// Download a checkpoint file from the associated training session.
    ///
    /// Returns the file content as bytes.
    ///
    /// Args:
    ///     filename: Name of the checkpoint file to download (e.g., ``"best.pt"``)
    ///
    /// Returns:
    ///     bytes: The downloaded file content
    #[tokio_wrap::sync]
    pub fn download_checkpoint(&self, filename: &str) -> Result<Vec<u8>, Error> {
        let client_ref = self.client.as_ref().ok_or_else(|| {
            Error::TypeError(
                "ValidationSession has no client reference. Obtain the session via the client API."
                    .to_string(),
            )
        })?;
        let training_session_id = self.inner.training_session_id();
        let encoded_filename: String =
            form_urlencoded::byte_serialize(filename.as_bytes()).collect();
        Ok(client_ref
            .fetch(&format!(
                "download_checkpoint?folder=checkpoints&training_session_id={}&file={}",
                training_session_id.value(),
                encoded_filename
            ))
            .await?)
    }
}

#[pyclass(module = "edgefirst_client")]
pub struct Snapshot {
    inner: edgefirst_client::Snapshot,
    client: Option<Arc<edgefirst_client::Client>>,
}

impl Snapshot {
    /// Create a Snapshot with a client reference (for new ergonomic API)
    fn with_client(
        inner: edgefirst_client::Snapshot,
        client: Arc<edgefirst_client::Client>,
    ) -> Self {
        Self {
            inner,
            client: Some(client),
        }
    }

    /// Create a Snapshot without a client reference (legacy)
    #[allow(dead_code)]
    fn without_client(inner: edgefirst_client::Snapshot) -> Self {
        Self {
            inner,
            client: None,
        }
    }
}

#[pymethods]
impl Snapshot {
    #[getter]
    pub fn id(&self) -> SnapshotID {
        SnapshotID(self.inner.id())
    }

    #[getter]
    pub fn uid(&self, py: Python<'_>) -> PyResult<String> {
        warn_uid_deprecated(py, "Snapshot")?;
        Ok(self.inner.id().to_string())
    }

    #[getter]
    pub fn description(&self) -> &str {
        self.inner.description()
    }

    #[getter]
    pub fn status(&self) -> &str {
        self.inner.status()
    }

    #[getter]
    pub fn path(&self) -> &str {
        self.inner.path()
    }

    #[getter]
    pub fn created(&self) -> String {
        self.inner.created().to_string()
    }

    /// Download this snapshot to a local directory.
    ///
    /// New API (v2.6.0+): `snapshot.download(output_path)` - uses embedded
    /// client reference. Deprecated API: `snapshot.download(client,
    /// output_path)` - passing client explicitly.
    ///
    /// # Arguments
    ///
    /// * `output_or_client` - Output directory path (new API) or Client (deprecated)
    /// * `output` - Output path when using deprecated API
    /// * `progress` - Optional progress callback. Called with `(current, total)` bytes or
    ///   `(current, total, status)` (v2.8.0+). `status` is always `None` for this operation.
    ///   Progress is only supported with the new API (embedded client).
    ///
    /// If the Snapshot was created without a client reference (legacy code),
    /// use `client.download_snapshot(snapshot.id, output)` instead.
    #[pyo3(signature = (output_or_client, output=None, progress=None))]
    pub fn download(
        &self,
        py: Python<'_>,
        output_or_client: &Bound<'_, PyAny>,
        output: Option<String>,
        progress: Option<Py<PyAny>>,
    ) -> Result<(), Error> {
        let snapshot_id = SnapshotID(self.inner.id());

        // Try to extract as Client first (deprecated API)
        if let Ok(client) = output_or_client.extract::<PyRef<Client>>() {
            warn_method_deprecated(py, "Snapshot", "download")?;
            if progress.is_some() {
                return Err(Error::TypeError(
                    "progress callbacks are not supported with the deprecated API form; \
                     use snapshot.download(output, progress=...) instead"
                        .to_string(),
                ));
            }
            let output_path = output.ok_or_else(|| {
                Error::TypeError("download(client, output) requires output parameter".to_string())
            })?;
            let client_wrap = Client(client.0.clone());
            return Ok(client_wrap.download_snapshot_sync(
                snapshot_id,
                std::path::PathBuf::from(output_path),
                None,
            )?);
        }

        // Try to extract as string (new API)
        if let Ok(output_path) = output_or_client.extract::<String>() {
            let client_arc = self.client.as_ref().ok_or_else(|| {
                Error::TypeError(
                    "Snapshot has no client reference. Use client.download_snapshot(snapshot.id, output) instead."
                        .to_string(),
                )
            })?;
            let output_pb = std::path::PathBuf::from(output_path);
            let client_wrap = Client((**client_arc).clone());
            return match progress {
                Some(progress) => {
                    let (tx, mut rx) = mpsc::channel(1);
                    let task = std::thread::spawn(move || {
                        client_wrap.download_snapshot_sync(snapshot_id, output_pb, Some(tx))
                    });
                    while let Some(status) = rx.blocking_recv() {
                        Python::attach(|py| {
                            match progress
                                .call1(py, (status.current, status.total, status.status.clone()))
                            {
                                Ok(_) => {}
                                Err(e) if e.is_instance_of::<pyo3::exceptions::PyTypeError>(py) => {
                                    let _ = progress.call1(py, (status.current, status.total));
                                }
                                Err(e) => e.print(py),
                            }
                        });
                    }
                    Ok(task
                        .join()
                        .map_err(|_| {
                            edgefirst_client::Error::from(std::io::Error::other(
                                "Snapshot.download worker thread panicked",
                            ))
                        })
                        .flatten()?)
                }
                None => Ok(client_wrap.download_snapshot_sync(snapshot_id, output_pb, None)?),
            };
        }

        Err(Error::TypeError(
            "download() first argument must be a string (output path) or Client (deprecated)"
                .to_string(),
        ))
    }

    /// Delete this snapshot.
    ///
    /// Requires an embedded client reference (snapshots returned by the
    /// client methods automatically have one).
    ///
    /// If the Snapshot was created without a client reference, use
    /// `client.delete_snapshot(snapshot.id)` instead.
    #[tokio_wrap::sync]
    pub fn delete(&self) -> Result<(), Error> {
        let client_ref = self.client.as_ref().ok_or_else(|| {
            Error::TypeError(
                "Snapshot has no client reference. Use client.delete_snapshot(snapshot.id) instead."
                    .to_string(),
            )
        })?;
        Ok(client_ref.delete_snapshot(self.inner.id()).await?)
    }

    /// Restore this snapshot into a dataset of the project.
    ///
    /// Requires an embedded client reference (snapshots returned by the
    /// client methods automatically have one). Takes the same arguments as
    /// :meth:`Client.restore_snapshot` without ``snapshot_id``. Studio
    /// servers before 4.7.2 ignore ``topics``, ``preferred_topic``,
    /// ``model_session`` and ``model_artifact``.
    ///
    /// Args:
    ///     project_id: The project to restore into (ProjectID or string like
    ///         ``"p-xxx"``).
    ///     topics: Topic kinds to import: ``camera_jpeg``, ``camera_h264``,
    ///         ``radar_pcd``, ``radar_cube``, ``lidar_pcd``,
    ///         ``lidar_depth_map``, ``lidar_reflect_map``, ``pose``,
    ///         ``location``. None or empty imports every kind. A kind is not
    ///         an MCAP topic path.
    ///     autolabel: COCO class labels to auto-annotate. None or empty
    ///         imports the annotations stored in the snapshot.
    ///     autodepth: Whether to generate depth maps (Maivin/Raivin cameras
    ///         only).
    ///     dataset_name: Name for a new dataset. None or empty names it
    ///         after the snapshot file. A non-empty name cannot be combined
    ///         with ``dataset_id``.
    ///     dataset_description: Description for a new dataset. None or empty
    ///         uses the server's default. A non-empty description cannot be
    ///         combined with ``dataset_id``.
    ///     dataset_id: Existing dataset to import into (default: a new
    ///         dataset).
    ///     annotation_set_id: Annotation set of ``dataset_id`` to import into
    ///         (default: a new annotation set named "annotations"). Requires
    ///         ``dataset_id``.
    ///     preferred_topic: MCAP topic path that drives the output, one sample
    ///         per kept message, for example ``"/camera/h264"``. None or empty
    ///         picks the H.264 topic, then the JPEG topic, then the topic with
    ///         the most messages. The restore task fails with
    ///         ``PreferredTopicNotFound`` if the topic is not in the MCAP.
    ///     fps: Frames per second to import. None or 0 imports at the FPS
    ///         recorded in the MCAP; Studio servers before 4.7.2 import at 1
    ///         FPS unless an FPS above 0 is given.
    ///     model_session: Training session whose ONNX model auto-annotates
    ///         the import. Requires ``model_artifact``; cannot be combined
    ///         with ``autolabel``.
    ///     model_artifact: ONNX artifact of ``model_session``, for example
    ///         ``"model.fp32.onnx"``. Requires ``model_session``.
    ///
    /// Returns:
    ///     :class:`SnapshotRestoreResult` with the destination dataset,
    ///     annotation set and restore task.
    ///
    /// Raises:
    ///     ValueError: For a malformed ID, an empty COCO label or model
    ///         artifact, an empty entry or a topic path in ``topics``, a
    ///         negative ``fps``, an annotation set that is not in
    ///         ``dataset_id``, or a combination of options described above
    ///         as not allowed. No restore is requested.
    ///     TypeError: For an ID that is not a str, an int or an ID object.
    ///     TypeError: If the snapshot has no client reference. Use
    ///         ``client.restore_snapshot(project_id, snapshot.id, ...)``
    ///         instead.
    ///     RuntimeError: If the server rejects the restore, for example when
    ///         the snapshot does not exist.
    ///
    /// Example:
    ///     >>> result = snapshot.restore(
    ///     ...     "p-abc123",
    ///     ...     autolabel=["person", "car"],
    ///     ...     dataset_name="Restored Dataset",
    ///     ... )
    ///     >>> result = snapshot.restore(
    ///     ...     "p-abc123",
    ///     ...     dataset_id="ds-12",
    ///     ...     annotation_set_id="as-34",
    ///     ...     fps=2,
    ///     ... )
    #[pyo3(signature = (
        project_id,
        topics=None,
        autolabel=None,
        autodepth=false,
        dataset_name=None,
        dataset_description=None,
        *,
        dataset_id=None,
        annotation_set_id=None,
        preferred_topic=None,
        fps=None,
        model_session=None,
        model_artifact=None,
    ))]
    #[allow(clippy::too_many_arguments)]
    #[tokio_wrap::sync]
    pub fn restore<'py>(
        &self,
        project_id: Bound<'py, PyAny>,
        topics: Option<Vec<String>>,
        autolabel: Option<Vec<String>>,
        autodepth: bool,
        dataset_name: Option<String>,
        dataset_description: Option<String>,
        dataset_id: Option<Bound<'py, PyAny>>,
        annotation_set_id: Option<Bound<'py, PyAny>>,
        preferred_topic: Option<String>,
        fps: Option<i64>,
        model_session: Option<Bound<'py, PyAny>>,
        model_artifact: Option<String>,
    ) -> Result<SnapshotRestoreResult, Error> {
        let client_ref = self.client.as_ref().ok_or_else(|| {
            Error::TypeError(
                "Snapshot has no client reference. Use client.restore_snapshot(project_id, snapshot.id, ...) instead."
                    .to_string(),
            )
        })?;
        let project_id = id_arg("project_id", &project_id, |id: ProjectID| id.0)?;
        let options = restore_options(RestoreArgs {
            topics,
            autolabel,
            autodepth,
            dataset_name,
            dataset_description,
            dataset_id,
            annotation_set_id,
            preferred_topic,
            fps,
            model_session,
            model_artifact,
        })?;
        Ok(SnapshotRestoreResult(
            client_ref
                .restore_snapshot(project_id, self.inner.id(), &options)
                .await
                .map_err(invalid_as_value_error)?,
        ))
    }

    pub fn __repr__(&self) -> String {
        format!(
            "Snapshot(id={}, description='{}', status='{}', path='{}')",
            self.inner.id(),
            self.inner.description(),
            self.inner.status(),
            self.inner.path()
        )
    }
}

#[pyclass(module = "edgefirst_client")]
pub struct SnapshotRestoreResult(edgefirst_client::SnapshotRestoreResult);

#[pymethods]
impl SnapshotRestoreResult {
    #[getter]
    pub fn id(&self) -> SnapshotID {
        SnapshotID(self.0.id)
    }

    #[getter]
    pub fn description(&self) -> &str {
        &self.0.description
    }

    #[getter]
    pub fn dataset_name(&self) -> &str {
        &self.0.dataset_name
    }

    #[getter]
    pub fn dataset_id(&self) -> DatasetID {
        DatasetID(self.0.dataset_id)
    }

    #[getter]
    pub fn annotation_set_id(&self) -> AnnotationSetID {
        AnnotationSetID(self.0.annotation_set_id)
    }

    #[getter]
    pub fn task_id(&self) -> Option<TaskID> {
        self.0.task_id.map(TaskID)
    }

    #[getter]
    pub fn date(&self) -> Option<String> {
        self.0.date.as_ref().map(|d| d.to_string())
    }

    pub fn __repr__(&self) -> String {
        let task_id_str = match &self.0.task_id {
            Some(id) => id.to_string(),
            None => "None".to_string(),
        };
        format!(
            "SnapshotRestoreResult(dataset_id={}, dataset_name='{}', annotation_set_id={}, task_id={})",
            self.0.dataset_id, self.0.dataset_name, self.0.annotation_set_id, task_id_str
        )
    }
}

/// Result of creating a snapshot from a dataset.
///
/// Contains the snapshot ID and optional task ID for monitoring progress.
#[pyclass(module = "edgefirst_client")]
pub struct SnapshotFromDatasetResult(edgefirst_client::SnapshotFromDatasetResult);

#[pymethods]
impl SnapshotFromDatasetResult {
    /// The ID of the created snapshot.
    #[getter]
    pub fn id(&self) -> SnapshotID {
        SnapshotID(self.0.id)
    }

    /// The task ID for monitoring snapshot creation progress, if available.
    #[getter]
    pub fn task_id(&self) -> Option<TaskID> {
        self.0.task_id.map(TaskID)
    }

    pub fn __repr__(&self) -> String {
        let task_id_str = match &self.0.task_id {
            Some(id) => id.to_string(),
            None => "None".to_string(),
        };
        format!(
            "SnapshotFromDatasetResult(id={}, task_id={})",
            self.0.id, task_id_str
        )
    }
}

#[pyclass(module = "edgefirst_client")]
pub struct DatasetParams(edgefirst_client::DatasetParams);

#[pymethods]
impl DatasetParams {
    #[getter]
    pub fn dataset_id(&self) -> DatasetID {
        DatasetID(self.0.dataset_id())
    }

    #[getter]
    pub fn annotation_set_id(&self) -> AnnotationSetID {
        AnnotationSetID(self.0.annotation_set_id())
    }

    #[getter]
    pub fn train_group(&self) -> &str {
        self.0.train_group()
    }

    #[getter]
    pub fn val_group(&self) -> &str {
        self.0.val_group()
    }
}

#[pyclass(module = "edgefirst_client")]
pub struct Task(edgefirst_client::Task);

#[pymethods]
impl Task {
    #[getter]
    pub fn id(&self) -> TaskID {
        TaskID(self.0.id())
    }

    #[getter]
    pub fn uid(&self, py: Python<'_>) -> PyResult<String> {
        warn_uid_deprecated(py, "Task")?;
        Ok(self.0.id().to_string())
    }

    #[getter]
    pub fn name(&self) -> &str {
        self.0.name()
    }

    #[getter]
    pub fn workflow(&self) -> &str {
        self.0.workflow()
    }

    #[getter]
    pub fn status(&self) -> &str {
        self.0.status()
    }

    #[getter]
    pub fn manager(&self) -> Option<&str> {
        self.0.manager()
    }

    #[getter]
    pub fn instance(&self) -> &str {
        self.0.instance()
    }

    #[getter]
    pub fn created(&self, py: Python<'_>) -> PyResult<Py<PyDateTime>> {
        Ok(self.0.created().into_pyobject(py)?.into())
    }
}

#[pyclass(module = "edgefirst_client")]
pub struct TaskInfo(edgefirst_client::TaskInfo);

#[pymethods]
impl TaskInfo {
    #[getter]
    pub fn id(&self) -> TaskID {
        TaskID(self.0.id())
    }

    #[getter]
    pub fn uid(&self, py: Python<'_>) -> PyResult<String> {
        warn_uid_deprecated(py, "TaskInfo")?;
        Ok(self.0.id().to_string())
    }

    #[getter]
    pub fn project_id(&self) -> Option<ProjectID> {
        self.0.project_id().map(ProjectID)
    }

    #[getter]
    pub fn status(&self) -> &Option<String> {
        self.0.status()
    }

    #[getter]
    pub fn description(&self) -> &str {
        self.0.description()
    }

    /// Task-level message reported by the server, if any.
    #[getter]
    pub fn message(&self) -> Option<&str> {
        self.0.message()
    }

    /// Error messages the task reported; empty when none.
    #[getter]
    pub fn error_messages(&self) -> Vec<String> {
        self.0.error_messages().to_vec()
    }

    #[getter]
    pub fn stages(&self) -> HashMap<String, Stage> {
        self.0
            .stages()
            .iter()
            .map(|(k, v)| (k.to_string(), Stage(v.clone())))
            .collect()
    }

    #[getter]
    pub fn created(&self, py: Python<'_>) -> PyResult<Py<PyDateTime>> {
        Ok(self.0.created().into_pyobject(py)?.into())
    }

    #[getter]
    pub fn completed(&self, py: Python<'_>) -> PyResult<Py<PyDateTime>> {
        Ok(self.0.completed().into_pyobject(py)?.into())
    }

    #[tokio_wrap::sync]
    pub fn set_status(&mut self, client: &Client, status: &str) -> Result<(), Error> {
        Ok(self.0.set_status(&client.0, status).await?)
    }

    #[tokio_wrap::sync]
    pub fn update_stage(
        &mut self,
        client: &Client,
        stage: &str,
        status: &str,
        message: &str,
        percentage: u8,
    ) -> Result<(), Error> {
        self.0
            .update_stage(&client.0, stage, status, message, percentage)
            .await?;
        Ok(())
    }

    #[tokio_wrap::sync]
    pub fn set_stages(
        &mut self,
        client: &Client,
        stages: Vec<(String, String)>,
    ) -> Result<(), Error> {
        let stages: Vec<(&str, &str)> = stages
            .iter()
            .map(|(a, b)| (a.as_str(), b.as_str()))
            .collect();
        self.0.set_stages(&client.0, &stages).await?;
        Ok(())
    }

    /// List data artefacts (non-chart files) attached to this task.
    ///
    /// Args:
    ///     client: The authenticated `Client` instance.
    ///
    /// Returns:
    ///     TaskDataList: Data artefacts keyed by folder name.
    ///
    /// Raises:
    ///     RuntimeError: If the request fails.
    #[tokio_wrap::sync]
    pub fn data_list(&self, client: &Client) -> Result<TaskDataList, Error> {
        Ok(TaskDataList(self.0.data_list(&client.0).await?))
    }

    /// Upload a data file to this task.
    ///
    /// Args:
    ///     client: The authenticated `Client` instance.
    ///     path: Local file path to upload.
    ///     folder: Optional logical subdirectory under the task data root.
    ///     progress: Optional callback for upload progress. Supports two
    ///         signatures:
    ///         - ``callback(current, total)`` - basic progress (backwards
    ///           compatible)
    ///         - ``callback(current, total, status)`` - with status message
    ///
    /// Progress:
    ///     Emits byte-level progress as data is streamed to the server.
    ///     ``total`` equals the file size in bytes; ``current`` tracks bytes
    ///     sent.
    ///
    /// Raises:
    ///     RuntimeError: If the upload fails.
    #[pyo3(signature = (client, path, folder=None, progress=None))]
    pub fn upload_data(
        &self,
        client: &Client,
        path: PathBuf,
        folder: Option<String>,
        progress: Option<Py<PyAny>>,
    ) -> Result<(), Error> {
        match progress {
            Some(progress) => {
                let (tx, rx) = mpsc::channel(32);
                let inner = self.0.clone();
                let client_inner = client.0.clone();
                let folder_clone = folder.clone();
                let task = std::thread::spawn(move || {
                    let rt = tokio::runtime::Runtime::new().unwrap();
                    rt.block_on(async {
                        inner
                            .upload_data(&client_inner, &path, folder_clone.as_deref(), Some(tx))
                            .await
                    })
                });
                Ok(forward_progress(&progress, rx, task)?)
            }
            None => {
                let rt = tokio::runtime::Runtime::new().unwrap();
                rt.block_on(
                    self.0
                        .upload_data(&client.0, &path, folder.as_deref(), None),
                )?;
                Ok(())
            }
        }
    }

    /// Download a data file from this task to a local path.
    ///
    /// Args:
    ///     client: The authenticated `Client` instance.
    ///     file: Filename to download.
    ///     output_path: Local path to write the downloaded file.
    ///     folder: Optional logical subdirectory under the task data root.
    ///     progress: Optional callback for download progress. Supports two
    ///         signatures:
    ///         - ``callback(current, total)`` - basic progress (backwards
    ///           compatible)
    ///         - ``callback(current, total, status)`` - with status message
    ///
    /// Raises:
    ///     RuntimeError: If the download fails.
    #[pyo3(signature = (client, file, output_path, folder=None, progress=None))]
    pub fn download_data(
        &self,
        client: &Client,
        file: &str,
        output_path: PathBuf,
        folder: Option<String>,
        progress: Option<Py<PyAny>>,
    ) -> Result<(), Error> {
        match progress {
            Some(progress) => {
                let (tx, rx) = mpsc::channel(32);
                let inner = self.0.clone();
                let client_inner = client.0.clone();
                let file_owned = file.to_owned();
                let folder_clone = folder.clone();
                let task = std::thread::spawn(move || {
                    let rt = tokio::runtime::Runtime::new().unwrap();
                    rt.block_on(async {
                        inner
                            .download_data(
                                &client_inner,
                                &file_owned,
                                folder_clone.as_deref(),
                                &output_path,
                                Some(tx),
                            )
                            .await
                    })
                });
                Ok(forward_progress(&progress, rx, task)?)
            }
            None => {
                let rt = tokio::runtime::Runtime::new().unwrap();
                rt.block_on(self.0.download_data(
                    &client.0,
                    file,
                    folder.as_deref(),
                    &output_path,
                    None,
                ))?;
                Ok(())
            }
        }
    }

    /// Add (or overwrite) a chart under `(group, name)` for this task.
    ///
    /// Args:
    ///     client: The authenticated `Client` instance.
    ///     group: Chart group name (non-empty).
    ///     name: Chart name within the group (non-empty).
    ///     data: Chart body as a `Parameter` (arbitrary JSON).
    ///     params: Optional chart-rendering parameters as a `Parameter`.
    ///
    /// Raises:
    ///     RuntimeError: If the request fails or group/name are empty.
    #[tokio_wrap::sync]
    #[pyo3(signature = (client, group, name, data, params=None))]
    pub fn add_chart(
        &self,
        client: &Client,
        group: &str,
        name: &str,
        data: Parameter,
        params: Option<Parameter>,
    ) -> Result<(), Error> {
        Ok(self
            .0
            .add_chart(
                &client.0,
                group,
                name,
                data.into(),
                params.map(|p| p.into()),
            )
            .await?)
    }

    /// List charts attached to this task, optionally filtered to a single group.
    ///
    /// Args:
    ///     client: The authenticated `Client` instance.
    ///     group: Optional group name to filter charts.
    ///
    /// Returns:
    ///     TaskDataList: Charts keyed by group name.
    ///
    /// Raises:
    ///     RuntimeError: If the request fails.
    #[tokio_wrap::sync]
    #[pyo3(signature = (client, group=None))]
    pub fn list_charts(&self, client: &Client, group: Option<&str>) -> Result<TaskDataList, Error> {
        Ok(TaskDataList(self.0.list_charts(&client.0, group).await?))
    }

    /// Fetch the raw chart body for `(group, name)` on this task.
    ///
    /// Args:
    ///     client: The authenticated `Client` instance.
    ///     group: Chart group name (non-empty).
    ///     name: Chart name within the group (non-empty).
    ///
    /// Returns:
    ///     Parameter: The deserialized chart JSON.
    ///
    /// Raises:
    ///     RuntimeError: If the request fails or group/name are empty.
    #[tokio_wrap::sync]
    pub fn get_chart(&self, client: &Client, group: &str, name: &str) -> Result<Parameter, Error> {
        Ok(Parameter::from(
            self.0.get_chart(&client.0, group, name).await?,
        ))
    }
}

#[pyclass(module = "edgefirst_client")]
pub struct Stage(edgefirst_client::Stage);

#[pymethods]
impl Stage {
    #[getter]
    pub fn task_id(&self) -> Option<TaskID> {
        self.0.task_id().map(TaskID)
    }

    #[getter]
    pub fn stage(&self) -> &str {
        self.0.stage()
    }

    #[getter]
    pub fn status(&self) -> &Option<String> {
        self.0.status()
    }

    #[getter]
    pub fn description(&self) -> &Option<String> {
        self.0.description()
    }

    #[getter]
    pub fn message(&self) -> &Option<String> {
        self.0.message()
    }

    #[getter]
    pub fn percentage(&self) -> u8 {
        self.0.percentage()
    }
}

#[pyclass(module = "edgefirst_client")]
pub struct Artifact(edgefirst_client::Artifact);

#[pymethods]
impl Artifact {
    #[getter]
    pub fn name(&self) -> &str {
        self.0.name()
    }

    #[getter]
    pub fn model_type(&self) -> &str {
        self.0.model_type()
    }
}

// =============================================================================
// Trainer/validator schemas and training session launch
// =============================================================================

/// Result of `Client.start_training_session`. Carries the id of the
/// launch task (pollable via `Client.task_info`) and the id of the
/// freshly-created training session.
#[pyclass(module = "edgefirst_client")]
pub struct NewTrainingSession {
    inner: edgefirst_client::NewTrainingSession,
}

#[pymethods]
impl NewTrainingSession {
    #[getter]
    pub fn task_id(&self) -> TaskID {
        TaskID(self.inner.task_id)
    }

    #[getter]
    pub fn session_id(&self) -> Option<TrainingSessionID> {
        self.inner.session_id.map(TrainingSessionID)
    }

    pub fn __repr__(&self) -> String {
        format!(
            "NewTrainingSession(task_id={}, session_id={})",
            self.inner.task_id,
            self.inner
                .session_id
                .map(|id| id.to_string())
                .unwrap_or_else(|| "None".to_string()),
        )
    }
}

/// Catalog entry describing an available trainer type, as returned by
/// `Client.trainer_schemas`.
#[pyclass(module = "edgefirst_client", skip_from_py_object)]
#[derive(Clone)]
pub struct TrainerSchemaInfo(edgefirst_client::TrainerSchemaInfo);

#[pymethods]
impl TrainerSchemaInfo {
    #[getter]
    pub fn name(&self) -> &str {
        &self.0.name
    }

    #[getter]
    pub fn label(&self) -> &str {
        &self.0.label
    }

    #[getter]
    pub fn schema_type(&self) -> &str {
        &self.0.schema_type
    }

    pub fn __repr__(&self) -> String {
        format!(
            "TrainerSchemaInfo(name='{}', label='{}', schema_type='{}')",
            self.0.name, self.0.label, self.0.schema_type
        )
    }
}

/// One selectable option of a ``select`` schema field.
#[pyclass(module = "edgefirst_client", skip_from_py_object)]
#[derive(Clone)]
pub struct SchemaOption(edgefirst_client::SchemaOption);

#[pymethods]
impl SchemaOption {
    #[getter]
    pub fn name(&self) -> Option<Parameter> {
        self.0.name.clone().map(Parameter::from)
    }

    #[getter]
    pub fn label(&self) -> Option<&str> {
        self.0.label.as_deref()
    }

    #[getter]
    pub fn children(&self) -> Vec<SchemaField> {
        self.0.children.iter().cloned().map(SchemaField).collect()
    }
}

/// A Studio app: its identity, listing flags and parameter schema.
#[pyclass(module = "edgefirst_client", skip_from_py_object)]
#[derive(Clone)]
pub struct App(edgefirst_client::App);

#[pymethods]
impl App {
    /// Unique app name.
    #[getter]
    pub fn name(&self) -> &str {
        &self.0.name
    }

    /// Display title.
    #[getter]
    pub fn title(&self) -> &str {
        &self.0.title
    }

    /// App version string.
    #[getter]
    pub fn version(&self) -> &str {
        &self.0.version
    }

    /// App type, for example ``"trainer"``.
    #[getter]
    pub fn app_type(&self) -> &str {
        &self.0.app_type
    }

    /// Short description.
    #[getter]
    pub fn description(&self) -> &str {
        &self.0.description
    }

    /// Documentation URL.
    #[getter]
    pub fn docs(&self) -> &str {
        &self.0.docs
    }

    /// App author.
    #[getter]
    pub fn author(&self) -> &str {
        &self.0.author
    }

    /// Whether the app is hidden from listings.
    #[getter]
    pub fn is_hidden(&self) -> bool {
        self.0.is_hidden
    }

    /// Whether users may launch the app.
    #[getter]
    pub fn user_launchable(&self) -> bool {
        self.0.user_launchable
    }

    /// The app's parameter schema.
    #[getter]
    pub fn schema(&self) -> AppSchema {
        AppSchema(self.0.schema.clone())
    }

    pub fn __repr__(&self) -> String {
        format!(
            "App(name={}, version={}, type={})",
            self.0.name, self.0.version, self.0.app_type
        )
    }
}

/// The parameter schema of an :py:class:`App`.
#[pyclass(module = "edgefirst_client", skip_from_py_object)]
#[derive(Clone)]
pub struct AppSchema(edgefirst_client::AppSchema);

#[pymethods]
impl AppSchema {
    /// Every settable parameter in schema order, addressed by dotted path.
    pub fn parameters(&self) -> Vec<AppParameter> {
        self.0.parameters().into_iter().map(AppParameter).collect()
    }
}

/// Parses JSON text into the equivalent Python object.
fn json_to_python<'py>(py: Python<'py>, text: String) -> PyResult<Bound<'py, PyAny>> {
    py.import("json")?.call_method1("loads", (text,))
}

fn json_error(err: serde_json::Error) -> PyErr {
    pyo3::exceptions::PyValueError::new_err(err.to_string())
}

/// A settable parameter of an app, addressed by its dotted ``path``.
#[pyclass(module = "edgefirst_client", skip_from_py_object)]
#[derive(Clone)]
pub struct AppParameter(edgefirst_client::AppParameter);

#[pymethods]
impl AppParameter {
    /// Dotted path of the parameter.
    #[getter]
    pub fn path(&self) -> &str {
        &self.0.path
    }

    /// The input kind as a lowercase string (``"int"``, ``"select"``, ...).
    #[getter]
    pub fn kind(&self) -> String {
        format!("{:?}", self.0.kind).to_lowercase()
    }

    /// Display label.
    #[getter]
    pub fn label(&self) -> Option<&str> {
        self.0.label.as_deref()
    }

    /// Longer description.
    #[getter]
    pub fn description(&self) -> Option<&str> {
        self.0.description.as_deref()
    }

    /// Default value applied when the parameter is not set.
    #[getter]
    pub fn default(&self) -> Option<Parameter> {
        self.0.default.clone().map(Parameter::from)
    }

    /// Minimum value.
    #[getter]
    pub fn min(&self) -> Option<f64> {
        self.0.min
    }

    /// Maximum value.
    #[getter]
    pub fn max(&self) -> Option<f64> {
        self.0.max
    }

    /// Step size.
    #[getter]
    pub fn step(&self) -> Option<f64> {
        self.0.step
    }

    /// Option values of a select parameter.
    #[getter]
    pub fn options(&self) -> Vec<Parameter> {
        self.0
            .options
            .iter()
            .cloned()
            .map(Parameter::from)
            .collect()
    }

    /// Whether several options may be chosen.
    #[getter]
    pub fn multi_select(&self) -> bool {
        self.0.multi_select
    }

    /// Whether a value is required.
    #[getter]
    pub fn required(&self) -> bool {
        self.0.required
    }

    /// Condition under which the parameter applies, as a dict with a
    /// ``kind`` of ``"toggle"`` or ``"option"``, or ``None``.
    #[getter]
    pub fn condition<'py>(&self, py: Python<'py>) -> PyResult<Option<Bound<'py, PyAny>>> {
        self.0
            .condition
            .as_ref()
            .map(|condition| {
                json_to_python(py, serde_json::to_string(condition).map_err(json_error)?)
            })
            .transpose()
    }

    pub fn __repr__(&self) -> String {
        format!("AppParameter(path={}, kind={})", self.0.path, self.kind())
    }
}

/// A validated training launch returned by
/// :py:meth:`Client.preview_training_session`.
#[pyclass(module = "edgefirst_client", skip_from_py_object)]
#[derive(Clone)]
pub struct TrainingLaunchPlan(edgefirst_client::TrainingLaunchPlan);

#[pymethods]
impl TrainingLaunchPlan {
    /// The app that runs the session; ``None`` for a user-managed launch.
    #[getter]
    pub fn app(&self) -> Option<App> {
        self.0.app.clone().map(App)
    }

    /// RPC method that submits the launch.
    #[getter]
    pub fn method(&self) -> &str {
        &self.0.method
    }

    /// Exact RPC parameters the launch submits, as a dict.
    #[getter]
    pub fn request<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        json_to_python(
            py,
            serde_json::to_string(&self.0.request).map_err(json_error)?,
        )
    }

    /// Dataset version tag the session trains on; ``None`` is the
    /// dataset's current state.
    #[getter]
    pub fn dataset_tag(&self) -> Option<&str> {
        self.0.dataset_tag.as_deref()
    }

    /// Problems that do not prevent the launch.
    #[getter]
    pub fn warnings(&self) -> Vec<String> {
        self.0.warnings.clone()
    }

    pub fn __repr__(&self) -> String {
        format!(
            "TrainingLaunchPlan(method={}, dataset_tag={:?}, warnings={})",
            self.0.method,
            self.0.dataset_tag,
            self.0.warnings.len()
        )
    }
}

/// A single field descriptor from a trainer or validator parameter
/// schema. Describes one hyperparameter: its name, type, default and
/// constraints. Nested parameter groups are exposed via ``children``.
#[pyclass(module = "edgefirst_client", skip_from_py_object)]
#[derive(Clone)]
pub struct SchemaField(edgefirst_client::SchemaField);

#[pymethods]
impl SchemaField {
    #[getter]
    pub fn name(&self) -> Option<&str> {
        self.0.name.as_deref()
    }

    #[getter]
    pub fn label(&self) -> Option<&str> {
        self.0.label.as_deref()
    }

    #[getter]
    pub fn description(&self) -> Option<&str> {
        self.0.description.as_deref()
    }

    #[getter]
    pub fn required(&self) -> bool {
        self.0.required
    }

    #[getter]
    pub fn default(&self) -> Option<Parameter> {
        self.0.default.clone().map(Parameter::from)
    }

    /// The field type as a lowercase string (``"int"``, ``"group"``,
    /// ``"select"``, …); ``"unknown"`` for types this client version
    /// does not recognize, ``None`` when the server omits the type.
    #[getter]
    pub fn field_type(&self) -> Option<String> {
        self.0.field_type.map(|t| format!("{:?}", t).to_lowercase())
    }

    #[getter]
    pub fn min(&self) -> Option<f64> {
        self.0.min
    }

    #[getter]
    pub fn max(&self) -> Option<f64> {
        self.0.max
    }

    #[getter]
    pub fn step(&self) -> Option<f64> {
        self.0.step
    }

    #[getter]
    pub fn options(&self) -> Vec<SchemaOption> {
        self.0.options.iter().cloned().map(SchemaOption).collect()
    }

    #[getter]
    pub fn children(&self) -> Vec<SchemaField> {
        self.0.children.iter().cloned().map(SchemaField).collect()
    }

    #[getter]
    pub fn is_dropdown(&self) -> bool {
        self.0.is_dropdown
    }

    #[getter]
    pub fn multi_select(&self) -> bool {
        self.0.multi_select
    }

    #[getter]
    pub fn is_multi_line(&self) -> bool {
        self.0.is_multi_line
    }

    #[getter]
    pub fn hidden(&self) -> bool {
        self.0.hidden
    }

    #[getter]
    pub fn numeric_only(&self) -> bool {
        self.0.numeric_only
    }

    #[getter]
    pub fn enable_tags_selection(&self) -> bool {
        self.0.enable_tags_selection
    }

    #[getter]
    pub fn enable_annotation_set_selection(&self) -> bool {
        self.0.enable_annotation_set_selection
    }

    #[getter]
    pub fn values(&self) -> Option<Vec<Parameter>> {
        self.0
            .values
            .clone()
            .map(|v| v.into_iter().map(Parameter::from).collect())
    }

    pub fn __repr__(&self) -> String {
        format!(
            "SchemaField(name={}, type={})",
            self.0.name.as_deref().unwrap_or("None"),
            self.field_type().unwrap_or_else(|| "None".to_string()),
        )
    }
}

/// A validator parameter schema, as returned by
/// `Client.validator_schemas`.
#[pyclass(module = "edgefirst_client", skip_from_py_object)]
#[derive(Clone)]
pub struct ValidatorSchema(edgefirst_client::ValidatorSchema);

#[pymethods]
impl ValidatorSchema {
    #[getter]
    pub fn schema_type(&self) -> &str {
        &self.0.schema_type
    }

    #[getter]
    pub fn name(&self) -> &str {
        &self.0.name
    }

    #[getter]
    pub fn schema(&self) -> Vec<SchemaField> {
        self.0.schema.iter().cloned().map(SchemaField).collect()
    }

    pub fn __repr__(&self) -> String {
        format!(
            "ValidatorSchema(schema_type='{}', name='{}')",
            self.0.schema_type, self.0.name
        )
    }
}

// =============================================================================
// TaskDataList and Job
// =============================================================================

/// List of data and chart artefacts attached to a task.
///
/// Returned by `TaskInfo.data_list` and `TaskInfo.list_charts`. Validation
/// sessions use a flat `list[str]` of relative paths (returned by
/// `ValidationSession.data_list`), not this type.
#[pyclass(module = "edgefirst_client", from_py_object)]
#[derive(Clone)]
pub struct TaskDataList(pub(crate) edgefirst_client::TaskDataList);

#[pymethods]
impl TaskDataList {
    /// The server hostname for the underlying storage.
    #[getter]
    pub fn server(&self) -> &str {
        &self.0.server
    }

    /// Owning organization identifier (e.g. `'org-abc123'`).
    #[getter]
    pub fn organization_uid(&self) -> &str {
        &self.0.organization_uid
    }

    /// Trace files surfaced from the `trace` folder.
    #[getter]
    pub fn traces(&self) -> Vec<String> {
        self.0.traces.clone()
    }

    /// Folder -> filename map of artefacts.
    #[getter]
    pub fn data(&self) -> std::collections::HashMap<String, Vec<String>> {
        self.0.data.clone()
    }

    fn __repr__(&self) -> String {
        format!(
            "TaskDataList(server='{}', data={} folders, traces={} files)",
            self.0.server,
            self.0.data.len(),
            self.0.traces.len()
        )
    }
}

/// A job (app run) entry returned by `Client.jobs`.
///
/// The `task_id` field links back to the underlying task that can be polled
/// via `Client.task_info`.
#[pyclass(module = "edgefirst_client", from_py_object)]
#[derive(Clone)]
pub struct Job(pub(crate) edgefirst_client::Job);

#[pymethods]
impl Job {
    /// App code (e.g. `"edgefirst-validator:2.9.5"`).
    #[getter]
    pub fn code(&self) -> &str {
        &self.0.code
    }

    /// Display title from the app definition.
    #[getter]
    pub fn title(&self) -> &str {
        &self.0.title
    }

    /// User-supplied job label provided at `job_run` time.
    #[getter]
    pub fn job_name(&self) -> &str {
        &self.0.job_name
    }

    /// Cloud-batch job identifier (e.g. AWS Batch job ID). Opaque string.
    #[getter]
    pub fn job_id(&self) -> &str {
        &self.0.job_id
    }

    /// Cloud-batch state (e.g. `"RUNNING"`, `"SUCCEEDED"`, `"FAILED"`).
    #[getter]
    pub fn state(&self) -> &str {
        &self.0.state
    }

    /// Returns the `TaskID` corresponding to this job, for use with
    /// `Client.task_info`.
    pub fn task_id(&self) -> TaskID {
        TaskID(self.0.task_id())
    }

    fn __repr__(&self) -> String {
        format!(
            "Job(code='{}', state='{}', task_id={})",
            self.0.code, self.0.state, self.0.task_id
        )
    }
}

// =============================================================================
// Token Storage Classes
// =============================================================================

/// File-based token storage for desktop platforms.
///
/// Stores the authentication token in a file on the local filesystem.
/// By default, uses the platform-specific config directory.
#[pyclass(module = "edgefirst_client", from_py_object)]
#[derive(Clone)]
pub struct FileTokenStorage(Arc<edgefirst_client::FileTokenStorage>);

#[pymethods]
impl FileTokenStorage {
    /// Create a new FileTokenStorage using the default platform config
    /// directory.
    #[new]
    #[pyo3(signature = ())]
    pub fn new() -> Result<Self, Error> {
        let storage = edgefirst_client::FileTokenStorage::new()
            .map_err(|e| Error::Error(edgefirst_client::Error::StorageError(e.to_string())))?;
        Ok(FileTokenStorage(Arc::new(storage)))
    }

    /// Create a new FileTokenStorage with a custom file path.
    #[staticmethod]
    pub fn with_path(path: PathBuf) -> Self {
        FileTokenStorage(Arc::new(edgefirst_client::FileTokenStorage::with_path(
            path,
        )))
    }

    /// Returns the path where the token is stored.
    #[getter]
    pub fn path(&self) -> PathBuf {
        self.0.path().clone()
    }

    /// Store a token.
    pub fn store(&self, token: &str) -> Result<(), Error> {
        use edgefirst_client::TokenStorage;
        self.0
            .store(token)
            .map_err(|e| Error::Error(edgefirst_client::Error::StorageError(e.to_string())))?;
        Ok(())
    }

    /// Load the stored token.
    pub fn load(&self) -> Result<Option<String>, Error> {
        use edgefirst_client::TokenStorage;
        self.0
            .load()
            .map_err(|e| Error::Error(edgefirst_client::Error::StorageError(e.to_string())))
    }

    /// Clear the stored token.
    pub fn clear(&self) -> Result<(), Error> {
        use edgefirst_client::TokenStorage;
        self.0
            .clear()
            .map_err(|e| Error::Error(edgefirst_client::Error::StorageError(e.to_string())))?;
        Ok(())
    }

    fn __repr__(&self) -> String {
        format!("FileTokenStorage(path={:?})", self.0.path())
    }
}

/// In-memory token storage (no persistence).
///
/// Stores the authentication token in memory only. The token is lost when
/// the application exits.
#[pyclass(module = "edgefirst_client", from_py_object)]
#[derive(Clone)]
pub struct MemoryTokenStorage(Arc<edgefirst_client::MemoryTokenStorage>);

impl Default for MemoryTokenStorage {
    fn default() -> Self {
        MemoryTokenStorage(Arc::new(edgefirst_client::MemoryTokenStorage::new()))
    }
}

#[pymethods]
impl MemoryTokenStorage {
    /// Create a new MemoryTokenStorage.
    #[new]
    pub fn new() -> Self {
        MemoryTokenStorage(Arc::new(edgefirst_client::MemoryTokenStorage::new()))
    }

    /// Store a token.
    pub fn store(&self, token: &str) -> Result<(), Error> {
        use edgefirst_client::TokenStorage;
        self.0
            .store(token)
            .map_err(|e| Error::Error(edgefirst_client::Error::StorageError(e.to_string())))?;
        Ok(())
    }

    /// Load the stored token.
    pub fn load(&self) -> Result<Option<String>, Error> {
        use edgefirst_client::TokenStorage;
        self.0
            .load()
            .map_err(|e| Error::Error(edgefirst_client::Error::StorageError(e.to_string())))
    }

    /// Clear the stored token.
    pub fn clear(&self) -> Result<(), Error> {
        use edgefirst_client::TokenStorage;
        self.0
            .clear()
            .map_err(|e| Error::Error(edgefirst_client::Error::StorageError(e.to_string())))?;
        Ok(())
    }

    fn __repr__(&self) -> String {
        "MemoryTokenStorage()".to_string()
    }
}

/// Bridge for Python custom token storage implementations.
///
/// Allows Python objects implementing store/load/clear methods to be used
/// as token storage backends.
struct PyTokenStorageBridge {
    py_storage: Py<PyAny>,
}

impl std::fmt::Debug for PyTokenStorageBridge {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PyTokenStorageBridge").finish()
    }
}

impl PyTokenStorageBridge {
    fn new(py_storage: Py<PyAny>) -> Self {
        Self { py_storage }
    }
}

impl edgefirst_client::TokenStorage for PyTokenStorageBridge {
    fn store(&self, token: &str) -> Result<(), edgefirst_client::StorageError> {
        Python::attach(|py| {
            self.py_storage
                .call_method1(py, "store", (token,))
                .map_err(|e| {
                    edgefirst_client::StorageError::WriteError(format!("Python error: {}", e))
                })?;
            Ok(())
        })
    }

    fn load(&self) -> Result<Option<String>, edgefirst_client::StorageError> {
        Python::attach(|py| {
            let result = self.py_storage.call_method0(py, "load").map_err(|e| {
                edgefirst_client::StorageError::ReadError(format!("Python error: {}", e))
            })?;

            if result.is_none(py) {
                return Ok(None);
            }

            let token: String = result.extract(py).map_err(|e| {
                edgefirst_client::StorageError::ReadError(format!("Failed to extract token: {}", e))
            })?;

            if token.is_empty() {
                Ok(None)
            } else {
                Ok(Some(token))
            }
        })
    }

    fn clear(&self) -> Result<(), edgefirst_client::StorageError> {
        Python::attach(|py| {
            self.py_storage.call_method0(py, "clear").map_err(|e| {
                edgefirst_client::StorageError::ClearError(format!("Python error: {}", e))
            })?;
            Ok(())
        })
    }
}

// Make PyTokenStorageBridge Send + Sync (required for TokenStorage trait)
// This is safe because Python's GIL ensures thread-safe access to Python
// objects
unsafe impl Send for PyTokenStorageBridge {}
unsafe impl Sync for PyTokenStorageBridge {}

// =============================================================================
// Client
// =============================================================================

#[pyclass(module = "edgefirst_client")]
pub struct Client(edgefirst_client::Client);

/// Emit a deprecation warning for constructor parameters.
fn warn_constructor_deprecated(py: Python<'_>, param_name: &str, new_method: &str) -> PyResult<()> {
    let warnings = py.import("warnings")?;
    let message = format!(
        "Client({}) is deprecated and will be removed in v3.0.0. \
         Use Client().{}() instead.",
        param_name, new_method
    );
    warnings.call_method1(
        "warn",
        (
            message,
            py.get_type::<pyo3::exceptions::PyDeprecationWarning>(),
        ),
    )?;
    Ok(())
}

#[pymethods]
impl Client {
    /// Create a new EdgeFirst Client.
    ///
    /// By default, creates a client with file-based token storage that
    /// automatically loads any existing token.
    ///
    /// # Deprecated Parameters
    ///
    /// The following constructor parameters are deprecated:
    /// - `token` - Use `.with_token()` instead
    /// - `username`/`password` - Use `.with_login()` instead
    /// - `server` - Use `.with_server()` instead
    /// - `use_token_file` - Use `.with_storage()` or `.with_memory_storage()`
    ///   instead
    ///
    /// # Examples
    ///
    /// ```python
    /// # New recommended API
    /// client = Client().with_server("test").with_login("user", "pass")
    ///
    /// # With custom storage
    /// client = Client().with_storage(FileTokenStorage.with_path("/custom/path"))
    ///
    /// # Without token persistence
    /// client = Client().with_memory_storage().with_login("user", "pass")
    /// ```
    #[tokio_wrap::sync]
    #[new]
    #[pyo3(signature = (token=None, username=None, password=None, server=None, use_token_file=true))]
    pub fn new(
        py: Python<'_>,
        token: Option<String>,
        username: Option<String>,
        password: Option<String>,
        server: Option<String>,
        use_token_file: bool,
    ) -> Result<Self, Error> {
        // Emit deprecation warnings for deprecated parameters
        if token.is_some() {
            let _ = warn_constructor_deprecated(py, "token=...", "with_token");
        }
        if username.is_some() || password.is_some() {
            let _ = warn_constructor_deprecated(py, "username=..., password=...", "with_login");
        }
        if server.is_some() {
            let _ = warn_constructor_deprecated(py, "server=...", "with_server");
        }
        if !use_token_file {
            let _ = warn_constructor_deprecated(py, "use_token_file=False", "with_memory_storage");
        }

        let client = edgefirst_client::Client::new()?;

        // For backwards compatibility with use_token_file=False, use memory storage
        let client = if !use_token_file {
            client.with_memory_storage()
        } else {
            client
        };

        let client = match token {
            Some(token) => client.with_token(&token)?,
            None => client,
        };

        let client = match server {
            Some(server) => client.with_server(&server)?,
            None => client,
        };

        let client = match (username, password) {
            (Some(username), Some(password)) => client.with_login(&username, &password).await?,
            _ => client,
        };

        Ok(Client(client))
    }

    /// Configure custom token storage.
    ///
    /// A token held in the storage is loaded, and the client points at the
    /// server that token was issued for.
    ///
    /// Args:
    ///     storage: A storage object (FileTokenStorage, MemoryTokenStorage,
    ///              or any object with store/load/clear methods)
    ///
    /// Returns:
    ///     Client: A new client with the specified storage
    ///
    /// Example:
    ///     >>> storage = FileTokenStorage.with_path("/custom/path")
    ///     >>> client = Client().with_storage(storage)
    pub fn with_storage(&self, _py: Python<'_>, storage: Bound<'_, PyAny>) -> Result<Self, Error> {
        // Check if it's a FileTokenStorage
        if let Ok(file_storage) = storage.extract::<FileTokenStorage>() {
            let new_client = self.0.clone().with_storage(file_storage.0.clone());
            return Ok(Client(new_client));
        }

        // Check if it's a MemoryTokenStorage
        if let Ok(memory_storage) = storage.extract::<MemoryTokenStorage>() {
            let new_client = self.0.clone().with_storage(memory_storage.0.clone());
            return Ok(Client(new_client));
        }

        // Assume it's a Python object with store/load/clear methods
        // Validate that the object has required methods before proceeding
        for method in ["store", "load", "clear"] {
            if !storage.hasattr(method)? {
                return Err(Error::Error(edgefirst_client::Error::InvalidToken)); // or a more appropriate error
            }
        }
        let bridge = PyTokenStorageBridge::new(storage.unbind());
        let new_client = self.0.clone().with_storage(Arc::new(bridge));
        Ok(Client(new_client))
    }

    /// Configure in-memory token storage (no persistence).
    ///
    /// Tokens are stored in memory only and lost when the application exits.
    ///
    /// Returns:
    ///     Client: A new client with memory storage
    ///
    /// Example:
    ///     >>> client = Client().with_memory_storage()
    ///     >>> client = client.with_login("user", "pass")
    pub fn with_memory_storage(&self) -> Self {
        Client(self.0.clone().with_memory_storage())
    }

    /// Disable token storage entirely.
    ///
    /// Tokens are not persisted. Use this when you want to manage tokens
    /// entirely manually.
    ///
    /// Returns:
    ///     Client: A new client without storage
    pub fn with_no_storage(&self) -> Self {
        Client(self.0.clone().with_no_storage())
    }

    /// Configure the server instance.
    ///
    /// The server parameter is an instance name that maps to a URL:
    ///
    /// - ``""`` or ``"saas"`` → ``https://edgefirst.studio`` (default)
    /// - ``"test"`` → ``https://test.edgefirst.studio``
    /// - ``"stage"`` → ``https://stage.edgefirst.studio``
    /// - ``"dev"`` → ``https://dev.edgefirst.studio``
    /// - ``"{name}"`` → ``https://{name}.edgefirst.studio``
    ///
    /// Server Selection Priority:
    ///     1. **Token's server** (highest) - JWT tokens encode their server.
    ///     2. **with_server()** - Used when logging in or no token exists.
    ///     3. **Default "saas"** - If no token and no server specified.
    ///
    /// Token handling:
    ///     If the client already points at this server, it keeps its token.
    ///     If the server differs, the returned client has no token; a token
    ///     held in token storage stays there until the next login,
    ///     ``with_token()`` or ``logout()``. Use ``parse_token_server()`` to
    ///     check a token's server before calling this method.
    ///
    /// Args:
    ///     server: Server instance name
    ///
    /// Returns:
    ///     Client: A new client connected to the specified server
    ///
    /// Example:
    ///     >>> client = Client().with_server("test")
    pub fn with_server(&self, server: &str) -> Result<Self, Error> {
        Ok(Client(self.0.with_server(server)?))
    }

    /// Returns a new client pointed at an explicit URL.
    ///
    /// Used for self-hosted Studio deployments. The token is preserved so
    /// callers can chain ``Client().with_url(...).with_token(...)``.
    ///
    /// Args:
    ///     url: Full base URL (e.g. "https://studio.example.com").
    ///
    /// Returns:
    ///     Client: A new client connected to the specified URL.
    ///
    /// Raises:
    ///     Error: If the URL is malformed, or is a plain http:// URL
    ///         pointing at a non-loopback host (would leak the bearer
    ///         token in the clear).
    ///
    /// Example:
    ///     >>> client = Client().with_url("https://studio.example.com")
    pub fn with_url(&self, url: &str) -> Result<Self, Error> {
        Ok(Client(self.0.with_url(url)?))
    }

    /// Authenticate with a token.
    ///
    /// Args:
    ///     token: JWT authentication token
    ///
    /// Returns:
    ///     Client: A new authenticated client
    ///
    /// Example:
    ///     >>> client = Client().with_token("eyJ...")
    pub fn with_token(&self, token: &str) -> Result<Self, Error> {
        Ok(Client(self.0.with_token(token)?))
    }

    /// Authenticate with username and password.
    ///
    /// Args:
    ///     username: User email or username
    ///     password: User password
    ///
    /// Returns:
    ///     Client: A new authenticated client
    ///
    /// Example:
    ///     >>> client = Client().with_server("test")
    ///     >>> client = client.with_login("user@example.com", "password")
    #[tokio_wrap::sync]
    pub fn with_login(&self, username: &str, password: &str) -> Result<Self, Error> {
        Ok(Client(self.0.with_login(username, password).await?))
    }

    #[tokio_wrap::sync]
    pub fn version(&self) -> Result<String, Error> {
        Ok(self.0.version().await?)
    }

    #[tokio_wrap::sync]
    pub fn logout(&self) -> Result<(), Error> {
        Ok(self.0.logout().await?)
    }

    #[tokio_wrap::sync]
    pub fn token(&self) -> String {
        self.0.token().await
    }

    #[tokio_wrap::sync]
    pub fn verify_token(&self) -> Result<(), Error> {
        Ok(self.0.verify_token().await?)
    }

    #[tokio_wrap::sync]
    pub fn renew_token(&self) -> Result<(), Error> {
        Ok(self.0.renew_token().await?)
    }

    /// Persist the current authentication token to the configured storage.
    ///
    /// The token is written using the client's configured storage backend.
    /// When no custom storage has been configured, the token is saved to an
    /// OS-appropriate default location determined at runtime. Callers should
    /// not hard-code the path; use the `FileTokenStorage` class to retrieve it.
    #[tokio_wrap::sync]
    pub fn save_token(&self) -> Result<(), Error> {
        Ok(self.0.save_token().await?)
    }

    #[tokio_wrap::sync]
    #[getter]
    pub fn token_expiration(&self, py: Python<'_>) -> Result<Py<PyDateTime>, Error> {
        let dt = self.0.token_expiration().await?;
        Ok(dt.into_pyobject(py)?.into())
    }

    #[tokio_wrap::sync]
    #[getter]
    pub fn username(&self) -> Result<String, Error> {
        Ok(self.0.username().await?)
    }

    #[getter]
    pub fn url(&self) -> &str {
        self.0.url()
    }

    /// Returns the server name for the current client (e.g., "saas", "test").
    #[getter]
    pub fn server(&self) -> &str {
        self.0.server()
    }

    #[tokio_wrap::sync]
    pub fn organization(&self) -> Result<Organization, Error> {
        Ok(Organization(self.0.organization().await?))
    }

    /// Returns the billing usage summary (credits, funds, total spendable)
    /// for the authenticated user's organization.
    ///
    /// Returns:
    ///     UsageSummary: Credits, funds, and total spendable balance.
    #[tokio_wrap::sync]
    pub fn usage_summary(&self) -> Result<UsageSummary, Error> {
        Ok(UsageSummary(self.0.usage_summary().await?))
    }

    /// Downloads raw bytes from an absolute URL.
    ///
    /// Args:
    ///     url: Absolute URL (must start with "http://" or "https://").
    ///
    /// Returns:
    ///     bytes: The downloaded content.
    ///
    /// Raises:
    ///     Error: If the URL is not absolute, or the request fails.
    #[tokio_wrap::sync]
    pub fn download(&self, url: &str) -> Result<Vec<u8>, Error> {
        Ok(self.0.download(url).await?)
    }

    #[pyo3(signature = (name = None))]
    #[tokio_wrap::sync]
    pub fn projects(&self, name: Option<&str>) -> Result<Vec<Project>, Error> {
        let client_arc = Arc::new(self.0.clone());
        Ok(self
            .0
            .projects(name)
            .await?
            .into_iter()
            .map(|p| Project::with_client(p, Arc::clone(&client_arc)))
            .collect())
    }

    #[tokio_wrap::sync]
    pub fn project<'py>(&self, project_id: Bound<'py, PyAny>) -> Result<Project, Error> {
        let project_id: ProjectID = project_id.try_into()?;
        let inner = self.0.project(project_id.0).await?;
        Ok(Project::with_client(inner, Arc::new(self.0.clone())))
    }

    #[tokio_wrap::sync]
    pub fn dataset<'py>(&self, dataset_id: Bound<'py, PyAny>) -> Result<Dataset, Error> {
        let dataset_id: DatasetID = dataset_id.try_into()?;
        let inner = self.0.dataset(dataset_id.0).await?;
        Ok(Dataset::with_client(inner, Arc::new(self.0.clone())))
    }

    #[pyo3(signature = (project_id, name = None))]
    #[tokio_wrap::sync]
    pub fn datasets<'py>(
        &self,
        project_id: Bound<'py, PyAny>,
        name: Option<&str>,
    ) -> Result<Vec<Dataset>, Error> {
        let project_id: ProjectID = project_id.try_into()?;
        let client_arc = Arc::new(self.0.clone());
        Ok(self
            .0
            .datasets(project_id.0, name)
            .await?
            .into_iter()
            .map(|d| Dataset::with_client(d, Arc::clone(&client_arc)))
            .collect())
    }

    #[pyo3(signature = (dataset_id, version = None))]
    #[tokio_wrap::sync]
    pub fn labels<'py>(
        &self,
        dataset_id: Bound<'py, PyAny>,
        version: Option<&str>,
    ) -> Result<Vec<Label>, Error> {
        let dataset_id: DatasetID = dataset_id.try_into()?;
        let labels = self
            .0
            .labels(dataset_id.0, version)
            .await?
            .into_iter()
            .map(Label)
            .collect::<Vec<_>>();
        Ok(labels)
    }

    /// Add a label to the dataset, optionally preserving its source index.
    ///
    /// When ``index`` is ``None``, the server assigns the next available
    /// ``label_index``. When set, the index is pinned to the provided value via
    /// a two-pass ``label.update`` — use this to preserve COCO ``category_id``
    /// or other non-contiguous source indices across round-trips.
    ///
    /// Args:
    ///     dataset_id: The dataset identifier (string, int, or DatasetID).
    ///     name: Label name, unique within the dataset.
    ///     index: Optional source-faithful ``label_index`` to assign.
    ///
    /// Raises:
    ///     Error: If the requested index is already held by a different label.
    ///
    /// Example:
    ///     >>> client.add_label(dataset_id, "person")          # server-assigned index
    ///     >>> client.add_label(dataset_id, "person", index=1) # pin to index 1
    #[pyo3(signature = (dataset_id, name, index=None))]
    #[tokio_wrap::sync]
    pub fn add_label<'py>(
        &self,
        dataset_id: Bound<'py, PyAny>,
        name: &str,
        index: Option<u64>,
    ) -> Result<(), Error> {
        let dataset_id: DatasetID = dataset_id.try_into()?;
        match index {
            None => Ok(self.0.add_label(dataset_id.0, name).await?),
            Some(i) => Ok(self.0.add_label_with_index(dataset_id.0, name, i).await?),
        }
    }

    /// Add multiple labels, optionally assigning source-faithful indices.
    ///
    /// When ``indices`` is ``None``, creates all labels with server-assigned
    /// indices in one request. When provided, pins each label to the
    /// corresponding index value (``None`` entries use server defaults).
    /// Existing labels are skipped without error. Uses a two-pass update to
    /// avoid collisions when labels within the batch swap positions.
    ///
    /// Args:
    ///     dataset_id: The dataset identifier (string, int, or DatasetID).
    ///     names: List of label names to create.
    ///     indices: Optional list of ``label_index`` values parallel to
    ///         ``names``. Must have the same length as ``names`` when provided.
    ///         Use ``None`` entries to let the server assign specific labels.
    ///
    /// Raises:
    ///     Error: If ``indices`` length differs from ``names``, or if any
    ///         requested index conflicts with an existing unrelated label.
    #[pyo3(signature = (dataset_id, names, indices=None))]
    #[tokio_wrap::sync]
    pub fn add_labels<'py>(
        &self,
        dataset_id: Bound<'py, PyAny>,
        names: Vec<String>,
        indices: Option<Vec<Option<u64>>>,
    ) -> Result<(), Error> {
        let dataset_id: DatasetID = dataset_id.try_into()?;
        match indices {
            None => Ok(self.0.add_labels(dataset_id.0, &names).await?),
            Some(indices) => Ok(self
                .0
                .add_labels_with_indices(dataset_id.0, &names, &indices)
                .await?),
        }
    }

    #[tokio_wrap::sync]
    pub fn remove_label(&self, label_id: u64) -> Result<(), Error> {
        Ok(self.0.remove_label(label_id).await?)
    }

    #[tokio_wrap::sync]
    pub fn update_label(&self, label: &Label) -> Result<(), Error> {
        Ok(self.0.update_label(&label.0).await?)
    }

    /// List all groups for a dataset.
    ///
    /// Groups organize samples into logical subsets such as "train", "val", and
    /// "test". This method retrieves all groups that have been created for
    /// the specified dataset.
    ///
    /// Args:
    ///     dataset_id: The dataset identifier (string, int, or DatasetID
    /// object).
    ///
    /// Returns:
    ///     List[Group]: All groups associated with this dataset.
    ///
    /// Example:
    ///     >>> groups = client.groups(dataset_id)
    ///     >>> for group in groups:
    ///     ...     print(f"{group.name} (id={group.id})")
    ///     train (id=1)
    ///     val (id=2)
    ///     test (id=3)
    #[tokio_wrap::sync]
    pub fn groups<'py>(&self, dataset_id: Bound<'py, PyAny>) -> Result<Vec<Group>, Error> {
        let dataset_id: DatasetID = dataset_id.try_into()?;
        let groups = self
            .0
            .groups(dataset_id.0)
            .await?
            .into_iter()
            .map(Group)
            .collect::<Vec<_>>();
        Ok(groups)
    }

    /// Count the images and sequences in each group of a dataset.
    ///
    /// Args:
    ///     dataset_id: The dataset identifier (string, int, or DatasetID).
    ///
    /// Returns:
    ///     GroupSummary: Totals, per-group counts and the number of
    ///     sequences spread over more than one group.
    #[tokio_wrap::sync]
    pub fn group_summary<'py>(&self, dataset_id: Bound<'py, PyAny>) -> Result<GroupSummary, Error> {
        let dataset_id: DatasetID = dataset_id.try_into()?;
        Ok(GroupSummary(self.0.group_summary(dataset_id.0).await?))
    }

    /// Create groups in a dataset. Existing names are returned unchanged.
    ///
    /// Args:
    ///     dataset_id: The dataset identifier (string, int, or DatasetID).
    ///     names: The group names to create.
    ///
    /// Returns:
    ///     List[Group]: The requested groups.
    #[tokio_wrap::sync]
    pub fn create_groups<'py>(
        &self,
        dataset_id: Bound<'py, PyAny>,
        names: Vec<String>,
    ) -> Result<Vec<Group>, Error> {
        let dataset_id: DatasetID = dataset_id.try_into()?;
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        Ok(self
            .0
            .create_groups(dataset_id.0, &names)
            .await?
            .into_iter()
            .map(Group)
            .collect())
    }

    /// Rename a group.
    ///
    /// Args:
    ///     group_id: The numeric group ID.
    ///     name: The new group name.
    ///
    /// Returns:
    ///     Group: The renamed group.
    #[tokio_wrap::sync]
    pub fn rename_group(&self, group_id: u64, name: &str) -> Result<Group, Error> {
        Ok(Group(self.0.rename_group(group_id, name).await?))
    }

    /// Delete a group. Its samples become ungrouped.
    ///
    /// Args:
    ///     group_id: The numeric group ID.
    ///
    /// Returns:
    ///     int: The number of samples that became ungrouped.
    #[tokio_wrap::sync]
    pub fn delete_group(&self, group_id: u64) -> Result<u64, Error> {
        Ok(self.0.delete_group(group_id).await?)
    }

    /// Randomly split a dataset's samples into groups by percentage.
    ///
    /// Random splits keep each sequence in one group by default; individual
    /// samples can still be moved to any group.
    ///
    /// Args:
    ///     dataset_id: The dataset identifier (string, int, or DatasetID).
    ///     targets: Group names and their percentages, as a dict (insertion
    ///         order is kept) or a list of ``(name, percent)`` tuples.
    ///     scope: ``"ungrouped"`` (default), ``"groups"`` or ``"all"``.
    ///     from_groups: Groups to redistribute. Required when ``scope`` is
    ///         ``"groups"``; invalid otherwise.
    ///     include_ungrouped: With ``scope="groups"``, also split the
    ///         ungrouped samples.
    ///     seed: Seed for a reproducible split. The server picks one if
    ///         omitted.
    ///     dry_run: Report the outcome without changing anything.
    ///
    /// Returns:
    ///     SplitReport: The seed, scope and per-group outcome.
    ///
    /// Raises:
    ///     ValueError: If ``scope`` is unknown, ``from_groups`` does not
    ///         match ``scope``, ``targets`` is empty, or a percent is
    ///         negative or not finite.
    #[pyo3(signature = (dataset_id, targets, scope = "ungrouped", from_groups = None, include_ungrouped = true, seed = None, dry_run = false))]
    #[tokio_wrap::sync]
    #[allow(clippy::too_many_arguments)]
    pub fn split_groups<'py>(
        &self,
        dataset_id: Bound<'py, PyAny>,
        targets: Bound<'py, PyAny>,
        scope: &str,
        from_groups: Option<Vec<String>>,
        include_ungrouped: bool,
        seed: Option<String>,
        dry_run: bool,
    ) -> Result<SplitReport, Error> {
        let dataset_id: DatasetID = dataset_id.try_into()?;
        let pairs: Vec<(String, f64)> = if let Ok(dict) = targets.cast::<PyDict>() {
            dict.iter()
                .map(|(k, v)| Ok((k.extract::<String>()?, v.extract::<f64>()?)))
                .collect::<PyResult<_>>()?
        } else {
            targets.extract()?
        };
        let targets: Vec<edgefirst_client::SplitTarget> = pairs
            .into_iter()
            .map(|(name, percent)| edgefirst_client::SplitTarget { name, percent })
            .collect();
        let scope = match (scope, from_groups) {
            ("ungrouped", None) => edgefirst_client::SplitScope::Ungrouped,
            ("all", None) => edgefirst_client::SplitScope::All,
            ("groups", Some(from)) => edgefirst_client::SplitScope::Groups {
                from,
                include_ungrouped,
            },
            ("ungrouped" | "all", Some(_)) => {
                return Err(pyo3::exceptions::PyValueError::new_err(
                    "from_groups is only valid with scope='groups'",
                )
                .into());
            }
            ("groups", None) => {
                return Err(pyo3::exceptions::PyValueError::new_err(
                    "scope='groups' requires from_groups",
                )
                .into());
            }
            (other, _) => {
                return Err(pyo3::exceptions::PyValueError::new_err(format!(
                    "unknown scope {other:?}; expected 'ungrouped', 'groups' or 'all'"
                ))
                .into());
            }
        };
        Ok(SplitReport(
            self.0
                .split_groups(dataset_id.0, &targets, &scope, seed.as_deref(), dry_run)
                .await
                .map_err(invalid_as_value_error)?,
        ))
    }

    /// Assign samples, or whole sequences, to a group; None unassigns them.
    ///
    /// Provide exactly one of ``sample_ids`` and ``sequence_uuids``. The
    /// group is created if it does not exist. Large selections are sent in
    /// chunks of 100,000 ids.
    ///
    /// Args:
    ///     dataset_id: The dataset identifier (string, int, or DatasetID).
    ///     group: The group name, or None to remove the samples from their
    ///         group.
    ///     sample_ids: Sample identifiers (string, int, or SampleID).
    ///     sequence_uuids: Sequence UUIDs; every sample of each sequence is
    ///         affected.
    ///
    /// Returns:
    ///     int: The number of samples updated.
    ///
    /// Raises:
    ///     ValueError: If not exactly one selector is given, or a sequence
    ///         UUID is blank or contains a NUL character.
    #[pyo3(signature = (dataset_id, group, sample_ids = None, sequence_uuids = None))]
    #[tokio_wrap::sync]
    pub fn set_samples_group<'py>(
        &self,
        dataset_id: Bound<'py, PyAny>,
        group: Option<String>,
        sample_ids: Option<Vec<Bound<'py, PyAny>>>,
        sequence_uuids: Option<Vec<String>>,
    ) -> Result<u64, Error> {
        let dataset_id: DatasetID = dataset_id.try_into()?;
        let selection = match (sample_ids, sequence_uuids) {
            (Some(ids), None) => edgefirst_client::SampleSelection::Samples(
                ids.into_iter()
                    .map(|id| Ok(SampleID::try_from(id)?.0))
                    .collect::<Result<Vec<_>, Error>>()?,
            ),
            (None, Some(uuids)) => edgefirst_client::SampleSelection::Sequences(uuids),
            _ => {
                return Err(pyo3::exceptions::PyValueError::new_err(
                    "provide exactly one of sample_ids and sequence_uuids",
                )
                .into());
            }
        };
        self.0
            .set_samples_group(dataset_id.0, group.as_deref(), &selection)
            .await
            .map_err(invalid_as_value_error)
    }

    /// List the legacy free-form tags for a dataset (`tags.list_dataset`).
    ///
    /// Unrelated to dataset version tags — see `version_tag_list` for the
    /// dataset-versioning tag feature.
    ///
    /// Args:
    ///     dataset_id: The dataset identifier (string, int, or DatasetID).
    ///
    /// Returns:
    ///     List[Tag]: The dataset's tags, creation-ordered (highest id newest).
    #[tokio_wrap::sync]
    pub fn dataset_tags<'py>(&self, dataset_id: Bound<'py, PyAny>) -> Result<Vec<Tag>, Error> {
        let dataset_id: DatasetID = dataset_id.try_into()?;
        Ok(self
            .0
            .dataset_tags(dataset_id.0)
            .await?
            .into_iter()
            .map(Tag)
            .collect())
    }

    /// Get an existing group by name or create a new one.
    ///
    /// This method is idempotent: calling it multiple times with the same name
    /// returns the same group ID. This makes it safe to use in concurrent
    /// workflows.
    ///
    /// Args:
    ///     dataset_id: The dataset identifier (string, int, or DatasetID
    /// object).     name: The group name (e.g., "train", "val", "test").
    ///
    /// Returns:
    ///     int: The group ID, which can be passed to `set_sample_group_id()`.
    ///
    /// Example:
    ///     >>> # Create groups for a dataset split
    ///     >>> train_id = client.get_or_create_group(dataset_id, "train")
    ///     >>> val_id = client.get_or_create_group(dataset_id, "val")
    ///     >>>
    ///     >>> # Assign samples to groups
    ///     >>> client.set_sample_group_id(sample1, train_id)
    ///     >>> client.set_sample_group_id(sample2, val_id)
    #[tokio_wrap::sync]
    pub fn get_or_create_group<'py>(
        &self,
        dataset_id: Bound<'py, PyAny>,
        name: &str,
    ) -> Result<u64, Error> {
        let dataset_id: DatasetID = dataset_id.try_into()?;
        Ok(self.0.get_or_create_group(dataset_id.0, name).await?)
    }

    /// Set the group for a sample.
    ///
    /// Assigns a sample to a group, replacing any existing group assignment.
    /// Each sample can belong to at most one group at a time.
    ///
    /// Args:
    ///     sample_id: The sample identifier (string, int, or SampleID object).
    ///     group_id: The group ID to assign (from `get_or_create_group()`).
    ///
    /// Example:
    ///     >>> # Assign a sample to the training group
    ///     >>> train_id = client.get_or_create_group(dataset_id, "train")
    ///     >>> client.set_sample_group_id(sample_id, train_id)
    #[tokio_wrap::sync]
    pub fn set_sample_group_id<'py>(
        &self,
        sample_id: Bound<'py, PyAny>,
        group_id: u64,
    ) -> Result<(), Error> {
        let sample_id: SampleID = sample_id.try_into()?;
        Ok(self.0.set_sample_group_id(sample_id.0, group_id).await?)
    }

    #[tokio_wrap::sync]
    #[pyo3(signature = (project_id, name, description=None))]
    pub fn create_dataset<'py>(
        &self,
        project_id: Bound<'py, PyAny>,
        name: &str,
        description: Option<&str>,
    ) -> Result<String, Error> {
        let project_id: ProjectID = project_id.try_into()?;
        let dataset_id = self
            .0
            .create_dataset(project_id.to_string().as_str(), name, description)
            .await?;
        Ok(dataset_id.to_string())
    }

    #[tokio_wrap::sync]
    pub fn delete_dataset<'py>(&self, dataset_id: Bound<'py, PyAny>) -> Result<(), Error> {
        let dataset_id: DatasetID = dataset_id.try_into()?;
        Ok(self.0.delete_dataset(dataset_id.0).await?)
    }

    /// List every item in the recycle bin that the user can see, most
    /// recently deleted first (Studio ``recycle.list``).
    ///
    /// Deleted items count against the organization's quota until purged
    /// with :py:meth:`purge_recycle_bin`.
    #[tokio_wrap::sync]
    pub fn recycle_bin(&self) -> Result<Vec<RecycleBinItem>, Error> {
        let items = self.0.recycle_bin().await?;
        Ok(items.into_iter().map(RecycleBinItem).collect())
    }

    /// Permanently delete items from the recycle bin, freeing their quota
    /// (Studio ``recycle.purge``). This cannot be undone.
    ///
    /// Accepts prefixed ID strings (``"ds-1a"``), ID objects such as
    /// ``DatasetID``, or :py:class:`RecycleBinItem` ids. Items must already
    /// be deleted and the user needs write access to each; if any item fails
    /// either check, nothing is purged.
    #[tokio_wrap::sync]
    pub fn purge_recycle_bin<'py>(&self, items: Vec<Bound<'py, PyAny>>) -> Result<(), Error> {
        let ids = items
            .iter()
            .map(recycle_bin_item_id)
            .collect::<Result<Vec<_>, _>>()?;
        Ok(self.0.purge_recycle_bin(&ids).await?)
    }

    #[tokio_wrap::sync]
    #[pyo3(signature = (dataset_id, name, description=None))]
    pub fn create_annotation_set<'py>(
        &self,
        dataset_id: Bound<'py, PyAny>,
        name: &str,
        description: Option<&str>,
    ) -> Result<String, Error> {
        let dataset_id: DatasetID = dataset_id.try_into()?;
        let annotation_set_id = self
            .0
            .create_annotation_set(dataset_id.0, name, description)
            .await?;
        Ok(annotation_set_id.to_string())
    }

    #[tokio_wrap::sync]
    pub fn delete_annotation_set<'py>(
        &self,
        annotation_set_id: Bound<'py, PyAny>,
    ) -> Result<(), Error> {
        let annotation_set_id: AnnotationSetID = annotation_set_id.try_into()?;
        Ok(self.0.delete_annotation_set(annotation_set_id.0).await?)
    }

    /// Add annotations in bulk to an existing annotation set.
    ///
    /// Unlike `populate_samples`, this edits already-uploaded samples in
    /// place via `annotation.add_bulk` — each `ServerAnnotation` must
    /// reference an existing `image_id`.
    ///
    /// Args:
    ///     annotation_set_id: The annotation set to add annotations to.
    ///     annotations: Server-format annotations to add.
    ///
    /// Returns:
    ///     List[dict]: The created annotation records from the server.
    #[tokio_wrap::sync]
    pub fn add_annotations_bulk<'py>(
        &self,
        annotation_set_id: Bound<'py, PyAny>,
        annotations: Vec<ServerAnnotation>,
        py: Python<'py>,
    ) -> Result<Vec<Py<PyAny>>, Error> {
        let annotation_set_id: AnnotationSetID = annotation_set_id.try_into()?;
        let inner: Vec<edgefirst_client::ServerAnnotation> =
            annotations.into_iter().map(|a| a.0).collect();
        let results = self
            .0
            .add_annotations_bulk(annotation_set_id.0, inner)
            .await?;
        results
            .iter()
            .map(|v| Ok(json_value_to_py(py, v)?))
            .collect()
    }

    /// Delete annotations in bulk from an existing annotation set.
    ///
    /// Args:
    ///     annotation_set_id: The annotation set to delete annotations from.
    ///     annotation_types: Annotation types to delete (e.g. ["box", "seg"]).
    ///     sample_ids: The samples whose annotations of the given types
    ///         should be deleted.
    #[tokio_wrap::sync]
    pub fn delete_annotations_bulk<'py>(
        &self,
        annotation_set_id: Bound<'py, PyAny>,
        annotation_types: Vec<String>,
        sample_ids: Vec<Bound<'py, PyAny>>,
    ) -> Result<(), Error> {
        let annotation_set_id: AnnotationSetID = annotation_set_id.try_into()?;
        let sample_ids: Result<Vec<edgefirst_client::SampleID>, Error> = sample_ids
            .into_iter()
            .map(|id| Ok(SampleID::try_from(id)?.0))
            .collect();
        Ok(self
            .0
            .delete_annotations_bulk(annotation_set_id.0, &annotation_types, &sample_ids?)
            .await?)
    }

    /// Delete one or more samples (images) from a dataset.
    ///
    /// Annotations belonging to the deleted samples are removed
    /// automatically by the server (cascade delete) — no separate step is
    /// needed. The underlying RPC is asynchronous on the server: it returns
    /// once the request is accepted, before the delete has actually
    /// completed. Callers needing to observe the effect must poll
    /// `samples()`/`samples_count()`.
    ///
    /// Args:
    ///     dataset_id: The dataset the samples belong to.
    ///     sample_ids: Sample IDs (image IDs) to delete.
    #[tokio_wrap::sync]
    pub fn delete_samples<'py>(
        &self,
        dataset_id: Bound<'py, PyAny>,
        sample_ids: Vec<Bound<'py, PyAny>>,
    ) -> Result<(), Error> {
        let dataset_id: DatasetID = dataset_id.try_into()?;
        let sample_ids: Result<Vec<edgefirst_client::SampleID>, Error> = sample_ids
            .into_iter()
            .map(|id| Ok(SampleID::try_from(id)?.0))
            .collect();
        Ok(self.0.delete_samples(dataset_id.0, &sample_ids?).await?)
    }

    #[pyo3(signature = (dataset_id, version = None))]
    #[tokio_wrap::sync]
    pub fn annotation_sets<'py>(
        &self,
        dataset_id: Bound<'py, PyAny>,
        version: Option<&str>,
    ) -> Result<Vec<AnnotationSet>, Error> {
        let dataset_id: DatasetID = dataset_id.try_into()?;
        let client_arc = Arc::new(self.0.clone());
        Ok(self
            .0
            .annotation_sets(dataset_id.0, version)
            .await?
            .into_iter()
            .map(|s| AnnotationSet::with_client(s, Arc::clone(&client_arc)))
            .collect())
    }

    #[tokio_wrap::sync]
    pub fn annotation_set<'py>(
        &self,
        annotation_set_id: Bound<'py, PyAny>,
    ) -> Result<AnnotationSet, Error> {
        let annotation_set_id: AnnotationSetID = annotation_set_id.try_into()?;
        let inner = self.0.annotation_set(annotation_set_id.0).await?;
        Ok(AnnotationSet::with_client(inner, Arc::new(self.0.clone())))
    }

    /// Get annotations from an annotation set.
    ///
    /// Args:
    ///     annotation_set_id: ID of the annotation set
    ///     groups: List of dataset groups (train, val, test)
    ///     annotation_types: List of annotation types to filter
    ///     progress: Optional callback for fetch progress. Supports two
    ///         signatures:
    ///         - `callback(current, total)` - basic progress (backwards
    ///           compatible)
    ///         - `callback(current, total, status)` - with status message
    ///           (v2.8.0+)
    ///
    /// Progress:
    ///     Reports progress with status=None as samples are fetched and
    ///     processed for their annotations. Progress unit is samples
    ///     processed (not individual annotations).
    ///
    /// Returns:
    ///     List of Annotation objects
    #[pyo3(signature = (annotation_set_id, groups = vec![], annotation_types = vec![], progress = None, version = None))]
    pub fn annotations<'py>(
        &self,
        annotation_set_id: Bound<'py, PyAny>,
        groups: Vec<String>,
        annotation_types: Vec<AnnotationType>,
        progress: Option<Py<PyAny>>,
        version: Option<String>,
    ) -> Result<Vec<Annotation>, Error> {
        let annotation_set_id: AnnotationSetID = annotation_set_id.try_into()?;
        let annotation_types = annotation_types
            .into_iter()
            .map(|x| match x {
                AnnotationType::Box2d => edgefirst_client::AnnotationType::Box2d,
                AnnotationType::Box3d => edgefirst_client::AnnotationType::Box3d,
                AnnotationType::Polygon => edgefirst_client::AnnotationType::Polygon,
                AnnotationType::Mask => edgefirst_client::AnnotationType::Mask,
            })
            .collect::<Vec<_>>();

        let annotations = match progress {
            Some(progress) => {
                let (tx, rx) = mpsc::channel(1);

                let client = Client(self.0.clone());
                let version_clone = version.clone();
                let task = std::thread::spawn(move || {
                    client.annotations_sync(
                        annotation_set_id,
                        &groups,
                        &annotation_types,
                        Some(tx),
                        version_clone.as_deref(),
                    )
                });

                forward_progress(&progress, rx, task)
            }
            None => self
                .annotations_sync(
                    annotation_set_id,
                    &groups,
                    &annotation_types,
                    None,
                    version.as_deref(),
                )
                .map_err(Error::from),
        }?;

        Ok(annotations.into_iter().map(Annotation).collect::<Vec<_>>())
    }

    /// Get samples as a DataFrame with complete 2025.10 schema.
    ///
    /// Args:
    ///     dataset_id: Dataset identifier
    ///     annotation_set_id: Optional annotation set filter
    ///     groups: List of dataset groups (train, val, test)
    ///     annotation_types: List of annotation types (bbox, box3d, mask)
    ///     progress: Optional callback for fetch progress. Supports two
    ///         signatures:
    ///         - `callback(current, total)` - basic progress (backwards
    ///           compatible)
    ///         - `callback(current, total, status)` - with status message
    ///           (v2.8.0+)
    ///
    /// Progress:
    ///     Reports progress with status=None as samples are fetched from the
    ///     server in paginated batches. Progress unit is samples fetched.
    ///
    /// Returns:
    ///     Polars DataFrame whose columns are drawn from name, frame,
    ///     object_id, tracking_id, label, label_index, group, mask, box2d,
    ///     box3d, size, location, pose, degradation and the other columns
    ///     described in DATASET_FORMAT.md. Only `name` is always present;
    ///     every other column is omitted when all its values are null.
    ///
    /// Example:
    ///     >>> df = client.samples_dataframe(
    ///     ...     dataset_id,
    ///     ...     annotation_set_id,
    ///     ...     ["train"],
    ///     ...     [],
    ///     ...     None
    ///     ... )
    #[pyo3(signature = (dataset_id, annotation_set_id = None, groups = vec![], annotation_types = vec![], progress = None, version = None))]
    pub fn samples_dataframe<'py>(
        &self,
        dataset_id: Bound<'py, PyAny>,
        annotation_set_id: Option<Bound<'py, PyAny>>,
        groups: Vec<String>,
        annotation_types: Vec<AnnotationType>,
        progress: Option<Py<PyAny>>,
        version: Option<String>,
    ) -> Result<PyDataFrame, Error> {
        let dataset_id: DatasetID = dataset_id.try_into()?;
        let annotation_set_id = match annotation_set_id {
            Some(id) => Some(id.try_into()?),
            None => None,
        };
        let annotation_types = annotation_types
            .into_iter()
            .map(|x| match x {
                AnnotationType::Box2d => edgefirst_client::AnnotationType::Box2d,
                AnnotationType::Box3d => edgefirst_client::AnnotationType::Box3d,
                AnnotationType::Polygon => edgefirst_client::AnnotationType::Polygon,
                AnnotationType::Mask => edgefirst_client::AnnotationType::Mask,
            })
            .collect::<Vec<_>>();

        let df = match progress {
            Some(progress) => {
                let (tx, rx) = mpsc::channel(1);

                let client = Client(self.0.clone());
                let version_clone = version.clone();
                let task = std::thread::spawn(move || {
                    client.samples_dataframe_sync(
                        dataset_id,
                        annotation_set_id,
                        &groups,
                        &annotation_types,
                        Some(tx),
                        version_clone.as_deref(),
                    )
                });

                forward_progress(&progress, rx, task)
            }
            None => self
                .samples_dataframe_sync(
                    dataset_id,
                    annotation_set_id,
                    &groups,
                    &annotation_types,
                    None,
                    version.as_deref(),
                )
                .map_err(Error::from),
        }?;

        Ok(df)
    }

    /// Update image dimensions for existing samples in a dataset.
    ///
    /// Args:
    ///     dataset_id: The dataset containing the samples
    ///     updates: List of tuples (sample_id, width, height)
    ///
    /// Returns:
    ///     Number of samples successfully updated
    #[pyo3(signature = (dataset_id, updates))]
    #[tokio_wrap::sync]
    pub fn update_sample_dimensions<'py>(
        &self,
        dataset_id: Bound<'py, PyAny>,
        updates: Vec<(Bound<'py, PyAny>, u32, u32)>,
    ) -> Result<u64, Error> {
        let dataset_id: DatasetID = dataset_id.try_into()?;
        let updates: Vec<edgefirst_client::SampleDimensionUpdate> = updates
            .into_iter()
            .map(|(id, width, height)| {
                let id: SampleID = id.try_into()?;
                Ok(edgefirst_client::SampleDimensionUpdate {
                    id: id.0,
                    width,
                    height,
                })
            })
            .collect::<Result<_, Error>>()?;

        Ok(self
            .0
            .update_sample_dimensions(dataset_id.0, updates)
            .await?)
    }

    /// Backfill missing image dimensions for a dataset.
    ///
    /// Downloads image data for samples missing width/height, extracts
    /// dimensions, and updates the server with the computed values.
    ///
    /// Args:
    ///     dataset_id: The dataset to backfill
    ///     progress: Optional callback(current, total, status)
    ///
    /// Returns:
    ///     Number of samples whose dimensions were updated
    #[pyo3(signature = (dataset_id, progress = None))]
    pub fn backfill_sample_dimensions<'py>(
        &self,
        dataset_id: Bound<'py, PyAny>,
        progress: Option<Py<PyAny>>,
    ) -> Result<u64, Error> {
        let dataset_id: DatasetID = dataset_id.try_into()?;

        match progress {
            Some(progress) => {
                let (tx, rx) = mpsc::channel(1);

                let client = Client(self.0.clone());
                let task = std::thread::spawn(move || {
                    client.backfill_sample_dimensions_sync(dataset_id, Some(tx))
                });

                Ok(forward_progress(&progress, rx, task)?)
            }
            None => Ok(self.backfill_sample_dimensions_sync(dataset_id, None)?),
        }
    }

    #[pyo3(signature = (dataset_id, annotation_set_id = None, annotation_types = vec![], groups = vec![], types = vec![FileType::Image], version = None))]
    #[tokio_wrap::sync]
    pub fn samples_count<'py>(
        &self,
        dataset_id: Bound<'py, PyAny>,
        annotation_set_id: Option<Bound<'py, PyAny>>,
        annotation_types: Vec<AnnotationType>,
        groups: Vec<String>,
        types: Vec<FileType>,
        version: Option<&str>,
    ) -> Result<SamplesCountResult, Error> {
        let dataset_id: DatasetID = dataset_id.try_into()?;
        let annotation_set_id = match annotation_set_id {
            Some(id) => Some(id.try_into()?),
            None => None,
        };
        let annotation_types = annotation_types
            .into_iter()
            .map(|x| match x {
                AnnotationType::Box2d => edgefirst_client::AnnotationType::Box2d,
                AnnotationType::Box3d => edgefirst_client::AnnotationType::Box3d,
                AnnotationType::Polygon => edgefirst_client::AnnotationType::Polygon,
                AnnotationType::Mask => edgefirst_client::AnnotationType::Mask,
            })
            .collect::<Vec<_>>();

        let types: Vec<edgefirst_client::FileType> = types
            .into_iter()
            .map(|x| match x {
                FileType::Image => edgefirst_client::FileType::Image,
                FileType::LidarPcd => edgefirst_client::FileType::LidarPcd,
                FileType::LidarDepth => edgefirst_client::FileType::LidarDepth,
                FileType::LidarReflect => edgefirst_client::FileType::LidarReflect,
                FileType::RadarPcd => edgefirst_client::FileType::RadarPcd,
                FileType::RadarCube => edgefirst_client::FileType::RadarCube,
                FileType::All => edgefirst_client::FileType::All,
            })
            .collect();
        let types = edgefirst_client::FileType::expand_types(&types);

        Ok(SamplesCountResult(
            self.0
                .samples_count(
                    dataset_id.0,
                    annotation_set_id.map(|x: AnnotationSetID| x.0),
                    &annotation_types,
                    &groups,
                    &types,
                    version,
                )
                .await?,
        ))
    }

    /// Return the set of sample names in a dataset.
    ///
    /// Names are normalised (file extension stripped). Lightweight alternative to
    /// `samples()` when only names are needed.
    ///
    /// # Arguments
    ///
    /// * `dataset_id` - Dataset to query
    /// * `groups` - Optional list of group names to filter by (empty = all groups)
    /// * `progress` - Optional progress callback with `(current, total)` or `(current, total, status)`
    #[pyo3(signature = (dataset_id, groups = vec![], progress = None, version = None))]
    pub fn sample_names<'py>(
        &self,
        dataset_id: Bound<'py, PyAny>,
        groups: Vec<String>,
        progress: Option<Py<PyAny>>,
        version: Option<String>,
    ) -> Result<std::collections::HashSet<String>, Error> {
        let dataset_id: DatasetID = dataset_id.try_into()?;
        match progress {
            Some(progress) => {
                let (tx, mut rx) = mpsc::channel(1);
                let client = Client(self.0.clone());
                let version_clone = version.clone();
                let task = std::thread::spawn(move || {
                    client.sample_names_sync(dataset_id, groups, Some(tx), version_clone.as_deref())
                });
                while let Some(status) = rx.blocking_recv() {
                    if let Some(cb_err) = Python::attach(|py| -> Option<pyo3::PyErr> {
                        match progress
                            .call1(py, (status.current, status.total, status.status.clone()))
                        {
                            Ok(_) => None,
                            Err(e) if e.is_instance_of::<pyo3::exceptions::PyTypeError>(py) => {
                                let _ = progress.call1(py, (status.current, status.total));
                                None
                            }
                            Err(e) => Some(e),
                        }
                    }) {
                        drop(rx);
                        let _ = task.join();
                        return Err(Error::from(cb_err));
                    }
                }
                Ok(task
                    .join()
                    .map_err(|_| {
                        edgefirst_client::Error::from(std::io::Error::other(
                            "sample_names worker thread panicked",
                        ))
                    })
                    .flatten()?)
            }
            None => Ok(self.sample_names_sync(dataset_id, groups, None, version.as_deref())?),
        }
    }

    /// Get samples from a dataset with optional annotations.
    ///
    /// Args:
    ///     dataset_id: Dataset identifier
    ///     annotation_set_id: Optional annotation set to include annotations
    ///         from
    ///     annotation_types: Filter by annotation types
    ///     groups: Filter by sample groups (e.g., ["train", "val"])
    ///     types: File types to include (default: [FileType.Image])
    ///     progress: Optional callback for fetch progress. Supports two
    ///         signatures:
    ///         - `callback(current, total)` - basic progress (backwards
    ///           compatible)
    ///         - `callback(current, total, status)` - with status message
    ///           (v2.8.0+)
    ///
    /// Progress:
    ///     Reports progress with status=None as samples are fetched from the
    ///     server in paginated batches. Progress unit is samples fetched.
    ///
    /// Returns:
    ///     List of Sample objects
    #[pyo3(signature = (dataset_id, annotation_set_id = None, annotation_types = vec![], groups = vec![], types = vec![FileType::Image], progress = None, version = None))]
    #[allow(clippy::too_many_arguments)]
    pub fn samples<'py>(
        &self,
        dataset_id: Bound<'py, PyAny>,
        annotation_set_id: Option<Bound<'py, PyAny>>,
        annotation_types: Vec<AnnotationType>,
        groups: Vec<String>,
        types: Vec<FileType>,
        progress: Option<Py<PyAny>>,
        version: Option<String>,
    ) -> Result<Vec<Sample>, Error> {
        let dataset_id: DatasetID = dataset_id.try_into()?;
        let annotation_set_id = match annotation_set_id {
            Some(id) => Some(id.try_into()?),
            None => None,
        };
        let annotation_types = annotation_types
            .into_iter()
            .map(|x| match x {
                AnnotationType::Box2d => edgefirst_client::AnnotationType::Box2d,
                AnnotationType::Box3d => edgefirst_client::AnnotationType::Box3d,
                AnnotationType::Polygon => edgefirst_client::AnnotationType::Polygon,
                AnnotationType::Mask => edgefirst_client::AnnotationType::Mask,
            })
            .collect::<Vec<_>>();

        let types: Vec<edgefirst_client::FileType> = types
            .into_iter()
            .map(|x| match x {
                FileType::Image => edgefirst_client::FileType::Image,
                FileType::LidarPcd => edgefirst_client::FileType::LidarPcd,
                FileType::LidarDepth => edgefirst_client::FileType::LidarDepth,
                FileType::LidarReflect => edgefirst_client::FileType::LidarReflect,
                FileType::RadarPcd => edgefirst_client::FileType::RadarPcd,
                FileType::RadarCube => edgefirst_client::FileType::RadarCube,
                FileType::All => edgefirst_client::FileType::All,
            })
            .collect();
        let types = edgefirst_client::FileType::expand_types(&types);

        let samples = match progress {
            Some(progress) => {
                let (tx, rx) = mpsc::channel(1);

                let client = Client(self.0.clone());
                let version_clone = version.clone();
                let task = std::thread::spawn(move || {
                    client.samples_sync(
                        dataset_id,
                        annotation_set_id,
                        &annotation_types,
                        &groups,
                        &types,
                        Some(tx),
                        version_clone.as_deref(),
                    )
                });

                forward_progress(&progress, rx, task)
            }
            None => self
                .samples_sync(
                    dataset_id,
                    annotation_set_id,
                    &annotation_types,
                    &groups,
                    &types,
                    None,
                    version.as_deref(),
                )
                .map_err(Error::from),
        }?;

        let client_arc = Arc::new(self.0.clone());
        Ok(samples
            .into_iter()
            .map(|s| Sample::with_client(s, Arc::clone(&client_arc)))
            .collect::<Vec<_>>())
    }

    /// Give each sample the sequence UUID of its sequence in a dataset.
    ///
    /// `populate_samples` does this itself; call it to know the UUIDs before
    /// uploading. Studio files a sample under a sequence only when it has a
    /// sequence UUID, and looks that UUID up across all datasets. Within the
    /// dataset, a sequence is identified by its name. A sample's
    /// UUID is kept when it is one of the dataset's sequences or the one
    /// `sequence_uuid` derives from the dataset and the sample's sequence
    /// name. Otherwise a sample with a sequence name gets the UUID of the
    /// dataset's sequence of that name, or the derived one when the dataset
    /// has none, and the replaced UUIDs, such as those of samples copied
    /// from another dataset, are named in a warning.
    ///
    /// Args:
    ///     dataset_id: The dataset the samples will be uploaded to.
    ///     samples: Samples to update in place.
    ///
    /// Raises:
    ///     RuntimeError: A sample has a sequence UUID that is not one of the
    ///         dataset's sequences and no sequence name. No sample is
    ///         changed.
    #[tokio_wrap::sync]
    pub fn assign_sequence_uuids<'py>(
        &self,
        py: Python<'py>,
        dataset_id: Bound<'py, PyAny>,
        samples: Vec<Py<Sample>>,
    ) -> Result<(), Error> {
        let dataset_id: DatasetID = dataset_id.try_into()?;
        let mut resolved: Vec<edgefirst_client::Sample> =
            samples.iter().map(|s| s.borrow(py).inner.clone()).collect();
        self.0
            .assign_sequence_uuids(dataset_id.0, &mut resolved)
            .await?;
        for (sample, resolved) in samples.iter().zip(resolved) {
            sample.borrow_mut(py).inner.sequence_uuid = resolved.sequence_uuid;
        }
        Ok(())
    }

    /// Populate samples into a dataset with automatic file uploads.
    ///
    /// This method creates new samples in the specified dataset and
    /// automatically uploads their associated files (images, LiDAR, etc.)
    /// to S3 using presigned URLs.
    ///
    /// The server will auto-generate UUIDs and extract image dimensions for
    /// samples that don't have them specified.
    ///
    /// Args:
    ///     dataset_id: ID of the dataset to populate
    ///     annotation_set_id: ID of the annotation set for sample annotations
    ///     samples: List of Sample objects to create (with files and
    /// annotations)     progress: Optional callback for upload progress.
    /// Supports two signatures:
    ///         - `callback(current, total)` - basic progress (backwards
    ///           compatible)
    ///         - `callback(current, total, status)` - with status message
    ///           (v2.8.0+)
    ///
    /// Progress:
    ///     Reports progress with status=None as each sample's files are
    /// uploaded.     Progress unit is samples (not individual files). Each
    /// sample may contain     multiple files (image, lidar, radar, etc.)
    /// which are all uploaded before     the sample is counted as complete.
    ///
    /// Returns:
    ///     List of SamplesPopulateResult objects with UUIDs and presigned URLs
    ///
    /// Note:
    ///     Annotations with `ignore` or `exclude` set to True are removed
    ///     before upload, because EdgeFirst Studio does not store these
    ///     flags yet. Labels used only by removed annotations are not
    ///     created. A single warning with the count is logged.
    ///
    ///     Each image is stored under the sample's `image_name` when set
    ///     (see `Sample.set_image_name`), otherwise under its file name, in
    ///     its sequence's folder. Within a dataset a sequence is identified
    ///     by its name: each sample is given the sequence UUID of its
    ///     sequence name in this dataset, so uploads of that name join one
    ///     sequence, even samples from a different recording, as when
    ///     merging datasets. Give such sequences distinct names, for example
    ///     with a prefix for their source, to keep them apart. A sequence
    ///     UUID that is not one of the dataset's
    ///     sequences, such as one copied from another dataset, is replaced
    ///     and named in a warning, or raises an error when the sample has
    ///     no sequence name.
    ///     Two samples with the same name in one folder, or two files with
    ///     the same name in one sample, raise an error before anything is
    ///     uploaded. Samples that Studio skips because the name is already
    ///     in the dataset are reported in a warning.
    ///
    /// Example:
    ///     ```python
    ///     from edgefirst_client import Client, Sample, SampleFile, Annotation,
    /// Box2d
    ///
    ///     client = Client()
    ///     sample = Sample()
    ///     sample.set_image_name("test.png")
    ///     sample.add_file(SampleFile("image", "path/to/test.png"))
    ///
    ///     annotation = Annotation()
    ///     annotation.set_label("car")
    ///     annotation.set_box2d(Box2d(10.0, 20.0, 100.0, 50.0))
    ///     sample.add_annotation(annotation)
    ///
    ///     # 2-arg callback (backwards compatible)
    ///     results = client.populate_samples(
    ///         dataset_id,
    ///         annotation_set_id,
    ///         [sample],
    ///         lambda curr, total: print(f"{curr}/{total}")
    ///     )
    ///
    ///     # 3-arg callback (with status message)
    ///     def progress(curr, total, status):
    ///         msg = f" - {status}" if status else ""
    ///         print(f"{curr}/{total}{msg}")
    ///     results = client.populate_samples(dataset_id, ann_set_id, [sample],
    /// progress)     ```
    #[pyo3(signature = (dataset_id, annotation_set_id, samples, progress = None))]
    pub fn populate_samples<'py>(
        &self,
        py: Python<'py>,
        dataset_id: Bound<'py, PyAny>,
        annotation_set_id: Bound<'py, PyAny>,
        samples: Vec<Py<Sample>>,
        progress: Option<Py<PyAny>>,
    ) -> Result<Vec<SamplesPopulateResult>, Error> {
        let dataset_id: DatasetID = dataset_id.try_into()?;
        let annotation_set_id: AnnotationSetID = annotation_set_id.try_into()?;

        // Convert Python Sample objects to Rust Sample objects
        let samples: Vec<edgefirst_client::Sample> =
            samples.iter().map(|s| s.borrow(py).inner.clone()).collect();

        let results = match progress {
            Some(progress) => {
                let (tx, rx) = mpsc::channel(1);

                let client = Client(self.0.clone());
                let task = std::thread::spawn(move || {
                    client.populate_samples_sync(dataset_id, annotation_set_id, samples, Some(tx))
                });

                forward_progress(&progress, rx, task)
            }
            None => self
                .populate_samples_sync(dataset_id, annotation_set_id, samples, None)
                .map_err(Error::from),
        }?;

        Ok(results
            .into_iter()
            .map(SamplesPopulateResult)
            .collect::<Vec<_>>())
    }

    /// Populate samples with configurable upload concurrency.
    ///
    /// Identical to `populate_samples` but exposes the concurrency knob that controls
    /// how many S3 file uploads run in parallel. The default (`None`) uses the server
    /// maximum (32).
    ///
    /// # Arguments
    ///
    /// * `dataset_id` - Target dataset
    /// * `samples` - List of samples to create
    /// * `annotation_set_id` - Optional annotation set (vs. required in `populate_samples`)
    /// * `progress` - Optional progress callback with `(current, total)` or `(current, total, status)`
    /// * `concurrency` - Max parallel S3 uploads. `None` uses the default (32)
    ///
    /// Annotations with `ignore` or `exclude` set to True are removed before
    /// upload, because EdgeFirst Studio does not store these flags yet.
    /// Labels used only by removed annotations are not created. A single
    /// warning with the count is logged.
    #[pyo3(signature = (dataset_id, samples, annotation_set_id = None, progress = None, concurrency = None))]
    pub fn populate_samples_with_concurrency<'py>(
        &self,
        py: Python<'py>,
        dataset_id: Bound<'py, PyAny>,
        samples: Vec<Py<Sample>>,
        annotation_set_id: Option<Bound<'py, PyAny>>,
        progress: Option<Py<PyAny>>,
        concurrency: Option<usize>,
    ) -> Result<Vec<SamplesPopulateResult>, Error> {
        let dataset_id: DatasetID = dataset_id.try_into()?;
        let annotation_set_id: Option<AnnotationSetID> =
            annotation_set_id.map(|a| a.try_into()).transpose()?;
        let samples: Vec<edgefirst_client::Sample> =
            samples.iter().map(|s| s.borrow(py).inner.clone()).collect();

        let results = match progress {
            Some(progress) => {
                let (tx, mut rx) = mpsc::channel(1);
                let client = Client(self.0.clone());
                let task = std::thread::spawn(move || {
                    client.populate_samples_with_concurrency_sync(
                        dataset_id,
                        annotation_set_id,
                        samples,
                        Some(tx),
                        concurrency,
                    )
                });
                while let Some(status) = rx.blocking_recv() {
                    if let Some(cb_err) = Python::attach(|py| -> Option<pyo3::PyErr> {
                        match progress
                            .call1(py, (status.current, status.total, status.status.clone()))
                        {
                            Ok(_) => None,
                            Err(e) if e.is_instance_of::<pyo3::exceptions::PyTypeError>(py) => {
                                let _ = progress.call1(py, (status.current, status.total));
                                None
                            }
                            Err(e) => Some(e),
                        }
                    }) {
                        drop(rx);
                        let _ = task.join();
                        return Err(Error::from(cb_err));
                    }
                }
                task.join()
                    .map_err(|_| {
                        edgefirst_client::Error::from(std::io::Error::other(
                            "populate_samples_with_concurrency worker thread panicked",
                        ))
                    })
                    .flatten()
            }
            None => self.populate_samples_with_concurrency_sync(
                dataset_id,
                annotation_set_id,
                samples,
                None,
                concurrency,
            ),
        }?;

        Ok(results.into_iter().map(SamplesPopulateResult).collect())
    }

    #[pyo3(signature = (dataset_id, groups = vec![], types = vec![FileType::Image], output = ".".into(), flatten = false, progress = None, version = None))]
    #[allow(clippy::too_many_arguments)]
    pub fn download_dataset<'py>(
        &self,
        dataset_id: Bound<'py, PyAny>,
        groups: Vec<String>,
        types: Vec<FileType>,
        output: PathBuf,
        flatten: bool,
        progress: Option<Py<PyAny>>,
        version: Option<String>,
    ) -> Result<(), Error> {
        let dataset_id: DatasetID = dataset_id.try_into()?;
        let types: Vec<edgefirst_client::FileType> = types
            .into_iter()
            .map(|x| match x {
                FileType::Image => edgefirst_client::FileType::Image,
                FileType::LidarPcd => edgefirst_client::FileType::LidarPcd,
                FileType::LidarDepth => edgefirst_client::FileType::LidarDepth,
                FileType::LidarReflect => edgefirst_client::FileType::LidarReflect,
                FileType::RadarPcd => edgefirst_client::FileType::RadarPcd,
                FileType::RadarCube => edgefirst_client::FileType::RadarCube,
                FileType::All => edgefirst_client::FileType::All,
            })
            .collect();
        // Expand All to all sensor types
        let types = edgefirst_client::FileType::expand_types(&types);

        match progress {
            Some(progress) => {
                let (tx, rx) = mpsc::channel(1);

                let client = Client(self.0.clone());
                let version_clone = version.clone();
                let task = std::thread::spawn(move || {
                    client.download_dataset_sync(
                        dataset_id,
                        &groups,
                        &types,
                        output,
                        flatten,
                        Some(tx),
                        version_clone.as_deref(),
                    )
                });

                Ok(forward_progress(&progress, rx, task)?)
            }
            None => Ok(self.download_dataset_sync(
                dataset_id,
                &groups,
                &types,
                output,
                flatten,
                None,
                version.as_deref(),
            )?),
        }
    }

    // -----------------------------------------------------------------------
    // Version management methods
    // -----------------------------------------------------------------------

    /// Create a new version tag for a dataset.
    ///
    /// Args:
    ///     dataset_id: The dataset identifier.
    ///     name: The name for the version tag.
    ///     description: Optional description for the tag.
    ///
    /// Returns:
    ///     VersionTag: The newly created version tag.
    #[pyo3(signature = (dataset_id, name, description = None))]
    #[tokio_wrap::sync]
    pub fn version_tag_create<'py>(
        &self,
        dataset_id: Bound<'py, PyAny>,
        name: &str,
        description: Option<&str>,
    ) -> Result<VersionTag, Error> {
        let dataset_id: DatasetID = dataset_id.try_into()?;
        Ok(VersionTag(
            self.0
                .version_tag_create(dataset_id.0, name, description)
                .await?,
        ))
    }

    /// Get a specific version tag by name.
    ///
    /// Args:
    ///     dataset_id: The dataset identifier.
    ///     name: The name of the version tag to retrieve.
    ///
    /// Returns:
    ///     VersionTag: The requested version tag.
    #[tokio_wrap::sync]
    pub fn version_tag_get<'py>(
        &self,
        dataset_id: Bound<'py, PyAny>,
        name: &str,
    ) -> Result<VersionTag, Error> {
        let dataset_id: DatasetID = dataset_id.try_into()?;
        Ok(VersionTag(
            self.0.version_tag_get(dataset_id.0, name).await?,
        ))
    }

    /// List all version tags for a dataset.
    ///
    /// Args:
    ///     dataset_id: The dataset identifier.
    ///
    /// Returns:
    ///     List[VersionTag]: All version tags for the dataset.
    #[tokio_wrap::sync]
    pub fn version_tag_list<'py>(
        &self,
        dataset_id: Bound<'py, PyAny>,
    ) -> Result<Vec<VersionTag>, Error> {
        let dataset_id: DatasetID = dataset_id.try_into()?;
        Ok(self
            .0
            .version_tag_list(dataset_id.0)
            .await?
            .into_iter()
            .map(VersionTag)
            .collect())
    }

    /// Delete a version tag.
    ///
    /// Args:
    ///     dataset_id: The dataset identifier.
    ///     name: The name of the version tag to delete.
    ///
    /// Returns:
    ///     str: Confirmation message.
    #[tokio_wrap::sync]
    pub fn version_tag_delete<'py>(
        &self,
        dataset_id: Bound<'py, PyAny>,
        name: &str,
    ) -> Result<String, Error> {
        let dataset_id: DatasetID = dataset_id.try_into()?;
        Ok(self.0.version_tag_delete(dataset_id.0, name).await?)
    }

    /// Restore a dataset to a specific version tag.
    ///
    /// Args:
    ///     dataset_id: The dataset identifier.
    ///     name: The name of the version tag to restore to.
    ///
    /// Returns:
    ///     RestoreResult: Result of the restore operation.
    #[tokio_wrap::sync]
    pub fn version_tag_restore<'py>(
        &self,
        dataset_id: Bound<'py, PyAny>,
        name: &str,
    ) -> Result<RestoreResult, Error> {
        let dataset_id: DatasetID = dataset_id.try_into()?;
        Ok(RestoreResult(
            self.0.version_tag_restore(dataset_id.0, name).await?,
        ))
    }

    /// Get the changelog for a dataset between two versions.
    ///
    /// Args:
    ///     dataset_id: The dataset identifier.
    ///     from_version: Optional starting version tag name.
    ///     to_version: Optional ending version tag name.
    ///     entity_types: Optional filter for entity types.
    ///     limit: Optional limit on the number of entries.
    ///     continue_token: Optional continuation token for pagination.
    ///
    /// Returns:
    ///     ChangelogResponse: Paginated changelog entries.
    #[pyo3(signature = (dataset_id, from_version = None, to_version = None, entity_types = None, limit = None, continue_token = None))]
    #[tokio_wrap::sync]
    pub fn version_changelog<'py>(
        &self,
        dataset_id: Bound<'py, PyAny>,
        from_version: Option<&str>,
        to_version: Option<&str>,
        entity_types: Option<Vec<String>>,
        limit: Option<u64>,
        continue_token: Option<&str>,
    ) -> Result<ChangelogResponse, Error> {
        let dataset_id: DatasetID = dataset_id.try_into()?;
        Ok(ChangelogResponse(
            self.0
                .version_changelog(
                    dataset_id.0,
                    from_version,
                    to_version,
                    entity_types.as_deref(),
                    limit,
                    continue_token,
                )
                .await?,
        ))
    }

    /// Get the count of changelog entries between two versions.
    ///
    /// Args:
    ///     dataset_id: The dataset identifier.
    ///     from_version: Optional starting version tag name.
    ///     to_version: Optional ending version tag name.
    ///     entity_types: Optional filter for entity types.
    ///
    /// Returns:
    ///     int: The number of changelog entries.
    #[pyo3(signature = (dataset_id, from_version = None, to_version = None, entity_types = None))]
    #[tokio_wrap::sync]
    pub fn version_changelog_count<'py>(
        &self,
        dataset_id: Bound<'py, PyAny>,
        from_version: Option<&str>,
        to_version: Option<&str>,
        entity_types: Option<Vec<String>>,
    ) -> Result<u64, Error> {
        let dataset_id: DatasetID = dataset_id.try_into()?;
        Ok(self
            .0
            .version_changelog_count(
                dataset_id.0,
                from_version,
                to_version,
                entity_types.as_deref(),
            )
            .await?)
    }

    /// Get the current version information for a dataset.
    ///
    /// Args:
    ///     dataset_id: The dataset identifier.
    ///
    /// Returns:
    ///     VersionCurrentResponse: Current version state.
    #[tokio_wrap::sync]
    pub fn version_current<'py>(
        &self,
        dataset_id: Bound<'py, PyAny>,
    ) -> Result<VersionCurrentResponse, Error> {
        let dataset_id: DatasetID = dataset_id.try_into()?;
        Ok(VersionCurrentResponse(
            self.0.version_current(dataset_id.0).await?,
        ))
    }

    /// Get the version summary for a dataset.
    ///
    /// Args:
    ///     dataset_id: The dataset identifier.
    ///
    /// Returns:
    ///     DatasetSummary: Summary metrics for the dataset.
    #[tokio_wrap::sync]
    pub fn version_summary<'py>(
        &self,
        dataset_id: Bound<'py, PyAny>,
    ) -> Result<DatasetSummary, Error> {
        let dataset_id: DatasetID = dataset_id.try_into()?;
        Ok(DatasetSummary(self.0.version_summary(dataset_id.0).await?))
    }

    /// Recalculate the version summary for a dataset.
    ///
    /// Args:
    ///     dataset_id: The dataset identifier.
    ///
    /// Returns:
    ///     DatasetSummary: Recalculated summary metrics.
    #[tokio_wrap::sync]
    pub fn version_summary_recalculate<'py>(
        &self,
        dataset_id: Bound<'py, PyAny>,
    ) -> Result<DatasetSummary, Error> {
        let dataset_id: DatasetID = dataset_id.try_into()?;
        Ok(DatasetSummary(
            self.0.version_summary_recalculate(dataset_id.0).await?,
        ))
    }

    #[tokio_wrap::sync]
    #[pyo3(signature = (project_id, name = None))]
    pub fn experiments<'py>(
        &self,
        project_id: Bound<'py, PyAny>,
        name: Option<&str>,
    ) -> Result<Vec<Experiment>, Error> {
        let project_id: ProjectID = project_id.try_into()?;
        let client_arc = Arc::new(self.0.clone());
        Ok(self
            .0
            .experiments(project_id.0, name)
            .await?
            .into_iter()
            .map(|e| Experiment::with_client(e, Arc::clone(&client_arc)))
            .collect())
    }

    #[tokio_wrap::sync]
    pub fn experiment<'py>(&self, experiment_id: Bound<'py, PyAny>) -> Result<Experiment, Error> {
        let experiment_id: ExperimentID = experiment_id.try_into()?;
        let inner = self.0.experiment(experiment_id.0).await?;
        Ok(Experiment::with_client(inner, Arc::new(self.0.clone())))
    }

    #[tokio_wrap::sync]
    pub fn training_session<'py>(
        &self,
        training_session_id: Bound<'py, PyAny>,
    ) -> Result<TrainingSession, Error> {
        let training_session_id: TrainingSessionID = training_session_id.try_into()?;
        let inner = self.0.training_session(training_session_id.0).await?;
        Ok(TrainingSession::with_client(
            inner,
            Arc::new(self.0.clone()),
        ))
    }

    #[tokio_wrap::sync]
    #[pyo3(signature = (experiment_id, name = None))]
    pub fn training_sessions<'py>(
        &self,
        experiment_id: Bound<'py, PyAny>,
        name: Option<&str>,
    ) -> Result<Vec<TrainingSession>, Error> {
        let experiment_id: ExperimentID = experiment_id.try_into()?;
        let client_arc = Arc::new(self.0.clone());
        Ok(self
            .0
            .training_sessions(experiment_id.0, name)
            .await?
            .into_iter()
            .map(|t| TrainingSession::with_client(t, Arc::clone(&client_arc)))
            .collect())
    }

    #[tokio_wrap::sync]
    pub fn validation_sessions<'py>(
        &self,
        project_id: Bound<'py, PyAny>,
    ) -> Result<Vec<ValidationSession>, Error> {
        let project_id: ProjectID = project_id.try_into()?;
        let client_arc = Arc::new(self.0.clone());
        Ok(self
            .0
            .validation_sessions(project_id.0)
            .await?
            .into_iter()
            .map(|v| ValidationSession::with_client(v, Arc::clone(&client_arc)))
            .collect())
    }

    #[tokio_wrap::sync]
    pub fn validation_session<'py>(
        &self,
        session_id: Bound<'py, PyAny>,
    ) -> Result<ValidationSession, Error> {
        let session_id: ValidationSessionID = session_id.try_into()?;
        let inner = self.0.validation_session(session_id.0).await?;
        Ok(ValidationSession::with_client(
            inner,
            Arc::new(self.0.clone()),
        ))
    }

    /// Create a new validation session (Studio `cloud.server.start`).
    ///
    /// Pass ``is_local=True`` for a user-managed session: the session
    /// row is created and data uploads / downloads work normally, but
    /// no EC2 instance is provisioned and no automated validator
    /// pipeline runs. That is the mode the test fixtures use — the
    /// caller is responsible for cleanup via
    /// :py:meth:`delete_validation_sessions`.
    #[tokio_wrap::sync]
    #[pyo3(signature = (
        project_id,
        name,
        training_session_id,
        model_file,
        val_type,
        params = HashMap::new(),
        is_local = false,
        is_kubernetes = false,
        description = None,
        dataset_id = None,
        annotation_set_id = None,
        snapshot_id = None,
    ))]
    #[allow(clippy::too_many_arguments)]
    pub fn start_validation_session<'py>(
        &self,
        project_id: Bound<'py, PyAny>,
        name: &str,
        training_session_id: Bound<'py, PyAny>,
        model_file: &str,
        val_type: &str,
        params: HashMap<String, Bound<'py, PyAny>>,
        is_local: bool,
        is_kubernetes: bool,
        description: Option<&str>,
        dataset_id: Option<Bound<'py, PyAny>>,
        annotation_set_id: Option<Bound<'py, PyAny>>,
        snapshot_id: Option<Bound<'py, PyAny>>,
    ) -> Result<NewValidationSession, Error> {
        let project_id: ProjectID = project_id.try_into()?;
        let training_session_id: TrainingSessionID = training_session_id.try_into()?;
        let dataset_id = match dataset_id {
            Some(v) => Some(DatasetID::try_from(v)?.0),
            None => None,
        };
        let annotation_set_id = match annotation_set_id {
            Some(v) => Some(AnnotationSetID::try_from(v)?.0),
            None => None,
        };
        let snapshot_id = match snapshot_id {
            Some(v) => Some(SnapshotID::try_from(v)?.0),
            None => None,
        };
        let mut params_map = HashMap::<String, edgefirst_client::Parameter>::new();
        for (key, value) in params {
            let value: Parameter = value.try_into()?;
            params_map.insert(key, value.into());
        }
        let req = edgefirst_client::StartValidationRequest {
            project_id: project_id.0,
            name: name.to_string(),
            training_session_id: training_session_id.0,
            model_file: model_file.to_string(),
            val_type: val_type.to_string(),
            params: params_map,
            is_local,
            is_kubernetes,
            description: description.map(|s| s.to_string()),
            dataset_id,
            annotation_set_id,
            snapshot_id,
        };
        let inner = self.0.start_validation_session(req).await?;
        Ok(NewValidationSession { inner })
    }

    /// Delete one or more validation sessions (Studio
    /// ``validate.session.delete``).
    ///
    /// Accepts a list of ids in any of the forms ``TaskUID`` accepts
    /// (``ValidationSessionID``, ``int``, or ``"v-…"`` string). Used in
    /// integration-test teardown to remove sessions previously created
    /// via :py:meth:`start_validation_session`.
    #[tokio_wrap::sync]
    pub fn delete_validation_sessions<'py>(
        &self,
        session_ids: Vec<Bound<'py, PyAny>>,
    ) -> Result<(), Error> {
        let mut ids = Vec::with_capacity(session_ids.len());
        for v in session_ids {
            let id: ValidationSessionID = v.try_into()?;
            ids.push(id.0);
        }
        Ok(self.0.delete_validation_sessions(&ids).await?)
    }

    /// Delete one or more training sessions (Studio
    /// ``trainer.session.delete``).
    ///
    /// **The server cascades this delete**: validation sessions attached
    /// to the deleted training sessions are removed as well, along with
    /// artifacts and checkpoints. The reverse is not true — deleting a
    /// validation session never affects its parent training session.
    #[tokio_wrap::sync]
    pub fn delete_training_sessions<'py>(
        &self,
        session_ids: Vec<Bound<'py, PyAny>>,
    ) -> Result<(), Error> {
        let mut ids = Vec::with_capacity(session_ids.len());
        for v in session_ids {
            let id: TrainingSessionID = v.try_into()?;
            ids.push(id.0);
        }
        Ok(self.0.delete_training_sessions(&ids).await?)
    }

    /// Update the name and/or description of a training session,
    /// returning the refreshed session. Fields left as ``None`` are not
    /// modified; at least one must be provided.
    #[tokio_wrap::sync]
    #[pyo3(signature = (session_id, name = None, description = None))]
    pub fn update_training_session<'py>(
        &self,
        session_id: Bound<'py, PyAny>,
        name: Option<&str>,
        description: Option<&str>,
    ) -> Result<TrainingSession, Error> {
        let session_id: TrainingSessionID = session_id.try_into()?;
        let inner = self
            .0
            .update_training_session(session_id.0, name, description)
            .await?;
        Ok(TrainingSession::with_client(
            inner,
            Arc::new(self.0.clone()),
        ))
    }

    /// Update the name and/or description of a validation session,
    /// returning the refreshed session. Fields left as ``None`` are not
    /// modified; at least one must be provided.
    #[tokio_wrap::sync]
    #[pyo3(signature = (session_id, name = None, description = None))]
    pub fn update_validation_session<'py>(
        &self,
        session_id: Bound<'py, PyAny>,
        name: Option<&str>,
        description: Option<&str>,
    ) -> Result<ValidationSession, Error> {
        let session_id: ValidationSessionID = session_id.try_into()?;
        let inner = self
            .0
            .update_validation_session(session_id.0, name, description)
            .await?;
        Ok(ValidationSession::with_client(
            inner,
            Arc::new(self.0.clone()),
        ))
    }

    /// List the trainer types available on the server.
    ///
    /// Deprecated: use :py:meth:`apps` and :py:meth:`app`.
    #[allow(deprecated)]
    #[tokio_wrap::sync]
    pub fn trainer_schemas(&self, py: Python<'_>) -> Result<Vec<TrainerSchemaInfo>, Error> {
        warn_deprecated(
            py,
            "trainer_schemas is deprecated; use Client.apps / Client.app",
        )?;
        Ok(self
            .0
            .trainer_schemas()
            .await?
            .into_iter()
            .map(TrainerSchemaInfo)
            .collect())
    }

    /// Fetch the parameter schema for a specific trainer type.
    ///
    /// Deprecated: use :py:meth:`app` and ``App.schema.parameters()``.
    #[allow(deprecated)]
    #[tokio_wrap::sync]
    pub fn trainer_schema(
        &self,
        py: Python<'_>,
        schema_type: &str,
    ) -> Result<Vec<SchemaField>, Error> {
        warn_deprecated(
            py,
            "trainer_schema is deprecated; use Client.apps / Client.app",
        )?;
        Ok(self
            .0
            .trainer_schema(schema_type)
            .await?
            .into_iter()
            .map(SchemaField)
            .collect())
    }

    /// List Studio apps, optionally restricted to one app type such as
    /// ``"trainer"``.
    #[pyo3(signature = (app_type = None))]
    #[tokio_wrap::sync]
    pub fn apps(&self, app_type: Option<&str>) -> Result<Vec<App>, Error> {
        Ok(self.0.apps(app_type).await?.into_iter().map(App).collect())
    }

    /// Fetch an app by exact name or short name. A short name such as
    /// ``"ultralytics"`` resolves to the unique trainer app whose name ends
    /// with ``-ultralytics``. Raises if no app or several apps match.
    #[tokio_wrap::sync]
    pub fn app(&self, name: &str) -> Result<App, Error> {
        Ok(App(self.0.app(name).await?))
    }

    /// List the validator schemas available on the server. Each schema
    /// carries its parameter field descriptors inline.
    #[tokio_wrap::sync]
    pub fn validator_schemas(&self) -> Result<Vec<ValidatorSchema>, Error> {
        Ok(self
            .0
            .validator_schemas()
            .await?
            .into_iter()
            .map(ValidatorSchema)
            .collect())
    }

    /// Launch a new training session.
    ///
    /// Studio runs the session on its cloud runner by default, the same
    /// route the web UI uses, with ``trainer_type`` naming the app to run
    /// (see :py:meth:`apps`). The session trains on a single dataset using
    /// group-based train/validation splits; ``train_group`` /
    /// ``val_group`` default to the dataset's standard ``train`` / ``val``
    /// groups.
    ///
    /// Pass ``is_local=True`` for a user-managed session: Studio records
    /// the session but schedules nothing; the caller runs the training
    /// loop and uploads artifacts and metrics. Cleanup is via
    /// :py:meth:`delete_training_sessions`.
    ///
    /// ``tag_name`` defaults to the dataset's latest version tag, or the
    /// dataset's current state when it has no tags. ``""`` selects the
    /// current state explicitly.
    ///
    /// ``params`` is a dict of dotted parameter path to value, e.g.
    /// ``{"trainer.train.epochs": 100}``, with Python scalars or strings
    /// as values. A Studio-managed launch checks them against the app's
    /// schema and fills unset parameters with its defaults;
    /// :py:meth:`app` lists the paths an app accepts. A user-managed
    /// launch only nests the dotted paths into objects.
    /// ``weights_artifact`` names the artifact to load from
    /// ``weights_session``.
    ///
    /// Returns as soon as the session is launched. Poll the returned
    /// ``task_id`` with :py:meth:`task_info` for status and per-stage
    /// progress.
    ///
    /// Raises ``ParameterValidationError`` (a ``ValueError``) before
    /// anything is submitted, listing every problem in its ``issues``
    /// attribute: malformed or conflicting ``params`` paths and, for a
    /// Studio-managed launch, invalid parameters and failed Studio checks
    /// of the experiment, project, dataset, annotation set, groups, tag
    /// and weights. Raises ``ValueError`` if ``is_kubernetes=True``, which
    /// no Studio server implements, or if the ``trainer_type`` of a
    /// Studio-managed launch matches no app or several apps.
    #[tokio_wrap::sync]
    #[pyo3(signature = (
        project_id,
        name,
        experiment_id,
        trainer_type,
        dataset_id,
        annotation_set_id,
        params = HashMap::new(),
        tag_name = None,
        train_group = None,
        val_group = None,
        session_name = None,
        session_description = None,
        weights_session = None,
        is_local = false,
        is_kubernetes = false,
        weights_artifact = None,
    ))]
    #[allow(clippy::too_many_arguments)]
    pub fn start_training_session<'py>(
        &self,
        project_id: Bound<'py, PyAny>,
        name: &str,
        experiment_id: Bound<'py, PyAny>,
        trainer_type: &str,
        dataset_id: Bound<'py, PyAny>,
        annotation_set_id: Bound<'py, PyAny>,
        params: HashMap<String, Bound<'py, PyAny>>,
        tag_name: Option<&str>,
        train_group: Option<&str>,
        val_group: Option<&str>,
        session_name: Option<&str>,
        session_description: Option<&str>,
        weights_session: Option<Bound<'py, PyAny>>,
        is_local: bool,
        is_kubernetes: bool,
        weights_artifact: Option<&str>,
    ) -> Result<NewTrainingSession, Error> {
        let req = training_request(
            project_id,
            name,
            experiment_id,
            trainer_type,
            dataset_id,
            annotation_set_id,
            params,
            tag_name,
            train_group,
            val_group,
            session_name,
            session_description,
            weights_session,
            is_local,
            is_kubernetes,
            weights_artifact,
        )?;
        let inner = self
            .0
            .start_training_session(req)
            .await
            .map_err(invalid_as_value_error)?;
        Ok(NewTrainingSession { inner })
    }

    /// Validate a training launch and return the exact request it would
    /// submit, without launching anything.
    ///
    /// Takes the same arguments as :py:meth:`start_training_session`,
    /// runs the same checks and raises the same ``ParameterValidationError``
    /// and ``ValueError``.
    #[tokio_wrap::sync]
    #[pyo3(signature = (
        project_id,
        name,
        experiment_id,
        trainer_type,
        dataset_id,
        annotation_set_id,
        params = HashMap::new(),
        tag_name = None,
        train_group = None,
        val_group = None,
        session_name = None,
        session_description = None,
        weights_session = None,
        is_local = false,
        is_kubernetes = false,
        weights_artifact = None,
    ))]
    #[allow(clippy::too_many_arguments)]
    pub fn preview_training_session<'py>(
        &self,
        project_id: Bound<'py, PyAny>,
        name: &str,
        experiment_id: Bound<'py, PyAny>,
        trainer_type: &str,
        dataset_id: Bound<'py, PyAny>,
        annotation_set_id: Bound<'py, PyAny>,
        params: HashMap<String, Bound<'py, PyAny>>,
        tag_name: Option<&str>,
        train_group: Option<&str>,
        val_group: Option<&str>,
        session_name: Option<&str>,
        session_description: Option<&str>,
        weights_session: Option<Bound<'py, PyAny>>,
        is_local: bool,
        is_kubernetes: bool,
        weights_artifact: Option<&str>,
    ) -> Result<TrainingLaunchPlan, Error> {
        let req = training_request(
            project_id,
            name,
            experiment_id,
            trainer_type,
            dataset_id,
            annotation_set_id,
            params,
            tag_name,
            train_group,
            val_group,
            session_name,
            session_description,
            weights_session,
            is_local,
            is_kubernetes,
            weights_artifact,
        )?;
        Ok(TrainingLaunchPlan(
            self.0
                .preview_training_session(&req)
                .await
                .map_err(invalid_as_value_error)?,
        ))
    }

    #[tokio_wrap::sync]
    pub fn snapshots(&self) -> Result<Vec<Snapshot>, Error> {
        let client_arc = Arc::new(self.0.clone());
        Ok(self
            .0
            .snapshots(None)
            .await?
            .into_iter()
            .map(|s| Snapshot::with_client(s, Arc::clone(&client_arc)))
            .collect())
    }

    #[tokio_wrap::sync]
    pub fn snapshot<'py>(&self, snapshot_id: Bound<'py, PyAny>) -> Result<Snapshot, Error> {
        let snapshot_id: SnapshotID = snapshot_id.try_into()?;
        let inner = self.0.snapshot(snapshot_id.0).await?;
        Ok(Snapshot::with_client(inner, Arc::new(self.0.clone())))
    }

    #[tokio_wrap::sync]
    pub fn delete_snapshot<'py>(&self, snapshot_id: Bound<'py, PyAny>) -> Result<(), Error> {
        let snapshot_id: SnapshotID = snapshot_id.try_into()?;
        Ok(self.0.delete_snapshot(snapshot_id.0).await?)
    }

    /// Create a new snapshot from an MCAP file or EdgeFirst Dataset directory.
    ///
    /// # Arguments
    ///
    /// * `path` - Local path to an MCAP file or directory containing EdgeFirst Dataset Format files
    /// * `progress` - Optional progress callback. Called with `(current, total)` bytes or
    ///   `(current, total, status)` (v2.8.0+)
    ///
    /// # Returns
    ///
    /// Returns the created `Snapshot` object.
    #[pyo3(signature = (path, progress = None))]
    pub fn create_snapshot(
        &self,
        path: &str,
        progress: Option<Py<PyAny>>,
    ) -> Result<Snapshot, Error> {
        let path = path.to_string();
        match progress {
            Some(progress) => {
                let (tx, mut rx) = mpsc::channel(1);
                let client = Client(self.0.clone());
                let task = std::thread::spawn(move || client.create_snapshot_sync(&path, Some(tx)));
                while let Some(status) = rx.blocking_recv() {
                    if let Some(cb_err) = Python::attach(|py| -> Option<pyo3::PyErr> {
                        match progress
                            .call1(py, (status.current, status.total, status.status.clone()))
                        {
                            Ok(_) => None,
                            Err(e) if e.is_instance_of::<pyo3::exceptions::PyTypeError>(py) => {
                                let _ = progress.call1(py, (status.current, status.total));
                                None
                            }
                            Err(e) => Some(e),
                        }
                    }) {
                        drop(rx);
                        let _ = task.join();
                        return Err(Error::from(cb_err));
                    }
                }
                Ok(Snapshot::with_client(
                    task.join()
                        .map_err(|_| {
                            edgefirst_client::Error::from(std::io::Error::other(
                                "create_snapshot worker thread panicked",
                            ))
                        })
                        .flatten()?,
                    Arc::new(self.0.clone()),
                ))
            }
            None => Ok(Snapshot::with_client(
                self.create_snapshot_sync(&path, None)?,
                Arc::new(self.0.clone()),
            )),
        }
    }

    /// Create a snapshot directly from EdgeFirst Dataset Format files.
    ///
    /// Uploads an Arrow annotations file and a ZIP media archive as a new snapshot.
    /// Faster than `create_snapshot` when you already have EDF files.
    ///
    /// # Arguments
    ///
    /// * `arrow_path` - Local path to the `.arrow` annotations file
    /// * `zip_path` - Local path to the `.zip` media archive
    /// * `description` - Optional snapshot description (defaults to Arrow file stem)
    /// * `progress` - Optional progress callback with `(current, total)` bytes or `(current, total, status)`
    #[pyo3(signature = (arrow_path, zip_path, description = None, progress = None))]
    pub fn create_snapshot_edgefirst_format(
        &self,
        arrow_path: &str,
        zip_path: &str,
        description: Option<&str>,
        progress: Option<Py<PyAny>>,
    ) -> Result<Snapshot, Error> {
        let arrow_path = arrow_path.to_string();
        let zip_path = zip_path.to_string();
        let description = description.map(|s| s.to_string());
        match progress {
            Some(progress) => {
                let (tx, mut rx) = mpsc::channel(1);
                let client = Client(self.0.clone());
                let task = std::thread::spawn(move || {
                    client.create_snapshot_edgefirst_format_sync(
                        &arrow_path,
                        &zip_path,
                        description.as_deref(),
                        Some(tx),
                    )
                });
                while let Some(status) = rx.blocking_recv() {
                    if let Some(cb_err) = Python::attach(|py| -> Option<pyo3::PyErr> {
                        match progress
                            .call1(py, (status.current, status.total, status.status.clone()))
                        {
                            Ok(_) => None,
                            Err(e) if e.is_instance_of::<pyo3::exceptions::PyTypeError>(py) => {
                                let _ = progress.call1(py, (status.current, status.total));
                                None
                            }
                            Err(e) => Some(e),
                        }
                    }) {
                        drop(rx);
                        let _ = task.join();
                        return Err(Error::from(cb_err));
                    }
                }
                Ok(Snapshot::with_client(
                    task.join()
                        .map_err(|_| {
                            edgefirst_client::Error::from(std::io::Error::other(
                                "create_snapshot_edgefirst_format worker thread panicked",
                            ))
                        })
                        .flatten()?,
                    Arc::new(self.0.clone()),
                ))
            }
            None => Ok(Snapshot::with_client(
                self.create_snapshot_edgefirst_format_sync(
                    &arrow_path,
                    &zip_path,
                    description.as_deref(),
                    None,
                )?,
                Arc::new(self.0.clone()),
            )),
        }
    }

    /// Download a snapshot from EdgeFirst Studio to local storage.
    ///
    /// # Arguments
    ///
    /// * `snapshot_id` - The snapshot ID to download
    /// * `output` - Local directory path to save the downloaded files
    /// * `progress` - Optional progress callback. Called with `(current, total)` bytes or
    ///   `(current, total, status)` (v2.8.0+)
    #[pyo3(signature = (snapshot_id, output, progress = None))]
    pub fn download_snapshot<'py>(
        &self,
        snapshot_id: Bound<'py, PyAny>,
        output: &str,
        progress: Option<Py<PyAny>>,
    ) -> Result<(), Error> {
        let snapshot_id: SnapshotID = snapshot_id.try_into()?;
        let output = std::path::PathBuf::from(output);
        match progress {
            Some(progress) => {
                let (tx, mut rx) = mpsc::channel(1);
                let client = Client(self.0.clone());
                let task = std::thread::spawn(move || {
                    client.download_snapshot_sync(snapshot_id, output, Some(tx))
                });
                while let Some(status) = rx.blocking_recv() {
                    if let Some(cb_err) = Python::attach(|py| -> Option<pyo3::PyErr> {
                        match progress
                            .call1(py, (status.current, status.total, status.status.clone()))
                        {
                            Ok(_) => None,
                            Err(e) if e.is_instance_of::<pyo3::exceptions::PyTypeError>(py) => {
                                let _ = progress.call1(py, (status.current, status.total));
                                None
                            }
                            Err(e) => Some(e),
                        }
                    }) {
                        drop(rx);
                        let _ = task.join();
                        return Err(Error::from(cb_err));
                    }
                }
                Ok(task
                    .join()
                    .map_err(|_| {
                        edgefirst_client::Error::from(std::io::Error::other(
                            "download_snapshot worker thread panicked",
                        ))
                    })
                    .flatten()?)
            }
            None => Ok(self.download_snapshot_sync(snapshot_id, output, None)?),
        }
    }

    /// Restore a snapshot (an MCAP file or an EdgeFirst Dataset) into a
    /// dataset of the project.
    ///
    /// The restore runs as a background task: this call starts it and
    /// returns the destination and the task ID; follow the task with
    /// :meth:`Client.task_info`. For an MCAP snapshot the import can
    /// auto-annotate the samples with the COCO model (AGTG) or with a
    /// training session's ONNX model, generate depth maps, and select the
    /// topic kinds, driving topic and FPS.
    ///
    /// The arguments up to ``dataset_description`` keep their positions; the
    /// others are keyword-only. Studio servers before 4.7.2 ignore
    /// ``topics``, ``preferred_topic``, ``model_session`` and
    /// ``model_artifact``.
    ///
    /// Args:
    ///     project_id (ProjectUID): The project to restore into.
    ///     snapshot_id (SnapshotUID): The snapshot to restore.
    ///     topics: Topic kinds to import: ``camera_jpeg``, ``camera_h264``,
    ///         ``radar_pcd``, ``radar_cube``, ``lidar_pcd``,
    ///         ``lidar_depth_map``, ``lidar_reflect_map``, ``pose``,
    ///         ``location``. None or empty imports every kind. A kind is not
    ///         an MCAP topic path.
    ///     autolabel: COCO class labels to auto-annotate. None or empty
    ///         imports the annotations stored in the snapshot.
    ///     autodepth: Whether to generate depth maps (Maivin/Raivin cameras
    ///         only).
    ///     dataset_name: Name for a new dataset. None or empty names it
    ///         after the snapshot file. A non-empty name cannot be combined
    ///         with ``dataset_id``.
    ///     dataset_description: Description for a new dataset. None or empty
    ///         uses the server's default. A non-empty description cannot be
    ///         combined with ``dataset_id``.
    ///     dataset_id: Existing dataset to import into (default: a new
    ///         dataset).
    ///     annotation_set_id: Annotation set of ``dataset_id`` to import into
    ///         (default: a new annotation set named "annotations"). Requires
    ///         ``dataset_id``.
    ///     preferred_topic: MCAP topic path that drives the output, one sample
    ///         per kept message, for example ``"/camera/h264"``. None or empty
    ///         picks the H.264 topic, then the JPEG topic, then the topic with
    ///         the most messages. The restore task fails with
    ///         ``PreferredTopicNotFound`` if the topic is not in the MCAP.
    ///     fps: Frames per second to import. None or 0 imports at the FPS
    ///         recorded in the MCAP; Studio servers before 4.7.2 import at 1
    ///         FPS unless an FPS above 0 is given.
    ///     model_session: Training session whose ONNX model auto-annotates
    ///         the import. Requires ``model_artifact``; cannot be combined
    ///         with ``autolabel``.
    ///     model_artifact: ONNX artifact of ``model_session``, for example
    ///         ``"model.fp32.onnx"``. Requires ``model_session``.
    ///
    /// Returns:
    ///     :class:`SnapshotRestoreResult` with the destination dataset,
    ///     annotation set and restore task.
    ///
    /// Raises:
    ///     ValueError: For a malformed ID, an empty COCO label or model
    ///         artifact, an empty entry or a topic path in ``topics``, a
    ///         negative ``fps``, an annotation set that is not in
    ///         ``dataset_id``, or a combination of options described above
    ///         as not allowed. No restore is requested.
    ///     TypeError: For an ID that is not a str, an int or an ID object.
    ///     RuntimeError: If the server rejects the restore, for example when
    ///         the snapshot does not exist.
    ///
    /// Example:
    ///     >>> client = Client()
    ///     >>> result = client.restore_snapshot(
    ///     ...     "p-1",
    ///     ...     "ss-abc123",
    ///     ...     autolabel=["person", "car"],
    ///     ...     autodepth=True,
    ///     ...     dataset_name="Highway Dataset",
    ///     ...     dataset_description="Collected on I-95",
    ///     ... )
    ///     >>> print(result.dataset_id, result.task_id)
    ///     >>> result = client.restore_snapshot(
    ///     ...     "p-1",
    ///     ...     "ss-abc123",
    ///     ...     dataset_id="ds-12",
    ///     ...     annotation_set_id="as-34",
    ///     ...     model_session="t-56",
    ///     ...     model_artifact="model.fp32.onnx",
    ///     ...     fps=2,
    ///     ... )
    #[pyo3(signature = (
        project_id,
        snapshot_id,
        topics=None,
        autolabel=None,
        autodepth=false,
        dataset_name=None,
        dataset_description=None,
        *,
        dataset_id=None,
        annotation_set_id=None,
        preferred_topic=None,
        fps=None,
        model_session=None,
        model_artifact=None,
    ))]
    #[allow(clippy::too_many_arguments)]
    #[tokio_wrap::sync]
    pub fn restore_snapshot<'py>(
        &self,
        project_id: Bound<'py, PyAny>,
        snapshot_id: Bound<'py, PyAny>,
        topics: Option<Vec<String>>,
        autolabel: Option<Vec<String>>,
        autodepth: bool,
        dataset_name: Option<String>,
        dataset_description: Option<String>,
        dataset_id: Option<Bound<'py, PyAny>>,
        annotation_set_id: Option<Bound<'py, PyAny>>,
        preferred_topic: Option<String>,
        fps: Option<i64>,
        model_session: Option<Bound<'py, PyAny>>,
        model_artifact: Option<String>,
    ) -> Result<SnapshotRestoreResult, Error> {
        let project_id = id_arg("project_id", &project_id, |id: ProjectID| id.0)?;
        let snapshot_id = id_arg("snapshot_id", &snapshot_id, |id: SnapshotID| id.0)?;
        let options = restore_options(RestoreArgs {
            topics,
            autolabel,
            autodepth,
            dataset_name,
            dataset_description,
            dataset_id,
            annotation_set_id,
            preferred_topic,
            fps,
            model_session,
            model_artifact,
        })?;
        Ok(SnapshotRestoreResult(
            self.0
                .restore_snapshot(project_id, snapshot_id, &options)
                .await
                .map_err(invalid_as_value_error)?,
        ))
    }

    /// Create a snapshot from an existing dataset on the server.
    ///
    /// Triggers server-side snapshot generation which exports the dataset's
    /// images and annotations into a downloadable EdgeFirst Dataset Format.
    ///
    /// Args:
    ///     dataset_id: The dataset ID to create snapshot from (DatasetID or
    ///         string like "ds-xxx").
    ///     description: Description for the created snapshot.
    ///     annotation_set_id: Optional annotation set ID. If not provided,
    ///         uses the "annotations" set or first available.
    ///
    /// Returns:
    ///     SnapshotFromDatasetResult containing the snapshot ID and task ID.
    ///
    /// Example:
    ///     >>> result = client.create_snapshot_from_dataset(
    ///     ...     "ds-12345", "My Dataset Backup"
    ///     ... )
    ///     >>> print(f"Created snapshot: {result.id}")
    ///     >>> if result.task_id:
    ///     ...     client.task(result.task_id, monitor=True)
    #[pyo3(signature = (dataset_id, description, annotation_set_id = None))]
    #[tokio_wrap::sync]
    pub fn create_snapshot_from_dataset<'py>(
        &self,
        dataset_id: Bound<'py, PyAny>,
        description: &str,
        annotation_set_id: Option<Bound<'py, PyAny>>,
    ) -> Result<SnapshotFromDatasetResult, Error> {
        let dataset_id: DatasetID = dataset_id.try_into()?;
        let annotation_set_id: Option<AnnotationSetID> =
            annotation_set_id.map(|a| a.try_into()).transpose()?;
        Ok(SnapshotFromDatasetResult(
            self.0
                .create_snapshot_from_dataset(
                    dataset_id.0,
                    description,
                    annotation_set_id.map(|a| a.0),
                )
                .await?,
        ))
    }

    #[tokio_wrap::sync]
    pub fn artifacts<'py>(
        &self,
        training_session_id: Bound<'py, PyAny>,
    ) -> Result<Vec<Artifact>, Error> {
        let training_session_id: TrainingSessionID = training_session_id.try_into()?;
        Ok(self
            .0
            .artifacts(training_session_id.0)
            .await?
            .into_iter()
            .map(Artifact)
            .collect())
    }

    /// Download a training artifact (exported model) to a local file.
    ///
    /// Args:
    ///     training_session_id: ID of the training session
    ///     modelname: Name of the model artifact to download
    ///     filename: Optional local filename (defaults to modelname)
    ///     progress: Optional callback for download progress. Supports two
    ///         signatures:
    ///         - `callback(current, total)` - basic progress (backwards
    ///           compatible)
    ///         - `callback(current, total, status)` - with status message
    ///           (v2.8.0+)
    ///
    /// Progress:
    ///     Reports progress with status=None as file data is received. Progress
    ///     unit is bytes downloaded. Total is determined from the HTTP
    ///     Content-Length header (may be 0 if server doesn't provide it).
    #[pyo3(signature = (training_session_id, modelname, filename = None, progress = None))]
    pub fn download_artifact<'py>(
        &self,
        training_session_id: Bound<'py, PyAny>,
        modelname: &str,
        filename: Option<PathBuf>,
        progress: Option<Py<PyAny>>,
    ) -> Result<(), Error> {
        let training_session_id: TrainingSessionID = training_session_id.try_into()?;
        match progress {
            Some(progress) => {
                let (tx, rx) = mpsc::channel(1);

                let client = Client(self.0.clone());
                let modelname = modelname.to_string();

                let task = std::thread::spawn(move || {
                    client.download_artifact_sync(
                        training_session_id,
                        &modelname,
                        filename,
                        Some(tx),
                    )
                });

                Ok(forward_progress(&progress, rx, task)?)
            }
            None => {
                Ok(self.download_artifact_sync(training_session_id, modelname, filename, None)?)
            }
        }
    }

    /// Download a training checkpoint to a local file.
    ///
    /// Args:
    ///     training_session_id: ID of the training session
    ///     checkpoint: Name of the checkpoint to download
    ///     filename: Optional local filename (defaults to checkpoint name)
    ///     progress: Optional callback for download progress. Supports two
    ///         signatures:
    ///         - `callback(current, total)` - basic progress (backwards
    ///           compatible)
    ///         - `callback(current, total, status)` - with status message
    ///           (v2.8.0+)
    ///
    /// Progress:
    ///     Reports progress with status=None as file data is received. Progress
    ///     unit is bytes downloaded. Total is determined from the HTTP
    ///     Content-Length header (may be 0 if server doesn't provide it).
    #[pyo3(signature = (training_session_id, checkpoint, filename = None, progress = None))]
    pub fn download_checkpoint<'py>(
        &self,
        training_session_id: Bound<'py, PyAny>,
        checkpoint: &str,
        filename: Option<PathBuf>,
        progress: Option<Py<PyAny>>,
    ) -> Result<(), Error> {
        let training_session_id: TrainingSessionID = training_session_id.try_into()?;
        match progress {
            Some(progress) => {
                let (tx, rx) = mpsc::channel(1);

                let client = Client(self.0.clone());
                let checkpoint = checkpoint.to_string();

                let task = std::thread::spawn(move || {
                    client.download_checkpoint_sync(
                        training_session_id,
                        &checkpoint,
                        filename,
                        Some(tx),
                    )
                });

                Ok(forward_progress(&progress, rx, task)?)
            }
            None => Ok(self.download_checkpoint_sync(
                training_session_id,
                checkpoint,
                filename,
                None,
            )?),
        }
    }

    /// Get the list of known tasks for the current user.  If name is provided
    /// then only tasks containing this name will be returned.  The task list
    /// has basic information about each task, for detailed information use
    /// the `task_info` method with the ID of the desired task.
    #[tokio_wrap::sync]
    #[pyo3(signature = (name = None, workflow = None, status = None, manager = None))]
    pub fn tasks(
        &self,
        name: Option<&str>,
        workflow: Option<&str>,
        status: Option<&str>,
        manager: Option<&str>,
    ) -> Result<Vec<Task>, Error> {
        Ok(self
            .0
            .tasks(name, workflow, status, manager)
            .await?
            .into_iter()
            .map(Task)
            .collect())
    }

    /// Get the information about a specific task.
    #[tokio_wrap::sync]
    pub fn task_info<'py>(&self, task_id: Bound<'py, PyAny>) -> Result<TaskInfo, Error> {
        let task_id: TaskID = task_id.try_into()?;
        Ok(TaskInfo(self.0.task_info(task_id.0).await?))
    }

    /// Updates the tasks status.
    #[tokio_wrap::sync]
    pub fn task_status(&self, task_id: TaskID, status: &str) -> Result<Task, Error> {
        Ok(Task(self.0.task_status(task_id.0, status).await?))
    }

    /// Configures the task stages.  Stages are used to show various steps
    /// in the task execution process.
    #[tokio_wrap::sync]
    pub fn set_stages(&self, task_id: TaskID, stages: Vec<(String, String)>) -> Result<(), Error> {
        let stages: Vec<(&str, &str)> = stages
            .iter()
            .map(|(a, b)| (a.as_str(), b.as_str()))
            .collect();
        self.0.set_stages(task_id.0, &stages).await?;
        Ok(())
    }

    /// Updates the stage for the given task.  This is used to show progress
    /// information to the user.
    #[tokio_wrap::sync]
    pub fn update_stage(
        &self,
        task_id: TaskID,
        stage: &str,
        status: &str,
        message: &str,
        percentage: u8,
    ) -> Result<(), Error> {
        self.0
            .update_stage(task_id.0, stage, status, message, percentage)
            .await?;
        Ok(())
    }

    /// Launch a job (app run) on EdgeFirst Studio.
    ///
    /// Args:
    ///     app_name: The app code to run (e.g. ``"edgefirst-validator"``).
    ///     job_name: A user-supplied label for this job run.
    ///     env: Optional environment variables to pass to the job.
    ///     data: Optional data parameters for the job (arbitrary JSON via
    ///         `Parameter`).
    ///
    /// Returns:
    ///     Job: The full job record returned by the server (BK_BATCH wrapper),
    ///     including AWS Batch job ID, state, and the linked task ID.
    ///     Call ``.task_id()`` on the result to obtain a `TaskID` for use with
    ///     ``client.task_info(task_id)``.
    ///
    /// Raises:
    ///     RuntimeError: If the server rejects the request.
    #[tokio_wrap::sync]
    #[pyo3(signature = (app_name, job_name, env=None, data=None))]
    pub fn job_run(
        &self,
        app_name: &str,
        job_name: &str,
        env: Option<std::collections::HashMap<String, String>>,
        data: Option<std::collections::HashMap<String, Parameter>>,
    ) -> Result<Job, Error> {
        let env = env.unwrap_or_default();
        let data: std::collections::HashMap<String, edgefirst_client::Parameter> = data
            .unwrap_or_default()
            .into_iter()
            .map(|(k, v)| (k, v.into()))
            .collect();
        Ok(Job(self.0.job_run(app_name, job_name, env, data).await?))
    }

    /// List job (app-run) entries visible to the authenticated user.
    ///
    /// Args:
    ///     name: Optional substring filter applied client-side against each
    ///         job's ``job_name``.
    ///
    /// Returns:
    ///     List[Job]: Jobs visible to the current user.
    ///
    /// Raises:
    ///     RuntimeError: If the server returns an error.
    #[tokio_wrap::sync]
    #[pyo3(signature = (name=None))]
    pub fn jobs(&self, name: Option<&str>) -> Result<Vec<Job>, Error> {
        Ok(self.0.jobs(name).await?.into_iter().map(Job).collect())
    }

    /// Request that a running job task be stopped.
    ///
    /// Args:
    ///     task_id: The task ID of the job to stop (from ``job_run`` or
    ///         ``jobs``).
    ///
    /// Raises:
    ///     RuntimeError: If the server rejects the request.
    #[tokio_wrap::sync]
    pub fn job_stop<'py>(&self, task_id: Bound<'py, PyAny>) -> Result<(), Error> {
        let task_id: TaskID = task_id.try_into()?;
        Ok(self.0.job_stop(task_id.0).await?)
    }
}

impl Client {
    #[tokio_wrap::sync]
    fn annotations_sync<'py>(
        &self,
        annotation_set_id: AnnotationSetID,
        groups: &[String],
        annotation_types: &[edgefirst_client::AnnotationType],
        progress: Option<mpsc::Sender<edgefirst_client::Progress>>,
        version: Option<&str>,
    ) -> Result<Vec<edgefirst_client::Annotation>, edgefirst_client::Error> {
        self.0
            .annotations(
                annotation_set_id.0,
                groups,
                annotation_types,
                progress,
                version,
            )
            .await
    }

    #[tokio_wrap::sync]
    fn create_snapshot_sync(
        &self,
        path: &str,
        progress: Option<mpsc::Sender<edgefirst_client::Progress>>,
    ) -> Result<edgefirst_client::Snapshot, edgefirst_client::Error> {
        self.0.create_snapshot(path, progress).await
    }

    #[tokio_wrap::sync]
    fn create_snapshot_edgefirst_format_sync(
        &self,
        arrow_path: &str,
        zip_path: &str,
        description: Option<&str>,
        progress: Option<mpsc::Sender<edgefirst_client::Progress>>,
    ) -> Result<edgefirst_client::Snapshot, edgefirst_client::Error> {
        self.0
            .create_snapshot_edgefirst_format(arrow_path, zip_path, description, progress)
            .await
    }

    #[tokio_wrap::sync]
    fn download_snapshot_sync(
        &self,
        snapshot_id: SnapshotID,
        output: std::path::PathBuf,
        progress: Option<mpsc::Sender<edgefirst_client::Progress>>,
    ) -> Result<(), edgefirst_client::Error> {
        self.0
            .download_snapshot(snapshot_id.0, output, progress)
            .await
    }

    #[tokio_wrap::sync]
    fn samples_dataframe_sync<'py>(
        &self,
        dataset_id: DatasetID,
        annotation_set_id: Option<AnnotationSetID>,
        groups: &[String],
        annotation_types: &[edgefirst_client::AnnotationType],
        progress: Option<mpsc::Sender<edgefirst_client::Progress>>,
        version: Option<&str>,
    ) -> Result<PyDataFrame, edgefirst_client::Error> {
        let df = self
            .0
            .samples_dataframe(
                dataset_id.0,
                annotation_set_id.map(|x| x.0),
                groups,
                annotation_types,
                progress,
                version,
            )
            .await?;
        Ok(PyDataFrame(df))
    }

    #[tokio_wrap::sync]
    fn backfill_sample_dimensions_sync(
        &self,
        dataset_id: DatasetID,
        progress: Option<mpsc::Sender<edgefirst_client::Progress>>,
    ) -> Result<u64, edgefirst_client::Error> {
        self.0
            .backfill_sample_dimensions(dataset_id.0, progress)
            .await
    }
    #[allow(clippy::too_many_arguments)]
    #[tokio_wrap::sync]
    fn samples_sync<'py>(
        &self,
        dataset_id: DatasetID,
        annotation_set_id: Option<AnnotationSetID>,
        annotation_types: &[edgefirst_client::AnnotationType],
        groups: &[String],
        types: &[edgefirst_client::FileType],
        progress: Option<mpsc::Sender<edgefirst_client::Progress>>,
        version: Option<&str>,
    ) -> Result<Vec<edgefirst_client::Sample>, edgefirst_client::Error> {
        self.0
            .samples(
                dataset_id.0,
                annotation_set_id.map(|x| x.0),
                annotation_types,
                groups,
                types,
                progress,
                version,
            )
            .await
    }

    #[tokio_wrap::sync]
    fn sample_names_sync(
        &self,
        dataset_id: DatasetID,
        groups: Vec<String>,
        progress: Option<mpsc::Sender<edgefirst_client::Progress>>,
        version: Option<&str>,
    ) -> Result<std::collections::HashSet<String>, edgefirst_client::Error> {
        self.0
            .sample_names(dataset_id.0, &groups, progress, version)
            .await
    }

    #[tokio_wrap::sync]
    fn populate_samples_sync<'py>(
        &self,
        dataset_id: DatasetID,
        annotation_set_id: AnnotationSetID,
        samples: Vec<edgefirst_client::Sample>,
        progress: Option<mpsc::Sender<edgefirst_client::Progress>>,
    ) -> Result<Vec<edgefirst_client::SamplesPopulateResult>, edgefirst_client::Error> {
        self.0
            .populate_samples(dataset_id.0, Some(annotation_set_id.0), samples, progress)
            .await
    }

    #[tokio_wrap::sync]
    fn populate_samples_with_concurrency_sync(
        &self,
        dataset_id: DatasetID,
        annotation_set_id: Option<AnnotationSetID>,
        samples: Vec<edgefirst_client::Sample>,
        progress: Option<mpsc::Sender<edgefirst_client::Progress>>,
        concurrency: Option<usize>,
    ) -> Result<Vec<edgefirst_client::SamplesPopulateResult>, edgefirst_client::Error> {
        self.0
            .populate_samples_with_concurrency(
                dataset_id.0,
                annotation_set_id.map(|a| a.0),
                samples,
                progress,
                concurrency,
            )
            .await
    }
    #[allow(clippy::too_many_arguments)]
    #[tokio_wrap::sync]
    fn download_dataset_sync<'py>(
        &self,
        dataset_id: DatasetID,
        groups: &[String],
        types: &[edgefirst_client::FileType],
        output: PathBuf,
        flatten: bool,
        progress: Option<mpsc::Sender<edgefirst_client::Progress>>,
        version: Option<&str>,
    ) -> Result<(), edgefirst_client::Error> {
        self.0
            .download_dataset(
                dataset_id.0,
                groups,
                types,
                output,
                flatten,
                progress,
                version,
            )
            .await
    }

    #[tokio_wrap::sync]
    fn download_artifact_sync<'py>(
        &self,
        training_session_id: TrainingSessionID,
        modelname: &str,
        filename: Option<PathBuf>,
        progress: Option<mpsc::Sender<edgefirst_client::Progress>>,
    ) -> Result<(), edgefirst_client::Error> {
        self.0
            .download_artifact(training_session_id.0, modelname, filename, progress)
            .await
    }

    #[tokio_wrap::sync]
    fn download_checkpoint_sync<'py>(
        &self,
        training_session_id: TrainingSessionID,
        checkpoint: &str,
        filename: Option<PathBuf>,
        progress: Option<mpsc::Sender<edgefirst_client::Progress>>,
    ) -> Result<(), edgefirst_client::Error> {
        self.0
            .download_checkpoint(training_session_id.0, checkpoint, filename, progress)
            .await
    }
}

#[pyclass(module = "edgefirst_client")]
pub struct SampleFile(edgefirst_client::SampleFile);

#[pymethods]
impl SampleFile {
    /// Creates a new sample file with type and filename for upload.
    ///
    /// Args:
    ///     file_type: Type of the file (e.g., "image", "lidar", "depth")
    ///     filename: Path to the file to upload
    #[new]
    pub fn new(file_type: String, filename: String) -> Self {
        SampleFile(edgefirst_client::SampleFile::with_filename(
            file_type, filename,
        ))
    }

    #[getter]
    pub fn file_type(&self) -> &str {
        self.0.file_type()
    }

    #[getter]
    pub fn filename(&self) -> Option<String> {
        self.0.filename().map(str::to_string)
    }

    #[getter]
    pub fn url(&self) -> Option<String> {
        self.0.url().map(str::to_string)
    }
}

#[pyclass(module = "edgefirst_client")]
pub struct PresignedUrl(edgefirst_client::PresignedUrl);

#[pymethods]
impl PresignedUrl {
    #[getter]
    pub fn filename(&self) -> &str {
        &self.0.filename
    }

    #[getter]
    pub fn key(&self) -> &str {
        &self.0.key
    }

    #[getter]
    pub fn url(&self) -> &str {
        &self.0.url
    }
}

#[pyclass(module = "edgefirst_client")]
pub struct SamplesCountResult(edgefirst_client::SamplesCountResult);

#[pymethods]
impl SamplesCountResult {
    #[getter]
    pub fn total(&self) -> u64 {
        self.0.total
    }
}

#[pyclass(module = "edgefirst_client")]
pub struct SamplesPopulateResult(edgefirst_client::SamplesPopulateResult);

#[pymethods]
impl SamplesPopulateResult {
    #[getter]
    pub fn uuid(&self) -> &str {
        &self.0.uuid
    }

    #[getter]
    pub fn urls(&self) -> Vec<PresignedUrl> {
        self.0
            .urls
            .iter()
            .map(|u| {
                PresignedUrl(edgefirst_client::PresignedUrl {
                    filename: u.filename.clone(),
                    key: u.key.clone(),
                    url: u.url.clone(),
                })
            })
            .collect()
    }
}

#[pyclass(module = "edgefirst_client")]
pub struct Annotation(edgefirst_client::Annotation);

impl Default for Annotation {
    fn default() -> Self {
        Annotation(edgefirst_client::Annotation::new())
    }
}

#[pymethods]
impl Annotation {
    /// Creates a new empty annotation.
    #[new]
    pub fn new() -> Self {
        Annotation(edgefirst_client::Annotation::new())
    }

    /// Sets the label for this annotation.
    pub fn set_label(&mut self, label: Option<String>) {
        self.0.set_label(label);
    }

    /// Sets the object identifier for this annotation.
    pub fn set_object_id(&mut self, object_id: Option<String>) {
        self.0.set_object_id(object_id);
    }

    /// Sets the label index for this annotation.
    pub fn set_label_index(&mut self, label_index: Option<u64>) {
        self.0.set_label_index(label_index);
    }

    /// Sets the sample this annotation belongs to.
    pub fn set_sample_id(&mut self, sample_id: Option<SampleID>) {
        self.0.set_sample_id(sample_id.map(|s| s.0));
    }

    /// Sets the annotation's name (typically mirrors the parent sample's
    /// image filename).
    pub fn set_name(&mut self, name: Option<String>) {
        self.0.set_name(name);
    }

    /// Sets the sequence name this annotation's sample belongs to.
    pub fn set_sequence_name(&mut self, sequence_name: Option<String>) {
        self.0.set_sequence_name(sequence_name);
    }

    /// Sets the frame number within the annotation's sequence.
    pub fn set_frame_number(&mut self, frame_number: Option<u32>) {
        self.0.set_frame_number(frame_number);
    }

    /// Sets the category frequency label (e.g. "common", "rare") used by
    /// some dataset formats for class-balance metadata.
    pub fn set_category_frequency(&mut self, category_frequency: Option<String>) {
        self.0.set_category_frequency(category_frequency);
    }

    #[getter]
    pub fn truncation(&self) -> Option<u8> {
        self.0.truncation()
    }

    #[setter]
    pub fn set_truncation(&mut self, value: Option<u8>) {
        self.0.set_truncation(value);
    }

    #[getter]
    pub fn occlusion(&self) -> Option<u8> {
        self.0.occlusion()
    }

    #[setter]
    pub fn set_occlusion(&mut self, value: Option<u8>) {
        self.0.set_occlusion(value);
    }

    #[getter]
    pub fn tracking_id(&self) -> Option<String> {
        self.0.tracking_id().cloned()
    }

    #[setter]
    pub fn set_tracking_id(&mut self, value: Option<String>) {
        self.0.set_tracking_id(value);
    }

    /// Sets the 2D bounding box for this annotation.
    pub fn set_box2d(&mut self, box2d: Option<&Box2d>) {
        self.0.set_box2d(box2d.map(|b| b.0.clone()));
    }

    /// Sets the 3D bounding box for this annotation.
    pub fn set_box3d(&mut self, box3d: Option<&Box3d>) {
        self.0.set_box3d(box3d.map(|b| b.0.clone()));
    }

    /// Sets the polygon for this annotation.
    pub fn set_polygon(&mut self, polygon: Option<&Polygon>) {
        self.0.set_polygon(polygon.map(|p| p.0.clone()));
    }

    /// Sets the raster mask (PNG bytes) for this annotation.
    ///
    /// Validates that the bytes are a valid grayscale PNG before storing.
    ///
    /// # Errors
    ///
    /// Raises `ValueError` if the bytes are not a valid grayscale PNG.
    pub fn set_mask(&mut self, mask: Option<Vec<u8>>) -> PyResult<()> {
        let mask_data = mask
            .map(|bytes| {
                edgefirst_client::MaskData::from_png_checked(bytes).map_err(|e| {
                    pyo3::exceptions::PyValueError::new_err(format!("invalid mask PNG data: {}", e))
                })
            })
            .transpose()?;
        self.0.set_mask(mask_data);
        Ok(())
    }

    /// Sets the ignore flag (don't-care region) for this annotation.
    pub fn set_ignore(&mut self, ignore: Option<bool>) {
        self.0.set_ignore(ignore);
    }

    /// Sets the exclude flag (object outside the class set) for this annotation.
    pub fn set_exclude(&mut self, exclude: Option<bool>) {
        self.0.set_exclude(exclude);
    }

    #[setter(ignore)]
    pub fn set_ignore_property(&mut self, value: Option<bool>) {
        self.0.set_ignore(value);
    }

    #[setter(exclude)]
    pub fn set_exclude_property(&mut self, value: Option<bool>) {
        self.0.set_exclude(value);
    }

    /// True when the annotation is flagged `ignore` or `exclude`. Flagged
    /// annotations are not uploaded by `populate_samples`.
    pub fn is_flagged(&self) -> bool {
        self.0.is_flagged()
    }

    /// Deprecated alias of `set_ignore`.
    pub fn set_iscrowd(&mut self, py: Python<'_>, iscrowd: Option<bool>) -> PyResult<()> {
        warn_renamed_deprecated(py, "set_iscrowd", "set_ignore")?;
        self.0.set_ignore(iscrowd);
        Ok(())
    }

    /// Sets the 2D bounding box confidence score.
    pub fn set_box2d_score(&mut self, score: Option<f32>) {
        self.0.set_box2d_score(score);
    }

    /// Sets the 3D bounding box confidence score.
    pub fn set_box3d_score(&mut self, score: Option<f32>) {
        self.0.set_box3d_score(score);
    }

    /// Sets the polygon confidence score.
    pub fn set_polygon_score(&mut self, score: Option<f32>) {
        self.0.set_polygon_score(score);
    }

    /// Sets the mask confidence score.
    pub fn set_mask_score(&mut self, score: Option<f32>) {
        self.0.set_mask_score(score);
    }

    #[getter]
    pub fn sample_id(&self) -> Option<SampleID> {
        self.0.sample_id().map(SampleID)
    }

    #[getter]
    pub fn name(&self) -> Option<String> {
        self.0.name().cloned()
    }

    #[getter]
    pub fn group(&self) -> Option<String> {
        self.0.group().cloned()
    }

    #[getter]
    pub fn sequence_name(&self) -> Option<String> {
        self.0.sequence_name().cloned()
    }

    #[getter]
    pub fn object_id(&self) -> Option<String> {
        self.0.object_id().cloned()
    }

    #[getter]
    pub fn label(&self) -> Option<String> {
        self.0.label().cloned()
    }

    #[getter]
    pub fn label_index(&self) -> Option<u64> {
        self.0.label_index()
    }

    #[getter]
    pub fn frame_number(&self) -> Option<u32> {
        self.0.frame_number()
    }

    #[getter]
    pub fn category_frequency(&self) -> Option<String> {
        self.0.category_frequency().cloned()
    }

    #[getter]
    pub fn box2d(&self) -> Option<Box2d> {
        self.0.box2d().map(|x| Box2d(x.clone()))
    }

    #[getter]
    pub fn box3d(&self) -> Option<Box3d> {
        self.0.box3d().map(|x| Box3d(x.clone()))
    }

    #[getter]
    pub fn polygon(&self) -> Option<Polygon> {
        self.0.polygon().map(|x| Polygon(x.clone()))
    }

    /// The raster mask as raw PNG bytes, if available.
    #[getter]
    pub fn mask(&self) -> Option<Vec<u8>> {
        self.0.mask().map(|m| m.as_bytes().to_vec())
    }

    /// The `(x, y)` pixel position of the mask's top-left corner on the
    /// image, read from the PNG `oFFs` chunk. `None` when there is no mask
    /// or the mask has no pixel offset, in which case it covers the full
    /// image from the origin at its own (image or model-output) resolution.
    #[getter]
    pub fn mask_offset(&self) -> Option<(i32, i32)> {
        self.0.mask().and_then(|m| m.offset())
    }

    /// Whether this annotation is a don't-care region that loss and
    /// evaluation should mask. With a label it applies to that class only;
    /// without one it applies to every class.
    #[getter]
    pub fn ignore(&self) -> Option<bool> {
        self.0.ignore()
    }

    /// Whether this annotation is a real object outside the class set:
    /// trainers leave it out, and a detection matching it is not a false
    /// positive.
    #[getter]
    pub fn exclude(&self) -> Option<bool> {
        self.0.exclude()
    }

    /// Deprecated alias of `ignore`.
    #[getter]
    pub fn iscrowd(&self, py: Python<'_>) -> PyResult<Option<bool>> {
        warn_renamed_deprecated(py, "iscrowd", "ignore")?;
        Ok(self.0.ignore())
    }

    /// Confidence score for the 2D bounding box.
    #[getter]
    pub fn box2d_score(&self) -> Option<f32> {
        self.0.box2d_score()
    }

    /// Confidence score for the 3D bounding box.
    #[getter]
    pub fn box3d_score(&self) -> Option<f32> {
        self.0.box3d_score()
    }

    /// Confidence score for the polygon segmentation.
    #[getter]
    pub fn polygon_score(&self) -> Option<f32> {
        self.0.polygon_score()
    }

    /// Confidence score for the raster mask.
    #[getter]
    pub fn mask_score(&self) -> Option<f32> {
        self.0.mask_score()
    }
}

/// A single annotation in server wire format, for use with
/// `Client.add_annotations_bulk`.
///
/// Unlike the domain `Annotation` type (used with `populate_samples`),
/// this maps directly to the `annotation.add_bulk` RPC's expected shape
/// and requires an existing `image_id`/`annotation_set_id` — it edits an
/// already-uploaded sample rather than creating a new one.
///
/// `label_id`, `label_index`, and `label_name` are not interchangeable:
/// the server's `annotation.add_bulk` RPC only resolves the label from
/// `label_id`. Set `label_id` to a real label ID (e.g. looked up via
/// `Client.labels`) if the annotation should carry a label — passing
/// only `label_name` and/or `label_index` will silently fail to resolve
/// a label. This mirrors the CLI's `import-coco --update` path
/// (`edgefirst_client::coco::studio::update_coco_annotations`), which
/// always sets `label_id` alongside `label_name`.
#[pyclass(module = "edgefirst_client", from_py_object)]
#[derive(Clone)]
pub struct ServerAnnotation(edgefirst_client::ServerAnnotation);

#[pymethods]
impl ServerAnnotation {
    #[new]
    #[pyo3(signature = (
        annotation_type, x, y, w, h, score, image_id, annotation_set_id,
        label_id=None, label_index=None, label_name=None, polygon=None,
        object_reference=None
    ))]
    #[allow(clippy::too_many_arguments)]
    /// # Arguments
    /// * `label_id` - The label ID that the server resolves the annotation's
    ///   label from. Set this (e.g. from `Client.labels`) whenever the
    ///   annotation should carry a label.
    /// * `label_index` - Optional source-faithful label index to record
    ///   alongside `label_id`; it does not itself resolve a label.
    /// * `label_name` - Optional label name to record alongside `label_id`;
    ///   it does not itself resolve a label.
    pub fn new(
        annotation_type: String,
        x: f64,
        y: f64,
        w: f64,
        h: f64,
        score: Option<f64>,
        image_id: u64,
        annotation_set_id: u64,
        label_id: Option<u64>,
        label_index: Option<u64>,
        label_name: Option<String>,
        polygon: Option<String>,
        object_reference: Option<String>,
    ) -> Self {
        ServerAnnotation(edgefirst_client::ServerAnnotation {
            label_id,
            label_index,
            label_name,
            annotation_type,
            x,
            y,
            w,
            h,
            score,
            polygon: polygon.unwrap_or_default(),
            image_id,
            annotation_set_id,
            object_reference,
        })
    }
}

#[pyclass(module = "edgefirst_client")]
pub struct Sample {
    inner: edgefirst_client::Sample,
    client: Option<Arc<edgefirst_client::Client>>,
}

impl Sample {
    /// Create a Sample with a client reference (for new ergonomic API)
    fn with_client(inner: edgefirst_client::Sample, client: Arc<edgefirst_client::Client>) -> Self {
        Self {
            inner,
            client: Some(client),
        }
    }

    /// Create a Sample without a client reference (legacy or new samples)
    fn without_client(inner: edgefirst_client::Sample) -> Self {
        Self {
            inner,
            client: None,
        }
    }
}

impl Default for Sample {
    fn default() -> Self {
        Sample::without_client(edgefirst_client::Sample::new())
    }
}

#[pymethods]
impl Sample {
    /// Creates a new empty sample.
    #[new]
    pub fn new() -> Self {
        Sample::without_client(edgefirst_client::Sample::new())
    }

    /// Sets the image filename for this sample.
    ///
    /// `populate_samples` stores the attached image under this name. A name
    /// without an extension takes the image file's extension; a name with a
    /// different extension or a path separator is not used, and the image
    /// keeps its own file name with a warning logged.
    pub fn set_image_name(&mut self, image_name: Option<String>) {
        self.inner.image_name = image_name;
    }

    /// Sets the group for this sample (e.g., "train", "val", "test").
    pub fn set_group(&mut self, group: Option<String>) {
        self.inner.group = group;
    }

    /// Sets the sequence name for this sample. Within a dataset the name
    /// identifies the sequence: on upload, a sample whose sequence name the
    /// dataset already has joins that sequence.
    pub fn set_sequence_name(&mut self, sequence_name: Option<String>) {
        self.inner.sequence_name = sequence_name;
    }

    /// Sets the sequence UUID for this sample. When uploading, a sample with
    /// a sequence name is given the UUID of that sequence in the dataset
    /// unless this one is already a sequence of the dataset.
    pub fn set_sequence_uuid(&mut self, sequence_uuid: Option<String>) {
        self.inner.sequence_uuid = sequence_uuid;
    }

    /// Sets the sequence description for this sample.
    pub fn set_sequence_description(&mut self, sequence_description: Option<String>) {
        self.inner.sequence_description = sequence_description;
    }

    /// Sets the frame number for this sample.
    pub fn set_frame_number(&mut self, frame_number: Option<u32>) {
        self.inner.frame_number = frame_number;
    }

    /// Sets the GPS location metadata for this sample.
    pub fn set_location(&mut self, location: Option<&GpsData>) {
        let location_data = self
            .inner
            .location
            .get_or_insert(edgefirst_client::Location {
                gps: None,
                imu: None,
            });
        location_data.gps = location.map(|gps| gps.0.clone());
        if location_data.gps.is_none() && location_data.imu.is_none() {
            self.inner.location = None;
        }
    }

    /// Sets the IMU pose metadata for this sample.
    pub fn set_pose(&mut self, pose: Option<&ImuData>) {
        let location_data = self
            .inner
            .location
            .get_or_insert(edgefirst_client::Location {
                gps: None,
                imu: None,
            });
        location_data.imu = pose.map(|imu| imu.0.clone());
        if location_data.gps.is_none() && location_data.imu.is_none() {
            self.inner.location = None;
        }
    }

    /// Adds a file to this sample.
    pub fn add_file(&mut self, file: &SampleFile) {
        self.inner.files.push(file.0.clone());
    }

    /// Adds an annotation to this sample.
    pub fn add_annotation(&mut self, annotation: &Annotation) {
        self.inner.annotations.push(annotation.0.clone());
    }

    #[getter]
    pub fn id(&self) -> Option<SampleID> {
        self.inner.id().map(SampleID)
    }

    #[getter]
    pub fn uid(&self, py: Python<'_>) -> PyResult<Option<String>> {
        warn_uid_deprecated(py, "Sample")?;
        Ok(self.inner.id().map(|id| id.to_string()))
    }

    #[getter]
    pub fn name(&self) -> Option<String> {
        self.inner.name()
    }

    #[getter]
    pub fn group(&self) -> Option<String> {
        self.inner.group().cloned()
    }

    #[getter]
    pub fn sequence_name(&self) -> Option<String> {
        self.inner.sequence_name().cloned()
    }

    #[getter]
    pub fn sequence_uuid(&self) -> Option<String> {
        self.inner.sequence_uuid().cloned()
    }

    #[getter]
    pub fn sequence_description(&self) -> Option<String> {
        self.inner.sequence_description().cloned()
    }

    #[getter]
    pub fn frame_number(&self) -> Option<u32> {
        self.inner.frame_number()
    }

    #[getter]
    pub fn uuid(&self) -> Option<String> {
        self.inner.uuid().cloned()
    }

    #[getter]
    pub fn image_name(&self) -> Option<String> {
        self.inner.image_name().map(str::to_string)
    }

    #[getter]
    pub fn image_url(&self) -> Option<String> {
        self.inner.image_url().map(str::to_string)
    }

    #[getter]
    pub fn width(&self) -> Option<u32> {
        self.inner.width()
    }

    #[getter]
    pub fn height(&self) -> Option<u32> {
        self.inner.height()
    }

    #[getter]
    pub fn date(&self) -> Option<String> {
        self.inner.date().map(|d| d.to_rfc3339())
    }

    #[getter]
    pub fn source(&self) -> Option<String> {
        self.inner.source().cloned()
    }

    #[getter]
    pub fn location(&self) -> Option<GpsData> {
        self.inner
            .location()
            .and_then(|loc| loc.gps.as_ref())
            .map(|gps| GpsData(gps.clone()))
    }

    #[getter]
    pub fn pose(&self) -> Option<ImuData> {
        self.inner
            .location()
            .and_then(|loc| loc.imu.as_ref())
            .map(|imu| ImuData(imu.clone()))
    }

    #[getter]
    pub fn files(&self) -> Vec<SampleFile> {
        self.inner
            .files()
            .iter()
            .map(|f| SampleFile(f.clone()))
            .collect()
    }

    #[getter]
    pub fn annotations(&self) -> Vec<Annotation> {
        self.inner
            .annotations()
            .iter()
            .map(|x| Annotation(x.clone()))
            .collect()
    }

    /// Pipeline timing measurements (nanoseconds), if available.
    ///
    /// Returns a dict with keys ``load``, ``preprocess``, ``inference``,
    /// ``decode``, each ``Optional[int]`` in nanoseconds.
    #[getter]
    pub fn timing<'py>(&self, py: Python<'py>) -> PyResult<Option<Bound<'py, PyDict>>> {
        match &self.inner.timing {
            Some(t) => {
                let dict = PyDict::new(py);
                dict.set_item("load", t.load)?;
                dict.set_item("preprocess", t.preprocess)?;
                dict.set_item("inference", t.inference)?;
                dict.set_item("decode", t.decode)?;
                Ok(Some(dict))
            }
            None => Ok(None),
        }
    }

    /// Download sample file data.
    ///
    /// New API (v2.6.0+): `sample.download(file_type)` - uses embedded client
    /// reference Deprecated API: `sample.download(client, file_type)` -
    /// passing client explicitly
    ///
    /// Note: For downloading multiple samples, use `dataset.download()` which
    /// is far higher performance due to batch downloading.
    ///
    /// Args:
    ///     file_type_or_client: Either FileType (new API) or Client
    /// (deprecated)     file_type: FileType when using deprecated API
    ///
    /// Returns:
    ///     Optional bytes of the downloaded file content
    ///
    /// If the Sample was created without a client reference (e.g.,
    /// Sample.new()), you must use the deprecated API with a client
    /// parameter.
    #[pyo3(signature = (file_type_or_client=None, file_type=None))]
    #[tokio_wrap::sync]
    pub fn download(
        &self,
        py: Python<'_>,
        file_type_or_client: Option<&Bound<'_, PyAny>>,
        file_type: Option<FileType>,
    ) -> Result<Option<Vec<u8>>, Error> {
        // Convert FileType enum to client type
        fn convert_file_type(ft: FileType) -> Result<edgefirst_client::FileType, Error> {
            match ft {
                FileType::Image => Ok(edgefirst_client::FileType::Image),
                FileType::LidarPcd => Ok(edgefirst_client::FileType::LidarPcd),
                FileType::LidarDepth => Ok(edgefirst_client::FileType::LidarDepth),
                FileType::LidarReflect => Ok(edgefirst_client::FileType::LidarReflect),
                FileType::RadarPcd => Ok(edgefirst_client::FileType::RadarPcd),
                FileType::RadarCube => Ok(edgefirst_client::FileType::RadarCube),
                FileType::All => Err(Error::TypeError(
                    "FileType.All is not valid for single file download. Use a specific type (e.g., FileType.Image).".to_string(),
                )),
            }
        }

        // No argument: use embedded client with default FileType::Image
        if file_type_or_client.is_none() {
            let client_ref = self.client.as_ref().ok_or_else(|| {
                Error::TypeError(
                    "Sample has no client reference. Use sample.download(client) instead."
                        .to_string(),
                )
            })?;
            let ft = convert_file_type(FileType::Image)?;
            return Ok(self.inner.download(client_ref.as_ref(), ft).await?);
        }

        let first_arg = file_type_or_client.unwrap();

        // Try to extract as Client first (deprecated API)
        if let Ok(client) = first_arg.extract::<PyRef<Client>>() {
            warn_method_deprecated(py, "Sample", "download")?;
            let ft = convert_file_type(file_type.unwrap_or(FileType::Image))?;
            return Ok(self.inner.download(&client.0, ft).await?);
        }

        // Try to extract as FileType (new API)
        if let Ok(ft_enum) = first_arg.extract::<FileType>() {
            let client_ref = self.client.as_ref().ok_or_else(|| {
                Error::TypeError(
                    "Sample has no client reference. Use sample.download(client, file_type) instead."
                        .to_string(),
                )
            })?;
            let ft = convert_file_type(ft_enum)?;
            return Ok(self.inner.download(client_ref.as_ref(), ft).await?);
        }

        Err(Error::TypeError(
            "download() first argument must be a FileType or Client (deprecated)".to_string(),
        ))
    }

    /// Assign this sample to a server-side group.
    ///
    /// Groups are used to organize samples into splits such as ``"train"``,
    /// ``"val"``, and ``"test"``.  Use :meth:`Dataset.groups` to list
    /// available groups, or :meth:`Client.get_or_create_group` to create one.
    ///
    /// Requires an embedded client reference (samples returned by the client
    /// methods automatically have one).
    ///
    /// To assign many samples at once, or to unassign, use
    /// `Client.set_samples_group`.
    ///
    /// Note: This updates the group assignment on the server. To set the local
    /// in-memory group name (for building new samples), use :meth:`set_group`.
    ///
    /// Args:
    ///     group_id: Numeric group ID returned by :meth:`Client.groups` or
    ///         :meth:`Client.get_or_create_group`
    ///
    /// If the Sample was created without a client reference, use
    /// `client.set_sample_group_id(sample.id, group_id)` instead.
    #[tokio_wrap::sync]
    pub fn assign_group(&self, group_id: u64) -> Result<(), Error> {
        let client_ref = self.client.as_ref().ok_or_else(|| {
            Error::TypeError(
                "Sample has no client reference. Use client.set_sample_group_id(sample.id, group_id) instead."
                    .to_string(),
            )
        })?;
        let sample_id = self.inner.id().ok_or_else(|| {
            Error::TypeError(
                "Sample has no ID. Use client.set_sample_group_id(sample.id, group_id) instead."
                    .to_string(),
            )
        })?;
        Ok(client_ref.set_sample_group_id(sample_id, group_id).await?)
    }
}

/// Convert a `serde_json::Value` into a Python object.
fn json_value_to_py(py: Python<'_>, value: &serde_json::Value) -> PyResult<Py<PyAny>> {
    match value {
        serde_json::Value::Null => Ok(py.None()),
        serde_json::Value::Bool(b) => Ok((*b).into_pyobject(py)?.to_owned().into_any().unbind()),
        serde_json::Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                Ok(i.into_pyobject(py)?.into_any().unbind())
            } else if let Some(u) = n.as_u64() {
                Ok(u.into_pyobject(py)?.into_any().unbind())
            } else if let Some(f) = n.as_f64() {
                Ok(f.into_pyobject(py)?.into_any().unbind())
            } else {
                Ok(py.None())
            }
        }
        serde_json::Value::String(s) => Ok(s.as_str().into_pyobject(py)?.into_any().unbind()),
        serde_json::Value::Array(arr) => {
            let list = pyo3::types::PyList::empty(py);
            for item in arr {
                list.append(json_value_to_py(py, item)?)?;
            }
            Ok(list.unbind().into_any())
        }
        serde_json::Value::Object(map) => {
            let dict = PyDict::new(py);
            for (k, v) in map {
                dict.set_item(k, json_value_to_py(py, v)?)?;
            }
            Ok(dict.unbind().into_any())
        }
    }
}

// ---------------------------------------------------------------------------
// Version management wrapper types
// ---------------------------------------------------------------------------

#[pyclass(module = "edgefirst_client", from_py_object)]
#[derive(Clone, Debug)]
pub struct VersionTag(edgefirst_client::VersionTag);

#[pymethods]
impl VersionTag {
    #[getter]
    pub fn id(&self) -> u64 {
        self.0.id()
    }

    #[getter]
    pub fn dataset_id(&self) -> DatasetID {
        DatasetID(self.0.dataset_id())
    }

    #[getter]
    pub fn name(&self) -> &str {
        self.0.name()
    }

    #[getter]
    pub fn serial(&self) -> u64 {
        self.0.serial()
    }

    #[getter]
    pub fn description(&self) -> &str {
        self.0.description()
    }

    #[getter]
    pub fn created_by(&self) -> &str {
        self.0.created_by()
    }

    #[getter]
    pub fn created_at(&self) -> String {
        self.0.created_at().to_rfc3339()
    }

    #[getter]
    pub fn image_count(&self) -> u64 {
        self.0.image_count()
    }

    #[getter]
    pub fn annotation_counts(&self, py: Python<'_>) -> PyResult<Py<PyAny>> {
        let dict = PyDict::new(py);
        for (k, v) in self.0.annotation_counts() {
            dict.set_item(k, v)?;
        }
        Ok(dict.unbind().into_any())
    }

    #[getter]
    pub fn sensor_counts(&self, py: Python<'_>) -> PyResult<Py<PyAny>> {
        let dict = PyDict::new(py);
        for (k, v) in self.0.sensor_counts() {
            dict.set_item(k, v)?;
        }
        Ok(dict.unbind().into_any())
    }

    #[getter]
    pub fn label_count(&self) -> u64 {
        self.0.label_count()
    }

    #[getter]
    pub fn annotation_set_count(&self) -> u64 {
        self.0.annotation_set_count()
    }

    #[getter]
    pub fn snapshot_id(&self) -> Option<u64> {
        self.0.snapshot_id()
    }

    #[getter]
    pub fn is_current(&self) -> bool {
        self.0.is_current()
    }

    pub fn __repr__(&self) -> String {
        format!(
            "VersionTag(name='{}', serial={})",
            self.0.name(),
            self.0.serial()
        )
    }

    pub fn __str__(&self) -> String {
        format!("{}", self.0)
    }
}

#[pyclass(module = "edgefirst_client", from_py_object)]
#[derive(Clone, Debug)]
pub struct ChangelogEntry(edgefirst_client::ChangelogEntry);

#[pymethods]
impl ChangelogEntry {
    #[getter]
    pub fn id(&self) -> u64 {
        self.0.id()
    }

    #[getter]
    pub fn dataset_id(&self) -> DatasetID {
        DatasetID(self.0.dataset_id())
    }

    #[getter]
    pub fn serial(&self) -> u64 {
        self.0.serial()
    }

    #[getter]
    pub fn entity_type(&self) -> &str {
        self.0.entity_type()
    }

    #[getter]
    pub fn operation(&self) -> &str {
        self.0.operation()
    }

    #[getter]
    pub fn entity_id(&self) -> Option<u64> {
        self.0.entity_id()
    }

    #[getter]
    pub fn change_data(&self, py: Python<'_>) -> PyResult<Py<PyAny>> {
        json_value_to_py(py, self.0.change_data())
    }

    #[getter]
    pub fn username(&self) -> &str {
        self.0.username()
    }

    #[getter]
    pub fn organization_id(&self) -> u64 {
        self.0.organization_id()
    }

    #[getter]
    pub fn created_at(&self) -> String {
        self.0.created_at().to_rfc3339()
    }

    #[getter]
    pub fn message(&self) -> &str {
        self.0.message()
    }

    #[getter]
    pub fn s3_version_ids(&self, py: Python<'_>) -> PyResult<Py<PyAny>> {
        let list = pyo3::types::PyList::empty(py);
        for item in self.0.s3_version_ids() {
            list.append(json_value_to_py(py, item)?)?;
        }
        Ok(list.unbind().into_any())
    }

    pub fn __repr__(&self) -> String {
        format!(
            "ChangelogEntry(serial={}, entity_type='{}', operation='{}')",
            self.0.serial(),
            self.0.entity_type(),
            self.0.operation()
        )
    }
}

#[pyclass(module = "edgefirst_client", from_py_object)]
#[derive(Clone, Debug)]
pub struct ChangelogResponse(edgefirst_client::ChangelogResponse);

#[pymethods]
impl ChangelogResponse {
    #[getter]
    pub fn entries(&self) -> Vec<ChangelogEntry> {
        self.0.entries.iter().cloned().map(ChangelogEntry).collect()
    }

    #[getter]
    pub fn count(&self) -> u64 {
        self.0.count
    }

    #[getter]
    pub fn continue_token(&self) -> &str {
        &self.0.continue_token
    }

    #[getter]
    pub fn from_serial(&self) -> Option<u64> {
        self.0.from_serial
    }

    #[getter]
    pub fn to_serial(&self) -> Option<u64> {
        self.0.to_serial
    }

    pub fn __repr__(&self) -> String {
        format!(
            "ChangelogResponse(count={}, entries={})",
            self.0.count,
            self.0.entries.len()
        )
    }
}

#[pyclass(module = "edgefirst_client", from_py_object)]
#[derive(Clone, Debug)]
pub struct DatasetSummary(edgefirst_client::DatasetSummary);

#[pymethods]
impl DatasetSummary {
    #[getter]
    pub fn dataset_id(&self) -> DatasetID {
        DatasetID(self.0.dataset_id())
    }

    #[getter]
    pub fn current_serial(&self) -> u64 {
        self.0.current_serial()
    }

    #[getter]
    pub fn image_count(&self) -> u64 {
        self.0.image_count()
    }

    #[getter]
    pub fn annotation_counts(&self, py: Python<'_>) -> PyResult<Py<PyAny>> {
        let dict = PyDict::new(py);
        for (k, v) in self.0.annotation_counts() {
            dict.set_item(k, v)?;
        }
        Ok(dict.unbind().into_any())
    }

    #[getter]
    pub fn sensor_counts(&self, py: Python<'_>) -> PyResult<Py<PyAny>> {
        let dict = PyDict::new(py);
        for (k, v) in self.0.sensor_counts() {
            dict.set_item(k, v)?;
        }
        Ok(dict.unbind().into_any())
    }

    #[getter]
    pub fn label_count(&self) -> u64 {
        self.0.label_count()
    }

    #[getter]
    pub fn annotation_set_count(&self) -> u64 {
        self.0.annotation_set_count()
    }

    #[getter]
    pub fn last_updated(&self) -> String {
        self.0.last_updated().to_rfc3339()
    }

    pub fn __repr__(&self) -> String {
        format!(
            "DatasetSummary(dataset_id={}, current_serial={}, image_count={})",
            self.0.dataset_id(),
            self.0.current_serial(),
            self.0.image_count()
        )
    }
}

#[pyclass(module = "edgefirst_client", from_py_object)]
#[derive(Clone, Debug)]
pub struct VersionCurrentResponse(edgefirst_client::VersionCurrentResponse);

#[pymethods]
impl VersionCurrentResponse {
    #[getter]
    pub fn dataset_id(&self) -> DatasetID {
        DatasetID(self.0.dataset_id)
    }

    #[getter]
    pub fn current_serial(&self) -> u64 {
        self.0.current_serial
    }

    #[getter]
    pub fn latest_tag(&self) -> Option<VersionTag> {
        self.0.latest_tag.clone().map(VersionTag)
    }

    #[getter]
    pub fn tags(&self) -> Vec<VersionTag> {
        self.0.tags.iter().cloned().map(VersionTag).collect()
    }

    #[getter]
    pub fn summary(&self) -> Option<DatasetSummary> {
        self.0.summary.clone().map(DatasetSummary)
    }

    pub fn __repr__(&self) -> String {
        format!(
            "VersionCurrentResponse(dataset_id={}, current_serial={})",
            self.0.dataset_id, self.0.current_serial
        )
    }
}

#[pyclass(module = "edgefirst_client", from_py_object)]
#[derive(Clone, Debug)]
pub struct RestoreResult(edgefirst_client::RestoreResult);

#[pymethods]
impl RestoreResult {
    #[getter]
    pub fn success(&self) -> bool {
        self.0.success
    }

    #[getter]
    pub fn new_serial(&self) -> u64 {
        self.0.new_serial
    }

    #[getter]
    pub fn restored_from_tag(&self) -> &str {
        &self.0.restored_from.tag
    }

    #[getter]
    pub fn restored_from_serial(&self) -> u64 {
        self.0.restored_from.serial
    }

    #[getter]
    pub fn restored_counts_images(&self) -> u64 {
        self.0.restored_counts.images
    }

    #[getter]
    pub fn restored_counts_labels(&self) -> u64 {
        self.0.restored_counts.labels
    }

    #[getter]
    pub fn restored_counts_annotation_sets(&self) -> u64 {
        self.0.restored_counts.annotation_sets
    }

    #[getter]
    pub fn message(&self) -> &str {
        &self.0.message
    }

    pub fn __repr__(&self) -> String {
        format!(
            "RestoreResult(success={}, new_serial={}, restored_from='{}')",
            self.0.success, self.0.new_serial, self.0.restored_from.tag
        )
    }
}

/// Builds a training launch request from Python arguments.
#[allow(clippy::too_many_arguments)]
fn training_request<'py>(
    project_id: Bound<'py, PyAny>,
    name: &str,
    experiment_id: Bound<'py, PyAny>,
    trainer_type: &str,
    dataset_id: Bound<'py, PyAny>,
    annotation_set_id: Bound<'py, PyAny>,
    params: HashMap<String, Bound<'py, PyAny>>,
    tag_name: Option<&str>,
    train_group: Option<&str>,
    val_group: Option<&str>,
    session_name: Option<&str>,
    session_description: Option<&str>,
    weights_session: Option<Bound<'py, PyAny>>,
    is_local: bool,
    is_kubernetes: bool,
    weights_artifact: Option<&str>,
) -> Result<edgefirst_client::StartTrainingRequest, Error> {
    let project_id: ProjectID = project_id.try_into()?;
    let experiment_id: ExperimentID = experiment_id.try_into()?;
    let dataset_id: DatasetID = dataset_id.try_into()?;
    let annotation_set_id: AnnotationSetID = annotation_set_id.try_into()?;
    let weights_session = match weights_session {
        Some(v) => Some(TrainingSessionID::try_from(v)?.0),
        None => None,
    };
    let mut params_map = HashMap::<String, edgefirst_client::Parameter>::new();
    for (key, value) in params {
        let value: Parameter = value.try_into()?;
        params_map.insert(key, value.into());
    }
    Ok(edgefirst_client::StartTrainingRequest {
        project_id: project_id.0,
        name: name.to_string(),
        experiment_id: experiment_id.0,
        trainer_type: trainer_type.to_string(),
        dataset_id: dataset_id.0,
        annotation_set_id: annotation_set_id.0,
        tag_name: tag_name.map(|s| s.to_string()),
        train_group: train_group.map(|s| s.to_string()),
        val_group: val_group.map(|s| s.to_string()),
        session_name: session_name.map(|s| s.to_string()),
        session_description: session_description.map(|s| s.to_string()),
        weights_session,
        weights_artifact: weights_artifact.map(|s| s.to_string()),
        params: params_map,
        is_local,
        is_kubernetes,
    })
}

/// EdgeFirst Client Library
/// This library provides a client for the EdgeFirst API, allowing users to
/// interact with the EdgeFirst Studio Server and perform various operations
/// such as logging in, managing projects, and working with datasets and
/// snapshots.
///
/// This is the Python API binding for the EdgeFirst Client Library.  A Rust
/// library and a command-line interface are also available.  The CLI tool is
/// bundled with the Python wheel and can be called using the
/// `edgefirst-client` command.
///
/// The Python API is available as the `edgefirst_client` module.  The main
/// class is `Client`, which provides methods for interacting with the EdgeFirst
/// Studio Server.  To use the `Client` object you need to create an instance,
/// with an optional authentication token or username and password.
#[pymodule(name = "edgefirst_client")]
fn init(m: &Bound<'_, PyModule>) -> PyResult<()> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();

    // ID types
    m.add_class::<ProjectID>()?;
    m.add_class::<DatasetID>()?;
    m.add_class::<ExperimentID>()?;
    m.add_class::<OrganizationID>()?;
    m.add_class::<SampleID>()?;
    m.add_class::<AnnotationSetID>()?;
    m.add_class::<TaskID>()?;
    m.add_class::<BackgroundTaskID>()?;
    m.add_class::<TrainingSessionID>()?;
    m.add_class::<ValidationSessionID>()?;
    m.add_class::<SnapshotID>()?;
    m.add_class::<ImageId>()?;
    m.add_class::<SequenceId>()?;
    m.add_class::<AppId>()?;

    // Storage classes
    m.add_class::<FileTokenStorage>()?;
    m.add_class::<MemoryTokenStorage>()?;

    // Client
    m.add_class::<Client>()?;
    m.add_class::<Project>()?;
    m.add_class::<Experiment>()?;
    m.add_class::<TrainingSession>()?;
    m.add_class::<ValidationSession>()?;
    m.add_class::<NewValidationSession>()?;
    m.add_class::<NewTrainingSession>()?;
    m.add_class::<TrainerSchemaInfo>()?;
    m.add(
        "ParameterValidationError",
        m.py().get_type::<ParameterValidationError>(),
    )?;
    m.add_class::<App>()?;
    m.add_class::<AppSchema>()?;
    m.add_class::<AppParameter>()?;
    m.add_class::<TrainingLaunchPlan>()?;
    m.add_class::<SchemaField>()?;
    m.add_class::<SchemaOption>()?;
    m.add_class::<ValidatorSchema>()?;
    m.add_class::<Snapshot>()?;
    m.add_class::<SnapshotRestoreResult>()?;
    m.add_class::<SnapshotFromDatasetResult>()?;
    m.add_class::<AnnotationSet>()?;
    m.add_class::<Group>()?;
    m.add_class::<GroupCount>()?;
    m.add_class::<GroupSummary>()?;
    m.add_class::<SplitGroupResult>()?;
    m.add_class::<SplitReport>()?;
    m.add_class::<Tag>()?;
    m.add_class::<UsageSummary>()?;
    m.add_class::<RecycleBinItem>()?;
    m.add_class::<Label>()?;
    m.add_class::<AnnotationType>()?;
    m.add_class::<Dataset>()?;
    m.add_class::<Box2d>()?;
    m.add_class::<Box3d>()?;
    m.add_class::<Polygon>()?;
    m.add_class::<GpsData>()?;
    m.add_class::<ImuData>()?;
    m.add_class::<Sample>()?;
    m.add_class::<SampleFile>()?;
    m.add_class::<FileType>()?;
    m.add_class::<Annotation>()?;
    m.add_class::<ServerAnnotation>()?;
    m.add_class::<PresignedUrl>()?;
    m.add_class::<SamplesCountResult>()?;
    m.add_class::<SamplesPopulateResult>()?;
    m.add_class::<DatasetParams>()?;
    m.add_class::<Parameter>()?;
    m.add_class::<Task>()?;
    m.add_class::<TaskInfo>()?;
    m.add_class::<Stage>()?;
    m.add_class::<TaskDataList>()?;
    m.add_class::<Job>()?;

    // Version management types
    m.add_class::<VersionTag>()?;
    m.add_class::<ChangelogEntry>()?;
    m.add_class::<ChangelogResponse>()?;
    m.add_class::<DatasetSummary>()?;
    m.add_class::<VersionCurrentResponse>()?;
    m.add_class::<RestoreResult>()?;

    m.add_function(wrap_pyfunction!(version, m)?)?;
    m.add_function(wrap_pyfunction!(is_polars_enabled, m)?)?;
    m.add_function(wrap_pyfunction!(collect_labels_from_samples, m)?)?;
    m.add_function(wrap_pyfunction!(sequence_uuid, m)?)?;

    // COCO conversion functions (polars feature only)
    #[cfg(feature = "polars")]
    {
        m.add_function(wrap_pyfunction!(coco_to_arrow, m)?)?;
        m.add_function(wrap_pyfunction!(visdrone_to_arrow, m)?)?;
        m.add_function(wrap_pyfunction!(ade20k_to_arrow, m)?)?;
        m.add_function(wrap_pyfunction!(arrow_to_coco, m)?)?;
        m.add_function(wrap_pyfunction!(read_dataset_metadata, m)?)?;
        m.add_class::<DatasetMetadata>()?;
    }

    Ok(())
}

#[pyfunction]
pub fn version() -> String {
    env!("CARGO_PKG_VERSION").to_owned()
}

#[pyfunction]
pub fn is_polars_enabled() -> bool {
    #[cfg(feature = "polars")]
    {
        true
    }
    #[cfg(not(feature = "polars"))]
    {
        false
    }
}

/// The sequence UUID of a sequence name in a dataset.
///
/// Derived from the dataset ID and the name, so every upload of the same
/// sequence name to the same dataset joins one Studio sequence, while the
/// same name in another dataset is a different sequence. `populate_samples`
/// gives this UUID to samples whose sequence the dataset does not have yet.
///
/// Args:
///     dataset_id: The dataset, as a `DatasetID` or a `"ds-..."` string.
///     sequence_name: The sequence name.
///
/// Returns:
///     str: The sequence UUID.
///
/// Example:
///     >>> sequence_uuid("ds-1", "seqA")
///     '8882ff41-caf7-512e-b999-970290aa1bd1'
#[pyfunction]
pub fn sequence_uuid(dataset_id: Bound<'_, PyAny>, sequence_name: &str) -> Result<String, Error> {
    let dataset_id: DatasetID = dataset_id.try_into()?;
    Ok(edgefirst_client::sequence_uuid(dataset_id.0, sequence_name))
}

/// Collect parallel label name/index arrays from samples, for use with
/// `Client.add_labels(dataset_id, names, indices)`.
///
/// Annotations without a label_index contribute None at the matching
/// position. Annotations flagged `ignore` or `exclude` are skipped, matching
/// what `populate_samples` uploads. Raises an error if the same label name
/// maps to conflicting indices across the samples.
///
/// Args:
///     samples: Samples whose annotations should be scanned for labels.
///
/// Returns:
///     Tuple[List[str], List[Optional[int]]]: Parallel label names and
///         their (possibly absent) source indices.
///
/// Example:
///     >>> names, indices = collect_labels_from_samples(samples)
///     >>> client.add_labels(dataset_id, names, indices)
#[pyfunction]
pub fn collect_labels_from_samples(
    samples: Vec<PyRef<Sample>>,
) -> Result<(Vec<String>, Vec<Option<u64>>), Error> {
    let inner: Vec<edgefirst_client::Sample> = samples.iter().map(|s| s.inner.clone()).collect();
    Ok(edgefirst_client::Client::collect_labels_from_samples(
        &inner,
    )?)
}

// =============================================================================
// COCO Format Conversion Functions
// =============================================================================

/// Convert COCO dataset to EdgeFirst Arrow format.
///
/// # Arguments
/// * `coco_path` - Path to COCO annotation JSON/ZIP or a standard extracted
///   directory; directory inputs combine inferred train/val groups
/// * `output_path` - Output Arrow IPC or Parquet file path (selected by
///   extension)
/// * `include_masks` - Include segmentation masks (default: True)
/// * `group` - Optional group name for all samples (e.g., "train")
/// * `progress` - Optional callback function(current, total) for progress
/// * `images_dir` - Optional path to stage the referenced images from,
///   producing a complete offline dataset next to `output_path`
/// * `link_images` - Symlink staged images instead of copying (default:
///   False)
/// * `rle_to_polygon` - Trace RLE segmentation to polygon contours instead of
///   storing lossless 1-bit masks (default: False)
///
/// COCO `iscrowd = 1` becomes `ignore = True`; the label and index are kept.
///
/// # Returns
/// Number of EdgeFirst rows written (including unannotated image placeholders)
#[cfg(feature = "polars")]
#[pyfunction]
#[pyo3(signature = (coco_path, output_path, include_masks = true, group = None, progress = None, images_dir = None, link_images = false, rle_to_polygon = false))]
#[allow(clippy::too_many_arguments)]
pub fn coco_to_arrow(
    coco_path: PathBuf,
    output_path: PathBuf,
    include_masks: bool,
    group: Option<String>,
    progress: Option<Py<PyAny>>,
    images_dir: Option<PathBuf>,
    link_images: bool,
    rle_to_polygon: bool,
) -> Result<usize, Error> {
    use edgefirst_client::coco::CocoToArrowOptions;

    let options = CocoToArrowOptions {
        include_masks,
        group,
        images_dir,
        link_images,
        rle_to_polygon,
        ..Default::default()
    };

    match progress {
        Some(progress) => {
            let (tx, rx) = mpsc::channel::<edgefirst_client::Progress>(100);

            let task = std::thread::spawn(move || {
                coco_to_arrow_sync(&coco_path, &output_path, &options, Some(tx))
            });

            forward_progress(&progress, rx, task)
        }
        None => coco_to_arrow_sync(&coco_path, &output_path, &options, None),
    }
}

#[cfg(feature = "polars")]
#[tokio_wrap::sync]
fn coco_to_arrow_sync(
    coco_path: &PathBuf,
    output_path: &PathBuf,
    options: &edgefirst_client::coco::CocoToArrowOptions,
    progress: Option<mpsc::Sender<edgefirst_client::Progress>>,
) -> Result<usize, Error> {
    Ok(edgefirst_client::coco::coco_to_arrow(coco_path, output_path, options, progress).await?)
}

/// Convert VisDrone2019 DET and VID split directories to an EdgeFirst dataset.
///
/// # Arguments
/// * `split_dirs` - Extracted split directories (DET: annotations/ + images/,
///   VID: annotations/ + sequences/)
/// * `output_path` - Output `.arrow` or `.parquet` file
/// * `group` - Group for all samples; omit to infer from directory names
/// * `progress` - Optional callback function(current, total, status)
/// * `stage_images` - Stage images next to the output (default: False)
/// * `link_images` - Symlink instead of copy on Unix (default: False)
/// * `keep_ignored` - Keep categories 0 and 11 flagged ignore/exclude (default: False)
///
/// # Returns
/// Number of rows written, including placeholders for unannotated images
#[cfg(feature = "polars")]
#[pyfunction]
#[pyo3(signature = (split_dirs, output_path, group = None, progress = None, stage_images = false, link_images = false, keep_ignored = false))]
pub fn visdrone_to_arrow(
    split_dirs: Vec<PathBuf>,
    output_path: PathBuf,
    group: Option<String>,
    progress: Option<Py<PyAny>>,
    stage_images: bool,
    link_images: bool,
    keep_ignored: bool,
) -> Result<usize, Error> {
    use edgefirst_client::visdrone::VisDroneToArrowOptions;

    let options = VisDroneToArrowOptions {
        group,
        stage_images,
        link_images,
        keep_ignored,
        ..Default::default()
    };

    match progress {
        Some(progress) => {
            let (tx, rx) = mpsc::channel::<edgefirst_client::Progress>(100);
            let task = std::thread::spawn(move || {
                visdrone_to_arrow_sync(&split_dirs, &output_path, &options, Some(tx))
            });
            forward_progress(&progress, rx, task)
        }
        None => visdrone_to_arrow_sync(&split_dirs, &output_path, &options, None),
    }
}

#[cfg(feature = "polars")]
#[tokio_wrap::sync]
fn visdrone_to_arrow_sync(
    split_dirs: &[PathBuf],
    output_path: &PathBuf,
    options: &edgefirst_client::visdrone::VisDroneToArrowOptions,
    progress: Option<mpsc::Sender<edgefirst_client::Progress>>,
) -> Result<usize, Error> {
    Ok(
        edgefirst_client::visdrone::visdrone_to_arrow(split_dirs, output_path, options, progress)
            .await?,
    )
}

/// Convert ADE20K (ADEChallengeData2016) to an EdgeFirst dataset of
/// semantic label maps.
///
/// # Arguments
/// * `root` - Extracted ADEChallengeData2016 directory
/// * `output_path` - Output `.arrow` or `.parquet` file
/// * `group` - Convert only `"train"` or `"val"`; omit for both
/// * `progress` - Optional callback function(current, total, status)
/// * `stage_images` - Stage images next to the output (default: False)
/// * `link_images` - Symlink instead of copy on Unix (default: False)
///
/// # Returns
/// Number of rows written, one per image
#[cfg(feature = "polars")]
#[pyfunction]
#[pyo3(signature = (root, output_path, group = None, progress = None, stage_images = false, link_images = false))]
pub fn ade20k_to_arrow(
    root: PathBuf,
    output_path: PathBuf,
    group: Option<String>,
    progress: Option<Py<PyAny>>,
    stage_images: bool,
    link_images: bool,
) -> Result<usize, Error> {
    use edgefirst_client::ade20k::Ade20kToArrowOptions;

    let options = Ade20kToArrowOptions {
        group,
        stage_images,
        link_images,
        ..Default::default()
    };

    match progress {
        Some(progress) => {
            let (tx, rx) = mpsc::channel::<edgefirst_client::Progress>(100);
            let task = std::thread::spawn(move || {
                ade20k_to_arrow_sync(&root, &output_path, &options, Some(tx))
            });
            forward_progress(&progress, rx, task)
        }
        None => ade20k_to_arrow_sync(&root, &output_path, &options, None),
    }
}

/// File-level metadata of an EdgeFirst dataset file, parsed and validated.
///
/// Returned by [`read_dataset_metadata`].
#[cfg(feature = "polars")]
#[pyclass(name = "DatasetMetadata", frozen)]
pub struct DatasetMetadata(edgefirst_client::format::DatasetMetadata);

#[cfg(feature = "polars")]
#[pymethods]
impl DatasetMetadata {
    /// `schema_version`, e.g. `"2026.10"`; `None` for legacy files.
    #[getter]
    fn schema_version(&self) -> Option<String> {
        self.0.schema_version.clone()
    }

    /// Ordered class names; for class-index masks pixel value `i` is
    /// `labels[i]`.
    #[getter]
    fn labels(&self) -> Option<Vec<String>> {
        self.0.labels.clone()
    }

    /// Position in `labels` whose pixels are don't-care.
    #[getter]
    fn ignore_index(&self) -> Option<usize> {
        self.0.ignore_index
    }

    /// Meaning of raster mask pixel values: `"binary"` (default),
    /// `"class_index"`, `"confidence"`, `"sigmoid"` or `"logits"`.
    #[getter]
    fn mask_interpretation(&self) -> &'static str {
        self.0.mask_interpretation.as_str()
    }

    /// Per-label reference data keyed by label name, as Python objects.
    #[getter]
    fn category_metadata<'py>(&self, py: Python<'py>) -> PyResult<Option<Bound<'py, PyAny>>> {
        self.0
            .category_metadata
            .as_ref()
            .map(|categories| {
                let text = serde_json::to_string(categories)
                    .map_err(|e| pyo3::exceptions::PyValueError::new_err(e.to_string()))?;
                py.import("json")?.call_method1("loads", (text,))
            })
            .transpose()
    }

    /// Every other metadata key, unchanged.
    #[getter]
    fn extra(&self) -> std::collections::BTreeMap<String, String> {
        self.0.extra.clone()
    }

    fn __repr__(&self) -> String {
        format!(
            "DatasetMetadata(schema_version={:?}, labels={}, ignore_index={:?}, mask_interpretation={:?})",
            self.0.schema_version,
            self.0
                .labels
                .as_ref()
                .map_or("None".to_owned(), |l| format!("[{} names]", l.len())),
            self.0.ignore_index,
            self.0.mask_interpretation.as_str(),
        )
    }
}

/// Read and validate the file-level metadata of an EdgeFirst dataset file
/// (`.arrow`, `.ipc` or `.parquet`) without decoding its rows.
///
/// # Arguments
/// * `path` - Dataset annotation file
///
/// # Returns
/// A `DatasetMetadata`
///
/// # Raises
/// `ValueError` when the metadata is invalid, for example an
/// `ignore_index` outside `labels` or an unknown `mask_interpretation`.
#[cfg(feature = "polars")]
#[pyfunction]
pub fn read_dataset_metadata(path: PathBuf) -> PyResult<DatasetMetadata> {
    let map = edgefirst_client::format::read_dataset_metadata(&path).map_err(Error::from)?;
    edgefirst_client::format::DatasetMetadata::from_map(&map)
        .map(DatasetMetadata)
        .map_err(|e| {
            let message = match e {
                edgefirst_client::Error::InvalidParameters(m) => m,
                other => other.to_string(),
            };
            pyo3::exceptions::PyValueError::new_err(format!("{}: {message}", path.display()))
        })
}

#[cfg(feature = "polars")]
#[tokio_wrap::sync]
fn ade20k_to_arrow_sync(
    root: &std::path::Path,
    output_path: &std::path::Path,
    options: &edgefirst_client::ade20k::Ade20kToArrowOptions,
    progress: Option<mpsc::Sender<edgefirst_client::Progress>>,
) -> Result<usize, Error> {
    Ok(edgefirst_client::ade20k::ade20k_to_arrow(root, output_path, options, progress).await?)
}

/// Convert EdgeFirst Arrow format to COCO dataset.
///
/// # Arguments
/// * `arrow_path` - Path to EdgeFirst Arrow file
/// * `output_path` - Output COCO JSON file path
/// * `include_masks` - Include segmentation masks (default: True)
/// * `groups` - Filter by group names (empty list = all)
/// * `progress` - Optional callback function(current, total) for progress
///
/// COCO `iscrowd` is written from the `ignore` column (falling back to a
/// legacy `iscrowd` column). Rows flagged `exclude`, and unlabelled `ignore`
/// rows, have no COCO equivalent: they are skipped with one logged warning,
/// and `exclude` rows create no category. COCO `category_id` is taken from
/// `label_index` when present.
///
/// # Returns
/// Number of annotations converted; skipped rows are not counted
#[cfg(feature = "polars")]
#[pyfunction]
#[pyo3(signature = (arrow_path, output_path, include_masks = true, groups = vec![], progress = None))]
pub fn arrow_to_coco(
    arrow_path: PathBuf,
    output_path: PathBuf,
    include_masks: bool,
    groups: Vec<String>,
    progress: Option<Py<PyAny>>,
) -> Result<usize, Error> {
    use edgefirst_client::coco::ArrowToCocoOptions;

    let options = ArrowToCocoOptions {
        include_masks,
        groups,
        ..Default::default()
    };

    match progress {
        Some(progress) => {
            let (tx, rx) = mpsc::channel::<edgefirst_client::Progress>(100);

            let task = std::thread::spawn(move || {
                arrow_to_coco_sync(&arrow_path, &output_path, &options, Some(tx))
            });

            forward_progress(&progress, rx, task)
        }
        None => arrow_to_coco_sync(&arrow_path, &output_path, &options, None),
    }
}

#[cfg(feature = "polars")]
#[tokio_wrap::sync]
fn arrow_to_coco_sync(
    arrow_path: &PathBuf,
    output_path: &PathBuf,
    options: &edgefirst_client::coco::ArrowToCocoOptions,
    progress: Option<mpsc::Sender<edgefirst_client::Progress>>,
) -> Result<usize, Error> {
    Ok(edgefirst_client::coco::arrow_to_coco(arrow_path, output_path, options, progress).await?)
}
