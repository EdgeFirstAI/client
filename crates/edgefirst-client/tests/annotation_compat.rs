// SPDX-License-Identifier: Apache-2.0
// Copyright © 2026 Au-Zone Technologies. All Rights Reserved.

//! Wiremock-backed tests for how annotation `attributes`, `tracking_id` and
//! scores read from, and write to, servers of different vintages.

use base64::Engine as _;
use edgefirst_client::{
    Annotation, AnnotationSetID, AnnotationType, Client, DatasetID, Sample, SampleFile,
};
use serde_json::{Value, json};
use serial_test::serial;
use std::sync::{Arc, Mutex};
use wiremock::matchers::{body_partial_json, method, path};
use wiremock::{Mock, MockServer, Request, Respond, ResponseTemplate};

fn b64(bytes: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD_NO_PAD.encode(bytes)
}

fn fake_jwt() -> String {
    let header = b64(b"{\"alg\":\"none\",\"typ\":\"JWT\"}");
    let payload = b64(b"{\"server\":\"test\",\"exp\":2000000000}");
    format!("{header}.{payload}.{}", b64(b"signature"))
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

fn rpc_result(result: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": "0", "result": result })
}

async fn mount_rpc(server: &MockServer, rpc_method: &str, result: Value) {
    Mock::given(method("POST"))
        .and(path("/api"))
        .and(body_partial_json(json!({ "method": rpc_method })))
        .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(result)))
        .mount(server)
        .await;
}

/// Mounts the lookups and one `samples.list` page that `samples` and
/// `annotations` need.
async fn mount_dataset(server: &MockServer, samples: Value) {
    let total: usize = samples.as_array().map_or(0, |s| {
        s.iter()
            .map(|s| s["annotations"].as_array().map_or(0, Vec::len))
            .sum()
    });
    mount_rpc(
        server,
        "label.list",
        json!([
            {"id": 1, "index": 0, "name": "pedestrian"},
            {"id": 2, "index": 3, "name": "car"}
        ]),
    )
    .await;
    mount_rpc(server, "samples.count", json!({ "total": total })).await;
    mount_rpc(
        server,
        "annset.get",
        json!({"id": 5, "dataset_id": 1, "name": "default", "description": ""}),
    )
    .await;
    mount_rpc(
        server,
        "samples.list",
        json!({ "samples": samples, "continue_token": null }),
    )
    .await;
}

fn mixed_attribute_page() -> Value {
    json!([{
        "id": 1,
        "image_name": "mixed.jpg",
        "group_name": "train",
        "width": 100,
        "height": 100,
        "annotations": [
            {
                "object_reference": "good",
                "tracking_id": "trk-1",
                "label_name": "pedestrian",
                "label_index": 0,
                "attributes": {"truncation": 1, "occlusion": 2},
                "box2d": {"x": 0.1, "y": 0.1, "w": 0.2, "h": 0.2, "score": 0.5}
            },
            {
                "object_reference": "partial",
                "tracking_id": "",
                "label_name": "car",
                "label_index": 3,
                "attributes": {"truncation": "high", "occlusion": 1},
                "box2d": {"x": 0.2, "y": 0.2, "w": 0.2, "h": 0.2}
            },
            {
                "object_reference": "array",
                "tracking_id": null,
                "label_name": "car",
                "label_index": 3,
                "attributes": [1, 2],
                "box2d": {"x": 0.3, "y": 0.3, "w": 0.2, "h": 0.2}
            },
            {
                "object_reference": "null",
                "tracking_id": "trk-4",
                "label_name": "car",
                "label_index": 3,
                "attributes": null,
                "box2d": {"x": 0.4, "y": 0.4, "w": 0.2, "h": 0.2}
            },
            {
                "object_reference": "range",
                "label_name": "car",
                "label_index": 3,
                "attributes": {"truncation": 300, "occlusion": -1},
                "box2d": {"x": 0.5, "y": 0.5, "w": 0.2, "h": 0.2}
            },
            {
                "object_reference": "empty",
                "label_name": "car",
                "label_index": 3,
                "attributes": {},
                "box2d": {"x": 0.6, "y": 0.6, "w": 0.2, "h": 0.2}
            },
            {
                "object_reference": "scalar",
                "label_name": "car",
                "label_index": 3,
                "attributes": "x",
                "box2d": {"x": 0.7, "y": 0.7, "w": 0.2, "h": 0.2}
            }
        ]
    }])
}

