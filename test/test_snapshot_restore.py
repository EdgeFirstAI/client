#!/usr/bin/env python3
"""
Studio integration tests for ``Client.restore_snapshot``.

Mirrors ``test_snapshot_restore_with_mcap_processing`` in the CLI tests, in
the same order:

1. Restore an MCAP snapshot into a new dataset with AGTG and auto-depth.
2. Restore an MCAP snapshot into an existing dataset with a preferred topic.
3. Restore an MCAP snapshot limited to image topics.
4. Restore an EdgeFirst Dataset snapshot using a custom model.

Fixtures are found by name in the "Unit Testing" project and a missing
fixture skips the test. ``TEST_RESTORE_TIMEOUT`` sets the seconds to wait for
each restore task.

The topic filter needs a server with dve-database v4.7.x or later.
"""

import time
import unittest
from os import environ
from types import SimpleNamespace

from edgefirst_client import AnnotationType, FileType

from test import (
    TEST_PROJECT_NAME,
    delete_and_purge_dataset,
    get_client,
)

# 4GB+ MCAP fixture with person, truck, and car samples
MCAP_SNAPSHOT_DEFAULT = "unit-testing-verdin-imx8mp"
# 14MB Zip and Arrow fixture with coffee cup samples
ZIP_ARROW_SNAPSHOT_DEFAULT = "unit-testing-coffeecup-desk"
# Custom model training session on Coffee Cup for auto-annotation
CUSTOM_TRAIN_SESSION = "MPKcsp19n-seg-coffeecups"
MODEL_ARTIFACT_SUFFIX = ".fp32.onnx"
RESTORE_TIMEOUT = int(environ.get("TEST_RESTORE_TIMEOUT", "1800"))
POLL_INTERVAL = 10
TERMINAL_STATUSES = ("complete", "error", "terminated", "deleted")
SENSOR_FILE_TYPES = [
    FileType.LidarPcd,
    FileType.LidarDepth,
    FileType.LidarReflect,
    FileType.RadarPcd,
    FileType.RadarCube,
]


