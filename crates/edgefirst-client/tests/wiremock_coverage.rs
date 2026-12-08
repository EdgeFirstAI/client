// SPDX-License-Identifier: Apache-2.0
// Copyright © 2025 Au-Zone Technologies. All Rights Reserved.

//! Wiremock-backed integration tests for the DE-2565 surface.
//!
//! These tests stand up a local wiremock HTTP server, point the client at
//! it via [`Client::with_url`], and exercise the full request/response
//! cycle for the new methods without a live Studio server. The goal is
//! coverage of the wire paths that pure unit tests can't reach:
//!
//! * [`Client::rpc_download`] (binary stream, JSON file payload, JSON-RPC
//!   error envelope, HTTP 413, empty-parent guard for bare filenames)
//! * [`Client::post_multipart`] (success, HTTP 413, JSON-RPC error
//!   envelope)
//! * [`Client::job_run`] / [`Client::jobs`] / [`Client::job_stop`]
//! * [`TaskInfo::data_list`] / `upload_data` / `download_data` /
//!   `list_charts` / `get_chart` / `add_chart`
//! * [`ValidationSession::data_list`] / `upload_data` / `download_data`
//!
//! All tests are offline — they require no Studio credentials and run
//! deterministically in CI.
//!
//! Wire conventions in this client:
//!
//! * Regular JSON-RPC calls go to `POST {url}/api` with the method name
//!   in the JSON body (`{"method": "<name>", ...}`). Matched here via
//!   `body_partial_json`.
//! * Binary downloads (`Client::rpc_download`) hit the same `/api` path
//!   with the method in the body, but the response is raw bytes.
//! * Multipart uploads (`Client::post_multipart`) hit
//!   `POST {url}/api?method=<name>` with the method in the query string.
//!   Matched here via `query_param`.

use base64::Engine as _;
use edgefirst_client::{
    Annotation, AnnotationSetID, Client, DatasetID, Error, ExperimentID, FileType, GpsData,
    ImuData, Location, Parameter, ProjectID, RecycleBinItemID, RestoreAnnotations,
    RestoreDestination, Sample, SampleDimensionUpdate, SampleFile, SampleID, SampleSelection,
    SnapshotID, SnapshotRestoreOptions, SplitScope, SplitTarget, TaskID, TrainingSessionID,
    ValidationSessionID,
};
use serde_json::json;
use serial_test::serial;
use std::sync::atomic::{AtomicUsize, Ordering};
use wiremock::matchers::{body_json, body_partial_json, method, path, query_param};
use wiremock::{Mock, MockServer, Request, Respond, ResponseTemplate};

// ---------------------------------------------------------------------------
// Test helpers
// ---------------------------------------------------------------------------

fn b64(bytes: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD_NO_PAD.encode(bytes)
}

/// Build a minimal JWT carrying `server="test"` and a far-future `exp`,
/// so the client treats it as valid and never tries to renew during a
/// test. The signature is opaque — the client never verifies it.
fn fake_jwt() -> String {
    let header = b64(b"{\"alg\":\"none\",\"typ\":\"JWT\"}");
    // exp = 2_000_000_000 → 2033-05-18. Well past the test deadline.
    let payload = b64(b"{\"server\":\"test\",\"exp\":2000000000}");
    let signature = b64(b"signature");
    format!("{header}.{payload}.{signature}")
}

/// Build a Client pointed at `mock_url`, pre-seeded with a fake JWT so
/// `rpc()` skips the auth-renewal path. Token storage is in-memory.
fn client_for(mock_url: &str) -> Client {
    Client::new()
        .expect("Client::new")
        .with_memory_storage()
        .with_token(&fake_jwt())
        .expect("with_token")
        .with_url(mock_url)
        .expect("with_url")
}

/// Standard JSON-RPC envelope. The Studio RpcResponse type deserializes
/// `id` as a `String`, so the mock must serialize it that way.
fn rpc_result(result: serde_json::Value) -> serde_json::Value {
    json!({ "jsonrpc": "2.0", "id": "0", "result": result })
}

/// Standard JSON-RPC error envelope.
fn rpc_error(code: i32, message: &str) -> serde_json::Value {
    json!({
        "jsonrpc": "2.0",
        "id": "0",
        "error": { "code": code, "message": message }
    })
}

/// Match a JSON-RPC body whose `method` field is exactly `m`.
fn rpc_method_body(m: &str) -> wiremock::matchers::BodyPartialJsonMatcher {
    body_partial_json(json!({ "method": m }))
}

// ---------------------------------------------------------------------------
// Mock setup for the auxiliary `task.info` / `val.get` round-trips used
// to obtain a TaskInfo / ValidationSession before exercising the real
// method under test.
// ---------------------------------------------------------------------------

async fn mock_task_info(server: &MockServer, id: u64) -> edgefirst_client::TaskInfo {
    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("task.get"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!({
            "id": id,
            "type": "edgefirst-validator:2.10.0",
            "task_description": "wiremock test task",
            "status": "running",
        }))))
        .mount(server)
        .await;
    let client = client_for(&server.uri());
    client
        .task_info(TaskID::from(id))
        .await
        .expect("task_info via mock")
}

#[tokio::test]
async fn task_info_exposes_failure_message_and_errors() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("task.get"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!({
            "id": 0x42,
            "type": "importer",
            "status": "error",
            "message": "Failed to import dataset",
            "error_messages": ["first error", "second error"],
        }))))
        .mount(&server)
        .await;

    let task = client_for(&server.uri())
        .task_info(TaskID::from(0x42u64))
        .await
        .expect("task_info");
    assert_eq!(task.message(), Some("Failed to import dataset"));
    assert_eq!(task.error_messages(), ["first error", "second error"]);

    // The fields are optional and null-able on the wire.
    let server = MockServer::start().await;
    let task = mock_task_info(&server, 0x43).await;
    assert!(task.message().is_none());
    assert!(task.error_messages().is_empty());
}

async fn mock_validation_session(
    server: &MockServer,
    id: u64,
) -> edgefirst_client::ValidationSession {
    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("validate.session.get"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!({
            "id": id,
            "experiment_id": 1,
            "training_session_id": 2,
            "dataset_id": 3,
            // Wire-rename: ValidationSession.annotation_set_id is serialized
            // as gt_annotation_set_id (matches server schema).
            "gt_annotation_set_id": 4,
            "description": "wiremock test session",
            // The session embeds the model `params` object (validator
            // params live under .model_params.validation) and the
            // underlying docker task — both required by the deserializer.
            "params": {
                "model_params": { "validation": {} },
                "validate_params": { "model": "wiremock-model" }
            },
            "docker_task": {
                "id": id,
                "name": "wiremock-task",
                "type": "edgefirst-validator:2.10.0",
                "status": "running",
                "manage_type": null,
                "instance_type": "wiremock",
                "date": "2026-05-15T00:00:00Z"
            }
        }))))
        .mount(server)
        .await;
    let client = client_for(&server.uri());
    client
        .validation_session(ValidationSessionID::from(id))
        .await
        .expect("validation_session via mock")
}

// ---------------------------------------------------------------------------
// rpc_download
// ---------------------------------------------------------------------------

#[tokio::test]
async fn rpc_download_streams_binary_body_to_disk() {
    let server = MockServer::start().await;
    let payload: &[u8] = b"\x00\x01\x02 binary blob \xff\xfe\xfd";

    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("task.data.download"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_bytes(payload.to_vec())
                .insert_header("content-type", "application/octet-stream"),
        )
        .mount(&server)
        .await;

    let task = mock_task_info(&server, 0x42).await;
    let client = client_for(&server.uri());

    let tmp = tempfile::NamedTempFile::new().unwrap();
    task.download_data(&client, "blob.bin", None, tmp.path(), None)
        .await
        .expect("binary download");
    assert_eq!(tokio::fs::read(tmp.path()).await.unwrap(), payload);
}

#[tokio::test]
async fn rpc_download_persists_json_artifact_when_not_an_envelope() {
    // A legit JSON metrics file with a `Content-Type: application/json` —
    // must NOT be misread as a JSON-RPC error envelope, even though it has
    // a free-form `error` field.
    let server = MockServer::start().await;
    let body = json!({
        "metric": "loss",
        "value": 0.42,
        "error": { "code": "ENV_NOT_FOUND", "message": "ignored" }
    });

    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("task.data.download"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(body.clone())
                .insert_header("content-type", "application/json"),
        )
        .mount(&server)
        .await;

    let task = mock_task_info(&server, 0x42).await;
    let client = client_for(&server.uri());

    let tmp = tempfile::NamedTempFile::new().unwrap();
    task.download_data(&client, "metrics.json", None, tmp.path(), None)
        .await
        .expect("json artifact download");

    let on_disk: serde_json::Value =
        serde_json::from_slice(&tokio::fs::read(tmp.path()).await.unwrap()).unwrap();
    assert_eq!(on_disk, body);
}

#[tokio::test]
async fn rpc_download_decodes_jsonrpc_error_envelope_into_typed_error() {
    let server = MockServer::start().await;

    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("task.data.download"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(rpc_error(101, "Cannot find task with id 0x42"))
                .insert_header("content-type", "application/json"),
        )
        .mount(&server)
        .await;

    let task = mock_task_info(&server, 0x42).await;
    let client = client_for(&server.uri());

    let tmp = tempfile::NamedTempFile::new().unwrap();
    let err = task
        .download_data(&client, "any.bin", None, tmp.path(), None)
        .await
        .expect_err("envelope should surface as typed TaskNotFound");
    assert!(
        matches!(err, Error::TaskNotFound(_)),
        "expected TaskNotFound, got {err:?}"
    );
}

#[tokio::test]
async fn rpc_download_maps_http_413_to_payload_too_large() {
    let server = MockServer::start().await;

    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("task.data.download"))
        .respond_with(ResponseTemplate::new(413).set_body_string("request too large"))
        .mount(&server)
        .await;

    let task = mock_task_info(&server, 0x42).await;
    let client = client_for(&server.uri());

    let tmp = tempfile::NamedTempFile::new().unwrap();
    let err = task
        .download_data(&client, "any.bin", None, tmp.path(), None)
        .await
        .expect_err("HTTP 413 should map to PayloadTooLarge");
    assert!(
        matches!(err, Error::PayloadTooLarge { .. }),
        "expected PayloadTooLarge, got {err:?}"
    );
}

/// RAII guard around `std::env::set_current_dir`.
///
/// CWD is process-global, so the `Drop` impl restores it even on panic.
/// Combined with `#[serial]` on the surrounding test, no other test
/// observes a mid-flight CWD.
struct CwdGuard {
    original: std::path::PathBuf,
}

impl CwdGuard {
    fn enter(new_cwd: &std::path::Path) -> std::io::Result<Self> {
        let original = std::env::current_dir()?;
        std::env::set_current_dir(new_cwd)?;
        Ok(Self { original })
    }
}

impl Drop for CwdGuard {
    fn drop(&mut self) {
        // Best-effort restore — if this fails, the process is already in
        // a weird state and `expect` would just trip a double-panic.
        let _ = std::env::set_current_dir(&self.original);
    }
}

// `#[serial]` (single-threaded) is mandatory: CWD is process-wide, so
// running this in parallel with other tests would race their file-path
// assertions or fixture lookups. The `CwdGuard` restores CWD on drop so
// a panic mid-test still leaves the process clean for the next test.
#[tokio::test]
#[serial]
async fn rpc_download_accepts_bare_filename_without_dirname() {
    // Regression: `Path::parent` for "metrics.bin" returns `Some("")`, and
    // `create_dir_all("")` errors. The guard should let the bare filename
    // land in the current directory.
    let server = MockServer::start().await;

    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("task.data.download"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_bytes(b"hello".to_vec())
                .insert_header("content-type", "application/octet-stream"),
        )
        .mount(&server)
        .await;

    let task = mock_task_info(&server, 0x42).await;
    let client = client_for(&server.uri());

    let tmp_dir = tempfile::tempdir().unwrap();
    let bare = tmp_dir.path().join("metrics.bin");
    let _cwd = CwdGuard::enter(tmp_dir.path()).expect("enter tempdir");
    task.download_data(
        &client,
        "any.bin",
        None,
        std::path::Path::new("metrics.bin"),
        None,
    )
    .await
    .expect("bare filename download");
    assert_eq!(tokio::fs::read(&bare).await.unwrap(), b"hello");
    // `_cwd` drops here and restores CWD even if the assertions panic.
}

#[tokio::test]
async fn rpc_download_emits_completion_progress_for_json_path() {
    let server = MockServer::start().await;
    let body = json!({ "ok": true });

    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("task.data.download"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(body.clone())
                .insert_header("content-type", "application/json"),
        )
        .mount(&server)
        .await;

    let task = mock_task_info(&server, 0x42).await;
    let client = client_for(&server.uri());

    let (tx, mut rx) = tokio::sync::mpsc::channel(8);
    let tmp = tempfile::NamedTempFile::new().unwrap();
    task.download_data(&client, "metrics.json", None, tmp.path(), Some(tx))
        .await
        .expect("json download with progress");

    let mut last = None;
    while let Some(p) = rx.recv().await {
        last = Some(p);
    }
    let p = last.expect("at least one progress event");
    assert!(p.total > 0, "expected total > 0, got {}", p.total);
    assert_eq!(
        p.current, p.total,
        "completion progress should have current == total"
    );
}

// ---------------------------------------------------------------------------
// post_multipart — exercised via TaskInfo::upload_data and
// ValidationSession::upload_data.
// ---------------------------------------------------------------------------

#[tokio::test]
async fn post_multipart_uploads_file_and_returns_ok() {
    let server = MockServer::start().await;

    Mock::given(method("POST"))
        .and(path("/api"))
        .and(query_param("method", "task.data.upload"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!({
            "message": "ok",
            "path": "/uploads/1.bin",
            "size": 16,
        }))))
        .mount(&server)
        .await;

    let task = mock_task_info(&server, 0x42).await;
    let client = client_for(&server.uri());

    let tmp = tempfile::NamedTempFile::new().unwrap();
    tokio::fs::write(tmp.path(), b"hello multipart!")
        .await
        .unwrap();

    task.upload_data(&client, tmp.path(), Some("predictions"), None)
        .await
        .expect("multipart upload");
}

#[tokio::test]
async fn post_multipart_maps_http_413_to_payload_too_large() {
    let server = MockServer::start().await;

    Mock::given(method("POST"))
        .and(path("/api"))
        .and(query_param("method", "val.data.upload"))
        .respond_with(ResponseTemplate::new(413).set_body_string("too big"))
        .mount(&server)
        .await;

    let session = mock_validation_session(&server, 2707).await;
    let client = client_for(&server.uri());

    let tmp = tempfile::NamedTempFile::new().unwrap();
    tokio::fs::write(tmp.path(), b"payload").await.unwrap();

    let err = session
        .upload_data(
            &client,
            &[("result.bin".to_string(), tmp.path().to_path_buf())],
            None,
            None,
        )
        .await
        .expect_err("413 should map");
    assert!(
        matches!(err, Error::PayloadTooLarge { .. }),
        "expected PayloadTooLarge, got {err:?}"
    );
}

#[tokio::test]
async fn post_multipart_surfaces_jsonrpc_error_envelope() {
    let server = MockServer::start().await;

    Mock::given(method("POST"))
        .and(path("/api"))
        .and(query_param("method", "task.data.upload"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_error(403, "forbidden")))
        .mount(&server)
        .await;

    let task = mock_task_info(&server, 0x42).await;
    let client = client_for(&server.uri());

    let tmp = tempfile::NamedTempFile::new().unwrap();
    tokio::fs::write(tmp.path(), b"x").await.unwrap();

    let err = task
        .upload_data(&client, tmp.path(), None, None)
        .await
        .expect_err("403 envelope should map");
    assert!(
        matches!(err, Error::PermissionDenied(_)),
        "expected PermissionDenied, got {err:?}"
    );
}

#[tokio::test]
async fn upload_data_emits_terminal_progress_event() {
    let server = MockServer::start().await;

    Mock::given(method("POST"))
        .and(path("/api"))
        .and(query_param("method", "task.data.upload"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!({
            "message": "ok",
            "path": "/",
            "size": 0,
        }))))
        .mount(&server)
        .await;

    let task = mock_task_info(&server, 0x42).await;
    let client = client_for(&server.uri());

    let tmp = tempfile::NamedTempFile::new().unwrap();
    let body = b"completion event probe payload";
    tokio::fs::write(tmp.path(), body).await.unwrap();

    let (tx, mut rx) = tokio::sync::mpsc::channel(8);
    task.upload_data(&client, tmp.path(), None, Some(tx))
        .await
        .expect("upload");

    let mut last = None;
    while let Some(p) = rx.recv().await {
        last = Some(p);
    }
    let p = last.expect("terminal progress must fire");
    assert_eq!(p.current, body.len());
    assert_eq!(p.total, body.len());
}

// ---------------------------------------------------------------------------
// job_run / jobs / job_stop
// ---------------------------------------------------------------------------

#[tokio::test]
async fn job_run_returns_full_job_record_from_bk_batch_shape() {
    let server = MockServer::start().await;

    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("job.run"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!({
            "code": "edgefirst-validator:2.10.0",
            "title": "EdgeFirst Validator",
            "job_name": "smoke",
            "job_id": "aws-batch-xyz",
            "state": "SUBMITTED",
            "task_id": 0x1234,
        }))))
        .mount(&server)
        .await;

    let client = client_for(&server.uri());
    let job = client
        .job_run(
            "edgefirst-validator",
            "smoke",
            std::collections::HashMap::new(),
            std::collections::HashMap::new(),
        )
        .await
        .expect("job.run");
    assert_eq!(job.code, "edgefirst-validator:2.10.0");
    assert_eq!(job.task_id, 0x1234);
    assert_eq!(job.task_id().value(), 0x1234);
}

#[tokio::test]
async fn job_run_surfaces_permission_denied() {
    let server = MockServer::start().await;

    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("job.run"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_error(403, "no access")))
        .mount(&server)
        .await;

    let client = client_for(&server.uri());
    let err = client
        .job_run(
            "edgefirst-validator",
            "smoke",
            std::collections::HashMap::new(),
            std::collections::HashMap::new(),
        )
        .await
        .expect_err("403 maps");
    assert!(matches!(err, Error::PermissionDenied(_)));
}

#[tokio::test]
async fn jobs_returns_vec_of_job() {
    let server = MockServer::start().await;

    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("job.list"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!([
            { "code": "a", "task_id": 1, "state": "RUNNING" },
            { "code": "b", "task_id": 2, "state": "SUCCEEDED" }
        ]))))
        .mount(&server)
        .await;

    let client = client_for(&server.uri());
    let jobs = client.jobs(None).await.expect("job.list");
    assert_eq!(jobs.len(), 2);
    assert_eq!(jobs[0].task_id, 1);
}

#[tokio::test]
async fn jobs_substring_filter_is_client_side() {
    let server = MockServer::start().await;

    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("job.list"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!([
            { "code": "a", "task_id": 1, "state": "RUNNING", "job_name": "alpha-run" },
            { "code": "b", "task_id": 2, "state": "SUCCEEDED", "job_name": "beta-run" }
        ]))))
        .mount(&server)
        .await;

    let client = client_for(&server.uri());
    let filtered = client.jobs(Some("alpha")).await.expect("filtered job.list");
    assert_eq!(filtered.len(), 1);
    assert_eq!(filtered[0].job_name, "alpha-run");
}

#[tokio::test]
async fn job_stop_maps_typed_errors() {
    let server = MockServer::start().await;

    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("job.stop"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_error(101, "Cannot find task")))
        .mount(&server)
        .await;

    let client = client_for(&server.uri());
    let err = client
        .job_stop(TaskID::from(0xdeadu64))
        .await
        .expect_err("101 maps");
    assert!(matches!(err, Error::TaskNotFound(_)));
}

#[tokio::test]
async fn job_stop_success_returns_unit() {
    let server = MockServer::start().await;

    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("job.stop"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!({}))))
        .mount(&server)
        .await;

    let client = client_for(&server.uri());
    client
        .job_stop(TaskID::from(0x42u64))
        .await
        .expect("job.stop");
}

// ---------------------------------------------------------------------------
// TaskInfo data + chart APIs
// ---------------------------------------------------------------------------