fn check_mixed_annotations(annotations: &[Annotation]) {
    let by_ref = |name: &str| -> &Annotation {
        annotations
            .iter()
            .find(|a| a.object_id().map(String::as_str) == Some(name))
            .unwrap_or_else(|| panic!("annotation {name} missing"))
    };
    assert_eq!(annotations.len(), 7);

    let good = by_ref("good");
    assert_eq!(good.tracking_id().map(String::as_str), Some("trk-1"));
    assert_eq!((good.truncation(), good.occlusion()), (Some(1), Some(2)));
    assert_eq!(good.box2d_score(), Some(0.5));

    let partial = by_ref("partial");
    assert_eq!(partial.tracking_id(), None);
    assert_eq!((partial.truncation(), partial.occlusion()), (None, Some(1)));

    assert_eq!(by_ref("array").attributes(), None);
    assert_eq!(by_ref("array").tracking_id(), None);
    assert_eq!(by_ref("null").attributes(), None);
    assert_eq!(
        by_ref("null").tracking_id().map(String::as_str),
        Some("trk-4")
    );
    assert_eq!(by_ref("range").attributes(), None);
    assert_eq!(by_ref("empty").attributes(), None);
    assert_eq!(by_ref("scalar").attributes(), None);
}

/// A page mixing valid, partly valid and malformed `attributes` and
/// `tracking_id` values loads; only the bad parts read as absent.
#[tokio::test]
#[serial]
async fn samples_with_mixed_valid_and_malformed_attributes_load_with_bad_parts_absent() {
    let server = MockServer::start().await;
    mount_dataset(&server, mixed_attribute_page()).await;

    let samples = client_for(&server.uri())
        .samples(DatasetID::from(1u64), None, &[], &[], &[], None, None)
        .await
        .expect("page with malformed attributes should load");
    assert_eq!(samples.len(), 1);
    check_mixed_annotations(samples[0].annotations());

    #[cfg(feature = "polars")]
    {
        let df = edgefirst_client::samples_dataframe(&samples).unwrap();
        assert_eq!(df.height(), 7);
        let non_null =
            |name: &str| df.column(name).unwrap().len() - df.column(name).unwrap().null_count();
        assert_eq!(non_null("tracking_id"), 2);
        assert_eq!(non_null("truncation"), 1);
        assert_eq!(non_null("occlusion"), 2);
    }
}

/// `annotations` reads the same page the same way as `samples`.
#[tokio::test]
#[serial]
async fn annotations_with_mixed_valid_and_malformed_attributes_load_with_bad_parts_absent() {
    let server = MockServer::start().await;
    mount_dataset(&server, mixed_attribute_page()).await;

    let annotations = client_for(&server.uri())
        .annotations(
            AnnotationSetID::from(5u64),
            &[],
            &[AnnotationType::Box2d],
            None,
            None,
        )
        .await
        .expect("page with malformed attributes should load");
    check_mixed_annotations(&annotations);
}

