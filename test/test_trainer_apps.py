#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
# Copyright © 2026 Au-Zone Technologies. All Rights Reserved.

"""
Credential-free tests for the app catalogue and training launch preview,
served by a local JSON-RPC stub running in a child process.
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

FIXTURES = (
    Path(__file__).resolve().parents[1]
    / "crates"
    / "edgefirst-client"
    / "tests"
    / "fixtures"
    / "apps"
)


def _b64(data: bytes) -> str:
    return base64.b64encode(data).decode().rstrip("=")


# Unsigned JWT with a far-future exp.
FAKE_JWT = ".".join(
    (
        _b64(b'{"alg":"none","typ":"JWT"}'),
        _b64(b'{"server":"test","exp":2000000000}'),
        _b64(b"sig"),
    )
)

APP_NAMES = ("modelpack", "fusion", "edgefirst-studio-ultralytics")


def _version_tag(serial: int, name: str) -> dict:
    return {
        "id": serial,
        "dataset_id": 0x30,
        "name": name,
        "serial": serial,
        "created_by": "tester",
        "created_at": "2026-01-01T00:00:00Z",
    }


WORLD = {
    "trainer.get": {
        "id": 0x20,
        "project_id": 0x10,
        "name": "experiment",
        "description": "",
    },
    "dataset.get": {
        "id": 0x30,
        "project_id": 0x11,
        "name": "dataset",
        "description": "",
        "cloud_key": "datasets/48",
        "createdAt": "2026-01-01T00:00:00Z",
    },
    "annset.list": [
        {
            "id": 0x40,
            "dataset_id": 0x30,
            "name": "annotations",
            "description": "",
        }
    ],
    "groups.list": [{"id": 1, "name": "train"}, {"id": 2, "name": "val"}],
    "version.tag.list": [_version_tag(1, "v1"), _version_tag(2, "v2")],
    "trainer.server.schema": {"schema_list": []},
}


def _fixture(name: str) -> dict:
    return json.loads((FIXTURES / f"{name}.json").read_text())


class _StudioStub(BaseHTTPRequestHandler):
    """Answers the app, trainer and dataset calls a launch preview makes."""

    def do_POST(self):
        body = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        method = body.get("method")
        params = body.get("params") or {}
        if method == "app.get":
            name = params.get("name")
            if name in APP_NAMES:
                reply = {"result": _fixture(name)}
            else:
                reply = {"error": {"code": 101, "message": "no rows"}}
        elif method == "trainer.server.schema" and "type" in params:
            reply = {"result": []}
        elif method == "app.list":
            reply = {"result": [_fixture(name) for name in APP_NAMES]}
        elif method == "job.run":
            with open(self.server.record_path, "a") as record:
                record.write(json.dumps(params) + "\n")
            reply = {"error": {"code": 3, "message": "unexpected launch"}}
        elif method in WORLD:
            reply = {"result": WORLD[method]}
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


class TestTrainerApps(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.tmp = tempfile.TemporaryDirectory()
        cls.record = Path(cls.tmp.name) / "job_run.jsonl"
        cls.server = subprocess.Popen(
            [
                sys.executable,
                "-m",
                "test.test_trainer_apps",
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

    def preview(self, trainer_type="modelpack", **kwargs):
        return self.client.preview_training_session(
            16, "golden", 32, trainer_type, 48, 64, **kwargs
        )

    def test_apps_and_catalogue(self):
        app = self.client.app("ultralytics")
        self.assertEqual(app.name, "edgefirst-studio-ultralytics")
        paths = [p.path for p in app.schema.parameters()]
        self.assertIn("trainer.train.epochs", paths)

        fusion = self.client.app("fusion")
        conditions = [
            p.condition
            for p in fusion.schema.parameters()
            if p.path == "input.radar.module.mode"
        ]
        self.assertIn(
            {
                "kind": "option",
                "path": "input.radar.module",
                "value": "DRVEGRD-169",
            },
            conditions,
        )
        self.assertEqual(
            sorted(a.name for a in self.client.apps()), sorted(APP_NAMES)
        )

    def test_preview_returns_the_golden_request(self):
        plan = self.preview()
        golden = json.loads((FIXTURES / "modelpack.defaults.request.json").read_text())
        self.assertEqual(plan.request, golden)
        self.assertEqual(plan.dataset_tag, "v2")
        self.assertEqual(plan.method, "job.run")
        self.assertEqual(plan.app.name, "modelpack")
        self.assertEqual(plan.warnings, [])
        self.assertFalse(self.record.exists())

    def test_preview_accepts_python_scalars(self):
        plan = self.preview(
            params={"trainer.train.epochs": 7, "input.letterbox": False}
        )
        data = plan.request["data"]
        self.assertEqual(data["trainer"]["train"]["epochs"], 7)
        self.assertIs(data["input"]["letterbox"], False)

    def test_validation_error_carries_issues(self):
        with self.assertRaises(ec.ParameterValidationError) as ctx:
            self.preview(params={"trainer.train.epochs": 900})
        err = ctx.exception
        self.assertIsInstance(err, ValueError)
        self.assertIn(
            ("trainer.train.epochs", "900 is above the maximum 500"), err.issues
        )

    def test_invalid_start_submits_nothing(self):
        with self.assertRaises(ec.ParameterValidationError) as ctx:
            self.client.start_training_session(
                16,
                "golden",
                32,
                "modelpack",
                48,
                64,
                params={"trainer.train.epochs": 900},
            )
        self.assertIn(
            ("trainer.train.epochs", "900 is above the maximum 500"),
            ctx.exception.issues,
        )
        self.assertFalse(self.record.exists())

    def test_unknown_trainer_type_raises_value_error(self):
        with self.assertRaises(ValueError) as ctx:
            self.preview("nonesuch")
        self.assertNotIsInstance(ctx.exception, ec.ParameterValidationError)
        self.assertIn("no app named 'nonesuch'", str(ctx.exception))

    def test_deprecated_schema_calls_warn(self):
        with self.assertWarns(DeprecationWarning):
            self.client.trainer_schemas()
        with self.assertWarns(DeprecationWarning):
            self.assertEqual(self.client.trainer_schema("modelpack"), [])


if __name__ == "__main__":
    if len(sys.argv) == 3 and sys.argv[1] == "--serve":
        _serve(sys.argv[2])
    else:
        unittest.main()
