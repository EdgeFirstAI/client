# Changelog

All notable changes to EdgeFirst Client will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [2.23.0] - 2026-12-07

**Rust API:** this release needs source changes in Rust code that calls `Client::restore_snapshot`, builds a `StartTrainingRequest` or `SchemaField` with a struct literal, or matches exhaustively on `SchemaFieldType`; see Changed. Constrain the dependency to `edgefirst-client = "~2.22"` until those call sites are migrated.

### Changed

- `Client::start_training_session` (Python `Client.start_training_session`, CLI `start-training-session`) submits a Studio-managed launch as an app job, the route the web UI uses, so Studio's cloud runner schedules and runs the session. `trainer_type` names the registered app or its short name. `is_local` (CLI `--local`) selects a user-managed session, which Studio records without scheduling, for callers that run the training loop themselves and report progress and artifacts back.
- A Studio-managed launch submits the same form payload as the web UI, with parameter groups and widget values where the UI puts them and the common ids at the root, and with the app's schema defaults filled in, so a session launched from the client matches one launched in Studio and can be cloned there. `params` takes dotted parameter paths such as `trainer.train.epochs` (CLI `--param trainer.train.epochs=100`); a group name with an object value is still accepted.
- Every Studio-managed launch is validated against the app's schema and against Studio (experiment, dataset, annotation set, groups, tag and weights) before anything is created, and all problems are reported together as `Error::ParameterValidation` (Python `ParameterValidationError`, CLI exit code 2, which a malformed or repeated `--param` also returns). An invalid launch fails before any session or task exists. A `trainer_type` that matches no app or several apps is `Error::InvalidParameters` (Python `ValueError`).
- With no tag given, both launch modes train against the dataset's latest version tag, or its current state when it has none. A user-managed launch (`--local`) no longer reads the legacy tag list and no longer fails on a dataset without tags.
- With `is_local` (CLI `--local`), dotted `params` keys are nested into objects, so `trainer.epochs` is sent as `{"trainer": {"epochs": ...}}`. A key with an empty segment, or one that is also the prefix of another key, is reported as `Error::ParameterValidation`.
- `trainer-schemas` lists the trainer apps from Studio's app list, one per line as `name: title (version)`, and `trainer-schema` prints one line per parameter with its dotted path, type and constraints.
- `StartTrainingRequest` has a new `weights_artifact` field; struct literals must set it.
- `SchemaField` has new public fields `show_on_false` and `extra`, and `SchemaFieldType` has new variants (`Experiment`, `Weights`, `Snapshot`, `Env`, `Selection`, `Artifacts`); struct literals and exhaustive matches must be updated.
- `upload-dataset` warns once for the `truncation`, `occlusion` and `tracking_id` columns (not stored from uploads; returned by `samples.list` on servers that hold them) and separately for `category_frequency` (not stored).
- `Client::restore_snapshot` takes its options as a `&SnapshotRestoreOptions` after the project and snapshot IDs, in place of the `topics`, `autolabel`, `autodepth`, `dataset_name` and `dataset_description` arguments. For example, `client.restore_snapshot(p, s, &topics, &labels, true, Some("Highway"), None)` becomes `client.restore_snapshot(p, s, &SnapshotRestoreOptions::new().with_topics(topics).with_annotations(RestoreAnnotations::Coco(labels)).with_autodepth(true).with_destination(RestoreDestination::NewDataset { name: Some("Highway".into()), description: None }).with_fps(1))`; with no labels, leave the annotations at their default.
- `restore-snapshot`, `Client::restore_snapshot` and Python `Client.restore_snapshot` and `Snapshot.restore` import an MCAP at the FPS recorded in it unless an FPS is given, no longer at 1 FPS. Pass `--fps 1`, `.with_fps(1)` or `fps=1` for 1 FPS. Studio servers before 4.7.2 import at 1 FPS when no FPS is given.
- Python `Client.restore_snapshot` and `Snapshot.restore` keep their positional arguments, with `topics`, `autolabel` and `autodepth` now optional, and take every new option as a keyword-only argument. A malformed ID or an invalid combination of options raises `ValueError` before any request.
- `restore-snapshot --topics`, `SnapshotRestoreOptions::topics` and Python `topics` take topic kinds (`camera_jpeg`, `camera_h264`, `radar_pcd`, `radar_cube`, `lidar_pcd`, `lidar_depth_map`, `lidar_reflect_map`, `pose`, `location`). An MCAP topic path or an empty entry is rejected before any request, as are an empty COCO label and an empty model artifact. An empty preferred topic, dataset name or dataset description is the same as not giving one.
- CLI errors are printed to stderr as `error: <message>` with exit status 1, instead of Rust debug output. A launch that fails validation prints one line per problem and exits with status 2, and a command that has already printed its failure, such as a failed `--monitor`, exits with status 1 without the extra line.

### Added

- `Client::apps` and `Client::app` (Python `Client.apps` and `Client.app`, CLI `trainer-schemas`) list and look up the apps registered in Studio by name or short name, and `AppSchema::parameters` (CLI `trainer-schema [--json]`) lists an app's parameters as dotted paths with their types, defaults and constraints.
- `Client::preview_training_session` (Python `Client.preview_training_session`, CLI `start-training-session --dry-run`) runs the checks of a launch and returns the request that would be submitted, with the dataset tag used and any warnings, without creating anything.
- `StartTrainingRequest::weights_artifact` (Python `weights_artifact`, CLI `--weights-artifact`) selects the artifact of `weights_session` to start from.
- `training-session --monitor` follows a running session's progress with a progress bar until it finishes, exiting non-zero if it fails. This is the same display `start-training-session --monitor` shows, so a detached launch can be attached to later.
- `training-session` reports the status of the session's task and the progress, status and latest message of each of its stages.
- `Annotation::tracking_id` and `Annotation::set_tracking_id` (Python `Annotation.tracking_id`) carry a track identifier, read from and sent as a top-level `tracking_id` key on each annotation. It is independent of `object_id`, which is unchanged. An empty, absent or non-string `tracking_id` reads as `None`, and `set_tracking_id` stores an empty string as `None`.
- Optional `tracking_id` dataset column (`String`). `samples_dataframe` (Python `Client.samples_dataframe`) writes it when at least one annotation has a tracking id, and `upload-dataset` reads it when present. `visdrone-to-arrow` still writes VID target ids to `object_id` only.
- `restore-snapshot --dataset-id` and `--annotation-set-id` import into an existing dataset and one of its annotation sets, `--preferred-topic` sets the MCAP topic that drives the output, `--fps` sets the import FPS, and `--model-session` with `--model-artifact` auto-annotates the import with a training session's ONNX artifact. `restore-snapshot` prints the annotation set it imports into. Rust: `SnapshotRestoreOptions`, `RestoreDestination` and `RestoreAnnotations`. Python `Client.restore_snapshot` and `Snapshot.restore` take the same options as the keyword-only arguments `dataset_id`, `annotation_set_id`, `preferred_topic`, `fps`, `model_session` and `model_artifact`. The topic kinds, the preferred topic and the model options need Studio server 4.7.2 or later.
- `TaskInfo::message` and `TaskInfo::error_messages` (Python `TaskInfo.message` and `TaskInfo.error_messages`) return the task's own message and error list.

### Deprecated

- `Client::trainer_schemas` and `Client::trainer_schema` (Python `Client.trainer_schemas` and `Client.trainer_schema`) read a list Studio no longer maintains. Use `Client::apps` and `Client::app`. The Python methods emit a `DeprecationWarning`.

### Fixed

- `is_kubernetes` (CLI `--kubernetes`) is refused with an error naming it, rather than silently creating a user-managed session that never runs. No Studio server schedules a training session onto a Kubernetes runner.
- `--monitor` follows a task until the task itself finishes, not its first finished stage. A task counts as finished once it carries an end date later than its creation date, or reports a failed, error or cancelled status.
- Listing samples no longer fails when an annotation's `attributes` has an unexpected shape. An `attributes` value that is not an object is read as absent, a `truncation` or `occlusion` value that is not an integer from 0 to 255 (such as KITTI DontCare `-1`, a float, a string, a nested value or a value above 255) is read as `None` for that key, and other keys are ignored. A `tracking_id` that is not a string reads as `None`. Nested values are read at any depth. A scalar number outside the `f64` range fails the parse where it is the `attributes` value or the value of `truncation`, `occlusion` or `tracking_id`; numbers nested in arrays or objects, and values of other keys, are ignored.
- A sample whose annotations fail to parse reports the annotation's own error instead of `data did not match any variant of untagged enum AnnotationsFormat`.
- Downloading samples no longer fails with `data did not match any variant of untagged enum AnnotationsFormat` when a 3D box has a `null` extent. `Box3d` reads a null extent as 0.0.
- `task <id>` and `task <id> --monitor` print the task's own message and error list, so a failed import shows its reason. For a failed task, `--monitor` prints them to stderr.
- The CLI exits quietly when its output pipe closes, for example when piped into `head`.
- A `--trace-file` trace is complete when `--monitor` reports a failed task or a login fails.

### Security

