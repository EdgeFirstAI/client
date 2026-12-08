#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
# Copyright © 2026 Au-Zone Technologies. All Rights Reserved.

"""
Credential-free tests for ``Client.restore_snapshot`` and ``Snapshot.restore``.

A local JSON-RPC server stands in for Studio and records every request, so
the tests check the ``snapshots.restore`` parameters each call form sends and
that every rejected call fails before any request. The server runs in a child
process.
"""

import base64
import json
import subprocess
import sys
import tempfile
import unittest
from http.server import BaseHTTPRequestHandler, HTTPServer
from pathlib import Path

import edgefirst_client as ec


def _b64(data: bytes) -> str:
    return base64.b64encode(data).decode().rstrip("=")


# Unsigned JWT with server="test" and a far-future exp.
FAKE_JWT = ".".join(
    (
        _b64(b'{"alg":"none","typ":"JWT"}'),
        _b64(b'{"server":"test","exp":2000000000}'),
        _b64(b"sig"),
    )
)

SNAPSHOT = {
    "id": 0x10,
    "description": "drive.mcap",
    "status": "available",
    "path": "snapshots/drive.mcap",
    "date": "2026-12-01T10:00:00Z",
}

RESTORE_RESULT = {
    "id": 0x10,
    "description": "drive.mcap",
    "dataset_name": "drive",
    "dataset_id": 0x20,
    "annotation_set_id": 0x30,
    "task_id": 0x99,
}

TASK = {
    "id": 0x99,
    "type": "mcap-importer",
    "task_description": "restore drive.mcap",
    "status": "error",
    "message": "import failed",
    "error_messages": ["PreferredTopicNotFound: /camera/h264"],
    "created_date": "2026-12-01T10:00:00Z",
    "end_date": "2026-12-01T10:05:00Z",
}

ANNOTATION_SETS = [
    {"id": 0x30, "dataset_id": 0x20, "name": "annotations", "description": ""}
]


class _StudioStub(BaseHTTPRequestHandler):
    """Answers ``snapshots.get``, ``annset.list``, ``snapshots.restore`` and
    ``task.get``."""

    def do_POST(self):
        body = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        method = body.get("method")
        with open(self.server.record_path, "a") as record:
            record.write(json.dumps(body) + "\n")
        if method == "snapshots.get":
            reply = {"result": SNAPSHOT}
        elif method == "annset.list":
            reply = {"result": ANNOTATION_SETS}
        elif method == "snapshots.restore":
            reply = {"result": RESTORE_RESULT}
        elif method == "task.get":
            reply = {"result": TASK}
        else:
            reply = {"error": {"code": 101, "message": f"unexpected {method}"}}

        payload = json.dumps({"jsonrpc": "2.0", "id": "0", **reply}).encode()
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(payload)))
        self.end_headers()
        self.wfile.write(payload)

    def log_message(self, *args):
        pass


def _serve(record_path: str) -> None:
    """Child-process entry: serve the stub and print the bound port."""
    server = HTTPServer(("127.0.0.1", 0), _StudioStub)
    server.record_path = record_path
    print(server.server_address[1], flush=True)
    server.serve_forever()