#[tokio::test]
async fn task_data_list_returns_folder_map() {
    let server = MockServer::start().await;

    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("task.data.list"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!({
            "server": "studio.example.com",
            "organization_uid": "org-1",
            "traces": ["trace/imx95.json"],
            "data": {
                "predictions": ["a.parquet", "b.parquet"],
                "metrics": ["loss.json"]
            }
        }))))
        .mount(&server)
        .await;

    let task = mock_task_info(&server, 0x42).await;
    let client = client_for(&server.uri());

    let listing = task.data_list(&client).await.expect("task.data.list");
    assert_eq!(listing.server, "studio.example.com");
    assert_eq!(listing.data["predictions"].len(), 2);
    assert_eq!(listing.traces, vec!["trace/imx95.json".to_string()]);
}

#[tokio::test]
async fn task_data_list_maps_task_not_found() {
    let server = MockServer::start().await;

    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("task.data.list"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_error(101, "Cannot find task")))
        .mount(&server)
        .await;

    let task = mock_task_info(&server, 0x42).await;
    let client = client_for(&server.uri());

    let err = task.data_list(&client).await.expect_err("101 maps");
    assert!(matches!(err, Error::TaskNotFound(_)));
}

#[tokio::test]
async fn task_list_charts_round_trips() {
    let server = MockServer::start().await;

    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("task.chart.list"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!({
            "server": "studio.example.com",
            "organization_uid": "org-1",
            "traces": [],
            "data": { "metrics": ["loss.json", "accuracy.json"] }
        }))))
        .mount(&server)
        .await;

    let task = mock_task_info(&server, 0x42).await;
    let client = client_for(&server.uri());

    let listing = task
        .list_charts(&client, Some("metrics"))
        .await
        .expect("task.chart.list");
    assert_eq!(listing.data["metrics"].len(), 2);
}

#[tokio::test]
async fn task_get_chart_returns_parameter_body() {
    let server = MockServer::start().await;

    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("task.chart.get"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!({
            "type": "line",
            "series": [{ "x": [1, 2, 3], "y": [0.1, 0.2, 0.3] }]
        }))))
        .mount(&server)
        .await;

    let task = mock_task_info(&server, 0x42).await;
    let client = client_for(&server.uri());

    let chart = task
        .get_chart(&client, "metrics", "loss")
        .await
        .expect("task.chart.get");
    let json: serde_json::Value = serde_json::to_value(&chart).unwrap();
    assert_eq!(json["type"], "line");
}

#[tokio::test]
async fn task_get_chart_rejects_empty_group_locally() {
    // validate_chart_args fires before the request — should not call the
    // server. We register no mock and assert we still get InvalidParameters.
    let server = MockServer::start().await;
    let task = mock_task_info(&server, 0x42).await;
    let client = client_for(&server.uri());

    let err = task
        .get_chart(&client, "", "loss")
        .await
        .expect_err("empty group rejected locally");
    assert!(matches!(err, Error::InvalidParameters(_)));
}

#[tokio::test]
async fn task_add_chart_round_trips_with_param_body() {
    let server = MockServer::start().await;

    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("task.chart.add"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!({}))))
        .mount(&server)
        .await;

    let task = mock_task_info(&server, 0x42).await;
    let client = client_for(&server.uri());

    let body = Parameter::Object(std::collections::HashMap::from([(
        "type".into(),
        Parameter::String("line".into()),
    )]));
    task.add_chart(&client, "metrics", "loss", body, None)
        .await
        .expect("task.chart.add");
}

// ---------------------------------------------------------------------------
// ValidationSession data APIs
// ---------------------------------------------------------------------------

#[tokio::test]
async fn val_data_list_returns_flat_vec_of_strings() {
    let server = MockServer::start().await;

    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("val.data.list"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!([
            "trace/imx95.json",
            "metrics/loss.parquet"
        ]))))
        .mount(&server)
        .await;

    let session = mock_validation_session(&server, 2707).await;
    let client = client_for(&server.uri());

    let files = session.data_list(&client).await.expect("val.data.list");
    assert_eq!(files.len(), 2);
    assert!(files.contains(&"trace/imx95.json".to_string()));
}

#[tokio::test]
async fn val_data_download_writes_file() {
    let server = MockServer::start().await;
    let payload: &[u8] = b"validation result bytes";

    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("val.data.download"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_bytes(payload.to_vec())
                .insert_header("content-type", "application/octet-stream"),
        )
        .mount(&server)
        .await;

    let session = mock_validation_session(&server, 2707).await;
    let client = client_for(&server.uri());

    let tmp = tempfile::NamedTempFile::new().unwrap();
    session
        .download_data(&client, "result.bin", tmp.path(), None)
        .await
        .expect("val.data.download");
    assert_eq!(tokio::fs::read(tmp.path()).await.unwrap(), payload);
}

// ---------------------------------------------------------------------------
// `Client::start_validation_session` / `Client::delete_validation_sessions`
// ---------------------------------------------------------------------------

#[tokio::test]
async fn start_validation_session_round_trips_user_managed_request() {
    let server = MockServer::start().await;

    // The server returns a BackgroundTask row (subset of fields used by
    // our deserializer). `val_session_id` is the freshly-minted session
    // handle the caller will use for downstream data uploads and the
    // matching delete on teardown.
    Mock::given(method("POST"))
        .and(path("/api"))
        // The frontend send shape: `type` must be "validation" and
        // `is_local: true` flips the server to user-managed mode.
        .and(body_partial_json(json!({
            "method": "cloud.server.start",
            "params": {
                "type": "validation",
                "is_local": true,
                "is_kubernetes": false,
                "name": "smoke-session",
                "training_session_id": 0x111,
                "model_file": "best.pt",
                "val_type": "modelpack",
            }
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!({
            "id": 0x1234,
            "val_session_id": 0x5678,
        }))))
        .mount(&server)
        .await;

    let client = client_for(&server.uri());
    let req = edgefirst_client::StartValidationRequest {
        project_id: edgefirst_client::ProjectID::from(0x222u64),
        name: "smoke-session".into(),
        training_session_id: edgefirst_client::TrainingSessionID::from(0x111u64),
        model_file: "best.pt".into(),
        val_type: "modelpack".into(),
        params: std::collections::HashMap::new(),
        is_local: true,
        is_kubernetes: false,
        description: None,
        dataset_id: Some(edgefirst_client::DatasetID::from(0x333u64)),
        annotation_set_id: Some(edgefirst_client::AnnotationSetID::from(0x444u64)),
        snapshot_id: None,
    };

    let session = client
        .start_validation_session(req)
        .await
        .expect("cloud.server.start via mock");
    assert_eq!(session.task_id, TaskID::from(0x1234u64));
    assert_eq!(
        session.session_id,
        Some(ValidationSessionID::from(0x5678u64))
    );
}

#[tokio::test]
async fn delete_validation_sessions_passes_session_ids_array() {
    let server = MockServer::start().await;

    Mock::given(method("POST"))
        .and(path("/api"))
        .and(body_partial_json(json!({
            "method": "validate.session.delete",
            "params": { "session_ids": [0x5678, 0x9abc] }
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!("ok"))))
        .mount(&server)
        .await;

    let client = client_for(&server.uri());
    client
        .delete_validation_sessions(&[
            ValidationSessionID::from(0x5678u64),
            ValidationSessionID::from(0x9abcu64),
        ])
        .await
        .expect("validate.session.delete via mock");
}

#[tokio::test]
async fn delete_validation_sessions_maps_permission_denied() {
    let server = MockServer::start().await;
    // 100 = generic permission code on the Studio server.
    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("validate.session.delete"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_error(100, "permission denied")))
        .mount(&server)
        .await;

    let client = client_for(&server.uri());
    let err = client
        .delete_validation_sessions(&[ValidationSessionID::from(0x5678u64)])
        .await
        .expect_err("expected permission failure");
    assert!(
        matches!(err, Error::PermissionDenied(_) | Error::RpcError(100, _)),
        "expected PermissionDenied or RpcError(100), got {err:?}"
    );
}

// ---------------------------------------------------------------------------
// `Client::delete_training_sessions` / `Client::update_training_session` /
// `Client::update_validation_session`
// ---------------------------------------------------------------------------

/// Full `trainer.session.get` row with `model_params`/`dataset_params`
/// populated. The client's TrainingSession deserializer still requires
/// the embedded `docker_task`; see `training_session_json_without_params`
/// below for the row shape of a session that was created but never fully
/// configured, which the deserializer must tolerate.
fn training_session_json(id: u64, name: &str, description: &str) -> serde_json::Value {
    json!({
        "id": id,
        "trainer_id": 7,
        "model": "modelpack",
        "name": name,
        "description": description,
        "params": {
            "model_params": { "epochs": 5 },
            "dataset_params": {
                "dataset_id": 3,
                "annotation_set_id": 4,
                "train_group_name": "train",
                "val_group_name": "val"
            }
        },
        "docker_task": {
            "id": id,
            "name": name,
            "type": "trainer",
            "status": "running",
            "manage_type": null,
            "instance_type": "wiremock",
            "date": "2026-05-15T00:00:00Z"
        }
    })
}

#[tokio::test]
async fn delete_training_sessions_passes_session_ids_array() {
    let server = MockServer::start().await;

    // trainer.session.delete parses `session_ids` with ParseIntArray on
    // the server, so the ids must serialize as bare integers.
    Mock::given(method("POST"))
        .and(path("/api"))
        .and(body_partial_json(json!({
            "method": "trainer.session.delete",
            "params": { "session_ids": [0x111, 0x222] }
        })))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(rpc_result(json!("Training Session Deleted"))),
        )
        .mount(&server)
        .await;

    let client = client_for(&server.uri());
    client
        .delete_training_sessions(&[
            TrainingSessionID::from(0x111u64),
            TrainingSessionID::from(0x222u64),
        ])
        .await
        .expect("trainer.session.delete via mock");
}

#[tokio::test]
async fn delete_training_sessions_maps_permission_denied() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("trainer.session.delete"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_error(100, "permission denied")))
        .mount(&server)
        .await;

    let client = client_for(&server.uri());
    let err = client
        .delete_training_sessions(&[TrainingSessionID::from(0x111u64)])
        .await
        .expect_err("expected permission failure");
    assert!(
        matches!(err, Error::PermissionDenied(_) | Error::RpcError(100, _)),
        "expected PermissionDenied or RpcError(100), got {err:?}"
    );
}

#[tokio::test]
async fn update_training_session_updates_then_refetches() {
    let server = MockServer::start().await;

    // Exact body match (not partial): locks in that unset fields —
    // `description` here — are omitted from the update params entirely,
    // so the server does not overwrite them with empty strings.
    Mock::given(method("POST"))
        .and(path("/api"))
        .and(body_json(json!({
            "id": 0,
            "jsonrpc": "2.0",
            "method": "trainer.session.update",
            "params": { "id": 0x111, "name": "renamed" }
        })))
        // The update RPC returns the bare DB row without `docker_task`;
        // the client must not try to deserialize it as a TrainingSession.
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!({
            "id": 0x111,
            "trainer_id": 7,
            "name": "renamed",
            "description": "old description"
        }))))
        .mount(&server)
        .await;

    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("trainer.session.get"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(rpc_result(training_session_json(
                0x111,
                "renamed",
                "old description",
            ))),
        )
        .mount(&server)
        .await;

    let client = client_for(&server.uri());
    let session = client
        .update_training_session(TrainingSessionID::from(0x111u64), Some("renamed"), None)
        .await
        .expect("trainer.session.update via mock");
    assert_eq!(session.name(), "renamed");
    assert_eq!(session.description(), "old description");
}

/// A `trainer.session.list` row for a session that was created but never
/// fully configured — reproduces the production shape that triggered a
/// "missing field `model_params`" deserialization failure before
/// TrainingSessionParams/DatasetParams were made tolerant of omission.
fn training_session_json_without_params(id: u64, name: &str) -> serde_json::Value {
    json!({
        "id": id,
        "trainer_id": 7,
        "model": "modelpack",
        "name": name,
        "description": "",
        "params": {},
        "docker_task": {
            "id": id,
            "name": name,
            "type": "trainer",
            "status": "pending",
            "manage_type": null,
            "instance_type": "wiremock",
            "date": "2026-05-15T00:00:00Z"
        }
    })
}

#[tokio::test]
async fn training_sessions_tolerate_missing_model_and_dataset_params() {
    let server = MockServer::start().await;

    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("trainer.session.list"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!([
            training_session_json_without_params(0x222, "unconfigured"),
        ]))))
        .mount(&server)
        .await;

    let client = client_for(&server.uri());
    let sessions = client
        .training_sessions(ExperimentID::from(7u64), None)
        .await
        .expect("trainer.session.list must tolerate a session with no params configured");

    assert_eq!(sessions.len(), 1);
    let session = &sessions[0];
    assert!(session.model_params().is_empty());
    assert_eq!(session.dataset_params().dataset_id(), DatasetID::from(0));
    assert_eq!(session.train_group(), "");
    assert_eq!(session.val_group(), "");
}

#[tokio::test]
async fn training_session_dataset_rejects_unconfigured_session_without_an_rpc() {
    let server = MockServer::start().await;

    // Only trainer.session.list is mocked. If dataset()/annotation_set()
    // tried to round-trip to the server for dataset/annotation-set ID 0,
    // wiremock would reject the unexpected request and this test would
    // fail — proving the guard is client-side, not just error-mapped.
    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("trainer.session.list"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!([
            training_session_json_without_params(0x222, "unconfigured"),
        ]))))
        .mount(&server)
        .await;

    let client = client_for(&server.uri());
    let sessions = client
        .training_sessions(ExperimentID::from(7u64), None)
        .await
        .expect("mock trainer.session.list");
    let session = &sessions[0];

    let err = session
        .dataset(&client)
        .await
        .expect_err("unconfigured session must not resolve a dataset");
    assert!(matches!(err, Error::InvalidParameters(_)), "got {err:?}");

    let err = session
        .annotation_set(&client)
        .await
        .expect_err("unconfigured session must not resolve an annotation set");
    assert!(matches!(err, Error::InvalidParameters(_)), "got {err:?}");
}

#[tokio::test]
async fn update_sessions_require_a_field_without_any_rpc() {
    // Both update methods must reject an empty update client-side —
    // the unreachable URL proves no RPC is attempted.
    let client = client_for("http://localhost:1");

    let err = match client
        .update_training_session(TrainingSessionID::from(0x111u64), None, None)
        .await
    {
        Ok(_) => panic!("empty training-session update must fail"),
        Err(err) => err,
    };
    assert!(matches!(err, Error::InvalidParameters(_)), "got {err:?}");

    let err = match client
        .update_validation_session(ValidationSessionID::from(0x111u64), None, None)
        .await
    {
        Ok(_) => panic!("empty validation-session update must fail"),
        Err(err) => err,
    };
    assert!(matches!(err, Error::InvalidParameters(_)), "got {err:?}");
}

#[tokio::test]
async fn update_validation_session_sends_int_id_and_refetches() {
    let server = MockServer::start().await;

    // Mounts the `validate.session.get` mock used for the post-update
    // re-fetch (and proves the fixture deserializes).
    let _ = mock_validation_session(&server, 0x5678).await;

    // validate.session.update parses `validate_session_id` with ParseInt
    // on the server — it must be a bare integer, not a "v-" string.
    Mock::given(method("POST"))
        .and(path("/api"))
        .and(body_json(json!({
            "id": 0,
            "jsonrpc": "2.0",
            "method": "validate.session.update",
            "params": {
                "validate_session_id": 0x5678,
                "name": "renamed",
                "description": "new description"
            }
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!({
            "id": 0x5678,
            "description": "new description"
        }))))
        .mount(&server)
        .await;

    let client = client_for(&server.uri());
    let session = client
        .update_validation_session(
            ValidationSessionID::from(0x5678u64),
            Some("renamed"),
            Some("new description"),
        )
        .await
        .expect("validate.session.update via mock");
    assert_eq!(session.id(), ValidationSessionID::from(0x5678u64));
}

// ---------------------------------------------------------------------------
// `Client::trainer_schemas` / `Client::trainer_schema` /
// `Client::validator_schemas`
// ---------------------------------------------------------------------------

#[tokio::test]
#[allow(deprecated)]
async fn trainer_schemas_parses_schema_list() {
    let server = MockServer::start().await;

    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("trainer.server.schema"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!({
            "schema_list": [
                {
                    "name": "modelpack",
                    "label": "ModelPack",
                    "schema_type": "modelpack",
                    // Unknown keys must be tolerated.
                    "future_field": { "nested": true }
                },
                { "name": "legacy" }
            ]
        }))))
        .mount(&server)
        .await;

    let client = client_for(&server.uri());
    let schemas = client
        .trainer_schemas()
        .await
        .expect("trainer.server.schema");
    assert_eq!(schemas.len(), 2);
    assert_eq!(schemas[0].name, "modelpack");
    assert_eq!(schemas[0].label, "ModelPack");
    assert_eq!(schemas[0].schema_type, "modelpack");
    // Missing optional keys default to empty.
    assert_eq!(schemas[1].label, "");
}

#[tokio::test]
#[allow(deprecated)]
async fn trainer_schema_parses_nested_fields() {
    let server = MockServer::start().await;

    Mock::given(method("POST"))
        .and(path("/api"))
        .and(body_partial_json(json!({
            "method": "trainer.server.schema",
            "params": { "type": "modelpack" }
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!([
            {
                "name": "training",
                "label": "Training",
                "type": "group",
                "children": [
                    {
                        "name": "epochs",
                        "type": "int",
                        "required": true,
                        "default": 50,
                        "min": 1,
                        "max": 1000
                    },
                    {
                        "name": "learning_rate",
                        "type": "slider",
                        "default": 0.001,
                        "min": 0.0001,
                        "max": 0.1,
                        "step": 0.0001,
                        "values": [1]
                    }
                ]
            },
            {
                "name": "optimizer",
                "type": "select",
                "is_dropdown": true,
                "default": "adam",
                "options": [
                    { "name": "adam", "label": "Adam" },
                    // Option values can be non-string scalars.
                    { "name": 8, "label": "Eight" }
                ]
            },
            // A field type this client version does not know about must
            // deserialize as Unknown rather than failing the whole schema.
            { "name": "novelty", "type": "holo-picker" }
        ]))))
        .mount(&server)
        .await;

    let client = client_for(&server.uri());
    let fields = client
        .trainer_schema("modelpack")
        .await
        .expect("trainer.server.schema with type");
    assert_eq!(fields.len(), 3);

    let group = &fields[0];
    assert_eq!(
        group.field_type,
        Some(edgefirst_client::SchemaFieldType::Group)
    );
    assert_eq!(group.children.len(), 2);
    let epochs = &group.children[0];
    assert!(epochs.required);
    assert_eq!(epochs.default, Some(Parameter::Integer(50)));
    assert_eq!(epochs.min, Some(1.0));
    assert_eq!(epochs.max, Some(1000.0));

    let select = &fields[1];
    assert!(select.is_dropdown);
    assert_eq!(select.options.len(), 2);
    assert_eq!(
        select.options[0].name,
        Some(Parameter::String("adam".into()))
    );
    assert_eq!(select.options[1].name, Some(Parameter::Integer(8)));

    assert_eq!(
        fields[2].field_type,
        Some(edgefirst_client::SchemaFieldType::Unknown)
    );
}

#[tokio::test]
async fn validator_schemas_parses_catalog() {
    let server = MockServer::start().await;

    // Fixture mirrors real server quirks: an `info` metadata entry with
    // unknown keys (ami/entrypoint), and select options with *numeric*
    // labels/names (`{"label": 1, "name": 1}`) that must coerce rather
    // than fail deserialization.
    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("validate.schema"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!([
            {
                "type": "modelpack",
                "name": "EdgeFirst Validator",
                "schema": [
                    {
                        "name": "modelpack",
                        "type": "info",
                        "ami": "ami-12345",
                        "entrypoint": "/entrypoint.sh"
                    },
                    { "name": "iou", "type": "float", "default": 0.5 },
                    {
                        "name": "kernel_sizes",
                        "type": "select",
                        "multi_select": true,
                        "default": [1, 3],
                        "options": [
                            { "label": 1, "name": 1 },
                            { "label": 3, "name": 3 }
                        ]
                    }
                ]
            }
        ]))))
        .mount(&server)
        .await;

    let client = client_for(&server.uri());
    let schemas = client.validator_schemas().await.expect("validate.schema");
    assert_eq!(schemas.len(), 1);
    assert_eq!(schemas[0].schema_type, "modelpack");
    assert_eq!(schemas[0].schema.len(), 3);
    assert_eq!(
        schemas[0].schema[0].field_type,
        Some(edgefirst_client::SchemaFieldType::Info)
    );
    assert_eq!(schemas[0].schema[1].default, Some(Parameter::Real(0.5)));
    let select = &schemas[0].schema[2];
    assert_eq!(select.options[0].label.as_deref(), Some("1"));
    assert_eq!(select.options[0].name, Some(Parameter::Integer(1)));
    assert_eq!(
        select.default,
        Some(Parameter::Array(vec![
            Parameter::Integer(1),
            Parameter::Integer(3)
        ]))
    );
}