- serde_json 1.0.157 fixes [RUSTSEC-2026-0649](https://rustsec.org/advisories/RUSTSEC-2026-0649) and [RUSTSEC-2026-0650](https://rustsec.org/advisories/RUSTSEC-2026-0650).

## [2.22.0] - 2026-11-30

### Added

- Optional `timestamp` dataset column: the capture time as a `Datetime` with nanosecond resolution in UTC (Arrow `Timestamp(Nanosecond, "UTC")`). `samples_dataframe` (Python `Client.samples_dataframe`) writes it from each sample's `date`, and `upload-dataset` sends it as the sample's date, so Studio shows the capture time instead of the upload time. `upload-dataset` also reads a `timestamp` column in microseconds or milliseconds, in any time zone, without a time zone (as UTC), or as `Int64` nanoseconds since the Unix epoch.

### Fixed

- A sample uploaded with `Client::populate_samples` (Python `Client.populate_samples`) stores its radar and LiDAR point clouds and its radar cube where the server's read paths find them. Studio names a sensor differently when it is written than when it is read: an upload is stored under `pcd`, `lidar` and `radar`, while `samples.list`, `download-dataset` and `download-annotations` select it with `radar.pcd`, `lidar.pcd` and `radar.png`. The client sent the read names as upload keys, so the files were stored under names no read path matched and the samples came back with the image alone. `FileType::upload_name` gives the name an upload uses, while `FileType`'s `Display` keeps the read name, which is also what `--types` accepts. A `SampleFile` built with a type string is translated on upload, so Python code that passed the short names its documentation gives, such as `"lidar"`, was already correct and is unchanged. GPS, IMU, depth and reflectance uploads are unaffected, and a custom sensor type is still stored verbatim. Point clouds already uploaded under the wrong name are not moved by this release.
- A 3D box uploaded with `Client::populate_samples` (Python `Client.populate_samples`) is readable afterwards. Studio stores an extent as `dx`, `dy`, `dz` and recognises a stored box3d by those names, while `samples.list` returns the same values named `w`, `h`, `l` and `samples.populate2` documents the upload in the same `w`, `h`, `l` spelling. A box uploaded in the documented spelling was stored verbatim, failed the server's check for a 3D box, and was then absent from `samples.list`, `download-dataset` and `download-annotations` even though the upload reported success. `Box3d` is now written in the stored spelling and read from either, so an upload survives the round trip and a reply is understood whichever spelling it uses. The Rust and Python APIs, the accessors and the Arrow column layout are unchanged; only the JSON field names on the wire differ. 3D boxes already uploaded in the documented spelling are not rewritten by this release.
- Annotation confidence scores survive a Studio download and upload, so inference results keep their confidences instead of arriving as nulls. Studio keeps one score per annotation: `samples.list` returns it inside each geometry object it sends, and `samples.populate2` reads it from the annotation level. The client read neither and wrote neither, so `Annotation::box2d_score`, `box3d_score` and `polygon_score` (Python `Annotation.box2d_score`, `box3d_score`, `polygon_score`) were always `None` for a downloaded annotation, the matching Arrow columns were always null, and a score set before an upload was dropped. A score is now read from the geometry object that carries it or from the annotation level, applied to each geometry present, and written where the server reads it. An annotation whose geometry carries no score still reports `None`, and a mask sent as a bare ring array keeps parsing. An annotation carrying scores on several geometries uploads the first of mask, polygon, box3d, box2d, the order `arrow-to-coco` uses for its single score. A score of exactly zero is still not returned by a download, because the server omits the key when the stored confidence is zero. Converting a raster mask to a polygon before upload moves the mask's score to the polygon, and a mask dropped because Studio cannot store it takes its score with it, so a surviving box uploads its own confidence.
- `upload-dataset` no longer warns that Studio does not store the `box2d_score`, `box3d_score`, `polygon_score` and `mask_score` columns. It warns instead when an annotation it uploads holds different scores on more than one geometry, naming how many annotations are affected and counting only those left after flagged annotations and label maps are dropped and masks are converted to polygons, since Studio stores one score per annotation and keeps the first in the order mask, polygon, box3d, box2d.

## [2.21.1] - 2026-11-24

### Fixed

- `Client::with_server` (Python `Client.with_server`) no longer deletes the token held in token storage. Pointing a client at the server it already uses keeps its token, so `Client().with_server("test")` with a stored `test` token stays logged in. Pointing it at a different server gives a client without a token, and the stored token stays until the next login, `with_token` or `logout`. Code that relied on `with_server` to remove a stored token should call `logout` instead. Full URLs that differ only in letter case, an explicit default port or a trailing slash count as the same server, and `http://` and `https://` are recognised in any letter case.
- `Client::with_storage` (Python `Client.with_storage`) points the client at the server of the token it loads from the storage, as `Client::new` and `with_token` already do.
- A token issued for the production server now gives the client the URL `https://edgefirst.studio`, the same URL as `with_server("saas")` and the default client, in place of `https://saas.edgefirst.studio`.

## [2.21.0] - 2026-11-24

All six group commands (`groups`, `create-groups`, `rename-group`, `delete-group`, `split-groups`, `set-group`) and their client methods need Studio server v4.6.17 or later. Against an older server the summary, split and set-group calls fail with an RPC error stating that the method is not supported and the server needs updating; create, rename and delete fail with server errors, and delete removes the group before reporting that the server cannot return the ungrouped count.

### Added

- `Client::group_summary` (Python `Client.group_summary`, CLI `groups`) returns the total and ungrouped image counts of a dataset, the ID and image and sequence counts of each group, and the number of sequences whose images are spread over more than one group.
- `Client::create_groups`, `Client::rename_group` and `Client::delete_group` (Python `Client.create_groups`, `Client.rename_group`, `Client.delete_group`, CLI `create-groups`, `rename-group`, `delete-group`) manage the groups of a dataset. Creating an existing group returns it unchanged, and deleting a group reports how many images became ungrouped.
- `Client::split_groups` (Python `Client.split_groups`, CLI `split-groups`) randomly splits a dataset's samples into groups by percentage, for example `train=70 val=20 test=10`. The scope is the ungrouped samples by default, the samples of named groups with `--from` (Python `scope="groups"`), or every sample with `--all`. A seed makes the split reproducible and is reported in the result, `--dry-run` previews the result without changing anything, and `--tag` creates a version tag after a successful split. Random splits keep each sequence in one group by default; individual samples can still be moved to any group.
- `Client::set_samples_group` (Python `Client.set_samples_group`, CLI `set-group`) assigns individual samples or whole sequences to a group, or removes them from their group. Selections larger than 100,000 ids are sent in several requests.
- `upload-dataset --group NAME[=PERCENT]` (repeatable) with `--seed` assigns each uploaded sample to a group at random by percentage, keeping each sequence in one group, in place of the Arrow `group` column. A name without a percentage takes every sample, as in `--group train`, and `split-groups --group` accepts the same form. When the upload has too few sequences to give every group samples, sequences are split across groups with a warning naming them. A file's `group` column is ignored with a warning when `--group` is given and used as before otherwise. Samples already in the dataset are not changed; frames added to a sequence the dataset already has are assigned on their own, with a warning naming those sequences.
- New Rust types `GroupSummary`, `GroupCount`, `SplitTarget`, `SplitScope`, `SplitReport`, `SplitGroupResult` and `SampleSelection`, and the constant `SET_GROUP_MAX_IDS` (all but `SplitTarget` are `#[non_exhaustive]`), with the matching Python classes `GroupSummary`, `GroupCount`, `SplitReport` and `SplitGroupResult`.

### Security

- Dependencies are updated, including zstd 0.13.6 and zstd-safe 7.4.2 (RUSTSEC-2026-0391, RUSTSEC-2026-0398, RUSTSEC-2026-0403, and the zstd-safe soundness advisories RUSTSEC-2026-0395 to RUSTSEC-2026-0406), url 2.5.9 (RUSTSEC-2026-0592) and rustix 1.1.6 (RUSTSEC-2026-0486).

## [2.20.0] - 2026-10-27

### Added

- `sequence_uuid(dataset_id, sequence_name)` (Rust `edgefirst_client::sequence_uuid`, Python `edgefirst_client.sequence_uuid`) returns the sequence UUID derived from a dataset and a sequence name, the one `upload-dataset` and `populate_samples` give a sequence the dataset does not have yet.
- `Client::assign_sequence_uuids(dataset_id, samples)` (Python `Client.assign_sequence_uuids`, which updates the samples in place) gives each sample the `sequence_uuid` of its sequence in the dataset, as `populate_samples` does before uploading, so the UUIDs are known in advance.

### Fixed

- `populate_samples` (Rust `Client::populate_samples`, Python `Client.populate_samples`) stores each image under the sample's `image_name` (Python `Sample.set_image_name`) instead of ignoring it and using the attached file's name. A name without an extension takes the file's extension, so COCO import is unchanged. A name with a different extension or a path separator is not used: the image keeps its file name and a warning is logged.
- `populate_samples` fails with an error naming the clashing images when two samples in one call would be stored under the same name in the same sequence. Studio used to keep the first and skip the others without reporting it. A sample with two files of the same name is rejected too.
- `populate_samples` and `upload-dataset` give each sample the `sequence_uuid` of its sequence in the target dataset: the dataset's sequence of that `sequence_name` if it has one, otherwise the UUID derived from the dataset and the name that `upload-dataset` already used. Studio used to ignore a `sequence_name` without a UUID and store the sample in the dataset's root folder, outside any sequence. Within a dataset the sequence name identifies the sequence, so samples from a different recording that share a sequence name with the dataset, as when merging datasets, join that sequence; rename such sequences to keep them apart.
- `populate_samples` no longer sends a `sequence_uuid` that is not a sequence of the target dataset, such as one on samples copied from another dataset. Studio looks sequence UUIDs up across all datasets, so these samples joined the other dataset's sequence instead of one of their own. The sample gets its sequence in the target dataset and a warning names the replaced UUIDs; a sample without a `sequence_name` is rejected.
- `populate_samples` logs a warning naming the samples Studio skipped because an image with the same name is already in the dataset. They used to be dropped without notice.
- COCO import to Studio sets each sample's `image_name` to the image's full file name rather than its stem, so the image keeps its name when one file name is another's stem (`foo.jpg` and `foo.jpg.jpg`).

## [2.19.0] - 2026-10-23

### Added

- `Client::recycle_bin` and `Client::purge_recycle_bin` (Python `Client.recycle_bin` / `Client.purge_recycle_bin`, CLI `recycle-bin` / `purge-recycle-bin`) list the recycle bin and permanently purge items from it. Deleted items count against the organization's quota until purged. Items are identified by `RecycleBinItemID`, which parses and displays as the prefixed ID (`ds-1a`, `p-2`, …) and converts from each ID type.

### Changed

- Python package now accepts polars 2.x (`polars>=1.35,<3`).
- `download-dataset` (Rust `download_dataset`, Python `download_dataset` and `Dataset.download`) names every sequence frame `{sequence_name}_{frame}.{ext}`, in both the nested and the `--flatten` layout, using the sample's frame number. Frames stored under generic names such as `frame_000008.jpg` used to keep that name inside their sequence folder, and were written as `{sequence_name}_{frame}_{original_name}` when flattened; a frame stored as `{sequence_name}_{frame}` is still written unchanged. The nested and flattened downloads of a dataset now hold the same file names, and tools that match files to annotations by name, such as the EdgeFirst Profiler, can match every frame.
- Studio integration tests purge the datasets, training sessions and validation sessions they delete, so test runs no longer fill the test organization's recycle bin and quota.

### Fixed

- `download-dataset` fails with an error naming the file when two samples have the same file name once flattened, instead of keeping only the last one written. This applies with and without `--flatten`, so a nested download is rejected exactly when flattening it would overwrite a file.
- `upload-dataset` with an annotations file finds sequence frames whose file names zero-pad the frame number, such as `deer_042.camera.jpeg` for frame 42. They used to be reported as missing images. A file whose name matches exactly is still preferred.

## [2.18.0] - 2026-10-22

### Added

- `coco-to-arrow --rle-to-polygon` (Rust `CocoToArrowOptions::rle_to_polygon`, Python `coco_to_arrow(rle_to_polygon=True)`) traces COCO RLE segmentation to polygon contours instead of storing it as 1-bit masks. Storing masks remains the default; tracing is lossy.
- `masks_to_polygons` (Rust) converts labelled 1-bit instance masks, including offset tiles, to polygons and reports how many masks were converted or skipped.
- Example `10_coco_stuff_conversion.py` converts COCO-Stuff semantic segmentation annotations to an offline EdgeFirst dataset.
- `ade20k-to-arrow` converts ADE20K (ADEChallengeData2016) to an offline EdgeFirst dataset of semantic label maps: one row per image whose `mask` is the annotation PNG, unchanged, with groups `train` and `val`. Python: `edgefirst_client.ade20k_to_arrow`; Rust: `edgefirst_client::ade20k`. Example `11_ade20k_conversion.py`.
- Semantic label maps are specified as a clarification of the 2026.10 dataset format: a row with only a class-index `mask` covering the whole image is a label map, the new `ignore_index` file metadata names the `labels` position whose pixels are don't-care, and `mask_interpretation = "class_index"` marks class-index masks. `schema_version` is unchanged.
- Typed, validated dataset metadata: Rust `format::DatasetMetadata` and `format::MaskInterpretation`, Python `read_dataset_metadata()` returning a `DatasetMetadata`. They parse `labels`, `ignore_index`, `mask_interpretation` and `category_metadata`, and reject `labels` that is not a JSON array of strings, an `ignore_index` outside `labels`, an unknown `mask_interpretation`, `class_index` without `labels`, and `category_metadata` that is not a JSON object. Other keys are kept unchanged.
- `validate-snapshot` reports invalid file metadata and, in `class_index` files, every semantic label map that is not an 8- or 16-bit grayscale PNG without `oFFs`, or has a pixel value outside `labels`. Both are critical errors.
- `MaskData::has_offs_chunk` reports an `oFFs` chunk in any unit.
- The dataset format specification states that `ignore_index` is always a single `labels` position: converters for sources with several ignored values, such as Cityscapes, remap them all onto one position.

### Changed

- `arrow-to-coco` follows the file's `mask_interpretation`: `class_index` masks are never binarized, so semantic label maps are skipped with one warning giving the count; `logits` masks are skipped; `confidence` and `sigmoid` masks are thresholded at half range with one warning instead of one log line per row. Invalid file metadata fails the conversion.
- `upload-dataset` reads the file metadata before creating anything in Studio and fails on invalid metadata. For `class_index` files it reports the semantic label maps it does not upload in a warning of their own.
- `upload-dataset` and `Client::populate_samples` convert labelled 1-bit instance masks to polygons before upload, with one warning per upload, because EdgeFirst Studio stores segmentation only as polygons. Previously raster masks were dropped from the upload without a warning. Unlabelled masks (semantic class-index maps) and masks of other bit depths are not uploaded and are counted in a second warning; an annotation whose mask is not uploaded is dropped unless it has a box. An offset mask tile on a sample without an image size takes the size from the sample's image file. `upload-dataset` now reads the `mask` column of Arrow and Parquet files, which it previously ignored.

### Fixed

- Compressed COCO RLE (string `counts`) was decoded with the wrong delta scheme, so nearly every compressed mask failed its pixel-count check and was dropped: 32,798 of the 32,801 COCO-Stuff val2017 annotations were written by `coco-to-arrow` without a mask, were imported by `import-coco` without a polygon, and counted as zero area in `verify-coco`. Decoding now matches pycocotools; re-convert affected files. List-form RLE, which COCO instance crowd annotations use, was not affected.
- A Python progress callback that raised an exception crashed the call with a Rust panic. The callback's exception is now raised from the call once the operation finishes, and whether a callback takes `(current, total, status)` or `(current, total)` is read from its signature instead of retrying a failed call with two arguments.
- `format::read_dataset_metadata` and `read_dataset_dataframe` returned empty metadata for an Arrow IPC file whose metadata could not be read; they now return an error naming the file.
- Malformed compressed RLE strings with characters outside `0`–`o` or with an unterminated value now return an error instead of being decoded incorrectly or panicking.

## [2.17.0] - 2026-10-10

### Added

- Instance segmentation masks can be stored as a tile covering only the object, positioned on the image by a standard PNG `oFFs` offset, instead of a full-image mask. This is a clarification of the 2026.10 dataset format: `schema_version` and the schema are unchanged, and existing files read exactly as before. The Rust and Python APIs can read a mask's offset and the Rust API can write offset masks. See "Instance mask tiles" in the EdgeFirst Dataset Format specification.

### Changed

- `arrow-to-coco` places offset mask tiles at their position on the image, producing image-sized COCO RLE identical to that of the equivalent full-image mask.
- `arrow-to-coco` skips, with a warning, mask tiles it cannot place (2-bit and 4-bit PNGs) and tiles whose canvas would exceed 100 megapixels.
- Updated Rust dependencies to their latest releases, including zip 9 and compatible updates across the lockfile, and refreshed the hash-locked Python test and build requirements (maturin 1.15, Polars 1.44, ruff 0.14.14).

## [2.16.1] - 2026-10-05

### Changed

- Updated Rust workspace dependencies to their latest releases: Polars 0.55, PyO3 0.29, pyo3-polars 0.28, base64 0.23, imagesize 0.15, infer 0.22, itertools 0.15, and compatible updates across the lockfile. Rust users of the `polars` feature must build against Polars 0.55, since `DataFrame` and `PolarsError` appear in the public API.
- Building from source now requires Rust 1.95 or later, the minimum for `sysinfo` 0.39 that Polars 0.55 depends on. CI and release builds use Rust 1.95.

### Security

- PyO3 0.29 fixes [RUSTSEC-2026-0176](https://rustsec.org/advisories/RUSTSEC-2026-0176) and [RUSTSEC-2026-0177](https://rustsec.org/advisories/RUSTSEC-2026-0177); their ignores are removed from `.cargo/audit.toml`.

## [2.16.0] - 2026-10-01

### Added

- `ValidationSession::set_platform` (Python `ValidationSession.set_platform`) records the platform a validation ran on, from an EdgeFirst Profiler `platform.yaml` document given as a JSON object or as JSON or YAML text.

## [2.15.0] - 2026-09-24

### Added

- `visdrone-to-arrow` converts extracted VisDrone2019-DET and VisDrone2019-VID splits into one offline EdgeFirst dataset (Arrow or Parquet, with `--images` staging). Multiple split directories merge into one file with a `group` column (`train`, `val`, `test-dev`, …); DET and VID splits can be combined into a mixed dataset (flat images plus sequence subfolders). VisDrone categories 1–10 get `label_index = category - 1`; categories 0 (`ignored regions`) and 11 (`others`) are dropped by default, so the ten classes are indexed 0–9 (pedestrian = 0), matching the Ultralytics VisDrone mapping; the redundant `score` flag is not stored. VID sequences become `name`/`frame` rows with `object_id = <seq>/<target_id>`, which survives `upload-dataset` as Studio's `object_reference`. Python: `edgefirst_client.visdrone_to_arrow`.
- New optional annotation columns `truncation` and `occlusion` (stored as `UInt32` in Polars), serialized as a nested `attributes` object in JSON. Studio does not persist them yet; `upload-dataset` warns which optional columns are not stored.
- `ignore` and `exclude` annotation columns and `Annotation.ignore`/`exclude` accessors (Rust and Python). `ignore` marks a don't-care region; `exclude` marks an object outside the class set. Label and label index are optional on flagged rows.
- `visdrone-to-arrow --keep-ignored` (Python `keep_ignored=True`) keeps VisDrone ignored regions and others as unlabelled rows flagged `ignore` and `exclude`.
- `Annotation::is_flagged` (Rust and Python), `drop_flagged_annotations` and `visdrone::CLASS_CATEGORIES` (the ten VisDrone classes in `label_index` order). Python `Annotation.ignore` and `Annotation.exclude` are also writable properties.
- `format::flag_column` and `format::ignore_flags` read the `ignore`/`exclude` flag columns from a DataFrame, falling back to the deprecated `iscrowd` column for `ignore`.

### Changed

- The EdgeFirst Dataset Format specification 2026.10 is now released (no longer draft). `migrate` upgrades 2026.04 files by adding `ignore` from `iscrowd`.
- Uploads (`upload-dataset`, `populate_samples`, `import-coco` and `import-coco --update`) skip annotations flagged `ignore` or `exclude`, including COCO crowd annotations, since Studio does not store these flags yet. One warning per upload or import gives the number skipped, and `import-coco --verify` leaves crowd annotations, and categories used only by them, out of the comparison. `collect_labels_from_samples` skips flagged annotations.
- `arrow-to-coco` writes `iscrowd` from `ignore` and skips unlabelled `ignore` rows and `exclude` rows, which have no COCO equivalent.
- `samples_dataframe` and `download-annotations` write the `pose` column as `[roll, pitch, yaw]` in signed degrees (ROS REP-103), as Dataset Format 2026.10 defines, and `upload-dataset` reads it in that order. Client 2.14 and earlier wrote `[yaw, pitch, roll]`; swap `pose[0]` and `pose[2]` in those files before uploading them.

### Deprecated

- The `iscrowd` column and `Annotation.iscrowd`/`set_iscrowd` (Rust and Python), replaced by `ignore`. The client still reads `iscrowd` and writes it as a mirror of `ignore`; support will be removed in a future release.

### Fixed

- `import-coco --update` sends the COCO annotation score only when the source has one instead of a fixed 1.0; `ServerAnnotation.score` is now optional.
- `download-annotations` and `samples_dataframe` now read Studio's empty `object_reference` as null instead of an empty `object_id` string.
- `validate-snapshot` now resolves sequence frames named `{name}_{frame}` as the format specification documents, falling back to the older zero-padded `{name}_{frame:03}` form. Frames below 100 in unpadded layouts were previously reported missing.
- `upload-dataset` now carries `category_frequency`, `truncation`, `occlusion`, and the per-geometry score columns from Arrow into the upload payload.
- DATASET_FORMAT.md documents the GPS JSON fields as `lat`/`lon`, matching what the client sends, instead of `latitude`/`longitude`.

### Security

- Upgraded `rustls` from 0.23.41 to 0.23.45 (with `rustls-webpki` 0.103.15 and `aws-lc-rs` 1.18.1) to address [RUSTSEC-2026-0285](https://rustsec.org/advisories/RUSTSEC-2026-0285), where TLS 1.3 handshake messages were accepted across encryption level boundaries.

## [2.14.0] - 2026-09-03

### Added

- Converting a COCO dataset for offline use is now one command: `coco-to-arrow`
  can stage the referenced images alongside the annotations (`--images`, with
  `--link` to symlink instead of copy), producing a dataset ready for offline
  validation. Passing a standard extracted COCO directory combines its
  `instances_train*` and `instances_val*` annotations into one output while
  preserving the inferred `train`/`val` groups, including unannotated images.
- Datasets can now also be written and read as Parquet (`.parquet`) in
  addition to Arrow, and `validate-snapshot` accepts either format.

### Fixed

- `validate-snapshot` now resolves valid symlinked image containers created by
  `coco-to-arrow --link`, and `arrow-to-coco --pretty` now actually writes
  indented JSON.
- Updated `h2` to 0.4.16 to address RUSTSEC-2026-0258.
- `samples()` now keeps GPS/IMU location metadata when the caller (including
  the Python default `types=[FileType.Image]`) supplies a file-type filter.
  Studio treats `types` as a replacement sensor list, and `"image"` is not a
  sensor type, so location set via `populate_samples()` never came back.
- `populate_samples` now pre-creates labels with requested `label_index`
  before `samples.populate2`, matching `upload-dataset`. Studio's populate
  path auto-assigns index 0 for a new name and ignores the annotation's
  `label_index`, so sparse indices (e.g. 4242) never survived a round-trip.

## [2.13.2] - 2026-08-24

### Fixed

- `create_snapshot_from_dataset` no longer misreports success when the
  server creates the snapshot asynchronously via a batch job instead of
  during the call. Such servers answer with snapshot id 0 and no task id,
  which the client previously returned as-is; every later call against
  that id then failed with an unrelated "Can not find snapshot" error,
  several steps removed from the real cause. The client now fails the call
  immediately with a new `Error::UnexpectedResponse` naming the batch job
  that was started (from `cloud_instance_id`, when the server supplies it),
  instead of pretending the snapshot exists.

### Known Issues

- `create_snapshot_from_dataset` cannot complete at all against Studio
  servers running the async batch-job flow (dve-database 88783443 and
  later, 2026-08-17+): those servers give no reliable way to obtain the
  created snapshot's id, only an opaque `cloud_instance_id` batch-job
  handle with no client-facing way to resolve it to a snapshot. This is a
  server-side API contract defect, not something this client can work
  around; tracked as [DE-2911](https://au-zone.atlassian.net/browse/DE-2911).

## [2.13.1] - 2026-08-19

### Fixed

- `download_dataset` now ensures every written image filename carries the
  actual detected extension (`infer::get`), instead of writing `image_name`
  verbatim. Some capture pipelines store `image_name` as a bare device-id
  and timestamp with no extension at all; a file written without one is
  invisible to any extension-based discovery downstream (confirmed against
  a real dataset: 1,262 of 5,823 `val` samples and 5,384 of 23,236 `train`
  samples matched this pattern), with no error or warning anywhere in the
  chain to indicate images were silently being skipped. A name that already
  carries the detected extension -- including the common `jpg`/`jpeg` and
  `tif`/`tiff` alternate spellings -- is left unchanged rather than growing
  a redundant second extension.
- `Sample::download` now returns a new `Error::MissingResource` instead of
  silently `Ok(None)` when the server's sample record has a registered
  `image_name` (an `image_files` row genuinely exists) but no fetchable
  `image_url` for it (missing, empty, or malformed) -- a presign failure or
  corrupted reference, not an absent optional file. A sample with no
  `image_name` at all (e.g. a lidar-only or radar-only capture in a
  multi-modal dataset) is unaffected and still resolves to `Ok(None)`, same
  as every other file type's legitimate "sample doesn't have this optional
  type" case. Previously, `download_dataset` reported overall success while
  quietly writing fewer image files to disk than the dataset's genuinely
  image-bearing samples warranted, leaving callers no way to detect the
  shortfall except by re-counting files on disk after the fact.
- `import-coco` now creates Studio labels with source-faithful COCO `category_id`
  indices via `add_labels_with_indices`, instead of name-only `add_label` which
  let the server assign sequential 0..N indices and broke COCO round-trips
- `export-coco` / verify paths prefer each annotation's Studio `label_index`
  when emitting COCO `category_id`, so sparse IDs (e.g. toothbrush=90) survive
  Studio export

### Changed

- `NewLabelObject` may optionally include `index` on the `label.add2` wire
  payload so servers that honor create-time indices can pin them in one
  round-trip; the two-pass `label.update` path remains for older servers

## [2.13.0] - 2026-08-08

### Changed

- **Breaking:** `Organization::credits()` returns `f64` instead of `i64`
  (`Organization.credits` in Python is now a float). The server declares
  `latest_credit` as Go `float64`; deserializing it into `i64` meant an
  organization holding a fractional credit failed `org.get` outright rather than
  degrading. Go emits whole floats without a decimal point, so integral values
  always round-tripped and hid it. CLI output is unchanged for whole numbers.
- **Breaking:** JSON-RPC error codes are now mapped to typed errors for every
  method. `map_rpc_error` was invoked per call site and only `job.run`,
  `job.stop` and `job.list` opted in, so the other eighty-two methods returned a
  bare `RpcError` — a 401 from `auth.verify_token` among them, which is the
  first call every credentialled entry point makes. The mapping now happens in
  `process_rpc_response`, through which every JSON-RPC response passes, and the
  HTTP-status paths in `rpc_download` and `post_multipart` use it too so an HTTP
  403 and a JSON-RPC 403 reach callers as the same variant.

  Callers matching `Error::RpcError(401 | 403, _)` must now match
  `Error::PermissionDenied(method)`, and `RpcError(413, _)` must now match
  `Error::PayloadTooLarge { .. }`. Other codes are unaffected. `job.stop` keeps
  a local mapping because turning code 101 into `TaskNotFound` needs a task id
  that `rpc` does not have.

### Added

- Python bindings and `.pyi` stubs for sample GPS/IMU metadata via new `GpsData` and `ImuData` types
- Python `Sample.set_location()` / `Sample.location` for GPS coordinates and `Sample.set_pose()` / `Sample.pose` for IMU orientation when using `populate_samples()`
- Python `Annotation.set_label_index()` setter for source-faithful label indices during sample population
- Python integration test coverage for `populate_samples()` round-trip of `Sample.location`, `Sample.pose`, and `Annotation.label_index`
- Credential-free Python unit tests for `GpsData`/`ImuData` validation and in-memory Sample/Annotation setters (`test_sample_metadata.py`)
- Wiremock coverage for `samples.list` GPS/IMU sensor parsing and `samples.populate2` sensors-object upload shape, cross-checked against `dve-database` handlers
- Tests: wiremock coverage for the core read surface — `org.get`,
  `project.list`, `project.get`, `dataset.list`, `dataset.get` and
  `auth.verify_token`. These are among the most-called methods in the client and
  were previously exercised only by the nightly Studio suite. Response shapes
  were taken from the Go handlers in `dve-database` rather than from this
  crate's own structs, so the tests check the client against the server's
  contract instead of restating its assumptions.
- CI: `.github/scripts/rpc-mock-coverage.sh` fails the `lint` job when a client
  RPC call appears with no wiremock test. It is a ratchet against
  `.github/rpc-mock-baseline.txt` rather than a coverage threshold: the 50
  methods already unmocked are tolerated, new ones are not. Run with
  `--dve-database <path>` for a cross-review against the server's registered
  endpoints, which also reports client calls the server no longer registers.
  Currently 35 of 85 client RPC methods are mocked.

- `BackgroundTaskID`, the `bt-` rendering of a background task id that Studio
  apps receive in their environment and that Studio uses in log URLs and
  cloud-batch job names (DE-2876). It is the same identity as `TaskID` under a
  different prefix, and converts losslessly in both directions — `to_task_id()`
  from Python, `From` impls in Rust. Apps previously decoded this by hand with
  `int(task_id[3:], 16)`, reimplementing a format the client should own and
  skipping the prefix validation the client applies; `modelpack` and
  `tflite-converter` can now drop their local decoders. Exported from the
  Python bindings and covered by a test asserting the client agrees with the
  hand-rolled decode it replaces, so migrating cannot silently change which
  task an app addresses.
- `TaskID` documents its relationship to `BackgroundTaskID`, and its doctest
  demonstrates the conversion rather than only describing it.

### Security

- Authentication tokens are no longer written to logs. Trace-level logging
  emitted every JSON-RPC response body verbatim, and the `auth.login` and
  `auth.refresh` responses carry a bearer token valid for days. Request params
  were already redacted, so the password was protected while the token it
  returned was not. Anyone running with `RUST_LOG=edgefirst_client=trace` — the
  nightly CI workflow among them, which uploads its logs as build artifacts
  retained for 30 days — was recording live credentials.

  Redaction is now by field name rather than by calling method, applied to
  responses, requests, invalid-body error logs, and Perfetto trace spans, so an
  endpoint that starts returning a token is covered without anyone noticing it
  first. Bodies that fail to parse are still logged in full unless they mention
  a sensitive field, in which case they are withheld: a lost debugging aid is
  recoverable, a leaked token is not. Only the credential is removed — the rest
  of the response stays readable.

  **If you have run this client with trace logging enabled, treat any tokens in
  those logs as compromised and rotate the affected credentials.**

### Removed

- **UniFFI, Swift, and Kotlin mobile bindings.** The EdgeFirst Studio API for
  iOS and Android is now provided by the complete
  [EdgeFirst Mobile SDK](https://github.com/EdgeFirstAI/mobile-sdk), which
  packages this client alongside the rest of the EdgeFirst on-device libraries.
  Removed the `edgefirst-client-ffi` and `uniffi-bindgen` crates, the generated
  Swift bindings and their test suite, `Package.swift`, and the `ANDROID.md` /
  `APPLE.md` integration guides. Both removed crates were `publish = false`, so
  no crates.io consumer is affected; the `edgefirst-client` and `edgefirst-cli`
  crates and the `edgefirst-client` Python package are unchanged. Releases no
  longer carry the `edgefirst-client-android-*.zip`,
  `edgefirst-client-swift-*.zip`, or `EdgeFirstClient-*.xcframework.zip` assets.
- Codecov reporting. Coverage is still collected and is reported through
  SonarCloud, which already ingested the same `lcov.info` and `coverage.xml`.

### Fixed

- Python `GpsData(...)` and `ImuData(...)` constructors now validate coordinate
  and orientation ranges and raise `ValueError` for invalid values
- `make version-check` asserted a `Cargo.lock` version for the
  `edgefirst-client-ffi` crate and would have failed on every run once that
  crate was removed.

### Changed

- CI: the nightly `studio.yml` now collects coverage and publishes the
  project's authoritative SonarCloud number, combining unit and Studio
  integration coverage. Instrumentation runs on a single matrix leg (`stage`),
  since all three servers exercise the same code, and the leg additionally runs
  the credential-free test binaries that `--lib` excludes — without them the
  wiremock-only paths would report as uncovered and the number would fall
  rather than rise. Measured effect on the default branch: 62.0% to 75.4%.
- CI: `test.yml`'s SonarCloud analysis is now restricted to pull requests. Both
  workflows write to the same SonarCloud project, so leaving the pull-request
  lane to also scan the default branch would overwrite the fuller nightly
  coverage with unit-only coverage, leaving the project figure flapping by
  roughly thirteen points depending on which workflow finished last. The
  trade-off is that the default branch is re-analysed nightly rather than on
  every merge; pull-request analysis is unchanged.

  Note that establishing a coverage baseline activated the quality gate's
  `new_coverage` condition, which scores new code at a 50% threshold. Pull
  requests are analysed with unit coverage alone, so a change reachable only by
  Studio integration tests can fail that condition despite being covered by the
  nightly.
- CI: `test.yml` reduced from six jobs to three (`lint`, `test`, `sonarcloud`).
  Formatting and clippy split out of the former `lint-and-test` monolith so
  they report in about a minute rather than behind the full test suite, and
  SonarCloud now imports the clippy report instead of re-running clippy with a
  different feature set. The `mobile.yml` workflow is removed entirely.
- CI: `release.yml` resolves the `build.yml` and `sbom.yml` run ids for the
  released commit and downloads their artifacts natively, replacing two
  third-party actions that matched on human-readable check names.
- CI: workflows now declare concurrency groups, per-job timeouts, and explicit
  per-job least-privilege permissions. Runner labels are pinned rather than
  floating, and build steps branch on an explicit `platform` matrix field
  instead of the runner label, so repinning a runner cannot silently skip the
  `cargo-zigbuild` cross-compilation step or the manylinux2014 glibc gate.
- CI: SonarCloud analysis is no longer gated on the test job succeeding. The
  coverage and clippy reports it consumes are uploaded regardless of test
  outcome, so requiring success meant one red integration test also took down
  all static analysis and the quality gate.
- CI: pull-request validation no longer runs Studio integration tests. Those
  80 tests were 99.4% of the suite's runtime (116 minutes against 0.7 for
  every other test binary) and required credentials a fork cannot read. The
  PR lane now runs 708 unit tests, 62 doc tests, and the Python files that
  construct no client — around 8 seconds of test execution, with no Studio
  access at all. The integration suite continues to run in `studio.yml`, on
  demand against any environment and nightly across `test`, `stage` and
  `saas`.
- Tests: the twelve Studio-backed tests in `edgefirst-client`'s library test
  module are marked `#[ignore]`. In this crate that attribute means "needs a
  live Studio server" rather than "disabled": the PR lane skips them, and
  `studio.yml` runs them with `--run-ignored all`. They had previously escaped
  the pull-request filter, which excluded the CLI test binary but not the
  Studio tests living alongside the client's unit tests, and failed with
  `EmptyToken` once credentials were withdrawn from that lane.
- Tests: every snapshot-restore test is disabled while the server team wires the
  new app-based snapshot create and restore into the Studio API. The three
  affected CLI tests carry a `SNAPSHOT-RESTORE-DISABLED` marker so the group can
  be re-enabled together. Two of them previously recorded the mechanism of
  unpatched server-side behaviour in their skip reason; that detail belongs in
  the issue tracker, not in a public repository, and the reasons are now generic.
- Tests: nextest now runs with `test-threads = 4` on both the `ci` and
  `default` profiles. The suite is dominated by Studio integration tests bound
  by a shared remote server, so nextest's default of one thread per core added
  concurrent load rather than throughput — the same tests summed to 57 minutes
  on a 2-vCPU runner and 227 minutes on a 16-vCPU one. Note that the
  `RUST_TEST_THREADS` variable does not affect nextest; it only applies to
  `cargo test --doc`.
- CI: `pip` installs in `build.yml` pin their resolved versions and pass
  `--only-binary=:all:`, matching the hardening already applied elsewhere, so
  no build step can fall back to an sdist that executes setup scripts.

## [2.12.4] - 2026-07-23

### Fixed

- `TrainingSession` deserialization (`trainer.session.list` / `trainer.session.get`) no longer fails with `missing field 'model_params'` when a session's `model_params`/`dataset_params` were never populated server-side; these now default to an empty map / zeroed `DatasetParams` respectively. `TrainingSession::dataset()`/`annotation_set()` return `Error::InvalidParameters` for a session with no dataset configured instead of querying the server for an ID that can't exist.

### Documentation

- Corrected the `typeid!` macro's doc comment to mention it now derives `Default`

## [2.12.3] - 2026-07-13

### Fixed

- Paginated sample/annotation fetches (`samples.list`), bulk annotation
  populate/update APIs, and Studio multipart uploads now use the bulk HTTP
  client (`EDGEFIRST_READ_TIMEOUT` idle timeout) via `Client::rpc_bulk` /
  `post_multipart`, instead of the fast API client's 30s total
  `EDGEFIRST_TIMEOUT`. This prevents timeouts when downloading dense mask
  annotation pages (e.g. `samples_dataframe` / `download-annotations`).
- Mask/seg `samples.list` requests use a smaller default page size (100,
  overridable via `EDGEFIRST_SAMPLES_PAGE_SIZE`) so server pre-response work
  stays under the bulk idle timeout.

### Documentation

- Clarified that `EDGEFIRST_TIMEOUT` is for fast metadata RPCs only; bulk
  JSON-RPC and file transfers use `EDGEFIRST_READ_TIMEOUT`.
- Corrected Python stubs that incorrectly recommended raising
  `EDGEFIRST_TIMEOUT` for snapshot downloads.

## [2.12.2] - 2026-07-09

### Added

- `Client::delete_samples` / `Dataset::delete_samples` (Rust) and `Client.delete_samples` / `Dataset.delete_samples` (Python) wrapping the `image.delete_from_dataset` RPC to delete specific samples by ID; annotations belonging to deleted samples cascade-delete automatically server-side
- CLI `delete-samples` command
- Python `.pyi` stubs for the new delete APIs
- Versioning integration tests covering delete-at-HEAD with tag preservation, tag restore round-trips (annotated and unannotated samples), idempotent restore, and bulk multi-sample delete

### Fixed

- Bumped `crossbeam-epoch` to 0.9.20 to clear RUSTSEC-2026-0204

### Notes

- The delete RPC is fire-and-forget server-side: the command/API returns once the request is accepted, before deletion completes — poll `samples` / `samples_count` to confirm the expected state
- Restore-focused tests skip on known server-side symptoms ([DE-2439](https://au-zone.atlassian.net/browse/DE-2439) foreign-key violation, [DE-2813](https://au-zone.atlassian.net/browse/DE-2813)/[DE-2814](https://au-zone.atlassian.net/browse/DE-2814) `GROUP BY` regression) until the companion dve-database fixes deploy to the test server

## [2.12.1] - 2026-07-05

### Fixed

- `download-annotations --types` now rejects unknown annotation types with an error listing the accepted types, instead of silently treating them as `box2d`. The CLI relied on `AnnotationType`'s infallible `From<String>` conversion (which defaults invalid input to `Box2d`); it now uses a fallible value parser, matching how `download-dataset --types` already validates `FileType` values
- `download-annotations --types` was documented with a `box2d` default; with no `--types` the command downloads all annotation types (the type filter is omitted). CLI help and `CLI.md` now say so

### Documentation

- Corrected `CLI.md` and Rust doc comments to match behavior that shipped in 2.12.0 (no functional change to those areas):
  - `version` command was renamed to `server-version`, and the `version` name is now the dataset-versioning subcommand group (`tag`, `changelog`, `current`, `summary`) — see the retroactive 2.12.0 note below
  - Token storage paths corrected to what the `directories` crate actually produces: Linux `~/.config/edgefirststudio/token`, macOS `~/Library/Application Support/ai.EdgeFirst.EdgeFirst-Studio/token`, Windows `%APPDATA%\EdgeFirst\EdgeFirst Studio\config\token`
  - `upload-dataset` batching documented accurately (50 samples per batch, batch concurrency defaults to 4 via `EDGEFIRST_UPLOAD_BATCHES`); added `EDGEFIRST_UPLOAD_BATCHES` and `MAX_TASKS` to the ENVIRONMENT section
  - `create-snapshot` folder pre-validation and paired `.arrow`/`.zip` source handling documented; `validate-snapshot` verbosity documented as the global `-v/--verbose` flag
  - `generate-arrow` documented as emitting 2026.04 `name`/`frame` columns (was incorrectly documented as the 2025.10 schema)
  - Python examples in `edgefirst_client.pyi` use the builder pattern (`with_login`, `with_memory_storage`); removed a phantom `Client.login` example
  - `Tag`/`Client::dataset_tags` documented as the legacy free-form training-tag mechanism, distinct from the `VersionTag`/dataset-versioning API (`Client::version_tag_*`)
  - `DATASET_FORMAT.md`: added implementation-status notes clarifying that Parquet export and the configurable box-format/mask-interpretation metadata are specification-only (not implemented); only `schema_version`, `category_metadata`, and `labels` file-level metadata are read/written, and box2d is unconditionally `cxcywh` in Arrow / `ltwh` in JSON

## [2.12.0] - 2026-07-04

### Added

- Dataset versioning support with tag management and version-aware data fetching
- New `version` parameter on `samples()`, `samples_count()`, `labels()`, `annotation_sets()`, `annotations()`, `sample_names()`, and `download_dataset()` to fetch data from a specific tagged version instead of HEAD
- `version_tag_create()`, `version_tag_get()`, `version_tag_list()`, `version_tag_delete()`, `version_tag_restore()` methods for tag lifecycle management
- `version_changelog()`, `version_changelog_count()`, `version_current()`, `version_summary()`, `version_summary_recalculate()` methods for changelog and version info
- New types: `VersionTag`, `ChangelogEntry`, `ChangelogResponse`, `VersionCurrentResponse`, `DatasetSummary`, `RestoreResult`
- CLI `version` subcommand group with `tag create/list/get/delete/restore`, `changelog`, `current`, and `summary` commands
- CLI `--tag` flag on `download-dataset` and `download-annotations` commands
- Python bindings and `.pyi` type stubs for all new versioning APIs
- Swift/Kotlin FFI bindings for versioning types and methods
- Integration tests for tag lifecycle, tagged data fetch, changelog, and restore workflows
- `VersionTag.is_current`, `Dataset.tag_id`/`tag`/`tag_description` — previously undocumented server fields, now exposed on the Rust, Python, and FFI surfaces.
- Training session management: `Client::delete_training_sessions` (`trainer.session.delete`; the server cascades the delete to attached validation sessions) and `Client::update_training_session` for renaming/editing descriptions
- Validation session management: `Client::update_validation_session` for renaming/editing descriptions; deleting validation sessions never affects the parent training session
- Training session launch: `Client::start_training_session` (`cloud.server.start`) with `StartTrainingRequest`/`NewTrainingSession` — group-based dataset splits, dataset tag defaulting to the latest tag, and train/val groups defaulting to the dataset's standard split
- Trainer/validator schema queries: `Client::trainer_schemas`, `Client::trainer_schema`, `Client::validator_schemas` with typed `SchemaField` descriptors (tolerant of unknown field types) for discovering launch hyperparameters
- `Client::dataset_tags` (`tags.list_dataset`) for dataset version tag listing and latest-tag resolution
- CLI commands: `start-training-session`, `update-training-session`, `delete-training-sessions`, `trainer-schemas`, `trainer-schema`, `update-validation-session`, `delete-validation-sessions`, `validator-schemas`
- Python bindings and `.pyi` stubs for all new session management and schema APIs (`NewTrainingSession`, `TrainerSchemaInfo`, `SchemaField`, `SchemaOption`, `ValidatorSchema`)
- Swift/Kotlin FFI bindings (sync + async) for the new APIs, plus previously missing `start_validation_session` and `delete_validation_sessions`
- `Client.add_annotations_bulk`/`Client.delete_annotations_bulk` exposed to Python, along with a new `ServerAnnotation` pyclass for the server wire format — closes the previous gap where there was no supported way to edit an already-uploaded annotation from the Python client
- Python bindings for `Client.usage_summary`, `Client.with_url`, `Client.download` (new `UsageSummary` type)
- Python bindings for `Client.dataset_tags` (new `Tag` type) and module-level `collect_labels_from_samples`
- `Annotation.set_sample_id`/`set_name`/`set_sequence_name`/`set_frame_number`/`set_category_frequency` setters and `frame_number`/`category_frequency` getters on the Python `Annotation` type
- `Dataset`-level convenience wrappers for all 10 versioning methods (`version_tag_create`/`get`/`list`/`delete`/`restore`, `version_changelog`, `version_changelog_count`, `version_current`, `version_summary`, `version_summary_recalculate`), matching the existing `Client` + `Dataset` symmetry of `labels()`/`samples()`/`annotation_sets()`/`samples_count()`

### Changed

- **BREAKING (CLI)**: The `version` command that reported the EdgeFirst Studio server version was renamed to `server-version`. The `version` name now introduces the dataset-versioning subcommand group (`tag`, `changelog`, `current`, `summary`). Scripts that ran `edgefirst-client version` to read the server version must switch to `edgefirst-client server-version`. (This rename shipped in 2.12.0 but was not recorded at the time; documented retroactively in 2.12.1.)

### Fixed

- Confirmed [DE-2790](https://au-zone.atlassian.net/browse/DE-2790) (server-side `dve-database` bug where `version.tag.restore` didn't revert HEAD-path sample counts) fixed and deployed on the test server; `test_restore_to_tag` now asserts the correct reverted count
- Removed two phantom entries from the Python `.pyi` stubs (`Client.login`, `Client.download_sample`) that didn't correspond to any real method
- `VersionTag`, `ChangelogEntry`, `DatasetSummary`, and `VersionCurrentResponse` now expose `dataset_id` as the `DatasetID` newtype instead of a raw `u64`/`int`, consistent with the rest of the public API across Rust, Python, and FFI (PR #34 review feedback)
- Python `.pyi` stub for `samples_dataframe()` was missing the `version` parameter present in the actual signature
- `TESTING.md` no longer documents `source env.sh` as required setup — `env.sh` isn't part of the repository; the guide now documents the three required environment variables directly and clarifies that Python commands should use `venv/bin/python` rather than assuming an activated venv (PR #34 review feedback)

### Notes

- Removing individual artifacts from a session is deferred: EdgeFirst Studio has no server-side RPC for artifact deletion; artifacts are only removed when their training session is deleted

## [2.11.1] - 2026-06-25

### Added

- Python tutorial suite under `examples/`: paired `.py` scripts and `.ipynb` notebooks covering authentication, Coffee Cup (`ds-145f`) read workflows, Polars/Pandas DataFrames, downloads, and sandbox write examples (DE-2762)
- `examples/README.md` with PyPI quick start (`pip install edgefirst-client` installs CLI + Python API)
- `examples/requirements.txt` listing the tutorials' optional dependencies (tqdm, Pillow, Pandas, pyarrow, Jupyter)

### Changed

- `CLI.md`: pip install note, Coffee Cup examples, Python integration section, cross-links to `examples/`
- `edgefirst_client.pyi`: module overview, example cross-references, removed stale `with_token_path` doc examples
- `examples/05_download_dataset.py`: writes a flat YOLO/Darknet layout (`images/<group>/` + `labels/<group>/`) instead of nested sequence directories
- Refreshed `Cargo.lock` (quinn-proto, memmap2, rustls, uniffi, and related crates) and hash-locked `requirements.txt` for CI security audit and `--require-hashes` installs

### Fixed

- Removed the stale `test/test_examples.py`, which imported the deleted `examples/download.py` and broke Python test discovery in CI
- `examples/05_download_dataset.ipynb`: parses arguments with defaults so the notebook no longer fails on Jupyter's injected `-f kernel.json`
- Example scripts raise an actionable message pointing to `examples/requirements.txt` when an optional dependency (tqdm, Pillow) is missing
- `download-annotations`: send the server-recognized annotation type names (`box2d`/`box3d`/`mask`) for the `--types` filter; previously `box`/`seg` were sent, silently dropping the filter so JSON/Arrow exports returned no annotations (DE-2762)
- `delete-annotation-set`: call the server's `annset.del` RPC instead of the non-existent `annset.delete` (was failing with `Invalid Method`)
- `restore-snapshot`: tolerate snapshot responses that omit the `date` field instead of failing with `missing field 'date'`
- `validate-snapshot --verbose`: no longer panics; the flag now routes through the global verbosity option instead of a colliding local definition
- `organization`: also reports Funds and Total available (via `accounting.get_usage_summary`), so users with funds but no plan credits no longer see only `Credits: 0`
- Invalid `--types` values now list the accepted file types in the error message

## [2.11.0] - 2026-06-12

### Added

- `Client::add_label_with_index` — create a single label with a caller-specified `label_index`; used by `upload-dataset` to preserve source indices
- `Client::add_labels_with_indices` — batch-create labels with explicit index values in one request (`label.add2` + `label.update`)

### Fixed

- `upload-dataset`: `label_index` values from the source dataset (COCO `category_id`, LVIS, etc.) are now preserved on snapshot upload. Previously labels were assigned new auto-incremented indices, causing snapshots to diverge from the source and breaking downstream workflows that depend on stable category indices (DE-2709)
- `edgefirst_client.pyi`: corrected `Box2d.__init__` parameter names from `left`/`top` back to `x`/`y` to match the Rust implementation; fixed `set_stages` parameter type from `Dict[str, str]` to `List[Tuple[str, str]]`; aligned additional method signatures with their runtime counterparts (DE-2693)

### Changed

- Updated Rust workspace dependencies (Polars 0.54, PyO3 0.28, pyo3-polars 0.27, and related crates)
- Upgraded `ctor` 1.0, `sha1`/`sha2` 0.11, `png` 0.18, `dirs` 6.0, and `thiserror` 2.0 for project hygiene
- Added `#[pyclass(from_py_object)]` on Python binding types that implement `Clone` (PyO3 0.28 migration)
- Refreshed hash-locked Python test/build dependencies in `requirements.txt`

### Security

- Added `.cargo/audit.toml` ignores for [RUSTSEC-2026-0176](https://rustsec.org/advisories/RUSTSEC-2026-0176) and [RUSTSEC-2026-0177](https://rustsec.org/advisories/RUSTSEC-2026-0177) until `pyo3-polars` and `rust-numpy` publish PyO3 0.29-compatible releases (same upstream blocker as [pola-rs/polars#27949](https://github.com/pola-rs/polars/pull/27949))

## [2.10.3] - 2026-06-04

### Added

- `Client::add_labels` — create multiple labels in one request (`label.add2`),
  used to pre-create a dataset's full label set before a bulk upload

### Changed

- `upload-dataset`: sample batches now upload through a fixed pool of
  `EDGEFIRST_UPLOAD_BATCHES` worker tasks (default **4**) instead of an 8-wide
  `buffer_unordered` pipeline, giving deterministic concurrency. A validation
  depth sweep showed throughput scaling cleanly with depth but strong diminishing
  returns past 4 (≈93% of depth-8 throughput at half the concurrent
  S3/`populate2` load), hence the default of 4
- `upload-dataset`: the dataset's labels are now pre-created (and verified
  committed) before the concurrent batches run, in addition to groups. Server
  profiling showed concurrent `populate2` calls racing on per-annotation label
  creation (`AddLabel`) was the dominant cost under concurrency; pre-creating the
  known label set up front removes the contention

## [2.10.2] - 2026-06-03

### Changed

- `upload-dataset`: sample batches are now uploaded through a pipeline (up to 8
  concurrent batches, configurable via the `EDGEFIRST_UPLOAD_BATCHES` env var)
  instead of strictly one at a time. This overlaps each batch's
  `samples.populate2` RPC with other batches' presigned-URL file uploads —
  profiling a full COCO 2017 upload (123,287 samples) showed these were ~37% and
  ~63% of wall time respectively and previously never overlapped because batches
  ran serially. The bulk-transfer HTTP client also keeps more idle connections
  warm (`pool_max_idle_per_host` 10 → 64) to reuse TLS connections across the
  wider upload fan-out

### Fixed

- `upload-dataset`: presigned-URL file uploads now retry transient transport
  errors such as hyper's `IncompleteMessage` (a peer closing a keep-alive
  connection mid-send), not just timeouts and connect failures. The upload body
  is buffered in memory and the PUT is idempotent, so replaying is safe. These
  transients are rare during serial uploads but common under high-concurrency
  pipelined uploads, where a single unretried blip previously aborted the entire
  upload
- `coco-to-arrow`: images without annotations are no longer dropped during
  COCO→Arrow conversion. Every image in the COCO `images` array now produces a
  row (null label, with the dataset `group` preserved), so train/val splits
  cover all images. Previously a placeholder row was emitted only for LVIS
  images carrying `neg_category_ids` / `not_exhaustive_category_ids`, silently
  losing ordinary unannotated images (e.g. 1069 COCO 2017 images: 48 val +
  1021 train)
- `upload-dataset`: fixed an O(n²) slowdown in Arrow parsing
  (`parse_annotations_from_arrow`) that re-cast the entire Categorical `group`
  and `label` columns on every row. The casts are now hoisted out of the row
  loop, making parsing linear in the number of rows. Parsing the full COCO 2017
  train Arrow (118,287 images / 861k annotation rows) dropped from ~37 h
  (an effective hang) to ~10 s

### Documentation

- `CLI.md`: documented the `update-dimensions` command shipped in 2.10.1 (was missing from the 2.10.1 docs); described batching, progress output, and the FFI no-progress limitation
- `edgefirst_client.pyi`: added usage examples for `update_sample_dimensions` and `backfill_sample_dimensions`, and clarified that the progress `total` counts only samples missing dimensions (not the full dataset)

## [2.10.1] - 2026-05-19

### Added

- `Client::update_sample_dimensions` — batch-update image dimensions for
  existing samples in a dataset
- `Client::backfill_sample_dimensions` — one-time repair operation that
  downloads images, extracts dimensions, and updates the server for legacy
  datasets missing width/height metadata
- CLI command `edgefirst update-dimensions <dataset_id>` — triggers dimension
  backfill with progress reporting
- Python bindings for both new methods with progress callback support
- UniFFI (Swift/Kotlin) bindings for both new methods

### Fixed

- Multipart upload (`Val_Data_Upload`) now processes all files in a batch
  instead of silently dropping every file after the first

## [2.10.0] - 2026-05-17

### Versioning note

This release contains breaking changes (see "Changed (BREAKING)" and
"Compatibility notes" below). A strict SemVer reading would call for a
3.0.0 major bump. The maintainers have deliberately chosen to ship this
as a 2.10.0 minor bump consistent with the project's established
cadence for the internal client SDK; the breaking changes are
narrowly scoped, fully documented here, and accompanied by inline
migration recipes for every renamed API.

### Added

- New SDK methods to support EdgeFirst Profiler + Validator workflows (DE-2565):
  - `Client::job_run` — submit a Studio batch job; returns a `Job` (the full server `BK_BATCH` response: code, title, job_name, job_id, state, launch, task_id)
  - `Client::jobs` — list batch jobs visible to the authenticated user (returns `Vec<Job>`; optional client-side substring `name` filter)
  - `Client::job_stop` — request termination of a running job by `TaskID`
  - `TaskInfo::data_list`, `upload_data`, `download_data` — task data artefact list / multipart upload / streaming download (no `data_delete` yet — server endpoint not exposed)
  - `TaskInfo::list_charts`, `get_chart`, `add_chart` — task charts API; charts are S3-backed JSON blobs identified by `(group, name)` with upsert semantics. `get_chart` returns the raw chart body as a `Parameter`
  - `ValidationSession::download_data` — streaming download of a single file from `val.data.download`
  - `ValidationSession::data_list` — flat `Vec<String>` of relative file paths in the session data folder (matches the server's `val.data.list` shape)
  - `Client::start_validation_session` — wraps `cloud.server.start` with `type: "validation"` and the [`StartValidationRequest`] param shape. Pass `is_local: true` for a **user-managed** session: the DB row is created and the session is fully usable for data uploads / downloads / metric updates, but no EC2 instance is provisioned and no automated validator pipeline runs. Used by the Python integration tests to create their own fixture session in `setUpClass` instead of mutating an arbitrary live session. Returns `NewValidationSession { task_id, session_id }`
  - `Client::delete_validation_sessions` — wraps `validate.session.delete` (plural `session_ids` array). Used by the same Python tests to tear down their fixture in `tearDownClass`
- New `StartValidationRequest` input struct and `NewValidationSession` result struct backing the two methods above
- New `TaskDataList` type representing folder→filename listings on tasks
- New `Job` type modelling an AWS Batch job entry with linked `task_id` (returned by `Client::job_run` and `Client::jobs`). Use `Job::task_id()` and `Client::task_info` to fetch the underlying task. In the Rust core, `Job::task_id` is `i64` to match the server's Go `int64`; the accessor saturates negative values at zero. In the UniFFI (Swift/Kotlin) layer, `Job.taskId` is exposed as a `TaskId` record so it can be passed directly to `Client.taskInfo` / `Client.jobStop` without manual conversion — the saturation happens in the core-to-FFI boundary
- New `Error` variants: `TaskNotFound(TaskID)`, `PermissionDenied(String)`, `PayloadTooLarge { method, size_hint }`, and `InsecureUrl(String)`. The first three are emitted by the new DE-2565 methods only — existing methods continue returning `Error::RpcError(code, message)` unchanged. `TaskNotFound` fires whenever the server returns its error code `101` (resource-not-found) and the caller passed a `task_id`, regardless of the human-readable message phrasing (the server emits a mix of `"not found"`, `"Cannot find task..."`, etc.). `PermissionDenied` fires on codes `401`/`403` and records the RPC method for diagnostics. `PayloadTooLarge` fires both on the HTTP-status path of `rpc_download` for `413` responses and on JSON-RPC code `413` envelopes. `InsecureUrl` is returned by `Client::with_url` (and by `Client::with_server` when given a full URL) for plain `http://` to non-loopback hosts — see the new HTTPS enforcement note below
- Internal `Client::rpc_download` helper for binary-streaming JSON-RPC responses. Detects `Content-Type: application/json` on HTTP 200 and surfaces the JSON-RPC error envelope as `Error::RpcError` rather than streaming an error blob to disk
- Internal `stream_response_to_file` helper shared by `download_artifact` and `rpc_download` (deduplicates the stream-with-progress-to-disk path)
- Python (PyO3) and UniFFI (Swift/Kotlin) bindings for all of the above
- Integration test scaffolding: `test/test_jobs.py` (jobs() + job_stop smoke against an invalid task ID), `test/test_task_data.py`, `test/test_task_charts.py`, `test/test_val_data.py` (gated on `STUDIO_*` plus per-test ID env vars; `job_run` end-to-end test is out of scope until a no-op test app exists on the staging server)

### Changed (BREAKING)

- `ValidationSession::upload` renamed to `upload_data`, now takes an optional
  `folder` parameter, and targets the new `val.data.upload` endpoint. The new
  server endpoint uses singular `session_id` (not `session_ids`), supports a
  `folder` argument, and uses session-scoped permissions.

  Migration:

  ```rust
  // before (2.9.x)
  session.upload(&client, &files).await?;

  // after (2.10.0)
  session.upload_data(&client, &files, None, None).await?;
  // (the third argument is `folder: Option<&str>`; pass `Some("subdir")`
  //  to target a subfolder. The fourth is `progress: Option<Sender<Progress>>`
  //  — pass a `Sender<Progress>` to receive byte-level upload progress events.)
  ```

  Python:

  ```python
  # before
  session.upload(client, files)
  # after
  session.upload_data(client, files)            # folder defaults to None
  session.upload_data(client, files, "subdir")  # with folder
  ```

### Compatibility notes

- The `Error` enum is **not** `#[non_exhaustive]`. Adding the four new variants is technically a breaking change for downstream `match err { ... }` arms — affected callers must add a wildcard arm (`_ =>`) or extend their match to cover `TaskNotFound`, `PermissionDenied`, `PayloadTooLarge`, and `InsecureUrl`. This is the documented mitigation rather than introducing `#[non_exhaustive]` (which itself constitutes a breaking pattern shift)
- `Client::with_url` now enforces HTTPS. Plain `http://` URLs are rejected with `Error::InsecureUrl(url)` unless the host is a loopback address (`127.0.0.1`, `::1`, `localhost`, `*.localhost`), because the Studio bearer token rides in the `Authorization` header and would otherwise leak in the clear. Non-`http(s)` schemes (`file://`, `ftp://`, …) are also rejected. `Client::with_server` validates full-URL inputs through the same check, so any code that was previously passing `http://studio.example.com` to either method must migrate to HTTPS
- `Client::with_server` now clears the bearer token (both in-memory and from `TokenStorage`) whether the caller passed a short name (`"test"`) or a full URL (`"https://studio.example.com"`). Previously the full-URL path short-circuited through `with_url` and preserved the old token; callers that relied on that behaviour for self-hosted Studio deployments must re-authenticate after `with_server`
- `Job::launch` is exposed as `Option<DateTime<Utc>>` in the Rust core. UniFFI bindings expose it as `Option<String>` (RFC 3339) because UniFFI does not natively bridge `DateTime`. Python bindings omit the field entirely; use `job.state` to distinguish completed runs
- Upload progress channels: `TaskInfo::upload_data` and `ValidationSession::upload_data` both emit byte-level progress events via the optional `progress: Option<Sender<Progress>>` channel. Progress is reported as the multipart body streams to the server. All bindings (Rust core, Python, UniFFI/Swift/Kotlin) wire progress through the same path as downloads

## [2.9.5] - 2026-04-29

### Security

- Upgrade transitive `rustls-webpki` dependency from `0.103.12` to `0.103.13` to address [RUSTSEC-2026-0104](https://rustsec.org/advisories/RUSTSEC-2026-0104) — a reachable panic in certificate revocation list parsing. Follow-up to the `0.103.10 → 0.103.12` bump in 2.9.4 (RUSTSEC-2026-0098/0099)

### Added

- `CocoDatasetBuilder::add_annotation_with_id` accepts an optional explicit annotation ID. When `Some`, the supplied ID is used verbatim and `next_annotation_id` is bumped past it so subsequent auto-generated IDs do not collide; when `None`, behaviour matches the pre-existing auto-increment path. Mirrors `add_category_with_id` semantics. Used to round-trip COCO/LVIS annotation IDs through Arrow

### Fixed

- **Arrow ↔ COCO/LVIS now round-trip annotation IDs losslessly.** `coco-to-arrow` populates the `object_id` column from the source COCO/LVIS annotation `id`, and `arrow-to-coco` reads `object_id` back, parses it as `u64`, and threads it into the `CocoDatasetBuilder` so the original ID is preserved in the output JSON. Previously every row was emitted with `object_id = None` on import and a fresh auto-incremented `id` on export, breaking downstream tools that rely on a stable per-instance identifier — most notably prompted-segmentation workflows where the annotation ID is the join key linking a predicted mask back to the ground-truth instance that prompted it. Source IDs are stringified as decimal `u64` so the full LVIS v1.0 ID range round-trips. Non-numeric `object_id` values (e.g., MCAP-derived instance UUIDs) parse to `None` and fall back to the auto-increment path on export

## [2.9.4] - 2026-04-15

### Security

- Upgrade transitive `rustls-webpki` dependency from `0.103.10` to `0.103.12` to address [RUSTSEC-2026-0098](https://rustsec.org/advisories/RUSTSEC-2026-0098) (name constraints for URI names were incorrectly accepted) and [RUSTSEC-2026-0099](https://rustsec.org/advisories/RUSTSEC-2026-0099) (name constraints were accepted for certificates asserting a wildcard name). Both advisories were published 2026-04-14 and flagged by `cargo audit` on the release branch
- `derive_file_name_from_coco_url` now rejects absolute paths, `..` traversals, Windows drive prefixes, and backslash separators so a malformed LVIS `coco_url` cannot escape the images directory when joined downstream

### Added

- `make security-audit` target mirroring the `.github/workflows` Security Audit job. Runs `cargo audit` and auto-installs `cargo-audit` if missing. Wired into both `make pre-commit` and `make pre-release` so advisory regressions fail locally before hitting CI

### Fixed

- **LVIS upload polygons were silently dropped by `samples.populate2`.** The `Annotation.polygon` field was renamed from `mask: Mask` in 2.9.0, but its wire key was not preserved — the client started sending `"polygon": [[[x,y]]]` while the server still expects `"mask": [[[x,y]]]`. Every polygon upload since 2.9.0 was lost server-side. Uploads now serialise polygons under the `mask` key again. The `test_annotation_serialization_with_mask_and_box` regression test now asserts the wire key explicitly so this cannot recur
- `coco-to-arrow` now accepts LVIS v1 annotation JSON, which omits `file_name` on image records and expects consumers to derive the path from `coco_url`. `CocoImage.file_name` is now optional at the Serde layer and populated from `coco_url` during read via `fill_missing_file_names`
- Arrow `label` column physical type widened from `Categorical(U8)` to `Categorical(U16)` so taxonomies larger than 255 labels fit. LVIS v1 has 1,203 categories and previously hit `"attempted to insert more categories than the maximum allowed"` during conversion

## [2.9.3] - 2026-04-06

### Fixed

- `TaskInfo` deserialization now tolerates a missing `progress` field in the API response, preventing parse errors when the server omits progress data

## [2.9.2] - 2026-04-01

### Added

- `typeid!` macro in Rust that generates all TypeID newtypes (`OrganizationID`, `ProjectID`, `DatasetID`, etc.) with full `Display`, `FromStr`, `TryFrom<&str>`, `TryFrom<String>`, `From<u64>`, and `Into<u64>` support — replacing ~760 lines of boilerplate with ~270 lines
- Python ID types now support direct construction (`ProjectID(42)`, `ProjectID("p-2a")`), `int()` conversion, and `from_str()` class method across all 10 ID types
- 26 UniFFI free functions (`parse_project_id` / `format_project_id`, etc.) for string↔ID conversion in Swift and Kotlin bindings
- Reverse `From` conversions for `AppId`, `ImageId`, and `SequenceId` in the FFI crate
- Comprehensive offline test suites: 13 Rust unit tests, 12 doc tests, 65 Swift tests, 19 Python tests covering construction, conversion, round-trip, and error cases

### Changed

- All 13 TypeID types now use a shared `typeid!` macro instead of per-type manual implementations, ensuring consistent behavior and error messages

## [2.9.1] - 2026-03-29

### Fixed

- `download_snapshot` was using the 30-second API HTTP client instead of the bulk client, causing timeouts mid-transfer on multi-GB downloads
- `download_artifact` was using the wrong HTTP client, causing timeouts on model weight downloads
- `download_checkpoint` was using the wrong HTTP client, causing timeouts on checkpoint downloads
- `download` (used by `download_dataset` sample file downloads) was using the wrong HTTP client
- `upload_sample_files` was using the wrong HTTP client for S3 PUT operations
- `post_multipart` (used by training/validation file uploads to Studio) was missing a per-request timeout, causing upload stalls to hang indefinitely
- `EDGEFIRST_MAX_RETRIES` default was inconsistently applied as 3 in upload functions vs. the documented default of 5

### Changed

- `download_snapshot` refactored to a unified single-phase design: each task holds its semaphore permit for the full request lifetime (connect → headers → stream → disk), so no more than `MAX_TASKS` connections are open simultaneously; total bytes are accumulated dynamically from `Content-Length` headers as tasks start
- Internal HTTP client renamed from `upload_http` to `bulk_http` to reflect that it handles both uploads and downloads
- `fetch()` now uses the bulk HTTP client, fixing timeouts on large artifact/checkpoint downloads via the `TrainingSession` API

### Configuration

Two new environment variables are available to tune bulk transfer behaviour:

- `EDGEFIRST_READ_TIMEOUT` (default: `120`s) — per-chunk idle timeout for downloads; resets after every received chunk, so healthy large downloads are never interrupted
- `EDGEFIRST_UPLOAD_TIMEOUT` (default: `600`s) — per-operation total timeout for upload PUT requests; sized for 100 MB parts at ~170 KB/s minimum

## [2.9.0] - 2026-03-29

### Changed
- **BREAKING**: Renamed `Mask` struct to `Polygon` with field `rings` (was `polygon`)
- **BREAKING**: Split `AnnotationType::Mask` into `Polygon` (vector contours) and `Mask` (raster pixels)
- **BREAKING**: `iscrowd` column type changed from UInt8/UInt32 to Boolean
- `label_index` now preserves source `category_id` from COCO/LVIS (non-contiguous, may have gaps)
- `mask` Arrow column now stores PNG-encoded raster pixels (`Binary` type)
- `polygon` Arrow column replaces old NaN-separated `mask: List(Float32)` for vector data
- Rust toolchain switched from nightly to stable; minimum Rust version updated to 1.94

### Added
- **2026.04 dataset schema** — new Arrow IPC format with polygon/mask separation, scores, timing, and LVIS extensions
- **LVIS dataset support** — `iscrowd`, `category_frequency`, `neg_label_indices`, `not_exhaustive_label_indices` columns; `category_metadata` file-level metadata for LVIS category taxonomy
- **Python API convenience methods** — object-level shortcuts on `Dataset`, `AnnotationSet`, `ValidationSession`, `Snapshot`, and `Sample` so callers no longer need to pass IDs back to the top-level `Client`
- **Perfetto profiling instrumentation** — `--trace-file` CLI option for capturing RPC traces; supports `.json` (Chrome) and `.pftrace` (Perfetto) formats with RPC request/response as span fields
- New `Client` methods: `save_token`, `sample_names`, `populate_samples_with_concurrency`, and `create_snapshot_edgefirst_format`
- `Snapshot.download` now accepts a `progress` callback
- `MaskData` struct for PNG-encoded raster masks with zero-copy header reading
- Score columns: `box2d_score`, `box3d_score`, `polygon_score`, `mask_score`
- `Timing` struct with `load`, `preprocess`, `inference`, `decode` (nanoseconds)
- COCO RLE masks imported as PNG 1-bit binary masks
- `edgefirst migrate` CLI command for 2025.10 → 2026.04 Arrow file migration
- `schema_version` metadata written to all new Arrow IPC files
- `labels` file-level metadata for semantic segmentation class names
- 2025.10 backward compatibility: old Arrow files read transparently

### Removed
- Deprecated `annotations_dataframe` method and `object_reference` aliases

### Fixed
- GPS/IMU data serialization for `samples.populate` API
- `delete_dataset` response deserialization
- Upload-dataset performance and sensor data handling

## [2.8.0] - 2026-01-04

### Added

- **COCO dataset format support** - Complete bidirectional conversion between COCO JSON and EdgeFirst Arrow format
  - `coco_to_arrow()` - Convert COCO annotation files to EdgeFirst Arrow format
  - `arrow_to_coco()` - Convert EdgeFirst Arrow files back to COCO JSON format
  - Supports object detection bounding boxes with perfect round-trip fidelity (<0.001px error)
  - Supports polygon segmentation masks (~90% spatial accuracy, 92% average IoU)
  - Handles both polygon and RLE segmentation formats
  - Streaming architecture for memory-efficient processing of large datasets
  - Progress reporting via async channels
  - Processes COCO2017 val set (36K annotations) in ~9 seconds

- **COCO Studio integration** - Import/export workflows for EdgeFirst Studio
  - `import_coco_to_studio()` - Import COCO datasets into Studio via bulk API
  - `export_studio_to_coco()` - Export Studio datasets to COCO format
  - Batch processing with configurable batch sizes
  - Supports ZIP archives and directory structures

- **COCO CLI commands** - Command-line tools for COCO conversion
  - `edgefirst coco-to-arrow` - Convert COCO to Arrow format
  - `edgefirst arrow-to-coco` - Convert Arrow to COCO format
  - Progress indicators and file size reporting

- **COCO Python bindings** - Python API for COCO conversion
  - `coco_to_arrow()` and `arrow_to_coco()` standalone functions
  - `Client.import_coco()` and `Client.export_coco()` methods
  - Async progress callback support

## [2.7.3] - 2025-12-18

### Fixed

- **Client() now uses correct server from stored token** - Fixed issue where `Client()` would always connect to production server even when token was issued for a different server (test, stage, etc.). The client now extracts and uses the server from the JWT token payload.

## [2.7.2] - 2025-12-17

### Changed

- **Optimized release workflow** - Automated Package.swift update PRs now skip CI (saves ~30 minutes per release)
- **Simplified PR creation** - Use default GITHUB_TOKEN with repository setting instead of PAT

## [2.7.1] - 2025-12-17

### Fixed

- **Release workflow Swift package update** - Changed from direct push to creating pull request to respect branch protection rules

## [2.7.0] - 2025-12-17

### Added

- **Swift Package Manager (SPM) support for iOS/macOS SDK**
  - Distributed as `edgefirst-client-swift-{version}.zip` containing source files
  - Fully compatible with Xcode projects and SPM-based workflows
  - Enables seamless integration with modern Swift development tools

- **Comprehensive Swift SDK test coverage**
  - Swift tests now run on all PR changes via `swift-tests.yml` workflow
  - Test coverage reporting integrated with SonarCloud
  - Expanded test scenarios: `createClientWithStorage`, dataset operations, error handling
  - Coverage collection and reporting for iOS/macOS SDK

### Changed

- **Swift test execution on pull requests** - Swift SDK tests automatically run on all PRs to catch regressions early

### Fixed

- **Swift coverage collection and reporting** - Fixed Swift code coverage generation for SonarCloud integration
- **CI/CD workflow reliability** - Improved cross-workflow artifact handling and test execution

## [2.6.4] - 2025-12-11

### Changed

- **Clarified server selection priority for `--server` and `with_server()`**

  Server selection now follows a clear priority order:

  1. **Token's server** (highest) - JWT tokens encode their server; if a valid token exists, its server is used
  2. **`--server` / `with_server()`** - Used when logging in or when no token is available
  3. **Default "saas"** - Production server (`https://edgefirst.studio`) when no token and no server specified

  **Behavior changes:**
  - `login` command ignores existing tokens and uses `--server` (or defaults to saas)
  - Other commands warn if `--server` conflicts with token's server: the token's server takes priority
  - Username/password authentication honors `--server` (obtains new token for that server)

### Added

- **`Client.server` property** - Returns the server name for the current client (e.g., "saas", "test", "stage"). Extracts the name from the client's URL regardless of how the server was selected.

### Fixed

- **CLI binary now bundled in Python wheel** - The `edgefirst-client` CLI binary is now properly included in the Python wheel and installed to the PATH when using `pip install edgefirst-client`. Previously, only the Python library was included.

## [2.6.2] - 2025-12-11

### Changed

- **CI/CD workflow optimization**
  - Refactored release workflow to download pre-built artifacts instead of rebuilding
  - Removed redundant tag triggers from `build.yml`, `mobile.yml`, and `sbom.yml`
  - Release workflow now waits for CI workflows to complete on the commit, then downloads artifacts
  - Reduces CI time and ensures release artifacts are identical to what was tested
  - Uses `lewagon/wait-on-check-action` to wait for dependent workflows
  - Uses `dawidd6/action-download-artifact` to download cross-workflow artifacts

## [2.6.1] - 2025-12-11

### Fixed

- **CI/CD release workflow fixes**
  - Fixed duplicate GitHub release bug: release workflow jobs now correctly use `v` prefix for tag names
  - Fixed CHANGELOG link in release notes to use correct `v{version}` tag URL
  - Prevents creation of separate releases for `v2.6.0` and `2.6.0` tags

- **Mobile SDK naming consistency**
  - Renamed SDK zip files for consistency: `edgefirst-android-sdk` → `edgefirst-client-android`
  - Renamed SDK zip files for consistency: `edgefirst-swift-sdk` → `edgefirst-client-swift`
  - Renamed Swift header file: `EdgeFirstClientFFI.h` → `EdgeFirstClient.h`
  - Updated all documentation references in README.md, ANDROID.md, APPLE.md

## [2.6.0] - 2025-12-11

### Added

- **Mobile SDKs for Android and iOS/macOS**

  New UniFFI-based mobile bindings enable native app development with EdgeFirst Client:

  **Kotlin (Android):**
  - Full API coverage with coroutine-based async methods
  - JNI native libraries for arm64-v8a, armeabi-v7a, x86_64
  - `TokenStorage` callback interface for custom storage (EncryptedSharedPreferences)
  - All data types: `Sample`, `Annotation`, `Mask`, `Project`, `Dataset`, etc.
  - See [ANDROID.md](ANDROID.md) for complete documentation

  **Swift (iOS/macOS):**
  - Full API coverage with async/await pattern
  - XCFramework supporting iOS, iOS Simulator, and macOS
  - `TokenStorage` protocol for custom storage (Keychain Services)
  - Swift Package Manager compatible distribution
  - See [APPLE.md](APPLE.md) for complete documentation

  **CI/CD Integration:**
  - New `.github/workflows/mobile.yml` workflow
  - Automated builds for Android NDK and Apple platforms
  - Automated binding generation and SDK packaging
  - Release artifacts: `edgefirst-client-android-{version}.zip`, `edgefirst-client-swift-{version}.zip`

- **Token Storage Abstraction for Platform Portability**

  New trait-based token storage delegate API enables custom storage backends for
  different platforms (iOS Keychain, Android EncryptedSharedPreferences, etc.):

  **Rust API:**
  - `TokenStorage` trait with `store()`, `load()`, `clear()` methods
  - `FileTokenStorage` - file-based persistence (default on desktop)
  - `MemoryTokenStorage` - in-memory storage (no persistence)
  - `StorageError` - dedicated error type for storage operations

  **Python API:**
  - `FileTokenStorage` class with `store()`, `load()`, `clear()`, `path` property
  - `MemoryTokenStorage` class with `store()`, `load()`, `clear()`
  - Custom Python storage via duck typing (any object with the 3 methods)

  **Client Builder Methods (both Rust and Python):**
  - `with_server(name)` - configure server instance ("test", "stage", "saas", etc.)
  - `with_storage(storage)` - configure custom token storage backend
  - `with_memory_storage()` - use in-memory storage (no persistence)
  - `with_no_storage()` - disable token storage entirely
  - `with_login(username, password)` - authenticate with credentials (builder-style)
  - `with_token(token)` - authenticate with existing token (builder-style)
  - `logout()` - clear stored token from memory and storage

  **Use Cases:**
  - Desktop: Use default `FileTokenStorage` for persistent login sessions
  - iOS: Implement `TokenStorage` using Keychain Services
  - Android: Implement `TokenStorage` using EncryptedSharedPreferences
  - Testing: Use `MemoryTokenStorage` for isolated test environments
  - Serverless: Use `with_no_storage()` when tokens are managed externally

- **New `create_snapshot_from_dataset` API method**
  - Python: `client.create_snapshot_from_dataset(dataset_id, description, annotation_set_id=None)`
  - Rust: `client.create_snapshot_from_dataset(dataset_id, description, annotation_set_id).await`
  - Creates server-side snapshots from existing datasets
  - Returns `SnapshotFromDatasetResult` with snapshot ID and task ID for progress monitoring
  - Automatically selects default "annotations" set if not specified

- **New `format` module for EdgeFirst Dataset Format utilities**
  - `resolve_arrow_files()` - Read Arrow files and extract sample references
  - `resolve_files_with_container()` - Match Arrow references against actual files
  - `validate_dataset_structure()` - Validate dataset directory structure
  - `generate_arrow_from_folder()` - Create Arrow manifest from image folders
  - Exposed as `edgefirst_client::format` in Rust API

- **Comprehensive snapshot workflow tests**
  - `test_snapshot_restore` - Validates restore preserves group assignments
  - `test_create_snapshot_from_dataset` - Validates export preserves data
  - `test_server_rejects_inconsistent_group_snapshot` - Tests server validation

- **Additional `filter_and_sort_by_name` tests**
  - Tests ensure exact match determinism for name searches
  - Prevents flaky tests from similarly-named resources

- **Python bindings: New ergonomic shortcut methods**
  
  Objects now include shortcut methods that internally delegate to the client,
  eliminating the need to call `client.method(object.id, ...)` patterns:

  **Dataset:**
  - `dataset.download(groups, types, output, ...)` → shortcut for `client.download_dataset(dataset.id, ...)`
  - `dataset.annotation_sets()` → shortcut for `client.annotation_sets(dataset.id)`
  - `dataset.samples(...)` → shortcut for `client.samples(dataset.id, ...)`
  - `dataset.samples_count(...)` → shortcut for `client.samples_count(dataset.id, ...)`

  **AnnotationSet:**
  - `annotation_set.annotations(groups, types, ...)` → shortcut for `client.annotations(annotation_set.id, ...)`

  **Experiment:**
  - `experiment.training_sessions(name)` → shortcut for `client.training_sessions(experiment.id, name)`

  **Snapshot:**
  - `snapshot.download(output)` → shortcut for `client.download_snapshot(snapshot.id, output)`

  **Client:**
  - `client.download_sample(sample, file_type)` → downloads a single sample's file data

  **Sample:**
  - `sample.download(file_type)` → now uses embedded client reference (new ergonomic API)

### Changed

- **README.md documentation improvements**
  - Added comprehensive `--detect-sequences` documentation with behavior table
  - Clarified supported file types: depth maps (16-bit PNG), radar cubes (16-bit PNG)
  - Updated annotation support section: `create-snapshot` supports annotated Arrow files
  - Clarified AGTG `--autolabel` only works with MCAP snapshots

### Deprecated

- **Python Client Constructor Parameters**

  The `Client()` constructor parameters are deprecated in favor of builder methods.
  Old API still works but emits `DeprecationWarning`. Planned removal: v3.0.0.

  - `Client(server="test")` → `Client().with_server("test")`
  - `Client(use_token_file=False)` → `Client().with_memory_storage()`
  - `Client(username="...", password="...")` → `Client().with_login("...", "...")`
  - `Client(token="...")` → `Client().with_token("...")`

- **Python bindings: Comprehensive ergonomic API with embedded client references**
  
  The following classes now store an internal client reference, enabling cleaner
  method calls without passing `client` explicitly. Old API still works but emits
  `DeprecationWarning`. Planned removal: v3.0.0.

  **Project:**
  - `project.datasets(client)` → `project.datasets()`
  - `project.experiments(client)` → `project.experiments()`
  - `project.validation_sessions(client)` → `project.validation_sessions()`

  **Dataset:**
  - `dataset.labels(client)` → `dataset.labels()`
  - `dataset.add_label(client, name)` → `dataset.add_label(name)`
  - `dataset.remove_label(client, name)` → `dataset.remove_label(name)`

  **TrainingSession:**
  - `session.metrics(client)` → `session.metrics()`
  - `session.set_metrics(client, metrics)` → `session.set_metrics(metrics)`
  - `session.artifacts(client)` → `session.artifacts()`
  - `session.upload(client, files)` → `session.upload(files)`
  - `session.download(client, filename)` → `session.download(filename)`
  - `session.download_artifact(client, filename)` → `session.download_artifact(filename)`
  - `session.upload_artifact(client, filename)` → `session.upload_artifact(filename)`
  - `session.download_checkpoint(client, filename)` → `session.download_checkpoint(filename)`
  - `session.upload_checkpoint(client, filename)` → `session.upload_checkpoint(filename)`

  **ValidationSession:**
  - `session.metrics(client)` → `session.metrics()`
  - `session.set_metrics(client, metrics)` → `session.set_metrics(metrics)`
  - `session.artifacts(client)` → `session.artifacts()`
  - `session.upload(client, files)` → `session.upload(files)`

  **Leaf objects (many instances, no embedded client):**
  - `Label.remove(client)`, `Label.set_name(client, name)`, `Label.set_index(client, index)` - deprecated, use `client.remove_label()` / `client.update_label()`

  **Sample (now has embedded client):**
  - `sample.download(client)` → `sample.download()` - client parameter deprecated
  - For bulk downloads, use `dataset.download()` or `client.download_dataset()` which is significantly faster

- **Rust: Convenience methods on data objects**
  - `Dataset::labels(&self, client)` → use `client.labels(dataset.id())`
  - `Dataset::add_label(&self, client, name)` → use `client.add_label(dataset.id(), name)`
  - `Dataset::remove_label(&self, client, name)` → use `client.remove_label(label.id())`
  - `Label::remove(&self, client)` → use `client.remove_label(label.id())`
  - Methods marked `#[deprecated]` - emit compile-time warnings
  - Planned removal: v3.0.0

### Fixed

- **Python bindings: Added `SnapshotFromDatasetResult` class**
  - Complete type stub in `.pyi` file with docstrings
  - Properties: `id` (SnapshotID), `task_id` (TaskID | None)

### Migration Guide: Token Storage API

The new builder-style API for Client configuration provides better platform
portability and cleaner code. The old constructor parameters still work but
emit deprecation warnings.

**Python Migration:**

```python
# OLD: Constructor parameters (deprecated, emits DeprecationWarning)
client = Client(server="test")
client = Client(username="user", password="pass", server="test")
client = Client(token="eyJ...", use_token_file=False)

# NEW: Builder methods (recommended)
client = Client().with_server("test")
client = Client().with_server("test").with_login("user", "pass")
client = Client().with_memory_storage().with_token("eyJ...")

# Custom storage for mobile platforms
class KeychainStorage:
    def store(self, token): ...
    def load(self): return self._token
    def clear(self): ...

client = Client().with_storage(KeychainStorage()).with_server("test")
```

**Rust Migration:**

```rust
// OLD: Direct token file handling
let client = Client::new()?;
client.login("user", "pass").await?;

// NEW: Builder pattern with explicit storage
let client = Client::new()?
    .with_server("test")?
    .with_login("user", "pass")
    .await?;

// Custom storage (implement TokenStorage trait)
let storage = Arc::new(MySecureStorage::new());
let client = Client::new()?
    .with_storage(storage)
    .with_server("test")?;
```

### Migration Guide: Ergonomic Python API

Objects obtained from `Client` methods now store an internal client reference,
enabling cleaner method calls without passing `client` explicitly. The old API
with `client` parameter is deprecated but still works.

**Before (deprecated):**

```python
# OLD: Passing client to every method (emits DeprecationWarning)
project = client.project("p-123")
datasets = project.datasets(client)

dataset = client.dataset("ds-123")
labels = dataset.labels(client)
dataset.add_label(client, "person")

session = client.training_session("t-456")
session.upload(client, files)
session.set_metrics(client, {"accuracy": 0.95})
```

**After (recommended):**

```python
# NEW: Clean API - objects store client reference internally
project = client.project("p-123")
datasets = project.datasets()          # No client needed!

dataset = client.dataset("ds-123")
labels = dataset.labels()
dataset.add_label("person")            # Clean and simple

session = client.training_session("t-456")
session.upload(files)                  # Intuitive
session.set_metrics({"accuracy": 0.95})

# Alternative: Use Client methods directly (also valid)
labels = client.labels(dataset.id)
client.add_label(dataset.id, "person")
```

**Rust users:** Use `client.method(id)` pattern instead of `dataset.method(&client)`:

```rust
// Deprecated (emits compile warning)
let labels = dataset.labels(&client).await?;

// Recommended
let labels = client.labels(dataset.id()).await?;
```

**Why this change?**

1. **Pythonic**: Objects that can perform operations should do so directly
2. **Ergonomic**: Less boilerplate, cleaner code
3. **Consistent**: Rust keeps explicit `client` passing (idiomatic), Python gets OOP style

## [2.5.2] - 2025-12-01

### Fixed

- **Release workflow SBOM generation reliability**
  - SBOM workflow (`sbom.yml`) now triggers on version tags in addition to main branch pushes
  - Release workflow waits for SBOM workflow to complete before downloading artifact
  - Downloads SBOM from exact tag commit SHA ensuring release integrity
  - Removes scancode-toolkit dependency from release workflow (uses pre-built artifact)
  - Uses `lewagon/wait-on-check-action` to synchronize workflow execution

## [2.5.1] - 2025-11-29

### Fixed

- **Improved search result ordering for name-filtered API queries**
  - All list APIs that filter by name now return results sorted by match quality
  - Exact matches (case-sensitive) appear first, followed by case-insensitive exact matches
  - Shorter names (more specific matches) are prioritized over longer names
  - Affects: `projects()`, `datasets()`, `snapshots()`, `experiments()`, `training_sessions()`, and `tasks()`
  - Example: Searching for "Deer" now returns "Deer" before "Deer Roundtrip 20251129"
  - Resolves test flakiness caused by stale datasets matching search patterns

- **Documentation clarification for flattened dataset downloads**
  - Clarified behavior of automatic filename prefixing in `flatten` mode
  - Improved documentation for `Client::download_dataset()` Rust API
  - Updated Python type hints for `download_dataset()` method

## [2.5.0] - 2025-11-27

### Added

- **Test coverage for examples/download.py**
  - Added `test/test_examples.py` with integration test for download example
  - Refactored `download.py` to export `download_dataset_yolo()` function for testability
  - Example now properly covered by slipcover during CI/CD test runs
  - Improves overall test coverage metrics for SonarCloud quality gate
- **Download dataset with flattened directory structure (`--flatten` option)**
  - New `--flatten` flag for `download-dataset` CLI command to download all files into a single directory
  - Smart filename prefixing: automatically adds `{sequence_name}_{frame}_` prefix to avoid conflicts
  - Only prefixes files when necessary (checks if sequence prefix already exists)
  - Python API: `client.download_dataset(..., flatten=False)` parameter (non-breaking, defaults to False)
  - Helper function `Client::build_filename()` for intelligent prefix handling
  - Comprehensive documentation in CLI.md with directory structure examples

### Breaking Changes

- **BREAKING**: Rust API: Added `flatten: bool` parameter to `Client::download_dataset()`. This changes the function signature and will break existing Rust client code that does not specify the new parameter.
- **Upload dataset with automatic flattened structure detection**
  - `upload-dataset` now automatically detects both nested and flattened directory structures
  - Enhanced `parse_annotations_from_arrow()` to work with both organizational patterns
  - Enhanced `extract_sequence_name()` to parse sequence info from filename prefixes (flattened) or subdirectories (nested)
  - Recursive directory walking in `build_image_index()` handles both structures transparently
  - Arrow file metadata (`name` and `frame` columns) is authoritative source for sequence information
  - No manual configuration needed - works automatically for both upload and download
- **DATASET_FORMAT.md enhancements**
  - Documented nested vs. flattened directory structure patterns
  - Added client implementation guidelines for upload/download operations
  - Included file naming conventions for both organizational patterns
  - Added examples showing directory structure transformations

### Fixed

- **Graceful handling of corrupted or expired authentication tokens**
  - `with_token_path()` now catches token validation errors and automatically removes corrupted token files
  - CLI displays helpful error message when token renewal fails, directing users to login again
  - Invalid tokens are cleaned up automatically, preventing "stuck" authentication states
  - Users can now successfully run `login` or `logout` commands even with corrupted token files

## [2.4.3] - 2025-11-18

### Added

- **Python bindings: Pythonic dict/list-like API for `Parameter` class**
  - `.get(key, default=None)`: Dict-like method for Object parameters (recommended API)
  - `.keys()`, `.values()`, `.items()`: Dict-like iteration methods for Object parameters

### Changed

- **Python bindings: `__str__()` for String parameters now returns plain string values**
  - `str(Parameter.string("hello"))` now returns `"hello"` instead of `"String(hello)"`
  - `__repr__()` still returns descriptive format `"String(hello)"` for debugging
  - Eliminates need for manual string parsing: `modelname.removeprefix("String(").removesuffix(")")`
- **Reduced log verbosity for retry configuration**
  - Retry configuration details now logged at `debug` level instead of `info`
  - Eliminates unnecessary INFO messages during normal operation

### Notes

- **Python bindings: Parameter API limitations due to PyO3**
  - Bracket indexing (`param["key"]` or `param[0]`) is not supported directly on Parameter objects
  - `len()` and `in` operators not supported directly on Parameter objects
  - **Workarounds**: Use `.get(key)` for Objects, `.as_array()` for Arrays, `len(param.keys())` for length
  - This is a PyO3 framework limitation with enum variants wrapping collections
  - The `.get()` API is Pythonic and widely used (e.g., `os.environ.get('KEY')`)
- **Python bindings: Pre-existing conversion methods work with new API**
  - `.as_array()`: Convert Array parameters to native Python lists (enables indexing `arr[0]`)
  - `.as_object()`: Convert Object parameters to native Python dicts (enables indexing `obj["key"]`)
  - These methods existed before this release and complement the new `.get()` API

## [2.4.2] - 2025-11-17

### Added

- **URL-based retry classification** for intelligent error handling
  - Classifies requests into two categories: StudioApi vs FileIO
  - **StudioApi** (`*.edgefirst.studio/api`): Fast-fail on auth errors (401/403), retry server errors
  - **FileIO** (S3, CloudFront): Aggressive retry on all transient errors (408, 409, 423, 429, 5xx)
  - Optimized for high-concurrency file operations (100+ parallel S3 uploads/downloads)
  - Prevents unnecessary retries on authentication failures while maximizing robustness for file transfers
  - See `crates/edgefirst-client/src/retry.rs` for detailed documentation

### Fixed

- **JWT token parsing now correctly extracts server name from `server` field instead of `database` field**
  - Fixes authentication failures when using tokens from SaaS server
  - `Client::with_token()` now properly identifies target EdgeFirst Studio instance
  - Critical fix for token-based authentication across all server environments
- Retry mechanism now functions correctly for all HTTP requests
  - Removed per-request timeout override that was preventing reqwest retry policy from activating
  - Reduced default timeout from 120s to 30s for faster failure detection (configurable via `EDGEFIRST_TIMEOUT`)
  - Reduced default retries from 5 to 3 for faster test execution (configurable via `EDGEFIRST_MAX_RETRIES`)
  - Improved retry classification: connection errors and timeouts now properly trigger retries
  - Enhanced logging: retry configuration now displays at client initialization
- Internal: Marked `test_dataset_roundtrip` as `#[ignore]` - requires `EDGEFIRST_TIMEOUT=120` due to 1600+ sample upload
- Internal: Added `Sleep` command for diagnostic testing (not for production use)

### Changed

- HTTP timeout defaults changed to improve test performance
  - Default timeout: 120s → 30s (override with `EDGEFIRST_TIMEOUT=<seconds>`)
  - Default max retries: 5 → 3 (override with `EDGEFIRST_MAX_RETRIES=<count>`)
  - Worst-case timeout: 600s → 90s (30s × 3 retries)
  - **For bulk file operations**: Set `EDGEFIRST_MAX_RETRIES=10` for better S3 resilience
  - For bulk operations with large datasets, set `EDGEFIRST_TIMEOUT=120` before running tests

## [2.4.1] - 2025-11-06

### Fixed

- Internal: CLI tests now run serially to prevent concurrent Studio server access issues
  - Added `#[serial]` attribute to `test_download_annotations`, `test_download_artifact`, and `test_upload_artifact`
  - Prevents race conditions and server overload during integration testing
- Internal: GitHub Actions workflow fixes for improved CI/CD reliability
  - Updated GitHub Actions workflows for improved reliability
  - Added comprehensive trace-level logging to retry mechanisms in client.rs
  - Enhanced download() with URL tracking, attempt counters, and error classification
  - Enhanced try_rpc_request() with method name logging, socket error details, and HTTP response capture
  - Added error type classification (is_timeout, is_connect, is_request)

### Changed

- Internal: Updated GitHub Actions image references for CI/CD pipeline

## [2.4.0] - 2025-11-06

### Fixed

- Annotation object tracking IDs now correctly preserved through upload/download cycle
  - Fixed `Annotation.object_id` field serialization: now sends `object_reference` (server consumes and responds with this field name)
  - Added `object_id` as alias for forward compatibility
- Sample group assignments now correctly preserved through upload/download cycle
  - Fixed `Sample` struct serialization: now sends `group` field (was incorrectly sending `group_name`)
  - Server expects `group` for uploads, returns `group_name` in queries - client now handles both correctly
  - Workaround for server bug: batching logic groups by (sequence_uuid, group) tuple to prevent server from assigning all samples in batch to first sample's group
  - Test comparison now uses (name, frame) tuple as sample key (previously used only name, causing false mismatches)
- DataFrame frame column now correctly uses integer type (u32) instead of string
  - `extract_annotation_name()` and `extract_annotation_name_from_sample()` now parse frame numbers from image_name and return `Option<u32>`
  - Server's frame_number is now preferred when available; filename parsing used as fallback for legacy data
  - Reduces Arrow file size by ~5-10% (integers more efficient than strings)

### Added

- Mask polygon conversion helpers for public API
  - Added `unflatten_polygon_coordinates()` function: reconstructs nested polygon structure from flat coordinates with NaN separators
  - Enables CLI to properly convert Arrow file mask data back to Studio's expected nested format during upload
  - Public API available for applications that need to parse EdgeFirst Arrow files
- Comprehensive `DATASET_FORMAT.md` specification (v2.1.0)
  - Consolidated all dataset format documentation into single comprehensive document
  - Added 5 Mermaid diagrams for visual clarity (dataset architecture, format relationships, coordinate systems, format deviations, conversion flow)
  - Documented JSON vs DataFrame format differences explicitly (Box2D: left/top vs cx/cy, Mask: nested lists vs NaN-separated flat lists, Sample metadata: JSON-only)
  - Clarified Box2D coordinate system: JSON uses legacy Studio API format (left/top), DataFrame uses ML-standard center-point format (YOLO)
  - Enhanced mask format documentation: JSON stores nested polygon lists, DataFrame uses flattened coordinates with NaN separators (Polars limitation)
  - Documented sample metadata fields (width, height, GPS, IMU, degradation) as JSON-only (not in DataFrame)
  - Complete directory structure examples for sequence-based, image-based, and mixed datasets
  - Sensor data formats: Camera (JPEG/PNG with EXIF), Radar (PCD + data cube PNG), LiDAR (PCD)
  - Conversion guidelines with code examples for bidirectional JSON ↔ DataFrame transformation
  - Best practices for format selection, dataset organization, and annotation quality
- `AGENTS.md`: Standardized AI coding agent instructions following agents.md specification
  - Project conventions, build commands, and pre-commit requirements
  - Succinct format optimized for AI assistants (GitHub Copilot, Cursor, Aider, etc.)
  - Referenced in README.md and CONTRIBUTING.md for discoverability
- Python bindings: `Parameter` class now implements Python magic methods for type conversions
  - `__int__()`: Convert Integer, Real, Boolean to Python int
  - `__float__()`: Convert Integer, Real, Boolean to Python float
  - `__bool__()`: Convert all Parameter types to Python bool
  - `__str__()` and `__repr__()`: String representations
  - `__eq__()`: Equality comparison with epsilon tolerance (1e-9) for numeric types
  - Enables natural Python usage: `float(param)`, `int(param)`, `param == 0.75`
- New DataFrame API: `samples_dataframe()` function with complete 2025.10 schema support
  - 13-column DataFrame (name, frame, object_reference, label, label_index, group, mask, box2d, box3d, size, location, pose, degradation)
  - Takes `&[Sample]` input for access to all sample metadata (GPS, IMU, degradation)
  - Optional columns populated from sample sensor data when available
  - Rust: `edgefirst_client::samples_dataframe(&[Sample]) -> Result<DataFrame, Error>`
  - Python: `Client.samples_dataframe(dataset_id, annotation_set_id, groups, annotation_types, progress) -> DataFrame`
  - CLI: `download` command now generates 13-column Arrow files automatically
- Sample struct: Added `degradation: Option<String>` field for image quality metadata

### Changed

- Documentation consolidation: Removed redundant files
  - Removed: `JSON_FORMAT_SPECIFICATION.md`, `DATASET_STRUCTURE.md`, `DATASET_DOCS_REVIEW.md`, `JSON_NESTED_ANALYSIS.md`, `JSON_OPTIONAL_FIELDS.md`, `FIELD_RENAMING_SUMMARY.md`
  - All content merged into comprehensive `DATASET_FORMAT.md`
- CLI: Refactored Arrow annotation parsing to eliminate type complexity warning
  - `parse_annotations_from_arrow` now returns `Vec<Sample>` directly instead of intermediate HashMap
  - Merged `build_samples_from_map` logic into single function for cleaner architecture
  - Added 9 comprehensive test cases covering all code paths and edge cases
- DataFrame column names: Fixed incorrect naming to match 2025.10 specification
  - "label_name" → "label" (categorical annotation class name)
  - "group_name" → "group" (categorical dataset split: train/val/test)
  - Affects `annotations_dataframe()` (deprecated) for backward compatibility

### Deprecated

- `annotations_dataframe()` function - use `samples_dataframe()` instead
  - Rust: `edgefirst_client::annotations_dataframe(&[Annotation])`
  - Python: `Client.annotations_dataframe(annotation_set_id, groups, annotation_types, progress)`
  - Reason: Cannot access sample metadata (width, height, GPS, IMU, degradation) from Annotation struct
  - Migration: Use `samples_dataframe()` with same parameters plus `dataset_id`
  - Removal: Planned for v1.0.0 (several minor versions away)
  - Still works: No breaking changes, will emit deprecation warnings

### Migration Guide

#### Rust API

```rust
// OLD (deprecated):
let annotations = client.annotations(annotation_set_id, &groups, &types, Some(tx)).await?;
let df = edgefirst_client::annotations_dataframe(&annotations)?;

// NEW:
let annotation_set = client.annotation_set(annotation_set_id).await?;
let dataset_id = annotation_set.dataset_id();
let df = client.samples_dataframe(dataset_id, Some(annotation_set_id), &groups, &types, Some(tx)).await?;
```

#### Python API

```python
# OLD (deprecated):
df = client.annotations_dataframe(annotation_set_id, ["train"], [], None)

# NEW:
df = client.samples_dataframe(dataset_id, annotation_set_id, ["train"], [], None)
```

#### CLI (Automatic)

The CLI `download` command automatically uses the new API - no user changes required.

#### DataFrame Schema Changes

- Column count: 9 columns → 13 columns
- New optional columns: `size` (Array<UInt32, 2>), `location` (Array<Float32, 2>), `pose` (Array<Float32, 3>), `degradation` (String)
- Column names: `label_name` → `label`, `group_name` → `group`
- Existing columns unchanged: name, frame, object_reference, label_index, mask, box2d, box3d

### Changed

- **BREAKING**: `annotations_dataframe()` now returns `Result<DataFrame, Error>` instead of `DataFrame`
  - Polars operations (casting, DataFrame construction) now properly propagate errors
  - Callers must handle the Result with `?` or `.unwrap()` / `.expect()`
  - Improves robustness by eliminating panics in dataframe construction

### Deprecated

- Python bindings: All `.uid` properties are now deprecated
  - Affected classes: Project, Dataset, AnnotationSet, Experiment, TrainingSession, ValidationSession, Task, TaskInfo, Sample
  - Emits `DeprecationWarning` when accessed: "X.uid is deprecated and will be removed in a future version. Use str(X.id) instead."
  - Migration path: Replace `obj.uid` with `str(obj.id)`
  - Backward compatible: Properties still functional but will be removed in next major version

### Fixed

- Rust client: Updated samples.populate2 annotation serialization to match server schema
  - Emits annotations as a flat array with nested `box2d`/`box3d` geometry objects
  - Segmentation masks serialize as polygon arrays (`"mask": [[[x, y], ...]]`)
  - Backwards-compatible deserialization still accepts legacy map payloads
- Eliminated all `unwrap()` calls from library code (client.rs, dataset.rs, error.rs)
  - Download functions: Fixed file path and content-length handling
  - Multipart uploads: Fixed part key validation and ETag parsing
  - Dataset operations: Fixed file type and path parsing
  - All potential panic points now return proper errors
- Added `InvalidEtag` error variant for HTTP response validation
- Added `PolarsError` error variant (feature-gated) for dataframe operations
- Python tests: Float equality comparisons now use epsilon tolerance (fixes python:S1244)

## [2.3.1] - 2025-10-24

### Added

- `Sample` accessor functions for all fields in Rust API
  - `uuid()`, `sequence_uuid()`, `sequence_description()`, `frame_number()`
  - `image_name()`, `image_url()`, `width()`, `height()`, `date()`, `source()`
  - `location()`, `files()` - providing complete access to sample metadata
- Python bindings for all new `Sample` accessor properties
  - Complete property exposure matching Rust API
  - Setter methods: `set_group()`, `set_sequence_name()`, `set_frame_number()` for mutable fields
  - Updated type stubs in `edgefirst_client.pyi` with documentation
- `Client::create_dataset()` and `Client::delete_dataset()` methods in Rust API
  - Create new datasets with optional descriptions
  - Delete datasets by marking them as deleted
  - Python bindings with `description` defaulting to `None`
- `Client::create_annotation_set()` and `Client::delete_annotation_set()` methods in Rust API
  - Create new annotation sets for datasets with optional descriptions
  - Delete annotation sets by marking them as deleted
  - Python bindings with `description` defaulting to `None`
- CLI commands for dataset and annotation set management
  - `create-dataset` - Create new dataset in a project
  - `delete-dataset` - Delete dataset by ID
  - `create-annotation-set` - Create new annotation set for a dataset
  - `delete-annotation-set` - Delete annotation set by ID
- Comprehensive round-trip tests for dataset integrity verification
  - `test_deer_dataset_roundtrip()` in Rust library verifies download→upload data integrity
  - Equivalent Python test verifies byte-level image matching and annotation preservation
  - Tests create temporary datasets and annotation sets, then clean up after completion
  - Tests use random dataset names to prevent parallel execution conflicts
- CLI integration test for complete dataset and annotation set CRUD workflow
  - `test_dataset_crud()` - Comprehensive test covering create dataset → create annotation set → delete annotation set → delete dataset
  - Follows the complete lifecycle workflow with proper cleanup
  - Gracefully handles server API limitations (annotation set deletion not yet supported)
  - Uses `#[serial]` attribute to prevent race conditions
  - Uses timestamp-based unique names to avoid conflicts

### Changed

- `test_populate_samples` now creates and cleans up temporary datasets and annotation sets
  - Creates test dataset with random suffix to avoid conflicts
  - Creates annotation set for the new dataset
  - Uploads samples to new dataset instead of reusing existing dataset
  - Automatically deletes test dataset after verification
  - Both Rust and Python tests use this improved pattern
- `test_deer_dataset_roundtrip` now creates and cleans up temporary datasets
  - Creates test dataset with random suffix to avoid conflicts
  - Creates annotation set for the new dataset
  - Uploads subset of Deer dataset samples to new dataset
  - Verifies byte-level image matching and annotation preservation
  - Automatically deletes test dataset after verification
  - Both Rust and Python tests use this improved pattern

### Fixed

- `test_labels` test now uses random label names to avoid conflicts with parallel test execution
  - Previously tried to delete all labels which caused race conditions
  - Now creates/verifies/deletes a uniquely named test label

## [2.3.0] - 2025-10-23

### Added

- `Client::populate_samples()` method for importing samples with annotations
  - Automatically uploads local files to S3 using presigned URLs
  - Auto-generates UUIDs for samples if not provided (uuid crate v1.11.0)
  - Auto-extracts image dimensions using imagesize crate v0.13.0
  - Supports Box2d annotations with normalized coordinates (0.0-1.0 range)
  - Returns sample UUIDs and upload URLs for tracking
  - **Progress tracking**: Optional callback reports CUR/TOTAL as samples are uploaded
  - Parallel uploads with semaphore limiting (MAX_TASKS=32 concurrent uploads)
- Example `populate_with_circle.rs` demonstrating sample import with annotations
- **Python bindings** for `populate_samples()` API
  - `Client.populate_samples()` method with progress callback support
  - `Sample` and `Annotation` constructors for creating samples from Python
  - `SampleFile` class for specifying file types and paths
  - `SamplesPopulateResult` and `PresignedUrl` classes for tracking uploads
  - Setter methods: `Sample.set_image_name()`, `Sample.add_file()`, `Sample.add_annotation()`
  - Setter methods: `Annotation.set_label()`, `Annotation.set_object_id()`, `Annotation.set_box2d()`, etc.
  - Complete type stubs in `edgefirst_client.pyi` with documentation
  - Python test `test_populate_samples()` with 640x480 PNG and circle annotation
- **CLI `upload-dataset` command** for importing samples from EdgeFirst Dataset Format (Arrow)
  - **Flexible parameters**: All parameters except dataset ID are optional (must provide at least one of `--annotations` or `--images`)
  - **Auto-discovery**: Automatically finds images in folder/ZIP named after Arrow file or "dataset" if `--images` not specified
  - **Images-only mode**: Upload images without annotations by omitting `--annotations` and `--annotation-set-id`
  - **Warning system**: Warns if annotations provided without annotation_set_id (annotations will be skipped)
  - **Automatic batching**: Handles datasets larger than 500 samples by automatically batching uploads
  - Reads Arrow file with annotations following EdgeFirst Dataset Format schema
  - Handles samples without annotations (rows with name/group but null geometries)
  - Supports multiple annotations per sample (multiple rows with same name)
  - Supports multiple geometries per annotation (box2d/box3d/mask in same row)
  - Auto-generates object_id UUID when multiple geometries on same row without object_id
  - Progress bar with ETA for upload tracking
  - **Tested with 1646-sample Deer dataset** across all workflow modes

### Changed

- **BREAKING**: Simplified `Sample` and `Annotation` field types for better ergonomics
  - `Sample.files` changed from `Option<Vec<SampleFile>>` to `Vec<SampleFile>`
  - `Sample.annotations` changed from `Option<Vec<Annotation>>` to `Vec<Annotation>`
  - Empty vectors now use `#[serde(default, skip_serializing_if = "Vec::is_empty")]`
  - Eliminates verbose `Some(vec![...])` wrapping in user code
- Applied consistent Vec<T> serialization pattern across codebase
  - Added `skip_serializing_if = "Vec::is_empty"` to `SnapshotRestore.topics` and `.autolabel`
  - Added `skip_serializing_if = "Vec::is_empty"` to `TaskStages.stages`
  - Query parameters remain as `Option<Vec<T>>` where None vs Some([]) have different semantics
- Improved test coverage with comprehensive `test_populate_samples`
  - Generates 640x480 test image with red circle and bounding box annotation
  - Verifies byte-for-byte image upload/download matching
  - Uses image_name-based sample lookup (server doesn't return UUIDs)
  - Documents server limitations (width/height not returned in samples.list)

### Fixed

- Corrected field serialization names to match EdgeFirst Studio API
  - `Sample.location` now serializes as `"sensors"` (GPS/IMU data)
  - `Annotation.object_id` now serializes as `"object_reference"`
  - `Annotation.label` now serializes as `"label_name"`
  - Fields can still be deserialized from original names for backward compatibility
- Added GLIBC verification steps to CI/CD workflows to ensure manylinux2014 compatibility
  - Verifies CLI binaries require max GLIBC_2.17 after cargo zigbuild
  - Verifies Python extension modules (.so files) in wheels meet GLIBC requirements
  - Verifies bundled CLI binaries before packaging into Python wheels
  - Build fails with clear error if any binary violates manylinux2014 requirements
- Updated dependencies

### Added

- Automatic file upload in `populate_samples()` - detects local files and uploads to presigned S3 URLs
- Automatic UUID generation for samples in `populate_samples()` using UUIDv4
- Example `populate_with_circle.rs` demonstrating bbox annotations with auto-generated image and UUID
- Example `populate_with_annotations.rs` demonstrating location (sensors) usage with populate API
- Added `cargo-license` tool to Docker build image
- Auto-generate SBOM (Software Bill of Materials) in CycloneDX format listing all third-party dependencies and their licenses
- Added `uuid` crate dependency (v1.11.0) with v4 and serde features

### Changed (License)

- Updated project license to Apache-2.0

---

## [2.1.0] - 2025-10-08

### Added

- Comprehensive API documentation throughout the codebase
- CLI testing support with unit tests
- Python coverage reporting (coverage.xml)
- Coverage reporting integration in CI/CD pipelines

### Changed

- Replaced generic `ID` type with strongly typed ID classes for better type safety
- Removed `server()` API; replaced with `url()` function that doesn't require a valid token
- `client::with_token` now returns self instead of error when given an empty token
- Reorganized CI/CD parallel builds based on dependencies
- Moved Python examples to dedicated examples folder

### Fixed

- Handle missing `project_id` in `TaskInfo`
- Correctly handle `STUDIO_USERNAME`/`STUDIO_PASSWORD` or `STUDIO_TOKEN` from CLI
- Updated tests to use `client.url` instead of `client.server`

---

## [2.0.8] - 2025-09-30

### Fixed

- The `annotations` function now returns empty annotations for images containing no annotations (instead of error)

### Changed

- Clippy fixes and code quality improvements
- Added `.gitignore` rule for HTML files generated by code coverage tools

---

## [2.0.7] - 2025-09-24

### Added

- Extended task filtering capabilities
- Improved `Box3d` API consistency

---

## [2.0.6] - 2025-09-23

### Added

- Label index support
- Updated dependencies

---

## [2.0.5] - 2025-09-23

### Changed

- Dependency updates

---

## [2.0.4] - 2025-09-18

### Changed

- Cleaned up logging output
- Enabled automatic token renewal when using the CLI

### Updated

- Rust toolchain updated to 1.89.0

---

## [2.0.3] - 2025-09-10

### Fixed

- Corrected `edgefirst_client.data` location to be under `crates/edgefirst-client-py`

---

## [2.0.2] - 2025-09-10

### Fixed

- Arrow dataframes corrected to use YOLO box2d format (center coordinates) by default
- Fixed splitting name and frame for arrow dataframe export

---

## [2.0.1] - 2025-09-09

### Changed

- Renamed binary to `edgefirst-client`

### Fixed

- Fixed ID usage in downloads
- Renamed `validation_session_id` parameter to `session_id`

---

## [2.0.0] - 2025-09-09

### Breaking Changes

- Major refactoring of authentication mechanism:
  - Rust client now uses factory-like pattern with `with_token()`, `with_server()`, `with_login()` extensions
  - Base `new()` method is now barebones; authentication methods add fields to Client
  - Python parameter ordering adjusted
  - Added parameter to disable loading tokens from disk
- Introduced strongly-typed `ID` type for object identifiers (replacing generic strings)
- `TrainerSession` renamed to `TrainingSession`
- Major Python client interface refactoring

### Added

- COCO label index/name support with tests
- Derive traits for `Label` type
- File upload and download APIs for sessions
- Metrics API for `TrainingSession` and `ValidationSession`
- Validation session support
- Task API support with filtering
- Label management support for datasets (CLI and API)
- Annotations and annotations_dataframe methods to Python client
- `Project` and `Dataset` Python classes with full method implementations
- Upload and download checkpoint functionality
- Upload artifact with automatic server path configuration
- Token parsing and renewal functions
- Organization query support
- Model parameters for `TrainingSession`
- Nested parameters support in `ValidationSession`

### Changed

- Refactored `download_artifact` API to allow default parameters for local path
- Updated `set_stages` API to use array of tuples instead of HashMap (preserves ordering)
- Workspace restructured with split crates
- Save images with correct extension for given image file format

### Fixed

- Login function now uses `rpc_without_auth`
- Python tests now passing

---

## [1.3.6] - 2025-05-28

### Added

- Default Python parameters for `restore_snapshot_sync` API

---

## [1.3.5] - 2025-05-28

### Fixed

- Raise error from `upload_multipart` instead of unwrapping on progress feedback

---

## [1.3.4] - 2025-05-02

### Fixed

- Fixed issue with `annotations_sync` function from Python

---

## [1.3.3] - 2025-04-30

### Added

- Progress feedback to annotations download (improves UX for slow operations)

### Changed

- Updated Cargo dependencies
- Added `.gitignore` rule for `*.arrow` files

### Fixed

- Fixed annotations feedback progress when multiple annotation types are requested

---

## [1.3.1] - 2025-04-16

### Fixed

- When combining annotations, use `object_id+image_id` as the key to ensure uniqueness across frames

### Changed

- Use `*.edgefirst.studio` URL instead of `*.dveml.com`

---

## [1.3.0] - 2025-04-10

- The annotations function will provide box2d using center-points (yolo format)
  - Studio uses top-left (coco format) internally but we document center-points.
- The annotations_list function is now private.
- Trainer renamed to Experiement to match the EdgeFirst Studio terminology in the UI.
  - Previously Trainer was used which is the terminology used by the REST API.
  - Functions `trainers`, `trainer`, `find_trainers` renamed to `experiements`, `experiment`, `find_experiments`.
- The `find_item` functions have been renamed `find_items` to emphasize that multiple matches can be returned.
- Functions returning objects instead of object_id have been added throughout the API.
  - For example Experiment can return the parent Project directly instead of project_id.
  - As well Experiement can return the list of TrainingSessions directly instead of having to use the Experiement ID when calling the `Client::training_sessions`.
- TrainingDataset has been renamed DatasetParams and the `TrainingSession::dataset()` renamed `TrainingSession::dataset_params()`.
