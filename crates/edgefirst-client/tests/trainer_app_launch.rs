// SPDX-License-Identifier: Apache-2.0
// Copyright © 2025 Au-Zone Technologies. All Rights Reserved.

//! Wiremock-backed tests for looking up and launching Studio apps.

use base64::Engine as _;
use edgefirst_client::{
    AnnotationSetID, Client, DatasetID, Error, ExperimentID, NewTrainingSession, Parameter,
    ParameterIssue, ProjectID, StartTrainingRequest, TaskID, TrainingLaunchPlan, TrainingSessionID,
};
use serde_json::json;
use std::collections::HashMap;
use wiremock::matchers::{body_partial_json, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn b64(bytes: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD_NO_PAD.encode(bytes)
}

fn fake_jwt() -> String {
    let header = b64(b"{\"alg\":\"none\",\"typ\":\"JWT\"}");
    let payload = b64(b"{\"server\":\"test\",\"exp\":2000000000}");
    let signature = b64(b"signature");
    format!("{header}.{payload}.{signature}")
}

fn client_for(mock_url: &str) -> Client {
    Client::new()
        .expect("Client::new")
        .with_memory_storage()
        .with_token(&fake_jwt())
        .expect("with_token")
        .with_url(mock_url)
        .expect("with_url")
}

fn rpc_result(result: serde_json::Value) -> serde_json::Value {
    json!({ "jsonrpc": "2.0", "id": "0", "result": result })
}

fn rpc_error(code: i32, message: &str) -> serde_json::Value {
    json!({
        "jsonrpc": "2.0",
        "id": "0",
        "error": { "code": code, "message": message }
    })
}

fn rpc_method_body(m: &str) -> wiremock::matchers::BodyPartialJsonMatcher {
    body_partial_json(json!({ "method": m }))
}

fn fixture(name: &str) -> serde_json::Value {
    let path = format!(
        "{}/tests/fixtures/apps/{name}.json",
        env!("CARGO_MANIFEST_DIR")
    );
    serde_json::from_str(&std::fs::read_to_string(path).expect("read fixture"))
        .expect("parse fixture")
}

fn all_fixtures() -> serde_json::Value {
    json!([
        fixture("modelpack"),
        fixture("fusion"),
        fixture("edgefirst-studio-ultralytics")
    ])
}

async fn mock_app_get(server: &MockServer, response: serde_json::Value) {
    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("app.get"))
        .respond_with(ResponseTemplate::new(200).set_body_json(response))
        .mount(server)
        .await;
}

async fn mock_app_list(server: &MockServer, apps: serde_json::Value) {
    Mock::given(method("POST"))
        .and(path("/api"))
        .and(body_partial_json(json!({
            "method": "app.list",
            "params": {"filter": {"type": "trainer"}}
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(apps)))
        .mount(server)
        .await;
}

#[tokio::test]
async fn apps_lists_trainer_apps_with_a_type_filter() {
    let server = MockServer::start().await;
    mock_app_list(&server, all_fixtures()).await;
    let client = client_for(&server.uri());

    let apps = client.apps(Some("trainer")).await.expect("apps");
    let names: Vec<&str> = apps.iter().map(|a| a.name.as_str()).collect();
    assert_eq!(
        names,
        ["modelpack", "fusion", "edgefirst-studio-ultralytics"]
    );
}

#[tokio::test]
async fn apps_without_a_type_sends_an_empty_filter() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("app.list"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(all_fixtures())))
        .expect(1)
        .mount(&server)
        .await;
    let client = client_for(&server.uri());

    assert_eq!(client.apps(None).await.expect("apps").len(), 3);
    let requests = server.received_requests().await.expect("recorded requests");
    let lists: Vec<serde_json::Value> = requests
        .iter()
        .map(|r| serde_json::from_slice(&r.body).expect("rpc body"))
        .filter(|body: &serde_json::Value| body["method"] == "app.list")
        .collect();
    assert_eq!(lists.len(), 1);
    assert_eq!(lists[0]["params"], json!({"filter": {}}));
}

#[tokio::test]
async fn app_gets_by_exact_name() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api"))
        .and(body_partial_json(json!({
            "method": "app.get",
            "params": {"name": "modelpack"}
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(fixture("modelpack"))))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("app.list"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(all_fixtures())))
        .expect(0)
        .mount(&server)
        .await;
    let client = client_for(&server.uri());

    let app = client.app("modelpack").await.expect("app");
    assert_eq!(app.name, "modelpack");
}

