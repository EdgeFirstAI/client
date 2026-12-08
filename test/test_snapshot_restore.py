#!/usr/bin/env python3
"""
Studio integration tests for ``Client.restore_snapshot``.

1. Restore an MCAP snapshot into a new dataset with AGTG and auto-depth.
2. Restore an MCAP snapshot into an existing dataset with a preferred topic.
3. Restore an MCAP snapshot limited to image topics.
4. Restore an EdgeFirst Dataset snapshot using a custom model.

The module is skipped without ``TEST_SNAPSHOT_RESTORE=1`` or when no Studio
credentials are configured; a failed login is an error. Fixtures are found by name in the "Unit
Testing" project, and a missing project or fixture skips the affected tests.
``TEST_RESTORE_TIMEOUT`` sets the seconds to wait for each restore task.

The preferred topic, the topic filter and the custom model need Studio
server 4.7.2 or later.
"""

import time
import unittest
from os import environ
from types import SimpleNamespace

from edgefirst_client import AnnotationType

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
TERMINAL_STATUSES = (
    "complete",
    "error",
    "failed",
    "cancelled",
    "canceled",
    "terminated",
    "deleted",
)
# File type names the server reports for sample files.
DEPTH_NAMES = {"depth.png"}
SENSOR_NAMES = {
    "lidar.pcd",
    "lidar.depth",
    "lidar.reflect",
    "radar.pcd",
    "radar.png",
    "cube",
}


