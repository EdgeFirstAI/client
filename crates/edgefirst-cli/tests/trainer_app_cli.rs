// SPDX-License-Identifier: Apache-2.0
// Copyright © 2025 Au-Zone Technologies. All Rights Reserved.

//! Subprocess tests for app browsing and launch preview against a mock
//! Studio server.

use assert_cmd::Command;
use base64::Engine as _;
use serde_json::json;
use tempfile::TempDir;
use wiremock::matchers::{body_partial_json, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const FIXTURES: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../edgefirst-client/tests/fixtures/apps/"
);

fn b64(bytes: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD_NO_PAD.encode(bytes)
}

fn fake_jwt() -> String {
    let header = b64(b"{\"alg\":\"none\",\"typ\":\"JWT\"}");
    let payload = b64(b"{\"server\":\"test\",\"username\":\"tester\",\"exp\":2000000000}");
    let signature = b64(b"signature");
    format!("{header}.{payload}.{signature}")
}

fn rpc_result(result: serde_json::Value) -> serde_json::Value {
    json!({ "jsonrpc": "2.0", "id": "0", "result": result })
}

fn rpc_method_body(m: &str) -> wiremock::matchers::BodyPartialJsonMatcher {
    body_partial_json(json!({ "method": m }))
}

fn fixture(name: &str) -> serde_json::Value {
    let text = std::fs::read_to_string(format!("{FIXTURES}{name}.json")).expect("read fixture");
    serde_json::from_str(&text).expect("parse fixture")
}

fn golden(app: &str) -> serde_json::Value {
    let text = std::fs::read_to_string(format!("{FIXTURES}{app}.defaults.request.json"))
        .expect("read golden");
    serde_json::from_str(&text).expect("parse golden")
}

fn all_fixtures() -> serde_json::Value {
    json!([
        fixture("modelpack"),
        fixture("fusion"),
        fixture("edgefirst-studio-ultralytics")
    ])
}

async fn mock_rpc(server: &MockServer, rpc_method: &str, response: serde_json::Value) {
    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body(rpc_method))
        .respond_with(ResponseTemplate::new(200).set_body_json(response))
        .mount(server)
        .await;
}

async fn mock_auth(server: &MockServer) {
    for rpc in ["auth.login", "auth.refresh"] {
        mock_rpc(server, rpc, rpc_result(json!({ "token": fake_jwt() }))).await;
    }
}

fn version_tag(serial: u64, name: &str) -> serde_json::Value {
    json!({
        "id": serial,
        "dataset_id": 0x30,
        "name": name,
        "serial": serial,
        "created_by": "tester",
        "created_at": "2026-01-01T00:00:00Z",
    })
}

async fn mock_world(server: &MockServer, app: serde_json::Value) {
    mock_auth(server).await;
    mock_rpc(server, "app.get", rpc_result(app)).await;
    mock_rpc(server, "app.list", rpc_result(all_fixtures())).await;
    mock_rpc(
        server,
        "trainer.get",
        rpc_result(json!({
            "id": 0x20,
            "project_id": 0x10,
            "name": "experiment",
            "description": ""
        })),
    )
    .await;
    mock_rpc(
        server,
        "dataset.get",
        rpc_result(json!({
            "id": 0x30,
            "project_id": 0x11,
            "name": "dataset",
            "description": "",
            "cloud_key": "datasets/48",
            "createdAt": "2026-01-01T00:00:00Z"
        })),
    )
    .await;
    mock_rpc(
        server,
        "annset.list",
        rpc_result(json!([{
            "id": 0x40,
            "dataset_id": 0x30,
            "name": "annotations",
            "description": ""
        }])),
    )
    .await;
    mock_rpc(
        server,
        "groups.list",
        rpc_result(json!([{"id": 1, "name": "train"}, {"id": 2, "name": "val"}])),
    )
    .await;
    mock_rpc(
        server,
        "version.tag.list",
        rpc_result(json!([version_tag(1, "v1"), version_tag(2, "v2")])),
    )
    .await;
}

async fn mock_no_job_run(server: &MockServer) {
    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("job.run"))
        .respond_with(ResponseTemplate::new(500))
        .expect(0)
        .mount(server)
        .await;
}

fn cli(server: &MockServer, home: &TempDir) -> Command {
    let mut cmd = Command::cargo_bin("edgefirst-client").expect("binary");
    cmd.env("HOME", home.path())
        .env("XDG_CONFIG_HOME", home.path())
        .env("STUDIO_TOKEN_PATH", home.path().join("token"))
        .env_remove("STUDIO_TOKEN")
        .env("STUDIO_SERVER", server.uri())
        .env("STUDIO_USERNAME", "tester")
        .env("STUDIO_PASSWORD", "pw");
    cmd
}