#[tokio::test]
async fn app_resolves_short_name_by_suffix() {
    let server = MockServer::start().await;
    mock_app_get(&server, rpc_error(101, "sql: no rows in result set")).await;
    mock_app_list(&server, all_fixtures()).await;
    let client = client_for(&server.uri());

    let app = client.app("ultralytics").await.expect("app");
    assert_eq!(app.name, "edgefirst-studio-ultralytics");
}

#[tokio::test]
async fn app_resolves_by_model_type() {
    let server = MockServer::start().await;
    mock_app_get(&server, rpc_error(101, "sql: no rows in result set")).await;
    let mut fusion = fixture("fusion");
    fusion["name"] = json!("fusion-trainer");
    mock_app_list(
        &server,
        json!([
            fixture("modelpack"),
            fusion,
            fixture("edgefirst-studio-ultralytics")
        ]),
    )
    .await;
    let client = client_for(&server.uri());

    let app = client.app("fusion").await.expect("app");
    assert_eq!(app.name, "fusion-trainer");
}

#[tokio::test]
async fn app_unknown_name_lists_the_trainer_apps() {
    let server = MockServer::start().await;
    mock_app_get(&server, rpc_error(101, "sql: no rows in result set")).await;
    mock_app_list(&server, all_fixtures()).await;
    let client = client_for(&server.uri());

    match client.app("yolo").await {
        Err(Error::InvalidParameters(msg)) => {
            assert!(msg.contains("no app named 'yolo'"), "{msg}");
            assert!(
                msg.contains("modelpack, fusion, edgefirst-studio-ultralytics"),
                "{msg}"
            );
        }
        other => panic!("unexpected result: {other:?}"),
    }
}

#[tokio::test]
async fn app_ambiguous_name_lists_the_matches() {
    let server = MockServer::start().await;
    mock_app_get(&server, rpc_error(101, "sql: no rows in result set")).await;
    let mut other = fixture("modelpack");
    other["name"] = json!("custom-ultralytics");
    mock_app_list(
        &server,
        json!([other, fixture("edgefirst-studio-ultralytics")]),
    )
    .await;
    let client = client_for(&server.uri());

    match client.app("ultralytics").await {
        Err(Error::InvalidParameters(msg)) => assert_eq!(
            msg,
            "'ultralytics' matches several apps: custom-ultralytics, edgefirst-studio-ultralytics"
        ),
        other => panic!("unexpected result: {other:?}"),
    }
}

#[tokio::test]
async fn app_surfaces_other_errors() {
    let server = MockServer::start().await;
    mock_app_get(&server, rpc_error(403, "forbidden")).await;
    let client = client_for(&server.uri());

    match client.app("modelpack").await {
        Err(Error::PermissionDenied(method)) => assert_eq!(method, "app.get"),
        other => panic!("unexpected result: {other:?}"),
    }
}

fn golden(app: &str) -> serde_json::Value {
    let path = format!(
        "{}/tests/fixtures/apps/{app}.defaults.request.json",
        env!("CARGO_MANIFEST_DIR")
    );
    serde_json::from_str(&std::fs::read_to_string(path).expect("read golden"))
        .expect("parse golden")
}

fn launch_request(trainer_type: &str) -> StartTrainingRequest {
    StartTrainingRequest {
        project_id: ProjectID::from(0x10u64),
        name: "golden".into(),
        experiment_id: ExperimentID::from(0x20u64),
        trainer_type: trainer_type.into(),
        dataset_id: DatasetID::from(0x30u64),
        annotation_set_id: AnnotationSetID::from(0x40u64),
        tag_name: None,
        train_group: None,
        val_group: None,
        session_name: None,
        session_description: None,
        weights_session: None,
        weights_artifact: None,
        params: HashMap::new(),
        is_local: false,
        is_kubernetes: false,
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

async fn mock_rpc(server: &MockServer, rpc_method: &str, response: serde_json::Value) {
    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body(rpc_method))
        .respond_with(ResponseTemplate::new(200).set_body_json(response))
        .mount(server)
        .await;
}

/// Mounts a response that takes precedence over the ones from [`mock_world`].
fn override_rpc(rpc_method: &str, response: serde_json::Value) -> Mock {
    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body(rpc_method))
        .respond_with(ResponseTemplate::new(200).set_body_json(response))
        .with_priority(1)
}