class TestRestoreSnapshotWire(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.tmp = tempfile.TemporaryDirectory()
        cls.record = Path(cls.tmp.name) / "requests.jsonl"
        cls.server = subprocess.Popen(
            [
                sys.executable,
                "-m",
                "test.test_restore_snapshot_wire",
                "--serve",
                str(cls.record),
            ],
            cwd=Path(__file__).resolve().parents[1],
            stdout=subprocess.PIPE,
            text=True,
        )
        port = int(cls.server.stdout.readline())
        cls.client = (
            ec.Client()
            .with_memory_storage()
            .with_token(FAKE_JWT)
            .with_url(f"http://127.0.0.1:{port}")
        )

    @classmethod
    def tearDownClass(cls):
        cls.server.terminate()
        cls.server.wait()
        cls.server.stdout.close()
        cls.tmp.cleanup()

    def setUp(self):
        self.record.unlink(missing_ok=True)

    def requests(self, method):
        """Parameters of each ``method`` request since ``setUp``."""
        if not self.record.exists():
            return []
        bodies = [json.loads(line) for line in self.record.read_text().splitlines()]
        return [b["params"] for b in bodies if b["method"] == method]

    def restore_params(self):
        sent = self.requests("snapshots.restore")
        self.assertEqual(len(sent), 1)
        return sent[0]

    def assert_no_request(self):
        self.assertFalse(self.record.exists(), "a request was sent")

    def test_defaults_send_only_the_ids(self):
        result = self.client.restore_snapshot("p-1", "ss-10")
        self.assertEqual(
            self.restore_params(),
            {"project_id": 1, "snapshot_id": 0x10, "depth_gen": False},
        )
        self.assertEqual(str(result.dataset_id), "ds-20")
        self.assertEqual(str(result.annotation_set_id), "as-30")
        self.assertEqual(str(result.task_id), "task-99")

    def test_positional_call_from_2_22(self):
        self.client.restore_snapshot(
            "p-1",
            "ss-10",
            ["camera_h264"],
            ["person", "car"],
            True,
            "Highway",
            "Collected on the highway",
        )
        self.assertEqual(
            self.restore_params(),
            {
                "project_id": 1,
                "snapshot_id": 0x10,
                "enabled_topics": ["camera_h264"],
                "label_names": ["person", "car"],
                "agtg_pipeline": True,
                "depth_gen": True,
                "dataset_name": "Highway",
                "dataset_description": "Collected on the highway",
            },
        )

    def test_positional_call_from_2_22_with_empty_strings(self):
        self.client.restore_snapshot("p-1", "ss-10", [], [], False, "", "")
        self.assertEqual(
            self.restore_params(),
            {"project_id": 1, "snapshot_id": 0x10, "depth_gen": False},
        )

    def test_empty_strings_are_unset(self):
        self.client.restore_snapshot(
            "p-1",
            "ss-10",
            dataset_name="",
            dataset_description="",
            dataset_id="ds-20",
            preferred_topic="",
        )
        self.assertEqual(
            self.restore_params(),
            {
                "project_id": 1,
                "snapshot_id": 0x10,
                "depth_gen": False,
                "dataset_id": 0x20,
            },
        )

    def test_positional_call_from_2_22_with_empty_lists(self):
        self.client.restore_snapshot("p-1", "ss-10", [], [], False)
        self.assertEqual(
            self.restore_params(),
            {"project_id": 1, "snapshot_id": 0x10, "depth_gen": False},
        )

    def test_keyword_options(self):
        self.client.restore_snapshot(
            "p-1",
            "ss-10",
            topics=["lidar_pcd"],
            dataset_id="ds-20",
            annotation_set_id="as-30",
            preferred_topic="/lidar/points",
            fps=2,
            model_session="t-40",
            model_artifact="model.fp32.onnx",
        )
        self.assertEqual(
            self.restore_params(),
            {
                "project_id": 1,
                "snapshot_id": 0x10,
                "enabled_topics": ["lidar_pcd"],
                "preferred_topic": "/lidar/points",
                "fps": 2,
                "train_session_id": 0x40,
                "artifact": "model.fp32.onnx",
                "depth_gen": False,
                "dataset_id": 0x20,
                "annotation_set_id": 0x30,
            },
        )

    def test_fps_none_and_zero_import_at_the_recorded_rate(self):
        for fps in (None, 0):
            with self.subTest(fps=fps):
                self.record.unlink(missing_ok=True)
                self.client.restore_snapshot("p-1", "ss-10", fps=fps)
                self.assertNotIn("fps", self.restore_params())

    def test_new_options_are_keyword_only(self):
        with self.assertRaises(TypeError):
            self.client.restore_snapshot(
                "p-1", "ss-10", [], [], False, None, None, "ds-20"
            )
        self.assert_no_request()

    def test_invalid_combinations_raise_value_error_before_any_request(self):
        cases = {
            "annotation set without dataset": {"annotation_set_id": "as-30"},
            "name with existing dataset": {
                "dataset_id": "ds-20",
                "dataset_name": "n",
            },
            "description with existing dataset": {
                "dataset_id": "ds-20",
                "dataset_description": "d",
            },
            "model session without artifact": {"model_session": "t-40"},
            "model artifact without session": {"model_artifact": "m.onnx"},
            "model with COCO labels": {
                "autolabel": ["person"],
                "model_session": "t-40",
                "model_artifact": "m.onnx",
            },
            "negative fps": {"fps": -1},
            "empty COCO label": {"autolabel": ["person", ""]},
            "empty artifact": {"model_session": "t-40", "model_artifact": ""},
            "topic path": {"topics": ["/camera/h264"]},
            "annotation set of another dataset": {
                "dataset_id": "ds-20",
                "annotation_set_id": "as-31",
            },
        }
        for case, kwargs in cases.items():
            with self.subTest(case):
                self.record.unlink(missing_ok=True)
                with self.assertRaises(ValueError):
                    self.client.restore_snapshot("p-1", "ss-10", **kwargs)
                self.assertEqual(self.requests("snapshots.restore"), [])

    def test_bad_ids_raise_value_error_before_any_request(self):
        cases = {
            "project_id": (("bogus", "ss-10"), {}),
            "snapshot_id": (("p-1", "ds-10"), {}),
            "dataset_id": (("p-1", "ss-10"), {"dataset_id": "as-20"}),
            "annotation_set_id": (
                ("p-1", "ss-10"),
                {"dataset_id": "ds-20", "annotation_set_id": "as-zz"},
            ),
            "model_session": (
                ("p-1", "ss-10"),
                {"model_session": "bogus", "model_artifact": "m.onnx"},
            ),
        }
        for case, (args, kwargs) in cases.items():
            with self.subTest(case):
                with self.assertRaises(ValueError) as raised:
                    self.client.restore_snapshot(*args, **kwargs)
                self.assertIn(case, str(raised.exception))
                self.assert_no_request()

    def test_id_of_the_wrong_type_raises_type_error(self):
        with self.assertRaises(TypeError):
            self.client.restore_snapshot("p-1", "ss-10", dataset_id=1.5)
        self.assert_no_request()

    def test_id_objects_are_accepted(self):
        self.client.restore_snapshot(
            ec.ProjectID("p-1"),
            ec.SnapshotID("ss-10"),
            dataset_id=ec.DatasetID("ds-20"),
            model_session=ec.TrainingSessionID("t-40"),
            model_artifact="m.onnx",
        )
        params = self.restore_params()
        self.assertEqual(params["dataset_id"], 0x20)
        self.assertEqual(params["train_session_id"], 0x40)

    def test_snapshot_restore_forwards_every_option(self):
        snapshot = self.client.snapshot("ss-10")
        self.record.unlink(missing_ok=True)
        snapshot.restore(
            "p-1",
            ["camera_jpeg"],
            ["person"],
            True,
            dataset_name="Highway",
            preferred_topic="/camera/jpeg",
            fps=5,
        )
        self.assertEqual(
            self.restore_params(),
            {
                "project_id": 1,
                "snapshot_id": 0x10,
                "enabled_topics": ["camera_jpeg"],
                "preferred_topic": "/camera/jpeg",
                "fps": 5,
                "label_names": ["person"],
                "agtg_pipeline": True,
                "depth_gen": True,
                "dataset_name": "Highway",
            },
        )

    def test_snapshot_restore_into_existing_dataset(self):
        snapshot = self.client.snapshot("ss-10")
        self.record.unlink(missing_ok=True)
        snapshot.restore(
            "p-1",
            dataset_id="ds-20",
            annotation_set_id="as-30",
            model_session="t-40",
            model_artifact="m.onnx",
        )
        params = self.restore_params()
        self.assertEqual(params["dataset_id"], 0x20)
        self.assertEqual(params["annotation_set_id"], 0x30)
        self.assertEqual(params["train_session_id"], 0x40)
        self.assertNotIn("agtg_pipeline", params)

    def test_snapshot_restore_rejects_invalid_combinations(self):
        snapshot = self.client.snapshot("ss-10")
        self.record.unlink(missing_ok=True)
        with self.assertRaises(ValueError):
            snapshot.restore("p-1", annotation_set_id="as-30")
        self.assert_no_request()

    def test_restore_task_reports_its_message_and_errors(self):
        result = self.client.restore_snapshot("p-1", "ss-10")
        task = self.client.task_info(result.task_id)
        self.assertEqual(task.status, "error")
        self.assertEqual(task.message, "import failed")
        self.assertEqual(task.error_messages, ["PreferredTopicNotFound: /camera/h264"])


if __name__ == "__main__":
    if len(sys.argv) == 3 and sys.argv[1] == "--serve":
        _serve(sys.argv[2])
    else:
        unittest.main()
