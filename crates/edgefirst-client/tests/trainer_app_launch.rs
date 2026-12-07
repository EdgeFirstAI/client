// SPDX-License-Identifier: Apache-2.0
// Copyright © 2025 Au-Zone Technologies. All Rights Reserved.

//! Wiremock-backed tests for looking up Studio apps.

use base64::Engine as _;
use edgefirst_client::{Client, Error};
use serde_json::json;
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
        .and(body_partial_json(json!({
            "method": "app.list",
            "params": {"filter": {}}
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(all_fixtures())))
        .expect(1)
        .mount(&server)
        .await;
    let client = client_for(&server.uri());

    assert_eq!(client.apps(None).await.expect("apps").len(), 3);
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