// ---------------------------------------------------------------------------
// `Client::start_training_session` / `Client::dataset_tags`
// ---------------------------------------------------------------------------

fn start_training_request() -> edgefirst_client::StartTrainingRequest {
    edgefirst_client::StartTrainingRequest {
        project_id: edgefirst_client::ProjectID::from(0x222u64),
        name: "smoke-training".into(),
        experiment_id: edgefirst_client::ExperimentID::from(0x777u64),
        trainer_type: "modelpack".into(),
        dataset_id: DatasetID::from(0x333u64),
        annotation_set_id: edgefirst_client::AnnotationSetID::from(0x444u64),
        tag_name: None,
        train_group: None,
        val_group: None,
        session_name: None,
        session_description: None,
        weights_session: None,
        weights_artifact: None,
        params: std::collections::HashMap::new(),
        is_local: true,
        is_kubernetes: false,
    }
}

#[tokio::test]
async fn start_training_session_round_trips_group_split() {
    let server = MockServer::start().await;

    Mock::given(method("POST"))
        .and(path("/api"))
        // The trainer callback reads dataset selection from `params`
        // and hyperparameters from `params.params` — one envelope, not
        // the validation launch's two.
        .and(body_partial_json(json!({
            "method": "cloud.server.start",
            "params": {
                "type": "trainer",
                "name": "smoke-training",
                "project_id": 0x222,
                "is_local": true,
                "is_kubernetes": false,
                "params": {
                    "trainer_id": 0x777,
                    "trainer_type": "modelpack",
                    "split_mode": "group",
                    "dataset_id": 0x333,
                    "annotation_set_id": 0x444,
                    "tag_name": "v2.0",
                    "train_group_name": "daylight",
                    "val_group_name": "night",
                    "session_name": "run-1",
                    "session_description": "smoke test",
                    "weights_session": 0x888,
                    "params": { "epochs": 5 }
                }
            }
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!({
            "id": 0x1234,
            "train_session_id": 0x9999,
        }))))
        .mount(&server)
        .await;

    let client = client_for(&server.uri());
    let mut req = start_training_request();
    req.tag_name = Some("v2.0".into());
    req.train_group = Some("daylight".into());
    req.val_group = Some("night".into());
    req.session_name = Some("run-1".into());
    req.session_description = Some("smoke test".into());
    req.weights_session = Some(TrainingSessionID::from(0x888u64));
    req.params.insert("epochs".into(), Parameter::Integer(5));

    let session = client
        .start_training_session(req)
        .await
        .expect("cloud.server.start via mock");
    assert_eq!(session.task_id, TaskID::from(0x1234u64));
    assert_eq!(session.session_id, Some(TrainingSessionID::from(0x9999u64)));
}

fn version_tag_json(serial: u64, name: &str) -> serde_json::Value {
    json!({
        "id": serial,
        "dataset_id": 0x333,
        "name": name,
        "serial": serial,
        "created_by": "tester",
        "created_at": "2026-01-01T00:00:00Z",
    })
}

async fn mount_version_tags(server: &MockServer, tags: serde_json::Value) {
    Mock::given(method("POST"))
        .and(path("/api"))
        .and(body_partial_json(json!({
            "method": "version.tag.list",
            "params": { "dataset_id": 0x333 }
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(tags)))
        .mount(server)
        .await;
}

#[tokio::test]
async fn user_managed_launch_resolves_the_latest_version_tag() {
    let server = MockServer::start().await;

    // Tags deliberately unordered: latest = highest serial, not last entry.
    mount_version_tags(
        &server,
        json!([
            version_tag_json(1, "v1"),
            version_tag_json(3, "v3"),
            version_tag_json(2, "v2"),
        ]),
    )
    .await;

    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("tags.list_dataset"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!([]))))
        .expect(0)
        .mount(&server)
        .await;

    Mock::given(method("POST"))
        .and(path("/api"))
        .and(body_partial_json(json!({
            "method": "cloud.server.start",
            "params": {
                "params": {
                    "tag_name": "v3",
                    "train_group_name": "train",
                    "val_group_name": "val",
                    "session_name": "smoke-training",
                }
            }
        })))
        // A response without `train_session_id` must map to `None`
        // rather than failing deserialization.
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!({
            "id": 0x1234,
        }))))
        .mount(&server)
        .await;

    let client = client_for(&server.uri());
    let session = client
        .start_training_session(start_training_request())
        .await
        .expect("cloud.server.start with resolved defaults");
    assert_eq!(session.task_id, TaskID::from(0x1234u64));
    assert_eq!(session.session_id, None);
}

#[tokio::test]
async fn user_managed_launch_uses_head_without_version_tags() {
    let server = MockServer::start().await;

    mount_version_tags(&server, json!([])).await;

    Mock::given(method("POST"))
        .and(path("/api"))
        .and(body_partial_json(json!({
            "method": "cloud.server.start",
            "params": { "params": { "tag_name": "" } }
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!({
            "id": 0x1234,
        }))))
        .expect(1)
        .mount(&server)
        .await;

    let client = client_for(&server.uri());
    client
        .start_training_session(start_training_request())
        .await
        .expect("launch at HEAD");
}

#[tokio::test]
async fn user_managed_launch_nests_dotted_params() {
    let server = MockServer::start().await;

    Mock::given(method("POST"))
        .and(path("/api"))
        .and(body_partial_json(json!({
            "method": "cloud.server.start",
            "params": { "params": { "params": { "trainer": { "epochs": 1 } } } }
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!({
            "id": 0x1234,
        }))))
        .expect(1)
        .mount(&server)
        .await;

    let client = client_for(&server.uri());
    let mut req = start_training_request();
    req.tag_name = Some("v2".into());
    req.params
        .insert("trainer.epochs".into(), Parameter::Integer(1));
    client
        .start_training_session(req)
        .await
        .expect("launch with nested params");
}

// ---------------------------------------------------------------------------
// update_sample_dimensions
// ---------------------------------------------------------------------------

#[tokio::test]
#[serial]
async fn test_update_sample_dimensions_empty() {
    let client = client_for("http://localhost:1");
    // Empty updates should short-circuit without any RPC call.
    let updated = client
        .update_sample_dimensions(DatasetID::from(1u64), vec![])
        .await
        .expect("empty updates should succeed");
    assert_eq!(updated, 0);
}

#[tokio::test]
#[serial]
async fn test_update_sample_dimensions_single_batch() {
    let server = MockServer::start().await;

    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("samples.update_dimensions"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!({ "updated": 3 }))))
        .expect(1)
        .mount(&server)
        .await;

    let client = client_for(&server.uri());
    let updates = vec![
        SampleDimensionUpdate {
            id: SampleID::from(1u64),
            width: 640,
            height: 480,
        },
        SampleDimensionUpdate {
            id: SampleID::from(2u64),
            width: 1920,
            height: 1080,
        },
        SampleDimensionUpdate {
            id: SampleID::from(3u64),
            width: 800,
            height: 600,
        },
    ];
    let updated = client
        .update_sample_dimensions(DatasetID::from(42u64), updates)
        .await
        .expect("update should succeed");
    assert_eq!(updated, 3);
}

#[tokio::test]
#[serial]
async fn test_update_sample_dimensions_multi_batch() {
    let server = MockServer::start().await;

    // With 500-item batching, 501 items should produce exactly 2 RPC calls.
    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("samples.update_dimensions"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(rpc_result(json!({ "updated": 250 }))),
        )
        .expect(2)
        .mount(&server)
        .await;

    let client = client_for(&server.uri());
    let updates: Vec<SampleDimensionUpdate> = (1..=501)
        .map(|i| SampleDimensionUpdate {
            id: SampleID::from(i as u64),
            width: 100,
            height: 100,
        })
        .collect();
    let updated = client
        .update_sample_dimensions(DatasetID::from(7u64), updates)
        .await
        .expect("batched update should succeed");
    // 250 + 250 from the two mocked responses
    assert_eq!(updated, 500);
}

// ---------------------------------------------------------------------------
// backfill_sample_dimensions
// ---------------------------------------------------------------------------

/// Minimal 1×1 red PNG (67 bytes). Used to mock image downloads so
/// `imagesize::blob_size` can extract dimensions.
fn png_1x1() -> Vec<u8> {
    // Pre-computed minimal valid PNG with IHDR(1×1, 8-bit RGB), IDAT, IEND.
    vec![
        0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, // PNG signature
        0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52, // IHDR length + type
        0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, // 1x1
        0x08, 0x02, 0x00, 0x00, 0x00, 0x90, 0x77, 0x53, 0xDE, // 8-bit RGB + CRC
        0x00, 0x00, 0x00, 0x0C, 0x49, 0x44, 0x41, 0x54, // IDAT length + type
        0x08, 0xD7, 0x63, 0xF8, 0xCF, 0xC0, 0x00, 0x00, // deflated data
        0x00, 0x02, 0x00, 0x01, 0xE2, 0x21, 0xBC, 0x33, // + CRC
        0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, // IEND
        0xAE, 0x42, 0x60, 0x82, // IEND CRC
    ]
}

#[tokio::test]
#[serial]
async fn test_backfill_sample_dimensions_no_missing() {
    let server = MockServer::start().await;

    // labels
    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("label.list"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!([]))))
        .mount(&server)
        .await;

    // samples.count
    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("samples.count"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!({ "total": 1 }))))
        .mount(&server)
        .await;

    // samples.list - all samples already have dimensions
    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("samples.list"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!({
            "samples": [{
                "id": 10,
                "image_name": "img001.png",
                "group_name": "train",
                "width": 640,
                "height": 480,
            }],
            "continue_token": null
        }))))
        .mount(&server)
        .await;

    let client = client_for(&server.uri());
    let updated = client
        .backfill_sample_dimensions(DatasetID::from(1u64), None)
        .await
        .expect("backfill should succeed when nothing to update");
    assert_eq!(updated, 0);
}

#[tokio::test]
#[serial]
async fn test_backfill_sample_dimensions_with_missing() {
    let server = MockServer::start().await;

    // labels
    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("label.list"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!([]))))
        .mount(&server)
        .await;

    // samples.count
    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("samples.count"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!({ "total": 2 }))))
        .mount(&server)
        .await;

    // samples.list - one has dimensions, one does not
    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("samples.list"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!({
            "samples": [
                {
                    "id": 10,
                    "image_name": "img001.png",
                    "group_name": "train",
                    "width": 640,
                    "height": 480,
                },
                {
                    "id": 20,
                    "image_name": "img002.png",
                    "image_url": format!("{}/images/img002.png", server.uri()),
                    "group_name": "train",
                }
            ],
            "continue_token": null
        }))))
        .mount(&server)
        .await;

    // Mock image download for the sample missing dimensions
    Mock::given(method("GET"))
        .and(path("/images/img002.png"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(png_1x1()))
        .expect(1)
        .mount(&server)
        .await;

    // samples.update_dimensions
    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("samples.update_dimensions"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!({ "updated": 1 }))))
        .expect(1)
        .mount(&server)
        .await;

    let client = client_for(&server.uri());
    let (tx, mut rx) = tokio::sync::mpsc::channel(8);

    let updated = client
        .backfill_sample_dimensions(DatasetID::from(1u64), Some(tx))
        .await
        .expect("backfill should succeed");
    assert_eq!(updated, 1);

    // Verify progress was emitted
    let mut progress_messages = vec![];
    while let Ok(p) = rx.try_recv() {
        progress_messages.push(p);
    }
    assert_eq!(
        progress_messages.len(),
        1,
        "should emit exactly 1 progress update for 1 sample missing dims"
    );
    assert_eq!(progress_messages[0].current, 1);
    assert_eq!(progress_messages[0].total, 1);
}

#[tokio::test]
#[serial]
async fn test_backfill_sample_dimensions_no_image_url() {
    let server = MockServer::start().await;

    // labels
    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("label.list"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!([]))))
        .mount(&server)
        .await;

    // samples.count
    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("samples.count"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!({ "total": 1 }))))
        .mount(&server)
        .await;

    // samples.list - sample has no image_url and no dimensions
    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("samples.list"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!({
            "samples": [{
                "id": 30,
                "image_name": "img003.png",
                "group_name": "test",
            }],
            "continue_token": null
        }))))
        .mount(&server)
        .await;

    let client = client_for(&server.uri());
    // Should gracefully skip sample with no image_url and update 0.
    let updated = client
        .backfill_sample_dimensions(DatasetID::from(1u64), None)
        .await
        .expect("backfill should succeed even with no image URL");
    assert_eq!(updated, 0);
}

#[tokio::test]
#[serial]
async fn test_backfill_sample_dimensions_no_image_url_with_progress() {
    let server = MockServer::start().await;

    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("label.list"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!([]))))
        .mount(&server)
        .await;

    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("samples.count"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!({ "total": 1 }))))
        .mount(&server)
        .await;

    // Sample with no image_url and no dimensions
    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("samples.list"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!({
            "samples": [{
                "id": 30,
                "image_name": "img003.png",
                "group_name": "test",
            }],
            "continue_token": null
        }))))
        .mount(&server)
        .await;

    let client = client_for(&server.uri());
    let (tx, mut rx) = tokio::sync::mpsc::channel(8);

    let updated = client
        .backfill_sample_dimensions(DatasetID::from(1u64), Some(tx))
        .await
        .expect("backfill should succeed");
    assert_eq!(updated, 0);

    // Progress should still be emitted for the skipped sample
    let mut progress_messages = vec![];
    while let Ok(p) = rx.try_recv() {
        progress_messages.push(p);
    }
    assert_eq!(progress_messages.len(), 1);
    assert_eq!(progress_messages[0].current, 1);
    assert_eq!(progress_messages[0].total, 1);
}

#[tokio::test]
#[serial]
async fn test_backfill_sample_dimensions_download_failure() {
    let server = MockServer::start().await;

    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("label.list"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!([]))))
        .mount(&server)
        .await;

    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("samples.count"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!({ "total": 1 }))))
        .mount(&server)
        .await;

    // Sample with image_url pointing to an unreachable host (connection refused)
    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("samples.list"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!({
            "samples": [{
                "id": 40,
                "image_name": "broken.png",
                "image_url": "http://127.0.0.1:1/images/broken.png",
                "group_name": "train",
            }],
            "continue_token": null
        }))))
        .mount(&server)
        .await;

    let client = client_for(&server.uri());
    let (tx, mut rx) = tokio::sync::mpsc::channel(8);

    let updated = client
        .backfill_sample_dimensions(DatasetID::from(1u64), Some(tx))
        .await
        .expect("backfill should succeed even when download fails");
    assert_eq!(updated, 0);

    // Progress still emitted for skipped sample
    let mut progress_messages = vec![];
    while let Ok(p) = rx.try_recv() {
        progress_messages.push(p);
    }
    assert_eq!(progress_messages.len(), 1);
}

#[tokio::test]
#[serial]
async fn test_backfill_sample_dimensions_http_error_status() {
    let server = MockServer::start().await;

    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("label.list"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!([]))))
        .mount(&server)
        .await;

    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("samples.count"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!({ "total": 1 }))))
        .mount(&server)
        .await;

    // Sample with image_url that returns HTTP 404
    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("samples.list"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!({
            "samples": [{
                "id": 45,
                "image_name": "missing.png",
                "image_url": format!("{}/images/missing.png", server.uri()),
                "group_name": "train",
            }],
            "continue_token": null
        }))))
        .mount(&server)
        .await;

    // Image download returns 404 Not Found
    Mock::given(method("GET"))
        .and(path("/images/missing.png"))
        .respond_with(ResponseTemplate::new(404))
        .mount(&server)
        .await;

    let client = client_for(&server.uri());
    let (tx, mut rx) = tokio::sync::mpsc::channel(8);

    let updated = client
        .backfill_sample_dimensions(DatasetID::from(1u64), Some(tx))
        .await
        .expect("backfill should succeed even with HTTP error");
    assert_eq!(updated, 0);

    // Progress still emitted for skipped sample
    let mut progress_messages = vec![];
    while let Ok(p) = rx.try_recv() {
        progress_messages.push(p);
    }
    assert_eq!(progress_messages.len(), 1);
}

#[tokio::test]
#[serial]
async fn test_backfill_sample_dimensions_invalid_image_data() {
    let server = MockServer::start().await;

    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("label.list"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!([]))))
        .mount(&server)
        .await;

    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("samples.count"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!({ "total": 1 }))))
        .mount(&server)
        .await;

    // Sample with image_url that returns garbage bytes
    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("samples.list"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!({
            "samples": [{
                "id": 50,
                "image_name": "garbage.png",
                "image_url": format!("{}/images/garbage.png", server.uri()),
                "group_name": "train",
            }],
            "continue_token": null
        }))))
        .mount(&server)
        .await;

    // Return non-image bytes (imagesize::blob_size will fail)
    Mock::given(method("GET"))
        .and(path("/images/garbage.png"))
        .respond_with(
            ResponseTemplate::new(200).set_body_bytes(b"this is not a valid image file".to_vec()),
        )
        .mount(&server)
        .await;

    let client = client_for(&server.uri());
    let (tx, mut rx) = tokio::sync::mpsc::channel(8);

    let updated = client
        .backfill_sample_dimensions(DatasetID::from(1u64), Some(tx))
        .await
        .expect("backfill should succeed even with invalid image data");
    assert_eq!(updated, 0);

    // Progress still emitted for skipped sample
    let mut progress_messages = vec![];
    while let Ok(p) = rx.try_recv() {
        progress_messages.push(p);
    }
    assert_eq!(progress_messages.len(), 1);
}

#[tokio::test]
#[serial]
async fn test_download_dataset_writes_image_when_url_valid() {
    let server = MockServer::start().await;

    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("label.list"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!([]))))
        .mount(&server)
        .await;

    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("samples.count"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!({ "total": 1 }))))
        .mount(&server)
        .await;

    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("samples.list"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!({
            "samples": [{
                "id": 60,
                "image_name": "ok.png",
                "image_url": format!("{}/images/ok.png", server.uri()),
                "group_name": "val",
            }],
            "continue_token": null
        }))))
        .mount(&server)
        .await;

    // `download_dataset` runs downloaded bytes through `infer::get` to
    // recover the file extension, so the body must carry a real magic
    // number -- the 8-byte PNG signature is enough, no valid image data
    // needed beyond it.
    let png_signature: &[u8] = &[0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A];
    Mock::given(method("GET"))
        .and(path("/images/ok.png"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(png_signature.to_vec()))
        .mount(&server)
        .await;

    let client = client_for(&server.uri());
    let output = tempfile::tempdir().unwrap();

    client
        .download_dataset(
            DatasetID::from(1u64),
            &["val".to_string()],
            &[edgefirst_client::FileType::Image],
            output.path().to_path_buf(),
            true,
            None,
            None,
        )
        .await
        .expect("download_dataset should succeed when every sample has a fetchable image");

    let mut written = Vec::new();
    let mut entries = tokio::fs::read_dir(output.path()).await.unwrap();
    while let Some(entry) = entries.next_entry().await.unwrap() {
        written.push(entry.path());
    }
    assert_eq!(written.len(), 1, "exactly one image file should be written");
    let content = tokio::fs::read(&written[0]).await.unwrap();
    assert_eq!(content, png_signature);
}

/// Regression test: a sample with a registered `image_name` (the server
/// only sends this key when an `image_files` row genuinely exists) but no
/// fetchable `image_url` used to be silently skipped -- `download_dataset`
/// returned `Ok(())` having written fewer files than the dataset's actual
/// image-bearing samples warranted, and callers only discovered the
/// shortfall by later re-counting files on disk (see the profiler's
/// dataset cache check). This is a genuine dataset integrity problem, not
/// a sample that simply has no image (see
/// `test_download_dataset_lidar_only_sample_unaffected_by_missing_image`
/// for that case), and it must now surface as a hard error instead.
#[tokio::test]
#[serial]
async fn test_download_dataset_errors_when_sample_has_no_image_url() {
    let server = MockServer::start().await;

    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("label.list"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!([]))))
        .mount(&server)
        .await;

    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("samples.count"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!({ "total": 1 }))))
        .mount(&server)
        .await;

    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("samples.list"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!({
            "samples": [{
                "id": 61,
                "image_name": "no-asset.png",
                "image_url": null,
                "group_name": "val",
            }],
            "continue_token": null
        }))))
        .mount(&server)
        .await;

    let client = client_for(&server.uri());
    let output = tempfile::tempdir().unwrap();

    let result = client
        .download_dataset(
            DatasetID::from(1u64),
            &["val".to_string()],
            &[edgefirst_client::FileType::Image],
            output.path().to_path_buf(),
            true,
            None,
            None,
        )
        .await;

    assert!(
        matches!(result, Err(Error::MissingResource(_))),
        "expected Error::MissingResource, got {result:?}"
    );

    let mut written = Vec::new();
    let mut entries = tokio::fs::read_dir(output.path()).await.unwrap();
    while let Some(entry) = entries.next_entry().await.unwrap() {
        written.push(entry.path());
    }
    assert!(
        written.is_empty(),
        "no file should be written for a sample with no fetchable image"
    );
}