fn launch_args(cmd: &mut Command, trainer: &str) {
    cmd.args([
        "start-training-session",
        "p-10",
        "--name",
        "golden",
        "--experiment-id",
        "exp-20",
        "--trainer-type",
        trainer,
        "--dataset-id",
        "ds-30",
        "--annotation-set-id",
        "as-40",
        "--dry-run",
    ]);
}

#[tokio::test]
async fn dry_run_prints_the_request_and_submits_nothing() {
    let server = MockServer::start().await;
    mock_world(&server, fixture("modelpack")).await;
    mock_no_job_run(&server).await;
    let home = TempDir::new().unwrap();

    let mut cmd = cli(&server, &home);
    launch_args(&mut cmd, "modelpack");
    let output = cmd.output().expect("run");

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let printed: serde_json::Value = serde_json::from_slice(&output.stdout).expect("stdout json");
    assert_eq!(printed, golden("modelpack"));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("Dataset tag: v2"), "{stderr}");
}

#[tokio::test]
async fn dry_run_reports_issues_and_exits_2() {
    let server = MockServer::start().await;
    mock_world(&server, fixture("modelpack")).await;
    mock_no_job_run(&server).await;
    let home = TempDir::new().unwrap();

    let mut cmd = cli(&server, &home);
    launch_args(&mut cmd, "modelpack");
    cmd.args([
        "--param",
        "trainer.train.epochs=900",
        "--param",
        "model.model_sise=small",
    ]);
    let output = cmd.output().expect("run");

    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("trainer.train.epochs: 900 is above the maximum 500"),
        "{stderr}"
    );
    assert!(stderr.contains("model.model_sise:"), "{stderr}");
}

#[tokio::test]
async fn duplicate_param_fails_before_any_request() {
    let server = MockServer::start().await;
    mock_auth(&server).await;
    let home = TempDir::new().unwrap();

    let mut cmd = cli(&server, &home);
    launch_args(&mut cmd, "modelpack");
    cmd.args([
        "--param",
        "trainer.train.epochs=10",
        "--param",
        "trainer.train.epochs=20",
    ]);
    let output = cmd.output().expect("run");

    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("trainer.train.epochs: is given more than once"),
        "{stderr}"
    );
    let requests = server.received_requests().await.expect("recorded requests");
    for request in &requests {
        let body: serde_json::Value = serde_json::from_slice(&request.body).expect("rpc body");
        let rpc = body["method"].as_str().unwrap_or_default();
        assert!(
            rpc == "auth.login" || rpc == "auth.refresh",
            "launch request sent before the check: {rpc}"
        );
    }
}

#[tokio::test]
async fn trainer_schema_json_lists_parameters() {
    let server = MockServer::start().await;
    mock_world(&server, fixture("fusion")).await;
    let home = TempDir::new().unwrap();

    let output = cli(&server, &home)
        .args(["trainer-schema", "fusion", "--json"])
        .output()
        .expect("run");

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let parsed: serde_json::Value = serde_json::from_slice(&output.stdout).expect("stdout json");
    let found = parsed
        .as_array()
        .expect("array")
        .iter()
        .any(|p| p["path"] == "input.radar.module.mode");
    assert!(found, "{parsed}");
}

#[tokio::test]
async fn trainer_schema_prints_one_line_per_parameter() {
    let server = MockServer::start().await;
    mock_world(&server, fixture("modelpack")).await;
    let home = TempDir::new().unwrap();

    let output = cli(&server, &home)
        .args(["trainer-schema", "modelpack"])
        .output()
        .expect("run");

    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout
            .lines()
            .any(|l| l.starts_with("trainer.train.epochs [")),
        "{stdout}"
    );
}

#[tokio::test]
async fn trainer_schemas_lists_apps() {
    let server = MockServer::start().await;
    mock_world(&server, fixture("modelpack")).await;
    let home = TempDir::new().unwrap();

    let output = cli(&server, &home)
        .arg("trainer-schemas")
        .output()
        .expect("run");

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("edgefirst-studio-ultralytics: Ultralytics (1.18.0)"),
        "{stdout}"
    );
}

#[tokio::test]
async fn unknown_app_prints_the_error_message() {
    let server = MockServer::start().await;
    mock_rpc(
        &server,
        "app.get",
        json!({ "jsonrpc": "2.0", "id": "0", "error": { "code": 101, "message": "not found" } }),
    )
    .await;
    mock_world(&server, fixture("modelpack")).await;
    let home = TempDir::new().unwrap();

    let output = cli(&server, &home)
        .args(["trainer-schema", "yolo"])
        .output()
        .expect("run");

    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("error: Invalid parameters: no app named 'yolo'"),
        "{stderr}"
    );
    assert!(!stderr.contains("InvalidParameters("), "{stderr}");
    assert_eq!(
        stderr.lines().filter(|l| l.starts_with("error:")).count(),
        1
    );
}

