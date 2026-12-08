---
title: EDGEFIRST-CLIENT
section: 1
header: EdgeFirst Client Manual
footer: edgefirst-client 2.22.0
date: 2026-11-24
---

# NAME

edgefirst-client - Command-line interface for EdgeFirst Studio MLOps platform

# SYNOPSIS

**edgefirst-client** [*OPTIONS*] *COMMAND*

# DESCRIPTION

**edgefirst-client** is a command-line tool for interacting with EdgeFirst Studio, an MLOps platform for 3D/4D spatial perception AI. It provides comprehensive dataset management, training workflow orchestration, and artifact handling capabilities.

Install the CLI and Python API together with:

```bash
pip install edgefirst-client
```

This places both the **edgefirst-client** executable and the **edgefirst_client** Python module on your PATH (inside a virtual environment, use `python -m venv .venv` first). See [examples/README.md](examples/README.md) for tutorials.

The client supports various authentication methods including environment variables, configuration files, and command-line options. Authentication tokens are cached in the OS-specific configuration directory for persistent sessions.

# GLOBAL OPTIONS

**\--server** *SERVER*
:   EdgeFirst Studio server name. Maps to `https://{SERVER}.edgefirst.studio`, except "saas" or empty which maps to `https://edgefirst.studio`. Can be set via **STUDIO_SERVER** environment variable.

    **Server Selection Priority:**

    1. **Token's server** (highest) - JWT tokens encode their server. If you have a valid stored or provided token, its server is used regardless of **\--server**.
    2. **\--server** option - Used when logging in with username/password, or when no token is available. If a token exists with a different server, a warning is displayed.
    3. **Default "saas"** - If no token and no server specified, the production server is used.

**\--username** *USERNAME*
:   EdgeFirst Studio username for authentication. Can be set via **STUDIO_USERNAME** environment variable.

**\--password** *PASSWORD*
:   EdgeFirst Studio password for authentication. Can be set via **STUDIO_PASSWORD** environment variable.

**\--token** *TOKEN*
:   EdgeFirst Studio authentication token. Can be set via **STUDIO_TOKEN** environment variable. The server is extracted from the token and takes priority over **\--server**.

**\--token-path** *TOKEN_PATH*
:   Path to the token file, overriding the default platform-specific location. Useful for testing or running multiple instances with different tokens. Can be set via **STUDIO_TOKEN_PATH** environment variable.

**-v**, **\--verbose**
:   Increase logging verbosity. Repeatable: `-v` enables debug logging and `-vv` enables trace logging. Applies to all commands.

**\--trace-file** *TRACE_FILE*
:   Write trace output to a file. The format is determined by the extension: `.json` for Chrome JSON format (viewable in the Perfetto UI) or `.pftrace` for native Perfetto format. Requires a build with the `trace-file` feature. Can be set via **TRACE_FILE** environment variable.

**-h**, **\--help**
:   Print help information.

**-V**, **\--version**
:   Print version information.

# COMMANDS

## AUTHENTICATION

### server-version

Returns the EdgeFirst Studio server version and the client version. Does not require
authentication.

**edgefirst-client server-version**