class TestSnapshotRestore(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        if environ.get("TEST_SNAPSHOT_RESTORE") != "1":
            raise unittest.SkipTest("set TEST_SNAPSHOT_RESTORE=1 to run")
        has_login = environ.get("STUDIO_USERNAME") and environ.get("STUDIO_PASSWORD")
        if not environ.get("STUDIO_TOKEN") and not has_login:
            raise unittest.SkipTest("no Studio credentials configured")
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
        """Create a dataset with an annotation set; return both IDs."""
        dataset_id = self.client.create_dataset(self.project_id, name)
        self.track(dataset_id)
        annotation_set_id = self.client.create_annotation_set(dataset_id, name)
        return dataset_id, annotation_set_id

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
            status = (self.client.task_info(task_id).status or "").lower()
            if status in TERMINAL_STATUSES:
                break
            time.sleep(POLL_INTERVAL)
        self.assertEqual(status, "complete", f"restore task ended {status!r}")

    def restore(self, snapshot_id, **kwargs):
        """Start a restore, track its dataset for cleanup, wait, and return
        the restore result."""
        result = self.client.restore_snapshot(self.project_id, snapshot_id, **kwargs)
        if result.dataset_id is not None:
            self.track(result.dataset_id)
        self.wait_for_task(result.task_id)
        return result

    def contents(self, result):
        """Read the labels of a restored dataset, the annotations of the
        annotation set the restore used, and the sample files."""
        dataset_id = result.dataset_id
        annotated = self.client.samples(
            dataset_id,
            annotation_set_id=result.annotation_set_id,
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
        # An empty type list makes the server return every sensor file.
        # The image is reported as image_url rather than as a file.
        images = self.client.samples(dataset_id, types=[])

        def count_with(wanted):
            return sum(
                1
                for sample in images
                if any(f.file_type in wanted for f in sample.files)
            )

        return SimpleNamespace(
            labels={label.name for label in self.client.labels(dataset_id)},
            box2d_labels=box2d_labels,
            segmentation_labels=segmentation_labels,
            box3d_count=box3d_count,
            image_samples=sum(1 for s in images if s.image_url),
            depth_samples=count_with(DEPTH_NAMES),
            sensor_samples=count_with(SENSOR_NAMES),
            located_samples=sum(
                1 for s in images if s.location is not None or s.pose is not None
            ),
        )

    def test_1_restore_new_dataset_with_agtg_and_depth(self):
        snapshot_id = self.find_snapshot(MCAP_SNAPSHOT_DEFAULT)
        result = self.restore(
            snapshot_id,
            autolabel=["person", "car", "truck"],
            autodepth=True,
            dataset_name="restore-snapshot-test-1",
            dataset_description=(
                "Autolabel with 'person', 'car', and 'truck' classes and autodepth"
            ),
            fps=1,
        )
        dataset_id = result.dataset_id
        self.assertIsNotNone(dataset_id)
        contents = self.contents(result)
        self.assertGreater(
            contents.image_samples,
            0,
            f"dataset {dataset_id} has no samples with an image file",
        )
        for label in ("person", "car", "truck"):
            self.assertIn(
                label,
                contents.labels,
                f"dataset {dataset_id} is missing the autolabel class {label!r}",
            )
        self.assertTrue(
            contents.box2d_labels,
            f"dataset {dataset_id} has no 2D box annotations from autolabel",
        )
        self.assertGreater(
            contents.box3d_count,
            0,
            f"dataset {dataset_id} has no 3D box annotations from autolabel",
        )
        self.assertTrue(
            contents.segmentation_labels,
            f"dataset {dataset_id} has no segmentation masks from autolabel",
        )
        self.assertGreater(
            contents.depth_samples,
            0,
            f"dataset {dataset_id} has no samples with a .depth.png file "
            f"after autodepth ({contents.image_samples} samples have an image)",
        )

    def test_2_restore_existing_dataset_with_preferred_topic(self):
        snapshot_id = self.find_snapshot(MCAP_SNAPSHOT_DEFAULT)
        dataset_id, annotation_set_id = self.create_dataset("restore-snapshot-test-2")
        result = self.restore(
            snapshot_id,
            dataset_id=dataset_id,
            annotation_set_id=annotation_set_id,
            preferred_topic="/lidar/points",
            fps=1,
        )
        self.assertEqual(
            str(result.dataset_id),
            str(dataset_id),
            f"restore wrote to {result.dataset_id} instead of {dataset_id}",
        )
        self.assertEqual(str(result.annotation_set_id), str(annotation_set_id))
        contents = self.contents(result)
        self.assertGreater(
            contents.image_samples,
            0,
            f"dataset {dataset_id} has no samples with an image file",
        )
        self.assertIn(
            "person",
            contents.box2d_labels,
            f"dataset {dataset_id} has no 2D boxes labelled 'person' from the MCAP "
            f"detections; found {sorted(contents.box2d_labels)}",
        )

    def test_3_restore_image_topics_only(self):
        snapshot_id = self.find_snapshot(MCAP_SNAPSHOT_DEFAULT)
        result = self.restore(
            snapshot_id,
            topics=["camera_jpeg", "camera_h264"],
            dataset_name="restore-snapshot-test-3",
            dataset_description="Dataset with only image topics",
            fps=1,
        )
        dataset_id = result.dataset_id
        self.assertIsNotNone(dataset_id)
        contents = self.contents(result)
        self.assertGreater(
            contents.image_samples,
            0,
            f"dataset {dataset_id} has no samples with an image file",
        )
        self.assertEqual(
            contents.sensor_samples,
            0,
            f"dataset {dataset_id} has samples with lidar or radar files despite "
            "topics limiting the restore to image topics",
        )
        self.assertEqual(
            contents.located_samples,
            0,
            f"dataset {dataset_id} has samples with GPS or IMU data despite "
            "topics limiting the restore to image topics",
        )

    def test_4_restore_with_custom_model(self):
        snapshot_id = self.find_snapshot(ZIP_ARROW_SNAPSHOT_DEFAULT)
        session_id, model_artifact = self.find_session_model()
        dataset_id, annotation_set_id = self.create_dataset("restore-snapshot-test-4")
        result = self.restore(
            snapshot_id,
            dataset_id=dataset_id,
            annotation_set_id=annotation_set_id,
            model_session=session_id,
            model_artifact=model_artifact,
        )
        self.assertEqual(
            str(result.dataset_id),
            str(dataset_id),
            f"restore wrote to {result.dataset_id} instead of {dataset_id}",
        )
        self.assertEqual(str(result.annotation_set_id), str(annotation_set_id))
        contents = self.contents(result)
        self.assertGreater(
            contents.image_samples,
            0,
            f"dataset {dataset_id} has no samples with an image file",
        )
        self.assertIn(
            "coffeecup",
            contents.box2d_labels,
            f"dataset {dataset_id} has no 2D boxes labelled 'coffeecup' from the "
            f"custom model; found {sorted(contents.box2d_labels)}",
        )
        self.assertIn(
            "coffeecup",
            contents.segmentation_labels,
            f"dataset {dataset_id} has no masks labelled 'coffeecup' from the "
            f"custom model; found {sorted(contents.segmentation_labels)}",
        )


if __name__ == "__main__":
    unittest.main()