/// Regression test: some capture pipelines store `image_name` as a bare
/// device-id/timestamp with no file extension at all. `download_dataset`
/// used to write that name to disk verbatim, producing a file invisible to
/// any extension-based discovery downstream (e.g. the profiler's dataset
/// cache count and its actual image loader both filter by extension) --
/// with zero indication anything was skipped. The written filename must
/// always carry the extension actually detected for the downloaded bytes.
#[tokio::test]
#[serial]
async fn test_download_dataset_appends_extension_to_bare_image_name() {
    let server = MockServer::start().await;

    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("label.list"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!([]))))
        .mount(&server)
        .await;

    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("samples.count"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!({ "total": 1 }))))
        .mount(&server)
        .await;

    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("samples.list"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!({
            "samples": [{
                "id": 62,
                // No extension -- the exact pattern seen on real captured
                // datasets (a device id + timestamp, nothing else).
                "image_name": "device-07129844_1719940437998957506",
                "image_url": format!("{}/images/device-07129844_1719940437998957506", server.uri()),
                "group_name": "val",
            }],
            "continue_token": null
        }))))
        .mount(&server)
        .await;

    let png_signature: &[u8] = &[0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A];
    Mock::given(method("GET"))
        .and(path("/images/device-07129844_1719940437998957506"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(png_signature.to_vec()))
        .mount(&server)
        .await;

    let client = client_for(&server.uri());
    let output = tempfile::tempdir().unwrap();

    client
        .download_dataset(
            DatasetID::from(1u64),
            &["val".to_string()],
            &[edgefirst_client::FileType::Image],
            output.path().to_path_buf(),
            true,
            None,
            None,
        )
        .await
        .expect("download_dataset should succeed and name the file with its real extension");

    let mut written = Vec::new();
    let mut entries = tokio::fs::read_dir(output.path()).await.unwrap();
    while let Some(entry) = entries.next_entry().await.unwrap() {
        written.push(entry.path());
    }
    assert_eq!(written.len(), 1, "exactly one image file should be written");
    let name = written[0]
        .file_name()
        .unwrap()
        .to_string_lossy()
        .to_string();
    assert!(
        name.ends_with(".png"),
        "written filename {name:?} must carry the detected .png extension"
    );
}

/// `(image_name, sequence_name, frame_number)` of one listed sample.
type MockSample<'a> = (&'a str, Option<&'a str>, Option<u32>);

/// Mounts `label.list`, `samples.count` and `samples.list` returning
/// `samples`, plus one PNG image route per sample `image_name`.
async fn mount_download_samples(server: &MockServer, samples: &[MockSample<'_>]) {
    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("label.list"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!([]))))
        .mount(server)
        .await;

    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("samples.count"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(rpc_result(json!({ "total": samples.len() }))),
        )
        .mount(server)
        .await;

    let listed: Vec<_> = samples
        .iter()
        .enumerate()
        .map(|(i, (image_name, sequence_name, frame_number))| {
            json!({
                "id": 100 + i,
                "image_name": image_name,
                "image_url": format!("{}/images/{i}", server.uri()),
                "group_name": "val",
                "sequence_name": sequence_name,
                "frame_number": frame_number,
            })
        })
        .collect();
    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("samples.list"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!({
            "samples": listed,
            "continue_token": null
        }))))
        .mount(server)
        .await;

    let png_signature: &[u8] = &[0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A];
    for i in 0..samples.len() {
        Mock::given(method("GET"))
            .and(path(format!("/images/{i}")))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(png_signature.to_vec()))
            .mount(server)
            .await;
    }
}

/// Files under `root`, as sorted `/`-separated paths relative to it.
fn relative_files(root: &std::path::Path) -> Vec<String> {
    let mut files = Vec::new();
    let mut dirs = vec![root.to_path_buf()];
    while let Some(dir) = dirs.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                dirs.push(path);
            } else {
                let rel = path.strip_prefix(root).unwrap();
                files.push(
                    rel.components()
                        .map(|c| c.as_os_str().to_string_lossy().into_owned())
                        .collect::<Vec<_>>()
                        .join("/"),
                );
            }
        }
    }
    files.sort();
    files
}

/// Sequence frames are written as `{sequence}_{frame}.{ext}` whatever name
/// Studio stored, and the file name is the same in the nested and flattened
/// layouts. Generic per-sequence names such as `frame_000008.jpg` would
/// otherwise collide across sequences once flattened, and could not be
/// matched to ground truth keyed by `(sequence, frame)`.
#[tokio::test]
#[serial]
async fn test_download_dataset_names_sequence_frames_by_frame_number() {
    let server = MockServer::start().await;
    mount_download_samples(
        &server,
        &[
            ("frame_000008.jpg", Some("seq_a"), Some(8)),
            ("frame_000008.jpg", Some("seq_b"), Some(8)),
            ("seq_c_007.camera.png", Some("seq_c"), Some(7)),
            ("standalone.png", None, None),
        ],
    )
    .await;
    let client = client_for(&server.uri());

    for (flatten, expected) in [
        (
            false,
            vec![
                "seq_a/seq_a_8.png",
                "seq_b/seq_b_8.png",
                "seq_c/seq_c_007.camera.png",
                "standalone.png",
            ],
        ),
        (
            true,
            vec![
                "seq_a_8.png",
                "seq_b_8.png",
                "seq_c_007.camera.png",
                "standalone.png",
            ],
        ),
    ] {
        let output = tempfile::tempdir().unwrap();
        client
            .download_dataset(
                DatasetID::from(1u64),
                &["val".to_string()],
                &[edgefirst_client::FileType::Image],
                output.path().to_path_buf(),
                flatten,
                None,
                None,
            )
            .await
            .expect("download_dataset should succeed");
        assert_eq!(relative_files(output.path()), expected, "flatten={flatten}");
    }
}

/// Samples whose flattened file names match fail the download in both
/// layouts, instead of one silently overwriting the other, even when the
/// nested layout would put them in different folders.
#[tokio::test]
#[serial]
async fn test_download_dataset_rejects_duplicate_file_names() {
    let colliding: [&[MockSample<'_>]; 2] = [
        &[("same.png", None, None), ("same.png", None, None)],
        // `seq_8.png` at the root and `seq/seq_8.png` when nested.
        &[
            ("seq_8.png", None, None),
            ("frame_8.png", Some("seq"), Some(8)),
        ],
    ];
    for samples in colliding {
        for flatten in [false, true] {
            let server = MockServer::start().await;
            mount_download_samples(&server, samples).await;
            let client = client_for(&server.uri());
            let output = tempfile::tempdir().unwrap();

            let err = client
                .download_dataset(
                    DatasetID::from(1u64),
                    &["val".to_string()],
                    &[edgefirst_client::FileType::Image],
                    output.path().to_path_buf(),
                    flatten,
                    None,
                    None,
                )
                .await
                .expect_err("duplicate file names must fail the download");
            assert!(
                err.to_string().contains("unique within the dataset"),
                "samples={samples:?} flatten={flatten}: unexpected error: {err}"
            );
        }
    }
}

/// Sequence samples without a frame number may share a name across
/// sequences: flattening prefixes them with their sequence, so neither
/// layout overwrites a file.
#[tokio::test]
#[serial]
async fn test_download_dataset_allows_same_name_in_frameless_sequences() {
    for (flatten, expected) in [
        (false, vec!["seq_a/image.png", "seq_b/image.png"]),
        (true, vec!["seq_a_image.png", "seq_b_image.png"]),
    ] {
        let server = MockServer::start().await;
        mount_download_samples(
            &server,
            &[
                ("image.png", Some("seq_a"), None),
                ("image.png", Some("seq_b"), None),
            ],
        )
        .await;
        let client = client_for(&server.uri());
        let output = tempfile::tempdir().unwrap();
        client
            .download_dataset(
                DatasetID::from(1u64),
                &["val".to_string()],
                &[edgefirst_client::FileType::Image],
                output.path().to_path_buf(),
                flatten,
                None,
                None,
            )
            .await
            .expect("frameless sequence samples flatten to distinct names");
        assert_eq!(relative_files(output.path()), expected, "flatten={flatten}");
    }
}

/// Regression test: a lidar-only sample (no `image_name` at all -- normal
/// content for a multi-modal dataset, not a data integrity problem) must
/// not block its own other file types when `file_types` combines
/// `FileType::Image` with a non-image type. Before scoping the new
/// `Error::MissingResource` check to samples that actually have a
/// registered `image_name`, this sample's missing image aborted the whole
/// `download_dataset` call via the per-sample task's `?`, discarding the
/// legitimately-downloadable lidar file along with it.
#[tokio::test]
#[serial]
async fn test_download_dataset_lidar_only_sample_unaffected_by_missing_image() {
    let server = MockServer::start().await;

    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("label.list"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!([]))))
        .mount(&server)
        .await;

    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("samples.count"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!({ "total": 1 }))))
        .mount(&server)
        .await;

    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("samples.list"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!({
            "samples": [{
                "id": 63,
                // No `image_name` / `image_url` at all -- the server omits
                // both keys when no `image_files` row exists for this
                // sample, which is exactly what a lidar-only capture looks
                // like on the wire.
                "group_name": "val",
                "sensors": [
                    {"lidar.pcd": format!("{}/sensors/lidar.pcd", server.uri())}
                ]
            }],
            "continue_token": null
        }))))
        .mount(&server)
        .await;

    let lidar_bytes: &[u8] = b"not a real pcd file, just needs to round-trip";
    Mock::given(method("GET"))
        .and(path("/sensors/lidar.pcd"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(lidar_bytes.to_vec()))
        .mount(&server)
        .await;

    let client = client_for(&server.uri());
    let output = tempfile::tempdir().unwrap();

    client
        .download_dataset(
            DatasetID::from(1u64),
            &["val".to_string()],
            &[
                edgefirst_client::FileType::Image,
                edgefirst_client::FileType::LidarPcd,
            ],
            output.path().to_path_buf(),
            true,
            None,
            None,
        )
        .await
        .expect(
            "a lidar-only sample must not fail download_dataset when Image is \
             requested alongside other types",
        );

    let mut written = Vec::new();
    let mut entries = tokio::fs::read_dir(output.path()).await.unwrap();
    while let Some(entry) = entries.next_entry().await.unwrap() {
        written.push(entry.path());
    }
    assert_eq!(
        written.len(),
        1,
        "the lidar file must still be written even though the sample has no image"
    );
    let content = tokio::fs::read(&written[0]).await.unwrap();
    assert_eq!(content, lidar_bytes);
}

#[tokio::test]
#[serial]
async fn test_backfill_sample_dimensions_null_id_with_progress() {
    let server = MockServer::start().await;

    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("label.list"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!([]))))
        .mount(&server)
        .await;

    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("samples.count"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!({ "total": 1 }))))
        .mount(&server)
        .await;

    // Sample with null id (missing dimensions, id is null)
    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("samples.list"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!({
            "samples": [{
                "id": null,
                "image_name": "orphan.png",
                "group_name": "train",
            }],
            "continue_token": null
        }))))
        .mount(&server)
        .await;

    let client = client_for(&server.uri());
    let (tx, mut rx) = tokio::sync::mpsc::channel(8);

    let updated = client
        .backfill_sample_dimensions(DatasetID::from(1u64), Some(tx))
        .await
        .expect("backfill should succeed with null id sample");
    assert_eq!(updated, 0);

    // Progress still emitted
    let mut progress_messages = vec![];
    while let Ok(p) = rx.try_recv() {
        progress_messages.push(p);
    }
    assert_eq!(progress_messages.len(), 1);
}

// ---------------------------------------------------------------------------
// usage_summary (accounting.get_usage_summary)
// ---------------------------------------------------------------------------

#[tokio::test]
async fn usage_summary_parses_accounting_response() {
    let server = MockServer::start().await;

    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("accounting.get_usage_summary"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!({
            "credits": 12.5,
            "funds": 49092.92,
            // Renamed on the wire to `total` in UsageSummary.
            "total_funds_and_credits": 49105.42
        }))))
        .mount(&server)
        .await;

    let client = client_for(&server.uri());
    let usage = client
        .usage_summary()
        .await
        .expect("usage_summary via mock");
    assert_eq!(usage.credits(), 12.5);
    assert_eq!(usage.funds(), 49092.92);
    assert_eq!(usage.total(), 49105.42);
}

#[tokio::test]
async fn usage_summary_surfaces_jsonrpc_error() {
    let server = MockServer::start().await;

    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("accounting.get_usage_summary"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(rpc_error(-32000, "no billing account")),
        )
        .mount(&server)
        .await;

    let client = client_for(&server.uri());
    let err = client
        .usage_summary()
        .await
        .expect_err("usage_summary should surface the JSON-RPC error");
    assert!(
        matches!(err, Error::RpcError(-32000, _)),
        "expected RpcError(-32000, _), got {err:?}"
    );
}

// ===========================================================================
// Core read surface: org.get, project.list/get, dataset.list/get,
// auth.verify_token.
//
// These are the most-called methods in the client and were previously reachable
// only through the nightly Studio suite. Shapes below were taken from the Go
// handlers in dve-database rather than from this crate's structs, so the tests
// check the client against the server's contract instead of against its own
// assumptions. See .github/copilot-instructions.md, "Every New RPC Method Needs
// a Wiremock Test".
// ===========================================================================

/// `org.get` — server returns database.Organization; the client reads `id`,
/// `name` and `latest_credit`, ignoring the rest.
#[tokio::test]
async fn org_get_parses_organization() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("org.get"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!({
            "id": 34,
            "name": "Au-Zone Technologies",
            "latest_credit": 250,
            // Fields the server sends and the client does not model. Present
            // deliberately: a deny_unknown_fields regression would fail here.
            "username": "testing",
            "folder": "AuZone_Technologies_Inc_100",
            "is_public": false
        }))))
        .mount(&server)
        .await;

    let org = client_for(&server.uri())
        .organization()
        .await
        .expect("org.get should parse");
    assert_eq!(org.id().to_string(), "org-22");
    assert_eq!(org.name(), "Au-Zone Technologies");
    assert!((org.credits() - 250.0).abs() < f64::EPSILON);
}

/// A fractional credit parses. The server declares `latest_credit` as Go
/// `float64`, and this used to deserialize into `i64` -- which meant any
/// organization holding a fractional credit failed `org.get` outright rather
/// than degrading. Go emits whole floats without a decimal point, so integral
/// values always round-tripped and hid it.
#[tokio::test]
async fn org_get_parses_a_fractional_credit() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("org.get"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!({
            "id": 34, "name": "Au-Zone", "latest_credit": 12.5
        }))))
        .mount(&server)
        .await;

    let org = client_for(&server.uri())
        .organization()
        .await
        .expect("fractional credit should parse");
    assert!(
        (org.credits() - 12.5).abs() < f64::EPSILON,
        "expected 12.5, got {}",
        org.credits()
    );
}

/// `project.list` takes no params and returns an array.
#[tokio::test]
async fn project_list_parses_and_filters_by_name() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("project.list"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!([
            { "id": 1, "name": "Unit Testing", "description": "ci fixtures" },
            { "id": 2, "name": "Ocean", "description": "cleanup" },
            { "id": 3, "name": "unit testing archive", "description": "old" }
        ]))))
        .mount(&server)
        .await;
    let client = client_for(&server.uri());

    let all = client.projects(None).await.expect("project.list");
    assert_eq!(all.len(), 3);
    assert_eq!(all[0].id().to_string(), "p-1");

    // Filtering happens client-side, on the same response.
    let filtered = client
        .projects(Some("Unit Testing"))
        .await
        .expect("project.list filtered");
    assert!(
        !filtered.is_empty(),
        "name filter dropped every project: {filtered:?}"
    );
    for p in &filtered {
        assert!(
            p.name().to_lowercase().contains("unit testing"),
            "filter returned unrelated project {}",
            p.name()
        );
    }
}

/// An empty project list is a legitimate response, not an error.
#[tokio::test]
async fn project_list_tolerates_an_empty_result() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("project.list"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!([]))))
        .mount(&server)
        .await;
    assert!(
        client_for(&server.uri())
            .projects(None)
            .await
            .expect("empty list is valid")
            .is_empty()
    );
}

/// `project.get` sends the id as a bare integer, not the `p-` string form.
#[tokio::test]
async fn project_get_sends_a_numeric_id() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api"))
        .and(body_partial_json(json!({
            "method": "project.get",
            "params": { "project_id": 4242 }
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!({
            "id": 4242, "name": "Unit Testing", "description": "ci fixtures"
        }))))
        .mount(&server)
        .await;

    let project = client_for(&server.uri())
        .project(edgefirst_client::ProjectID::from(4242))
        .await
        .expect("project.get");
    assert_eq!(project.id().to_string(), "p-1092");
    assert_eq!(project.name(), "Unit Testing");
}

/// A 403 surfaces as `Error::PermissionDenied` naming the method.
///
/// This is the mapping every method now gets: `map_rpc_error` is applied inside
/// `process_rpc_response`, through which every JSON-RPC response passes. It was
/// previously invoked per call site and only `job.run`, `job.stop` and
/// `job.list` opted in, so the other eighty-two methods returned a raw code.
#[tokio::test]
async fn project_get_maps_403_to_permission_denied() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("project.get"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_error(403, "permission denied")))
        .mount(&server)
        .await;

    let err = client_for(&server.uri())
        .project(edgefirst_client::ProjectID::from(1))
        .await
        .expect_err("403 should fail");
    assert!(
        matches!(&err, Error::PermissionDenied(m) if m == "project.get"),
        "expected PermissionDenied(\"project.get\"), got {err:?}"
    );
}

/// `dataset.list` is scoped by project and renames `createdAt` on the wire.
#[tokio::test]
async fn dataset_list_parses_and_scopes_by_project() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api"))
        .and(body_partial_json(json!({
            "method": "dataset.list",
            "params": { "project_id": 7 }
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!([{
            "id": 3771,
            "project_id": 7,
            "name": "Deer",
            "description": "static fixture",
            "cloud_key": "dvedata/org/datasets/3771",
            "createdAt": "2026-01-02T03:04:05Z"
        }]))))
        .mount(&server)
        .await;

    let datasets = client_for(&server.uri())
        .datasets(edgefirst_client::ProjectID::from(7), None)
        .await
        .expect("dataset.list");
    assert_eq!(datasets.len(), 1);
    assert_eq!(datasets[0].id().to_string(), "ds-ebb");
    assert_eq!(datasets[0].name(), "Deer");
}

/// The tag fields carry `#[serde(default)]`, so a response omitting them still
/// parses.
///
/// Only `tag_id` is genuinely optional on the wire — it is the one tag field
/// the server marks `omitempty`. `tag` and `tag_description` are always emitted,
/// empty-string when untagged. This response omits all three, which is stricter
/// than the server ever is, and that is deliberate: the defaults should hold
/// regardless of which subset arrives.
#[tokio::test]
async fn dataset_get_parses_without_optional_tag_fields() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api"))
        .and(body_partial_json(json!({
            "method": "dataset.get",
            "params": { "dataset_id": 3771 }
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!({
            "id": 3771,
            "project_id": 7,
            "name": "Deer",
            "description": "",
            "cloud_key": "dvedata/org/datasets/3771",
            "createdAt": "2026-01-02T03:04:05Z"
        }))))
        .mount(&server)
        .await;

    let dataset = client_for(&server.uri())
        .dataset(DatasetID::from(3771))
        .await
        .expect("dataset.get without tag fields");
    assert_eq!(dataset.name(), "Deer");
}

/// Code 101 without a task id has no typed variant and must fall through to
/// RpcError -- the TaskNotFound mapping applies only when a task id was
/// supplied by the caller.
#[tokio::test]
async fn dataset_get_101_without_task_id_stays_a_plain_rpc_error() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("dataset.get"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_error(101, "not found in DB")))
        .mount(&server)
        .await;

    let err = client_for(&server.uri())
        .dataset(DatasetID::from(1))
        .await
        .expect_err("101 should fail");
    assert!(
        matches!(err, Error::RpcError(101, _)),
        "expected RpcError(101, _), got {err:?}"
    );
}