class TestSnapshotRestore(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.client = get_client()
        projects = cls.client.projects(TEST_PROJECT_NAME)
        if not projects:
            raise unittest.SkipTest(f"Project {TEST_PROJECT_NAME!r} not found")
        cls.project_id = str(projects[0].id)
        cls.snapshots = cls.client.snapshots()
        cls.datasets = []

    @classmethod
    def tearDownClass(cls):
        for dataset_id in cls.datasets:
            try:
                delete_and_purge_dataset(cls.client, dataset_id)
            except Exception as err:
                print(f"Could not delete {dataset_id}: {err}")

    def find_snapshot(self, key):
        """Find an available snapshot by description prefix."""
        for snapshot in self.snapshots:
            if snapshot.status == "available" and snapshot.description.startswith(key):
                return str(snapshot.id)
        self.skipTest(f"No available snapshot matching {key!r}")

    def find_session_model(self):
        """Find the custom training session and its .fp32.onnx artifact."""
        for experiment in self.client.experiments(self.project_id):
            for session in experiment.training_sessions(CUSTOM_TRAIN_SESSION):
                if session.name != CUSTOM_TRAIN_SESSION:
                    continue
                for artifact in session.artifacts():
                    if artifact.name.endswith(MODEL_ARTIFACT_SUFFIX):
                        return str(session.id), artifact.name
        self.skipTest(
            f"No training session {CUSTOM_TRAIN_SESSION!r} with a "
            f"{MODEL_ARTIFACT_SUFFIX} artifact"
        )

    def create_dataset(self, name):
        dataset_id = self.client.create_dataset(self.project_id, name)
        self.track(dataset_id)
        return dataset_id

    def track(self, dataset_id):
        """Record a dataset for cleanup, once."""
        if str(dataset_id) not in [str(d) for d in self.datasets]:
            self.datasets.append(dataset_id)

    def wait_for_task(self, task_id):
        """Poll a restore task until it reaches a terminal status."""
        self.assertIsNotNone(task_id, "restore returned no task ID")
        deadline = time.monotonic() + RESTORE_TIMEOUT
        status = ""
        while time.monotonic() < deadline:
            status = self.client.task_info(task_id).status.lower()
            if status in TERMINAL_STATUSES:
                break
            time.sleep(POLL_INTERVAL)
        self.assertEqual(status, "complete", f"restore task ended {status!r}")

    def restore(self, snapshot_id, **kwargs):
        """Start a restore, track its dataset for cleanup and wait."""
        result = self.client.restore_snapshot(self.project_id, snapshot_id, **kwargs)
        if result.dataset_id is not None:
            self.track(result.dataset_id)
        self.wait_for_task(result.task_id)
        return result.dataset_id

    def image_count(self, dataset_id):
        return self.client.samples_count(dataset_id).total

    def contents(self, dataset_id):
        """Read the labels, annotations and sample files of a dataset."""
        annotation_sets = self.client.annotation_sets(dataset_id)
        self.assertGreater(len(annotation_sets), 0)
        annotated = self.client.samples(
            dataset_id,
            annotation_set_id=annotation_sets[0].id,
            annotation_types=[
                AnnotationType.Box2d,
                AnnotationType.Box3d,
                AnnotationType.Polygon,
                AnnotationType.Mask,
            ],
        )
        box2d_labels = set()
        segmentation_labels = set()
        box3d_count = 0
        for sample in annotated:
            for annotation in sample.annotations:
                if annotation.box2d is not None:
                    box2d_labels.add(annotation.label)
                if annotation.box3d is not None:
                    box3d_count += 1
                if annotation.polygon is not None or annotation.mask is not None:
                    segmentation_labels.add(annotation.label)
        images = self.client.samples(dataset_id, types=[FileType.Image])
        return SimpleNamespace(
            labels={label.name for label in self.client.labels(dataset_id)},
            box2d_labels=box2d_labels,
            segmentation_labels=segmentation_labels,
            box3d_count=box3d_count,
            image_samples=self.image_count(dataset_id),
            depth_samples=self.client.samples_count(
                dataset_id, types=[FileType.LidarDepth]
            ).total,
            sensor_samples=self.client.samples_count(
                dataset_id, types=SENSOR_FILE_TYPES
            ).total,
            located_samples=sum(
                1 for s in images if s.location is not None or s.pose is not None
            ),
        )

    def test_1_restore_new_dataset_with_agtg_and_depth(self):
        snapshot_id = self.find_snapshot(MCAP_SNAPSHOT_DEFAULT)
        dataset_id = self.restore(
            snapshot_id,
            autolabel=["person", "car", "truck"],
            autodepth=True,
            dataset_name="restore-snapshot-test-1",
            dataset_description=(
                "Autolabel with 'person', 'car', and 'truck' classes and autodepth"
            ),
            fps=1,
        )
        self.assertIsNotNone(dataset_id)
        contents = self.contents(dataset_id)
        self.assertGreater(contents.image_samples, 0)
        for label in ("person", "car", "truck"):
            self.assertIn(label, contents.labels)
        self.assertTrue(contents.box2d_labels, "no 2D boxes")
        self.assertGreater(contents.box3d_count, 0, "no 3D boxes")
        self.assertTrue(contents.segmentation_labels, "no masks")
        self.assertGreater(contents.depth_samples, 0, "no depth maps")

    def test_2_restore_existing_dataset_with_preferred_topic(self):
        snapshot_id = self.find_snapshot(MCAP_SNAPSHOT_DEFAULT)
        dataset_id = self.create_dataset("restore-snapshot-test-2")
        self.restore(
            snapshot_id,
            dataset_id=dataset_id,
            preferred_topic="/lidar/points",
            fps=1,
        )
        contents = self.contents(dataset_id)
        self.assertGreater(contents.image_samples, 0)
        self.assertIn("person", contents.box2d_labels, "no 2D boxes of person")

    def test_3_restore_image_topics_only(self):
        snapshot_id = self.find_snapshot(MCAP_SNAPSHOT_DEFAULT)
        dataset_id = self.restore(
            snapshot_id,
            topics=["camera_jpeg", "camera_h264"],
            dataset_name="restore-snapshot-test-3",
            dataset_description="Dataset with only image topics",
            fps=1,
        )
        self.assertIsNotNone(dataset_id)
        contents = self.contents(dataset_id)
        self.assertGreater(contents.image_samples, 0)
        self.assertEqual(contents.sensor_samples, 0, "radar or lidar not filtered")
        self.assertEqual(contents.located_samples, 0, "pose or gps not filtered")

    def test_4_restore_with_custom_model(self):
        snapshot_id = self.find_snapshot(ZIP_ARROW_SNAPSHOT_DEFAULT)
        session_id, model_artifact = self.find_session_model()
        dataset_id = self.create_dataset("restore-snapshot-test-4")
        self.restore(
            snapshot_id,
            dataset_id=dataset_id,
            train_session_id=session_id,
            model_artifact=model_artifact,
        )
        contents = self.contents(dataset_id)
        self.assertGreater(contents.image_samples, 0)
        self.assertIn("coffeecup", contents.box2d_labels, "no 2D boxes of coffeecup")
        self.assertIn(
            "coffeecup", contents.segmentation_labels, "no masks of coffeecup"
        )


if __name__ == "__main__":
    unittest.main()