async fn mock_world(server: &MockServer, app: serde_json::Value) {
    mock_app_get(server, rpc_result(app)).await;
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

fn job_launch_response() -> serde_json::Value {
    json!({
        "job_id": "aws-batch-0001",
        "state": "SUBMITTED",
        "task_id": 0x51ac,
        "docker_task": { "id": 0x51ac, "train_session_id": 0x1633 }
    })
}

fn training_session_json(id: u64) -> serde_json::Value {
    json!({
        "id": id,
        "trainer_id": 0x20,
        "model": "modelpack",
        "name": "source",
        "description": "",
        "params": {
            "model_params": {},
            "dataset_params": {
                "dataset_id": 0x30,
                "annotation_set_id": 0x40,
                "train_group_name": "train",
                "val_group_name": "val"
            }
        },
        "docker_task": {
            "id": id,
            "name": "source",
            "type": "trainer",
            "status": "complete",
            "manage_type": null,
            "instance_type": "wiremock",
            "date": "2026-01-01T00:00:00Z"
        }
    })
}

async fn preview_issues(client: &Client, req: &StartTrainingRequest) -> Vec<ParameterIssue> {
    match client.preview_training_session(req).await {
        Err(Error::ParameterValidation(issues)) => issues,
        other => panic!("unexpected result: {other:?}"),
    }
}

fn issue_paths(issues: &[ParameterIssue]) -> Vec<&str> {
    issues.iter().map(|i| i.path.as_str()).collect()
}

async fn check_preview_matches_golden(app: &str) {
    let server = MockServer::start().await;
    mock_world(&server, fixture(app)).await;
    mock_no_job_run(&server).await;
    let client = client_for(&server.uri());

    let plan = client
        .preview_training_session(&launch_request(app))
        .await
        .expect("preview");
    assert_eq!(plan.request, golden(app));
    assert_eq!(plan.method, "job.run");
    assert_eq!(plan.dataset_tag.as_deref(), Some("v2"));
    assert_eq!(plan.app.as_ref().map(|a| a.name.as_str()), Some(app));
    assert!(plan.warnings.is_empty(), "{:?}", plan.warnings);
}

#[tokio::test]
async fn preview_matches_the_golden_request_for_modelpack() {
    check_preview_matches_golden("modelpack").await;
}

#[tokio::test]
async fn preview_matches_the_golden_request_for_fusion() {
    check_preview_matches_golden("fusion").await;
}

#[tokio::test]
async fn preview_matches_the_golden_request_for_ultralytics() {
    check_preview_matches_golden("edgefirst-studio-ultralytics").await;
}

async fn submit_golden(job_response: serde_json::Value) -> NewTrainingSession {
    let server = MockServer::start().await;
    mock_world(&server, fixture("modelpack")).await;
    Mock::given(method("POST"))
        .and(path("/api"))
        .and(body_partial_json(json!({
            "method": "job.run",
            "params": golden("modelpack")
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(job_response)))
        .expect(1)
        .mount(&server)
        .await;
    let client = client_for(&server.uri());

    client
        .start_training_session(launch_request("modelpack"))
        .await
        .expect("job.run via mock")
}

#[tokio::test]
async fn start_submits_the_golden_request() {
    let session = submit_golden(job_launch_response()).await;
    assert_eq!(session.task_id, TaskID::from(0x51acu64));
    assert_eq!(session.session_id, Some(TrainingSessionID::from(0x1633u64)));

    let session = submit_golden(json!({ "task_id": 0x51ac })).await;
    assert_eq!(session.task_id, TaskID::from(0x51acu64));
    assert_eq!(session.session_id, None);
}

#[tokio::test]
async fn start_submits_the_resolved_app_name() {
    let server = MockServer::start().await;
    mock_world(&server, fixture("edgefirst-studio-ultralytics")).await;
    override_rpc("app.get", rpc_error(101, "sql: no rows in result set"))
        .mount(&server)
        .await;
    mock_app_list(&server, all_fixtures()).await;
    Mock::given(method("POST"))
        .and(path("/api"))
        .and(body_partial_json(json!({
            "method": "job.run",
            "params": { "name": "edgefirst-studio-ultralytics", "job_name": "golden" }
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(job_launch_response())))
        .expect(1)
        .mount(&server)
        .await;
    let client = client_for(&server.uri());

    client
        .start_training_session(launch_request("ultralytics"))
        .await
        .expect("job.run via mock");
}

fn assert_head(plan: &TrainingLaunchPlan) {
    assert_eq!(plan.dataset_tag, None);
    let data = &plan.request["data"];
    assert!(data.get("dataset_tag").is_none(), "{data}");
    assert_eq!(data["source_dataset"]["dataset"]["tag_name"], json!(""));
}

#[tokio::test]
async fn preview_uses_head_when_dataset_has_no_version_tags() {
    let server = MockServer::start().await;
    mock_world(&server, fixture("modelpack")).await;
    override_rpc("version.tag.list", rpc_result(json!([])))
        .expect(1)
        .mount(&server)
        .await;
    let client = client_for(&server.uri());

    let plan = client
        .preview_training_session(&launch_request("modelpack"))
        .await
        .expect("preview");
    assert_head(&plan);
}

#[tokio::test]
async fn preview_treats_an_empty_tag_as_head() {
    let server = MockServer::start().await;
    mock_world(&server, fixture("modelpack")).await;
    override_rpc("version.tag.list", rpc_result(json!([])))
        .expect(0)
        .mount(&server)
        .await;
    let client = client_for(&server.uri());

    let mut req = launch_request("modelpack");
    req.tag_name = Some(String::new());
    let plan = client
        .preview_training_session(&req)
        .await
        .expect("preview");
    assert_head(&plan);
}

#[tokio::test]
async fn preview_reports_every_preflight_issue() {
    let server = MockServer::start().await;
    mock_world(&server, fixture("modelpack")).await;
    override_rpc(
        "trainer.get",
        rpc_result(json!({
            "id": 0x20,
            "project_id": 0x99,
            "name": "experiment",
            "description": ""
        })),
    )
    .mount(&server)
    .await;
    override_rpc("annset.list", rpc_result(json!([])))
        .mount(&server)
        .await;
    mock_no_job_run(&server).await;
    let client = client_for(&server.uri());

    let mut req = launch_request("modelpack");
    req.tag_name = Some("nope".into());
    req.val_group = Some("holdout".into());
    let issues = preview_issues(&client, &req).await;
    assert_eq!(
        issues,
        [
            ParameterIssue {
                path: "project_id".into(),
                message: "experiment exp-20 belongs to project p-99, not p-10".into(),
            },
            ParameterIssue {
                path: "annotation_set_id".into(),
                message: "annotation set as-40 does not belong to dataset ds-30".into(),
            },
            ParameterIssue {
                path: "val_group".into(),
                message: "group 'holdout' not found in dataset ds-30; groups: train, val".into(),
            },
            ParameterIssue {
                path: "tag_name".into(),
                message: "tag 'nope' not found in dataset ds-30; tags: v1, v2".into(),
            },
        ]
    );
}

#[tokio::test]
async fn preview_reports_a_dataset_without_version_tags() {
    let server = MockServer::start().await;
    mock_world(&server, fixture("modelpack")).await;
    override_rpc("version.tag.list", rpc_result(json!([])))
        .mount(&server)
        .await;
    let client = client_for(&server.uri());

    let mut req = launch_request("modelpack");
    req.tag_name = Some("v9".into());
    let issues = preview_issues(&client, &req).await;
    assert_eq!(
        issues,
        [ParameterIssue {
            path: "tag_name".into(),
            message: "tag 'v9' not found in dataset ds-30; the dataset has no version tags".into(),
        }]
    );
}

#[tokio::test]
async fn preview_reports_missing_resources() {
    let server = MockServer::start().await;
    mock_world(&server, fixture("modelpack")).await;
    override_rpc("trainer.get", rpc_error(101, "not found"))
        .mount(&server)
        .await;
    override_rpc("dataset.get", rpc_error(101, "not found"))
        .mount(&server)
        .await;
    let client = client_for(&server.uri());

    let mut req = launch_request("modelpack");
    req.params
        .insert("trainer.train.epochs".into(), Parameter::Integer(900));
    let issues = preview_issues(&client, &req).await;
    assert_eq!(
        issue_paths(&issues),
        ["trainer.train.epochs", "experiment_id", "dataset_id"]
    );
    assert_eq!(issues[1].message, "experiment exp-20 not found");
    assert_eq!(issues[2].message, "dataset ds-30 not found");
}

#[tokio::test]
async fn preview_surfaces_other_lookup_errors() {
    let server = MockServer::start().await;
    mock_world(&server, fixture("modelpack")).await;
    override_rpc("dataset.get", rpc_error(403, "forbidden"))
        .mount(&server)
        .await;
    let client = client_for(&server.uri());

    match client
        .preview_training_session(&launch_request("modelpack"))
        .await
    {
        Err(Error::PermissionDenied(method)) => assert_eq!(method, "dataset.get"),
        other => panic!("unexpected result: {other:?}"),
    }
}

#[tokio::test]
async fn preview_checks_weights() {
    let server = MockServer::start().await;
    mock_world(&server, fixture("modelpack")).await;
    mock_rpc(
        &server,
        "trainer.session.get",
        rpc_result(training_session_json(0x1633)),
    )
    .await;
    mock_rpc(
        &server,
        "trainer.get_artifacts",
        rpc_result(json!([{"name": "last.keras", "modelType": "modelpack"}])),
    )
    .await;
    let client = client_for(&server.uri());

    let mut req = launch_request("modelpack");
    req.weights_session = Some(TrainingSessionID::from(0x1633u64));
    req.weights_artifact = Some("best.keras".into());
    let issues = preview_issues(&client, &req).await;
    assert_eq!(
        issues,
        [ParameterIssue {
            path: "weights_artifact".into(),
            message: "artifact 'best.keras' not found in session t-1633; artifacts: last.keras"
                .into(),
        }]
    );
}

#[tokio::test]
async fn preview_accepts_any_weights_session_body() {
    let server = MockServer::start().await;
    mock_world(&server, fixture("modelpack")).await;
    mock_rpc(
        &server,
        "trainer.session.get",
        rpc_result(json!({"id": 0x1633})),
    )
    .await;
    mock_rpc(
        &server,
        "trainer.get_artifacts",
        rpc_result(json!([{"name": "best.keras", "modelType": "modelpack"}])),
    )
    .await;
    let client = client_for(&server.uri());

    let mut req = launch_request("modelpack");
    req.weights_session = Some(TrainingSessionID::from(0x1633u64));
    req.weights_artifact = Some("best.keras".into());
    let plan = client
        .preview_training_session(&req)
        .await
        .expect("preview");
    assert_eq!(
        plan.request["data"]["trainer"]["weights"],
        json!({"weights_session": "t-1633", "weights_artifact": "best.keras"})
    );
}

#[tokio::test]
async fn preview_reports_a_missing_weights_session() {
    let server = MockServer::start().await;
    mock_world(&server, fixture("modelpack")).await;
    mock_rpc(&server, "trainer.session.get", rpc_error(101, "not found")).await;
    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("trainer.get_artifacts"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!([]))))
        .expect(0)
        .mount(&server)
        .await;
    let client = client_for(&server.uri());

    let mut req = launch_request("modelpack");
    req.weights_session = Some(TrainingSessionID::from(0x1633u64));
    req.weights_artifact = Some("best.keras".into());
    let issues = preview_issues(&client, &req).await;
    assert_eq!(
        issues,
        [ParameterIssue {
            path: "weights_session".into(),
            message: "training session t-1633 not found".into(),
        }]
    );
}

#[tokio::test]
async fn preview_combines_offline_and_preflight_issues() {
    let server = MockServer::start().await;
    mock_world(&server, fixture("modelpack")).await;
    mock_no_job_run(&server).await;
    let client = client_for(&server.uri());

    let mut req = launch_request("modelpack");
    req.tag_name = Some("nope".into());
    req.params.insert(
        "trainer.train.epochs".into(),
        Parameter::String("900".into()),
    );
    let issues = preview_issues(&client, &req).await;
    assert_eq!(issue_paths(&issues), ["trainer.train.epochs", "tag_name"]);

    let err = client
        .start_training_session(req)
        .await
        .expect_err("invalid launch");
    let text = err.to_string();
    assert!(
        text.starts_with("Invalid parameters:\n  trainer.train.epochs: "),
        "{text}"
    );
    assert!(
        text.ends_with("\n  tag_name: tag 'nope' not found in dataset ds-30; tags: v1, v2"),
        "{text}"
    );
}

#[tokio::test]
async fn preview_rejects_a_non_trainer_app() {
    let server = MockServer::start().await;
    let mut app = fixture("modelpack");
    app["type"] = json!("validator");
    mock_world(&server, app).await;
    let client = client_for(&server.uri());

    let issues = preview_issues(&client, &launch_request("modelpack")).await;
    assert_eq!(
        issues,
        [ParameterIssue {
            path: "trainer_type".into(),
            message: "app 'modelpack' is a validator app, not a trainer".into(),
        }]
    );
}

#[tokio::test]
async fn preview_rejects_an_app_without_a_batch_job() {
    let server = MockServer::start().await;
    let mut app = fixture("modelpack");
    let info = app["schema"]
        .as_array_mut()
        .expect("schema array")
        .iter_mut()
        .find(|f| f["type"] == "info")
        .expect("info entry");
    info.as_object_mut().expect("info object").remove("job-q");
    mock_world(&server, app).await;
    let client = client_for(&server.uri());

    let issues = preview_issues(&client, &launch_request("modelpack")).await;
    assert_eq!(
        issues,
        [ParameterIssue {
            path: "trainer_type".into(),
            message: "app 'modelpack' has no batch job configuration".into(),
        }]
    );
}

#[tokio::test]
async fn preview_warns_when_not_user_launchable() {
    let server = MockServer::start().await;
    let mut app = fixture("modelpack");
    app["user_launchable"] = json!(false);
    mock_world(&server, app).await;
    let client = client_for(&server.uri());

    let plan = client
        .preview_training_session(&launch_request("modelpack"))
        .await
        .expect("preview");
    assert_eq!(
        plan.warnings,
        ["app 'modelpack' is not marked as user launchable"]
    );
}

#[tokio::test]
async fn preview_of_a_user_managed_launch_returns_its_body() {
    let server = MockServer::start().await;
    mock_rpc(
        &server,
        "version.tag.list",
        rpc_result(json!([version_tag(2, "v2"), version_tag(1, "v1")])),
    )
    .await;
    Mock::given(method("POST"))
        .and(path("/api"))
        .and(rpc_method_body("cloud.server.start"))
        .respond_with(ResponseTemplate::new(500))
        .expect(0)
        .mount(&server)
        .await;
    let client = client_for(&server.uri());

    let mut req = launch_request("modelpack");
    req.is_local = true;
    let plan = client
        .preview_training_session(&req)
        .await
        .expect("preview");
    assert!(plan.app.is_none());
    assert_eq!(plan.method, "cloud.server.start");
    assert_eq!(plan.dataset_tag.as_deref(), Some("v2"));
    assert_eq!(plan.request["params"]["tag_name"], json!("v2"));
    assert!(plan.warnings.is_empty());
}

#[tokio::test]
async fn user_managed_launch_reports_invalid_parameter_paths() {
    let server = MockServer::start().await;
    let client = client_for(&server.uri());

    let mut req = launch_request("modelpack");
    req.is_local = true;
    req.tag_name = Some("v2".into());
    req.params.insert("trainer.".into(), Parameter::Integer(1));
    match client.start_training_session(req).await {
        Err(Error::ParameterValidation(issues)) => {
            assert_eq!(issue_paths(&issues), ["trainer."]);
        }
        other => panic!("unexpected result: {other:?}"),
    }
}

#[tokio::test]
async fn start_rejects_kubernetes_without_calling_the_server() {
    // No mocks are mounted: the request is refused before any RPC.
    let server = MockServer::start().await;
    let client = client_for(&server.uri());

    let mut req = launch_request("modelpack");
    req.is_local = false;
    req.is_kubernetes = true;

    let err = client
        .start_training_session(req)
        .await
        .expect_err("expected kubernetes to be refused");
    assert!(
        matches!(err, Error::InvalidParameters(ref msg) if msg.contains("kubernetes")),
        "expected InvalidParameters about kubernetes, got {err:?}"
    );
}