/// `auth.verify_token` posts no params and is the call every credentialled
/// entry point makes first.
#[tokio::test]
async fn verify_token_accepts_a_valid_token() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("auth.verify_token"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!({
            "token": "irrelevant-but-present"
        }))))
        .mount(&server)
        .await;

    client_for(&server.uri())
        .verify_token()
        .await
        .expect("verify_token should accept a 200");
}

/// A rejected token surfaces as `PermissionDenied`, which is what callers
/// branch on to decide whether to re-authenticate.
///
/// This is the case that most wanted the central mapping: `verify_token` is the
/// first call every credentialled entry point makes, and before centralisation
/// it returned a bare `RpcError(401, _)`, leaving callers to match the numeric
/// code by hand to tell an expired token from any other failure.
#[tokio::test]
async fn verify_token_maps_401_to_permission_denied() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("auth.verify_token"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_error(401, "token expired")))
        .mount(&server)
        .await;

    let err = client_for(&server.uri())
        .verify_token()
        .await
        .expect_err("401 should fail");
    assert!(
        matches!(&err, Error::PermissionDenied(m) if m == "auth.verify_token"),
        "expected PermissionDenied(\"auth.verify_token\"), got {err:?}"
    );
}

/// 413 maps to the typed variant on an ordinary RPC method, not just on the
/// upload paths that used to special-case it by hand.
#[tokio::test]
async fn rpc_maps_413_to_payload_too_large() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("dataset.list"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_error(413, "too big")))
        .mount(&server)
        .await;

    let err = client_for(&server.uri())
        .datasets(edgefirst_client::ProjectID::from(1), None)
        .await
        .expect_err("413 should fail");
    assert!(
        matches!(&err, Error::PayloadTooLarge { method, .. } if method == "dataset.list"),
        "expected PayloadTooLarge for dataset.list, got {err:?}"
    );
}

/// `job.stop` still maps code 101 to `TaskNotFound`, which the central mapping
/// cannot do on its own: it needs the task id, and `rpc` does not have one.
/// This is the reason `job.stop` keeps a local `map_rpc_error` call while
/// `job.run` and `job.list` dropped theirs.
#[tokio::test]
async fn job_stop_still_maps_101_to_task_not_found() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("job.stop"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_error(101, "Cannot find task")))
        .mount(&server)
        .await;

    let err = client_for(&server.uri())
        .job_stop(TaskID::from(0x5678))
        .await
        .expect_err("101 should fail");
    assert!(
        matches!(&err, Error::TaskNotFound(id) if id.value() == 0x5678),
        "expected TaskNotFound(task-5678), got {err:?}"
    );
}

// ===========================================================================
// samples.list / samples.populate2 — GPS/IMU sensor metadata
//
// `samples.list` returns sensors as an array of single-key objects
// (processSample in bridge_handler.go). `samples.populate2` accepts sensors as
// an object map of type → payload (Samples_Populate). Shapes below follow the
// Go handlers rather than this crate's structs.
// ===========================================================================

/// `samples.list` extracts GPS/IMU from the sensors array the server emits.
#[tokio::test]
#[serial]
async fn samples_list_parses_gps_imu_from_sensors() {
    let server = MockServer::start().await;

    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("label.list"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!([]))))
        .mount(&server)
        .await;

    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("samples.count"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!({ "total": 1 }))))
        .mount(&server)
        .await;

    // processSample builds sensors as []map[string]interface{} with one key
    // per entry. GPS/IMU values are sensor.DataJSON ({"lat","lon"} /
    // {"roll","pitch","yaw"}), not S3 URLs.
    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("samples.list"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!({
            "samples": [{
                "id": 2041133,
                "image_name": "pose_location.png",
                "group_name": "train",
                "width": 100,
                "height": 100,
                "sensors": [
                    {"gps": {"lat": 37.7749, "lon": -122.4194}},
                    {"imu": {"roll": 10.0, "pitch": -5.0, "yaw": 90.0}},
                    {"radar.pcd": "https://example.com/radar.pcd"}
                ]
            }],
            "continue_token": null
        }))))
        .mount(&server)
        .await;

    let samples = client_for(&server.uri())
        .samples(DatasetID::from(1u64), None, &[], &[], &[], None, None)
        .await
        .expect("samples.list with gps/imu should parse");
    assert_eq!(samples.len(), 1);

    let location = samples[0]
        .location()
        .expect("gps/imu sensors should become Sample.location");
    let gps = location.gps.as_ref().expect("gps");
    let imu = location.imu.as_ref().expect("imu");
    assert!((gps.lat - 37.7749).abs() < 1e-6);
    assert!((gps.lon - (-122.4194)).abs() < 1e-6);
    assert!((imu.roll - 10.0).abs() < 1e-6);
    assert!((imu.pitch - (-5.0)).abs() < 1e-6);
    assert!((imu.yaw - 90.0).abs() < 1e-6);

    // Non-location sensors remain files.
    assert_eq!(samples[0].files().len(), 1);
    assert_eq!(samples[0].files()[0].file_type(), "radar.pcd");
}

/// Python/Dataset.samples default `types=[Image]`. The request must still
/// ask for gps/imu so the server does not drop location metadata.
#[tokio::test]
#[serial]
async fn samples_list_image_filter_still_requests_gps_imu() {
    let server = MockServer::start().await;

    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("label.list"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!([]))))
        .mount(&server)
        .await;

    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("samples.count"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!({ "total": 1 }))))
        .mount(&server)
        .await;

    Mock::given(method("POST"))
        .and(path("/api"))
        .and(body_partial_json(json!({
            "method": "samples.list",
            "params": { "types": ["image", "gps", "imu"] }
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!({
            "samples": [{
                "id": 1,
                "image_name": "pose_location.png",
                "sensors": [
                    {"gps": {"lat": 37.7749, "lon": -122.4194}},
                    {"imu": {"roll": 10.0, "pitch": -5.0, "yaw": 90.0}}
                ]
            }],
            "continue_token": null
        }))))
        .expect(1)
        .mount(&server)
        .await;

    let samples = client_for(&server.uri())
        .samples(
            DatasetID::from(1u64),
            None,
            &[],
            &[],
            &[FileType::Image],
            None,
            None,
        )
        .await
        .expect("samples.list with Image+gps+imu types should succeed");
    assert_eq!(samples.len(), 1);
    assert!(samples[0].location().is_some());
}

/// A JSON-RPC error from `samples.list` maps through the shared error path.
#[tokio::test]
#[serial]
async fn samples_list_maps_403_to_permission_denied() {
    let server = MockServer::start().await;

    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("label.list"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!([]))))
        .mount(&server)
        .await;

    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("samples.count"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!({ "total": 1 }))))
        .mount(&server)
        .await;

    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("samples.list"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_error(403, "forbidden")))
        .mount(&server)
        .await;

    let err = client_for(&server.uri())
        .samples(DatasetID::from(1u64), None, &[], &[], &[], None, None)
        .await
        .expect_err("403 should fail");
    assert!(
        matches!(&err, Error::PermissionDenied(m) if m == "samples.list"),
        "expected PermissionDenied(\"samples.list\"), got {err:?}"
    );
}

/// Mounts `label.list` returning `labels` as `(name, index)`, `samples.count`
/// and one `samples.list` page holding `samples`, and returns the samples the
/// client lists.
async fn list_mocked_samples(
    server: &MockServer,
    labels: &[(&str, u64)],
    samples: serde_json::Value,
) -> Vec<Sample> {
    let labels: Vec<_> = labels
        .iter()
        .enumerate()
        .map(|(id, (name, index))| json!({"id": id + 1, "index": index, "name": name}))
        .collect();
    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("label.list"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!(labels))))
        .mount(server)
        .await;

    let total = samples.as_array().map_or(0, Vec::len);
    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("samples.count"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(rpc_result(json!({ "total": total }))),
        )
        .mount(server)
        .await;

    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("samples.list"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!({
            "samples": samples,
            "continue_token": null
        }))))
        .mount(server)
        .await;

    client_for(&server.uri())
        .samples(DatasetID::from(1u64), None, &[], &[], &[], None, None)
        .await
        .expect("samples.list should parse")
}

/// A `samples.list` response without `attributes`, `tracking_id` or geometry
/// scores leaves those fields empty and their dataframe columns absent.
#[tokio::test]
#[serial]
async fn samples_list_without_attributes_tracking_id_or_score_reads_them_as_none() {
    let server = MockServer::start().await;
    let samples = list_mocked_samples(
        &server,
        &[("car", 2), ("person", 0)],
        json!([{
            "id": 10,
            "image_name": "plain.jpg",
            "group_name": "train",
            "width": 100,
            "height": 100,
            "annotations": [
                {
                    "object_reference": "",
                    "label_name": "car",
                    "label_index": 2,
                    "box2d": {"x": 0.1, "y": 0.2, "w": 0.3, "h": 0.4}
                },
                {
                    "object_reference": "obj-2",
                    "label_name": "person",
                    "label_index": 0,
                    "mask": {"polygon": [[[0.25, 0.5], [0.75, 0.5], [0.75, 0.25]]]}
                }
            ]
        }]),
    )
    .await;

    assert_eq!(samples.len(), 1);
    let annotations = samples[0].annotations();
    assert_eq!(annotations.len(), 2);
    for ann in annotations {
        assert_eq!(ann.attributes(), None);
        assert_eq!(ann.truncation(), None);
        assert_eq!(ann.occlusion(), None);
        assert_eq!(ann.tracking_id(), None);
        assert_eq!(ann.box2d_score(), None);
        assert_eq!(ann.polygon_score(), None);
    }
    assert_eq!(annotations[0].object_id(), None);
    assert_eq!(annotations[0].label_index(), Some(2));
    assert!(annotations[0].box2d().is_some());
    assert_eq!(
        annotations[1].object_id().map(String::as_str),
        Some("obj-2")
    );
    assert_eq!(annotations[1].label_index(), Some(0));
    assert!(annotations[1].polygon().is_some());

    #[cfg(feature = "polars")]
    {
        let df = edgefirst_client::samples_dataframe(&samples).unwrap();
        assert_eq!(df.height(), 2);
        for column in [
            "tracking_id",
            "truncation",
            "occlusion",
            "box2d_score",
            "polygon_score",
        ] {
            assert!(
                df.column(column).is_err(),
                "column {column} should be absent"
            );
        }
        let label_index: Vec<Option<u64>> = df
            .column("label_index")
            .unwrap()
            .u64()
            .unwrap()
            .iter()
            .collect();
        assert_eq!(label_index, [Some(2), Some(0)]);
    }
}

/// A `samples.list` response carrying `attributes`, `tracking_id` and
/// per-geometry `score` fills the annotation fields and dataframe columns.
#[tokio::test]
#[serial]
async fn samples_list_reads_attributes_tracking_id_and_geometry_score() {
    let server = MockServer::start().await;
    let samples = list_mocked_samples(
        &server,
        &[("pedestrian", 0), ("car", 3)],
        json!([{
            "id": 20,
            "image_name": "tracked.jpg",
            "group_name": "val",
            "width": 100,
            "height": 100,
            "annotations": [
                {
                    "object_reference": "obj-1",
                    "tracking_id": "track-7",
                    "label_name": "pedestrian",
                    "label_index": 0,
                    "attributes": {"truncation": 0, "occlusion": 2, "difficulty": "hard"},
                    "box2d": {"x": 0.1, "y": 0.2, "w": 0.3, "h": 0.4, "score": 0.75}
                },
                {
                    "object_reference": "obj-2",
                    "label_name": "car",
                    "label_index": 3,
                    "attributes": {"truncation": -1, "occlusion": 1.5},
                    "box2d": {"x": 0.5, "y": 0.5, "w": 0.2, "h": 0.2}
                }
            ]
        }]),
    )
    .await;

    assert_eq!(samples.len(), 1);
    let annotations = samples[0].annotations();
    assert_eq!(annotations.len(), 2);

    let tracked = &annotations[0];
    assert_eq!(tracked.object_id().map(String::as_str), Some("obj-1"));
    assert_eq!(tracked.tracking_id().map(String::as_str), Some("track-7"));
    assert_eq!(tracked.label_index(), Some(0));
    assert_eq!(tracked.truncation(), Some(0));
    assert_eq!(tracked.occlusion(), Some(2));
    assert_eq!(tracked.box2d_score(), Some(0.75));
    let box2d = tracked.box2d().expect("box2d");
    assert!((box2d.left() - 0.1).abs() < 1e-6);
    assert!((box2d.top() - 0.2).abs() < 1e-6);

    let other = &annotations[1];
    assert_eq!(other.tracking_id(), None);
    assert_eq!(other.attributes(), None);
    assert_eq!(other.box2d_score(), None);
    assert_eq!(other.label_index(), Some(3));

    #[cfg(feature = "polars")]
    {
        use polars::prelude::DataType;

        let df = edgefirst_client::samples_dataframe(&samples).unwrap();
        assert_eq!(df.height(), 2);

        let tracking_id = df.column("tracking_id").unwrap();
        assert_eq!(tracking_id.dtype(), &DataType::String);
        let tracking_id: Vec<Option<&str>> = tracking_id.str().unwrap().iter().collect();
        assert_eq!(tracking_id, [Some("track-7"), None]);

        let object_id: Vec<Option<&str>> = df
            .column("object_id")
            .unwrap()
            .str()
            .unwrap()
            .iter()
            .collect();
        assert_eq!(object_id, [Some("obj-1"), Some("obj-2")]);

        let truncation: Vec<Option<u32>> = df
            .column("truncation")
            .unwrap()
            .u32()
            .unwrap()
            .iter()
            .collect();
        assert_eq!(truncation, [Some(0), None]);
        let occlusion: Vec<Option<u32>> = df
            .column("occlusion")
            .unwrap()
            .u32()
            .unwrap()
            .iter()
            .collect();
        assert_eq!(occlusion, [Some(2), None]);

        let score: Vec<Option<f32>> = df
            .column("box2d_score")
            .unwrap()
            .f32()
            .unwrap()
            .iter()
            .collect();
        assert_eq!(score, [Some(0.75), None]);

        let label_index: Vec<Option<u64>> = df
            .column("label_index")
            .unwrap()
            .u64()
            .unwrap()
            .iter()
            .collect();
        assert_eq!(label_index, [Some(0), Some(3)]);
    }
}

/// `samples.populate2` must send GPS/IMU under `sensors` as an object map —
/// the shape Samples_Populate reads (`value.(map[string]interface{})`), not
/// the array `samples.list` returns.
#[tokio::test]
#[serial]
async fn populate_samples_sends_gps_imu_as_sensors_object() {
    let server = MockServer::start().await;

    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("samples.populate2"))
        .and(body_partial_json(json!({
            "method": "samples.populate2",
            "params": {
                "dataset_id": 1,
                "annotation_set_id": 2,
                "samples": [{
                    "sensors": {
                        "gps": {"lat": 37.7749, "lon": -122.4194},
                        "imu": {"roll": 10.0, "pitch": -5.0, "yaw": 90.0}
                    },
                    "files": {
                        "image": "pose_location.png"
                    }
                }]
            }
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!([{
            "uuid": "11111111-1111-1111-1111-111111111111",
            "urls": []
        }]))))
        .expect(1)
        .mount(&server)
        .await;

    let mut sample = Sample::new();
    sample.files = vec![SampleFile::with_filename(
        "image".to_string(),
        "pose_location.png".to_string(),
    )];
    sample.location = Some(Location {
        gps: Some(GpsData {
            lat: 37.7749,
            lon: -122.4194,
        }),
        imu: Some(ImuData {
            roll: 10.0,
            pitch: -5.0,
            yaw: 90.0,
        }),
    });

    let results = client_for(&server.uri())
        .populate_samples(
            DatasetID::from(1u64),
            Some(AnnotationSetID::from(2u64)),
            vec![sample],
            None,
        )
        .await
        .expect("populate2 with gps/imu should succeed");
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].uuid, "11111111-1111-1111-1111-111111111111");
}

/// `samples.populate2` sends `tracking_id` and `attributes` as top-level keys
/// of each annotation, next to `object_reference`.
#[tokio::test]
#[serial]
async fn populate_samples_sends_tracking_id_and_attributes() {
    let server = MockServer::start().await;

    Mock::given(method("POST"))
        .and(path("/api"))
        .and(body_partial_json(json!({
            "method": "samples.populate2",
            "params": {
                "samples": [{
                    "annotations": [{
                        "object_reference": "obj-1",
                        "tracking_id": "track-7",
                        "attributes": {"truncation": 1, "occlusion": 2}
                    }]
                }]
            }
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!([{
            "uuid": "11111111-1111-1111-1111-111111111111",
            "urls": []
        }]))))
        .expect(1)
        .mount(&server)
        .await;

    let mut sample = Sample::new();
    sample.files = vec![SampleFile::with_filename(
        "image".to_string(),
        "tracked.png".to_string(),
    )];
    let mut ann = Annotation::new();
    ann.set_object_id(Some("obj-1".into()));
    ann.set_tracking_id(Some("track-7".into()));
    ann.set_truncation(Some(1));
    ann.set_occlusion(Some(2));
    ann.set_box2d(Some(edgefirst_client::Box2d::new(0.1, 0.1, 0.2, 0.2)));
    sample.annotations = vec![ann];

    let results = client_for(&server.uri())
        .populate_samples(
            DatasetID::from(1u64),
            Some(AnnotationSetID::from(2u64)),
            vec![sample],
            None,
        )
        .await
        .expect("populate2 with tracking_id and attributes should succeed");
    assert_eq!(results.len(), 1);
}

/// Failure path for `samples.populate2` — the server returns a JSON-RPC
/// error when sensors are not an object map (or other validation fails).
#[tokio::test]
#[serial]
async fn populate_samples_maps_json_rpc_error() {
    let server = MockServer::start().await;

    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("samples.populate2"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_error(
            403,
            "sensors not in correct format for sample with index 0",
        )))
        .mount(&server)
        .await;

    let mut sample = Sample::new();
    sample.files = vec![SampleFile::with_filename(
        "image".to_string(),
        "pose_location.png".to_string(),
    )];
    sample.location = Some(Location {
        gps: Some(GpsData {
            lat: 37.7749,
            lon: -122.4194,
        }),
        imu: None,
    });

    let err = client_for(&server.uri())
        .populate_samples(
            DatasetID::from(1u64),
            Some(AnnotationSetID::from(2u64)),
            vec![sample],
            None,
        )
        .await
        .expect_err("populate2 JSON-RPC error should fail");
    assert!(
        matches!(&err, Error::PermissionDenied(m) if m == "samples.populate2"),
        "expected PermissionDenied(\"samples.populate2\"), got {err:?}"
    );
}

/// Annotated populate_samples must pin labels via `label.add2` (with the
/// requested index) before `samples.populate2`. Studio's populate path
/// auto-assigns index 0 for a new name and ignores annotation `label_index`.
#[tokio::test]
#[serial]
async fn populate_samples_precreates_labels_with_indices() {
    let server = MockServer::start().await;

    // First labels() (before add2) is empty so the name is created; later
    // lists return the row at 4242 so apply_label_indices skips label.update.
    struct SequentialLabelList {
        calls: AtomicUsize,
    }
    impl Respond for SequentialLabelList {
        fn respond(&self, _: &Request) -> ResponseTemplate {
            let n = self.calls.fetch_add(1, Ordering::SeqCst);
            if n == 0 {
                ResponseTemplate::new(200).set_body_json(rpc_result(json!([])))
            } else {
                ResponseTemplate::new(200).set_body_json(rpc_result(json!([{
                    "id": 7,
                    "dataset_id": 1,
                    "index": 4242,
                    "name": "pose_loc",
                }])))
            }
        }
    }

    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("label.list"))
        .respond_with(SequentialLabelList {
            calls: AtomicUsize::new(0),
        })
        .mount(&server)
        .await;

    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("label.add2"))
        .and(body_partial_json(json!({
            "method": "label.add2",
            "params": {
                "dataset_id": 1,
                "labels": [{"name": "pose_loc", "index": 4242}]
            }
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!("ok"))))
        .expect(1)
        .mount(&server)
        .await;

    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("samples.populate2"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!([{
            "uuid": "11111111-1111-1111-1111-111111111111",
            "urls": []
        }]))))
        .expect(1)
        .mount(&server)
        .await;

    let mut sample = Sample::new();
    sample.files = vec![SampleFile::with_filename(
        "image".to_string(),
        "pose_location.png".to_string(),
    )];
    let mut ann = Annotation::new();
    ann.set_label(Some("pose_loc".into()));
    ann.set_label_index(Some(4242));
    sample.annotations = vec![ann];

    let results = client_for(&server.uri())
        .populate_samples(
            DatasetID::from(1u64),
            Some(AnnotationSetID::from(2u64)),
            vec![sample],
            None,
        )
        .await
        .expect("populate2 after label pre-create should succeed");
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].uuid, "11111111-1111-1111-1111-111111111111");
}