/// A dataframe built from a sample with the new fields and a sample from an
/// older server (fields absent) has nullable columns, null for the old rows.
#[cfg(feature = "polars")]
#[tokio::test]
#[serial]
async fn dataframe_from_old_and_new_server_samples_has_nullable_columns() {
    use polars::prelude::DataType;

    let server = MockServer::start().await;
    mount_dataset(
        &server,
        json!([
            {
                "id": 1,
                "image_name": "new.jpg",
                "width": 10,
                "height": 10,
                "annotations": [{
                    "object_reference": "n",
                    "tracking_id": "trk-9",
                    "label_name": "car",
                    "label_index": 3,
                    "attributes": {"occlusion": 1},
                    "box2d": {"x": 0.1, "y": 0.1, "w": 0.2, "h": 0.2, "score": 0.9}
                }]
            },
            {
                "id": 2,
                "image_name": "old.jpg",
                "width": 10,
                "height": 10,
                "annotations": [{
                    "object_reference": "o",
                    "label_name": "pedestrian",
                    "label_index": 0,
                    "box2d": {"x": 0.3, "y": 0.3, "w": 0.2, "h": 0.2}
                }]
            }
        ]),
    )
    .await;

    let samples = client_for(&server.uri())
        .samples(DatasetID::from(1u64), None, &[], &[], &[], None, None)
        .await
        .unwrap();
    let df = edgefirst_client::samples_dataframe(&samples).unwrap();
    assert_eq!(df.height(), 2);

    let object_ids = df.column("object_id").unwrap().str().unwrap();
    let new_row = object_ids.iter().position(|n| n == Some("n")).unwrap();
    let old_row = 1 - new_row;

    let tracking = df.column("tracking_id").unwrap();
    assert_eq!(tracking.dtype(), &DataType::String);
    assert_eq!(tracking.str().unwrap().get(new_row), Some("trk-9"));
    assert_eq!(tracking.str().unwrap().get(old_row), None);

    let occlusion = df.column("occlusion").unwrap();
    assert_eq!(occlusion.u32().unwrap().get(new_row), Some(1));
    assert_eq!(occlusion.u32().unwrap().get(old_row), None);
    assert!(
        df.column("truncation").is_err(),
        "truncation is absent when no row has it"
    );

    let score = df.column("box2d_score").unwrap();
    assert_eq!(score.f32().unwrap().get(new_row), Some(0.9));
    assert_eq!(score.f32().unwrap().get(old_row), None);
}

#[derive(Clone, Default)]
struct Capture(Arc<Mutex<Vec<Value>>>);

impl Respond for Capture {
    fn respond(&self, request: &Request) -> ResponseTemplate {
        let body: Value = serde_json::from_slice(&request.body).expect("json body");
        self.0.lock().unwrap().push(body);
        ResponseTemplate::new(200).set_body_json(rpc_result(json!([{
            "uuid": "11111111-1111-1111-1111-111111111111",
            "urls": []
        }])))
    }
}

/// The populate payload carries `tracking_id` and `attributes` when set and
/// omits them when not.
#[tokio::test]
#[serial]
async fn populate_payload_includes_tracking_id_and_attributes_only_when_set() {
    let server = MockServer::start().await;
    let capture = Capture::default();
    Mock::given(method("POST"))
        .and(path("/api"))
        .and(body_partial_json(json!({ "method": "samples.populate2" })))
        .respond_with(capture.clone())
        .mount(&server)
        .await;

    let mut tracked = Annotation::new();
    tracked.set_object_id(Some("tracked".into()));
    tracked.set_tracking_id(Some("trk-1".into()));
    tracked.set_truncation(Some(0));
    tracked.set_occlusion(Some(2));
    tracked.set_box2d(Some(edgefirst_client::Box2d::new(0.1, 0.1, 0.2, 0.2)));
    let mut plain = Annotation::new();
    plain.set_object_id(Some("plain".into()));
    plain.set_tracking_id(Some(String::new()));
    plain.set_box2d(Some(edgefirst_client::Box2d::new(0.3, 0.3, 0.2, 0.2)));

    let mut sample = Sample::new();
    sample.files = vec![SampleFile::with_filename(
        "image".to_string(),
        "roundtrip.png".to_string(),
    )];
    sample.annotations = vec![tracked, plain];

    client_for(&server.uri())
        .populate_samples(
            DatasetID::from(1u64),
            Some(AnnotationSetID::from(2u64)),
            vec![sample],
            None,
        )
        .await
        .expect("populate");

    let bodies = capture.0.lock().unwrap();
    assert_eq!(bodies.len(), 1);
    let anns = bodies[0]["params"]["samples"][0]["annotations"]
        .as_array()
        .expect("annotations array");
    let find = |r: &str| {
        anns.iter()
            .find(|a| a["object_reference"] == r)
            .unwrap_or_else(|| panic!("{r} missing in {anns:?}"))
    };
    assert_eq!(find("tracked")["tracking_id"], "trk-1");
    assert_eq!(
        find("tracked")["attributes"],
        json!({"truncation": 0, "occlusion": 2})
    );
    for key in ["tracking_id", "attributes"] {
        assert!(
            find("plain").get(key).is_none(),
            "plain annotation sent {key}: {:?}",
            find("plain")
        );
    }
}