Note: this command was named **version** prior to 2.12.0. That name now refers to the
dataset-versioning subcommand group (**tag**, **changelog**, **current**, **summary**;
**restore** lives under **version tag restore**) — see
[DATASET VERSIONING](#dataset-versioning).

### login

Login to the EdgeFirst Studio server. The authentication token is stored in the application configuration file for subsequent commands.

**edgefirst-client** [**\--server** *SERVER*] **login**

When **\--username** and **\--password** are omitted, the CLI prompts for them
interactively (recommended). Do not pass passwords on the command line.

Optional flags **\--username** and **\--password** exist for non-interactive
automation; prefer **STUDIO_TOKEN** or **STUDIO_USERNAME** / **STUDIO_PASSWORD**
environment variables for scripts instead.

Token storage locations:

- Linux: `~/.config/edgefirststudio/token`
- macOS: `~/Library/Application Support/ai.EdgeFirst.EdgeFirst-Studio/token`
- Windows: `%APPDATA%\EdgeFirst\EdgeFirst Studio\config\token`

After CLI login, Python code can reuse the cached token with a bare `Client()` call
(it loads the same `FileTokenStorage`-backed token automatically). See
[examples/01_authentication.py](examples/01_authentication.py). Passing credentials or
storage options as constructor keywords (`Client(username=..., password=...)`,
`Client(token=...)`, `Client(use_token_file=False)`) is the deprecated pre-2.6.0 style
and now emits a `DeprecationWarning`; prefer the builder pattern
(`Client().with_login(...)`, `Client().with_token(...)`,
`Client().with_memory_storage()`) for new code.

### logout

Logout by removing the authentication token from the application configuration file.

**edgefirst-client logout**

### token

Returns the EdgeFirst Studio authentication token for the provided username and password. This is typically stored in the **STUDIO_TOKEN** environment variable for subsequent commands to avoid re-entering credentials.

**edgefirst-client** **\--username** *USERNAME* **\--password** *PASSWORD* **token**

Example:

```bash
export STUDIO_TOKEN=$(edgefirst-client --username user --password pass token)
```

## ORGANIZATION

### organization

Show the authenticated user's organization information.

**edgefirst-client organization**

Displays organization name, ID, and other metadata.

## PROJECTS

### projects

List all projects available to the authenticated user.

**edgefirst-client projects** [**\--name** *NAME*]

**Options:**

**\--name** *NAME*
:   Filter projects by name (case-insensitive substring match).

### project

Retrieve detailed information for a specific project.

**edgefirst-client project** *PROJECT_ID*

**Arguments:**

*PROJECT_ID*
:   The unique identifier of the project.

## DATASETS

### datasets

List all datasets available to the authenticated user. If a project ID is provided, only datasets for that project are listed.

**edgefirst-client datasets** [*OPTIONS*] [*PROJECT_ID*]

**Arguments:**

*PROJECT_ID*
:   Optional project ID to filter datasets.

**Options:**

**-a**, **\--annotation-sets**
:   List available annotation sets for each dataset.

**-l**, **\--labels**
:   List available labels for each dataset.

**\--name** *NAME*
:   Filter datasets by name (case-insensitive substring match).

### dataset

Retrieve detailed information for a specific dataset.

**edgefirst-client dataset** [*OPTIONS*] *DATASET_ID*

**Arguments:**

*DATASET_ID*
:   The unique identifier of the dataset.

**Options:**

**-a**, **\--annotation-sets**
:   List available annotation sets for the dataset.

**-l**, **\--labels**
:   List available labels for the dataset.

**-g**, **\--groups**
:   List available groups (dataset splits, e.g. `train`/`val`) for the dataset.

**Example (public Coffee Cup dataset on SaaS):**

```bash
edgefirst-client dataset ds-145f --annotation-sets --labels --groups
```

See also [examples/02_explore_dataset.py](examples/02_explore_dataset.py).

### create-dataset

Create a new dataset in the specified project.

**edgefirst-client create-dataset** [**\--description** *DESCRIPTION*] *PROJECT_ID* *NAME*

**Arguments:**

*PROJECT_ID*
:   The project ID where the dataset will be created.

*NAME*
:   Name of the new dataset.

**Options:**

**\--description** *DESCRIPTION*
:   Optional description for the dataset.

**Example:**

```bash
edgefirst-client create-dataset 12345 "Training Data" \
    --description "Q4 2025 training dataset"
```

### delete-dataset

Delete a dataset by marking it as deleted.

**edgefirst-client delete-dataset** *DATASET_ID*

**Arguments:**

*DATASET_ID*
:   The unique identifier of the dataset to delete.

**Note:** This operation marks the dataset as deleted but may not immediately remove all associated data. Deletion is typically soft and may be reversible through the web interface.

## RECYCLE BIN

Deleted projects, datasets, annotation sets, experiments, training sessions and validation sessions stay in the recycle bin, where they still count against the organization's quota, until they are purged.

### recycle-bin

List the items in the recycle bin, most recently deleted first.

**edgefirst-client recycle-bin**

Each line shows the item ID, its name and when it was deleted:

```
[ds-1a] Deer copy (deleted 2026-10-02T08:00:00+00:00)
```

### purge-recycle-bin

Permanently delete items from the recycle bin, freeing the quota they use. This cannot be undone.

**edgefirst-client purge-recycle-bin** *ITEM_ID*...

**Arguments:**

*ITEM_ID*
:   One or more item IDs from `recycle-bin`, with their `p-`, `ds-`, `as-`, `exp-`, `t-` or `v-` prefix.

**Note:** Items must already be deleted, and you need write access to each one. If any item fails either check, nothing is purged.

## ANNOTATION SETS

### create-annotation-set

Create a new annotation set for the specified dataset.

**edgefirst-client create-annotation-set** [**\--description** *DESCRIPTION*] *DATASET_ID* *NAME*

**Arguments:**

*DATASET_ID*
:   The dataset ID where the annotation set will be created.

*NAME*
:   Name of the new annotation set.

**Options:**

**\--description** *DESCRIPTION*
:   Optional description for the annotation set.

**Example:**

```bash
edgefirst-client create-annotation-set 67890 "Manual Review" \
    --description "Human-verified annotations"
```

### delete-annotation-set

Delete an annotation set by marking it as deleted.

**edgefirst-client delete-annotation-set** *ANNOTATION_SET_ID*

**Arguments:**

*ANNOTATION_SET_ID*
:   The unique identifier of the annotation set to delete.

## DATASET OPERATIONS

### download-dataset

Download a dataset to the local filesystem from the EdgeFirst Studio server.

**edgefirst-client download-dataset** [*OPTIONS*] [*DATASET_ID*]

**Arguments:**

*DATASET_ID*
:   The unique identifier of the dataset to download. Optional when **\--list-types** is used.

**Options:**

**\--groups** *GROUPS*
:   Only fetch samples belonging to the provided dataset groups (comma-separated list).

**\--types** *TYPES*
:   Fetch specific data types for the dataset (comma-separated list). Default: **image**.
    Valid types: `image`, `lidar.pcd`, `lidar.png`, `lidar.jpg`, `radar.pcd`, `radar.png`, `all`. Use `all` to download every sensor type.

**\--output** *OUTPUT*
:   Output directory path. If not provided, downloads to the current working directory.

**\--flatten**
:   Download all files to the output directory without creating sequence subdirectories.
    Sequence frames are named `{sequence_name}_{frame}.{ext}` with or without this flag,
    so flattening only drops the sequence folder. A sequence sample without a frame number
    is prefixed with `{sequence_name}_`. Default: creates subdirectories for sequences.

**\--tag** *TAG*
:   Download files from the specified tagged version instead of the current HEAD state.
    The tag must exist for the dataset. When omitted, downloads the current live data.

**\--list-types**
:   List all valid sensor types and exit. *DATASET_ID* is not required when this flag is used.

**Example:**

```bash
# Download only images to specific directory
edgefirst-client download-dataset 12345 \
    --types image --output ./my-dataset

# Download multiple types with group filtering
edgefirst-client download-dataset 12345 \
    --types image,lidar --groups train,validation \
    --output /data/datasets/

# Download with flattened directory structure
# Sequence frames keep their sequence_name_frame file names, without folders
edgefirst-client download-dataset 12345 \
    --types image --output ./flat-dataset --flatten

# Download from a tagged version for reproducible training
edgefirst-client download-dataset 12345 \
    --tag v1.0 --types image --output ./versioned-data

# Public Coffee Cup dataset (SaaS)
edgefirst-client download-dataset ds-145f --groups val --types image \
    --output ./coffee_cup_images/
```

See [examples/05_download_dataset.py](examples/05_download_dataset.py).

**Directory Structure:**

By default, downloads are organized by sequence:

```
output/
├── sequence_A/
│   ├── sequence_A_001.camera.jpeg
│   └── sequence_A_002.camera.jpeg
└── sequence_B/
    ├── sequence_B_001.camera.jpeg
    └── sequence_B_002.camera.jpeg
```

With **\--flatten**, the same files are placed in the output root:

```
output/
├── sequence_A_001.camera.jpeg
├── sequence_A_002.camera.jpeg
├── sequence_B_001.camera.jpeg
└── sequence_B_002.camera.jpeg
```

### download-annotations

Download dataset annotations to a local file. This command accompanies **download-dataset** and is used to download the annotations rather than the dataset file samples (images, radar, lidar, etc.).

**edgefirst-client download-annotations** [*OPTIONS*] *ANNOTATION_SET_ID* *OUTPUT*

**Arguments:**

*ANNOTATION_SET_ID*
:   The unique identifier of the annotation set to download.

*OUTPUT*
:   Output file path. The format is determined by the file extension:
    - **.json** - COCO-style JSON format
    - **.arrow** - EdgeFirst Dataset Format (Apache Arrow)

**Options:**

**\--groups** *GROUPS*
:   Only fetch samples belonging to the provided dataset groups (comma-separated list).

**\--types** *TYPES*
:   Annotation types to download (comma-separated list). If omitted, all annotation
    types are downloaded. Supported types: box2d, box3d, polygon, raster. For backward
    compatibility `mask` and `seg` are accepted as aliases for `polygon` — note that
    `mask` therefore selects vector polygons, **not** raster masks; use `raster` for
    raster pixel masks. There is no `polyline` or `keypoint` annotation type; an
    unrecognized value is rejected with an error listing the accepted types.

**\--tag** *TAG*
:   Download annotations from the specified tagged version instead of the current HEAD state.
    The tag must exist for the annotation set's dataset.

**Example:**

```bash
# Download 2D bounding boxes as JSON
edgefirst-client download-annotations 54321 annotations.json \
    --types box2d

# Download all annotation types in Arrow format
edgefirst-client download-annotations 54321 annotations.arrow \
    --types box2d,box3d,mask --groups train

# Download annotations from a tagged version
edgefirst-client download-annotations 54321 annotations.arrow \
    --tag v1.0 --types box2d

# Coffee Cup public dataset (resolve annotation set ID from dataset command)
edgefirst-client download-annotations <as-id> coffee_cup.arrow --groups val
```

For Arrow format documentation, see: https://doc.edgefirst.ai/latest/datasets/format/

Python: load with `polars.read_ipc()` or `client.samples_dataframe()` — see [examples/04_polars_dataframe.py](examples/04_polars_dataframe.py).

### upload-dataset

Upload samples to a dataset from images and/or Arrow annotations file. Supports flexible workflows: images-only, annotations-only, or both.

**edgefirst-client upload-dataset** [*OPTIONS*] *DATASET_ID*

**Arguments:**

*DATASET_ID*
:   Dataset ID to upload samples to.

**Options:**

**\--annotations** *ANNOTATIONS*
:   Path to Arrow file with annotations (EdgeFirst Dataset Format). If omitted, only images will be uploaded.

**\--images** *IMAGES*
:   Path to folder or ZIP containing images. If omitted, auto-discovers based on Arrow filename or "dataset" convention.

**\--annotation-set-id** *ANNOTATION_SET_ID*
:   Annotation Set ID for the annotations. Required if Arrow file contains annotations.

**\--group** *NAME[=PERCENT]*
:   Target group and its share of the uploaded samples, repeatable, for example `--group train=70 --group val=20 --group test=10`. A name without a percentage takes 100%: `--group val` puts every uploaded sample in `val`. Without `--group`, each sample takes its group from the Arrow `group` column when the file has one. With `--group`, that column is ignored with a warning and each uploaded sample is assigned a group at random by these percentages before it is sent; samples already in the dataset are not changed. Random assignment keeps each sequence of the upload in one group, unless the upload has too few sequences to give every group with a percentage above 0 some samples, such as a single recording uploaded with `train`, `val` and `test` percentages: then its samples are assigned one by one, splitting sequences across groups, and a warning names those sequences. Frames added to a sequence the dataset already has are assigned on their own, so they may get a different group from that sequence's existing frames; a warning names those sequences. A sequence may hold samples of several groups: individual samples can be moved to any group with `set-group`, and `set-group --sequences` puts a whole sequence in one group. Percentages may add up to less than 100, leaving the rest of the uploaded samples ungrouped. A group that still receives no samples, because the upload holds fewer samples than groups, is named in a warning; the upload goes ahead.

**\--seed** *SEED*
:   Seed for a reproducible `--group` assignment: the same seed over the same samples gives the same groups. Without it a random seed is used and printed.

**Image Discovery (when \--images not provided):**

The tool automatically searches for images in the following order:

1. Folder named after Arrow file (e.g., `data/` for `data.arrow`)
2. Folder named `dataset/`
3. ZIP file with same basename (e.g., `data.zip` for `data.arrow`)
4. `dataset.zip`

**Examples:**

```bash
# Upload images only
edgefirst-client upload-dataset 12345 --images ./photos/

# Upload Arrow annotations with auto-discovered images
edgefirst-client upload-dataset 12345 \
    --annotations dataset.arrow \
    --annotation-set-id 54321

# Upload both with explicit paths
edgefirst-client upload-dataset 12345 \
    --annotations labels.arrow \
    --images ./images/ \
    --annotation-set-id 54321

# Upload images and assign them to train, val and test
edgefirst-client upload-dataset 12345 --images ./photos/ \
    --group train=70 --group val=20 --group test=10 --seed my-seed
```

**Note:** Uploads are batched (50 samples per batch, so a failed batch only requires
retrying 50 samples) with progress tracking. Batch concurrency defaults to 4 and is
configurable via **EDGEFIRST_UPLOAD_BATCHES**. Arrow files must conform to the
EdgeFirst Dataset Format.

**Note:** Within a dataset, a sequence is identified by its name. Frames whose sequence name the dataset already has are added to that sequence, even when they come from a different recording, so uploading a second dataset into one that has sequences of the same names merges them. Rename the incoming sequences, for example with a prefix for their source, to keep them apart. Each image name must be unique within its sequence: duplicates within one upload fail it, and an image whose name the sequence already has is skipped with a warning.

**Note:** EdgeFirst Studio does not store the `truncation`, `occlusion` and `tracking_id` columns from `upload-dataset`. Servers that hold them for an annotation return them through `samples.list`. `upload-dataset` sends them anyway and names the ones present in a warning. Studio does not store `category_frequency`, which is reported in a second warning. Keep the Arrow file as the source of truth for these columns.

**Note:** Annotations flagged `ignore` or `exclude` are dropped before upload and reported once as `⚠ Skipping N annotations flagged ignore/exclude: Studio does not support these flags yet`, since EdgeFirst Studio does not store these flags yet.

**Note:** EdgeFirst Studio stores segmentation only as polygons. Labelled 1-bit instance masks in the `mask` column (including offset tiles) are traced to polygons before upload and reported once as `⚠ N raster masks were converted to polygons for upload: ...`; the outlines approximate the masks. Unlabelled masks (semantic class-index maps) and masks of other bit depths are not uploaded and are reported in a second warning. The Arrow file keeps the original masks.

### update-dimensions

Backfill missing image width/height metadata for an existing dataset. Useful for datasets uploaded before the client started extracting image dimensions at upload time, or for samples where dimensions could not be determined.

**edgefirst-client update-dimensions** *DATASET_ID*

**Arguments:**

*DATASET_ID*
:   The unique identifier of the dataset to backfill. Accepts integer IDs or the **ds-xxx** form shown in the Web UI.

**Behavior:**

1. Fetches every sample in the dataset and filters to those missing **width** or **height**. If none are missing, the command prints `Updated dimensions for 0 samples` and exits successfully.
2. For each remaining sample, downloads the associated image, extracts the pixel dimensions locally, and queues a `(sample_id, width, height)` update. Samples that lack an image URL, return a non-success HTTP status (e.g. `404`, `500`), or cannot be parsed as a recognized image format are skipped silently — the command continues with the next sample.
3. Sends queued updates to the server in batches of **500** via the `samples.update_dimensions` JSON-RPC method.

**Progress output:**

Progress is reported on stdout in the form:

```text
[CURRENT/TOTAL] Computing dimensions
```

`TOTAL` is the count of samples missing dimensions (not the full dataset), and `CURRENT` advances once per sample processed (including skipped ones). A final summary line is printed when the operation completes:

```text
Updated dimensions for N samples
```

`N` is the count returned by the server — the number of samples actually updated, which may be less than `TOTAL` if some samples were skipped.

**Example:**

```bash
# Backfill dimensions for a legacy dataset
edgefirst-client update-dimensions 12345

# Using the ds- form
edgefirst-client update-dimensions ds-12345
```

**Notes:**

- This is a **one-time repair operation**. After it completes, the dataset's sample width/height columns are populated server-side and subsequent calls will report `Updated dimensions for 0 samples`.
- The operation downloads each image in serial, so runtime scales linearly with the number of samples missing dimensions and the size of those images. For very large datasets, run the command from a host with good bandwidth to the EdgeFirst Studio object store.
- Equivalent programmatic APIs:
  - **Rust:** `Client::backfill_sample_dimensions(dataset_id, progress)` (and `Client::update_sample_dimensions` for already-known dimensions).
  - **Python:** `client.backfill_sample_dimensions(dataset_id, progress=cb)`.

### delete-samples

Delete one or more samples (images) from a dataset.

**edgefirst-client delete-samples** *DATASET_ID* *SAMPLE_IDS*...

**Arguments:**

*DATASET_ID*
:   The unique identifier of the dataset the samples belong to.

*SAMPLE_IDS*
:   One or more sample (image) IDs to delete.

**Example:**

```bash
edgefirst-client delete-samples 12345 1001 1002
```

**Note:** Annotations belonging to the deleted samples are removed automatically by the server (cascade delete) — no separate step is needed. Deletion is asynchronous on the server: the command returns once the request is accepted, before the delete has actually completed, so samples may not disappear from subsequent queries immediately.

## DATASET GROUPS

Groups (commonly `train`, `val` and `test`) assign each sample of a dataset to a subset. Random splits keep each sequence in one group by default; individual samples can still be moved to any group. All six commands require Studio server v4.6.17 or later. Older servers report that `groups`, `split-groups` and `set-group` are not supported and need updating; `create-groups`, `rename-group` and `delete-group` fail with server-specific errors instead, and `delete-group` still deletes the group before reporting that the server cannot return the ungrouped count.

### groups

Show the ID of each group of a dataset and how many images and sequences it holds, plus the ungrouped and total image counts and the number of sequences whose images are spread over several groups. `rename-group` and `delete-group` take the group ID shown here.

**edgefirst-client groups** *DATASET_ID*

### create-groups

Create groups in a dataset. Groups that already exist are returned unchanged.

**edgefirst-client create-groups** *DATASET_ID* *NAMES*...

### rename-group

Rename a group. Group IDs are shown by the `groups` and `create-groups` commands.

**edgefirst-client rename-group** *GROUP_ID* *NAME*

### delete-group

Delete a group. Its images become ungrouped.

**edgefirst-client delete-group** *GROUP_ID*

### split-groups

Randomly split a dataset's samples into groups by percentage.

**edgefirst-client split-groups** [*OPTIONS*] *DATASET_ID* \--group *NAME[=PERCENT]*...

**Arguments:**

*DATASET_ID*
:   Dataset ID.

**Options:**

**\--group** *NAME[=PERCENT]*
:   Target group and its share, repeatable; a name without a percentage takes 100%. The percentages must not sum to more than 100, and at least one must be non-zero. When a split moves at least one image, every target group that does not exist is created, including a 0% target; a dry run, or a split that moves nothing, creates no group.

**\--from** *GROUPS*
:   Redistribute the samples of these existing groups (comma separated), plus the ungrouped samples.

**\--no-ungrouped**
:   Leave the ungrouped samples out of the split. Requires `--from`.

**\--all**
:   Split every sample in the dataset.

**\--seed** *SEED*
:   Seed for a reproducible split. The seed used is reported, and passing it back with the same scope reproduces the assignment.

**\--dry-run**
:   Report the result without changing any assignment.

**\--tag** *TAG*
:   Create a version tag with this name after a successful split. Cannot be combined with `--dry-run`.

By default only ungrouped samples are split.

**Examples:**

```bash
# Split the ungrouped samples 70/20/10
edgefirst-client split-groups ds-1a --group train=70 --group val=20 --group test=10

# Preview the result without changing anything
edgefirst-client split-groups ds-1a --group train=70 --group val=20 --group test=10 --dry-run

# Re-split train and val 80/20 (and any ungrouped samples), leaving test untouched
edgefirst-client split-groups ds-1a --from train,val --group train=80 --group val=20

# Reproduce a split exactly
edgefirst-client split-groups ds-1a --all --seed my-seed \
    --group train=70 --group val=20 --group test=10
```

### set-group

Assign samples or whole sequences to a group, or remove them from their group with `--none`.

**edgefirst-client set-group** [*OPTIONS*] *DATASET_ID* [*GROUP*]

**Arguments:**

*DATASET_ID*
:   Dataset ID.

*GROUP*
:   Group name, created if missing. Omit it when using `--none`.

**Options:**

**\--none**
:   Remove the selected samples from their group.

**\--samples** *SAMPLES*...
:   Sample IDs to assign.

**\--sequences** *SEQUENCES*...
:   Sequence UUIDs whose samples are all assigned.

**\--from-file** *FROM_FILE*
:   File with one sample ID per line.

Exactly one of `--samples`, `--sequences` and `--from-file` is required. Selections larger than 100,000 ids are sent in several requests.

**Examples:**

```bash
# Move two samples to val
edgefirst-client set-group ds-1a val --samples s-10 s-11

# Move every frame of a sequence to test
edgefirst-client set-group ds-1a test --sequences 3f2b9c1e-0000-4000-8000-000000000001

# Remove samples from their group
edgefirst-client set-group ds-1a --none --from-file sample_ids.txt
```

## DATASET VERSIONING

The `version` subcommand group manages dataset version tags, changelog inspection, and dataset restore. Every dataset modification is recorded with a monotonic serial number. Named tags capture the complete dataset state at a point in time, enabling reproducible training runs and controlled rollbacks.

**Key concepts:**

- **Serial** — Per-dataset monotonic counter that increments with each logged change.
- **Tag** — Named reference to a serial number and full database snapshot (images, annotations, labels, annotation sets, sensor data).
- **Changelog** — Append-only audit trail of every dataset modification.

Tag names may contain alphanumeric characters, dots, dashes, and underscores (e.g., `v1.0`, `training-2026-04`, `baseline_v3`).

### version tag create

Create a named version tag capturing the current dataset state.

**edgefirst-client version tag create** *DATASET* *NAME* [*OPTIONS*]

**Arguments:**

*DATASET*
:   Dataset identifier (ID string, for example `ds-1a2b3c`).

*NAME*
:   Tag name. Allowed characters: alphanumeric, `.`, `-`, `_`. Max 100 characters. Case-sensitive.

**Options:**

**\-d**, **\--description** *DESCRIPTION*
:   Human-readable description for the tag.

**Example:**

```bash
# Tag current dataset state for a training run
edgefirst-client version tag create ds-1a2b3c v1.0 -d "Initial production dataset"

# Tag using dataset name
edgefirst-client version tag create "My Dataset" training-2026-04
```

### version tag list

List all version tags for a dataset, ordered by serial number (most recent first).

**edgefirst-client version tag list** *DATASET*

**Example:**

```bash
edgefirst-client version tag list ds-1a2b3c
```

### version tag get

Show detailed information for a specific version tag.

**edgefirst-client version tag get** *DATASET* *NAME*

**Example:**

```bash
edgefirst-client version tag get ds-1a2b3c v1.0
```

### version tag delete

Delete a version tag and its snapshot data. This operation is irreversible.

**edgefirst-client version tag delete** *DATASET* *NAME*

**Example:**

```bash
edgefirst-client version tag delete ds-1a2b3c v1.0-draft
```

### version tag restore

Restore a dataset to the state captured by a version tag. All changes made after the tag are discarded. The tag itself is preserved and can be restored again.

**edgefirst-client version tag restore** *DATASET* *NAME*

**Example:**

```bash
edgefirst-client version tag restore ds-1a2b3c v1.0
```

### version changelog

Show changelog entries for a dataset. Accepts serial numbers or tag names as range boundaries.

**edgefirst-client version changelog** *DATASET* [*OPTIONS*]

**Options:**

**\--from** *VERSION*
:   Start of the range (tag name or serial number, inclusive). Defaults to the beginning of the changelog.

**\--to** *VERSION*
:   End of the range (tag name or serial number, inclusive). Defaults to the current serial.

**\--types** *TYPES*
:   Filter by entity types (comma-separated). Valid values: `image`, `annotation`, `label`, `annotation_set`, `sensor_data`, `dataset`.

**\--limit** *LIMIT*
:   Maximum number of entries to return. Default: **100**.

**Example:**

```bash
# Show all recent changelog entries
edgefirst-client version changelog ds-1a2b3c

# Show changes between two tags
edgefirst-client version changelog ds-1a2b3c --from v1.0 --to v2.0

# Show only annotation changes since a specific serial
edgefirst-client version changelog ds-1a2b3c --from 10 --types annotation

# Show the 50 most recent entries
edgefirst-client version changelog ds-1a2b3c --limit 50
```

### version current

Show the current version information for a dataset: serial number, all tags, and a dataset summary.

**edgefirst-client version current** *DATASET*

**Example:**

```bash
edgefirst-client version current ds-1a2b3c
```

### version summary

Show cached dataset metrics: image count, annotation counts by type, label count, and annotation set count.

**edgefirst-client version summary** *DATASET*

**Example:**

```bash
edgefirst-client version summary ds-1a2b3c
```

## SNAPSHOTS

Dataset snapshots preserve a complete copy of raw sensor data (MCAP files), directories, or EdgeFirst Dataset Format data at a specific point in time. They can be restored to create new datasets with optional automatic annotation (AGTG) and depth map generation.

For detailed information about snapshots, see: https://doc.edgefirst.ai/saas/studio/snapshots/

### snapshots

List all snapshots available to the authenticated user.

**edgefirst-client snapshots**

Displays snapshot ID, dataset reference, creation date, and username.

### snapshot

Retrieve detailed information for a specific snapshot.

**edgefirst-client snapshot** *SNAPSHOT_ID*

**Arguments:**

*SNAPSHOT_ID*
:   The unique identifier of the snapshot (format: **ss-xxx**).

### create-snapshot

Create a new snapshot from a local file/directory or from an existing server-side dataset. Smart argument interpretation automatically detects the source type.

**edgefirst-client create-snapshot** [*OPTIONS*] *SOURCE*

**Arguments:**

*SOURCE*
:   Source for the snapshot. Automatically interpreted based on format:
    - **ds-xxx**: Dataset ID (creates snapshot from server dataset)
    - **as-xxx**: Annotation Set ID (creates snapshot from parent dataset)
    - **path/to/file.mcap**: Local MCAP file upload
    - **path/to/folder/**: Local directory upload (pre-validated against the EdgeFirst
      Dataset Format; structural errors abort with a hint to run **generate-arrow**,
      lesser issues only warn)
    - **path/to/file.arrow** with a same-basename **path/to/file.zip** sibling in the
      same directory: uploaded together as a paired EdgeFirst Dataset Format source
    - **path/to/file.zip** (no matching **.arrow** sibling): Local ZIP file upload

**Options:**

**\--annotation-set** *ANNOTATION_SET*
:   When SOURCE is a dataset ID, optionally specify an annotation set ID (format: **as-xxx**) to include in the snapshot. If not provided, the default "annotations" set is used, or the first available annotation set if no default exists.

**-d, \--description** *DESCRIPTION*
:   Custom description for the snapshot. If not provided, auto-generates from source name and current date/time.

**\--from-path**
:   Explicitly treat SOURCE as a local file path (overrides auto-detection).

**\--from-dataset**
:   Explicitly treat SOURCE as a dataset ID (overrides auto-detection).

**-m, \--monitor**
:   Monitor the task progress until completion (server-side creation only).

**Example:**

```bash
# Create snapshot from server dataset (auto-detected by ds- prefix)
edgefirst-client create-snapshot ds-12345

# Create snapshot with specific annotation set
edgefirst-client create-snapshot ds-12345 --annotation-set as-67890

# Create snapshot with custom description
edgefirst-client create-snapshot ds-12345 --description "Deer Dataset Backup"

# Create from annotation set (auto-detected by as- prefix, looks up parent dataset)
edgefirst-client create-snapshot as-abc123

# Create from server dataset and wait for completion
edgefirst-client create-snapshot ds-12345 --monitor

# Upload local MCAP file (auto-detected by file extension)
edgefirst-client create-snapshot ./recording.mcap

# Upload local directory
edgefirst-client create-snapshot ./sensor_data/

# Upload local ZIP file
edgefirst-client create-snapshot ./dataset.zip

# Explicitly specify source type
edgefirst-client create-snapshot ds-12345 --from-dataset
edgefirst-client create-snapshot ./my_data --from-path
```

**Note:** Server-side creation runs asynchronously. Use `--monitor` to wait for completion, or check status later with `edgefirst-client task <TASK_ID>`. Local uploads display progress during transfer.

### download-snapshot

Download a snapshot to a local directory.

**edgefirst-client download-snapshot** [*OPTIONS*] **\--output** *OUTPUT* *SNAPSHOT_ID*

**Arguments:**

*SNAPSHOT_ID*
:   The unique identifier of the snapshot (format: **ss-xxx**).

**Options:**

**\--output** *OUTPUT*
:   Output directory path where snapshot contents will be downloaded (required).

**Example:**

```bash
# Download snapshot
edgefirst-client download-snapshot ss-abc123 --output ./snapshot_data/
```

### restore-snapshot

Restore a snapshot to a dataset in a project. Supports MCAP uploads with optional AGTG (auto-annotation) and automatic depth map generation for compatible camera data. The restore runs as a background task; the command prints the destination dataset, its annotation set and the task.

**edgefirst-client restore-snapshot** [*OPTIONS*] *PROJECT_ID* *SNAPSHOT_ID*

**Arguments:**

*PROJECT_ID*
:   The project ID to restore the snapshot into.

*SNAPSHOT_ID*
:   The unique identifier of the snapshot to restore (format: **ss-xxx**).

**Options:**

**\--topics** *TOPICS*
:   Topic kinds to import (comma-separated): `camera_jpeg`, `camera_h264`, `radar_pcd`, `radar_cube`, `lidar_pcd`, `lidar_depth_map`, `lidar_reflect_map`, `pose`, `location`. Defaults to every kind. A kind is not an MCAP topic path; a value containing `/` is rejected.

**\--preferred-topic** *PREFERRED_TOPIC*
:   MCAP topic path that drives the output, for example `/camera/h264`. One sample is written for each kept message on this topic, and the nearest messages from the other topics (radar, lidar, IMU, GPS, boxes) are attached to it. The FPS setting decimates this topic only. Defaults to the H.264 topic, then the JPEG topic, then the topic with the most messages; an empty value is the same as omitting the option. The restore task fails with `PreferredTopicNotFound` if the topic is not in the MCAP.

**\--fps** *FPS*
:   Frames per second to import. Defaults to the FPS recorded in the MCAP; `0` also selects it. Studio servers before 4.7.2 import at 1 FPS unless an FPS above 0 is given.

**\--autolabel** *AUTOLABEL*
:   COCO class labels to auto-annotate (comma-separated, e.g. `person,car`). Omit to import the annotations stored in the snapshot. Requires compatible sensor data.

**\--model-session** *MODEL_SESSION*
:   Training session (format: **t-xxx**) whose ONNX model auto-annotates the import. Requires **\--model-artifact**; cannot be combined with **\--autolabel**.

**\--model-artifact** *MODEL_ARTIFACT*
:   ONNX artifact of **\--model-session** to annotate with, for example `model.fp32.onnx` (see `training-session --artifacts`). Requires **\--model-session**; cannot be combined with **\--autolabel**.

**\--autodepth**
:   Generate depth maps. Maivin/Raivin cameras only.

**\--dataset-id** *DATASET_ID*
:   Existing dataset to import into (format: **ds-xxx**). Defaults to a new dataset.

**\--annotation-set-id** *ANNOTATION_SET_ID*
:   Annotation set of **\--dataset-id** to import into (format: **as-xxx**). Requires **\--dataset-id**, and must belong to it. Defaults to a new annotation set named `annotations` in the dataset.

**\--dataset-name** *DATASET_NAME*
:   Name for a new dataset. Defaults to the snapshot file name; an empty value is the same as omitting the option. Cannot be combined with **\--dataset-id**.

**\--dataset-description** *DATASET_DESCRIPTION*
:   Description for a new dataset; an empty value is the same as omitting the option. Cannot be combined with **\--dataset-id**.

**\--monitor**
:   Monitor the restore task progress until completion.

**\--topics**, **\--preferred-topic**, **\--model-session** and **\--model-artifact** need Studio server 4.7.2 or later; earlier servers ignore them.

**Example:**

```bash
# Basic restore into a new dataset
edgefirst-client restore-snapshot p-abc123 ss-def456

# Restore with AGTG auto-annotation for the given labels
edgefirst-client restore-snapshot p-abc123 ss-def456 --autolabel person,car

# Restore with AGTG and depth generation at 1 FPS, with a custom name, and wait for completion
edgefirst-client restore-snapshot p-abc123 ss-def456 \
    --autolabel person,car --autodepth --fps 1 \
    --dataset-name "Field Test Restore" --monitor

# Restore the camera and LiDAR kinds into an existing dataset and annotation set
edgefirst-client restore-snapshot p-abc123 ss-def456 \
    --dataset-id ds-123 --annotation-set-id as-456 \
    --topics camera_h264,lidar_pcd --preferred-topic /camera/h264

# Restore with a trained model as the annotator
edgefirst-client restore-snapshot p-abc123 ss-def456 \
    --model-session t-789 --model-artifact model.fp32.onnx
```

**Note:** The original snapshot remains unchanged and can be restored multiple times. AGTG processing runs asynchronously — use **\--monitor**, or check task status, for completion.

For more information about AGTG, see: https://doc.edgefirst.ai/latest/datasets/tutorials/annotations/automatic/

### delete-snapshot

Delete a snapshot permanently. This operation cannot be undone.

**edgefirst-client delete-snapshot** *SNAPSHOT_ID*

**Arguments:**

*SNAPSHOT_ID*
:   The unique identifier of the snapshot to delete (format: **ss-xxx**).

**Example:**

```bash
edgefirst-client delete-snapshot ss-abc123
```

**Warning:** Deletion is permanent. Ensure the snapshot is no longer needed before deleting.

### generate-arrow

Generate an Arrow annotation file from a folder of images. This is useful for importing existing image collections into EdgeFirst Dataset Format.

**edgefirst-client generate-arrow** [*OPTIONS*] **\--output** *OUTPUT* *FOLDER*

The command will:

1. Scan the folder recursively for image files (JPEG, PNG)
2. Optionally detect sequence patterns (name_frame.ext)
3. Create an Arrow file with the current 2026.10 schema and null annotations

**Arguments:**

*FOLDER*
:   Folder containing images to process. The command scans recursively for supported image formats.

**Options:**

**-o, \--output** *OUTPUT*
:   Output Arrow file path (required). The file will be created with the EdgeFirst Dataset Format schema.

**\--detect-sequences**
:   Detect sequence patterns in filenames. Files matching patterns like `name_001.jpg`, `name_002.jpg` will be grouped into sequences.

**Example:**

```bash
# Generate Arrow file from images
edgefirst-client generate-arrow ./images --output dataset.arrow

# Generate with sequence detection
edgefirst-client generate-arrow ./images -o my_data/my_data.arrow --detect-sequences

# Create Arrow file for existing dataset structure
edgefirst-client generate-arrow ./sensor_data/camera/ --output ./sensor_data/my_data.arrow
```

**Note:** The generated Arrow file contains null annotations for each image. Use EdgeFirst Studio to add annotations, or use `create-snapshot` to upload the directory to EdgeFirst Studio.

### validate-snapshot

Validate a snapshot directory structure against the EdgeFirst Dataset Format specification.

**edgefirst-client validate-snapshot** [*OPTIONS*] *PATH*

The command checks that the directory follows the EdgeFirst Dataset Format:

- Exactly one annotation file exists at the expected location (`<name>.arrow`
  or `<name>.parquet`)
- Sensor container directory exists (e.g., `camera/`, `lidar/`)
- All files referenced in the annotation file exist on disk
- The file-level metadata is valid: `labels` is a JSON array of strings,
  `ignore_index` is a position in `labels`, `mask_interpretation` is a known
  value, and `class_index` files have `labels`
- In a `class_index` file, every semantic label map (a row with a `mask` and
  no label or geometry) is an 8- or 16-bit grayscale PNG without an `oFFs`
  chunk and has no pixel value outside `labels`. Its size is not checked, so
  label maps at a model's output resolution are valid

Invalid metadata and invalid label maps are critical errors: the command
lists them (the first 10 label maps, or all with **-v**) and exits with an
error.

**Arguments:**

*PATH*
:   Snapshot directory to validate. The directory basename must match its
    Arrow or Parquet annotation filename and sibling sensor container.

**Options:**

**validate-snapshot** takes no options of its own. Detailed output (warnings and
informational messages beyond the first 5 of each kind) is controlled by the
**global** **-v**, **\--verbose** flag documented under GLOBAL OPTIONS, not a
command-local flag — pass it anywhere on the command line.

**Example:**

```bash
# Validate a snapshot directory
edgefirst-client validate-snapshot ./my_dataset

# Validate with detailed output (global -v flag)
edgefirst-client -v validate-snapshot ./my_dataset

# Validate before uploading
edgefirst-client validate-snapshot ./sensor_data && edgefirst-client create-snapshot ./sensor_data
```

**Exit codes:**

- **0**: Validation passed (warnings may be present)
- **1**: Validation failed with errors

## COCO INTERCHANGE

Tools for converting between the COCO (Common Objects in Context) annotation
format and the EdgeFirst Dataset Format, and for importing and exporting COCO
datasets directly to and from EdgeFirst Studio. These commands support bounding
boxes, polygon segmentation, and RLE segmentation. RLE masks are stored as
PNG-encoded raster data in the EdgeFirst `mask` column, unless
`coco-to-arrow --rle-to-polygon` traces them to polygons.

For details on the EdgeFirst Dataset Format and its COCO mapping, see: https://doc.edgefirst.ai/latest/datasets/format/

### coco-to-arrow

Convert COCO annotations to the EdgeFirst Dataset Format. The input may be one
COCO annotation JSON file, a ZIP archive, or a standard extracted COCO
directory. For a directory, all `instances_*.json` files are combined into one
output and split names such as `train` and `val` are inferred into the
sample-level `group` column. Referenced images can be staged alongside the
annotation file for a complete offline dataset.

**edgefirst-client coco-to-arrow** [*OPTIONS*] **\--output** *OUTPUT* *COCO_PATH*

**Arguments:**

*COCO_PATH*
:   Path to a COCO annotation file (JSON), ZIP archive, or extracted COCO root.
    A standard root contains `annotations/instances_train*.json`,
    `annotations/instances_val*.json`, and matching image directories such as
    `train2017/` and `val2017/`.

**Options:**

**-o, \--output** *OUTPUT*
:   Output annotation file path (required). Format is chosen by extension: `.parquet` writes Apache Parquet, anything else (including `.arrow`) writes Arrow IPC. Both carry the same file-level metadata (`schema_version`, `category_metadata`, `labels`).

**\--masks** *MASKS*
:   Include segmentation masks. Defaults to **true**; pass `--masks=false` to convert bounding boxes only. [possible values: true, false]

**\--group** *GROUP*
:   Group name applied to all samples (e.g. `train`, `val`). Use this for a
    single JSON/ZIP input. On a directory input it overrides inferred split
    groups for every discovered annotation file; omit it to preserve train/val.

**\--images** *IMAGES*
:   Stage referenced images into the EdgeFirst on-disk layout next to the
    output: for `<dir>/<stem>.arrow` or `.parquet`, images are copied into
    `<dir>/<stem>/`. With a directory input, pass the COCO root so split
    directories are resolved automatically. Missing images warn but do not fail
    conversion; re-running is idempotent.

**\--link**
:   Symlink staged images instead of copying (requires `--images`). Saves disk space for large datasets.

**\--rle-to-polygon**
:   Trace RLE segmentation (plain or compressed) to polygon contours in the `polygon` column instead of storing lossless 1-bit masks in the `mask` column. Tracing is lossy. `upload-dataset` converts masks to polygons anyway, so use this only when the offline file itself should hold polygons.

**Examples:**

```bash
# Standard COCO train + val → one offline Arrow dataset:
# coco/coco.arrow plus linked images in coco/coco/
edgefirst-client coco-to-arrow ~/Datasets/COCO \
  -o coco/coco.arrow --images ~/Datasets/COCO --link
edgefirst-client validate-snapshot coco

# The same combined dataset as Parquet
edgefirst-client coco-to-arrow ~/Datasets/COCO \
  -o coco-parquet/coco-parquet.parquet --images ~/Datasets/COCO --link
edgefirst-client validate-snapshot coco-parquet

# One split from a single JSON; --group assigns the split
edgefirst-client coco-to-arrow instances_val2017.json \
  -o val/val.arrow --images ~/Datasets/COCO/val2017 --group val

# Convert bounding boxes only (no segmentation)
edgefirst-client coco-to-arrow instances_val2017.json \
  -o val.parquet --masks=false --group val
```

Every image in each COCO `images` array produces at least one row. An image
with no annotations is emitted as a placeholder row with a null label,
preserving the image and its `group` so splits cover the full image set.

COCO crowd annotations (`iscrowd: 1`) are written with `ignore = true`, keeping their label and index; the deprecated `iscrowd` column is written as a mirror.

Load and filter the resulting groups with Polars:

```python
import polars as pl

df = pl.read_ipc("coco/coco.arrow")  # pl.read_parquet(...) for Parquet
train = df.filter(pl.col("group") == "train")
val = df.filter(pl.col("group") == "val")
```

### arrow-to-coco

Convert EdgeFirst Arrow IPC or Parquet annotations to COCO JSON, optionally
filtered by group.

**edgefirst-client arrow-to-coco** [*OPTIONS*] **\--output** *OUTPUT* *ARROW_PATH*

**Arguments:**

*ARROW_PATH*
:   Path to an EdgeFirst Arrow IPC or Parquet file.

**Options:**

**-o, \--output** *OUTPUT*
:   Output COCO JSON file path (required).

**\--masks** *MASKS*
:   Include segmentation masks. Defaults to **true**; pass `--masks=false` for bounding boxes only. [possible values: true, false]

**\--groups** *GROUPS*
:   Filter by group names (comma-separated, e.g. `train,val`). If omitted, all groups are exported.

**\--pretty**
:   Pretty-print the JSON output.

Raster masks follow the file's `mask_interpretation` metadata. `binary`
(the default), `confidence` and `sigmoid` masks are thresholded at half range;
`class_index` masks are never binarized, so semantic label maps are skipped
with one warning giving the count; `logits` masks are skipped. Invalid file
metadata fails the conversion.

**Examples:**

```bash
# Convert an Arrow dataset to COCO JSON
edgefirst-client arrow-to-coco dataset.arrow -o instances.json

# Export only the train and val splits, pretty-printed
edgefirst-client arrow-to-coco dataset.arrow -o instances.json --groups train,val --pretty
```

**Note:** COCO `iscrowd` is written from the `ignore` column (or a legacy `iscrowd` column). Rows flagged `exclude`, and `ignore` rows without a label, have no COCO equivalent and are skipped; one warning gives the count. `exclude` rows do not create a COCO category.

**Category ids:** COCO `category_id` is taken from `label_index` when present, unchanged. A dataset indexed from 0, such as a default `visdrone-to-arrow` conversion (`pedestrian` = 0), therefore produces `category_id` 0. Some COCO tools reserve 0 for background; remap the ids if your consumer does.

### import-coco

Import a COCO dataset directly into EdgeFirst Studio. Converts COCO annotations and uploads the images and annotations to a dataset. Create a new dataset automatically with **\--name**, or target an existing dataset and annotation set.

COCO datasets must be extracted before import — ZIP archives are not supported directly. Extract the annotations and images first.

**edgefirst-client import-coco** [*OPTIONS*] *COCO_PATH*

**Arguments:**

*COCO_PATH*
:   Path to a COCO annotation JSON file or an extracted COCO directory.

**Options:**

**-p, \--project** *PROJECT*
:   Project ID. Required when creating a new dataset with **\--name**.

**-n, \--name** *NAME*
:   Create a new dataset with this name (alternative to **\--dataset**).

**-d, \--description** *DESCRIPTION*
:   Description for the new dataset (used with **\--name**).

**\--dataset** *DATASET*
:   Target dataset ID (alternative to **\--name**).

**\--annotation-set** *ANNOTATION_SET*
:   Target annotation set ID. Defaults to the dataset's first annotation set if not specified.

**\--group** *GROUP*
:   Group name for the imported samples. Acts as a filter against the group auto-detected from each image's path/filename; if omitted, the detected group is used.

**\--masks** *MASKS*
:   Include segmentation masks. Defaults to **true**; pass `--masks=false` for bounding boxes only. [possible values: true, false]

**\--images** *IMAGES*
:   Include images in the upload. Defaults to **true**; pass `--images=false` to upload annotations only. [possible values: true, false]

**\--batch-size** *BATCH_SIZE*
:   Number of samples per upload batch. [default: 100]

**\--concurrency** *CONCURRENCY*
:   Maximum number of concurrent uploads. [default: 64]

**\--verify**
:   Verify the import instead of uploading — compares the local COCO dataset against Studio and reports differences.

**\--update**
:   Update annotations on existing samples without re-uploading images. Use this to add masks to samples imported without them, or to sync updated annotations to Studio.

**Examples:**

```bash
# Create a new dataset and import (group auto-detected from image folders)
edgefirst-client import-coco ./coco --project p-123 --name "COCO 2017"

# Import into an existing dataset and annotation set
edgefirst-client import-coco ./coco --dataset ds-123 --annotation-set as-456

# Import detection boxes only into an existing dataset
edgefirst-client import-coco ./coco/annotations/instances_train2017.json \
    --dataset ds-123 --annotation-set as-456 --masks=false

# Verify a previous import without uploading
edgefirst-client import-coco ./coco --dataset ds-123 --verify
```

**Note:** **\--group** matches against the group EdgeFirst derives from each image's path; standard COCO files reference images by bare filename (e.g. `000000397133.jpg`) and therefore carry no detectable group, so passing a value that does not match excludes those images. To assign a split to images that have none, convert with `coco-to-arrow --group` and upload with `upload-dataset`.

**Note:** COCO crowd annotations (`iscrowd: 1`) map to the `ignore` flag, which EdgeFirst Studio does not store yet. Import and **\--update** skip them and log one warning with the count, and **\--verify** leaves them out of the expected COCO annotation count.

### export-coco

Export an EdgeFirst Studio dataset to COCO format. Downloads samples and annotations from Studio and converts them to COCO JSON, optionally bundling the images into a ZIP archive.

**edgefirst-client export-coco** [*OPTIONS*] **\--output** *OUTPUT* *DATASET_ID* *ANNOTATION_SET_ID*

**Arguments:**

*DATASET_ID*
:   Source dataset ID in Studio.

*ANNOTATION_SET_ID*
:   Source annotation set ID.

**Options:**

**-o, \--output** *OUTPUT*
:   Output file path. Use a `.json` extension for annotations only, or `.zip` to bundle images (see **\--images**).

**\--groups** *GROUPS*
:   Filter by group names (comma-separated, e.g. `train,val`). If omitted, all groups are exported.

**\--masks** *MASKS*
:   Include segmentation masks. Defaults to **true**; pass `--masks=false` for bounding boxes only. [possible values: true, false]

**\--images**
:   Include images in the output. This produces a ZIP archive containing both the COCO JSON and the image files.

**\--pretty**
:   Pretty-print the JSON output.

**Examples:**

```bash
# Export annotations to COCO JSON
edgefirst-client export-coco ds-123 as-456 -o instances.json

# Export the train and val splits with images as a ZIP bundle
edgefirst-client export-coco ds-123 as-456 -o coco.zip --images --groups train,val
```

### migrate

Migrate an Arrow file from an older schema to the current 2026.10 schema. Files already at 2026.10 are left unchanged.

- From 2025.10: converts the legacy NaN-separated `mask` column (`List(Float32)`) to the nested `polygon` column (`List(List(Float32))`). A Binary raster `mask` column is left unchanged.
- From 2026.04: adds the `ignore` column from the deprecated `iscrowd` column and keeps `iscrowd` as a mirror.
- In both cases, sets the `schema_version` metadata to 2026.10.

**edgefirst-client migrate** [*OPTIONS*] *INPUT*

**Arguments:**

*INPUT*
:   Path to the input Arrow file.

**Options:**

**\--output** *OUTPUT*
:   Output path. Defaults to overwriting the input file in place.

**Examples:**

```bash
# Migrate in place
edgefirst-client migrate dataset.arrow

# Migrate to a new file, preserving the original
edgefirst-client migrate dataset.arrow --output migrated.arrow
```

## VISDRONE INTERCHANGE

Convert the VisDrone2019 aerial detection benchmark (DET still images and VID
video sequences) into the EdgeFirst Dataset Format. The converter is offline
and needs no Studio credentials. Extract the official archives first; note that
`VisDrone2019-DET-test-dev.zip` has no top-level folder, so extract it into a
directory of your choosing and pass `--group test-dev`.

### visdrone-to-arrow

**edgefirst-client visdrone-to-arrow** [*OPTIONS*] **\--output** *OUTPUT* *SPLIT_DIR*...

**Arguments:**

*SPLIT_DIR*
:   One or more extracted split directories. A DET split contains
    `annotations/<name>.txt` and `images/<name>.jpg`; a VID split contains
    `annotations/<seq>.txt` and `sequences/<seq>/0000001.jpg`. DET and VID
    splits may be combined into one output.

**Options:**

**-o, \--output** *OUTPUT*
:   Output annotation file (required). `.parquet` writes Apache Parquet, anything else writes Arrow IPC. File metadata carries `schema_version`, `labels` (the ten VisDrone object classes in `label_index` order) and `category_metadata`.

**\--group** *GROUP*
:   Group applied to every sample. When omitted, the group is inferred from
    each directory name ending in `-train`, `-val`, `-test-dev` or
    `-test-challenge`, and conversion fails for any other name.

**\--images**
:   Stage the split images into `<dir>/<stem>/` next to the output. DET
    images keep their names; VID frames are renamed to
    `<seq>/<seq>_<frame>.camera.jpeg` so `validate-snapshot` and
    `upload-dataset` resolve them.

**\--link**
:   Symlink staged images instead of copying (Unix only; requires `--images`).

**\--keep-ignored**
:   Keep VisDrone category 0 (`ignored regions`) and 11 (`others`) instead of dropping them. Category 0 becomes an unlabelled row flagged `ignore=true`; category 11 becomes an unlabelled row flagged `exclude=true`. Neither gets a `label` or `label_index`. Python: `keep_ignored=True`.

**Mapping:**

By default, categories 0 (`ignored regions`) and 11 (`others`) are dropped; the remaining ten classes are indexed `label_index = object_category - 1` (`pedestrian` = 0 … `motor` = 9), matching the Ultralytics VisDrone mapping. With `--keep-ignored`, categories 0 and 11 are kept as unlabelled rows flagged `ignore`/`exclude` (see below) instead of being dropped.

| VisDrone | EdgeFirst |
|---|---|
| `bbox_left, bbox_top, bbox_width, bbox_height` | `box2d` normalized `[cx, cy, w, h]` |
| `object_category` 1..10 | `label`, `label_index = object_category - 1` |
| `object_category` 0 (`ignored regions`) | dropped by default; with `--keep-ignored`, an unlabelled row with `ignore = true` |
| `object_category` 11 (`others`) | dropped by default; with `--keep-ignored`, an unlabelled row with `exclude = true` |
| `score` | not stored: it is 0 exactly when the category is 0 or 11 |
| `truncation`, `occlusion` | `truncation`, `occlusion` columns |
| VID `frame_index`, sequence | `frame`, `name` = sequence |
| VID `target_id` | `object_id` = `<seq>/<target_id>` |

**Examples:**

```bash
# DET train + val into one offline dataset
edgefirst-client visdrone-to-arrow VisDrone2019-DET-train VisDrone2019-DET-val \
  -o visdrone-det/visdrone-det.arrow --images
edgefirst-client validate-snapshot visdrone-det

# test-dev, extracted into a folder without a split suffix
edgefirst-client visdrone-to-arrow testdev -o visdrone-testdev/visdrone-testdev.parquet \
  --group test-dev --images

# VID val as a sequence dataset
edgefirst-client visdrone-to-arrow VisDrone2019-VID-val -o visdrone-vid/visdrone-vid.arrow --images

# DET val + VID train in one offline dataset (mixed splits)
edgefirst-client visdrone-to-arrow VisDrone2019-DET-val VisDrone2019-VID-train \
  -o visdrone-mixed/visdrone-mixed.arrow --images
```

Ignored regions and `others` are already dropped by default; filter to the train group directly with Polars:

```python
import polars as pl

df = pl.read_ipc("visdrone-det/visdrone-det.arrow")
train = df.filter(pl.col("group") == "train")
```

Rerun with `--keep-ignored` and filter on the flags instead of `label_index` if those rows are needed:

```python
df = pl.read_ipc("visdrone-det/visdrone-det.arrow")
# A split with no ignored regions or no others has no column for that flag.
flag_cols = [c for c in ("ignore", "exclude") if c in df.columns]
flagged = df.filter(pl.any_horizontal(flag_cols)) if flag_cols else df.clear()
```

**Studio notes:** `upload-dataset` publishes the converted dataset. Labels are created with `label_index` 0–9 (`pedestrian` = 0), groups follow the split names, VID frames become Studio sequences and the VisDrone `target_id` is written to `object_id`, which Studio stores as `object_reference`, so track ids survive. The converter does not write `tracking_id`. Rows flagged `ignore`/`exclude` (from `--keep-ignored`) are not uploaded. Studio does not store `truncation` and `occlusion` from `upload-dataset`. Servers that hold them for an annotation return them through `samples.list`. Keep the Arrow file as the source of truth.

**Source fidelity:** boxes are converted exactly as written in the VisDrone text files. A few extend past the image edge (34 boxes across the six official splits) and a few have zero height (3 boxes); they are kept, not clipped or dropped, so evaluation against the official protocol stays exact. Filter them in Polars if a trainer rejects them.

## ADE20K INTERCHANGE

Convert the ADE20K scene-parsing benchmark (ADEChallengeData2016, also known as SceneParse150) into one offline EdgeFirst dataset of semantic label maps. No Studio account is needed.

### ade20k-to-arrow

**edgefirst-client ade20k-to-arrow** [*OPTIONS*] **\--output** *OUTPUT* *ROOT*

**Arguments:**

*ROOT*
:   The extracted `ADEChallengeData2016` directory, holding `objectInfo150.txt`, `images/{training,validation}/` and `annotations/{training,validation}/`.

**Options:**

**-o, \--output** *OUTPUT*
:   Output annotation file (required). `.parquet` writes Apache Parquet, anything else writes Arrow IPC. File metadata carries `schema_version`, `labels` (`unlabeled` followed by the 150 classes), `ignore_index` (`"0"`), `mask_interpretation` (`"class_index"`) and `category_metadata`.

**\--group** *GROUP*
:   Convert only `train` (the `training` split) or `val` (the `validation` split). Both are converted when omitted; any other value is an error.

**\--images**
:   Stage the images into `<dir>/<stem>/` next to the output, keeping their names.

**\--link**
:   Symlink staged images instead of copying (Unix only; requires `--images`).

**Mapping:**

| ADE20K | EdgeFirst |
|---|---|
| `annotations/<split>/<stem>.png` | `mask`, the PNG bytes unchanged (8-bit grayscale, image-sized) |
| pixel value 1–150 | class `labels[value]`, the first name on line `value` of `objectInfo150.txt` |
| pixel value 0 (unlabelled) | `labels[0] = "unlabeled"`, marked don't-care by `ignore_index = "0"` |
| `objectInfo150.txt` names | `category_metadata[name]`: `id` 1–150 and `synonyms` when a class lists several names |
| `training`, `validation` | `group` = `train`, `val` |
| `<stem>` | `name` |

Rows have no `label`, `label_index` or geometry. The conversion fails, naming the file, if an image has no label PNG or a label PNG has no image, if a label PNG is not 8-bit grayscale or carries an `oFFs` offset, or if its size differs from its image's.

**Examples:**

```bash
# Both splits into one offline dataset
edgefirst-client ade20k-to-arrow ADEChallengeData2016 -o ade20k/ade20k.arrow --images --link
edgefirst-client validate-snapshot ade20k

# Validation only, as Parquet
edgefirst-client ade20k-to-arrow ADEChallengeData2016 -o ade20k-val/ade20k-val.parquet --group val
```

**Studio notes:** `upload-dataset` uploads the images but not the label maps, and warns with the count, because Studio does not store raster masks yet. `arrow-to-coco` writes the images with no annotations and warns with the count of skipped label maps. `validate-snapshot` checks every label map against `labels`.

## TRAINING

### experiments

List training experiments for the provided project ID (optional). Experiments are a method of grouping training sessions together.

**edgefirst-client experiments** [**\--name** *NAME*] [*PROJECT_ID*]

**Arguments:**

*PROJECT_ID*
:   Optional project ID to filter experiments.

**Options:**

**\--name** *NAME*
:   Filter experiments by name (case-insensitive substring match).

### experiment

Retrieve detailed information for a specific experiment.

**edgefirst-client experiment** *EXPERIMENT_ID*

**Arguments:**

*EXPERIMENT_ID*
:   The unique identifier of the experiment.

### training-sessions

List training sessions for the provided experiment ID (optional). Sessions are individual training jobs that can be queried for detailed information.

**edgefirst-client training-sessions** [**\--name** *NAME*] [*EXPERIMENT_ID*]

**Arguments:**

*EXPERIMENT_ID*
:   Optional experiment ID to limit the training sessions.

**Options:**

**\--name** *NAME*
:   Filter sessions by name (case-insensitive substring match).

### training-session

Retrieve training session information for the provided session ID, including the status of its task and the progress and latest message of each stage.

**edgefirst-client training-session** [*OPTIONS*] *TRAINING_SESSION_ID*

**Arguments:**

*TRAINING_SESSION_ID*
:   Training session ID. Can be either an integer or a string with the format **t-xxx** where xxx is the session ID in hexadecimal (as shown in the Web UI).

**Options:**

**-m**, **\--model**
:   List the model parameters for the training session.

**-d**, **\--dataset**
:   List the dataset parameters for the training session.

**-a**, **\--artifacts**
:   List available artifacts for the training session.

**\--monitor**
:   Follow the session's progress with a progress bar until it finishes, instead of reporting its current state and exiting. Exits non-zero if the session fails.

**Example:**

```bash
# Report the session's current status and stage progress
edgefirst-client training-session t-1a2b

# Get session with model parameters
edgefirst-client training-session 12345 --model --dataset

# Attach to a running session and follow it to completion
edgefirst-client training-session t-1a2b --monitor
```

### download-artifact

Download an artifact from the provided training session ID.

**edgefirst-client download-artifact** [**\--output** *OUTPUT*] *SESSION_ID* *NAME*

**Arguments:**

*SESSION_ID*
:   Training session ID. Can be either an integer or a string with the format **t-xxx**.

*NAME*
:   Name of the artifact to download (e.g., **model.pth**, **metrics.json**).

**Options:**

**\--output** *OUTPUT*
:   Optional output file path. If not provided, the artifact is downloaded to the current working directory with its original name.

**Example:**

```bash
# Download to current directory
edgefirst-client download-artifact t-1a2b best_model.pth

# Download to specific location
edgefirst-client download-artifact 12345 model.pth \
    --output /models/production/model-v2.pth
```

### upload-artifact

Upload an artifact to the provided training session ID.

**edgefirst-client upload-artifact** [**\--name** *NAME*] *SESSION_ID* *PATH*

**Arguments:**

*SESSION_ID*
:   Training session ID.

*PATH*
:   Path to the artifact file to upload.

**Options:**

**\--name** *NAME*
:   Optional name for the artifact. If not provided, the file's basename is used.

**Example:**

```bash
# Upload with original filename
edgefirst-client upload-artifact 12345 ./checkpoint.pth

# Upload with custom name
edgefirst-client upload-artifact t-1a2b ./final.pth \
    --name production_model.pth
```

### trainer-schemas

List the trainer apps available on the server, one per line as `name: title (version)`. The name is used with the **trainer-schema** and **start-training-session** commands.

**edgefirst-client trainer-schemas**

**Example:**

```bash
edgefirst-client trainer-schemas
```

### trainer-schema

Show the parameters of a trainer app, one per line: the dotted path, the kind of input, and in parentheses whether it is required, its default, its range, its options, and the condition under which it applies. The paths are accepted by **start-training-session \--param**.

**edgefirst-client trainer-schema** [*OPTIONS*] *APP*

**Arguments:**

*APP*
:   Trainer app name or short name (see the **trainer-schemas** command).

**Options:**

**\--json**
:   Print the parameters as a JSON array instead of text lines.

**Example:**

```bash
edgefirst-client trainer-schema modelpack
edgefirst-client trainer-schema fusion --json
```

### start-training-session

Launch a new training session for an experiment. The session trains on a single dataset using group-based train/validation splits, and the split groups default to the dataset's standard **train** and **val** groups. The dataset tag defaults to the latest version tag, or the dataset's current state when it has none.

By default Studio runs the session on its cloud runner: the session is submitted as an app job, the same route the web UI uses, and **\--trainer-type** names the app to run. Pass **\--local** for a user-managed session instead, where Studio records the session but schedules nothing and the caller runs the training loop itself.

Before anything is submitted, a Studio-managed launch checks the parameters against the app's schema, filling unset parameters with its defaults, and checks with Studio that the experiment belongs to the project, the dataset holds the annotation set and both groups, a named tag exists, and the weights session holds the weights artifact. A user-managed launch (**\--local**) only nests the dotted **\--param** paths into objects. A malformed or repeated **\--param** is rejected in both modes. Each problem is printed on its own line as `path: message` and the command exits with status 2. Use **\--dry-run** to validate and print the request without submitting it.

A launch is detached unless **\--monitor** is given: it prints the new session and task ids and exits, leaving the session running. Report on it later with **training-session** *SESSION_ID*, or follow it to completion with **training-session \--monitor** *SESSION_ID*.

**edgefirst-client start-training-session** [*OPTIONS*] **\--name** *NAME* **\--experiment-id** *ID* **\--trainer-type** *APP* **\--dataset-id** *ID* **\--annotation-set-id** *ID* *PROJECT_ID*

**Arguments:**

*PROJECT_ID*
:   Project ID owning the experiment and dataset.

**Options:**

**\--name** *NAME*
:   Name for the training task (required).

**\--experiment-id** *ID*
:   Experiment ID the session belongs to (required).

**\--trainer-type** *APP*
:   Trainer app name or short name (required, see **trainer-schemas**).

**\--dataset-id** *ID*
:   Dataset ID to train on (required).

**\--annotation-set-id** *ID*
:   Annotation set ID providing the ground-truth labels (required).

**\--tag** *TAG*
:   Dataset tag to train against. Defaults to the latest version tag, or the dataset's current state when it has none.

**\--train-group** *GROUP*
:   Training split group name. Defaults to **train**.

**\--val-group** *GROUP*
:   Validation split group name. Defaults to **val**.

**\--param** *PATH=VALUE*
:   Trainer parameter, repeatable. *PATH* is the dotted path shown by **trainer-schema**, e.g. `trainer.train.epochs=100`, and the value is coerced by the parameter's type. A whole group may be passed as a JSON object of parameter paths, e.g. `trainer={"train":{"epochs":10}}`; this is not a copy of a submitted payload. A path given more than once is an error. With **\--local** the paths are nested into objects and the values are not coerced. For an app with a training toggle, export-only is `--param trainer.train=false` together with **\--weights-session** and **\--weights-artifact**.

**\--session-name** *NAME*
:   Optional display name for the training session.

**\--session-description** *DESC*
:   Optional description for the training session.

**\--weights-session** *ID*
:   Optional source training session ID for transfer-learning weights.

**\--weights-artifact** *FILE*
:   Artifact file of the weights session to start from, e.g. `best.keras`. Required with **\--weights-session** for a Studio-managed launch.

**\--dry-run**
:   Validate the launch and print the request that would be submitted, as JSON on stdout, without submitting it. The dataset tag and any warnings are printed to stderr. Exits with status 0 when the launch is valid and 2 when it fails validation.

**\--local**
:   Create a user-managed session. Studio records the session but schedules nothing; the caller runs the training loop and uploads artifacts and metrics. The dotted **\--param** paths are nested into objects without schema checks, and **\--dry-run** prints the request that creates the session.

**\--kubernetes**
:   Schedule onto the organization's Kubernetes runner. No Studio server implements this, so the launch is refused.

**\--monitor**
:   Stay attached after launching and follow the session's progress until it finishes. Without it the launch is detached.

**Exit codes:**

0
:   The launch was submitted, or the dry run is valid.

1
:   Any other error. A single line `error: <message>` is printed to stderr.

2
:   The launch failed validation: a malformed or repeated **\--param**, an invalid parameter, or a failed Studio check. Nothing was submitted.

**Example:**

```bash
# Check a launch without submitting it
edgefirst-client start-training-session p-10 --name run1 \
    --experiment-id exp-20 --trainer-type ultralytics \
    --dataset-id ds-30 --annotation-set-id as-40 \
    --param trainer.train.epochs=100 --param model.model_size=small --dry-run

# Launch a cloud training session and follow it to completion
edgefirst-client start-training-session p-123 \
    --name nightly-run --experiment-id exp-45 \
    --trainer-type modelpack \
    --dataset-id ds-678 --annotation-set-id as-910 \
    --param trainer.train.epochs=100 --param trainer.train.batch_size=8 --monitor

# Launch detached against a pinned tag, then follow it later
edgefirst-client start-training-session p-123 \
    --name nightly-run --experiment-id exp-45 \
    --trainer-type modelpack \
    --dataset-id ds-678 --annotation-set-id as-910 \
    --tag v2.0
edgefirst-client training-session t-1633 --monitor

# Launch a user-managed session against a specific tag and groups
edgefirst-client start-training-session p-123 \
    --name local-run --experiment-id exp-45 \
    --trainer-type modelpack \
    --dataset-id ds-678 --annotation-set-id as-910 \
    --tag v2.0 --train-group daylight --val-group night --local
```

### update-training-session

Update the name and/or description of a training session. At least one of **\--name** or **\--description** must be provided.

**edgefirst-client update-training-session** [*OPTIONS*] *SESSION_ID*

**Arguments:**

*SESSION_ID*
:   Training session ID.

**Options:**

**\--name** *NAME*
:   New session name.

**\--description** *DESC*
:   New session description.

**Example:**

```bash
edgefirst-client update-training-session t-1a2b \
    --name "baseline v2" --description "retrained with new tags"
```

### delete-training-sessions

Delete one or more training sessions.

**WARNING:** validation sessions attached to the deleted training sessions are removed as well, along with all artifacts and checkpoints.

**edgefirst-client delete-training-sessions** *SESSION_IDS*...

**Arguments:**

*SESSION_IDS*
:   One or more training session IDs to delete.

**Example:**

```bash
edgefirst-client delete-training-sessions t-1a2b t-3c4d
```

## TASKS

### tasks

List all tasks for the current user. Tasks represent asynchronous operations like training jobs, dataset imports, or model exports.

**edgefirst-client tasks** [*OPTIONS*]

**Options:**

**\--stages**
:   Retrieve and display the task stages (detailed progress information).

**\--name** *NAME*
:   Filter tasks by name.

**\--workflow** *WORKFLOW*
:   Filter tasks by workflow type.

**\--status** *STATUS*
:   Filter tasks by status (e.g., pending, running, completed, failed).

**\--manager** *MANAGER*
:   Filter tasks by manager type.

**Example:**

```bash
# List all tasks
edgefirst-client tasks

# List running training tasks with stages
edgefirst-client tasks --status running \
    --workflow training --stages
```

### task

Retrieve detailed information about a specific task.

**edgefirst-client task** [*OPTIONS*] *TASK_ID*

**Arguments:**

*TASK_ID*
:   The unique identifier of the task.

**Options:**

**\--monitor**
:   Monitor the task progress until completion.

## VALIDATION

### validation-sessions

List validation sessions for the provided project ID.

**edgefirst-client validation-sessions** *PROJECT_ID*

**Arguments:**

*PROJECT_ID*
:   The project ID to list validation sessions for.

### validation-session

Retrieve validation session information for the provided session ID.

**edgefirst-client validation-session** *SESSION_ID*

**Arguments:**

*SESSION_ID*
:   The unique identifier of the validation session.

### update-validation-session

Update the name and/or description of a validation session. At least one of **\--name** or **\--description** must be provided.

**edgefirst-client update-validation-session** [*OPTIONS*] *SESSION_ID*

**Arguments:**

*SESSION_ID*
:   Validation session ID.

**Options:**

**\--name** *NAME*
:   New session name.

**\--description** *DESC*
:   New session description.

### delete-validation-sessions

Delete one or more validation sessions. Only the validation sessions are removed; the parent training session is never affected.

**edgefirst-client delete-validation-sessions** *SESSION_IDS*...

**Arguments:**

*SESSION_IDS*
:   One or more validation session IDs to delete.

**Example:**

```bash
edgefirst-client delete-validation-sessions v-5e6f v-7a8b
```

### validator-schemas

List the validator schemas available on the server. Each schema describes the parameters accepted by the matching validator type.

**edgefirst-client validator-schemas** [**\--type** *TYPE*]

**Options:**

**\--type** *TYPE*
:   Only show the schema with this type.

# ENVIRONMENT VARIABLES

**STUDIO_SERVER**
:   EdgeFirst Studio server name. Used when logging in or when no token is available. If a token exists with a different server, **STUDIO_SERVER** is ignored and a warning is displayed.

**STUDIO_USERNAME**
:   Username for authentication. Overridden by **\--username** option.

**STUDIO_PASSWORD**
:   Password for authentication. Overridden by **\--password** option.

**STUDIO_TOKEN**
:   Authentication token. The server is extracted from the token and takes priority over **STUDIO_SERVER**. Overridden by **\--token** option.

**RUST_LOG**
:   Logging level (error, warn, info, debug, trace). Default: info.

**EDGEFIRST_UPLOAD_BATCHES**
:   Number of concurrent batch-upload tasks used by **upload-dataset**. Default: 4.

**MAX_TASKS**
:   General upload/download task concurrency (e.g. **download-snapshot**). Default:
    half the available CPU cores, clamped to the 2-8 range. Distinct from
    **EDGEFIRST_UPLOAD_BATCHES**.

# FILES

**~/.config/edgefirststudio/token** (Linux)
:   Cached authentication token for persistent sessions.

**~/Library/Application Support/ai.EdgeFirst.EdgeFirst-Studio/token** (macOS)
:   Cached authentication token for persistent sessions.

**%APPDATA%\\EdgeFirst\\EdgeFirst Studio\\config\\token** (Windows)
:   Cached authentication token for persistent sessions.

# EXIT STATUS

**0**
:   Success

**1**
:   General error (authentication failure, network error, invalid parameters). A single line `error: <message>` is printed to stderr.

**2**
:   Invalid training launch parameters

**101**
:   Test failure (when running tests)

# EXAMPLES

## Authentication Workflow

```bash
# Login and cache token (prompts for username and password)
edgefirst-client --server test login

# Subsequent commands use cached token
edgefirst-client projects
```

## Alternative: Environment Variables

```bash
# Set credentials in environment
export STUDIO_SERVER=test
export STUDIO_USERNAME=user@example.com
export STUDIO_PASSWORD=secret

# Commands automatically use environment variables
edgefirst-client datasets
```

## Alternative: Token-Based Authentication

```bash
# Get token and store in environment
export STUDIO_TOKEN=$(edgefirst-client \
    --username user@example.com \
    --password secret \
    token)

# Use token for subsequent commands
edgefirst-client --token $STUDIO_TOKEN projects
```

## Dataset Management Workflow

```bash
# Create a new project dataset
DATASET_ID=$(edgefirst-client create-dataset 12345 "Q4 Training" \
    --description "Fourth quarter training data" | \
    grep -oP '\d+$')

# Create annotation set
ANNSET_ID=$(edgefirst-client create-annotation-set $DATASET_ID "Manual" \
    --description "Human-verified annotations" | \
    grep -oP '\d+$')

# Upload data
edgefirst-client upload-dataset $DATASET_ID \
    --annotations data.arrow \
    --images ./photos/ \
    --annotation-set-id $ANNSET_ID

# Download for verification
edgefirst-client download-dataset $DATASET_ID \
    --output ./verify/

# Clean up
edgefirst-client delete-annotation-set $ANNSET_ID
edgefirst-client delete-dataset $DATASET_ID
```

## Training Artifact Management

```bash
# List experiments and sessions
edgefirst-client experiments 12345
edgefirst-client training-sessions

# Get session details
edgefirst-client training-session t-1a2b --artifacts

# Download training artifacts
edgefirst-client download-artifact t-1a2b model.pth \
    --output ./models/

# Upload post-training artifacts
edgefirst-client upload-artifact t-1a2b ./analysis.json
```

## Monitoring Tasks

```bash
# List all running tasks with stages
edgefirst-client tasks --status running --stages

# Monitor specific task
watch -n 5 'edgefirst-client task 98765'
```

## Python API Integration (pip install)

```bash
# One install provides CLI + Python module
python3 -m venv .venv && source .venv/bin/activate
pip install edgefirst-client tqdm

edgefirst-client login
python examples/01_authentication.py
```

Hybrid CLI + Python workflow with the public Coffee Cup dataset (`ds-145f`):

```bash
# Inspect dataset
edgefirst-client dataset ds-145f --annotation-sets --labels

# Export annotations as Arrow, analyze in Python
edgefirst-client download-annotations <as-id> coffee_cup.arrow --groups val
python examples/04_polars_dataframe.py

# Download images
edgefirst-client download-dataset ds-145f --groups val --types image \
    --output ./coffee_cup_images/
```

Full tutorial index: [examples/README.md](examples/README.md).

# SEE ALSO

**EdgeFirst Studio Documentation**: https://doc.edgefirst.ai/

**EdgeFirst Dataset Format**: https://doc.edgefirst.ai/latest/datasets/format/

**Python Examples**: [examples/README.md](examples/README.md)

**GitHub Repository**: https://github.com/EdgeFirstAI/client

# BUGS

Report bugs at: https://github.com/EdgeFirstAI/client/issues

# AUTHORS

Au-Zone Technologies <support@au-zone.com>

# COPYRIGHT

Copyright © 2025 Au-Zone Technologies. All Rights Reserved.

Licensed under the Apache License, Version 2.0.