/// Records warning-level log messages so a test can assert that a warning
/// was emitted. Installed once per test binary; other tests' warnings may be
/// recorded too, so assertions should match on specific message text.
static CAPTURED_WARNINGS: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

struct WarningCapture;

impl log::Log for WarningCapture {
    fn enabled(&self, metadata: &log::Metadata) -> bool {
        metadata.level() <= log::Level::Warn
    }

    fn log(&self, record: &log::Record) {
        if self.enabled(record.metadata()) {
            CAPTURED_WARNINGS
                .lock()
                .unwrap()
                .push(record.args().to_string());
        }
    }

    fn flush(&self) {}
}

fn install_warning_capture() {
    static INIT: std::sync::Once = std::sync::Once::new();
    INIT.call_once(|| {
        log::set_logger(&WarningCapture).expect("no other logger in this test binary");
        log::set_max_level(log::LevelFilter::Warn);
    });
}

/// Flagged annotations never reach Studio, including their labels, and one
/// warning gives the count.
#[tokio::test]
#[serial]
async fn populate_samples_drops_flagged_annotations() {
    install_warning_capture();
    CAPTURED_WARNINGS.lock().unwrap().clear();
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("label.add2"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!("ok"))))
        .expect(0)
        .mount(&server)
        .await;

    struct NoFlaggedRows;
    impl wiremock::Match for NoFlaggedRows {
        fn matches(&self, req: &Request) -> bool {
            let body = String::from_utf8_lossy(&req.body);
            !body.contains("\"others\"")
                && !body.contains("\"ignore\"")
                && !body.contains("\"exclude\"")
        }
    }
    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("samples.populate2"))
        .and(NoFlaggedRows)
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!([{
            "uuid": "11111111-1111-1111-1111-111111111111",
            "urls": []
        }]))))
        .expect(1)
        .mount(&server)
        .await;

    let mut sample = Sample::new();
    sample.files = vec![SampleFile::with_filename(
        "image".to_string(),
        "a.png".to_string(),
    )];
    let mut other = Annotation::new();
    other.set_label(Some("others".into()));
    other.set_label_index(Some(11));
    other.set_exclude(Some(true));
    let mut region = Annotation::new();
    region.set_ignore(Some(true));
    sample.annotations = vec![other, region];

    client_for(&server.uri())
        .populate_samples(
            DatasetID::from(1u64),
            Some(AnnotationSetID::from(2u64)),
            vec![sample],
            None,
        )
        .await
        .expect("populate2 without flagged rows should succeed");

    let flag_warnings: Vec<String> = CAPTURED_WARNINGS
        .lock()
        .unwrap()
        .iter()
        .filter(|m| m.contains("flagged ignore/exclude were not uploaded"))
        .cloned()
        .collect();
    assert_eq!(flag_warnings.len(), 1, "warnings: {flag_warnings:?}");
    assert!(
        flag_warnings[0].starts_with("2 annotations"),
        "unexpected warning: {}",
        flag_warnings[0]
    );
}

/// `import_coco_to_studio` does not upload COCO crowd annotations, does not
/// create categories used only by crowd annotations, and warns once.
#[tokio::test]
#[serial]
async fn import_coco_skips_crowd_annotations_and_their_labels() {
    install_warning_capture();
    CAPTURED_WARNINGS.lock().unwrap().clear();
    let server = MockServer::start().await;

    struct MentionsCrowdOnly;
    impl wiremock::Match for MentionsCrowdOnly {
        fn matches(&self, req: &Request) -> bool {
            String::from_utf8_lossy(&req.body).contains("crowdonly")
        }
    }
    Mock::given(method("POST"))
        .and(path("/api"))
        .and(MentionsCrowdOnly)
        .respond_with(ResponseTemplate::new(500))
        .with_priority(1)
        .expect(0)
        .mount(&server)
        .await;

    struct SequentialLabelList {
        calls: AtomicUsize,
    }
    impl Respond for SequentialLabelList {
        fn respond(&self, _: &Request) -> ResponseTemplate {
            let n = self.calls.fetch_add(1, Ordering::SeqCst);
            if n == 0 {
                ResponseTemplate::new(200).set_body_json(rpc_result(json!([])))
            } else {
                ResponseTemplate::new(200).set_body_json(rpc_result(json!([{
                    "id": 7,
                    "dataset_id": 1,
                    "index": 1,
                    "name": "person",
                }])))
            }
        }
    }
    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("label.list"))
        .respond_with(SequentialLabelList {
            calls: AtomicUsize::new(0),
        })
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("label.add2"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!("ok"))))
        .expect(1)
        .mount(&server)
        .await;

    struct CountBoxes;
    impl wiremock::Match for CountBoxes {
        fn matches(&self, req: &Request) -> bool {
            let body = String::from_utf8_lossy(&req.body);
            body.matches("\"box2d\"").count() == 1 && !body.contains("\"ignore\":true")
        }
    }
    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("samples.populate2"))
        .and(CountBoxes)
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!([{
            "uuid": "11111111-1111-1111-1111-111111111111",
            "urls": []
        }]))))
        .expect(1)
        .mount(&server)
        .await;

    let dir = tempfile::tempdir().unwrap();
    let coco_path = dir.path().join("instances.json");
    std::fs::write(
        &coco_path,
        r#"{
            "images": [{"id": 1, "width": 640, "height": 480, "file_name": "a.jpg"}],
            "annotations": [
                {"id": 1, "image_id": 1, "category_id": 1, "bbox": [10, 20, 100, 80], "area": 8000, "iscrowd": 0},
                {"id": 2, "image_id": 1, "category_id": 1, "bbox": [200, 20, 50, 40], "area": 2000, "iscrowd": 1},
                {"id": 3, "image_id": 1, "category_id": 2, "bbox": [300, 20, 50, 40], "area": 2000, "iscrowd": 1}
            ],
            "categories": [
                {"id": 1, "name": "person"},
                {"id": 2, "name": "crowdonly"}
            ]
        }"#,
    )
    .unwrap();

    let options = edgefirst_client::coco::CocoImportOptions {
        include_masks: false,
        include_images: false,
        resume: false,
        ..Default::default()
    };
    let result = edgefirst_client::coco::import_coco_to_studio(
        &client_for(&server.uri()),
        &coco_path,
        DatasetID::from(1u64),
        AnnotationSetID::from(2u64),
        &options,
        None,
    )
    .await
    .expect("import without crowd rows should succeed");
    assert_eq!(result.imported, 1);

    let flag_warnings: Vec<String> = CAPTURED_WARNINGS
        .lock()
        .unwrap()
        .iter()
        .filter(|m| m.contains("flagged ignore/exclude were not uploaded"))
        .cloned()
        .collect();
    assert_eq!(flag_warnings.len(), 1, "warnings: {flag_warnings:?}");
    assert!(
        flag_warnings[0].starts_with("2 annotations"),
        "unexpected warning: {}",
        flag_warnings[0]
    );
}

// ---------------------------------------------------------------------------
// snapshots.create contract
// ---------------------------------------------------------------------------

/// Stub `annotation_sets` so `create_snapshot_from_dataset` can resolve a
/// default set before it reaches `snapshots.create`.
async fn mock_default_annotation_set(server: &MockServer) {
    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("annset.list"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!([{
            "id": 2,
            "dataset_id": 1,
            "name": "annotations",
            "description": "default",
        }]))))
        .mount(server)
        .await;
}

#[tokio::test]
#[serial]
async fn create_snapshot_from_dataset_rejects_zero_id() {
    // Newer Studio servers dispatch a batch job from `snapshots.create` and
    // answer with id 0, no task id, and the job handle in `cloud_instance_id`.
    // Taken at face value that renders as the sentinel "ss-0" and every later
    // call fails with "Can not find snapshot", well away from the real cause.
    // The error must name the job that WAS started, so the operator can find
    // it, rather than implying nothing happened.
    let server = MockServer::start().await;
    mock_default_annotation_set(&server).await;

    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("snapshots.create"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!({
            "id": 0,
            "cloud_instance_id": "batch-job-7f3a",
        }))))
        .mount(&server)
        .await;

    let err = client_for(&server.uri())
        .create_snapshot_from_dataset(DatasetID::from(1u64), "backup", None)
        .await
        .expect_err("id 0 must not be reported as a created snapshot");

    let Error::UnexpectedResponse(msg) = &err else {
        panic!("expected UnexpectedResponse, got {err:?}");
    };
    // The message has to name the call and surface the batch job, or it is no
    // better than the downstream "Can not find snapshot" it replaces.
    assert!(msg.contains("snapshots.create"), "got {msg}");
    assert!(msg.contains("batch-job-7f3a"), "got {msg}");
}

#[tokio::test]
#[serial]
async fn create_snapshot_from_dataset_accepts_real_id() {
    let server = MockServer::start().await;
    mock_default_annotation_set(&server).await;

    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("snapshots.create"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(rpc_result(json!({ "id": 0x81f, "task_id": 0x31a0 }))),
        )
        .mount(&server)
        .await;

    let result = client_for(&server.uri())
        .create_snapshot_from_dataset(DatasetID::from(1u64), "backup", None)
        .await
        .expect("a real snapshot id must still be accepted");

    assert_eq!(result.id.to_string(), "ss-81f");
    assert!(result.task_id.is_some());
}

// ---------------------------------------------------------------------------
// ValidationSession::set_platform
// ---------------------------------------------------------------------------

#[tokio::test]
async fn validation_session_set_platform_sends_session_id_and_platform() {
    let server = MockServer::start().await;
    let session = mock_validation_session(&server, 2707).await;
    let platform = json!({
        "schema_version": 2,
        "host": { "hostname": "imx95-frdm" },
        "processor": { "cpu": { "cores": 6 } },
    });

    Mock::given(method("POST"))
        .and(path("/api"))
        .and(body_partial_json(json!({
            "method": "validate.session.set_platform",
            "params": { "validate_session_id": 2707, "platform": platform },
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!({
            "validate_session_id": "v-a93",
            "platform_instance_id": 0,
            "detected_platform": platform,
        }))))
        .expect(1)
        .mount(&server)
        .await;

    session
        .set_platform(&client_for(&server.uri()), platform.clone())
        .await
        .expect("set_platform via mock");
}

#[tokio::test]
async fn validation_session_set_platform_surfaces_rejection() {
    let server = MockServer::start().await;
    let session = mock_validation_session(&server, 2707).await;

    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("validate.session.set_platform"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(rpc_error(3, "unsupported schema version: 3")),
        )
        .mount(&server)
        .await;

    let err = session
        .set_platform(&client_for(&server.uri()), json!({ "schema_version": 3 }))
        .await
        .expect_err("a rejected platform must be an error");
    assert!(
        matches!(&err, Error::RpcError(3, msg) if msg.contains("unsupported schema version: 3")),
        "expected bad-request RpcError naming the version, got {err:?}"
    );
}

// ---------------------------------------------------------------------------
// `Client::recycle_bin` / `Client::purge_recycle_bin`
// ---------------------------------------------------------------------------

/// A `recycle.list` result shaped like dve-database's `Recycle_List`: each
/// category is the full entity serialized by Go, `deleted` is a Go
/// `time.Time` (nanoseconds and a local offset), a category whose query found
/// nothing is `null`, and validation sessions carry no `name`.
fn recycle_list_json() -> serde_json::Value {
    json!({
        "projects": [{
            "id": 0x2, "name": "Old project", "description": "",
            "deleted": "2026-10-01T09:00:00.123456789-06:00"
        }],
        "datasets": [
            {
                "id": 0x1a, "name": "Deer copy", "description": "",
                "project_id": 0x2, "deleted": "2026-10-02T08:00:00Z"
            },
            {
                "id": 0x1b, "name": "Older", "description": "",
                "project_id": 0x2, "deleted": "2026-09-01T08:00:00Z"
            }
        ],
        "annotation_sets": null,
        "experiments": [],
        "training_sessions": null,
        "automated_tasks": [],
        "validate_sessions": [{
            "id": 0x5, "description": "val run", "dataset_id": 0x1a,
            "project_id": 0x2, "deleted": "2026-10-02T07:00:00Z",
            "params": {}, "results": null
        }]
    })
}

#[tokio::test]
async fn recycle_bin_requests_every_type_over_all_time() {
    let server = MockServer::start().await;

    // Recycle_List lists *live* items when deleted_start/deleted_end are
    // absent, so the client must always send a range.
    Mock::given(method("POST"))
        .and(path("/api"))
        .and(body_partial_json(json!({
            "method": "recycle.list",
            "params": {
                "types": ["project", "dataset", "annset", "experiment", "train-session", "validate"],
                "deleted_start": "1900-01-01T00:00:00Z"
            }
        })))
        .and(|req: &Request| {
            let body: serde_json::Value = serde_json::from_slice(&req.body).unwrap_or_default();
            body["params"]["deleted_end"]
                .as_str()
                .is_some_and(|end| chrono::DateTime::parse_from_rfc3339(end).is_ok())
        })
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(recycle_list_json())))
        .mount(&server)
        .await;

    let client = client_for(&server.uri());
    let items = client.recycle_bin().await.expect("recycle.list via mock");

    let summary: Vec<(String, &str)> = items
        .iter()
        .map(|item| (item.id().to_string(), item.name()))
        .collect();
    assert_eq!(
        summary,
        vec![
            ("ds-1a".to_string(), "Deer copy"),
            ("v-5".to_string(), "val run"),
            ("p-2".to_string(), "Old project"),
            ("ds-1b".to_string(), "Older"),
        ],
        "items flattened across categories, most recently deleted first"
    );
    assert_eq!(
        items[0].id(),
        RecycleBinItemID::Dataset(DatasetID::from(0x1a))
    );
    assert_eq!(
        items[2].deleted().to_rfc3339(),
        "2026-10-01T15:00:00.123456789+00:00"
    );
}

#[tokio::test]
async fn recycle_bin_surfaces_rpc_error() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("recycle.list"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(rpc_error(101, "Missing or invalid type")),
        )
        .mount(&server)
        .await;

    let client = client_for(&server.uri());
    let err = client
        .recycle_bin()
        .await
        .expect_err("expected RPC failure");
    assert!(
        matches!(err, Error::RpcError(101, _)),
        "expected RpcError(101), got {err:?}"
    );
}

#[tokio::test]
async fn purge_recycle_bin_sends_prefixed_item_ids() {
    let server = MockServer::start().await;

    // Recycle_Purge splits each item_ids entry on '-' and decodes the hex
    // part, so ids must be prefixed strings, not the bare integers the
    // typed IDs serialize to.
    Mock::given(method("POST"))
        .and(path("/api"))
        .and(body_partial_json(json!({
            "method": "recycle.purge",
            "params": { "item_ids": ["ds-1a", "p-2", "t-10000"] }
        })))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(rpc_result(json!("purging complete"))),
        )
        .expect(1)
        .mount(&server)
        .await;

    let client = client_for(&server.uri());
    client
        .purge_recycle_bin(&[
            DatasetID::from(0x1a).into(),
            ProjectID::from(0x2).into(),
            TrainingSessionID::from(0x10000).into(),
        ])
        .await
        .expect("recycle.purge via mock");
}

#[tokio::test]
async fn purge_recycle_bin_maps_permission_denied() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("recycle.purge"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(rpc_error(403, "permission denied: ds-1a: no access")),
        )
        .mount(&server)
        .await;

    let client = client_for(&server.uri());
    let err = client
        .purge_recycle_bin(&[DatasetID::from(0x1a).into()])
        .await
        .expect_err("expected permission failure");
    assert!(
        matches!(err, Error::PermissionDenied(_)),
        "expected PermissionDenied, got {err:?}"
    );
}

#[tokio::test]
async fn purge_recycle_bin_with_no_items_makes_no_request() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("recycle.purge"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(rpc_result(json!("purging complete"))),
        )
        .expect(0)
        .mount(&server)
        .await;

    let client = client_for(&server.uri());
    client
        .purge_recycle_bin(&[])
        .await
        .expect("empty purge is a no-op");
}

/// UUID the populate mocks answer with; samples that expect an upload use it
/// so the client matches the presigned URL back to their file.
const POPULATE_UUID: &str = "11111111-1111-1111-1111-111111111111";

/// Writes `name` into `dir` and returns an image `SampleFile` for its path.
fn local_image(dir: &std::path::Path, name: &str) -> SampleFile {
    let path = dir.join(name);
    std::fs::write(&path, b"not really an image").unwrap();
    SampleFile::with_filename("image".to_string(), path.to_string_lossy().into_owned())
}

/// Mounts a `samples.populate2` mock that must see `files.image == expected`
/// and returns a presigned URL for it, plus the PUT that URL must receive.
async fn mock_populate_expecting_image(server: &MockServer, expected: &str) {
    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("samples.populate2"))
        .and(body_partial_json(json!({
            "params": { "samples": [{ "files": { "image": expected } }] }
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!([{
            "uuid": POPULATE_UUID,
            "urls": [{
                "filename": expected,
                "key": format!("ds/{expected}"),
                "url": format!("{}/upload/{expected}", server.uri()),
            }]
        }]))))
        .expect(1)
        .mount(server)
        .await;
    Mock::given(method("PUT"))
        .and(path(format!("/upload/{expected}")))
        .respond_with(ResponseTemplate::new(200))
        .expect(1)
        .mount(server)
        .await;
}

async fn populate_one(server: &MockServer, sample: Sample) -> Result<(), Error> {
    client_for(&server.uri())
        .populate_samples(DatasetID::from(1u64), None, vec![sample], None)
        .await
        .map(|_| ())
}

/// A sample's `image_name` is the name Studio stores the image under: it is
/// sent as `files.image` and the local file is uploaded to that name's URL.
#[tokio::test]
#[serial]
async fn populate_samples_uploads_image_under_image_name() {
    let server = MockServer::start().await;
    mock_dataset_sequences(&server, &[], 1).await;
    mock_populate_expecting_image(&server, "frame_000001.jpg").await;

    let dir = tempfile::tempdir().unwrap();
    let mut sample = Sample::new();
    sample.uuid = Some(POPULATE_UUID.to_string());
    sample.image_name = Some("frame_000001.jpg".to_string());
    sample.sequence_name = Some("seqA".to_string());
    sample.frame_number = Some(1);
    sample.files = vec![local_image(dir.path(), "seqA_1.jpg")];

    populate_one(&server, sample)
        .await
        .expect("populate with image_name should succeed");
}

/// An `image_name` without an extension (as COCO import sets it) takes the
/// attached file's extension.
#[tokio::test]
#[serial]
async fn populate_samples_extensionless_image_name_takes_file_extension() {
    let server = MockServer::start().await;
    mock_populate_expecting_image(&server, "frame_7.png").await;

    let dir = tempfile::tempdir().unwrap();
    let mut sample = Sample::new();
    sample.uuid = Some(POPULATE_UUID.to_string());
    sample.image_name = Some("frame_7".to_string());
    sample.files = vec![local_image(dir.path(), "capture.png")];

    populate_one(&server, sample)
        .await
        .expect("populate with extensionless image_name should succeed");
}

/// An `image_name` whose extension differs from the file's is not used: the
/// file keeps its own name and a warning says so.
#[tokio::test]
#[serial]
async fn populate_samples_image_name_extension_mismatch_keeps_file_name() {
    install_warning_capture();
    CAPTURED_WARNINGS.lock().unwrap().clear();
    let server = MockServer::start().await;
    mock_populate_expecting_image(&server, "capture.jpg").await;

    let dir = tempfile::tempdir().unwrap();
    let mut sample = Sample::new();
    sample.uuid = Some(POPULATE_UUID.to_string());
    sample.image_name = Some("frame.png".to_string());
    sample.files = vec![local_image(dir.path(), "capture.jpg")];

    populate_one(&server, sample)
        .await
        .expect("populate with mismatched image_name should succeed");

    let warnings = CAPTURED_WARNINGS.lock().unwrap().clone();
    assert!(
        warnings
            .iter()
            .any(|m| m.contains("frame.png") && m.contains("capture.jpg")),
        "expected a warning naming both files, got {warnings:?}"
    );
}