#[cfg(unix)]
#[tokio::test]
async fn closed_stdout_ends_the_process_quietly() {
    use std::process::Stdio;

    let server = MockServer::start().await;
    mock_world(&server, fixture("modelpack")).await;
    let home = TempDir::new().unwrap();

    let mut child = std::process::Command::new(assert_cmd::cargo::cargo_bin("edgefirst-client"))
        .args(["trainer-schema", "modelpack"])
        .env("HOME", home.path())
        .env("XDG_CONFIG_HOME", home.path())
        .env("STUDIO_TOKEN_PATH", home.path().join("token"))
        .env_remove("STUDIO_TOKEN")
        .env("STUDIO_SERVER", server.uri())
        .env("STUDIO_USERNAME", "tester")
        .env("STUDIO_PASSWORD", "pw")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn");

    drop(child.stdout.take());
    let output = child.wait_with_output().expect("wait");

    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!stderr.contains("Broken pipe"), "{stderr}");
    assert!(!stderr.contains("panicked"), "{stderr}");
}

#[tokio::test]
async fn failed_task_monitor_exits_1_without_an_error_line() {
    let server = MockServer::start().await;
    mock_auth(&server).await;
    mock_rpc(
        &server,
        "task.get",
        rpc_result(json!({
            "id": 0x51e6,
            "type": "trainer",
            "task_description": "failing task",
            "status": "failed",
            "created_date": "2026-12-03T20:58:45Z",
            "end_date": "2026-12-03T21:58:45Z",
        })),
    )
    .await;
    let home = TempDir::new().unwrap();

    let output = cli(&server, &home)
        .args(["task", "task-51e6", "--monitor"])
        .output()
        .expect("run");

    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("failed with status"), "{stderr}");
    assert!(!stderr.lines().any(|l| l.starts_with("error:")), "{stderr}");
}

#[tokio::test]
async fn failed_task_monitor_prints_task_message_and_errors_on_stderr() {
    let server = MockServer::start().await;
    mock_auth(&server).await;
    mock_rpc(
        &server,
        "task.get",
        rpc_result(json!({
            "id": 0x51e6,
            "type": "mcap-importer",
            "task_description": "failing import",
            "status": "error",
            "message": "import failed",
            "error_messages": ["PreferredTopicNotFound: /camera/h264"],
            "created_date": "2026-12-03T20:58:45Z",
            "end_date": "2026-12-03T21:58:45Z",
        })),
    )
    .await;
    let home = TempDir::new().unwrap();

    let output = cli(&server, &home)
        .args(["task", "task-51e6", "--monitor"])
        .output()
        .expect("run");

    assert_eq!(output.status.code(), Some(1));
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("Message: import failed"), "{stderr}");
    assert!(
        stderr.contains("Error: PreferredTopicNotFound: /camera/h264"),
        "{stderr}"
    );
    assert!(!stdout.contains("import failed"), "{stdout}");
    assert!(!stdout.contains("PreferredTopicNotFound"), "{stdout}");
}

#[tokio::test]
async fn restore_snapshot_prints_dataset_annotation_set_and_task() {
    let server = MockServer::start().await;
    mock_auth(&server).await;
    mock_rpc(
        &server,
        "snapshots.restore",
        rpc_result(json!({
            "id": 0x10,
            "description": "drive.mcap",
            "dataset_name": "drive",
            "dataset_id": 0x20,
            "annotation_set_id": 0x30,
            "task_id": 0x99,
        })),
    )
    .await;
    let home = TempDir::new().unwrap();

    let output = cli(&server, &home)
        .args(["restore-snapshot", "p-1", "ss-10", "--dataset-id", "ds-20"])
        .output()
        .expect("run");

    assert!(output.status.success(), "{output:?}");
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("dataset: [ds-20]"), "{stdout}");
    assert!(stdout.contains("Annotation set: [as-30]"), "{stdout}");
    assert!(stdout.contains("Task: [task-99]"), "{stdout}");
}

#[tokio::test]
async fn token_renewal_failure_exits_1() {
    let server = MockServer::start().await;
    mock_rpc(
        &server,
        "auth.login",
        rpc_result(json!({ "token": fake_jwt() })),
    )
    .await;
    mock_rpc(
        &server,
        "auth.refresh",
        json!({ "jsonrpc": "2.0", "id": "0", "error": { "code": 101, "message": "expired" } }),
    )
    .await;
    let home = TempDir::new().unwrap();

    let output = cli(&server, &home)
        .arg("organization")
        .output()
        .expect("run");

    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("Authentication failed"), "{stderr}");
    assert!(!stderr.lines().any(|l| l.starts_with("error:")), "{stderr}");
}