/// Two samples that would be stored under the same name in the same sequence
/// are rejected before `samples.populate2`, which would silently keep only
/// the first. The same name in different sequences is allowed, including
/// sequences given only by name.
#[tokio::test]
#[serial]
async fn populate_samples_rejects_duplicate_image_names_in_a_sequence() {
    let server = MockServer::start().await;
    mock_dataset_sequences(&server, &[("seqA", "uuid-a"), ("seqB", "uuid-b")], 3).await;
    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("samples.populate2"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!([]))))
        .expect(1)
        .mount(&server)
        .await;

    let dir = tempfile::tempdir().unwrap();
    let make = |seq: &str, seq_uuid: Option<&str>, file: &str| {
        let mut sample = Sample::new();
        sample.image_name = Some("frame.jpg".to_string());
        sample.sequence_name = Some(seq.to_string());
        sample.sequence_uuid = seq_uuid.map(str::to_string);
        sample.files = vec![local_image(dir.path(), file)];
        sample
    };
    let client = client_for(&server.uri());
    let populate =
        |samples: Vec<Sample>| client.populate_samples(DatasetID::from(1u64), None, samples, None);

    let err = populate(vec![
        make("seqA", Some("uuid-a"), "a.jpg"),
        make("seqA", Some("uuid-a"), "b.jpg"),
    ])
    .await
    .expect_err("duplicate names in one sequence must be rejected");
    assert!(
        matches!(&err, Error::InvalidParameters(m) if m.contains("seqA/frame.jpg")),
        "expected InvalidParameters naming seqA/frame.jpg, got {err:?}"
    );

    let err = populate(vec![
        make("seqA", None, "a.jpg"),
        make("seqA", None, "b.jpg"),
    ])
    .await
    .expect_err("duplicate names in a sequence given by name must be rejected");
    assert!(
        matches!(&err, Error::InvalidParameters(m) if m.contains("seqA/frame.jpg")),
        "expected InvalidParameters naming seqA/frame.jpg, got {err:?}"
    );

    populate(vec![
        make("seqA", None, "a.jpg"),
        make("seqB", None, "b.jpg"),
    ])
    .await
    .expect("the same name in different sequences is allowed");
}

/// A renamed image must not take the name of another file in the same
/// sample: both would be queued and stored under one name, and one upload
/// would overwrite the other.
#[tokio::test]
#[serial]
async fn populate_samples_rejects_duplicate_file_names_in_a_sample() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("samples.populate2"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!([]))))
        .expect(0)
        .mount(&server)
        .await;

    let images = tempfile::tempdir().unwrap();
    let depth = tempfile::tempdir().unwrap();
    let mut sample = Sample::new();
    sample.image_name = Some("frame.png".to_string());
    let depth_path = depth.path().join("frame.png");
    std::fs::write(&depth_path, b"depth").unwrap();
    sample.files = vec![
        local_image(images.path(), "capture.png"),
        SampleFile::with_filename(
            "depth".to_string(),
            depth_path.to_string_lossy().into_owned(),
        ),
    ];

    let err = populate_one(&server, sample)
        .await
        .expect_err("two files named frame.png in one sample must be rejected");
    assert!(
        matches!(&err, Error::InvalidParameters(m) if m.contains("frame.png")),
        "expected InvalidParameters naming frame.png, got {err:?}"
    );
}

/// Studio skips a sample whose image name is already in the dataset and
/// leaves it out of the `samples.populate2` result. Each sample sent but
/// not returned is reported in one warning.
#[tokio::test]
#[serial]
async fn populate_samples_warns_about_samples_studio_skipped() {
    install_warning_capture();
    CAPTURED_WARNINGS.lock().unwrap().clear();
    let server = MockServer::start().await;
    mock_dataset_sequences(&server, &[("seqA", "uuid-a")], 1).await;
    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("samples.populate2"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!([{
            "uuid": POPULATE_UUID,
            "urls": []
        }]))))
        .expect(1)
        .mount(&server)
        .await;

    let dir = tempfile::tempdir().unwrap();
    let mut kept = Sample::new();
    kept.uuid = Some(POPULATE_UUID.to_string());
    kept.files = vec![local_image(dir.path(), "new.jpg")];
    let mut skipped = Sample::new();
    skipped.sequence_name = Some("seqA".to_string());
    skipped.sequence_uuid = Some("uuid-a".to_string());
    skipped.files = vec![local_image(dir.path(), "existing.jpg")];

    let results = client_for(&server.uri())
        .populate_samples(DatasetID::from(1u64), None, vec![kept, skipped], None)
        .await
        .expect("a skipped sample is a warning, not an error");
    assert_eq!(results.len(), 1);

    let warnings: Vec<String> = CAPTURED_WARNINGS
        .lock()
        .unwrap()
        .iter()
        .filter(|m| m.contains("skipped"))
        .cloned()
        .collect();
    assert_eq!(warnings.len(), 1, "warnings: {warnings:?}");
    assert!(
        warnings[0].contains("seqA/existing.jpg") && !warnings[0].contains("new.jpg"),
        "warning should name only the skipped sample: {warnings:?}"
    );
}

/// The derived `sequence_uuid` of `seqA` in dataset 1.
const SEQ_A_UUID: &str = "8882ff41-caf7-512e-b999-970290aa1bd1";

/// Mounts a `sequences.list` mock for dataset 1 returning `sequences`, as
/// `(name, uuid)`, that must be called `times` times.
async fn mock_dataset_sequences(server: &MockServer, sequences: &[(&str, &str)], times: u64) {
    let body: Vec<serde_json::Value> = sequences
        .iter()
        .enumerate()
        .map(|(i, (name, uuid))| json!({ "id": i + 1, "name": name, "uuid": uuid }))
        .collect();
    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("sequences.list"))
        .and(body_partial_json(json!({ "params": { "dataset_id": 1 } })))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!(body))))
        .expect(times)
        .mount(server)
        .await;
}

fn sequence_sample(name: Option<&str>, uuid: Option<&str>) -> Sample {
    let mut s = Sample::new();
    s.sequence_name = name.map(str::to_string);
    s.sequence_uuid = uuid.map(str::to_string);
    s
}

/// Studio looks a `sequence_uuid` up across all datasets, so a sample is sent
/// with a UUID of the target dataset's sequences or the one derived from the
/// dataset and its `sequence_name`. A name-only sample joins the dataset's
/// sequence of that name, and a UUID from elsewhere is replaced with a
/// warning naming it.
#[tokio::test]
#[serial]
async fn populate_samples_resolves_sequence_uuids_against_the_dataset() {
    install_warning_capture();
    CAPTURED_WARNINGS.lock().unwrap().clear();
    let server = MockServer::start().await;
    mock_dataset_sequences(&server, &[("seqC", "studio-c"), ("seqD", "studio-d")], 1).await;
    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("samples.populate2"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!([]))))
        .expect(1)
        .mount(&server)
        .await;

    client_for(&server.uri())
        .populate_samples(
            DatasetID::from(1u64),
            None,
            vec![
                sequence_sample(Some("seqA"), None),
                sequence_sample(Some("seqB"), None),
                sequence_sample(Some("seqC"), None),
                sequence_sample(Some("seqD"), Some("studio-d")),
                sequence_sample(Some("seqA"), Some("copied-uuid")),
                sequence_sample(None, None),
            ],
            None,
        )
        .await
        .expect("populate should succeed");

    let requests = server.received_requests().await.unwrap();
    let populate = requests
        .iter()
        .map(|r| serde_json::from_slice::<serde_json::Value>(&r.body).unwrap())
        .find(|b| b["method"] == "samples.populate2")
        .unwrap();
    let sent: Vec<Option<&str>> = populate["params"]["samples"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s.get("sequence_uuid").and_then(|u| u.as_str()))
        .collect();
    assert_eq!(
        sent,
        [
            Some(SEQ_A_UUID),
            Some("d9ba2a40-e8d2-5239-85d2-6acc29aa9389"),
            Some("studio-c"),
            Some("studio-d"),
            Some(SEQ_A_UUID),
            None
        ]
    );

    let warnings = CAPTURED_WARNINGS.lock().unwrap().clone();
    assert!(
        warnings.iter().any(|m| m.contains("copied-uuid")),
        "expected a warning naming the replaced sequence_uuid, got {warnings:?}"
    );
}

/// A `sequence_uuid` that is not one of the dataset's sequences, on a sample
/// without a `sequence_name` to file it under instead, is rejected before
/// anything is uploaded.
#[tokio::test]
#[serial]
async fn populate_samples_rejects_foreign_sequence_uuid_without_name() {
    let server = MockServer::start().await;
    mock_dataset_sequences(&server, &[], 1).await;
    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("samples.populate2"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!([]))))
        .expect(0)
        .mount(&server)
        .await;

    let err = populate_one(&server, sequence_sample(None, Some("copied-uuid")))
        .await
        .expect_err("a foreign sequence_uuid without a name must be rejected");
    assert!(
        matches!(&err, Error::InvalidParameters(m) if m.contains("copied-uuid")),
        "expected InvalidParameters naming copied-uuid, got {err:?}"
    );
}

/// Samples whose `sequence_uuid` is already the one derived from the dataset
/// and their `sequence_name` need no `sequences.list` lookup.
#[tokio::test]
#[serial]
async fn populate_samples_skips_sequence_lookup_for_derived_uuids() {
    let server = MockServer::start().await;
    mock_dataset_sequences(&server, &[], 0).await;
    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("samples.populate2"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!([]))))
        .expect(1)
        .mount(&server)
        .await;

    populate_one(&server, sequence_sample(Some("seqA"), Some(SEQ_A_UUID)))
        .await
        .expect("populate should succeed");
}

/// The duplicate-name check keys each image on its resolved `sequence_uuid`,
/// so samples given only a UUID of the dataset's sequences are checked in
/// that sequence, whether or not they also have a `sequence_name`.
#[tokio::test]
#[serial]
async fn populate_samples_checks_duplicate_names_by_sequence_uuid() {
    let server = MockServer::start().await;
    mock_dataset_sequences(&server, &[("seqA", "uuid-a"), ("seqB", "uuid-b")], 2).await;
    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("samples.populate2"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!([]))))
        .expect(1)
        .mount(&server)
        .await;

    let dir = tempfile::tempdir().unwrap();
    let make = |seq: Option<&str>, seq_uuid: &str, file: &str| {
        let mut sample = sequence_sample(seq, Some(seq_uuid));
        sample.image_name = Some("frame.jpg".to_string());
        sample.files = vec![local_image(dir.path(), file)];
        sample
    };
    let client = client_for(&server.uri());
    let populate =
        |samples: Vec<Sample>| client.populate_samples(DatasetID::from(1u64), None, samples, None);

    let err = populate(vec![
        make(Some("seqA"), "uuid-a", "a.jpg"),
        make(None, "uuid-a", "b.jpg"),
    ])
    .await
    .expect_err("the same name in one sequence, named or not, must be rejected");
    assert!(
        matches!(&err, Error::InvalidParameters(m) if m.contains("seqA/frame.jpg")),
        "expected InvalidParameters naming seqA/frame.jpg, got {err:?}"
    );

    populate(vec![
        make(None, "uuid-a", "a.jpg"),
        make(None, "uuid-b", "b.jpg"),
    ])
    .await
    .expect("the same name in different sequences given by UUID is allowed");
}

// ---------------------------------------------------------------------------
// Dataset groups: summary, create, rename, delete
// ---------------------------------------------------------------------------

#[tokio::test]
async fn group_summary_parses_response() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api"))
        .and(body_partial_json(json!({
            "method": "groups.summary",
            "params": {"dataset_id": 1}
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!({
            "total": 6,
            "ungrouped": 1,
            "groups": [{"id": 1, "name": "train", "images": 4, "sequences": 2}],
            "mixed_sequences": 1
        }))))
        .expect(1)
        .mount(&server)
        .await;

    let client = client_for(&server.uri());
    let summary = client
        .group_summary(DatasetID::from(1))
        .await
        .expect("groups.summary");
    assert_eq!(summary.total, 6);
    assert_eq!(summary.ungrouped, 1);
    assert_eq!(summary.groups[0].name, "train");
    assert_eq!(summary.groups[0].sequences, 2);
    assert_eq!(summary.mixed_sequences, 1);
}

#[tokio::test]
async fn create_groups_sends_zero_splits() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api"))
        .and(body_partial_json(json!({"method": "groups.create"})))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!([
            {"id": 1, "dataset_id": 1, "name": "train"},
            {"id": 2, "dataset_id": 1, "name": "val"},
            {"id": 3, "dataset_id": 1, "name": "test"}
        ]))))
        .expect(1)
        .mount(&server)
        .await;

    let client = client_for(&server.uri());
    let groups = client
        .create_groups(DatasetID::from(1), &["train", "val", "test"])
        .await
        .expect("groups.create");
    assert_eq!(groups.len(), 3);
    assert_eq!(groups[2].name, "test");

    let requests = server.received_requests().await.unwrap();
    let body: serde_json::Value = serde_json::from_slice(&requests[0].body).unwrap();
    assert_eq!(
        body["params"],
        json!({
            "dataset_id": 1,
            "group_names": ["train", "val", "test"],
            "group_splits": [0.0, 0.0, 0.0]
        })
    );
}

#[tokio::test]
async fn rename_group_sends_name_key() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api"))
        .and(body_partial_json(json!({
            "method": "groups.update",
            "params": {"group_id": 7, "name": "holdout"}
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(
            json!({"id": 7, "dataset_id": 1, "name": "holdout"}),
        )))
        .expect(1)
        .mount(&server)
        .await;

    let client = client_for(&server.uri());
    let group = client
        .rename_group(7, "holdout")
        .await
        .expect("groups.update");
    assert_eq!(group.id, 7);
    assert_eq!(group.name, "holdout");

    let requests = server.received_requests().await.unwrap();
    let body: serde_json::Value = serde_json::from_slice(&requests[0].body).unwrap();
    assert_eq!(body["params"], json!({"group_id": 7, "name": "holdout"}));
}

#[tokio::test]
async fn delete_group_returns_ungrouped() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api"))
        .and(body_partial_json(json!({
            "method": "groups.delete",
            "params": {"group_id": 7}
        })))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(rpc_result(json!({"group_id": 7, "ungrouped": 12}))),
        )
        .expect(1)
        .mount(&server)
        .await;

    let client = client_for(&server.uri());
    let ungrouped = client.delete_group(7).await.expect("groups.delete");
    assert_eq!(ungrouped, 12);
}

#[tokio::test]
async fn delete_group_string_reply_reports_old_server() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api"))
        .and(body_partial_json(json!({"method": "groups.delete"})))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!("Group deleted"))))
        .expect(1)
        .mount(&server)
        .await;

    let client = client_for(&server.uri());
    let err = client.delete_group(7).await.unwrap_err();
    assert!(
        matches!(&err, Error::InvalidParameters(m) if m.contains("was deleted") && m.contains("too old")),
        "unexpected error: {err:?}"
    );
}

#[tokio::test]
async fn new_group_methods_report_unsupported_server() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(rpc_error(10, "Invalid Method 'groups.summary'")),
        )
        .mount(&server)
        .await;

    let client = client_for(&server.uri());
    let check = |err: Error, method: &str| match err {
        Error::RpcError(10, msg) => {
            assert!(msg.contains("not supported by this Studio server"), "{msg}");
            assert!(msg.starts_with(method), "{msg}");
        }
        other => panic!("unexpected error: {other:?}"),
    };
    check(
        client.group_summary(DatasetID::from(1)).await.unwrap_err(),
        "groups.summary",
    );
    check(
        client
            .create_groups(DatasetID::from(1), &["a"])
            .await
            .unwrap_err(),
        "groups.create",
    );
    check(
        client.rename_group(1, "a").await.unwrap_err(),
        "groups.update",
    );
    check(client.delete_group(1).await.unwrap_err(), "groups.delete");
}

// ---------------------------------------------------------------------------
// Dataset groups: split
// ---------------------------------------------------------------------------

fn split_targets() -> Vec<SplitTarget> {
    vec![
        SplitTarget {
            name: "train".into(),
            percent: 70.0,
        },
        SplitTarget {
            name: "val".into(),
            percent: 20.0,
        },
        SplitTarget {
            name: "test".into(),
            percent: 10.0,
        },
    ]
}

fn split_report_body() -> serde_json::Value {
    json!({
        "seed": "abc",
        "scope": "ungrouped",
        "groups": [
            {"id": null, "name": "train", "created": false, "target_percent": 70.0,
             "achieved_percent": 0.0, "images": 0, "sequences": 0},
            {"id": 5, "name": "val", "created": true, "target_percent": 20.0,
             "achieved_percent": 66.7, "images": 4, "sequences": 2},
            {"id": 6, "name": "test", "created": false, "target_percent": 10.0,
             "achieved_percent": 33.3, "images": 2, "sequences": 1}
        ],
        "ungrouped": 3,
        "skipped_mixed_sequences": 2
    })
}

#[tokio::test]
async fn split_groups_ungrouped_request_shape() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api"))
        .and(body_partial_json(json!({"method": "groups.split"})))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(split_report_body())))
        .expect(1)
        .mount(&server)
        .await;

    let client = client_for(&server.uri());
    client
        .split_groups(
            DatasetID::from(1),
            &split_targets(),
            &SplitScope::Ungrouped,
            None,
            false,
        )
        .await
        .expect("groups.split");

    let requests = server.received_requests().await.unwrap();
    let body: serde_json::Value = serde_json::from_slice(&requests[0].body).unwrap();
    assert_eq!(
        body["params"],
        json!({
            "dataset_id": 1,
            "groups": [
                {"name": "train", "percent": 70.0},
                {"name": "val", "percent": 20.0},
                {"name": "test", "percent": 10.0}
            ],
            "scope": "ungrouped",
            "dry_run": false
        })
    );
}

#[tokio::test]
async fn split_groups_groups_scope_request_shape() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api"))
        .and(body_partial_json(json!({"method": "groups.split"})))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(split_report_body())))
        .expect(2)
        .mount(&server)
        .await;

    let client = client_for(&server.uri());
    client
        .split_groups(
            DatasetID::from(1),
            &split_targets(),
            &SplitScope::Groups {
                from: vec!["train".into(), "val".into()],
                include_ungrouped: false,
            },
            Some("s1"),
            true,
        )
        .await
        .expect("groups.split");
    client
        .split_groups(
            DatasetID::from(1),
            &split_targets(),
            &SplitScope::All,
            None,
            false,
        )
        .await
        .expect("groups.split");

    let requests = server.received_requests().await.unwrap();
    let body: serde_json::Value = serde_json::from_slice(&requests[0].body).unwrap();
    assert_eq!(body["params"]["scope"], "groups");
    assert_eq!(body["params"]["from_groups"], json!(["train", "val"]));
    assert_eq!(body["params"]["include_ungrouped"], false);
    assert_eq!(body["params"]["seed"], "s1");
    assert_eq!(body["params"]["dry_run"], true);

    let body: serde_json::Value = serde_json::from_slice(&requests[1].body).unwrap();
    assert_eq!(body["params"]["scope"], "all");
    let params = body["params"].as_object().unwrap();
    assert!(!params.contains_key("from_groups"));
    assert!(!params.contains_key("include_ungrouped"));
    assert!(!params.contains_key("seed"));
}

#[tokio::test]
async fn split_groups_parses_report() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api"))
        .and(body_partial_json(json!({"method": "groups.split"})))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(split_report_body())))
        .mount(&server)
        .await;

    let client = client_for(&server.uri());
    let report = client
        .split_groups(
            DatasetID::from(1),
            &split_targets(),
            &SplitScope::Ungrouped,
            None,
            true,
        )
        .await
        .expect("groups.split");
    assert_eq!(report.seed, "abc");
    assert_eq!(report.scope, "ungrouped");
    assert_eq!(report.ungrouped, 3);
    assert_eq!(report.skipped_mixed_sequences, 2);
    assert_eq!(report.groups[0].id, None);
    assert!(!report.groups[0].created);
    assert_eq!(report.groups[1].id, Some(5));
    assert!(report.groups[1].created);
    assert_eq!(report.groups[1].achieved_percent, 66.7);
    assert_eq!(report.groups[1].target_percent, 20.0);
    assert_eq!(report.groups[1].images, 4);
    assert_eq!(report.groups[1].sequences, 2);
}

#[tokio::test]
async fn split_groups_surfaces_empty_group_error() {
    let server = MockServer::start().await;
    let text = "group 'val' is empty but has a non-zero target";
    Mock::given(method("POST"))
        .and(path("/api"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_error(101, text)))
        .mount(&server)
        .await;

    let client = client_for(&server.uri());
    let err = client
        .split_groups(
            DatasetID::from(1),
            &split_targets(),
            &SplitScope::Ungrouped,
            None,
            false,
        )
        .await
        .unwrap_err();
    assert!(
        matches!(&err, Error::RpcError(101, m) if m == text),
        "{err:?}"
    );
}

#[tokio::test]
async fn split_groups_reports_unsupported_server() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(rpc_error(10, "Invalid Method 'groups.split'")),
        )
        .mount(&server)
        .await;

    let client = client_for(&server.uri());
    let err = client
        .split_groups(
            DatasetID::from(1),
            &split_targets(),
            &SplitScope::All,
            None,
            false,
        )
        .await
        .unwrap_err();
    assert!(
        matches!(&err, Error::RpcError(10, m) if m.starts_with("groups.split is not supported")),
        "{err:?}"
    );
}

#[tokio::test]
async fn split_groups_rejects_invalid_targets_before_any_request() {
    let server = MockServer::start().await;
    let client = client_for(&server.uri());
    let target = |percent: f64| SplitTarget {
        name: "train".into(),
        percent,
    };

    let split = |targets: Vec<SplitTarget>| {
        let client = &client;
        async move {
            client
                .split_groups(
                    DatasetID::from(1),
                    &targets,
                    &SplitScope::Ungrouped,
                    None,
                    false,
                )
                .await
        }
    };
    for targets in [
        vec![],
        vec![target(f64::NAN)],
        vec![target(f64::INFINITY)],
        vec![target(-1.0)],
        vec![target(50.0), target(-0.5)],
    ] {
        let err = split(targets.clone()).await.unwrap_err();
        assert!(
            matches!(err, Error::InvalidParameters(_)),
            "{targets:?}: {err:?}"
        );
    }
    assert!(server.received_requests().await.unwrap().is_empty());
}

// ---------------------------------------------------------------------------
// Dataset groups: set_samples_group
// ---------------------------------------------------------------------------

fn set_group_reply(group_id: Option<u64>, updated: u64) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_json(rpc_result(json!({
        "group_id": group_id,
        "group_created": false,
        "updated": updated
    })))
}

#[tokio::test]
async fn set_samples_group_by_samples() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api"))
        .and(body_partial_json(json!({"method": "samples.set_group"})))
        .respond_with(set_group_reply(Some(7), 3))
        .expect(1)
        .mount(&server)
        .await;

    let client = client_for(&server.uri());
    let selection = SampleSelection::Samples(vec![
        SampleID::from(10u64),
        SampleID::from(11u64),
        SampleID::from(12u64),
    ]);
    let updated = client
        .set_samples_group(DatasetID::from(1), Some("val"), &selection)
        .await
        .expect("samples.set_group");
    assert_eq!(updated, 3);

    let requests = server.received_requests().await.unwrap();
    let body: serde_json::Value = serde_json::from_slice(&requests[0].body).unwrap();
    assert_eq!(
        body["params"],
        json!({"dataset_id": 1, "group": "val", "sample_ids": [10, 11, 12]})
    );
}

#[tokio::test]
async fn set_samples_group_unassign_sends_null() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api"))
        .and(body_partial_json(json!({"method": "samples.set_group"})))
        .respond_with(set_group_reply(None, 1))
        .expect(1)
        .mount(&server)
        .await;

    let client = client_for(&server.uri());
    let selection = SampleSelection::Samples(vec![SampleID::from(10u64)]);
    let updated = client
        .set_samples_group(DatasetID::from(1), None, &selection)
        .await
        .expect("samples.set_group");
    assert_eq!(updated, 1);

    let requests = server.received_requests().await.unwrap();
    let body: serde_json::Value = serde_json::from_slice(&requests[0].body).unwrap();
    let params = body["params"].as_object().unwrap();
    assert!(params.contains_key("group"));
    assert_eq!(body["params"]["group"], serde_json::Value::Null);
}

#[tokio::test]
async fn set_samples_group_by_sequences() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api"))
        .and(body_partial_json(json!({"method": "samples.set_group"})))
        .respond_with(set_group_reply(Some(7), 9))
        .expect(1)
        .mount(&server)
        .await;

    let client = client_for(&server.uri());
    let selection = SampleSelection::Sequences(vec!["uuid-a".into(), "uuid-b".into()]);
    let updated = client
        .set_samples_group(DatasetID::from(1), Some("train"), &selection)
        .await
        .expect("samples.set_group");
    assert_eq!(updated, 9);

    let requests = server.received_requests().await.unwrap();
    let body: serde_json::Value = serde_json::from_slice(&requests[0].body).unwrap();
    assert_eq!(
        body["params"],
        json!({"dataset_id": 1, "group": "train", "sequence_uuids": ["uuid-a", "uuid-b"]})
    );
}

/// Replies with `updated` equal to the number of ids in the request.
struct EchoCount;

impl wiremock::Respond for EchoCount {
    fn respond(&self, request: &wiremock::Request) -> ResponseTemplate {
        let body: serde_json::Value = serde_json::from_slice(&request.body).unwrap();
        let params = &body["params"];
        let n = params
            .get("sample_ids")
            .or_else(|| params.get("sequence_uuids"))
            .and_then(|v| v.as_array())
            .map_or(0, Vec::len);
        set_group_reply(Some(7), n as u64)
    }
}

#[tokio::test]
async fn set_samples_group_chunks_large_selections() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api"))
        .and(body_partial_json(json!({"method": "samples.set_group"})))
        .respond_with(EchoCount)
        .expect(3)
        .mount(&server)
        .await;

    let client = client_for(&server.uri());
    let selection = SampleSelection::Samples((0..250_001u64).map(SampleID::from).collect());
    let updated = client
        .set_samples_group(DatasetID::from(1), Some("train"), &selection)
        .await
        .expect("samples.set_group");
    assert_eq!(updated, 250_001);

    let sizes: Vec<usize> = server
        .received_requests()
        .await
        .unwrap()
        .iter()
        .map(|r| {
            let body: serde_json::Value = serde_json::from_slice(&r.body).unwrap();
            body["params"]["sample_ids"].as_array().unwrap().len()
        })
        .collect();
    assert_eq!(sizes, vec![100_000, 100_000, 50_001]);
}

#[tokio::test]
async fn set_samples_group_chunks_large_sequence_selections() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api"))
        .and(body_partial_json(json!({"method": "samples.set_group"})))
        .respond_with(EchoCount)
        .expect(2)
        .mount(&server)
        .await;

    let client = client_for(&server.uri());
    let selection = SampleSelection::Sequences((0..100_001).map(|i| format!("u{i}")).collect());
    let updated = client
        .set_samples_group(DatasetID::from(1), None, &selection)
        .await
        .expect("samples.set_group");
    assert_eq!(updated, 100_001);
}

#[tokio::test]
async fn set_samples_group_empty_selection_is_noop() {
    let server = MockServer::start().await;
    let client = client_for(&server.uri());
    for selection in [
        SampleSelection::Samples(vec![]),
        SampleSelection::Sequences(vec![]),
    ] {
        let updated = client
            .set_samples_group(DatasetID::from(1), Some("val"), &selection)
            .await
            .expect("empty selection");
        assert_eq!(updated, 0);
    }
    assert!(server.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn set_samples_group_rejects_blank_uuids() {
    let server = MockServer::start().await;
    let client = client_for(&server.uri());
    for bad in ["", "   ", "a\0b"] {
        let selection = SampleSelection::Sequences(vec!["ok".into(), bad.into()]);
        let err = client
            .set_samples_group(DatasetID::from(1), Some("val"), &selection)
            .await
            .unwrap_err();
        assert!(
            matches!(err, Error::InvalidParameters(_)),
            "{bad:?}: {err:?}"
        );
    }
    assert!(server.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn set_samples_group_failure_reports_applied_count() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api"))
        .respond_with(set_group_reply(Some(7), 100_000))
        .up_to_n_times(1)
        .with_priority(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/api"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_error(101, "boom")))
        .with_priority(2)
        .mount(&server)
        .await;

    let client = client_for(&server.uri());
    let selection = SampleSelection::Samples((0..150_000u64).map(SampleID::from).collect());
    let err = client
        .set_samples_group(DatasetID::from(1), Some("val"), &selection)
        .await
        .unwrap_err();
    assert!(
        matches!(&err, Error::RpcError(101, m)
            if m == "boom (1 earlier requests completed, 100000 samples updated)"),
        "{err:?}"
    );
}

#[tokio::test]
#[serial]
async fn set_samples_group_logs_progress_for_errors_without_a_message() {
    install_warning_capture();
    CAPTURED_WARNINGS.lock().unwrap().clear();
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api"))
        .respond_with(set_group_reply(Some(7), 100_000))
        .up_to_n_times(1)
        .with_priority(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/api"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_error(403, "denied")))
        .with_priority(2)
        .mount(&server)
        .await;

    let client = client_for(&server.uri());
    let selection = SampleSelection::Samples((0..150_000u64).map(SampleID::from).collect());
    let err = client
        .set_samples_group(DatasetID::from(1), Some("val"), &selection)
        .await
        .unwrap_err();
    assert!(
        matches!(&err, Error::PermissionDenied(m) if m == "samples.set_group"),
        "{err:?}"
    );
    let warnings = CAPTURED_WARNINGS.lock().unwrap().clone();
    assert!(
        warnings.iter().any(|w| w.contains("samples.set_group")
            && w.contains("1 earlier requests completed, 100000 samples updated")),
        "{warnings:?}"
    );
}

#[tokio::test]
async fn set_samples_group_reports_unsupported_server() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(rpc_error(10, "Invalid Method 'samples.set_group'")),
        )
        .mount(&server)
        .await;

    let client = client_for(&server.uri());
    let err = client
        .set_samples_group(
            DatasetID::from(1),
            None,
            &SampleSelection::Samples(vec![SampleID::from(1u64)]),
        )
        .await
        .unwrap_err();
    assert!(
        matches!(&err, Error::RpcError(10, m)
            if m == "samples.set_group is not supported by this Studio server; it needs updating"),
        "{err:?}"
    );
}

// ---------------------------------------------------------------------------
// snapshots.restore
// ---------------------------------------------------------------------------

fn restore_result(task_id: Option<u64>) -> serde_json::Value {
    let mut result = json!({
        "id": 0x10,
        "description": "mcap",
        "dataset_name": "restored",
        "dataset_id": 0x20,
        "annotation_set_id": 0x30,
    });
    if let Some(task_id) = task_id {
        result["task_id"] = json!(task_id);
    }
    rpc_result(result)
}

async fn mock_restore(server: &MockServer, expected: u64) {
    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("snapshots.restore"))
        .respond_with(ResponseTemplate::new(200).set_body_json(restore_result(Some(0x99))))
        .expect(expected)
        .mount(server)
        .await;
}

async fn mock_annotation_sets(server: &MockServer, dataset_id: u64, set_ids: &[u64]) {
    let sets: Vec<_> = set_ids
        .iter()
        .map(|id| json!({"id": id, "dataset_id": dataset_id, "name": "annotations", "description": ""}))
        .collect();
    Mock::given(method("POST"))
        .and(path("/api"))
        .and(body_partial_json(json!({
            "method": "annset.list",
            "params": { "dataset_id": dataset_id }
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!(sets))))
        .expect(1)
        .mount(server)
        .await;
}

async fn restore_params(server: &MockServer) -> serde_json::Map<String, serde_json::Value> {
    let requests = server.received_requests().await.unwrap();
    let restores: Vec<serde_json::Value> = requests
        .iter()
        .map(|r| serde_json::from_slice::<serde_json::Value>(&r.body).unwrap())
        .filter(|b| b["method"] == "snapshots.restore")
        .collect();
    assert_eq!(restores.len(), 1, "one snapshots.restore request");
    restores[0]["params"].as_object().unwrap().clone()
}

async fn restore_with(
    client: &Client,
    options: &SnapshotRestoreOptions,
) -> Result<edgefirst_client::SnapshotRestoreResult, Error> {
    client
        .restore_snapshot(ProjectID::from(1u64), SnapshotID::from(0x10u64), options)
        .await
}

#[tokio::test]
async fn restore_snapshot_default_options_send_only_the_ids() {
    let server = MockServer::start().await;
    mock_restore(&server, 1).await;
    let client = client_for(&server.uri());

    let result = restore_with(&client, &SnapshotRestoreOptions::default())
        .await
        .expect("snapshots.restore");
    assert_eq!(result.dataset_id, DatasetID::from(0x20u64));
    assert_eq!(result.annotation_set_id, AnnotationSetID::from(0x30u64));
    assert_eq!(result.task_id, Some(TaskID::from(0x99u64)));

    let params = restore_params(&server).await;
    assert_eq!(
        serde_json::Value::Object(params),
        json!({ "project_id": 1, "snapshot_id": 0x10, "depth_gen": false })
    );
}

#[tokio::test]
async fn restore_snapshot_sends_existing_destination_and_import_options() {
    let server = MockServer::start().await;
    mock_annotation_sets(&server, 0x20, &[0x31, 0x30]).await;
    mock_restore(&server, 1).await;
    let client = client_for(&server.uri());

    let options = SnapshotRestoreOptions::new()
        .with_destination(RestoreDestination::ExistingDataset {
            dataset_id: DatasetID::from(0x20u64),
            annotation_set_id: Some(AnnotationSetID::from(0x30u64)),
        })
        .with_topics(["camera_jpeg", "lidar_pcd"])
        .with_preferred_topic("/lidar/points")
        .with_fps(2)
        .with_annotations(RestoreAnnotations::Coco(vec![
            "person".into(),
            "car".into(),
        ]))
        .with_autodepth(true);
    restore_with(&client, &options)
        .await
        .expect("snapshots.restore");

    let params = restore_params(&server).await;
    assert_eq!(
        serde_json::Value::Object(params),
        json!({
            "project_id": 1,
            "snapshot_id": 0x10,
            "dataset_id": 0x20,
            "annotation_set_id": 0x30,
            "enabled_topics": ["camera_jpeg", "lidar_pcd"],
            "preferred_topic": "/lidar/points",
            "fps": 2,
            "label_names": ["person", "car"],
            "agtg_pipeline": true,
            "depth_gen": true
        })
    );
}

#[tokio::test]
async fn restore_snapshot_into_existing_dataset_without_annotation_set() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("annset.list"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!([]))))
        .expect(0)
        .mount(&server)
        .await;
    mock_restore(&server, 1).await;
    let client = client_for(&server.uri());

    let options =
        SnapshotRestoreOptions::new().with_destination(RestoreDestination::ExistingDataset {
            dataset_id: DatasetID::from(0x20u64),
            annotation_set_id: None,
        });
    restore_with(&client, &options)
        .await
        .expect("snapshots.restore");

    let params = restore_params(&server).await;
    assert_eq!(params["dataset_id"], json!(0x20));
    assert!(!params.contains_key("annotation_set_id"));
    assert!(!params.contains_key("dataset_name"));
}

#[tokio::test]
async fn restore_snapshot_sends_new_dataset_name_and_description() {
    let server = MockServer::start().await;
    mock_restore(&server, 1).await;
    let client = client_for(&server.uri());

    let options = SnapshotRestoreOptions::new().with_destination(RestoreDestination::NewDataset {
        name: Some("Highway".into()),
        description: Some("Collected on the highway".into()),
    });
    restore_with(&client, &options)
        .await
        .expect("snapshots.restore");

    let params = restore_params(&server).await;
    assert_eq!(params["dataset_name"], json!("Highway"));
    assert_eq!(
        params["dataset_description"],
        json!("Collected on the highway")
    );
    assert!(!params.contains_key("dataset_id"));
    assert!(!params.contains_key("annotation_set_id"));
}

#[tokio::test]
async fn restore_snapshot_model_sends_session_and_artifact_without_agtg_pipeline() {
    let server = MockServer::start().await;
    mock_restore(&server, 1).await;
    let client = client_for(&server.uri());

    let options = SnapshotRestoreOptions::new().with_annotations(RestoreAnnotations::Model {
        session: TrainingSessionID::from(0x40u64),
        artifact: "model.fp32.onnx".into(),
    });
    restore_with(&client, &options)
        .await
        .expect("snapshots.restore");

    let params = restore_params(&server).await;
    assert_eq!(params["train_session_id"], json!(0x40));
    assert_eq!(params["artifact"], json!("model.fp32.onnx"));
    assert!(!params.contains_key("agtg_pipeline"));
    assert!(!params.contains_key("label_names"));
}

#[tokio::test]
async fn restore_snapshot_fps_zero_imports_at_the_recorded_rate() {
    let server = MockServer::start().await;
    mock_restore(&server, 1).await;
    let client = client_for(&server.uri());

    restore_with(&client, &SnapshotRestoreOptions::new().with_fps(0))
        .await
        .expect("snapshots.restore");

    let params = restore_params(&server).await;
    assert!(!params.contains_key("fps"));
}

#[tokio::test]
async fn restore_snapshot_treats_empty_name_description_and_preferred_topic_as_unset() {
    let server = MockServer::start().await;
    mock_restore(&server, 1).await;
    let client = client_for(&server.uri());

    let options = SnapshotRestoreOptions::new()
        .with_destination(RestoreDestination::NewDataset {
            name: Some(String::new()),
            description: Some(String::new()),
        })
        .with_preferred_topic("");
    restore_with(&client, &options)
        .await
        .expect("snapshots.restore");

    let params = restore_params(&server).await;
    assert_eq!(
        serde_json::Value::Object(params),
        json!({ "project_id": 1, "snapshot_id": 0x10, "depth_gen": false })
    );
}

#[tokio::test]
async fn restore_snapshot_rejects_invalid_options_before_any_request() {
    let cases: Vec<(&str, SnapshotRestoreOptions)> = vec![
        (
            "empty COCO label list",
            SnapshotRestoreOptions::new().with_annotations(RestoreAnnotations::Coco(vec![])),
        ),
        (
            "empty COCO label",
            SnapshotRestoreOptions::new().with_annotations(RestoreAnnotations::Coco(vec![
                "person".into(),
                String::new(),
            ])),
        ),
        (
            "empty model artifact",
            SnapshotRestoreOptions::new().with_annotations(RestoreAnnotations::Model {
                session: TrainingSessionID::from(0x40u64),
                artifact: String::new(),
            }),
        ),
        (
            "empty topic kind",
            SnapshotRestoreOptions::new().with_topics(["camera_jpeg", ""]),
        ),
        (
            "topic path instead of kind",
            SnapshotRestoreOptions::new().with_topics(["/camera/h264"]),
        ),
    ];

    for (case, options) in cases {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/api"))
            .respond_with(ResponseTemplate::new(200).set_body_json(restore_result(None)))
            .expect(0)
            .mount(&server)
            .await;
        let client = client_for(&server.uri());
        let err = restore_with(&client, &options).await.expect_err(case);
        assert!(
            matches!(err, Error::InvalidParameters(_)),
            "{case}: {err:?}"
        );
    }
}

#[tokio::test]
async fn restore_snapshot_rejects_annotation_set_of_another_dataset() {
    let server = MockServer::start().await;
    mock_annotation_sets(&server, 0x20, &[0x31]).await;
    mock_restore(&server, 0).await;
    let client = client_for(&server.uri());

    let options =
        SnapshotRestoreOptions::new().with_destination(RestoreDestination::ExistingDataset {
            dataset_id: DatasetID::from(0x20u64),
            annotation_set_id: Some(AnnotationSetID::from(0x30u64)),
        });
    let err = restore_with(&client, &options).await.unwrap_err();
    assert!(
        matches!(&err, Error::InvalidParameters(m) if m.contains("as-30") && m.contains("ds-20")),
        "{err:?}"
    );
}

#[tokio::test]
async fn restore_snapshot_maps_server_errors() {
    for (code, message) in [(403, "no access"), (101, "Can not find snapshot: no rows")] {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/api"))
            .and(rpc_method_body("snapshots.restore"))
            .respond_with(ResponseTemplate::new(200).set_body_json(rpc_error(code, message)))
            .mount(&server)
            .await;
        let client = client_for(&server.uri());
        let err = restore_with(&client, &SnapshotRestoreOptions::default())
            .await
            .expect_err("server error");
        match code {
            403 => assert!(
                matches!(&err, Error::PermissionDenied(m) if m == "snapshots.restore"),
                "{err:?}"
            ),
            _ => assert!(
                matches!(&err, Error::RpcError(101, m) if m == message),
                "{err:?}"
            ),
        }
    }
}
