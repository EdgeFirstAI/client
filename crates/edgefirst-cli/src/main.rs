// SPDX-License-Identifier: Apache-2.0
// Copyright © 2025 Au-Zone Technologies. All Rights Reserved.

use clap::{ArgGroup, Parser, Subcommand, builder::NonEmptyStringValueParser};
use edgefirst_client::{
    AnnotationSetID, AnnotationType, AppParameter, Client, Dataset, DatasetID, Error, FileType,
    GroupSummary, Parameter, ParameterCondition, ParameterIssue, Progress, RestoreAnnotations,
    RestoreDestination, SampleSelection, SchemaField, SnapshotID, SnapshotRestoreOptions,
    SplitReport, SplitScope, SplitTarget, StartTrainingRequest, TaskID, TaskInfo, TrainingSession,
    TrainingSessionID,
};
use inquire::{Password, PasswordDisplayMode};
use std::{
    fs::File,
    path::{Path, PathBuf},
};
use walkdir::WalkDir;

#[derive(Parser, Debug, Clone)]
#[command(author, version, about, long_about = None)]
struct Args {
    /// EdgeFirst Studio Server Name
    #[clap(long, env = "STUDIO_SERVER")]
    server: Option<String>,

    /// EdgeFirst Studio Username
    #[clap(long, env = "STUDIO_USERNAME")]
    username: Option<String>,

    /// EdgeFirst Studio Password
    #[clap(long, env = "STUDIO_PASSWORD")]
    password: Option<String>,

    /// EdgeFirst Studio Token
    #[clap(long, env = "STUDIO_TOKEN")]
    token: Option<String>,

    /// Path to token file (overrides default platform-specific location).
    /// Useful for testing or running multiple instances with different tokens.
    #[clap(long, env = "STUDIO_TOKEN_PATH")]
    token_path: Option<PathBuf>,

    /// Increase logging verbosity (-v for debug, -vv for trace)
    #[clap(short, long, action = clap::ArgAction::Count, global = true)]
    verbose: u8,

    /// Write trace output to file. Format is determined by extension:
    /// - .json: Chrome JSON format (viewable in Perfetto UI)
    /// - .pftrace: Native Perfetto format
    ///   Requires build with --features trace-file.
    #[clap(long, global = true, env = "TRACE_FILE")]
    trace_file: Option<PathBuf>,

    /// Client Command
    #[command(subcommand)]
    cmd: Command,
}

#[derive(Subcommand, PartialEq, Clone, Debug)]
enum Command {
    /// Returns the EdgeFirst Studio Server version.
    #[clap(name = "server-version")]
    ServerVersion,
    /// Login to the EdgeFirst Studio Server with the provided username and
    /// password.  The token is stored in the application configuration file.
    Login,
    /// Logout by removing the token from the application configuration file.
    Logout,
    /// Sleep for the specified number of seconds (for testing purposes).
    Sleep {
        /// Number of seconds to sleep
        seconds: u64,
    },
    /// Returns the EdgeFirst Studio authentication token for the provided
    /// username and password.  This would typically be stored into the
    /// STUDIO_TOKEN environment variable for subsequent commands to avoid
    /// re-entering username/password.
    Token,
    /// Show the user's organization information.
    Organization,
    /// List all projects available to the authenticated user.
    Projects {
        /// Filter projects by name
        #[clap(long)]
        name: Option<String>,
    },
    /// Retrieve project information for the provided project ID.
    Project {
        /// Project ID
        project_id: String,
    },
    /// List all datasets available to the authenticated user.  If a project ID
    /// is provided, only datasets for that project are listed.
    Datasets {
        /// Project ID
        project_id: Option<String>,

        /// List available annotation sets for the datasets
        #[clap(long, short)]
        annotation_sets: bool,

        /// List available labels for the datasets
        #[clap(long, short)]
        labels: bool,

        /// Filter datasets by name
        #[clap(long)]
        name: Option<String>,
    },
    /// Retrieve dataset information for the provided dataset ID.
    Dataset {
        /// Dataset ID
        dataset_id: String,

        /// List available annotation sets for the dataset
        #[clap(long, short)]
        annotation_sets: bool,

        /// List available labels for the dataset
        #[clap(long, short)]
        labels: bool,

        /// List available groups for the dataset
        #[clap(long, short)]
        groups: bool,
    },
    /// Create a new dataset in the specified project.
    CreateDataset {
        /// Project ID
        project_id: String,

        /// Dataset name
        name: String,

        /// Dataset description
        #[clap(long)]
        description: Option<String>,
    },
    /// Delete a dataset by marking it as deleted.
    DeleteDataset {
        /// Dataset ID
        dataset_id: String,
    },
    /// List the items in the recycle bin, most recently deleted first.
    /// Deleted items count against the organization's quota until purged.
    RecycleBin,
    /// Permanently delete items from the recycle bin, freeing their quota.
    /// Items must already be deleted. This cannot be undone.
    PurgeRecycleBin {
        /// Item IDs to purge (p-, ds-, as-, exp-, t- or v- prefixed)
        #[clap(required = true)]
        item_ids: Vec<String>,
    },
    /// Delete one or more samples (images) from a dataset. Annotations belonging to the
    /// deleted samples are removed automatically by the server (cascade delete). NOTE:
    /// deletion happens asynchronously on the server; samples may not disappear from
    /// subsequent queries immediately.
    DeleteSamples {
        /// Dataset ID
        dataset_id: String,

        /// Sample IDs to delete
        #[clap(required = true)]
        sample_ids: Vec<String>,
    },
    /// Show the ID of each group of a dataset and how many images and
    /// sequences it holds, plus the ungrouped and total image counts and the
    /// number of sequences whose images are spread over several groups.
    Groups {
        /// Dataset ID
        dataset_id: String,
    },
    /// Create groups in a dataset. Groups that already exist are returned
    /// unchanged.
    CreateGroups {
        /// Dataset ID
        dataset_id: String,

        /// Names of the groups to create
        #[clap(required = true)]
        names: Vec<String>,
    },
    /// Rename a group. Group IDs are shown by the `groups` and `create-groups`
    /// commands.
    RenameGroup {
        /// Group ID
        group_id: u64,

        /// New group name
        name: String,
    },
    /// Delete a group. Its images become ungrouped.
    DeleteGroup {
        /// Group ID
        group_id: u64,
    },
    /// Randomly split a dataset's samples into groups by percentage, e.g.
    /// `--group train=70 --group val=20 --group test=10`.
    ///
    /// Random splits keep each sequence in one group by default; individual
    /// samples can still be moved to any group.
    ///
    /// By default only ungrouped samples are split. Use --from to redistribute
    /// the samples of existing groups (plus the ungrouped samples unless
    /// --no-ungrouped is given), or --all to split every sample. Reuse the
    /// reported seed to reproduce an assignment. Use --dry-run to preview the
    /// result without changing anything.
    SplitGroups {
        /// Dataset ID
        dataset_id: String,

        /// Target group as NAME=PERCENT, or NAME alone for 100% (repeatable)
        #[clap(long = "group", required = true, value_name = "NAME[=PERCENT]", value_parser = parse_split_target)]
        groups: Vec<SplitTarget>,

        /// Redistribute the samples of these existing groups (comma separated)
        #[clap(long, value_delimiter = ',', conflicts_with = "all")]
        from: Vec<String>,

        /// With --from, leave ungrouped samples out of the split
        #[clap(long, requires = "from")]
        no_ungrouped: bool,

        /// Split every sample in the dataset
        #[clap(long)]
        all: bool,

        /// Seed for a reproducible split
        #[clap(long)]
        seed: Option<String>,

        /// Report the result without changing any assignment
        #[clap(long)]
        dry_run: bool,

        /// Create a version tag with this name after a successful split
        #[clap(long, conflicts_with = "dry_run")]
        tag: Option<String>,
    },
    /// Assign samples or whole sequences to a group, or remove them from
    /// their group with --none.
    #[command(group(
        ArgGroup::new("selection")
            .required(true)
            .args(["samples", "sequences", "from_file"])
    ))]
    SetGroup {
        /// Dataset ID
        dataset_id: String,

        /// Group name (created if missing)
        #[clap(required_unless_present = "none", conflicts_with = "none")]
        group: Option<String>,

        /// Remove the selected samples from their group
        #[clap(long)]
        none: bool,

        /// Sample IDs to assign
        #[clap(long, num_args = 1..)]
        samples: Vec<String>,

        /// Sequence UUIDs whose samples are assigned
        #[clap(long, num_args = 1..)]
        sequences: Vec<String>,

        /// File with one sample ID per line
        #[clap(long)]
        from_file: Option<PathBuf>,
    },
    /// Create a new annotation set for the specified dataset.
    CreateAnnotationSet {
        /// Dataset ID
        dataset_id: String,

        /// Annotation set name
        name: String,

        /// Annotation set description
        #[clap(long)]
        description: Option<String>,
    },
    /// Delete an annotation set by marking it as deleted.
    DeleteAnnotationSet {
        /// Annotation Set ID
        annotation_set_id: String,
    },
    /// Download a dataset to the local filesystem from the EdgeFirst Studio
    /// server.  The dataset ID is required along with an optional output file
    /// path, if none is provided the dataset is downloaded to the current
    /// working directory.
    ///
    /// Valid sensor types: image, lidar.pcd, lidar.png, lidar.jpg, radar.pcd,
    /// radar.png, all. Use "all" to download all sensor types.
    DownloadDataset {
        /// Dataset ID (optional if --list-types is used)
        dataset_id: Option<String>,

        /// Only fetch samples belonging to the provided dataset groups.
        #[clap(long, value_delimiter = ',')]
        groups: Vec<String>,

        /// Fetch the data types for the dataset. Valid types: image, lidar.pcd,
        /// lidar.png, lidar.jpg, radar.pcd, radar.png, all (aliases also accepted:
        /// lidar.depth, depth.png, depthmap, lidar.jpeg, lidar.reflect, pcd, cube).
        /// Use "all" to download all sensor types.
        #[clap(long, default_value = "image", value_delimiter = ',')]
        types: Vec<FileType>,

        /// Output File Path
        #[clap(long)]
        output: Option<PathBuf>,

        /// Download all files to the output directory without creating sequence
        /// subdirectories. Sequence frames are named
        /// `{sequence_name}_{frame}.{ext}` with or without this flag, so
        /// flattening only drops the sequence folder.
        #[clap(long)]
        flatten: bool,

        /// List all valid sensor types and exit.
        #[clap(long)]
        list_types: bool,

        /// Download data from a specific tagged version instead of HEAD
        #[clap(long)]
        tag: Option<String>,
    },
    /// Download dataset annotations to a local file.  This command accompanies
    /// the `DownloadDataset` command and is used to download the annotations
    /// rather than the dataset file samples (images, radar, lidar, etc.).
    ///
    /// The annotations will be fetched into a format matching the output file
    /// extension.  Currently we support `.json` and `.arrow` formats.  The
    /// arrow format is the EdgeFirst Dataset Format and documented at the
    /// following link: https://doc.edgefirst.ai/latest/datasets/format/
    DownloadAnnotations {
        /// Annotation Set ID
        annotation_set_id: String,

        /// Only fetch samples belonging to the provided dataset groups.
        #[clap(long, value_delimiter = ',')]
        groups: Vec<String>,

        /// Annotation types to download: box2d, box3d, polygon, raster.
        /// `mask` and `seg` are accepted as aliases for `polygon` (so
        /// `--types mask` selects vector polygons, not raster masks — use
        /// `raster` for those). Downloads all types if not specified.
        #[clap(long, value_delimiter = ',', value_parser = parse_annotation_type)]
        types: Vec<AnnotationType>,

        /// Output File Path
        output: PathBuf,

        /// Download data from a specific tagged version instead of HEAD
        #[clap(long)]
        tag: Option<String>,
    },
    /// Upload samples to a dataset from images and/or Arrow annotations file.
    /// Supports flexible workflows: images-only, annotations-only, or both.
    /// Arrow file must follow EdgeFirst Dataset Format
    /// (https://doc.edgefirst.ai/latest/datasets/format/).
    ///
    /// Image discovery (if --images not provided):
    /// - Looks for folder named after Arrow file (e.g., "data/" for
    ///   "data.arrow")
    /// - Or folder named "dataset/"
    /// - Or ZIP file with same basename (e.g., "data.zip" for "data.arrow")
    /// - Or "dataset.zip"
    UploadDataset {
        /// Dataset ID to upload samples to
        dataset_id: String,

        /// Path to Arrow file with annotations (EdgeFirst Dataset Format).
        /// If omitted, only images will be uploaded.
        #[clap(long)]
        annotations: Option<PathBuf>,

        /// Path to folder or ZIP containing images.
        /// If omitted, auto-discovers based on Arrow filename or "dataset"
        /// convention.
        #[clap(long)]
        images: Option<PathBuf>,

        /// Annotation Set ID for the annotations.
        /// Required if Arrow file contains annotations.
        #[clap(long)]
        annotation_set_id: Option<String>,

        /// Target group as NAME=PERCENT, or NAME alone to put every uploaded
        /// sample in it (repeatable, e.g. `--group train=70 --group val=20
        /// --group test=10`, or `--group train`). Without --group, each sample
        /// takes its group from the Arrow `group` column when the file has
        /// one. With --group, that column is ignored with a warning and each
        /// uploaded sample is assigned a group at random by these percentages
        /// before it is sent; samples already in the dataset are not changed.
        /// Random assignment keeps each sequence of the upload in one group,
        /// unless the upload has too few sequences to give every group samples:
        /// then sequences are split across groups, with a warning naming them.
        /// Frames added to a sequence the dataset already has are assigned on
        /// their own, with a warning naming those sequences. Individual
        /// samples can still be moved to any group with `set-group`.
        #[clap(long = "group", value_name = "NAME[=PERCENT]", value_parser = parse_split_target)]
        groups: Vec<SplitTarget>,

        /// Seed for a reproducible --group assignment; a random seed is used
        /// and printed when omitted
        #[clap(long, requires = "groups")]
        seed: Option<String>,
    },
    /// List training experiments for the provided project ID (optional).  The
    /// experiments are a method of grouping training sessions together.
    Experiments {
        /// Project ID
        project_id: Option<String>,

        /// Filter experiments by name
        #[clap(long)]
        name: Option<String>,
    },
    /// Retrieve the experiment with the provided ID.
    Experiment {
        /// Experiment ID
        experiment_id: String,
    },
    /// List training sessions for the provided experiment ID (optional).  The
    /// sessions are individual training jobs that can be queried for more
    /// detailed information.
    TrainingSessions {
        /// Optional experiment ID to limit the training sessions.
        experiment_id: Option<String>,

        /// Filter sessions by name
        #[clap(long)]
        name: Option<String>,
    },
    /// Retrieve training session information for the provided session ID.  The
    /// trainer session ID can be either be an integer or a string with the
    /// format t-xxx where xxx is the session ID in hex as shown in the Web UI.
    TrainingSession {
        /// Training Session ID
        training_session_id: String,

        /// List the model parameters for the training session
        #[clap(long, short)]
        model: bool,

        /// List the dataset parameters for the training session
        #[clap(long, short)]
        dataset: bool,

        /// List available artifacts for the training session
        #[clap(long, short)]
        artifacts: bool,

        /// Follow the session's progress with a progress bar until it
        /// finishes, instead of reporting its current state and exiting
        #[clap(long)]
        monitor: bool,
    },
    /// Download an artifact from the provided session ID.  The session ID can
    /// be either be an integer or a string with the format t-xxx where xxx is
    /// the session ID in hex as shown in the Web UI.  The artifact name is the
    /// name of the file to download.  The output file path is optional, if none
    /// is provided the artifact is downloaded to the current working directory.
    DownloadArtifact {
        /// Training Session ID
        session_id: String,

        /// Name of the artifact to download
        name: String,

        /// Optional output file path, otherwise the artifact is downloaded to
        /// the current working directory.
        #[clap(long)]
        output: Option<PathBuf>,
    },
    /// Upload an artifact to the provided training session ID.
    UploadArtifact {
        /// Training Session ID
        session_id: String,

        /// Artifact to upload, the name of the artifact will be the file's
        /// base name unless the name parameter is provided.
        path: PathBuf,

        /// Optional name of the artifact, otherwise the file's base name is
        /// used.
        #[clap(long)]
        name: Option<String>,
    },
    /// Launch a new training session for an experiment.  The session trains
    /// on a single dataset using group-based train/validation splits.  The
    /// dataset tag defaults to the latest version tag, or the dataset's
    /// current state when it has none, and the split groups default to the
    /// dataset's standard "train" and "val" groups.  A Studio-managed
    /// launch is checked against the app's schema and the experiment,
    /// project, dataset, annotation set, groups, tag and weights before
    /// anything is submitted; each problem is printed as "path: message"
    /// and the command exits with status 2.  Use --dry-run to validate the
    /// launch and print the request without submitting it.
    StartTrainingSession {
        /// Project ID owning the experiment and dataset
        project_id: String,

        /// Name for the training task
        #[clap(long)]
        name: String,

        /// Experiment ID the session belongs to
        #[clap(long)]
        experiment_id: String,

        /// Trainer app name or short name (see trainer-schemas command)
        #[clap(long)]
        trainer_type: String,

        /// Dataset ID to train on
        #[clap(long)]
        dataset_id: String,

        /// Annotation set ID providing the ground-truth labels
        #[clap(long)]
        annotation_set_id: String,

        /// Dataset tag to train against, defaults to the latest version tag
        /// or the dataset's current state when it has none
        #[clap(long)]
        tag: Option<String>,

        /// Training split group name, defaults to "train"
        #[clap(long)]
        train_group: Option<String>,

        /// Validation split group name, defaults to "val"
        #[clap(long)]
        val_group: Option<String>,

        /// Trainer parameter as PATH=VALUE, repeatable.  PATH is the dotted
        /// path shown by the trainer-schema command, e.g.
        /// trainer.train.epochs=100.  The value is coerced by the parameter
        /// type; a JSON object sets a whole group, e.g.
        /// trainer={"train":{"epochs":10}}.  Unset parameters take the app's
        /// defaults.  With --local the paths are only nested into objects.
        #[clap(long = "param", value_name = "PATH=VALUE")]
        params: Vec<String>,

        /// Optional display name for the training session
        #[clap(long)]
        session_name: Option<String>,

        /// Optional description for the training session
        #[clap(long)]
        session_description: Option<String>,

        /// Optional source training session ID for transfer-learning weights
        #[clap(long)]
        weights_session: Option<String>,

        /// Artifact file of the weights session to start from, e.g.
        /// best.keras; required with --weights-session unless --local
        #[clap(long, value_name = "FILE")]
        weights_artifact: Option<String>,

        /// Validate the launch and print the request that would be
        /// submitted, then exit without submitting.  Exits with status 2
        /// when the launch fails validation.
        #[clap(long)]
        dry_run: bool,

        /// Create a user-managed session: Studio records the session but
        /// schedules nothing, and the caller runs the training loop and
        /// reports progress and artifacts itself.  The default submits the
        /// session to Studio's cloud runner.
        #[clap(long)]
        local: bool,

        /// Schedule onto the organization's Kubernetes runner.  No Studio
        /// server implements this, so the launch is refused.
        #[clap(long)]
        kubernetes: bool,

        /// Stay attached after launching and follow the session's progress
        /// until it finishes.  Detached launches print the session id
        /// and exit.
        #[clap(long)]
        monitor: bool,
    },
    /// Update the name and/or description of a training session.  At least
    /// one of --name or --description must be provided.
    UpdateTrainingSession {
        /// Training Session ID
        session_id: String,

        /// New session name
        #[clap(long)]
        name: Option<String>,

        /// New session description
        #[clap(long)]
        description: Option<String>,
    },
    /// Delete one or more training sessions.  WARNING: validation sessions
    /// attached to the deleted training sessions are removed as well, along
    /// with all artifacts and checkpoints.
    DeleteTrainingSessions {
        /// Training Session IDs to delete
        #[clap(required = true)]
        session_ids: Vec<String>,
    },
    /// List the trainer apps available on the server.  The reported name is
    /// used with the trainer-schema and start-training-session commands.
    TrainerSchemas,
    /// Show the parameters of a trainer app, one per line with its dotted
    /// path, type and constraints.  The paths are accepted by
    /// start-training-session --param.
    TrainerSchema {
        /// Trainer app name or short name (see trainer-schemas command)
        app: String,

        /// Print the parameters as JSON
        #[clap(long)]
        json: bool,
    },
    /// List all tasks for the current user.
    Tasks {
        /// Retrieve the task stages.
        #[clap(long)]
        stages: bool,

        /// Filter tasks by name
        #[clap(long)]
        name: Option<String>,

        /// Filter tasks by workflow
        #[clap(long)]
        workflow: Option<String>,

        /// Filter tasks by status
        #[clap(long)]
        status: Option<String>,

        /// Filter tasks by manager type
        #[clap(long)]
        manager: Option<String>,
    },
    /// Retrieve information about a specific task.
    Task {
        /// Task ID to retrieve
        task_id: String,

        /// Monitor the task progress until completion
        #[clap(long)]
        monitor: bool,
    },
    /// List validation sessions for the provided project ID.
    ValidationSessions {
        /// Project ID
        project_id: String,
    },
    /// Retrieve validation session information for the provided session ID.
    ValidationSession {
        /// Validation Session ID
        session_id: String,
    },
    /// Update the name and/or description of a validation session.  At
    /// least one of --name or --description must be provided.
    UpdateValidationSession {
        /// Validation Session ID
        session_id: String,

        /// New session name
        #[clap(long)]
        name: Option<String>,

        /// New session description
        #[clap(long)]
        description: Option<String>,
    },
    /// Delete one or more validation sessions.  Only the validation
    /// sessions are removed; the parent training session is never affected.
    DeleteValidationSessions {
        /// Validation Session IDs to delete
        #[clap(required = true)]
        session_ids: Vec<String>,
    },
    /// List the validator schemas available on the server.  Each schema
    /// describes the parameters accepted by the matching validator type.
    ValidatorSchemas {
        /// Only show the schema with this type
        #[clap(long = "type")]
        schema_type: Option<String>,
    },
    /// List all snapshots available to the user.
    Snapshots,
    /// Retrieve snapshot information for the provided snapshot ID.
    Snapshot {
        /// Snapshot ID
        snapshot_id: String,
    },
    /// Create a snapshot from a local file/directory or server-side dataset.
    ///
    /// Supports multiple source types with smart argument interpretation:
    /// - Dataset ID (ds-xxx): Create from server dataset
    /// - Annotation Set ID (as-xxx): Create from annotation set's parent
    ///   dataset
    /// - Local path: Upload MCAP, Arrow manifest, folder, or ZIP file
    ///
    /// Examples:
    ///   edgefirst-client create-snapshot ds-123
    ///   edgefirst-client create-snapshot as-456
    ///   edgefirst-client create-snapshot ./data.mcap
    ///   edgefirst-client create-snapshot ./dataset/
    CreateSnapshot {
        /// Source: dataset ID (ds-xxx), annotation set ID (as-xxx), or local
        /// path
        source: String,

        /// Optional annotation set when source is a dataset ID
        #[clap(long)]
        annotation_set: Option<String>,

        /// Description for the snapshot (auto-generated from source if not
        /// provided)
        #[clap(long, short = 'd')]
        description: Option<String>,

        /// Explicit: treat source as local path (--from-path)
        #[clap(long, conflicts_with = "from_dataset")]
        from_path: bool,

        /// Explicit: treat source as dataset ID (--from-dataset)
        #[clap(long, conflicts_with = "from_path")]
        from_dataset: bool,

        /// Monitor the task progress until completion (server-side only)
        #[clap(long, short = 'm')]
        monitor: bool,
    },
    /// Download a snapshot to local storage.
    DownloadSnapshot {
        /// Snapshot ID
        snapshot_id: String,

        /// Output directory path
        #[clap(long)]
        output: PathBuf,
    },
    /// Restore a snapshot to a dataset in EdgeFirst Studio.
    /// Supports MCAP uploads with optional AGTG (auto-annotation) and
    /// auto-depth generation.
    RestoreSnapshot {
        /// Project ID to restore snapshot into
        project_id: String,

        /// Snapshot ID to restore
        snapshot_id: String,

        /// Topic kinds to import (comma-separated; default: all): camera_jpeg,
        /// camera_h264, radar_pcd, radar_cube, lidar_pcd, lidar_depth_map,
        /// lidar_reflect_map, pose, location
        #[clap(long, value_delimiter = ',', value_parser = NonEmptyStringValueParser::new())]
        topics: Vec<String>,

        /// MCAP topic path that drives the output, one sample per kept message,
        /// for example /camera/h264 (default: the H.264 topic, then the JPEG
        /// topic, then the topic with the most messages)
        #[clap(long)]
        preferred_topic: Option<String>,

        /// Frames per second to import (default: the FPS recorded in the MCAP;
        /// 0 also selects it; Studio servers before 4.7.2 import at 1 FPS
        /// unless an FPS above 0 is given)
        #[clap(long)]
        fps: Option<u64>,

        /// COCO class labels to auto-annotate (comma-separated); omit to import
        /// the annotations stored in the snapshot
        #[clap(long, value_delimiter = ',', value_parser = NonEmptyStringValueParser::new())]
        autolabel: Vec<String>,

        /// Training session (t-xxx) whose model auto-annotates the import;
        /// requires --model-artifact, cannot be combined with --autolabel
        #[clap(long, requires = "model_artifact", conflicts_with = "autolabel")]
        model_session: Option<String>,

        /// ONNX artifact of --model-session to annotate with (see
        /// training-session --artifacts); requires --model-session, cannot be
        /// combined with --autolabel
        #[clap(
            long,
            requires = "model_session",
            conflicts_with = "autolabel",
            value_parser = NonEmptyStringValueParser::new()
        )]
        model_artifact: Option<String>,

        /// Generate depthmaps (Maivin/Raivin cameras only)
        #[clap(long)]
        autodepth: bool,

        /// Existing dataset (ds-xxx) to import into (default: a new dataset)
        #[clap(long)]
        dataset_id: Option<String>,

        /// Annotation set (as-xxx) of --dataset-id to import into (default: a
        /// new annotation set)
        #[clap(long, requires = "dataset_id")]
        annotation_set_id: Option<String>,

        /// Name for a new dataset (default: the snapshot file name); empty means
        /// unset; cannot be combined with --dataset-id
        #[clap(long)]
        dataset_name: Option<String>,

        /// Description for a new dataset; empty means unset; cannot be
        /// combined with --dataset-id
        #[clap(long)]
        dataset_description: Option<String>,

        /// Monitor the restore task progress until completion
        #[clap(long)]
        monitor: bool,
    },
    /// Delete a snapshot from EdgeFirst Studio.
    DeleteSnapshot {
        /// Snapshot ID to delete
        snapshot_id: String,
    },
    /// Generate an Arrow annotation file from a folder of images.
    ///
    /// Creates an Arrow file with null annotations for each image found.
    /// Useful for importing existing image collections into EdgeFirst format.
    ///
    /// The command will:
    /// 1. Scan the folder recursively for image files (JPEG, PNG)
    /// 2. Optionally detect sequence patterns (name_frame.ext)
    /// 3. Create an Arrow file with `name`/`frame` columns only (2026.04
    ///    column-presence conventions — no null geometry columns are
    ///    emitted). No `schema_version` file metadata is written, since
    ///    there's no annotation data to version; run `upload-dataset` or
    ///    `coco-to-arrow` to add annotations before relying on schema
    ///    detection downstream
    ///
    /// Examples:
    ///   edgefirst generate-arrow ./images --output dataset.arrow
    ///   edgefirst generate-arrow ./images -o my_data/my_data.arrow
    /// --detect-sequences
    GenerateArrow {
        /// Folder containing images to process
        folder: PathBuf,

        /// Output Arrow file path
        #[clap(long, short = 'o')]
        output: PathBuf,

        /// Detect sequence patterns (name_frame.ext) in filenames
        #[clap(long, default_value = "true")]
        detect_sequences: bool,
    },
    /// Validate a snapshot directory structure.
    ///
    /// Checks that the directory follows the EdgeFirst Dataset Format:
    /// - Arrow file exists at expected location
    /// - Sensor container directory exists
    /// - All files referenced in Arrow file exist
    ///
    /// Examples:
    ///   edgefirst validate-snapshot ./my_dataset
    ValidateSnapshot {
        /// Snapshot directory to validate
        path: PathBuf,
        // Detailed validation issues are shown via the global -v/--verbose flag;
        // a local `verbose` here collides with the global one and makes clap
        // panic on a type mismatch (global u8 count vs local bool).
    },
    /// Convert COCO annotations to the EdgeFirst Dataset Format.
    ///
    /// Reads a COCO annotation JSON file, ZIP archive, or standard extracted
    /// COCO directory. A directory combines discovered train/val files into
    /// one dataset with inferred groups. The output extension selects Arrow
    /// IPC (`.arrow`) or Parquet (`.parquet`).
    ///
    /// Polygon segmentation is stored in the `polygon` column and RLE
    /// segmentation as lossless 1-bit masks in the `mask` column, unless
    /// --rle-to-polygon is given.
    ///
    /// Examples:
    ///   edgefirst-client coco-to-arrow instances.json -o dataset.arrow
    ///   edgefirst-client coco-to-arrow coco.zip -o dataset.arrow --group train
    ///   edgefirst-client coco-to-arrow instances_val2017.json -o val2017/val2017.arrow --images ~/coco/val2017 --link
    ///   edgefirst-client coco-to-arrow stuff_val2017.json -o stuff/stuff.arrow --group val --rle-to-polygon
    CocoToArrow {
        /// Path to a COCO annotation file, ZIP archive, or extracted directory
        coco_path: PathBuf,

        /// Output EdgeFirst file path (.arrow or .parquet)
        #[clap(long, short = 'o')]
        output: PathBuf,

        /// Include segmentation masks (default: true, use --masks=false to
        /// disable)
        #[clap(long, action = clap::ArgAction::Set, default_value_t = true)]
        masks: bool,

        /// Group name for all samples; overrides directory split inference
        #[clap(long)]
        group: Option<String>,

        /// Stage the referenced images next to the output, producing a
        /// complete offline dataset (annotation file + sibling image folder)
        #[clap(long)]
        images: Option<PathBuf>,

        /// Symlink staged images instead of copying (saves space for large
        /// sets)
        #[clap(long, requires = "images")]
        link: bool,

        /// Trace RLE segmentation to polygon contours instead of storing
        /// 1-bit masks (lossy; EdgeFirst Studio stores only polygons)
        #[clap(long)]
        rle_to_polygon: bool,
    },
    /// Convert VisDrone2019 DET and VID splits to the EdgeFirst Dataset Format.
    ///
    /// Each SPLIT_DIR is an extracted VisDrone2019 split: a DET split holds
    /// annotations/ and images/, a VID split holds annotations/ and
    /// sequences/. Several splits combine into one output; the group is
    /// inferred from a directory name ending in -train, -val, -test-dev or
    /// -test-challenge unless --group is given. The output extension selects
    /// Arrow IPC (.arrow) or Parquet (.parquet).
    ///
    /// Categories 0 (ignored regions) and 11 (others) are dropped unless
    /// --keep-ignored is given; classes 1-10 get label_index 0-9.
    ///
    /// Examples:
    ///   edgefirst-client visdrone-to-arrow VisDrone2019-DET-train VisDrone2019-DET-val -o visdrone-det/visdrone-det.arrow --images
    ///   edgefirst-client visdrone-to-arrow testdev -o testdev/testdev.parquet --group test-dev --images
    ///   edgefirst-client visdrone-to-arrow VisDrone2019-DET-val -o val/val.arrow --keep-ignored
    VisdroneToArrow {
        /// One or more extracted VisDrone2019 split directories
        #[clap(required = true)]
        split_dirs: Vec<PathBuf>,

        /// Output EdgeFirst file path (.arrow or .parquet)
        #[clap(long, short = 'o')]
        output: PathBuf,

        /// Group name for all samples; overrides split inference
        #[clap(long)]
        group: Option<String>,

        /// Stage the split images next to the output, producing a complete
        /// offline dataset (annotation file + sibling image folder)
        #[clap(long)]
        images: bool,

        /// Symlink staged images instead of copying (Unix only; requires
        /// --images)
        #[clap(long, requires = "images")]
        link: bool,

        /// Keep ignored regions and "others" as unlabelled rows flagged
        /// ignore/exclude instead of dropping them
        #[clap(long)]
        keep_ignored: bool,
    },
    /// Convert ADE20K (ADEChallengeData2016) to the EdgeFirst Dataset Format.
    ///
    /// ROOT is the extracted ADEChallengeData2016 directory holding
    /// objectInfo150.txt, images/ and annotations/. Each image becomes one
    /// row whose mask is its label PNG, unchanged: pixel values are class
    /// indices into the file's labels metadata, where 0 is "unlabeled" and is
    /// marked by ignore_index. training becomes group train and validation
    /// becomes group val. The output extension selects Arrow IPC (.arrow) or
    /// Parquet (.parquet).
    ///
    /// Examples:
    ///   edgefirst-client ade20k-to-arrow ADEChallengeData2016 -o ade20k/ade20k.arrow --images
    ///   edgefirst-client ade20k-to-arrow ADEChallengeData2016 -o ade20k-val/ade20k-val.parquet --group val
    Ade20kToArrow {
        /// Extracted ADEChallengeData2016 directory
        root: PathBuf,

        /// Output EdgeFirst file path (.arrow or .parquet)
        #[clap(long, short = 'o')]
        output: PathBuf,

        /// Convert only this group: train or val (default: both)
        #[clap(long)]
        group: Option<String>,

        /// Stage the images next to the output, producing a complete
        /// offline dataset (annotation file + sibling image folder)
        #[clap(long)]
        images: bool,

        /// Symlink staged images instead of copying (Unix only; requires
        /// --images)
        #[clap(long, requires = "images")]
        link: bool,
    },
    /// Convert EdgeFirst Arrow format to COCO annotations.
    ///
    /// Reads an EdgeFirst Arrow file and converts it to COCO JSON format.
    /// Supports bbox and polygon segmentation annotations.
    ///
    /// COCO iscrowd is written from the ignore column. Rows flagged exclude,
    /// and ignore rows without a label, have no COCO equivalent and are
    /// skipped with one warning. category_id is label_index when present.
    ///
    /// Examples:
    ///   edgefirst arrow-to-coco dataset.arrow -o instances.json
    ///   edgefirst arrow-to-coco dataset.arrow -o instances.json --groups
    /// train,val
    ArrowToCoco {
        /// Path to EdgeFirst Arrow file
        arrow_path: PathBuf,

        /// Output COCO JSON file path
        #[clap(long, short = 'o')]
        output: PathBuf,

        /// Include segmentation masks (default: true, use --masks=false to
        /// disable)
        #[clap(long, action = clap::ArgAction::Set, default_value_t = true)]
        masks: bool,

        /// Filter by group names (comma-separated)
        #[clap(long, value_delimiter = ',')]
        groups: Vec<String>,

        /// Pretty-print JSON output
        #[clap(long)]
        pretty: bool,
    },
    /// Import COCO dataset into EdgeFirst Studio.
    ///
    /// COCO datasets must be extracted before import. ZIP archives are not
    /// supported directly - extract annotations and images first.
    ///
    /// You can either specify existing dataset/annotation-set IDs, or use
    /// --name to create a new dataset automatically.
    ///
    /// Setup:
    ///   cd ~/Datasets/COCO
    ///   unzip annotations_trainval2017.zip
    ///   unzip val2017.zip
    ///
    /// Examples:
    ///   # Create new dataset automatically:
    ///   edgefirst import-coco ./coco --project proj-123 --name "COCO 2017"
    ///
    ///   # Use existing dataset:
    ///   edgefirst import-coco ./coco --dataset ds-123 --annotation-set as-456
    ImportCoco {
        /// Path to COCO annotation JSON file or extracted directory
        coco_path: PathBuf,

        /// Project ID (required when creating new dataset with --name)
        #[clap(long, short = 'p')]
        project: Option<String>,

        /// Create new dataset with this name (alternative to --dataset)
        #[clap(long, short = 'n')]
        name: Option<String>,

        /// Description for new dataset (used with --name)
        #[clap(long, short = 'd')]
        description: Option<String>,

        /// Target dataset ID (alternative to --name)
        #[clap(long)]
        dataset: Option<String>,

        /// Target annotation set ID (defaults to first set if not specified)
        #[clap(long)]
        annotation_set: Option<String>,

        /// Group name for samples (auto-detected from filename if not
        /// specified)
        #[clap(long)]
        group: Option<String>,

        /// Include segmentation masks (default: true, use --masks=false to
        /// disable)
        #[clap(long, action = clap::ArgAction::Set, default_value_t = true)]
        masks: bool,

        /// Include images in upload (default: true, use --images=false to
        /// disable)
        #[clap(long, action = clap::ArgAction::Set, default_value_t = true)]
        images: bool,

        /// Batch size for uploads
        #[clap(long, default_value = "100")]
        batch_size: usize,

        /// Maximum concurrent uploads (default: 64)
        #[clap(long, default_value = "64")]
        concurrency: usize,

        /// Verify import instead of uploading (compares local COCO to Studio)
        #[clap(long)]
        verify: bool,

        /// Update annotations on existing samples without re-uploading images.
        /// Use this to add masks to samples that were imported without them,
        /// or to sync updated annotations to Studio.
        #[clap(long)]
        update: bool,
    },
    /// Export EdgeFirst Studio dataset to COCO format.
    ///
    /// Downloads samples and annotations from Studio and converts to COCO
    /// format.
    ///
    /// Examples:
    ///   edgefirst export-coco dataset-123 annset-456 -o instances.json
    ///   edgefirst export-coco dataset-123 annset-456 -o coco.zip --images
    /// --groups train,val
    ExportCoco {
        /// Source dataset ID in Studio
        dataset_id: String,

        /// Source annotation set ID
        annotation_set_id: String,

        /// Output file path (JSON or ZIP)
        #[clap(long, short = 'o')]
        output: PathBuf,

        /// Filter by group names (comma-separated)
        #[clap(long, value_delimiter = ',')]
        groups: Vec<String>,

        /// Include segmentation masks (default: true, use --masks=false to
        /// disable)
        #[clap(long, action = clap::ArgAction::Set, default_value_t = true)]
        masks: bool,

        /// Include images in output (creates ZIP)
        #[clap(long)]
        images: bool,

        /// Pretty-print JSON output
        #[clap(long)]
        pretty: bool,
    },
    /// Migrate an Arrow file from an older schema to the current 2026.10 schema.
    ///
    /// From 2025.10: converts the old NaN-separated `mask` column
    /// (List(Float32)) to the nested `polygon` column (List(List(Float32))).
    /// A Binary raster `mask` column is left unchanged.
    ///
    /// From 2026.04: adds the `ignore` column from the deprecated `iscrowd`
    /// column, keeping `iscrowd` as a mirror.
    ///
    /// Sets `schema_version` to 2026.10 in the file metadata. Files already at
    /// 2026.10 are left unchanged.
    ///
    /// Examples:
    ///   edgefirst migrate dataset.arrow
    ///   edgefirst migrate dataset.arrow --output migrated.arrow
    #[clap(name = "migrate")]
    Migrate {
        /// Path to the input Arrow file
        input: PathBuf,

        /// Output path (defaults to overwriting input)
        #[clap(long)]
        output: Option<PathBuf>,
    },

    /// Dataset version management
    #[clap(subcommand)]
    Version(VersionCommands),

    /// Update missing image dimensions for a dataset.
    ///
    /// Downloads images for samples that are missing width/height metadata,
    /// extracts the dimensions, and updates the server in-place. This is
    /// useful for datasets uploaded before dimension extraction was added.
    ///
    /// Examples:
    ///   edgefirst update-dimensions dataset-123
    UpdateDimensions {
        /// Dataset ID to update
        dataset_id: String,
    },
}

#[derive(Subcommand, PartialEq, Clone, Debug)]
enum VersionCommands {
    /// Manage version tags
    #[clap(subcommand)]
    Tag(TagCommands),

    /// Show changelog entries
    Changelog {
        /// Dataset identifier (e.g. ds-1a2b3c)
        dataset: String,

        /// Start version (tag name or serial number)
        #[clap(long)]
        from: Option<String>,

        /// End version (tag name or serial number)
        #[clap(long)]
        to: Option<String>,

        /// Filter by entity types (comma-separated: image,annotation,label,annotation_set,sensor_data,dataset)
        #[clap(long, value_delimiter = ',')]
        types: Option<Vec<String>>,

        /// Maximum entries to return
        #[clap(long, default_value = "100")]
        limit: u64,
    },

    /// Show current version info
    Current {
        /// Dataset identifier (e.g. ds-1a2b3c)
        dataset: String,
    },

    /// Show dataset summary
    Summary {
        /// Dataset identifier (e.g. ds-1a2b3c)
        dataset: String,
    },
}

#[derive(Subcommand, PartialEq, Clone, Debug)]
enum TagCommands {
    /// Create a new version tag
    Create {
        /// Dataset identifier (e.g. ds-1a2b3c)
        dataset: String,

        /// Tag name
        name: String,

        /// Tag description
        #[clap(long, short)]
        description: Option<String>,
    },

    /// List all tags for a dataset
    List {
        /// Dataset identifier (e.g. ds-1a2b3c)
        dataset: String,
    },

    /// Get details of a specific tag
    Get {
        /// Dataset identifier (e.g. ds-1a2b3c)
        dataset: String,

        /// Tag name
        name: String,
    },

    /// Delete a version tag
    Delete {
        /// Dataset identifier (e.g. ds-1a2b3c)
        dataset: String,

        /// Tag name
        name: String,
    },

    /// Restore dataset to a tagged state
    Restore {
        /// Dataset identifier (e.g. ds-1a2b3c)
        dataset: String,

        /// Tag name
        name: String,
    },
}

// Command handler functions

async fn handle_version(client: &Client) -> Result<(), Error> {
    let version = client.version().await?;
    println!(
        "EdgeFirst Studio Server [{}]: {} Client: {}",
        client.url(),
        version,
        env!("CARGO_PKG_VERSION")
    );
    Ok(())
}

async fn handle_login(
    client: Client,
    username: Option<String>,
    password: Option<String>,
) -> Result<(), Error> {
    let (username, password) = match (username, password) {
        (Some(username), Some(password)) => (username, password),
        (Some(username), None) => {
            let password = Password::new("EdgeFirst Studio Password")
                .with_display_mode(PasswordDisplayMode::Masked)
                .without_confirmation()
                .prompt()
                .unwrap();
            (username, password)
        }
        _ => {
            let username = Password::new("EdgeFirst Studio Username")
                .with_display_mode(PasswordDisplayMode::Full)
                .without_confirmation()
                .prompt()
                .unwrap();
            let password = Password::new("EdgeFirst Studio Password")
                .with_display_mode(PasswordDisplayMode::Masked)
                .without_confirmation()
                .prompt()
                .unwrap();
            (username, password)
        }
    };

    let client = client.with_login(&username, &password).await?;
    client.save_token().await?;

    let username = client.username().await?;
    let expires = client.token_expiration().await?;

    println!("Successfully logged into EdgeFirst Studio as {}", username);
    println!("Token for {} expires at {}", client.url(), expires);

    Ok(())
}

async fn handle_logout(client: &Client) -> Result<(), Error> {
    client.logout().await?;
    println!("Successfully logged out of EdgeFirst Studio");
    Ok(())
}

async fn handle_sleep(seconds: u64) -> Result<(), Error> {
    println!("Sleeping for {} seconds...", seconds);
    tokio::time::sleep(tokio::time::Duration::from_secs(seconds)).await;
    println!("Sleep complete");
    Ok(())
}

async fn handle_token(client: &Client) -> Result<(), Error> {
    let token = client.token().await;
    println!("{}", token);
    Ok(())
}

async fn handle_organization(client: &Client) -> Result<(), Error> {
    let org = client.organization().await?;
    println!(
        "Username: {}\nOrganization: {}\nID: {}",
        client.username().await?,
        org.name(),
        org.id(),
    );
    // org.get only exposes `latest_credit`; the spendable balance (credits +
    // funds) comes from the accounting usage summary. Fall back to the legacy
    // credit field if that call fails so the basic command still works.
    match client.usage_summary().await {
        Ok(usage) => println!(
            "Credits: {:.2}\nFunds: {:.2}\nTotal available: {:.2}",
            usage.credits(),
            usage.funds(),
            usage.total(),
        ),
        Err(err) => {
            println!("Credits: {}", org.credits());
            eprintln!("Warning: could not fetch funds/total: {err}");
        }
    }
    Ok(())
}

async fn handle_projects(client: &Client, name: Option<String>) -> Result<(), Error> {
    let projects = client.projects(name.as_deref()).await?;
    for project in projects {
        println!(
            "[{}] {}: {}",
            project.id(),
            project.name(),
            project.description()
        );
    }
    Ok(())
}

async fn handle_project(client: &Client, project_id: String) -> Result<(), Error> {
    let project = client.project(project_id.try_into()?).await?;
    println!(
        "[{}] {}: {}",
        project.id(),
        project.name(),
        project.description()
    );
    Ok(())
}

async fn print_dataset_details(
    client: &Client,
    dataset: &Dataset,
    show_labels: bool,
    show_annotation_sets: bool,
) -> Result<(), Error> {
    println!(
        "[{}] {}: {}",
        dataset.id(),
        dataset.name(),
        dataset.description()
    );

    if show_labels {
        let labels = client.labels(dataset.id(), None).await?;
        println!("Labels:");
        for label in labels {
            println!("    [{}] {}", label.id(), label.name());
        }
    }

    if show_annotation_sets {
        let annotation_sets = client.annotation_sets(dataset.id(), None).await?;
        println!("Annotation Sets:");
        for annotation_set in annotation_sets {
            println!(
                "[{}] {}: {}",
                annotation_set.id(),
                annotation_set.name(),
                annotation_set.description(),
            );
        }
    }
    Ok(())
}

async fn handle_datasets(
    client: &Client,
    project_id: Option<String>,
    annotation_sets: bool,
    labels: bool,
    name: Option<String>,
) -> Result<(), Error> {
    if let Some(project_id) = project_id {
        let datasets = client
            .datasets(project_id.try_into()?, name.as_deref())
            .await?;
        for dataset in datasets {
            print_dataset_details(client, &dataset, labels, annotation_sets).await?;
        }
    } else {
        let projects = client.projects(None).await?;
        for project in projects {
            let datasets = client.datasets(project.id(), name.as_deref()).await?;
            for dataset in datasets {
                println!(
                    "[{}] {}: {}",
                    dataset.id(),
                    dataset.name(),
                    dataset.description()
                );
            }
        }
    }
    Ok(())
}

async fn handle_dataset(
    client: &Client,
    dataset_id: String,
    annotation_sets: bool,
    labels: bool,
    groups: bool,
) -> Result<(), Error> {
    let dataset_id_parsed: edgefirst_client::DatasetID = dataset_id.clone().try_into()?;
    let dataset = client.dataset(dataset_id_parsed).await?;
    println!(
        "[{}] {}: {}",
        dataset.id(),
        dataset.name(),
        dataset.description()
    );

    if labels {
        let labels = client.labels(dataset_id_parsed, None).await?;
        println!("Labels:");
        for label in labels {
            println!("    [{}] {}", label.id(), label.name());
        }
    }

    if groups {
        let groups = client.groups(dataset_id_parsed).await?;
        println!("Groups:");
        for group in groups {
            println!("    [{}] {}", group.id, group.name);
        }
    }

    if annotation_sets {
        let annotation_sets = client.annotation_sets(dataset_id_parsed, None).await?;
        println!("Annotation Sets:");
        for annotation_set in annotation_sets {
            println!(
                "[{}] {}: {}",
                annotation_set.id(),
                annotation_set.name(),
                annotation_set.description(),
            );
        }
    }
    Ok(())
}

async fn handle_create_dataset(
    client: &Client,
    project_id: String,
    name: String,
    description: Option<String>,
) -> Result<(), Error> {
    let project_id: edgefirst_client::ProjectID = project_id.try_into()?;
    let dataset_id = client
        .create_dataset(
            project_id.to_string().as_str(),
            &name,
            description.as_deref(),
        )
        .await?;
    println!("Created dataset with ID: {}", dataset_id);
    Ok(())
}

async fn handle_delete_dataset(client: &Client, dataset_id: String) -> Result<(), Error> {
    let dataset_id: edgefirst_client::DatasetID = dataset_id.try_into()?;
    client.delete_dataset(dataset_id).await?;
    println!("Dataset {} marked as deleted", dataset_id);
    Ok(())
}

async fn handle_recycle_bin(client: &Client) -> Result<(), Error> {
    for item in client.recycle_bin().await? {
        println!(
            "[{}] {} (deleted {})",
            item.id(),
            item.name(),
            item.deleted().to_rfc3339()
        );
    }
    Ok(())
}

async fn handle_purge_recycle_bin(client: &Client, item_ids: Vec<String>) -> Result<(), Error> {
    let ids = item_ids
        .iter()
        .map(|id| id.parse::<edgefirst_client::RecycleBinItemID>())
        .collect::<Result<Vec<_>, _>>()?;
    client.purge_recycle_bin(&ids).await?;
    for id in ids {
        println!("Purged {}", id);
    }
    Ok(())
}

async fn handle_delete_samples(
    client: &Client,
    dataset_id: String,
    sample_ids: Vec<String>,
) -> Result<(), Error> {
    let dataset_id: edgefirst_client::DatasetID = dataset_id.try_into()?;
    let sample_ids: Vec<edgefirst_client::SampleID> = sample_ids
        .into_iter()
        .map(TryInto::try_into)
        .collect::<Result<Vec<_>, _>>()?;
    client.delete_samples(dataset_id, &sample_ids).await?;
    for id in &sample_ids {
        println!(
            "Deleting sample {} (server processes this asynchronously)",
            id
        );
    }
    Ok(())
}

async fn handle_create_annotation_set(
    client: &Client,
    dataset_id: String,
    name: String,
    description: Option<String>,
) -> Result<(), Error> {
    let dataset_id: edgefirst_client::DatasetID = dataset_id.try_into()?;
    let annotation_set_id = client
        .create_annotation_set(dataset_id, &name, description.as_deref())
        .await?;
    println!("Created annotation set with ID: {}", annotation_set_id);
    Ok(())
}

async fn handle_delete_annotation_set(
    client: &Client,
    annotation_set_id: String,
) -> Result<(), Error> {
    let annotation_set_id: edgefirst_client::AnnotationSetID = annotation_set_id.try_into()?;
    client.delete_annotation_set(annotation_set_id).await?;
    println!("Annotation set {} marked as deleted", annotation_set_id);
    Ok(())
}

async fn handle_download_dataset(
    client: &Client,
    dataset_id: String,
    groups: Vec<String>,
    types: Vec<edgefirst_client::FileType>,
    output: PathBuf,
    flatten: bool,
    tag: Option<String>,
) -> Result<(), Error> {
    use indicatif::{ProgressBar, ProgressStyle};
    use tokio::sync::mpsc;

    let bar = ProgressBar::new(0);
    bar.set_style(
        ProgressStyle::with_template(
            "[{elapsed_precise} ETA: {eta}] {msg} {wide_bar:.yellow} {human_pos}/{human_len}",
        )
        .unwrap()
        .progress_chars("█▇▆▅▄▃▂▁  "),
    );
    bar.set_message("Starting");

    let (tx, mut rx) = mpsc::channel::<Progress>(1);

    tokio::spawn(async move {
        while let Some(progress) = rx.recv().await {
            // Use status field if present, otherwise default message
            let msg = progress.status.as_deref().unwrap_or("Downloading");
            bar.set_message(msg.to_string());
            if progress.total > 0 {
                bar.set_length(progress.total as u64);
                bar.set_position(progress.current as u64);
            }
        }
        bar.finish_with_message("Done");
    });

    client
        .download_dataset(
            dataset_id.try_into()?,
            &groups,
            &types,
            output,
            flatten,
            Some(tx),
            tag.as_deref(),
        )
        .await?;
    Ok(())
}

/// clap value parser for the `download-annotations --types` flag.
///
/// The library's `AnnotationType: From<String>` impl is intentionally
/// infallible — it defaults unknown input to `Box2d` for backward
/// compatibility — and clap would otherwise select it, silently turning a
/// typo like `--types keypiont` into `box2d`. Parsing through the fallible
/// `TryFrom<&str>` here rejects unknown values instead, matching how
/// `download-dataset`'s `FileType` types are validated.
///
/// Note the token mapping: `polygon` (aliases `mask`, `seg`) selects vector
/// polygons, while `raster` selects the distinct raster pixel-mask type.
fn parse_annotation_type(value: &str) -> Result<AnnotationType, String> {
    AnnotationType::try_from(value).map_err(|_| {
        format!(
            "invalid annotation type '{value}': valid types are box2d, box3d, \
             polygon, raster (mask and seg are aliases for polygon)"
        )
    })
}

async fn handle_download_annotations(
    client: &Client,
    annotation_set_id: String,
    groups: Vec<String>,
    types: Vec<edgefirst_client::AnnotationType>,
    output: PathBuf,
    tag: Option<String>,
) -> Result<(), Error> {
    use indicatif::{ProgressBar, ProgressStyle};
    use std::io::Write;
    use tokio::sync::mpsc;

    let bar = ProgressBar::new(0);
    bar.set_style(
        ProgressStyle::with_template(
            "[{elapsed_precise} ETA: {eta}] {msg}: {wide_bar:.yellow} {human_pos}/{human_len}",
        )
        .unwrap()
        .progress_chars("█▇▆▅▄▃▂▁  "),
    );

    let (tx, mut rx) = mpsc::channel::<Progress>(1);

    tokio::spawn(async move {
        while let Some(progress) = rx.recv().await {
            if progress.total > 0 {
                bar.set_length(progress.total as u64);
                bar.set_position(progress.current as u64);
            }
        }
    });

    // Get the dataset_id from the annotation set
    let annotation_set_id = annotation_set_id.try_into()?;
    let annotation_set = client.annotation_set(annotation_set_id).await?;
    // `annotation_set()` is a HEAD-scoped lookup by ID, so dataset_id is
    // always populated here; None would mean a malformed server response.
    let dataset_id = annotation_set.dataset_id().ok_or(Error::InvalidResponse)?;

    let format = output
        .extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| ext.to_lowercase());

    match format {
        Some(ext) if ext == "json" => {
            let annotations = client
                .annotations(annotation_set_id, &groups, &types, Some(tx), tag.as_deref())
                .await?;
            let mut file = File::create(&output)?;
            file.write_all(serde_json::to_string_pretty(&annotations)?.as_bytes())?;
        }
        Some(ext) if ext == "arrow" => {
            #[cfg(feature = "polars")]
            {
                use polars::{io::SerWriter as _, prelude::IpcWriter};

                let mut df = client
                    .samples_dataframe(
                        dataset_id,
                        Some(annotation_set_id),
                        &groups,
                        &types,
                        Some(tx),
                        tag.as_deref(),
                    )
                    .await?;
                IpcWriter::new(File::create(output).unwrap())
                    .finish(&mut df)
                    .unwrap();
            }
            #[cfg(not(feature = "polars"))]
            {
                return Err(Error::FeatureNotEnabled("polars".to_owned()));
            }
        }
        _ => {
            return Err(Error::InvalidParameters(format!(
                "Unsupported output format: {:?}",
                format
            )));
        }
    }
    Ok(())
}

#[cfg(feature = "polars")]
fn find_image_folder(base_dir: &std::path::Path, name: &str) -> Option<PathBuf> {
    let folder = base_dir.join(name);
    if folder.exists() && folder.is_dir() {
        Some(folder)
    } else {
        None
    }
}
#[cfg(feature = "polars")]
fn find_image_zip(base_dir: &std::path::Path, name: &str) -> Option<PathBuf> {
    let zip_file = base_dir.join(format!("{}.zip", name));
    if zip_file.exists() {
        Some(zip_file)
    } else {
        None
    }
}

#[cfg(feature = "polars")]
fn find_image_source(arrow_path: &Path) -> Result<PathBuf, Error> {
    use std::path::Path;

    let arrow_dir = arrow_path.parent().unwrap_or_else(|| Path::new("."));
    let arrow_stem = arrow_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("dataset");

    let mut tried_paths = Vec::new();

    // Try folder with arrow basename
    if let Some(folder) = find_image_folder(arrow_dir, arrow_stem) {
        return Ok(folder);
    }
    tried_paths.push(arrow_dir.join(arrow_stem).display().to_string() + "/");

    // Try folder with "dataset" name
    if let Some(folder) = find_image_folder(arrow_dir, "dataset") {
        return Ok(folder);
    }
    tried_paths.push(arrow_dir.join("dataset").display().to_string() + "/");

    // Try zip with arrow basename
    if let Some(zip) = find_image_zip(arrow_dir, arrow_stem) {
        return Ok(zip);
    }
    tried_paths.push(
        arrow_dir
            .join(format!("{}.zip", arrow_stem))
            .display()
            .to_string(),
    );

    // Try zip with "dataset" name
    if let Some(zip) = find_image_zip(arrow_dir, "dataset") {
        return Ok(zip);
    }
    tried_paths.push(arrow_dir.join("dataset.zip").display().to_string());

    Err(Error::InvalidParameters(format!(
        "Could not find images. Tried:\n  - {}\nPlease specify --images explicitly.",
        tried_paths.join("\n  - ")
    )))
}

#[cfg(feature = "polars")]
fn determine_images_path(
    annotations: &Option<PathBuf>,
    images: &Option<PathBuf>,
) -> Result<PathBuf, Error> {
    let images_path = if let Some(img_path) = images {
        img_path.clone()
    } else if let Some(arrow_path) = annotations {
        find_image_source(arrow_path)?
    } else {
        return Err(Error::InvalidParameters(
            "When --annotations is not provided, --images must be specified".to_owned(),
        ));
    };

    if !images_path.exists() {
        return Err(Error::InvalidParameters(format!(
            "Images path does not exist: {}",
            images_path.display()
        )));
    }

    Ok(images_path)
}

/// Extract a 2D bounding box from a DataFrame row.
///
/// Attempts to read the "box2d" column as an array of f32 values at the
/// specified row index. If successful and the array contains at least 4
/// values, converts from center-based format (cx, cy, width, height) to
/// corner-based format (x, y, width, height) and returns a Box2d.
///
/// Returns Ok(None) if the column doesn't exist, has wrong type, or
/// insufficient data.
#[cfg(feature = "polars")]
fn parse_box2d_from_dataframe(
    df: &polars::prelude::DataFrame,
    idx: usize,
) -> Result<Option<edgefirst_client::Box2d>, Error> {
    // Try to get the box2d column
    let box2d_col = match df.column("box2d") {
        Ok(col) => col,
        Err(_) => return Ok(None),
    };

    let extract_coords = |series: polars::prelude::Series| -> Option<Vec<f32>> {
        if let Ok(vals) = series.f32() {
            return Some(vals.iter().flatten().collect());
        }

        if let Ok(vals) = series.f64() {
            return Some(vals.iter().flatten().map(|v| v as f32).collect());
        }

        None
    };

    let coords = if let Ok(array_chunked) = box2d_col.array() {
        array_chunked
            .get_as_series(idx)
            .and_then(|series| extract_coords(series.clone()))
    } else if let Ok(list_chunked) = box2d_col.list() {
        list_chunked
            .get_as_series(idx)
            .and_then(|series| extract_coords(series.clone()))
    } else {
        None
    };

    let coords = match coords {
        Some(values) => values,
        None => return Ok(None),
    };

    if coords.len() >= 4 {
        // Convert from center-based (cx, cy, w, h) to corner-based (x, y, w, h)
        let cx = coords[0];
        let cy = coords[1];
        let w = coords[2];
        let h = coords[3];
        let x = cx - w / 2.0;
        let y = cy - h / 2.0;
        let bbox = edgefirst_client::Box2d::new(x, y, w, h);
        return Ok(Some(bbox));
    }

    Ok(None)
}

/// Extract a 3D bounding box from a DataFrame row.
///
/// Attempts to read the "box3d" column as an array of f32 values at the
/// specified row index. If successful and the array contains at least 6
/// values (x, y, z, width, height, depth), returns a Box3d.
///
/// Returns Ok(None) if the column doesn't exist, has wrong type, or
/// insufficient data.
#[cfg(feature = "polars")]
fn parse_box3d_from_dataframe(
    df: &polars::prelude::DataFrame,
    idx: usize,
) -> Result<Option<edgefirst_client::Box3d>, Error> {
    // Try to get the box3d column
    let box3d_col = match df.column("box3d") {
        Ok(col) => col,
        Err(_) => return Ok(None),
    };

    let extract_coords = |series: polars::prelude::Series| -> Option<Vec<f32>> {
        if let Ok(vals) = series.f32() {
            return Some(vals.iter().flatten().collect());
        }

        if let Ok(vals) = series.f64() {
            return Some(vals.iter().flatten().map(|v| v as f32).collect());
        }

        None
    };

    let coords = if let Ok(array_chunked) = box3d_col.array() {
        array_chunked
            .get_as_series(idx)
            .and_then(|series| extract_coords(series.clone()))
    } else if let Ok(list_chunked) = box3d_col.list() {
        list_chunked
            .get_as_series(idx)
            .and_then(|series| extract_coords(series.clone()))
    } else {
        None
    };

    let coords = match coords {
        Some(values) => values,
        None => return Ok(None),
    };

    if coords.len() >= 6 {
        let box3d = edgefirst_client::Box3d::new(
            coords[0], coords[1], coords[2], coords[3], coords[4], coords[5],
        );
        return Ok(Some(box3d));
    }

    Ok(None)
}

/// Extract a polygon from a DataFrame row.
///
/// Reads polygon data in two formats, trying the newer format first:
///
/// 1. **2026.04 format** (`polygon` column): `List(List(Float32))` where the
///    outer list contains rings and each inner list has interleaved
///    `[x1, y1, x2, y2, ...]` coordinates.
/// 2. **2025.10 legacy format** (`mask` column): `List(Float32)` with
///    NaN-separated flat coordinates (`x1, y1, x2, y2, NaN, x3, y3, ...`).
///
/// Returns `Ok(None)` if neither column exists, has the wrong type, or
/// contains insufficient data.
#[cfg(feature = "polars")]
fn parse_polygon_from_dataframe(
    df: &polars::prelude::DataFrame,
    idx: usize,
) -> Result<Option<edgefirst_client::Polygon>, Error> {
    // 1. Try the 2026.04 "polygon" column: List(List(Float32))
    if let Ok(polygon_col) = df.column("polygon")
        && let Ok(outer_list) = polygon_col.list()
        && let Some(rings_series) = outer_list.get_as_series(idx)
        && let Ok(inner_list) = rings_series.list()
    {
        let mut rings: Vec<Vec<(f32, f32)>> = Vec::new();
        for ring_idx in 0..inner_list.len() {
            if let Some(ring_series) = inner_list.get_as_series(ring_idx) {
                let coords: Vec<f32> = if let Ok(v) = ring_series.f32() {
                    v.iter().flatten().collect()
                } else if let Ok(v) = ring_series.f64() {
                    v.iter().flatten().map(|val| val as f32).collect()
                } else {
                    continue;
                };
                let points: Vec<(f32, f32)> = coords
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|[x, y]| (*x, *y))
                    .collect();
                if !points.is_empty() {
                    rings.push(points);
                }
            }
        }
        if !rings.is_empty() {
            return Ok(Some(edgefirst_client::Polygon::new(rings)));
        }
    }

    // 2. Fall back to 2025.10 legacy "mask" column: List(Float32) with NaN separators
    if let Ok(mask_col) = df.column("mask")
        && let Ok(list_chunked) = mask_col.list()
        && let Some(mask_series) = list_chunked.get_as_series(idx)
    {
        let coords: Vec<f32> = if let Ok(values) = mask_series.f32() {
            values.iter().flatten().collect()
        } else if let Ok(values) = mask_series.f64() {
            values.iter().flatten().map(|val| val as f32).collect()
        } else {
            return Ok(None);
        };
        if !coords.is_empty() {
            let rings = edgefirst_client::unflatten_polygon_coordinates(&coords);
            if !rings.is_empty() {
                return Ok(Some(edgefirst_client::Polygon::new(rings)));
            }
        }
    }

    Ok(None)
}

/// Sensor file types and their expected extensions for EdgeFirst Dataset
/// Format. Maps server API type name to file extension pattern.
#[cfg(feature = "polars")]
const SENSOR_FILE_TYPES: &[(&str, &str)] = &[
    ("lidar.pcd", ".lidar.pcd"),
    ("lidar.depth", ".lidar.png"),
    ("lidar.reflect", ".lidar.jpg"),
    ("radar.pcd", ".radar.pcd"),
    ("radar.png", ".radar.png"),
];

/// Index of sensor files that can be backed by either a directory or a ZIP
/// archive.
///
/// This abstraction allows the upload workflow to work with both file sources
/// without extracting ZIP archives to disk.
#[cfg(feature = "polars")]
#[derive(Debug)]
enum SensorFileIndex {
    /// Files stored in a directory on disk.
    Directory {
        index: std::collections::HashMap<String, Vec<PathBuf>>,
        /// The same files keyed by [`frame_normalized_name`], consulted only
        /// when `index` has no exact match.
        frames: std::collections::HashMap<String, Vec<PathBuf>>,
    },
    /// Files stored in a ZIP archive (read directly without extraction).
    Zip {
        archive_path: PathBuf,
        /// Maps sample names to ZIP entry names.
        index: std::collections::HashMap<String, Vec<String>>,
        /// The same entries keyed by [`frame_normalized_name`], consulted
        /// only when `index` has no exact match.
        frames: std::collections::HashMap<String, Vec<String>>,
    },
}

#[cfg(feature = "polars")]
impl SensorFileIndex {
    /// Returns true if this index is backed by a ZIP archive.
    fn is_zip(&self) -> bool {
        matches!(self, SensorFileIndex::Zip { .. })
    }

    /// Get the ZIP archive path if this is a ZIP-backed index.
    fn archive_path(&self) -> Option<&Path> {
        match self {
            SensorFileIndex::Zip { archive_path, .. } => Some(archive_path),
            _ => None,
        }
    }

    /// Find the image entry name without reading bytes (for parallel
    /// resolution). Returns (entry_name, filename) for ZIP, (path_str,
    /// filename) for Directory. `sequence_frame` enables the zero-padding
    /// insensitive match of [`Self::lookup_image`]; standalone samples match
    /// exactly.
    fn find_image_entry(
        &self,
        sample_name: &str,
        sequence_frame: bool,
    ) -> Result<(String, String), Error> {
        const EXTENSIONS: &[&str] = &[
            ".camera.jpg",
            ".camera.jpeg",
            ".camera.png",
            ".jpg",
            ".jpeg",
            ".png",
        ];

        match self {
            SensorFileIndex::Directory { index, frames } => {
                match Self::lookup_image(index, frames, sample_name, sequence_frame, EXTENSIONS)? {
                    Some((candidate, path)) => {
                        let path_str = path.to_str().unwrap().to_string();
                        let filename = path
                            .file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or(&candidate)
                            .to_string();
                        Ok((path_str, filename))
                    }
                    None => Err(Error::MissingImages(format!(
                        "No image found for sample '{}'",
                        sample_name
                    ))),
                }
            }
            SensorFileIndex::Zip { index, frames, .. } => {
                match Self::lookup_image(index, frames, sample_name, sequence_frame, EXTENSIONS)? {
                    Some((_, entry)) => {
                        let filename = std::path::Path::new(entry)
                            .file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or(entry)
                            .to_string();
                        Ok((entry.clone(), filename))
                    }
                    None => Err(Error::MissingImages(format!(
                        "No image found for sample '{}' in ZIP",
                        sample_name
                    ))),
                }
            }
        }
    }

    /// Looks `{sample_name}{ext}` up for each of `extensions`, first by exact
    /// name and then, for a sequence frame whose name matched no extension
    /// exactly, ignoring zero-padding of the frame number (`seq_42` finds
    /// `seq_042.camera.jpeg`). Standalone names are matched exactly only:
    /// `photo_1` and `photo_01` are different samples. Returns the matched
    /// candidate name and file; more than one file for a candidate is an
    /// error.
    fn lookup_image<'a, T: std::fmt::Debug>(
        index: &'a std::collections::HashMap<String, Vec<T>>,
        frames: &'a std::collections::HashMap<String, Vec<T>>,
        sample_name: &str,
        sequence_frame: bool,
        extensions: &[&str],
    ) -> Result<Option<(String, &'a T)>, Error> {
        let passes: &[bool] = if sequence_frame {
            &[false, true]
        } else {
            &[false]
        };
        for &normalized in passes {
            for ext in extensions {
                let mut candidate = format!("{}{}", sample_name, ext);
                let found = if normalized {
                    let Some(key) = frame_normalized_name(&candidate) else {
                        continue;
                    };
                    candidate = key;
                    frames.get(&candidate)
                } else {
                    index.get(&candidate)
                };
                match found.map(Vec::as_slice) {
                    None | Some([]) => continue,
                    Some([only]) => return Ok(Some((candidate, only))),
                    Some(many) => {
                        return Err(Error::InvalidParameters(format!(
                            "Multiple image matches found for '{}': {:?}",
                            candidate, many
                        )));
                    }
                }
            }
        }
        Ok(None)
    }

    /// Find a sensor entry name without reading bytes (for parallel
    /// resolution). Returns Some((entry_name, filename)) if found.
    /// `sequence_frame` has the meaning it has for [`Self::find_image_entry`].
    fn find_sensor_entry(
        &self,
        sample_name: &str,
        extension: &str,
        sequence_frame: bool,
    ) -> Option<(String, String)> {
        let candidate = format!("{}{}", sample_name, extension);
        let normalized = sequence_frame
            .then(|| frame_normalized_name(&candidate))
            .flatten();

        match self {
            SensorFileIndex::Directory { index, frames } => {
                if let Some(paths) = index
                    .get(&candidate)
                    .or_else(|| normalized.as_ref().and_then(|k| frames.get(k)))
                    && paths.len() == 1
                {
                    let path_str = paths[0].to_str().unwrap().to_string();
                    let filename = paths[0]
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or(&candidate)
                        .to_string();
                    return Some((path_str, filename));
                }
                None
            }
            SensorFileIndex::Zip { index, frames, .. } => {
                if let Some(entries) = index
                    .get(&candidate)
                    .or_else(|| normalized.as_ref().and_then(|k| frames.get(k)))
                    && entries.len() == 1
                {
                    let filename = std::path::Path::new(&entries[0])
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or(&entries[0])
                        .to_string();
                    return Some((entries[0].clone(), filename));
                }
                None
            }
        }
    }
}

/// Parse the size column [width, height] from an Arrow DataFrame row.
/// Returns (Option<width>, Option<height>).
#[cfg(feature = "polars")]
fn parse_size_from_dataframe(
    df: &polars::prelude::DataFrame,
    idx: usize,
) -> (Option<u32>, Option<u32>) {
    use polars::prelude::*;

    let size_col = match df.column("size") {
        Ok(col) => col,
        Err(_) => return (None, None),
    };

    // Try to extract as array of u32
    let extract_size = |series: Series| -> Option<Vec<u32>> {
        if let Ok(vals) = series.u32() {
            return Some(vals.iter().flatten().collect());
        }
        // Try u64 and convert
        if let Ok(vals) = series.u64() {
            return Some(vals.iter().flatten().map(|v| v as u32).collect());
        }
        // Try f32 and convert
        if let Ok(vals) = series.f32() {
            return Some(vals.iter().flatten().map(|v| v as u32).collect());
        }
        None
    };

    let coords = if let Ok(array_chunked) = size_col.array() {
        array_chunked
            .get_as_series(idx)
            .and_then(|series| extract_size(series.clone()))
    } else if let Ok(list_chunked) = size_col.list() {
        list_chunked
            .get_as_series(idx)
            .and_then(|series| extract_size(series.clone()))
    } else {
        None
    };

    match coords {
        Some(values) if values.len() >= 2 => (Some(values[0]), Some(values[1])),
        _ => (None, None),
    }
}

/// Parse the location [lat, lon] and pose [roll, pitch, yaw] columns from an
/// Arrow DataFrame row into a Location struct.
#[cfg(feature = "polars")]
fn parse_location_from_dataframe(
    df: &polars::prelude::DataFrame,
    idx: usize,
) -> Option<edgefirst_client::Location> {
    use polars::prelude::*;

    let extract_floats = |col: &Column, idx: usize| -> Option<Vec<f64>> {
        let extract_from_series = |series: Series| -> Option<Vec<f64>> {
            if let Ok(vals) = series.f32() {
                return Some(vals.iter().flatten().map(|v| v as f64).collect());
            }
            if let Ok(vals) = series.f64() {
                return Some(vals.iter().flatten().collect());
            }
            None
        };

        if let Ok(array_chunked) = col.array() {
            array_chunked
                .get_as_series(idx)
                .and_then(|series| extract_from_series(series.clone()))
        } else if let Ok(list_chunked) = col.list() {
            list_chunked
                .get_as_series(idx)
                .and_then(|series| extract_from_series(series.clone()))
        } else {
            None
        }
    };

    // Parse location [lat, lon]
    let gps = df
        .column("location")
        .ok()
        .and_then(|col| extract_floats(col, idx))
        .and_then(|coords| {
            if coords.len() >= 2 {
                Some(edgefirst_client::GpsData {
                    lat: coords[0],
                    lon: coords[1],
                })
            } else {
                None
            }
        });

    // Parse pose [roll, pitch, yaw]
    let imu = df
        .column("pose")
        .ok()
        .and_then(|col| extract_floats(col, idx))
        .and_then(|coords| {
            if coords.len() >= 3 {
                Some(edgefirst_client::ImuData {
                    roll: coords[0],
                    pitch: coords[1],
                    yaw: coords[2],
                })
            } else {
                None
            }
        });

    if gps.is_some() || imu.is_some() {
        Some(edgefirst_client::Location { gps, imu })
    } else {
        None
    }
}

/// Gives each sample a random UUID and the `sequence_uuid` of its sequence
/// in the dataset (see [`Client::assign_sequence_uuids`]). Grouping batches
/// by sequence needs the UUIDs before upload.
///
/// These UUIDs are only set during upload and are not persisted to Arrow/JSON
/// files as they are internal Studio details.
async fn generate_upload_uuids(
    client: &Client,
    samples: &mut [edgefirst_client::Sample],
    dataset_id: edgefirst_client::DatasetID,
) -> Result<(), Error> {
    for sample in samples.iter_mut() {
        sample.uuid = Some(uuid::Uuid::new_v4().to_string());
    }
    client.assign_sequence_uuids(dataset_id, samples).await
}

/// Parse annotations from an Arrow IPC file into a sample map.
///
/// Reads an Arrow file containing annotation data and builds a HashMap that
/// groups annotations by sample name. Each entry contains an optional group
/// designation and a vector of annotations for that sample.
///
/// The function handles multiple annotation geometries per sample (box2d,
/// box3d, mask) and automatically generates object IDs when multiple
/// geometries exist for the same annotation to enable object tracking.
///
/// # Arguments
///
/// * `annotations` - Optional path to Arrow IPC file containing annotations
/// * `should_upload_annotations` - Whether to parse annotation data or just
///   sample names
///
/// # Returns
///
/// Vec of samples with image files, optional groups, and annotations. If
/// `should_upload_annotations` is false, annotation vectors will be empty.
#[cfg(feature = "polars")]
fn create_sequence_aware_batches(
    samples: Vec<edgefirst_client::Sample>,
    max_batch_size: usize,
) -> Vec<Vec<edgefirst_client::Sample>> {
    use std::collections::HashMap;

    // Each batch holds samples of one (sequence_uuid, group). Studio resolves
    // both per sample, but releases before 4.0.1 took them from the first
    // sample of a request, so homogeneous batches keep uploads to those
    // servers correct.

    let mut by_sequence_and_group: HashMap<
        (Option<String>, Option<String>),
        Vec<edgefirst_client::Sample>,
    > = HashMap::new();

    for sample in samples {
        let key = (sample.sequence_uuid.clone(), sample.group.clone());
        by_sequence_and_group.entry(key).or_default().push(sample);
    }

    let mut all_batches = Vec::new();

    // Process each sequence+group combination
    for (_key, mut seq_samples) in by_sequence_and_group {
        // Split large groups into batches respecting max_batch_size
        while !seq_samples.is_empty() {
            let batch_size = seq_samples.len().min(max_batch_size);
            let batch = seq_samples.drain(..batch_size).collect();
            all_batches.push(batch);
        }
    }

    all_batches
}

#[cfg(feature = "polars")]
/// Helper struct to store sample metadata during parsing.
/// Used to collect all annotations for a sample before creating the final
/// Sample object.
struct SampleMetadata {
    group: Option<String>,
    sequence_name: Option<String>,
    frame_number: Option<u32>,
    width: Option<u32>,
    height: Option<u32>,
    location: Option<edgefirst_client::Location>,
    degradation: Option<String>,
    date: Option<chrono::DateTime<chrono::Utc>>,
    annotations: Vec<edgefirst_client::Annotation>,
}

/// [`parse_arrow_samples`] reading the `group` column.
#[cfg(test)]
fn parse_annotations_from_arrow(
    annotations: &Option<PathBuf>,
    images_path: &Path,
    should_upload_annotations: bool,
    progress: &indicatif::ProgressBar,
) -> Result<Vec<edgefirst_client::Sample>, Error> {
    parse_arrow_samples(
        annotations,
        images_path,
        should_upload_annotations,
        true,
        progress,
    )
}

/// Reads the samples of an Arrow annotation file for upload. When
/// `read_groups` is false the `group` column is neither read nor checked and
/// every sample is ungrouped.
/// Returns the `timestamp` column of `df` as nanoseconds since the Unix epoch,
/// or `None` when the column is absent.
///
/// Accepts `Datetime` in any unit and time zone, a `Datetime` without a time
/// zone read as UTC, and `Int64` nanoseconds since the Unix epoch.
///
/// # Errors
///
/// Returns [`Error::InvalidParameters`] when the column has any other type.
fn timestamp_nanos(
    df: &polars::prelude::DataFrame,
) -> Result<Option<polars::prelude::Int64Chunked>, Error> {
    use polars::prelude::*;

    let Ok(column) = df.column("timestamp") else {
        return Ok(None);
    };
    let nanos = match column.dtype() {
        DataType::Datetime(unit, _) => {
            let physical = column.datetime()?.physical().clone();
            match unit {
                TimeUnit::Nanoseconds => physical,
                TimeUnit::Microseconds => physical * 1_000,
                TimeUnit::Milliseconds => physical * 1_000_000,
            }
        }
        DataType::Int64 => column.i64()?.clone(),
        other => {
            return Err(Error::InvalidParameters(format!(
                "timestamp column has type {other}; expected Datetime or Int64 nanoseconds"
            )));
        }
    };
    Ok(Some(nanos))
}

fn parse_arrow_samples(
    annotations: &Option<PathBuf>,
    images_path: &Path,
    should_upload_annotations: bool,
    read_groups: bool,
    progress: &indicatif::ProgressBar,
) -> Result<Vec<edgefirst_client::Sample>, Error> {
    use polars::prelude::*;
    use std::collections::HashMap;

    // Map: sample_name -> metadata
    // sequence_name is Some(name) when frame is not-null, indicating this sample is
    // part of a sequence
    let mut samples_map: HashMap<String, SampleMetadata> = HashMap::new();

    if let Some(arrow_path) = annotations {
        let (df, _metadata) = edgefirst_client::format::read_dataset_dataframe(arrow_path)?;

        let total_rows = df.height();

        // Switch to a progress bar with known total for Arrow parsing
        progress.set_length(total_rows as u64);
        progress.set_style(
            indicatif::ProgressStyle::with_template(
                "[{elapsed_precise} ETA: {eta}] Parsing Arrow: {wide_bar:.yellow} {human_pos}/{human_len} rows"
            )
            .unwrap()
            .progress_chars("█▇▆▅▄▃▂▁  "),
        );
        progress.set_position(0);

        let parse_start = std::time::Instant::now();

        // Cast the Categorical `group` and `label` columns to String ONCE, before
        // the row loop. Polars `Series::cast` is eager and materializes a new
        // full-length column, so casting per-row re-cast the entire column on
        // every iteration — O(rows²). Hoisting makes the loop O(rows).
        let group_col = df
            .column("group")
            .ok()
            .filter(|_| read_groups)
            .and_then(|c| c.cast(&DataType::String).ok());
        let group_str = group_col.as_ref().and_then(|c| c.str().ok());
        let label_col = df
            .column("label")
            .ok()
            .and_then(|c| c.cast(&DataType::String).ok());
        let label_str = label_col.as_ref().and_then(|c| c.str().ok());
        let category_frequency_col = df
            .column("category_frequency")
            .ok()
            .and_then(|c| c.cast(&DataType::String).ok());
        let category_frequency_str = category_frequency_col.as_ref().and_then(|c| c.str().ok());
        let tracking_id_col = df
            .column("tracking_id")
            .ok()
            .and_then(|c| c.cast(&DataType::String).ok());
        let tracking_id_str = tracking_id_col.as_ref().and_then(|c| c.str().ok());
        let ignore_flags = edgefirst_client::format::ignore_flags(&df);
        let exclude_flags = edgefirst_client::format::flag_column(&df, "exclude");
        // Legacy files store `mask` as a polygon list; only PNG bytes are masks.
        let mask_col = df
            .column("mask")
            .ok()
            .and_then(|c| c.binary().ok().cloned());
        let timestamp_ns = timestamp_nanos(&df)?;

        // Process each row in the DataFrame
        for idx in 0..total_rows {
            progress.set_position(idx as u64);
            // Extract required sample name (must exist)
            let name = df
                .column("name")
                .map_err(|e| Error::InvalidParameters(format!("Missing 'name' column: {}", e)))?
                .str()
                .map_err(|e| {
                    Error::InvalidParameters(format!("Invalid 'name' column type: {}", e))
                })?
                .get(idx)
                .ok_or_else(|| Error::InvalidParameters("Missing name value".to_owned()))?
                .to_string();

            // Strip extension from name if present (handles test data with full filenames)
            let base_name = name
                .rsplit_once('.')
                .and_then(|(base, ext)| {
                    // Only strip if it looks like an image extension
                    if matches!(ext, "jpg" | "jpeg" | "png" | "camera") {
                        Some(base)
                    } else {
                        None
                    }
                })
                .unwrap_or(&name);

            // Extract optional frame number (try both string and u32 types)
            let frame_str = df.column("frame").ok().and_then(|c| {
                // Try as string first (common format in Arrow files)
                c.str()
                    .ok()
                    .and_then(|s| s.get(idx))
                    .map(|s| s.to_string())
                    .or_else(|| {
                        // Try as u32 if string fails
                        c.u32().ok().and_then(|s| s.get(idx)).map(|n| n.to_string())
                    })
            });

            // Determine if this is a sequence sample based on frame column
            // Sequence: frame is not-null → sequence_name = name, image =
            // name/name_frame.ext Non-sequence: frame is null → no
            // sequence_name, image = whatever.ext
            let (sequence_name, frame_number) = match &frame_str {
                Some(f) if !f.is_empty() => {
                    let frame_num = f.parse::<u32>().map_err(|_| {
                        Error::InvalidParameters(format!(
                            "Invalid frame number '{}' for sequence '{}'",
                            f, base_name
                        ))
                    })?;
                    (Some(base_name.to_string()), Some(frame_num))
                }
                _ => (None, None),
            };

            // Construct full sample name: "{base_name}_{frame}" if frame exists
            let sample_name = match &frame_str {
                Some(f) if !f.is_empty() => format!("{}_{}", base_name, f),
                _ => base_name.to_string(),
            };

            // Extract optional group designation (train/val/test) from the
            // pre-cast String column (see hoisted cast above).
            let sample_group = group_str.and_then(|s| s.get(idx).map(|v| v.to_string()));

            // Extract optional size [width, height] from Arrow file (2025.10 format)
            let (sample_width, sample_height) = parse_size_from_dataframe(&df, idx);

            // Extract optional location [lat, lon] and pose [roll, pitch, yaw] (2025.10
            // format)
            let sample_location = parse_location_from_dataframe(&df, idx);

            // Extract optional degradation field (2025.10 format)
            let sample_degradation = df
                .column("degradation")
                .ok()
                .and_then(|c| c.str().ok())
                .and_then(|s| s.get(idx))
                .filter(|s| !s.is_empty())
                .map(|s| s.to_string());

            let sample_date = timestamp_ns
                .as_ref()
                .and_then(|ns| ns.get(idx))
                .map(chrono::DateTime::from_timestamp_nanos);

            // Get or create entry for this sample, validating group consistency
            let entry = match samples_map.entry(sample_name.clone()) {
                std::collections::hash_map::Entry::Occupied(e) => {
                    // Sample exists - validate group is consistent
                    let existing = e.into_mut();
                    if existing.group != sample_group {
                        return Err(Error::InvalidParameters(format!(
                            "Inconsistent group for image '{}': row has group {:?} but previous row had {:?}. \
                            All rows for the same image must have identical group values.",
                            sample_name, sample_group, existing.group
                        )));
                    }
                    existing
                }
                std::collections::hash_map::Entry::Vacant(e) => e.insert(SampleMetadata {
                    group: sample_group,
                    sequence_name: sequence_name.clone(),
                    frame_number,
                    width: sample_width,
                    height: sample_height,
                    location: sample_location,
                    degradation: sample_degradation,
                    date: sample_date,
                    annotations: Vec::new(),
                }),
            };

            if should_upload_annotations {
                let mut has_annotation = false;
                let mut geometry_count = 0;
                let mut annotation = edgefirst_client::Annotation::new();

                // Set frame_number if available (parsed earlier from Arrow file)
                if let Some(ref frame) = frame_str
                    && let Ok(frame_num) = frame.parse::<u32>()
                {
                    annotation.set_frame_number(Some(frame_num));
                }

                // Extract label if present and non-empty, from the pre-cast
                // String column (see hoisted cast above).
                let label = label_str
                    .and_then(|s| s.get(idx).map(|v| v.to_string()))
                    .filter(|s: &String| !s.is_empty());

                if let Some(lbl) = label {
                    annotation.set_label(Some(lbl));
                    has_annotation = true;
                }

                // Extract label_index if present (numeric class index)
                let label_index = df
                    .column("label_index")
                    .ok()
                    .and_then(|c| c.u64().ok())
                    .and_then(|s| s.get(idx));

                if let Some(lbl_idx) = label_index {
                    annotation.set_label_index(Some(lbl_idx));
                }

                // Extract object_id if present and non-empty
                let object_id = df
                    .column("object_id")
                    .or_else(|_| df.column("object_reference"))
                    .ok()
                    .and_then(|c| c.str().ok())
                    .and_then(|s| s.get(idx))
                    .and_then(|s| {
                        if s.is_empty() {
                            None
                        } else {
                            Some(s.to_string())
                        }
                    });

                if let Some(ref obj_id) = object_id {
                    annotation.set_object_id(Some(obj_id.clone()));
                }

                annotation
                    .set_tracking_id(tracking_id_str.and_then(|s| s.get(idx)).map(String::from));

                // Optional annotation columns (2026.04 and later).
                // `truncation`/`occlusion` are UInt32 columns holding u8-range
                // flags; anything wider is omitted rather than wrapped.
                let u8_at = |col: &str| {
                    df.column(col).ok().and_then(|c| {
                        c.u8().ok().and_then(|s| s.get(idx)).or_else(|| {
                            c.u32()
                                .ok()
                                .and_then(|s| s.get(idx))
                                .and_then(|v| u8::try_from(v).ok())
                        })
                    })
                };
                annotation.set_truncation(u8_at("truncation"));
                annotation.set_occlusion(u8_at("occlusion"));

                annotation.set_ignore(ignore_flags.as_ref().and_then(|v| v[idx]));
                annotation.set_exclude(exclude_flags.as_ref().and_then(|v| v[idx]));
                annotation.set_category_frequency(
                    category_frequency_str.and_then(|s| s.get(idx).map(String::from)),
                );

                let f32_at = |col: &str| {
                    df.column(col)
                        .ok()
                        .and_then(|c| c.f32().ok())
                        .and_then(|s| s.get(idx))
                };
                annotation.set_box2d_score(f32_at("box2d_score"));
                annotation.set_box3d_score(f32_at("box3d_score"));
                annotation.set_polygon_score(f32_at("polygon_score"));
                annotation.set_mask_score(f32_at("mask_score"));

                // Try to extract each geometry type - samples can have multiple
                if let Some(box2d) = parse_box2d_from_dataframe(&df, idx)? {
                    annotation.set_box2d(Some(box2d));
                    has_annotation = true;
                    geometry_count += 1;
                }

                if let Some(box3d) = parse_box3d_from_dataframe(&df, idx)? {
                    annotation.set_box3d(Some(box3d));
                    has_annotation = true;
                    geometry_count += 1;
                }

                if let Some(polygon) = parse_polygon_from_dataframe(&df, idx)? {
                    annotation.set_polygon(Some(polygon));
                    has_annotation = true;
                    geometry_count += 1;
                }

                if let Some(bytes) = mask_col.as_ref().and_then(|c| c.get(idx)) {
                    annotation.set_mask(Some(edgefirst_client::MaskData::from_png(bytes.to_vec())));
                    has_annotation = true;
                    geometry_count += 1;
                }

                // Auto-generate object_id for multi-geometry annotations to enable
                // tracking
                if geometry_count > 1 && object_id.is_none() {
                    let generated_uuid = uuid::Uuid::new_v4().to_string();
                    annotation.set_object_id(Some(generated_uuid));
                }

                // Only add annotation if it has at least one geometry or label
                if has_annotation {
                    entry.annotations.push(annotation);
                }
            }
        }
        log::debug!(
            "Parsed {} annotation rows into {} samples in {} ms",
            total_rows,
            samples_map.len(),
            parse_start.elapsed().as_millis()
        );
    }

    if samples_map.is_empty() {
        return Ok(Vec::new());
    }

    // Build sensor file index for all sensor types (images, lidar, radar, etc.)
    // Reset progress bar to spinner for indexing phase
    progress.set_style(
        indicatif::ProgressStyle::with_template("{spinner:.cyan} {msg}")
            .unwrap()
            .tick_strings(&["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"]),
    );
    progress.set_message("Indexing sensor files...");
    let sensor_index = build_sensor_file_index(images_path, progress)?;

    // Convert HashMap to Vec<Sample> by resolving file paths or reading from ZIP
    let total_samples = samples_map.len();

    // Switch to progress bar with known total for sample resolution
    progress.set_length(total_samples as u64);
    progress.set_style(
        indicatif::ProgressStyle::with_template(
            "[{elapsed_precise} ETA: {eta}] Resolving samples: {wide_bar:.yellow} {human_pos}/{human_len}"
        )
        .unwrap()
        .progress_chars("█▇▆▅▄▃▂▁  "),
    );
    progress.set_position(0);

    // Use parallel resolution for ZIP files, sequential for directories
    let samples = if sensor_index.is_zip() {
        resolve_samples_parallel_zip(samples_map, &sensor_index, progress)?
    } else {
        resolve_samples_sequential(samples_map, &sensor_index, progress)?
    };

    Ok(samples)
}

/// Resolve samples sequentially for directory-based sources.
/// Fast because no I/O needed - just path resolution.
#[cfg(feature = "polars")]
fn resolve_samples_sequential(
    samples_map: std::collections::HashMap<String, SampleMetadata>,
    sensor_index: &SensorFileIndex,
    progress: &indicatif::ProgressBar,
) -> Result<Vec<edgefirst_client::Sample>, Error> {
    let mut samples = Vec::with_capacity(samples_map.len());

    for (idx, (sample_name, metadata)) in samples_map.into_iter().enumerate() {
        progress.set_position(idx as u64);

        let (image_path, image_filename) =
            sensor_index.find_image_entry(&sample_name, metadata.frame_number.is_some())?;
        let image_file =
            edgefirst_client::SampleFile::with_filename("image".to_string(), image_path);

        let mut annotations = metadata.annotations;
        for annotation in &mut annotations {
            annotation.set_name(Some(image_filename.clone()));
            annotation.set_sequence_name(metadata.sequence_name.clone());
            annotation.set_group(metadata.group.clone());
            if let Some(frame) = metadata.frame_number {
                annotation.set_frame_number(Some(frame));
            }
        }

        let mut files = vec![image_file];
        for (sensor_type, extension) in SENSOR_FILE_TYPES {
            if let Some((sensor_path, _)) = sensor_index.find_sensor_entry(
                &sample_name,
                extension,
                metadata.frame_number.is_some(),
            ) {
                files.push(edgefirst_client::SampleFile::with_filename(
                    sensor_type.to_string(),
                    sensor_path,
                ));
            }
        }

        samples.push(edgefirst_client::Sample {
            image_name: Some(image_filename),
            group: metadata.group,
            sequence_name: metadata.sequence_name,
            frame_number: metadata.frame_number,
            width: metadata.width,
            height: metadata.height,
            location: metadata.location,
            degradation: metadata.degradation,
            date: metadata.date,
            files,
            annotations,
            ..Default::default()
        });
    }

    progress.set_position(samples.len() as u64);
    Ok(samples)
}

/// Intermediate structure holding resolved entries before parallel byte
/// loading.
#[cfg(feature = "polars")]
struct ResolvedSampleEntries {
    image_entry: String,
    image_filename: String,
    sensor_entries: Vec<(String, String, String)>, // (sensor_type, entry_name, filename)
    metadata: SampleMetadata,
}

/// Resolve samples in parallel for ZIP-backed sources.
/// Uses rayon with thread-local ZIP archive handles for efficient parallel I/O.
#[cfg(feature = "polars")]
fn resolve_samples_parallel_zip(
    samples_map: std::collections::HashMap<String, SampleMetadata>,
    sensor_index: &SensorFileIndex,
    progress: &indicatif::ProgressBar,
) -> Result<Vec<edgefirst_client::Sample>, Error> {
    use rayon::prelude::*;
    use std::sync::atomic::AtomicU64;

    let archive_path = sensor_index
        .archive_path()
        .ok_or_else(|| Error::InvalidParameters("Expected ZIP index".to_string()))?
        .to_path_buf();

    // Phase 1: Resolve all entries without reading bytes (fast, single-threaded)
    // This validates all samples exist before we start parallel I/O
    let mut resolved_entries = Vec::with_capacity(samples_map.len());
    for (sample_name, metadata) in samples_map {
        let (image_entry, image_filename) =
            sensor_index.find_image_entry(&sample_name, metadata.frame_number.is_some())?;

        let mut sensor_entries = Vec::new();
        for (sensor_type, extension) in SENSOR_FILE_TYPES {
            if let Some((entry_name, filename)) = sensor_index.find_sensor_entry(
                &sample_name,
                extension,
                metadata.frame_number.is_some(),
            ) {
                sensor_entries.push((sensor_type.to_string(), entry_name, filename));
            }
        }

        resolved_entries.push(ResolvedSampleEntries {
            image_entry,
            image_filename,
            sensor_entries,
            metadata,
        });
    }

    // Phase 2: Read bytes in parallel using thread-local ZIP archive handles
    // Using fold pattern so each rayon thread opens the archive ONCE and reuses it
    let progress_counter = AtomicU64::new(0);
    let total = resolved_entries.len() as u64;
    let archive_path_ref = &archive_path;

    // fold: each thread accumulates results with its own archive handle
    // reduce: merge results from all threads
    let thread_results: Vec<Vec<Result<edgefirst_client::Sample, Error>>> = resolved_entries
        .into_par_iter()
        .fold(
            || -> (Option<zip::ZipArchive<std::fs::File>>, Vec<Result<edgefirst_client::Sample, Error>>) {
                (None, Vec::new())
            },
            |(mut archive_opt, mut results), entry| {
                // Initialize archive on first use in this thread (lazy, once per thread)
                let archive = match archive_opt.as_mut() {
                    Some(a) => a,
                    None => {
                        let file = match std::fs::File::open(archive_path_ref) {
                            Ok(f) => f,
                            Err(e) => {
                                results.push(Err(Error::InvalidParameters(format!(
                                    "Failed to open ZIP file {}: {}",
                                    archive_path_ref.display(),
                                    e
                                ))));
                                return (archive_opt, results);
                            }
                        };
                        let new_archive = match zip::ZipArchive::new(file) {
                            Ok(a) => a,
                            Err(e) => {
                                results.push(Err(Error::InvalidParameters(format!(
                                    "Failed to read ZIP archive {}: {}",
                                    archive_path_ref.display(),
                                    e
                                ))));
                                return (archive_opt, results);
                            }
                        };
                        archive_opt.insert(new_archive)
                    }
                };

                // Process this entry
                let result = process_zip_entry(archive, entry, &progress_counter, total, progress);
                results.push(result);

                (archive_opt, results)
            },
        )
        .map(|(_, results)| results)
        .collect();

    // Flatten and collect results, propagating any errors
    let mut samples = Vec::with_capacity(total as usize);
    for thread_result in thread_results {
        for result in thread_result {
            samples.push(result?);
        }
    }

    progress.set_position(total);
    Ok(samples)
}

/// Process a single ZIP entry to create a Sample.
/// Extracted to keep the fold closure cleaner.
#[cfg(feature = "polars")]
fn process_zip_entry(
    archive: &mut zip::ZipArchive<std::fs::File>,
    entry: ResolvedSampleEntries,
    progress_counter: &std::sync::atomic::AtomicU64,
    total: u64,
    progress: &indicatif::ProgressBar,
) -> Result<edgefirst_client::Sample, Error> {
    use std::sync::atomic::Ordering;

    // Read image bytes
    let image_bytes = read_zip_entry_from_archive(archive, &entry.image_entry)?;
    let image_file = edgefirst_client::SampleFile::with_bytes(
        "image".to_string(),
        entry.image_filename.clone(),
        image_bytes,
    );

    // Read sensor bytes
    let mut files = vec![image_file];
    for (sensor_type, sensor_entry, sensor_filename) in &entry.sensor_entries {
        let sensor_bytes = read_zip_entry_from_archive(archive, sensor_entry)?;
        files.push(edgefirst_client::SampleFile::with_bytes(
            sensor_type.clone(),
            sensor_filename.clone(),
            sensor_bytes,
        ));
    }

    // Update annotations with sample metadata
    let mut annotations = entry.metadata.annotations;
    for annotation in &mut annotations {
        annotation.set_name(Some(entry.image_filename.clone()));
        annotation.set_sequence_name(entry.metadata.sequence_name.clone());
        annotation.set_group(entry.metadata.group.clone());
        if let Some(frame) = entry.metadata.frame_number {
            annotation.set_frame_number(Some(frame));
        }
    }

    // Update progress (atomic for thread safety)
    let current = progress_counter.fetch_add(1, Ordering::Relaxed);
    if current.is_multiple_of(50) || current == total - 1 {
        progress.set_position(current + 1);
    }

    Ok(edgefirst_client::Sample {
        image_name: Some(entry.image_filename),
        group: entry.metadata.group,
        sequence_name: entry.metadata.sequence_name,
        frame_number: entry.metadata.frame_number,
        width: entry.metadata.width,
        height: entry.metadata.height,
        location: entry.metadata.location,
        degradation: entry.metadata.degradation,
        date: entry.metadata.date,
        files,
        annotations,
        ..Default::default()
    })
}

/// Read bytes from an already-opened ZIP archive.
#[cfg(feature = "polars")]
fn read_zip_entry_from_archive(
    archive: &mut zip::ZipArchive<std::fs::File>,
    entry_name: &str,
) -> Result<Vec<u8>, Error> {
    use std::io::Read;

    let mut entry = archive.by_name(entry_name).map_err(|e| {
        Error::InvalidParameters(format!("Failed to read ZIP entry '{}': {}", entry_name, e))
    })?;

    let mut bytes = Vec::with_capacity(entry.size() as usize);
    entry.read_to_end(&mut bytes).map_err(|e| {
        Error::InvalidParameters(format!(
            "Failed to read ZIP entry '{}' contents: {}",
            entry_name, e
        ))
    })?;

    Ok(bytes)
}

#[cfg(feature = "polars")]
/// Builds an index mapping filenames to their source (path or ZIP entry).
///
/// This function handles all sensor data files (LiDAR, radar, etc.)
/// in addition to camera images. The index is used for:
/// - Camera images: .jpg, .jpeg, .png, .camera.jpeg, .camera.png
/// - LiDAR PCD: .lidar.pcd
/// - LiDAR depth: .lidar.png, .depth.png
/// - LiDAR reflect: .lidar.jpg, .lidar.jpeg
/// - Radar PCD: .radar.pcd
/// - Radar cube: .radar.png
///
/// Supports both directories and ZIP archives. For ZIP files, files are read
/// directly from the archive without extraction for efficiency.
fn build_sensor_file_index(
    images_path: &Path,
    progress: &indicatif::ProgressBar,
) -> Result<SensorFileIndex, Error> {
    // Handle ZIP files - read directly without extraction
    if images_path.extension().is_some_and(|e| e == "zip") {
        return build_sensor_file_index_from_zip(images_path, progress);
    }

    if !images_path.is_dir() {
        return Err(Error::InvalidParameters(format!(
            "Images path must be a directory or ZIP file: {}",
            images_path.display()
        )));
    }

    build_sensor_file_index_from_dir(images_path, progress)
}

#[cfg(feature = "polars")]
/// Build sensor file index from a directory.
fn build_sensor_file_index_from_dir(
    dir_path: &Path,
    progress: &indicatif::ProgressBar,
) -> Result<SensorFileIndex, Error> {
    let mut index: std::collections::HashMap<String, Vec<PathBuf>> =
        std::collections::HashMap::new();
    let mut frames: std::collections::HashMap<String, Vec<PathBuf>> =
        std::collections::HashMap::new();

    progress.set_message(format!("Scanning directory: {}...", dir_path.display()));

    let mut file_count = 0;
    // Recursively walk directory tree - works for both nested and flattened
    // structures
    for entry in WalkDir::new(dir_path) {
        let entry = entry.map_err(|e| {
            Error::InvalidParameters(format!("Failed to read sensor directory: {}", e))
        })?;

        if !entry.file_type().is_file() {
            continue;
        }

        let path = entry.path().to_path_buf();
        let file_name = match path.file_name().and_then(|n| n.to_str()) {
            Some(name) => name,
            None => continue,
        };

        // Check if this is a valid sensor file (image or sensor data)
        if !is_valid_sensor_file(file_name) {
            continue;
        }

        file_count += 1;
        // Update progress every 500 files
        if file_count % 500 == 0 {
            progress.set_message(format!("Indexed {} sensor files...", file_count));
        }

        // Generate lookup keys for this file
        for key in generate_sensor_lookup_keys(file_name) {
            index.entry(key).or_default().push(path.clone());
        }
        if let Some(normalized) = frame_normalized_name(file_name) {
            for key in generate_sensor_lookup_keys(&normalized) {
                frames.entry(key).or_default().push(path.clone());
            }
        }
    }

    progress.set_message(format!(
        "Indexed {} sensor files from directory",
        file_count
    ));
    Ok(SensorFileIndex::Directory { index, frames })
}

#[cfg(feature = "polars")]
/// Build sensor file index from a ZIP archive without extracting.
///
/// Files are read directly from the archive on demand, avoiding the need to
/// extract to a temporary directory. This is efficient because dataset ZIPs
/// typically use store mode (no compression) since images are already
/// compressed.
fn build_sensor_file_index_from_zip(
    zip_path: &Path,
    progress: &indicatif::ProgressBar,
) -> Result<SensorFileIndex, Error> {
    use std::fs::File;

    progress.set_message(format!("Opening ZIP archive: {}...", zip_path.display()));

    let file = File::open(zip_path).map_err(|e| {
        Error::InvalidParameters(format!(
            "Failed to open ZIP file {}: {}",
            zip_path.display(),
            e
        ))
    })?;

    let archive = zip::ZipArchive::new(file).map_err(|e| {
        Error::InvalidParameters(format!(
            "Failed to read ZIP archive {}: {}",
            zip_path.display(),
            e
        ))
    })?;

    let total_entries = archive.len();
    progress.set_message(format!("Indexing {} ZIP entries...", total_entries));

    let mut index: std::collections::HashMap<String, Vec<String>> =
        std::collections::HashMap::new();
    let mut frames: std::collections::HashMap<String, Vec<String>> =
        std::collections::HashMap::new();

    let mut sensor_file_count = 0;
    // Build index of entry names without extracting
    for i in 0..total_entries {
        // Update progress every 1000 entries
        if i % 1000 == 0 {
            progress.set_message(format!(
                "Indexing ZIP: {}/{} entries ({} sensor files)...",
                i, total_entries, sensor_file_count
            ));
        }

        let entry_name = archive
            .name_for_index(i)
            .ok_or_else(|| {
                Error::InvalidParameters(format!("Failed to read ZIP entry name at index {}", i))
            })??
            .to_string();

        // Skip directories (they end with /)
        if entry_name.ends_with('/') {
            continue;
        }

        // Get just the filename from the path
        let file_name = std::path::Path::new(&entry_name)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(&entry_name);

        if !is_valid_sensor_file(file_name) {
            continue;
        }

        sensor_file_count += 1;

        // Generate lookup keys for this file
        for key in generate_sensor_lookup_keys(file_name) {
            index.entry(key).or_default().push(entry_name.clone());
        }
        if let Some(normalized) = frame_normalized_name(file_name) {
            for key in generate_sensor_lookup_keys(&normalized) {
                frames.entry(key).or_default().push(entry_name.clone());
            }
        }
    }

    progress.set_message(format!(
        "Indexed {} sensor files from ZIP",
        sensor_file_count
    ));
    log::info!(
        "Indexed {} sensor files from ZIP {}",
        index.len(),
        zip_path.display()
    );

    Ok(SensorFileIndex::Zip {
        archive_path: zip_path.to_path_buf(),
        index,
        frames,
    })
}

#[cfg(feature = "polars")]
/// Check if a filename represents a valid sensor file (camera, lidar, radar,
/// etc.)
fn is_valid_sensor_file(file_name: &str) -> bool {
    let name_lower = file_name.to_lowercase();

    // Camera images
    if name_lower.ends_with(".jpg") || name_lower.ends_with(".jpeg") || name_lower.ends_with(".png")
    {
        // Exclude sensor-specific PNGs (they're handled separately)
        if name_lower.ends_with(".radar.png") || name_lower.ends_with(".lidar.png") {
            return true; // Valid sensor file
        }
        return true; // Regular image
    }

    // LiDAR files
    if name_lower.ends_with(".lidar.pcd")
        || name_lower.ends_with(".lidar.png")
        || name_lower.ends_with(".lidar.jpg")
        || name_lower.ends_with(".lidar.jpeg")
        || name_lower.ends_with(".depth.png")
    {
        return true;
    }

    // Radar files
    if name_lower.ends_with(".radar.pcd") || name_lower.ends_with(".radar.png") {
        return true;
    }

    // PCD files (generic point cloud)
    if name_lower.ends_with(".pcd") {
        return true;
    }

    false
}

#[cfg(feature = "polars")]
/// Generate lookup keys for sensor files.
///
/// For a file like "sequence_A_001.lidar.pcd", generates:
/// - "sequence_A_001.lidar.pcd" (full name)
/// - "sequence_A_001.lidar" (without final extension)
/// - "sequence_A_001" (base sample name)
fn generate_sensor_lookup_keys(file_name: &str) -> Vec<String> {
    let mut keys = vec![file_name.to_string()];

    // Strip extensions progressively to build lookup keys
    let mut current = file_name.to_string();

    // First pass: remove the final extension
    if let Some((stem, _ext)) = current.rsplit_once('.') {
        keys.push(stem.to_string());
        current = stem.to_string();
    }

    // Second pass: handle sensor type suffixes (.camera, .lidar, .radar, .depth)
    for suffix in &[".camera", ".lidar", ".radar", ".depth"] {
        if let Some(stripped) = current.strip_suffix(suffix)
            && !stripped.is_empty()
        {
            keys.push(stripped.to_string());
        }
    }

    keys.sort();
    keys.dedup();
    keys
}

#[cfg(feature = "polars")]
/// `name` with the zero-padding of its `_{frame}` number removed, so the
/// differently padded names of one sequence frame share a key:
/// `deer_042.camera.jpeg` → `deer_42.camera.jpeg`. Returns `None` when the
/// part before the extension and sensor marker does not end in `_{digits}`.
fn frame_normalized_name(name: &str) -> Option<String> {
    let ext_start = name.rfind('.').filter(|&i| i > 0).unwrap_or(name.len());
    let without_ext = &name[..ext_start];
    let stem = [".camera", ".lidar", ".radar", ".depth"]
        .iter()
        .find_map(|marker| {
            without_ext
                .strip_suffix(marker)
                .filter(|rest| !rest.is_empty())
        })
        .unwrap_or(without_ext);
    let (prefix, digits) = stem.rsplit_once('_')?;
    if prefix.is_empty() || digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let trimmed = digits.trim_start_matches('0');
    let frame = if trimmed.is_empty() { "0" } else { trimmed };
    Some(format!("{prefix}_{frame}{}", &name[stem.len()..]))
}

#[cfg(feature = "polars")]
fn extract_sequence_name(images_root: &Path, image_path: &Path) -> Option<String> {
    // First try: Check if image is in a subdirectory (nested structure)
    if let Ok(relative) = image_path.strip_prefix(images_root)
        && let Some(parent) = relative.parent()
    {
        let mut components = parent.components();
        if let Some(std::path::Component::Normal(os_str)) = components.next() {
            let sequence = os_str.to_string_lossy().into_owned();
            if !sequence.is_empty() {
                return Some(sequence);
            }
        }
    }

    // Second try: Check if filename contains sequence prefix (flattened structure)
    // Format: {sequence_name}_{frame}_{rest}.ext or {sequence_name}_{frame}.ext
    if let Some(filename) = image_path.file_stem()
        && let Some(name_str) = filename.to_str()
    {
        // Look for pattern: something_digits (sequence_frame)
        // Split on underscores and check if we have at least 2 parts with second being
        // numeric
        let parts: Vec<&str> = name_str.split('_').collect();
        if parts.len() >= 2 {
            // Check if second part is a number (frame)
            if parts[1].parse::<u32>().is_ok() {
                // First part is the sequence name
                return Some(parts[0].to_string());
            }
        }
    }

    None
}

#[cfg(feature = "polars")]
fn is_valid_image_extension(ext: &str) -> bool {
    let ext_lower = ext.to_lowercase();
    matches!(
        ext_lower.as_str(),
        "jpg" | "jpeg" | "png" | "bmp" | "tiff" | "tif" | "webp"
    )
}

#[cfg(feature = "polars")]
fn build_samples_from_directory(
    images_path: &PathBuf,
    progress: &indicatif::ProgressBar,
) -> Result<Vec<edgefirst_client::Sample>, Error> {
    if !images_path.is_dir() {
        return Err(Error::InvalidParameters(
            "ZIP file support not yet implemented".to_owned(),
        ));
    }

    progress.set_message(format!("Scanning: {}...", images_path.display()));

    let mut samples = Vec::new();

    for entry in WalkDir::new(images_path) {
        let entry = entry.map_err(|e| {
            Error::InvalidParameters(format!("Failed to read images directory: {}", e))
        })?;

        let path = entry.path();

        if !path.is_file() {
            continue;
        }

        if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
            if !is_valid_image_extension(ext) {
                continue;
            }
        } else {
            continue;
        }

        let file_name = path
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| {
                Error::InvalidParameters(format!("Invalid filename: {}", path.display()))
            })?
            .to_string();

        let image_file = edgefirst_client::SampleFile::with_filename(
            "image".to_string(),
            path.to_str().unwrap().to_string(),
        );

        let sample = edgefirst_client::Sample {
            image_name: Some(file_name),
            sequence_name: extract_sequence_name(images_path.as_path(), path),
            files: vec![image_file],
            annotations: Vec::new(),
            ..Default::default()
        };

        samples.push(sample);

        // Update progress every 500 samples
        if samples.len() % 500 == 0 {
            progress.set_message(format!("Found {} images...", samples.len()));
        }
    }

    progress.set_message(format!("Found {} images", samples.len()));
    Ok(samples)
}

/// Remove annotations flagged `ignore` or `exclude` before upload, returning
/// the user-facing warning when any were removed. Runs before labels are
/// collected for pre-creation, so labels used only by flagged annotations are
/// never created in Studio.
#[cfg(feature = "polars")]
fn drop_flagged_for_upload(samples: &mut [edgefirst_client::Sample]) -> Option<String> {
    let dropped = edgefirst_client::drop_flagged_annotations(samples);
    (dropped > 0).then(|| {
        format!(
            "⚠ Skipping {dropped} annotations flagged ignore/exclude: Studio does not support these flags yet"
        )
    })
}

/// Returns the warning that the Arrow `group` column is ignored when the
/// file has a `group` column holding at least one value.
#[cfg(feature = "polars")]
fn arrow_group_warning(df: &polars::prelude::DataFrame) -> Option<String> {
    df.column("group")
        .ok()
        .filter(|c| c.null_count() < c.len())
        .map(|_| {
            "⚠ Ignoring the Arrow `group` column because --group was given; the uploaded \
             samples are assigned groups by the --group percentages instead"
                .to_owned()
        })
}

/// Annotation columns that Studio returns through `samples.list` but does not
/// store from `upload-dataset`.
#[cfg(feature = "polars")]
const LIST_ONLY_COLUMNS: [&str; 3] = ["truncation", "occlusion", "tracking_id"];

/// Annotation columns that Studio does not store.
#[cfg(feature = "polars")]
const UNSTORED_COLUMNS: [&str; 1] = ["category_frequency"];

/// Returns one warning per group of annotation columns in `df` that Studio
/// does not store from `upload-dataset`, naming the columns present.
#[cfg(feature = "polars")]
fn unstored_column_warnings(df: &polars::prelude::DataFrame) -> Vec<String> {
    let present = |columns: &[&str]| {
        columns
            .iter()
            .copied()
            .filter(|c| df.column(c).is_ok())
            .collect::<Vec<_>>()
            .join(", ")
    };
    let mut warnings = Vec::new();
    let list_only = present(&LIST_ONLY_COLUMNS);
    if !list_only.is_empty() {
        warnings.push(format!(
            "⚠ Studio does not store these annotation columns from upload-dataset; servers that hold them return them through samples.list. Keep the Arrow file as the source of truth: {list_only}"
        ));
    }
    let unstored = present(&UNSTORED_COLUMNS);
    if !unstored.is_empty() {
        warnings.push(format!(
            "⚠ Studio does not yet store these annotation columns; keep the Arrow file as the source of truth: {unstored}"
        ));
    }
    warnings
}

/// Score columns in the order Studio's single per-annotation score is taken
/// from on upload.
#[cfg(feature = "polars")]
const UPLOAD_SCORE_ORDER: [&str; 4] = ["mask_score", "polygon_score", "box3d_score", "box2d_score"];

/// Returns a warning naming how many annotations hold different values in two
/// or more geometry scores, or `None` when there are none.
#[cfg(feature = "polars")]
fn score_collapse_warning(samples: &[edgefirst_client::Sample]) -> Option<String> {
    let rows = samples
        .iter()
        .flat_map(|s| &s.annotations)
        .filter(|a| {
            let mut values = [
                a.mask_score(),
                a.polygon_score(),
                a.box3d_score(),
                a.box2d_score(),
            ]
            .into_iter()
            .flatten();
            values
                .next()
                .is_some_and(|first| values.any(|value| value != first))
        })
        .count();
    (rows > 0).then(|| {
        format!(
            "⚠ {rows} annotations carry different scores on more than one geometry; Studio stores one \
             score per annotation, so each uploads the score of its first geometry in the order {}",
            UPLOAD_SCORE_ORDER.join(", ")
        )
    })
}

/// Number of uploaded images and distinct sequences assigned to one `--group`
/// target.
#[cfg(feature = "polars")]
#[derive(Debug, PartialEq)]
struct UploadGroupTally {
    name: String,
    images: usize,
    sequences: usize,
}

/// Result of [`assign_upload_groups`].
#[cfg(feature = "polars")]
#[derive(Debug)]
struct UploadGroupOutcome {
    /// Counts for each target, in target order.
    tallies: Vec<UploadGroupTally>,
    /// Sorted names of the sequences whose samples are in more than one group.
    split_sequences: Vec<String>,
    /// Targets with a percentage above zero that received no samples.
    empty_groups: Vec<String>,
}

/// Assigns each sample to one of `targets` at random.
///
/// Units (a sequence, or a sample without one) are ordered by
/// SHA-256(seed || ':' || unit key) and each unit goes to the target whose
/// cumulative percentage band contains its sample-weighted midpoint; units past
/// the last band stay ungrouped. When keeping every sequence whole leaves a
/// target with a percentage above zero without samples, each sample is its
/// own unit instead. The same seed over the same samples gives the same
/// assignment whatever their order.
#[cfg(feature = "polars")]
fn assign_upload_groups(
    samples: &mut [edgefirst_client::Sample],
    targets: &[SplitTarget],
    seed: &str,
) -> UploadGroupOutcome {
    let mut bounds = Vec::with_capacity(targets.len());
    let mut cumulative = 0.0;
    for target in targets {
        cumulative += target.percent;
        bounds.push(cumulative);
    }
    let empty_targets = |assignment: &[Option<usize>]| -> Vec<String> {
        targets
            .iter()
            .enumerate()
            .filter(|(k, t)| t.percent > 0.0 && !assignment.contains(&Some(*k)))
            .map(|(_, t)| t.name.clone())
            .collect()
    };

    let mut assignment = place_upload_units(samples, &bounds, seed, true);
    if !empty_targets(&assignment).is_empty() {
        assignment = place_upload_units(samples, &bounds, seed, false);
    }

    let mut tallies: Vec<UploadGroupTally> = targets
        .iter()
        .map(|t| UploadGroupTally {
            name: t.name.clone(),
            images: 0,
            sequences: 0,
        })
        .collect();
    let mut sequences_by_target = vec![std::collections::BTreeSet::new(); targets.len()];
    let mut groups_by_sequence: std::collections::BTreeMap<&str, std::collections::BTreeSet<_>> =
        Default::default();
    for (sample, &k) in samples.iter().zip(&assignment) {
        if let Some(k) = k {
            tallies[k].images += 1;
            if let Some(sequence) = sample.sequence_name.as_deref() {
                sequences_by_target[k].insert(sequence);
            }
        }
        if let Some(sequence) = sample.sequence_name.as_deref() {
            groups_by_sequence.entry(sequence).or_default().insert(k);
        }
    }
    for (tally, sequences) in tallies.iter_mut().zip(&sequences_by_target) {
        tally.sequences = sequences.len();
    }
    let split_sequences = groups_by_sequence
        .into_iter()
        .filter(|(_, groups)| groups.len() > 1)
        .map(|(sequence, _)| sequence.to_owned())
        .collect();
    let empty_groups = empty_targets(&assignment);

    for (sample, k) in samples.iter_mut().zip(assignment) {
        let group = k.map(|k| targets[k].name.clone());
        for annotation in &mut sample.annotations {
            annotation.set_group(group.clone());
        }
        sample.group = group;
    }
    UploadGroupOutcome {
        tallies,
        split_sequences,
        empty_groups,
    }
}

/// Places the units of `samples` in the cumulative percentage `bounds` and
/// returns each sample's target index. With `keep_sequences`, the samples of a
/// sequence form one unit; otherwise every sample is its own unit.
#[cfg(feature = "polars")]
fn place_upload_units(
    samples: &[edgefirst_client::Sample],
    bounds: &[f64],
    seed: &str,
    keep_sequences: bool,
) -> Vec<Option<usize>> {
    use sha2::{Digest, Sha256};

    let mut units: std::collections::BTreeMap<String, Vec<usize>> = Default::default();
    for (index, sample) in samples.iter().enumerate() {
        let image = sample
            .image_name
            .clone()
            .unwrap_or_else(|| format!("#{index}"));
        let key = match &sample.sequence_name {
            Some(sequence) if keep_sequences => format!("s{sequence}"),
            Some(sequence) => format!("f{sequence}/{image}"),
            None => format!("i{image}"),
        };
        units.entry(key).or_default().push(index);
    }
    let mut order: Vec<([u8; 32], String, Vec<usize>)> = units
        .into_iter()
        .map(|(key, members)| {
            let digest: [u8; 32] = Sha256::digest(format!("{seed}:{key}")).into();
            (digest, key, members)
        })
        .collect();
    order.sort();

    let total = samples.len() as f64;
    let mut assignment = vec![None; samples.len()];
    let mut position = 0usize;
    for (_, _, members) in &order {
        position += members.len();
        let midpoint = (position as f64 - members.len() as f64 / 2.0) / total * 100.0;
        if let Some(k) = bounds.iter().position(|&bound| midpoint < bound) {
            for &index in members {
                assignment[index] = Some(k);
            }
        }
    }
    assignment
}

/// Joins up to five names, adding how many more there are.
#[cfg(feature = "polars")]
fn summarize_names(names: &[&str]) -> String {
    const SHOWN: usize = 5;
    let mut list = names[..names.len().min(SHOWN)].join(", ");
    if names.len() > SHOWN {
        list.push_str(&format!(" and {} more", names.len() - SHOWN));
    }
    list
}

/// Returns the warning naming the upload's sequences that are already in the
/// dataset, given the names of the dataset's sequences.
#[cfg(feature = "polars")]
fn appended_sequences_warning(
    existing: &[String],
    samples: &[edgefirst_client::Sample],
) -> Option<String> {
    let existing: std::collections::HashSet<&str> = existing.iter().map(String::as_str).collect();
    let appended: Vec<&str> = samples
        .iter()
        .filter_map(|s| s.sequence_name.as_deref())
        .filter(|name| existing.contains(name))
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect();
    if appended.is_empty() {
        return None;
    }
    let names = summarize_names(&appended);
    Some(format!(
        "⚠ The upload adds frames to sequences already in the dataset: {names}. --group assigns \
         the new frames on their own, so they may get a different group from the sequence's \
         existing frames; use `set-group --sequences` to put a whole sequence in one group"
    ))
}

/// Formats the result of [`assign_upload_groups`] for printing, with its
/// warnings.
#[cfg(feature = "polars")]
fn format_upload_groups(seed: &str, outcome: &UploadGroupOutcome, samples: usize) -> String {
    let mut out = format!("Assigning groups to the uploaded samples (seed: {seed}):\n");
    for tally in &outcome.tallies {
        out.push_str(&format!(
            "  {}: {} samples, {} sequences\n",
            tally.name, tally.images, tally.sequences
        ));
    }
    let grouped: usize = outcome.tallies.iter().map(|t| t.images).sum();
    if grouped < samples {
        out.push_str(&format!("  ungrouped: {} samples\n", samples - grouped));
    }
    if !outcome.split_sequences.is_empty() {
        let names: Vec<&str> = outcome.split_sequences.iter().map(String::as_str).collect();
        out.push_str(&format!(
            "⚠ The upload has too few sequences to give every group samples with each sequence \
             kept whole, so these sequences are split across groups: {}. Keeping a sequence in \
             one group is recommended; `set-group --sequences` moves a whole sequence\n",
            summarize_names(&names)
        ));
    }
    for name in &outcome.empty_groups {
        out.push_str(&format!(
            "⚠ Group '{name}' receives no samples: the upload holds only {samples} samples\n"
        ));
    }
    out
}

/// Removes the semantic label maps of a `class_index` file, which Studio
/// cannot store, and returns a warning with their count.
#[cfg(feature = "polars")]
fn drop_label_maps_for_upload(
    samples: &mut [edgefirst_client::Sample],
    interpretation: edgefirst_client::format::MaskInterpretation,
) -> Option<String> {
    if interpretation != edgefirst_client::format::MaskInterpretation::ClassIndex {
        return None;
    }
    let mut dropped = 0usize;
    for sample in samples.iter_mut() {
        sample.annotations.retain(|a| {
            let label_map = a.mask().is_some()
                && a.label().is_none()
                && a.box2d().is_none()
                && a.box3d().is_none()
                && a.polygon().is_none();
            dropped += usize::from(label_map);
            !label_map
        });
    }
    (dropped > 0).then(|| {
        format!(
            "⚠ {dropped} semantic label maps (mask_interpretation=class_index) are not uploaded: EdgeFirst Studio does not store raster masks yet. Images are uploaded; keep the Arrow file as the source of truth."
        )
    })
}

#[cfg(feature = "polars")]
#[cfg_attr(feature = "profiling", tracing::instrument(skip(client), fields(dataset_id = %dataset_id)))]
async fn handle_upload_dataset(
    client: &Client,
    dataset_id: String,
    annotation_set_id: Option<String>,
    annotations: Option<PathBuf>,
    images: Option<PathBuf>,
    groups: Vec<SplitTarget>,
    seed: Option<String>,
) -> Result<(), Error> {
    // Fail before anything is uploaded.
    if !groups.is_empty() {
        validate_targets(&groups)?;
    }

    if annotations.is_none() && images.is_none() {
        return Err(Error::InvalidParameters(
            "Must provide at least one of --annotations or --images".to_owned(),
        ));
    }

    // Before anything is created in Studio, so invalid metadata fails early.
    let interpretation = annotations
        .as_deref()
        .map(edgefirst_client::format::DatasetMetadata::read)
        .transpose()?
        .map(|m| m.mask_interpretation)
        .unwrap_or_default();

    #[cfg(feature = "profiling")]
    let _resolve_span = tracing::info_span!("resolve_annotation_set").entered();

    let dataset_id_parsed: edgefirst_client::DatasetID = dataset_id.clone().try_into()?;

    // Resolve annotation_set_id: use provided, find existing, or create new
    let annotation_set_id = if let Some(as_id) = annotation_set_id {
        Some(as_id)
    } else if annotations.is_some() {
        // Annotations provided but no annotation_set_id - auto-resolve
        let existing_sets = client.annotation_sets(dataset_id_parsed, None).await?;
        if let Some(first_set) = existing_sets.first() {
            let set_id = first_set.id().to_string();
            println!(
                "Using existing annotation set: {} ({})",
                first_set.name(),
                set_id
            );
            Some(set_id)
        } else {
            // Create new annotation set named "annotations"
            println!("Creating new annotation set: annotations");
            let new_id = client
                .create_annotation_set(dataset_id_parsed, "annotations", None)
                .await?;
            println!("Created annotation set: {}", new_id);
            Some(new_id.to_string())
        }
    } else {
        None
    };

    #[cfg(feature = "profiling")]
    drop(_resolve_span);

    // Warning: annotation_set_id provided but no annotations
    if annotation_set_id.is_some() && annotations.is_none() {
        eprintln!("⚠️  Warning: --annotation-set-id provided but no --annotations file.");
        eprintln!("   No annotations will be read or uploaded.");
        eprintln!("   Only images will be imported.");
    }

    // Determine images path
    let images_path = determine_images_path(&annotations, &images)?;

    #[cfg(feature = "profiling")]
    let _prep_span = tracing::info_span!("preparation").entered();

    // Create a spinner for the preparation phase
    let prep_bar = indicatif::ProgressBar::new_spinner();
    prep_bar.set_style(
        indicatif::ProgressStyle::with_template("{spinner:.cyan} {msg}")
            .unwrap()
            .tick_strings(&["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"]),
    );
    prep_bar.enable_steady_tick(std::time::Duration::from_millis(100));

    // Parse annotations from Arrow if provided, or build samples from directory
    let should_upload_annotations = annotations.is_some() && annotation_set_id.is_some();
    let mut samples = if annotations.is_some() {
        #[cfg(feature = "profiling")]
        let _arrow_span = tracing::info_span!("parse_arrow").entered();
        prep_bar.set_message("Reading Arrow file...");
        parse_arrow_samples(
            &annotations,
            &images_path,
            should_upload_annotations,
            groups.is_empty(),
            &prep_bar,
        )?
    } else {
        #[cfg(feature = "profiling")]
        let _scan_span = tracing::info_span!("scan_directory").entered();
        prep_bar.set_message("Scanning directory for images...");
        build_samples_from_directory(&images_path, &prep_bar)?
    };
    prep_bar.finish_and_clear();

    #[cfg(feature = "profiling")]
    drop(_prep_span);

    if let Some(arrow_path) = &annotations {
        let (df, _) = edgefirst_client::format::read_dataset_dataframe(arrow_path)?;
        if !groups.is_empty()
            && let Some(warning) = arrow_group_warning(&df)
        {
            println!("{warning}");
        }
        for warning in unstored_column_warnings(&df) {
            println!("{warning}");
        }
    }

    if let Some(warning) = drop_flagged_for_upload(&mut samples) {
        println!("{warning}");
    }
    if let Some(warning) = drop_label_maps_for_upload(&mut samples, interpretation) {
        println!("{warning}");
    }
    for warning in edgefirst_client::masks_to_polygons(&mut samples).warnings() {
        println!("⚠ {warning}");
    }
    if let Some(warning) = score_collapse_warning(&samples) {
        println!("{warning}");
    }

    if samples.is_empty() {
        return Err(Error::InvalidParameters(
            "No samples to upload. Check that images exist.".to_owned(),
        ));
    }

    if !groups.is_empty() {
        if samples.iter().any(|s| s.sequence_name.is_some()) {
            let sequences: Vec<serde_json::Value> = client
                .rpc(
                    "sequences.list".to_owned(),
                    Some(serde_json::json!({ "dataset_id": dataset_id_parsed })),
                )
                .await?;
            let names: Vec<String> = sequences
                .iter()
                .filter_map(|s| s["name"].as_str().map(str::to_owned))
                .collect();
            if let Some(warning) = appended_sequences_warning(&names, &samples) {
                println!("{warning}");
            }
        }
        let seed =
            seed.unwrap_or_else(|| uuid::Uuid::new_v4().simple().to_string()[..16].to_owned());
        let outcome = assign_upload_groups(&mut samples, &groups, &seed);
        print!("{}", format_upload_groups(&seed, &outcome, samples.len()));
    }

    // Generate UUIDs for upload (sample.uuid and sequence_uuid for sequences)
    // These are required by Studio but not persisted to Arrow/JSON files
    generate_upload_uuids(client, &mut samples, dataset_id_parsed).await?;

    let total_samples = samples.len();
    println!(
        "Uploading {} samples to dataset {}...",
        total_samples, dataset_id
    );

    let bar = indicatif::ProgressBar::new(total_samples as u64);
    bar.set_style(
        indicatif::ProgressStyle::with_template(
            "[{elapsed_precise} ETA: {eta}] Uploading samples: {wide_bar:.yellow} {human_pos}/{human_len}"
        )
        .unwrap()
        .progress_chars("█▇▆▅▄▃▂▁  "),
    );

    // Progress: each populate_samples call emits one Progress message per sample
    // whose files have finished uploading. With pipelined (concurrent) batches
    // these messages interleave across batches, so we advance the bar by one per
    // message (globally correct) rather than tracking a per-batch offset, which
    // only worked while batches ran one at a time.
    let (tx, mut rx) = tokio::sync::mpsc::channel::<edgefirst_client::Progress>(64);
    tokio::spawn(async move {
        while rx.recv().await.is_some() {
            bar.inc(1);
        }
        bar.finish_with_message("Upload complete");
    });

    // Batch size of 50 chosen for retry resilience: if a batch fails, only 50
    // samples need to be retried instead of 500. This adds ~10x more API calls
    // but improves reliability for large uploads over unreliable connections.
    const BATCH_SIZE: usize = 50;

    // Number of batches uploaded concurrently. Each worker runs a batch's
    // `populate2` RPC then its presigned-URL file uploads; running several
    // concurrently overlaps one batch's RPC with another's uploads. A val depth
    // sweep (1/2/4/8) showed throughput scaling cleanly with depth but strong
    // diminishing returns past 4 — depth 4 reached ~93% of depth-8 throughput at
    // half the concurrent S3/populate2 load — so 4 is the default sweet spot.
    // Override with the EDGEFIRST_UPLOAD_BATCHES env var for tuning.
    const DEFAULT_BATCH_CONCURRENCY: usize = 4;
    let batch_concurrency = std::env::var("EDGEFIRST_UPLOAD_BATCHES")
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
        .filter(|&n| n > 0)
        .unwrap_or(DEFAULT_BATCH_CONCURRENCY);

    let annotation_set_id_parsed = if should_upload_annotations {
        Some(annotation_set_id.unwrap().try_into()?)
    } else {
        None
    };

    // Pre-create the dataset's groups serially before the pipelined upload below.
    // `populate2` creates a group only when it is missing; with batches uploading
    // concurrently, the first wave would otherwise each find the group absent and
    // race to create it, and all but one fail with "Group already exists". Creating
    // the groups up front makes every concurrent call take the existing-group path.
    {
        let mut seen = std::collections::HashSet::new();
        for group in samples.iter().filter_map(|s| s.group()) {
            if seen.insert(group.as_str()) {
                client.get_or_create_group(dataset_id_parsed, group).await?;
            }
        }
    }

    // Pre-create the dataset's labels serially before the pipelined upload, for
    // the same reason as groups but it matters far more under concurrency: server
    // tracing showed concurrent `populate2` calls racing on per-annotation
    // AddLabel (find-or-create the label) is the dominant cost. We already know
    // the full label set from the annotations, so create the missing ones once,
    // up front, in a single request; every concurrent call then finds them.
    {
        let (label_names, label_indices) = Client::collect_labels_from_samples(&samples)?;
        if !label_names.is_empty() {
            log::debug!("Pre-creating {} labels before upload", label_names.len());
            client
                .add_labels_with_indices(dataset_id_parsed, &label_names, label_indices.as_slice())
                .await?;

            // Confirm every label is committed server-side BEFORE launching the
            // concurrent batches, so populate2 never has to create a label under
            // contention. `add_labels` is awaited above, but we verify rather than
            // assume — a missing label here means the concurrent AddLabel race
            // would reappear, so fail fast instead of starting the upload.
            let now_present: std::collections::HashSet<String> = client
                .labels(dataset_id_parsed, None)
                .await?
                .into_iter()
                .map(|label| label.name().to_string())
                .collect();
            let expected_names: std::collections::HashSet<&str> =
                label_names.iter().map(|s| s.as_str()).collect();
            if let Some(missing) = expected_names.iter().find(|n| !now_present.contains(**n)) {
                return Err(edgefirst_client::Error::InvalidParameters(format!(
                    "label pre-creation did not complete: '{missing}' not present after creation"
                )));
            }
            log::debug!(
                "Verified {} labels present before upload",
                label_names.len()
            );
        }
    }

    // One sequence and group per batch; see create_sequence_aware_batches.
    let batches = create_sequence_aware_batches(samples, BATCH_SIZE);
    let total_batches = batches.len();

    log::debug!(
        "Created {} batches (one sequence and group each), \
         uploading up to {} concurrently",
        total_batches,
        batch_concurrency
    );

    #[cfg(feature = "profiling")]
    let upload_span = tracing::info_span!(
        "upload",
        total_batches = total_batches,
        total_samples = total_samples,
        batch_concurrency = batch_concurrency
    );
    // Enter a clone on this task so the `upload` span gets a wall-clock duration;
    // the original handle is cloned into each worker below as the explicit parent
    // of its `batch` span (an entered-guard parent does not cross `spawn`).
    #[cfg(feature = "profiling")]
    let _upload_entered = upload_span.clone().entered();

    #[cfg(feature = "profiling")]
    use tracing::Instrument as _;

    // Reset reliable timing accumulators and start the upload-phase wall clock.
    // This covers only the concurrent batch upload below, not group/label
    // pre-creation. Unlike async tracing spans (which fragment across worker
    // threads), these are `Instant`/atomic measurements safe to read as latency.
    #[cfg(feature = "profiling")]
    edgefirst_client::upload_stats::reset();
    #[cfg(feature = "profiling")]
    let upload_wall_start = std::time::Instant::now();

    // Upload batches through a fixed pool of independently-scheduled worker tasks.
    // A `buffer_unordered` combinator is driven by a single task and in practice
    // collapsed to ~1 batch in flight after the initial burst; with a worker pool
    // each worker is its own tokio task, so N batches genuinely run concurrently
    // and one batch's `populate2` RPC overlaps another's S3 file uploads.
    let n_workers = batch_concurrency.min(total_batches.max(1));

    // Shared work queue. The mutex guards only the iterator's `.next()` (instant,
    // never held across an await), so workers contend only momentarily to claim
    // the next batch, never while uploading.
    let queue = std::sync::Arc::new(tokio::sync::Mutex::new(batches.into_iter().enumerate()));

    let mut workers: tokio::task::JoinSet<
        Result<Vec<edgefirst_client::SamplesPopulateResult>, Error>,
    > = tokio::task::JoinSet::new();

    for _ in 0..n_workers {
        let client = (*client).clone();
        let queue = queue.clone();
        let tx = tx.clone();
        #[cfg(feature = "profiling")]
        let upload_span = upload_span.clone();
        workers.spawn(async move {
            let mut results = Vec::new();
            loop {
                // Hold the lock only for `.next()`, then release before uploading.
                let next = { queue.lock().await.next() };
                let Some((batch_index, batch)) = next else {
                    break;
                };
                #[cfg(feature = "profiling")]
                let batch_size = batch.len();
                #[cfg(not(feature = "profiling"))]
                let _ = batch_index;
                let fut = client.populate_samples(
                    dataset_id_parsed,
                    annotation_set_id_parsed,
                    batch,
                    Some(tx.clone()),
                );
                #[cfg(feature = "profiling")]
                let fut = fut.instrument(tracing::info_span!(
                    parent: &upload_span,
                    "batch",
                    batch_num = batch_index + 1,
                    size = batch_size
                ));
                results.extend(fut.await?);
            }
            Ok(results)
        });
    }

    // Drop our own progress sender so the consumer task finishes once every
    // worker's clone is gone.
    drop(tx);

    // Collect results, aborting the whole upload on the first batch error to
    // preserve the previous serial `?` semantics.
    let mut all_results: Vec<edgefirst_client::SamplesPopulateResult> = Vec::new();
    let mut first_error: Option<Error> = None;
    while let Some(joined) = workers.join_next().await {
        match joined {
            Ok(Ok(batch_results)) => all_results.extend(batch_results),
            Ok(Err(e)) => {
                first_error.get_or_insert(e);
                workers.abort_all();
            }
            Err(join_err) if join_err.is_cancelled() => {}
            Err(join_err) => {
                first_error.get_or_insert(Error::from(std::io::Error::other(format!(
                    "upload worker panicked: {join_err}"
                ))));
                workers.abort_all();
            }
        }
    }

    #[cfg(feature = "profiling")]
    drop(_upload_entered);

    if let Some(e) = first_error {
        return Err(e);
    }

    // Reliable upload-phase summary (profiling builds): wall-clock, effective
    // bandwidth, and aggregate RPC vs file-upload time summed across batches.
    // `(rpc + upload) / wall` is the effective parallelism actually achieved.
    #[cfg(feature = "profiling")]
    {
        let wall = upload_wall_start
            .elapsed()
            .as_secs_f64()
            .max(f64::MIN_POSITIVE);
        let (rpc_ns, upload_ns, bytes) = edgefirst_client::upload_stats::snapshot();
        let rpc_s = rpc_ns as f64 / 1e9;
        let upload_s = upload_ns as f64 / 1e9;
        let mb = bytes as f64 / 1_048_576.0;
        println!(
            "Upload timing: {} samples in {:.1}s ({:.1} samp/s); {:.1} MB at {:.2} MB/s; \
             RPC {:.1}s + file-upload {:.1}s across batches (effective parallelism {:.2}x, \
             concurrency {})",
            all_results.len(),
            wall,
            all_results.len() as f64 / wall,
            mb,
            mb / wall,
            rpc_s,
            upload_s,
            (rpc_s + upload_s) / wall,
            batch_concurrency,
        );
    }

    println!("Successfully uploaded {} samples", all_results.len());
    for result in all_results.iter().take(10) {
        println!("  Sample UUID: {}", result.uuid);
    }
    if all_results.len() > 10 {
        println!("  ... and {} more", all_results.len() - 10);
    }

    Ok(())
}

#[cfg(not(feature = "polars"))]
async fn handle_upload_dataset(
    _client: &Client,
    _dataset_id: String,
    _annotation_set_id: Option<String>,
    _annotations: Option<PathBuf>,
    _images: Option<PathBuf>,
    _groups: Vec<SplitTarget>,
    _seed: Option<String>,
) -> Result<(), Error> {
    Err(Error::FeatureNotEnabled("polars".to_owned()))
}

async fn handle_experiments(
    client: &Client,
    project_id: Option<String>,
    name: Option<String>,
) -> Result<(), Error> {
    let projects = if let Some(project_id) = project_id {
        vec![client.project(project_id.try_into()?).await?]
    } else {
        client.projects(None).await?
    };

    for project in projects {
        println!("{}", project.name());

        let experiments = client.experiments(project.id(), name.as_deref()).await?;
        for experiment in experiments {
            println!(
                "    [{}] {}: {}",
                experiment.id(),
                experiment.name(),
                experiment.description()
            );
        }
    }
    Ok(())
}

async fn handle_experiment(client: &Client, experiment_id: String) -> Result<(), Error> {
    let experiment = client.experiment(experiment_id.try_into()?).await?;
    println!(
        "[{}] {}: {}",
        experiment.id(),
        experiment.name(),
        experiment.description()
    );
    Ok(())
}

async fn print_training_session_with_artifacts(
    client: &Client,
    session: &TrainingSession,
) -> Result<(), Error> {
    println!(
        "{} ({}) {}",
        session.id(),
        session.task().status(),
        session.name()
    );

    for artifact in client.artifacts(session.id()).await? {
        println!("    - {}", artifact.name());
    }
    Ok(())
}

async fn handle_training_sessions(
    client: &Client,
    experiment_id: Option<String>,
    name: Option<String>,
) -> Result<(), Error> {
    if let Some(experiment_id) = experiment_id {
        let sessions = client
            .training_sessions(experiment_id.try_into()?, name.as_deref())
            .await?;
        for session in sessions {
            print_training_session_with_artifacts(client, &session).await?;
        }
    } else {
        let projects = client.projects(None).await?;
        for project in projects {
            let trainers = client.experiments(project.id(), None).await?;
            for trainer in trainers {
                let sessions = client
                    .training_sessions(trainer.id(), name.as_deref())
                    .await?;
                for session in sessions {
                    print_training_session_with_artifacts(client, &session).await?;
                }
            }
        }
    }
    Ok(())
}

async fn handle_training_session(
    client: &Client,
    training_session_id: String,
    model: bool,
    dataset: bool,
    artifacts: bool,
    monitor: bool,
) -> Result<(), Error> {
    let session = client
        .training_session(training_session_id.clone().try_into()?)
        .await?;
    let task_id = session.task().id();

    if monitor {
        println!("{} {}", session.id(), session.name());
        return monitor_task(client, task_id).await;
    }

    println!(
        "{} ({}) {}",
        session.id(),
        session.task().status(),
        session.name()
    );
    print_task_stages(&client.task_info(task_id).await?);

    if model {
        println!("Model Parameters: {:?}", session.model_params());
    }

    if dataset {
        println!("Dataset Parameters: {:?}", session.dataset_params());
    }

    if artifacts {
        println!("Artifacts:");
        for artifact in client.artifacts(training_session_id.try_into()?).await? {
            println!("    - {}", artifact.name());
        }
    }
    Ok(())
}

async fn handle_download_artifact(
    client: &Client,
    session_id: String,
    name: String,
    output: Option<PathBuf>,
) -> Result<(), Error> {
    use indicatif::{ProgressBar, ProgressStyle};
    use tokio::sync::mpsc;

    let bar = ProgressBar::new(0);
    bar.set_style(ProgressStyle::with_template("[{elapsed_precise}] [{wide_bar:.yellow}] {bytes}/{total_bytes} ({bytes_per_sec}, {eta})").unwrap().progress_chars("█▇▆▅▄▃▂▁  "));

    let (tx, mut rx) = mpsc::channel::<Progress>(1);

    tokio::spawn(async move {
        while let Some(progress) = rx.recv().await {
            if progress.total > 0 {
                bar.set_length(progress.total as u64);
                bar.set_position(progress.current as u64);
            }
        }
    });

    client
        .download_artifact(session_id.try_into()?, &name, output, Some(tx))
        .await?;
    Ok(())
}

async fn handle_upload_artifact(
    client: &Client,
    session_id: String,
    path: PathBuf,
    name: Option<String>,
) -> Result<(), Error> {
    let name = name.unwrap_or_else(|| {
        path.file_name()
            .and_then(|n| n.to_str())
            .map(|s| s.to_owned())
            .unwrap()
    });
    let session = client.training_session(session_id.try_into()?).await?;
    session.upload_artifact(client, &name, path).await?;
    Ok(())
}

/// Parse a repeatable `--param PATH=VALUE` argument.  Values are parsed as
/// JSON so numbers and booleans keep their types; anything that isn't
/// valid JSON is treated as a plain string.
fn parse_param(arg: &str) -> Result<(String, Parameter), ParameterIssue> {
    let malformed = || ParameterIssue {
        path: "--param".to_owned(),
        message: format!("expected PATH=VALUE, got '{arg}'"),
    };
    let (key, value) = arg.split_once('=').ok_or_else(malformed)?;
    if key.is_empty() {
        return Err(malformed());
    }
    let param = serde_json::from_str::<Parameter>(value)
        .unwrap_or_else(|_| Parameter::String(value.to_owned()));
    Ok((key.to_owned(), param))
}

/// Parse every `--param` argument, returning [`Error::ParameterValidation`]
/// for malformed arguments and paths given more than once.
fn parse_params(args: &[String]) -> Result<std::collections::HashMap<String, Parameter>, Error> {
    let mut params = std::collections::HashMap::new();
    let mut issues = Vec::new();
    for arg in args {
        match parse_param(arg) {
            Ok((key, _)) if params.contains_key(&key) => issues.push(ParameterIssue {
                path: key,
                message: "is given more than once".to_owned(),
            }),
            Ok((key, value)) => {
                params.insert(key, value);
            }
            Err(issue) => issues.push(issue),
        }
    }
    if issues.is_empty() {
        Ok(params)
    } else {
        Err(Error::ParameterValidation(issues))
    }
}

/// Name a request field as the CLI argument that sets it.
fn request_field_flag(path: &str) -> &str {
    match path {
        "project_id" => "PROJECT_ID",
        "trainer_type" => "--trainer-type",
        "experiment_id" => "--experiment-id",
        "dataset_id" => "--dataset-id",
        "annotation_set_id" => "--annotation-set-id",
        "tag_name" => "--tag",
        "train_group" => "--train-group",
        "val_group" => "--val-group",
        "weights_session" => "--weights-session",
        "weights_artifact" => "--weights-artifact",
        other => other,
    }
}

/// Render launch issues one per line as `path: message`.
fn render_issues(issues: &[ParameterIssue]) -> String {
    issues
        .iter()
        .map(|i| format!("{}: {}", request_field_flag(&i.path), i.message))
        .collect::<Vec<_>>()
        .join("\n")
}

fn json_text<T: serde::Serialize>(value: &T) -> String {
    serde_json::to_string(value).unwrap_or_else(|_| "null".to_owned())
}

/// Render an app parameter as `path [kind] (details)`.
fn render_parameter(p: &AppParameter) -> String {
    let kind = json_text(&p.kind);
    let mut details = Vec::new();
    if p.required {
        details.push("required".to_owned());
    }
    if let Some(default) = &p.default {
        details.push(format!("default: {}", json_text(default)));
    }
    if let (Some(min), Some(max)) = (p.min, p.max) {
        details.push(format!("range: {min}..{max}"));
    }
    if !p.options.is_empty() {
        let options = p.options.iter().map(json_text).collect::<Vec<_>>();
        details.push(format!("options: [{}]", options.join(", ")));
    }
    match &p.condition {
        Some(ParameterCondition::Toggle { path, on }) => {
            details.push(format!("when {path} is {}", if *on { "on" } else { "off" }));
        }
        Some(ParameterCondition::Option { path, value }) => {
            details.push(format!("when {path} = {}", json_text(value)));
        }
        None => {}
    }
    let mut line = format!("{} [{}]", p.path, kind.trim_matches('"'));
    if !details.is_empty() {
        line.push_str(&format!(" ({})", details.join(", ")));
    }
    line
}

struct StartTrainingSessionArgs {
    project_id: String,
    name: String,
    experiment_id: String,
    trainer_type: String,
    dataset_id: String,
    annotation_set_id: String,
    tag: Option<String>,
    train_group: Option<String>,
    val_group: Option<String>,
    params: Vec<String>,
    session_name: Option<String>,
    session_description: Option<String>,
    weights_session: Option<String>,
    weights_artifact: Option<String>,
    dry_run: bool,
    local: bool,
    kubernetes: bool,
    monitor: bool,
}

async fn handle_start_training_session(
    client: &Client,
    args: StartTrainingSessionArgs,
) -> Result<(), Error> {
    let params = parse_params(&args.params)?;

    let request = StartTrainingRequest {
        project_id: args.project_id.try_into()?,
        name: args.name,
        experiment_id: args.experiment_id.try_into()?,
        trainer_type: args.trainer_type,
        dataset_id: args.dataset_id.try_into()?,
        annotation_set_id: args.annotation_set_id.try_into()?,
        tag_name: args.tag,
        train_group: args.train_group,
        val_group: args.val_group,
        session_name: args.session_name,
        session_description: args.session_description,
        weights_session: args.weights_session.map(TryInto::try_into).transpose()?,
        weights_artifact: args.weights_artifact,
        params,
        is_local: args.local,
        is_kubernetes: args.kubernetes,
    };

    if args.dry_run {
        let plan = client.preview_training_session(&request).await?;
        println!(
            "{}",
            serde_json::to_string_pretty(&plan.request).map_err(Error::from)?
        );
        match &plan.dataset_tag {
            Some(tag) => eprintln!("Dataset tag: {tag}"),
            None => eprintln!("Dataset tag: none (HEAD)"),
        }
        for warning in &plan.warnings {
            eprintln!("Warning: {warning}");
        }
        return Ok(());
    }

    let session = client.start_training_session(request).await?;
    println!("Started training session {}", session);

    if args.monitor {
        monitor_task(client, session.task_id).await?;
    }
    Ok(())
}

async fn handle_update_training_session(
    client: &Client,
    session_id: String,
    name: Option<String>,
    description: Option<String>,
) -> Result<(), Error> {
    if name.is_none() && description.is_none() {
        return Err(Error::InvalidParameters(
            "at least one of --name or --description is required".to_owned(),
        ));
    }
    let session = client
        .update_training_session(
            session_id.try_into()?,
            name.as_deref(),
            description.as_deref(),
        )
        .await?;
    println!(
        "{} {}: {}",
        session.id(),
        session.name(),
        session.description()
    );
    Ok(())
}

async fn handle_delete_training_sessions(
    client: &Client,
    session_ids: Vec<String>,
) -> Result<(), Error> {
    let ids = session_ids
        .into_iter()
        .map(TryInto::try_into)
        .collect::<Result<Vec<_>, _>>()?;
    client.delete_training_sessions(&ids).await?;
    for id in ids {
        println!("Deleted training session {}", id);
    }
    println!("Note: validation sessions attached to deleted training sessions are also removed.");
    Ok(())
}

async fn handle_trainer_schemas(client: &Client) -> Result<(), Error> {
    for app in client.apps(Some("trainer")).await? {
        println!("{}: {} ({})", app.name, app.title, app.version);
    }
    Ok(())
}

/// Print schema fields recursively, indenting nested children.
fn print_schema_fields(fields: &[SchemaField], indent: usize) {
    for field in fields {
        let name = field.name.as_deref().unwrap_or("<unnamed>");
        let field_type = field
            .field_type
            .map(|t| format!("{:?}", t).to_lowercase())
            .unwrap_or_else(|| "unknown".to_owned());
        let mut details = Vec::new();
        if field.required {
            details.push("required".to_owned());
        }
        if let Some(default) = &field.default {
            details.push(format!("default: {:?}", default));
        }
        if let (Some(min), Some(max)) = (field.min, field.max) {
            details.push(format!("range: {}..{}", min, max));
        }
        if !field.options.is_empty() {
            let options = field
                .options
                .iter()
                .filter_map(|o| o.name.as_ref())
                .map(|n| format!("{:?}", n))
                .collect::<Vec<_>>()
                .join(", ");
            details.push(format!("options: [{}]", options));
        }
        let details = if details.is_empty() {
            String::new()
        } else {
            format!(" ({})", details.join(", "))
        };
        println!(
            "{}{} [{}]{}",
            "    ".repeat(indent),
            name,
            field_type,
            details
        );
        print_schema_fields(&field.children, indent + 1);
        for option in &field.options {
            print_schema_fields(&option.children, indent + 1);
        }
    }
}

async fn handle_trainer_schema(client: &Client, app: &str, json: bool) -> Result<(), Error> {
    let parameters = client.app(app).await?.schema.parameters();
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&parameters).map_err(Error::from)?
        );
    } else {
        for parameter in &parameters {
            println!("{}", render_parameter(parameter));
        }
    }
    Ok(())
}

async fn handle_tasks(
    client: &Client,
    stages: bool,
    name: Option<String>,
    workflow: Option<String>,
    status: Option<String>,
    manager: Option<String>,
) -> Result<(), Error> {
    let tasks = client
        .tasks(
            name.as_deref(),
            workflow.as_deref(),
            status.as_deref(),
            manager.as_deref(),
        )
        .await?;
    for task in tasks {
        println!("{} => {}", task, task.status());

        if stages {
            let info = client.task_info(task.id()).await?;
            println!("    {:?}", info.stages());
        }
    }
    Ok(())
}

async fn handle_task(client: &Client, task_id: String, monitor: bool) -> Result<(), Error> {
    let task_id = task_id.try_into()?;
    if monitor {
        monitor_task(client, task_id).await
    } else {
        let info = client.task_info(task_id).await?;

        // Display formatted task information
        println!("[{}] {}", info.id(), info.workflow());
        println!("  Description: {}", info.description());
        println!(
            "  Status:      {}",
            info.status()
                .clone()
                .unwrap_or_else(|| "unknown".to_string())
        );
        if let Some(message) = info.message()
            && !message.is_empty()
        {
            println!("  Message:     {}", message);
        }
        for error in info.error_messages() {
            println!("  Error:       {}", error);
        }
        if let Some(project_id) = info.project_id() {
            println!("  Project:     {}", project_id);
        }
        println!(
            "  Created:     {}",
            info.created().format("%Y-%m-%d %H:%M:%S UTC")
        );
        println!(
            "  Completed:   {}",
            info.completed().format("%Y-%m-%d %H:%M:%S UTC")
        );

        print_task_stages(&info);

        Ok(())
    }
}

/// Whether a task has reached a terminal state: a failure status, or an end
/// date later than its creation date.
fn task_finished(info: &TaskInfo) -> bool {
    let failed = matches!(
        info.status()
            .as_deref()
            .unwrap_or_default()
            .to_lowercase()
            .as_str(),
        "failed" | "error" | "cancelled" | "canceled"
    );
    failed || info.completed() > info.created()
}

/// Print a task's stages with their progress, status and message.
fn print_task_stages(info: &TaskInfo) {
    let stages = info.stages();
    if stages.is_empty() {
        return;
    }
    println!("  Stages:");
    for (name, stage) in &stages {
        let status = stage.status().clone().unwrap_or_default();
        let pct = stage.percentage();
        let message = stage.message().clone().unwrap_or_default();
        if message.is_empty() {
            println!("    {:<20} {:>3}% ({})", name, pct, status);
        } else {
            println!("    {:<20} {:>3}% ({}) - {}", name, pct, status, message);
        }
    }
}

/// Monitor a task's progress with a progress bar until completion.
/// Polls the task status every 2 seconds and displays stage progress.
async fn monitor_task(client: &Client, task_id: TaskID) -> Result<(), Error> {
    use indicatif::{MultiProgress, ProgressBar, ProgressStyle};
    use std::{collections::HashMap, time::Duration};

    let multi = MultiProgress::new();
    let mut stage_bars: HashMap<String, ProgressBar> = HashMap::new();

    let spinner_style = ProgressStyle::with_template("{spinner:.green} [{elapsed_precise}] {msg}")
        .unwrap()
        .tick_chars("⠁⠂⠄⡀⢀⠠⠐⠈ ");

    let progress_style =
        ProgressStyle::with_template("  {spinner:.cyan} {msg:<30} [{bar:40.cyan/blue}] {pos:>3}%")
            .unwrap()
            .progress_chars("█▇▆▅▄▃▂▁  ");

    // Main task progress bar
    let main_bar = multi.add(ProgressBar::new_spinner());
    main_bar.set_style(spinner_style.clone());
    main_bar.enable_steady_tick(Duration::from_millis(100));

    loop {
        let info = client.task_info(task_id).await?;
        let status = info
            .status()
            .clone()
            .unwrap_or_else(|| "unknown".to_string());
        let stages = info.stages();

        // Update main bar with task status
        main_bar.set_message(format!("Task {} - Status: {}", task_id, status));

        // Update or create stage progress bars
        for (stage_name, stage) in &stages {
            let bar = stage_bars.entry(stage_name.clone()).or_insert_with(|| {
                let bar = multi.add(ProgressBar::new(100));
                bar.set_style(progress_style.clone());
                bar
            });

            let stage_status = stage.status().clone().unwrap_or_default();
            let percentage = stage.percentage() as u64;

            bar.set_position(percentage);
            bar.set_message(format!("{}: {}", stage_name, stage_status));

            // Mark completed stages
            if percentage >= 100 || stage_status == "completed" || stage_status == "done" {
                bar.finish();
            }
        }

        if task_finished(&info) {
            main_bar.finish_with_message(format!("Task {} - Status: {} ✓", task_id, status));

            // Finish all stage bars
            for bar in stage_bars.values() {
                bar.finish();
            }

            let failed = matches!(status.to_lowercase().as_str(), "failed" | "error");

            // Print final summary
            println!("\nTask completed with status: {}", status);
            if let Some(message) = info.message()
                && !message.is_empty()
            {
                if failed {
                    eprintln!("Message: {}", message);
                } else {
                    println!("Message: {}", message);
                }
            }
            for error in info.error_messages() {
                if failed {
                    eprintln!("Error: {}", error);
                } else {
                    println!("Error: {}", error);
                }
            }
            if !stages.is_empty() {
                println!("Stages:");
                for (name, stage) in &stages {
                    let stage_status = stage.status().clone().unwrap_or_default();
                    let message = stage.message().clone().unwrap_or_default();
                    if message.is_empty() {
                        println!("  {} - {}% ({})", name, stage.percentage(), stage_status);
                    } else {
                        println!(
                            "  {} - {}% ({}) - {}",
                            name,
                            stage.percentage(),
                            stage_status,
                            message
                        );
                    }
                }
            }

            if failed {
                // Find and print any error messages from stages
                for (name, stage) in &stages {
                    if let Some(msg) = stage.message()
                        && !msg.is_empty()
                    {
                        eprintln!("Error in stage '{}': {}", name, msg);
                    }
                }
                eprintln!("Task {} failed with status: {}", task_id, status);
                return Err(already_reported());
            }
            break;
        }

        tokio::time::sleep(Duration::from_secs(2)).await;
    }

    Ok(())
}

async fn handle_validation_sessions(client: &Client, project_id: String) -> Result<(), Error> {
    let sessions = client.validation_sessions(project_id.try_into()?).await?;
    for session in sessions {
        println!(
            "[{}] {}: {}",
            session.id(),
            session.name(),
            session.description()
        );
    }
    Ok(())
}

async fn handle_validation_session(client: &Client, session_id: String) -> Result<(), Error> {
    let session = client.validation_session(session_id.try_into()?).await?;
    println!(
        "[{}] {}: {}",
        session.id(),
        session.name(),
        session.description()
    );
    Ok(())
}

async fn handle_update_validation_session(
    client: &Client,
    session_id: String,
    name: Option<String>,
    description: Option<String>,
) -> Result<(), Error> {
    if name.is_none() && description.is_none() {
        return Err(Error::InvalidParameters(
            "at least one of --name or --description is required".to_owned(),
        ));
    }
    let session = client
        .update_validation_session(
            session_id.try_into()?,
            name.as_deref(),
            description.as_deref(),
        )
        .await?;
    println!(
        "[{}] {}: {}",
        session.id(),
        session.name(),
        session.description()
    );
    Ok(())
}

async fn handle_delete_validation_sessions(
    client: &Client,
    session_ids: Vec<String>,
) -> Result<(), Error> {
    let ids = session_ids
        .into_iter()
        .map(TryInto::try_into)
        .collect::<Result<Vec<_>, _>>()?;
    client.delete_validation_sessions(&ids).await?;
    for id in ids {
        println!("Deleted validation session {}", id);
    }
    Ok(())
}

async fn handle_validator_schemas(
    client: &Client,
    schema_type: Option<String>,
) -> Result<(), Error> {
    for schema in client.validator_schemas().await? {
        if let Some(filter) = &schema_type
            && &schema.schema_type != filter
        {
            continue;
        }
        println!("{}: {}", schema.schema_type, schema.name);
        print_schema_fields(&schema.schema, 1);
    }
    Ok(())
}

async fn handle_snapshots(client: &Client) -> Result<(), Error> {
    let snapshots = client.snapshots(None).await?;
    for snapshot in snapshots {
        println!(
            "[{}] {}: {} ({})",
            snapshot.id(),
            snapshot.description(),
            snapshot.path(),
            snapshot.status()
        );
    }
    Ok(())
}

async fn handle_snapshot(client: &Client, snapshot_id: String) -> Result<(), Error> {
    let snapshot_id = SnapshotID::try_from(snapshot_id.as_str())?;
    let snapshot = client.snapshot(snapshot_id).await?;
    println!(
        "[{}] {}\nPath: {}\nStatus: {}\nCreated: {}",
        snapshot.id(),
        snapshot.description(),
        snapshot.path(),
        snapshot.status(),
        snapshot.created()
    );
    Ok(())
}

/// Parameters for the unified create-snapshot command.
struct CreateSnapshotParams {
    source: String,
    annotation_set: Option<String>,
    description: Option<String>,
    from_path: bool,
    from_dataset: bool,
    monitor: bool,
}

/// Source type for snapshot creation, determined from user input.
enum SnapshotSource {
    /// Server-side dataset (optionally with specific annotation set)
    Dataset {
        dataset_id: DatasetID,
        annotation_set_id: Option<AnnotationSetID>,
    },
    /// Annotation set (parent dataset will be looked up)
    AnnotationSet(AnnotationSetID),
    /// Local file path (MCAP, Arrow, folder, or ZIP)
    LocalPath(PathBuf),
    /// EdgeFirst Dataset Format: paired .arrow and .zip files
    EdgeFirstFormat {
        arrow_path: PathBuf,
        zip_path: PathBuf,
    },
}

/// Parse the source argument to determine snapshot source type.
fn parse_snapshot_source(
    source: &str,
    annotation_set: Option<&str>,
    from_path: bool,
    from_dataset: bool,
) -> Result<SnapshotSource, Error> {
    // Explicit flags take precedence
    if from_path {
        return Ok(SnapshotSource::LocalPath(PathBuf::from(source)));
    }

    if from_dataset {
        let dataset_id = DatasetID::try_from(source)?;
        let annotation_set_id = annotation_set.map(AnnotationSetID::try_from).transpose()?;
        return Ok(SnapshotSource::Dataset {
            dataset_id,
            annotation_set_id,
        });
    }

    // Smart detection: check for ID prefixes
    if source.starts_with("ds-") {
        let dataset_id = DatasetID::try_from(source)?;
        let annotation_set_id = annotation_set.map(AnnotationSetID::try_from).transpose()?;
        return Ok(SnapshotSource::Dataset {
            dataset_id,
            annotation_set_id,
        });
    }

    if source.starts_with("as-") {
        let annotation_set_id = AnnotationSetID::try_from(source)?;
        return Ok(SnapshotSource::AnnotationSet(annotation_set_id));
    }

    // Check if it looks like a path (contains path separators or exists on disk)
    let path = PathBuf::from(source);
    if path.exists() || source.contains('/') || source.contains('\\') || source.contains('.') {
        // Check for EdgeFirst Dataset Format: .arrow file with paired .zip
        if let Some(ext) = path.extension().and_then(|e| e.to_str())
            && ext.eq_ignore_ascii_case("arrow")
            && path.exists()
        {
            // Look for paired .zip file with same base name
            let zip_path = path.with_extension("zip");
            if zip_path.exists() {
                return Ok(SnapshotSource::EdgeFirstFormat {
                    arrow_path: path,
                    zip_path,
                });
            }
        }
        return Ok(SnapshotSource::LocalPath(path));
    }

    // Default to treating unknown input as an error
    Err(Error::InvalidParameters(format!(
        "Could not determine source type for '{}'. Use --from-path or --from-dataset to be explicit.",
        source
    )))
}

/// Generate a description for the snapshot based on source.
fn generate_snapshot_description(source: &SnapshotSource, provided: Option<&str>) -> String {
    use chrono::Local;

    if let Some(desc) = provided {
        return desc.to_string();
    }

    let date = Local::now().format("%Y-%m-%d %H:%M");

    match source {
        SnapshotSource::Dataset { dataset_id, .. } => {
            format!("{} snapshot {}", dataset_id, date)
        }
        SnapshotSource::AnnotationSet(as_id) => {
            format!("{} snapshot {}", as_id, date)
        }
        SnapshotSource::LocalPath(path) => {
            let name = path.file_stem().and_then(|s| s.to_str()).unwrap_or("local");
            format!("{} {}", name, date)
        }
        SnapshotSource::EdgeFirstFormat { arrow_path, .. } => {
            let name = arrow_path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("edgefirst");
            format!("{} {}", name, date)
        }
    }
}

async fn handle_create_snapshot(
    client: &Client,
    params: CreateSnapshotParams,
) -> Result<(), Error> {
    use indicatif::{ProgressBar, ProgressStyle};
    use tokio::sync::mpsc;

    // Parse the source to determine what type of snapshot creation
    let source = parse_snapshot_source(
        &params.source,
        params.annotation_set.as_deref(),
        params.from_path,
        params.from_dataset,
    )?;

    // Generate description
    let description = generate_snapshot_description(&source, params.description.as_deref());

    match source {
        SnapshotSource::Dataset {
            dataset_id,
            annotation_set_id,
        } => {
            // Server-side creation from dataset
            let result = client
                .create_snapshot_from_dataset(dataset_id, &description, annotation_set_id)
                .await?;

            println!("Snapshot creation initiated: [{}]", result.id);

            if let Some(task_id) = result.task_id {
                println!("Task: [{}]", task_id);

                if params.monitor {
                    monitor_task(client, task_id).await?;
                }
            } else if params.monitor {
                println!("No task ID returned - operation may be synchronous");
            }
        }
        SnapshotSource::AnnotationSet(as_id) => {
            // Look up parent dataset from annotation set
            let annotation_set = client.annotation_set(as_id).await?;
            // `annotation_set()` is a HEAD-scoped lookup by ID, so
            // dataset_id is always populated here; None would mean a
            // malformed server response.
            let dataset_id = annotation_set.dataset_id().ok_or(Error::InvalidResponse)?;

            // Pass annotation_set_id explicitly for this annotation set
            let result = client
                .create_snapshot_from_dataset(dataset_id, &description, Some(as_id))
                .await?;

            println!(
                "Snapshot creation initiated from annotation set {}: [{}]",
                as_id, result.id
            );

            if let Some(task_id) = result.task_id {
                println!("Task: [{}]", task_id);

                if params.monitor {
                    monitor_task(client, task_id).await?;
                }
            } else if params.monitor {
                println!("No task ID returned - operation may be synchronous");
            }
        }
        SnapshotSource::LocalPath(path) => {
            // For directories, validate the structure before upload
            if path.is_dir() {
                use edgefirst_client::format::validate_dataset_structure;

                let issues = validate_dataset_structure(&path)?;
                if !issues.is_empty() {
                    let (errors, warnings): (Vec<_>, Vec<_>) =
                        issues.iter().partition(|i| i.is_critical());

                    // Print warnings but continue
                    for warning in &warnings {
                        eprintln!("Warning: {}", warning);
                    }

                    // Abort on errors
                    if !errors.is_empty() {
                        for error in errors.iter().take(10) {
                            eprintln!("Error: {}", error);
                        }
                        if errors.len() > 10 {
                            eprintln!(
                                "... and {} more; run validate-snapshot -v to list all",
                                errors.len() - 10
                            );
                        }
                        let hint = if errors.iter().any(|e| {
                            matches!(
                                e,
                                edgefirst_client::format::ValidationIssue::MissingArrowFile { .. }
                            )
                        }) {
                            " Use 'edgefirst generate-arrow' to create an Arrow file from images."
                        } else {
                            ""
                        };
                        return Err(Error::InvalidParameters(format!(
                            "Invalid snapshot structure: {} error(s) found.{hint}",
                            errors.len()
                        )));
                    }
                }
            }

            // Local file upload with progress bar
            let (tx, mut rx) = mpsc::channel::<Progress>(1);

            let bar = ProgressBar::new(0);
            bar.set_style(
                ProgressStyle::with_template(
                    "[{elapsed_precise} ETA: {eta}] {msg} {wide_bar:.yellow} {bytes}/{total_bytes}",
                )
                .unwrap()
                .progress_chars("█▇▆▅▄▃▂▁  "),
            );
            bar.set_message("Uploading");

            tokio::spawn(async move {
                while let Some(progress) = rx.recv().await {
                    let msg = progress.status.as_deref().unwrap_or("Uploading");
                    bar.set_message(msg.to_string());
                    if progress.total > 0 {
                        bar.set_length(progress.total as u64);
                        bar.set_position(progress.current as u64);
                    }
                }
                bar.finish_with_message("Done");
            });

            let path_str = path.to_str().ok_or_else(|| {
                Error::IoError(std::io::Error::new(
                    std::io::ErrorKind::InvalidInput,
                    "Path contains invalid UTF-8",
                ))
            })?;

            let snapshot = client.create_snapshot(path_str, Some(tx)).await?;
            println!(
                "Snapshot created: [{}] {}",
                snapshot.id(),
                snapshot.description()
            );
        }
        SnapshotSource::EdgeFirstFormat {
            arrow_path,
            zip_path,
        } => {
            // EdgeFirst Dataset Format: upload paired .arrow and .zip files
            let (tx, mut rx) = mpsc::channel::<Progress>(1);

            let bar = ProgressBar::new(0);
            bar.set_style(
                ProgressStyle::with_template(
                    "[{elapsed_precise} ETA: {eta}] {msg} {wide_bar:.yellow} {bytes}/{total_bytes}",
                )
                .unwrap()
                .progress_chars("█▇▆▅▄▃▂▁  "),
            );
            bar.set_message("Uploading");

            tokio::spawn(async move {
                while let Some(progress) = rx.recv().await {
                    let msg = progress.status.as_deref().unwrap_or("Uploading");
                    bar.set_message(msg.to_string());
                    if progress.total > 0 {
                        bar.set_length(progress.total as u64);
                        bar.set_position(progress.current as u64);
                    }
                }
                bar.finish_with_message("Done");
            });

            let arrow_str = arrow_path.to_str().ok_or_else(|| {
                Error::IoError(std::io::Error::new(
                    std::io::ErrorKind::InvalidInput,
                    "Arrow path contains invalid UTF-8",
                ))
            })?;
            let zip_str = zip_path.to_str().ok_or_else(|| {
                Error::IoError(std::io::Error::new(
                    std::io::ErrorKind::InvalidInput,
                    "ZIP path contains invalid UTF-8",
                ))
            })?;

            println!(
                "Uploading EdgeFirst Dataset Format:\n  Arrow: {}\n  ZIP: {}",
                arrow_path.display(),
                zip_path.display()
            );

            let snapshot = client
                .create_snapshot_edgefirst_format(arrow_str, zip_str, Some(&description), Some(tx))
                .await?;
            println!(
                "Snapshot created: [{}] {}",
                snapshot.id(),
                snapshot.description()
            );
        }
    }

    Ok(())
}

async fn handle_download_snapshot(
    client: &Client,
    snapshot_id: String,
    output: PathBuf,
) -> Result<(), Error> {
    use indicatif::{ProgressBar, ProgressStyle};
    use tokio::sync::mpsc;

    let (tx, mut rx) = mpsc::channel(1);

    let pb = ProgressBar::new(100);
    pb.set_style(
        ProgressStyle::default_bar()
            .template("[{elapsed_precise}] {bar:40.cyan/blue} {bytes}/{total_bytes} ({eta})")
            .unwrap()
            .progress_chars("=>-"),
    );

    tokio::spawn(async move {
        while let Some(Progress { current, total, .. }) = rx.recv().await {
            pb.set_length(total as u64);
            pb.set_position(current as u64);
        }
        pb.finish_with_message("Download complete");
    });

    let snapshot_id = SnapshotID::try_from(snapshot_id.as_str())?;
    client
        .download_snapshot(snapshot_id, output, Some(tx))
        .await?;
    println!("Snapshot downloaded successfully");
    Ok(())
}

struct RestoreSnapshotParams {
    project_id: String,
    snapshot_id: String,
    topics: Vec<String>,
    preferred_topic: Option<String>,
    fps: Option<u64>,
    autolabel: Vec<String>,
    model_session: Option<String>,
    model_artifact: Option<String>,
    autodepth: bool,
    dataset_id: Option<String>,
    annotation_set_id: Option<String>,
    dataset_name: Option<String>,
    dataset_description: Option<String>,
    monitor: bool,
}

fn restore_options(params: &RestoreSnapshotParams) -> Result<SnapshotRestoreOptions, Error> {
    let non_empty = |value: &Option<String>| value.clone().filter(|v| !v.is_empty());
    let destination = match params.dataset_id.as_deref() {
        Some(dataset_id) => {
            if non_empty(&params.dataset_name).is_some()
                || non_empty(&params.dataset_description).is_some()
            {
                return Err(Error::InvalidParameters(
                    "--dataset-name and --dataset-description cannot be combined with --dataset-id"
                        .to_owned(),
                ));
            }
            RestoreDestination::ExistingDataset {
                dataset_id: DatasetID::try_from(dataset_id)?,
                annotation_set_id: params
                    .annotation_set_id
                    .as_deref()
                    .map(AnnotationSetID::try_from)
                    .transpose()?,
            }
        }
        None => RestoreDestination::NewDataset {
            name: non_empty(&params.dataset_name),
            description: non_empty(&params.dataset_description),
        },
    };
    let annotations = match (
        params.model_session.as_deref(),
        params.model_artifact.as_deref(),
    ) {
        (Some(session), Some(artifact)) => RestoreAnnotations::Model {
            session: TrainingSessionID::try_from(session)?,
            artifact: artifact.to_owned(),
        },
        (None, None) if params.autolabel.is_empty() => RestoreAnnotations::FromSnapshot,
        (None, None) => RestoreAnnotations::Coco(params.autolabel.clone()),
        _ => {
            return Err(Error::InvalidParameters(
                "the model session and artifact must be given together".to_owned(),
            ));
        }
    };
    let mut options = SnapshotRestoreOptions::new()
        .with_destination(destination)
        .with_topics(params.topics.iter().cloned())
        .with_annotations(annotations)
        .with_autodepth(params.autodepth);
    if let Some(topic) = non_empty(&params.preferred_topic) {
        options = options.with_preferred_topic(topic);
    }
    if let Some(fps) = params.fps {
        options = options.with_fps(fps);
    }
    Ok(options)
}

async fn handle_restore_snapshot(
    client: &Client,
    params: RestoreSnapshotParams,
) -> Result<(), Error> {
    let project_id = params.project_id.as_str().try_into()?;
    let snapshot_id = SnapshotID::try_from(params.snapshot_id.as_str())?;
    let options = restore_options(&params)?;
    let result = client
        .restore_snapshot(project_id, snapshot_id, &options)
        .await?;
    println!(
        "Snapshot restore initiated for dataset: [{}]",
        result.dataset_id
    );
    println!("Annotation set: [{}]", result.annotation_set_id);

    // Always print task ID if available (enables async workflow)
    if let Some(task_id) = result.task_id {
        println!("Task: [{}]", task_id);

        // If monitoring is enabled, wait for completion
        if params.monitor {
            monitor_task(client, task_id).await?;
        }
    } else if params.monitor {
        println!("No task ID returned - restore may be synchronous or already complete");
    }

    Ok(())
}

async fn handle_delete_snapshot(client: &Client, snapshot_id: String) -> Result<(), Error> {
    let snapshot_id = SnapshotID::try_from(snapshot_id.as_str())?;
    client.delete_snapshot(snapshot_id).await?;
    println!("Snapshot deleted successfully");
    Ok(())
}

fn handle_generate_arrow(
    folder: PathBuf,
    output: PathBuf,
    detect_sequences: bool,
) -> Result<(), Error> {
    use edgefirst_client::format::generate_arrow_from_folder;

    if !folder.exists() {
        return Err(Error::InvalidParameters(format!(
            "Folder does not exist: {:?}",
            folder
        )));
    }

    if !folder.is_dir() {
        return Err(Error::InvalidParameters(format!(
            "Path is not a directory: {:?}",
            folder
        )));
    }

    println!("Scanning folder: {:?}", folder);

    let count = generate_arrow_from_folder(&folder, &output, detect_sequences)?;

    println!("Generated Arrow file with {} samples: {:?}", count, output);

    if detect_sequences {
        println!("Sequence detection: enabled");
    }

    Ok(())
}

fn handle_validate_snapshot(path: PathBuf, verbose: bool) -> Result<(), Error> {
    use edgefirst_client::format::{ValidationIssue, validate_dataset_structure};

    if !path.exists() {
        return Err(Error::InvalidParameters(format!(
            "Path does not exist: {:?}",
            path
        )));
    }

    if !path.is_dir() {
        return Err(Error::InvalidParameters(format!(
            "Path is not a directory: {:?}",
            path
        )));
    }

    println!("Validating snapshot structure: {:?}", path);

    let issues = validate_dataset_structure(&path)?;

    if issues.is_empty() {
        println!("✓ Snapshot structure is valid");
        return Ok(());
    }

    // Categorize issues
    let errors: Vec<_> = issues
        .iter()
        .filter(|i| i.is_critical() && !matches!(i, ValidationIssue::InvalidLabelMap { .. }))
        .collect();

    let label_maps: Vec<_> = issues
        .iter()
        .filter(|i| matches!(i, ValidationIssue::InvalidLabelMap { .. }))
        .collect();

    let missing_files: Vec<_> = issues
        .iter()
        .filter(|i| matches!(i, ValidationIssue::MissingFile { .. }))
        .collect();

    let unreferenced: Vec<_> = issues
        .iter()
        .filter(|i| matches!(i, ValidationIssue::UnreferencedFile { .. }))
        .collect();

    // Print summary
    if !errors.is_empty() {
        println!("\n✗ {} critical error(s):", errors.len());
        for error in &errors {
            println!("  - {}", error);
        }
    }

    if !label_maps.is_empty() {
        println!("\n✗ {} invalid label map(s):", label_maps.len());
        let shown = if verbose { label_maps.len() } else { 10 };
        for issue in label_maps.iter().take(shown) {
            println!("  - {}", issue);
        }
        if label_maps.len() > shown {
            println!(
                "  ... and {} more (use -v to see all)",
                label_maps.len() - shown
            );
        }
    }

    if !missing_files.is_empty() {
        println!("\n⚠ {} missing file(s):", missing_files.len());
        if verbose {
            for issue in &missing_files {
                println!("  - {}", issue);
            }
        } else {
            for issue in missing_files.iter().take(5) {
                println!("  - {}", issue);
            }
            if missing_files.len() > 5 {
                println!(
                    "  ... and {} more (use -v to see all)",
                    missing_files.len() - 5
                );
            }
        }
    }

    if !unreferenced.is_empty() {
        println!("\n○ {} unreferenced file(s):", unreferenced.len());
        if verbose {
            for issue in &unreferenced {
                println!("  - {}", issue);
            }
        } else {
            for issue in unreferenced.iter().take(5) {
                println!("  - {}", issue);
            }
            if unreferenced.len() > 5 {
                println!(
                    "  ... and {} more (use -v to see all)",
                    unreferenced.len() - 5
                );
            }
        }
    }

    // Return error if there are critical issues
    let critical = errors.len() + label_maps.len();
    if critical > 0 {
        return Err(Error::InvalidParameters(format!(
            "Snapshot validation failed with {} critical error(s)",
            critical
        )));
    }

    // Warn but succeed if only minor issues
    if !missing_files.is_empty() {
        println!(
            "\nWarning: {} file(s) referenced in Arrow but not found in container",
            missing_files.len()
        );
    }

    Ok(())
}

/// Handle Arrow file migration to the current schema version.
///
/// Converts the old NaN-separated `mask` column to the new nested `polygon`
/// column, adds the `ignore` Boolean column from a deprecated `iscrowd`
/// column when missing, and sets `schema_version` metadata.
#[cfg(feature = "polars")]
fn handle_migrate(input: PathBuf, output: Option<PathBuf>) -> Result<(), Error> {
    use edgefirst_client::{coco::SCHEMA_VERSION, unflatten_polygon_coordinates};
    use polars::prelude::*;

    let output_path = output.unwrap_or_else(|| input.clone());

    println!("Migrating Arrow file to {} schema...", SCHEMA_VERSION);
    println!("  Input:  {}", input.display());
    println!("  Output: {}", output_path.display());

    if !input.exists() {
        return Err(Error::InvalidParameters(format!(
            "Input file does not exist: {}",
            input.display()
        )));
    }

    // Check schema_version before touching row data — this reads only the
    // file footer/schema metadata (no DataFrame decode) so the common no-op
    // case (already migrated) stays cheap regardless of file size.
    if let Some(version) =
        edgefirst_client::format::read_dataset_metadata(&input)?.get("schema_version")
        && version.as_str() >= SCHEMA_VERSION
    {
        println!(
            "File already at schema version {} (>= {}), no migration needed.",
            version, SCHEMA_VERSION
        );
        return Ok(());
    }

    // Migration is needed: now read the full DataFrame and its existing
    // metadata. Accepts .arrow/.ipc/.parquet.
    let (df, existing_metadata) = edgefirst_client::format::read_dataset_dataframe(&input)?;

    // Only the 2025.10 NaN-separated List(Float32) mask needs converting. A
    // Binary mask holds raster PNG bytes (2026.04+) and is left untouched.
    let mask_dtype = df.column("mask").ok().map(|c| c.dtype().clone());
    let has_legacy_mask = matches!(mask_dtype, Some(DataType::List(_)));
    let row_count = df.height();

    let mut df = if has_legacy_mask {
        // Convert mask column: List(Float32) NaN-separated -> polygon: List(List(Float32))
        let mask_col = df
            .column("mask")
            .map_err(|e| Error::InvalidParameters(format!("Failed to read mask column: {}", e)))?;

        let mask_chunked = mask_col.list().map_err(|e| {
            Error::InvalidParameters(format!("mask column is not a List type: {}", e))
        })?;

        // Build the nested polygon column: List(List(Float32))
        let mut polygon_series_vec: Vec<Option<Series>> = Vec::with_capacity(row_count);

        for row_idx in 0..row_count {
            match mask_chunked.get_as_series(row_idx) {
                Some(inner_series) => {
                    let ca = inner_series.f32().map_err(|e| {
                        Error::InvalidParameters(format!(
                            "mask row {} is not Float32: {}",
                            row_idx, e
                        ))
                    })?;

                    // Collect the flat coordinates, treating None as NaN
                    let coords: Vec<f32> = ca.iter().map(|v| v.unwrap_or(f32::NAN)).collect();

                    if coords.is_empty() {
                        // Empty mask -> empty polygon (list with no rings)
                        let ring_series: Vec<Option<Series>> = Vec::new();
                        polygon_series_vec
                            .push(Some(Series::new(PlSmallStr::from(""), ring_series)));
                    } else {
                        // Unflatten NaN-separated coords into polygon rings
                        let rings = unflatten_polygon_coordinates(&coords);

                        // Each ring becomes an Option<Series> of interleaved floats
                        let ring_series: Vec<Option<Series>> = rings
                            .iter()
                            .map(|ring| {
                                let flat: Vec<f32> =
                                    ring.iter().flat_map(|&(x, y)| [x, y]).collect();
                                Some(Series::new(PlSmallStr::from(""), flat))
                            })
                            .collect();

                        polygon_series_vec
                            .push(Some(Series::new(PlSmallStr::from(""), ring_series)));
                    }
                }
                None => {
                    polygon_series_vec.push(None);
                }
            }
        }

        // Build the polygon column as List(List(Float32))
        let polygon_col: Column = Series::new(PlSmallStr::from("polygon"), polygon_series_vec)
            .cast(&DataType::List(Box::new(DataType::List(Box::new(
                DataType::Float32,
            )))))
            .map_err(|e| Error::InvalidParameters(format!("Failed to cast polygon column: {}", e)))?
            .into();

        // Drop the old mask column and add the new polygon column
        let mut df = df
            .drop("mask")
            .map_err(|e| Error::InvalidParameters(format!("Failed to drop mask column: {}", e)))?;

        df.with_column(polygon_col).map_err(|e| {
            Error::InvalidParameters(format!("Failed to add polygon column: {}", e))
        })?;

        println!(
            "  Converted 'mask' column -> 'polygon' column ({} rows)",
            row_count
        );
        df
    } else {
        if mask_dtype.is_some() {
            println!("  'mask' column is not a legacy polygon list, leaving it unchanged.");
        } else {
            println!("  No 'mask' column found, no polygon conversion needed.");
        }
        df
    };

    // Convert iscrowd from UInt32/UInt8 to Boolean if present
    if let Ok(col) = df.column("iscrowd")
        && col.dtype() != &DataType::Boolean
    {
        let bool_col = col.cast(&DataType::Boolean)?;
        df.replace("iscrowd", bool_col)?;
        println!("  Converted 'iscrowd' column to Boolean type");
    }

    // Add 'ignore' from the deprecated 'iscrowd' column when missing.
    if df.column("ignore").is_err()
        && let Some(flags) = edgefirst_client::format::flag_column(&df, "iscrowd")
    {
        df.with_column(Series::new("ignore".into(), flags).into())?;
        println!("  Added 'ignore' column from deprecated 'iscrowd'");
    }

    // Prepare metadata: preserve existing, update schema_version
    let mut metadata: std::collections::BTreeMap<PlSmallStr, PlSmallStr> = existing_metadata
        .into_iter()
        .map(|(k, v)| (PlSmallStr::from(k), PlSmallStr::from(v)))
        .collect();

    metadata.insert(
        PlSmallStr::from("schema_version"),
        PlSmallStr::from(SCHEMA_VERSION),
    );

    // Write output. Format is chosen by `output_path`'s extension (`.parquet`
    // writes Parquet, anything else writes Arrow IPC), matching coco-to-arrow
    // — otherwise a `.parquet` input migrated in place would get raw IPC
    // bytes written back under a `.parquet` name.
    edgefirst_client::coco::write_dataset(&mut df, &output_path, metadata)?;

    println!(
        "\nMigrated to schema version {}: {}",
        SCHEMA_VERSION,
        output_path.display()
    );

    Ok(())
}

/// Handle COCO to Arrow conversion.
async fn handle_coco_to_arrow(
    coco_path: PathBuf,
    output: PathBuf,
    masks: bool,
    group: Option<String>,
    images: Option<PathBuf>,
    link: bool,
    rle_to_polygon: bool,
) -> Result<(), Error> {
    use edgefirst_client::coco::{CocoToArrowOptions, coco_to_arrow};
    use indicatif::{ProgressBar, ProgressStyle};

    let output_format = if output.extension().is_some_and(|ext| ext == "parquet") {
        "Parquet"
    } else {
        "Arrow IPC"
    };
    println!("Converting COCO to EdgeFirst {output_format} format...");
    println!("  Input:  {:?}", coco_path);
    println!("  Output: {:?}", output);

    let pb = ProgressBar::new(0);
    pb.set_style(
        ProgressStyle::with_template(
            "{spinner:.green} [{elapsed_precise}] [{bar:40.cyan/blue}] {pos}/{len} ({eta})",
        )
        .unwrap()
        .progress_chars("#>-"),
    );

    let (tx, mut rx) = tokio::sync::mpsc::channel::<Progress>(100);

    let staging_requested = images.is_some();
    let options = CocoToArrowOptions {
        include_masks: masks,
        group,
        images_dir: images,
        link_images: link,
        rle_to_polygon,
        ..Default::default()
    };

    let coco_path_clone = coco_path.clone();
    let output_clone = output.clone();
    let task = tokio::spawn(async move {
        coco_to_arrow(&coco_path_clone, &output_clone, &options, Some(tx)).await
    });

    while let Some(progress) = rx.recv().await {
        pb.set_length(progress.total as u64);
        pb.set_position(progress.current as u64);
    }

    let count = task.await??;
    pb.finish_with_message("done");

    println!("\n✓ Converted {count} samples to {output_format} format");
    if staging_requested {
        println!("✓ Image staging complete (see log output above for counts)");
    }

    Ok(())
}

/// Handle VisDrone to Arrow conversion.
async fn handle_visdrone_to_arrow(
    split_dirs: Vec<PathBuf>,
    output: PathBuf,
    group: Option<String>,
    images: bool,
    link: bool,
    keep_ignored: bool,
) -> Result<(), Error> {
    use edgefirst_client::visdrone::{VisDroneToArrowOptions, visdrone_to_arrow};
    use indicatif::{ProgressBar, ProgressStyle};

    let output_format = if output.extension().is_some_and(|ext| ext == "parquet") {
        "Parquet"
    } else {
        "Arrow IPC"
    };
    println!("Converting VisDrone2019 to EdgeFirst {output_format} format...");
    for dir in &split_dirs {
        println!("  Input:  {:?}", dir);
    }
    println!("  Output: {:?}", output);

    let pb = ProgressBar::new(0);
    pb.set_style(
        ProgressStyle::with_template(
            "{spinner:.green} [{elapsed_precise}] [{bar:40.cyan/blue}] {pos}/{len} ({eta})",
        )
        .unwrap()
        .progress_chars("#>-"),
    );

    let (tx, mut rx) = tokio::sync::mpsc::channel::<Progress>(100);
    let options = VisDroneToArrowOptions {
        group,
        stage_images: images,
        link_images: link,
        keep_ignored,
        ..Default::default()
    };

    let output_clone = output.clone();
    let task = tokio::spawn(async move {
        visdrone_to_arrow(&split_dirs, &output_clone, &options, Some(tx)).await
    });

    while let Some(progress) = rx.recv().await {
        pb.set_length(progress.total as u64);
        pb.set_position(progress.current as u64);
    }

    let rows = task.await??;
    pb.finish_with_message("done");

    println!("\n✓ Converted {rows} rows to {output_format} format");
    if images {
        println!("✓ Image staging complete (see log output above for counts)");
    }
    Ok(())
}

/// Handle ADE20K to Arrow conversion.
async fn handle_ade20k_to_arrow(
    root: PathBuf,
    output: PathBuf,
    group: Option<String>,
    images: bool,
    link: bool,
) -> Result<(), Error> {
    use edgefirst_client::ade20k::{Ade20kToArrowOptions, ade20k_to_arrow};
    use indicatif::{ProgressBar, ProgressStyle};

    let output_format = if output.extension().is_some_and(|ext| ext == "parquet") {
        "Parquet"
    } else {
        "Arrow IPC"
    };
    println!("Converting ADE20K to EdgeFirst {output_format} format...");
    println!("  Input:  {:?}", root);
    println!("  Output: {:?}", output);

    let pb = ProgressBar::new(0);
    pb.set_style(
        ProgressStyle::with_template(
            "{spinner:.green} [{elapsed_precise}] [{bar:40.cyan/blue}] {pos}/{len} ({eta})",
        )
        .unwrap()
        .progress_chars("#>-"),
    );

    let (tx, mut rx) = tokio::sync::mpsc::channel::<Progress>(100);
    let options = Ade20kToArrowOptions {
        group,
        stage_images: images,
        link_images: link,
        ..Default::default()
    };

    let output_clone = output.clone();
    let task =
        tokio::spawn(
            async move { ade20k_to_arrow(&root, &output_clone, &options, Some(tx)).await },
        );

    while let Some(progress) = rx.recv().await {
        pb.set_length(progress.total as u64);
        pb.set_position(progress.current as u64);
    }

    let rows = task.await??;
    pb.finish_with_message("done");

    println!("\n✓ Converted {rows} rows to {output_format} format");
    if images {
        println!("✓ Image staging complete (see log output above for counts)");
    }
    Ok(())
}

/// Handle Arrow to COCO conversion.
async fn handle_arrow_to_coco(
    arrow_path: PathBuf,
    output: PathBuf,
    masks: bool,
    groups: Vec<String>,
    pretty: bool,
) -> Result<(), Error> {
    use chrono::Datelike;
    use edgefirst_client::coco::{ArrowToCocoOptions, CocoInfo, arrow_to_coco};
    use indicatif::{ProgressBar, ProgressStyle};

    println!("Converting Arrow to COCO format...");
    println!("  Input:  {:?}", arrow_path);
    println!("  Output: {:?}", output);

    let pb = ProgressBar::new(0);
    pb.set_style(
        ProgressStyle::with_template(
            "{spinner:.green} [{elapsed_precise}] [{bar:40.cyan/blue}] {pos}/{len} ({eta})",
        )
        .unwrap()
        .progress_chars("#>-"),
    );

    let (tx, mut rx) = tokio::sync::mpsc::channel::<Progress>(100);

    let options = ArrowToCocoOptions {
        include_masks: masks,
        groups,
        info: Some(CocoInfo {
            description: Some("Converted from EdgeFirst format".to_string()),
            version: Some("1.0".to_string()),
            year: Some(chrono::Utc::now().year() as u32),
            ..Default::default()
        }),
        pretty,
    };

    let arrow_path_clone = arrow_path.clone();
    let output_clone = output.clone();
    let task = tokio::spawn(async move {
        arrow_to_coco(&arrow_path_clone, &output_clone, &options, Some(tx)).await
    });

    while let Some(progress) = rx.recv().await {
        pb.set_length(progress.total as u64);
        pb.set_position(progress.current as u64);
    }

    let count = task.await??;
    pb.finish_with_message("done");

    println!("\n✓ Converted {} annotations to COCO format", count);

    Ok(())
}

/// Arguments for COCO import CLI command.
/// Groups all parameters to reduce function parameter count.
struct CocoCliImportArgs {
    /// Path to COCO annotation JSON file or extracted directory.
    coco_path: PathBuf,
    /// Project ID (required when creating new dataset).
    project: Option<String>,
    /// Create new dataset with this name.
    name: Option<String>,
    /// Description for new dataset.
    description: Option<String>,
    /// Target dataset ID.
    dataset: Option<String>,
    /// Target annotation set ID.
    annotation_set: Option<String>,
    /// Group name for samples.
    group: Option<String>,
    /// Include segmentation masks.
    masks: bool,
    /// Include images in upload.
    images: bool,
    /// Batch size for uploads.
    batch_size: usize,
    /// Maximum concurrent uploads.
    concurrency: usize,
    /// Verify import instead of uploading.
    verify: bool,
    /// Update annotations on existing samples.
    update: bool,
}

/// Context for COCO import operations after resolving IDs.
struct CocoImportContext {
    coco_path: PathBuf,
    dataset_id: DatasetID,
    annotation_set_id: AnnotationSetID,
    group: Option<String>,
    masks: bool,
    images: bool,
    batch_size: usize,
    concurrency: usize,
}

/// Validate COCO import parameters.
fn validate_coco_import_params(args: &CocoCliImportArgs) -> Result<(), Error> {
    if args.verify && args.name.is_some() {
        return Err(Error::InvalidParameters(
            "--verify cannot be used with --name (cannot verify a dataset that doesn't exist yet)."
                .to_owned(),
        ));
    }

    if args.update && args.name.is_some() {
        return Err(Error::InvalidParameters(
            "--update cannot be used with --name (cannot update a dataset that doesn't exist yet)."
                .to_owned(),
        ));
    }

    if args.verify && args.update {
        return Err(Error::InvalidParameters(
            "--verify and --update cannot be used together.".to_owned(),
        ));
    }

    Ok(())
}

/// Resolve dataset and annotation set IDs from command line arguments.
async fn resolve_dataset_ids(
    client: &Client,
    name: Option<String>,
    project: Option<String>,
    description: Option<String>,
    dataset: Option<String>,
    annotation_set: Option<String>,
) -> Result<(DatasetID, AnnotationSetID), Error> {
    match (name, dataset) {
        (Some(dataset_name), None) => {
            create_new_dataset_with_annotation_set(client, &dataset_name, project, description)
                .await
        }
        (None, Some(ds_id)) => {
            resolve_existing_dataset(client, &ds_id, annotation_set).await
        }
        (Some(_), Some(_)) => Err(Error::InvalidParameters(
            "Cannot specify both --name and --dataset. Use --name to create a new dataset or --dataset to use an existing one.".to_owned()
        )),
        (None, None) => Err(Error::InvalidParameters(
            "Must specify either --name (to create a new dataset) or --dataset (to use an existing one).".to_owned()
        )),
    }
}

/// Create a new dataset with a default annotation set.
async fn create_new_dataset_with_annotation_set(
    client: &Client,
    dataset_name: &str,
    project: Option<String>,
    description: Option<String>,
) -> Result<(DatasetID, AnnotationSetID), Error> {
    let project_id = project.ok_or_else(|| {
        Error::InvalidParameters(
            "--project is required when creating a new dataset with --name".to_owned(),
        )
    })?;

    println!("Creating new dataset '{}'...", dataset_name);
    let ds_id = client
        .create_dataset(&project_id, dataset_name, description.as_deref())
        .await?;
    println!("  Created dataset: {}", ds_id);

    let ann_set_name = "annotations";
    println!("Creating annotation set '{}'...", ann_set_name);
    let ann_set_id = client
        .create_annotation_set(ds_id, ann_set_name, None)
        .await?;
    println!("  Created annotation set: {}", ann_set_id);

    Ok((ds_id, ann_set_id))
}

/// Resolve an existing dataset and its annotation set.
async fn resolve_existing_dataset(
    client: &Client,
    ds_id: &str,
    annotation_set: Option<String>,
) -> Result<(DatasetID, AnnotationSetID), Error> {
    let dataset_id: DatasetID = ds_id.to_string().try_into()?;

    let annotation_set_id = if let Some(as_id) = annotation_set {
        as_id.try_into()?
    } else {
        let ann_sets = client.annotation_sets(dataset_id, None).await?;
        if ann_sets.is_empty() {
            return Err(Error::InvalidParameters(
                "Dataset has no annotation sets. Create one first or use --name to create a new dataset.".to_owned()
            ));
        }
        println!("  Using annotation set: {}", ann_sets[0].id());
        ann_sets[0].id()
    };

    Ok((dataset_id, annotation_set_id))
}

/// Create a progress bar with standard styling.
fn create_progress_bar() -> indicatif::ProgressBar {
    use indicatif::{ProgressBar, ProgressStyle};

    let pb = ProgressBar::new(0);
    pb.set_style(
        ProgressStyle::with_template(
            "{spinner:.green} [{elapsed_precise}] [{bar:40.cyan/blue}] {pos}/{len} ({eta})",
        )
        .unwrap()
        .progress_chars("#>-"),
    );
    pb
}

/// Print COCO operation header.
fn print_coco_header(
    operation: &str,
    coco_path: &Path,
    dataset_id: &DatasetID,
    annotation_set_id: &AnnotationSetID,
    group: &Option<String>,
) {
    println!("{}...", operation);
    println!("  Source:         {:?}", coco_path);
    println!("  Dataset:        {}", dataset_id);
    println!("  Annotation Set: {}", annotation_set_id);
    if let Some(g) = group {
        println!("  Group:          {}", g);
    }
}

/// Handle COCO import to Studio.
async fn handle_import_coco(client: &Client, args: CocoCliImportArgs) -> Result<(), Error> {
    validate_coco_import_params(&args)?;

    let (dataset_id, annotation_set_id) = resolve_dataset_ids(
        client,
        args.name,
        args.project,
        args.description,
        args.dataset,
        args.annotation_set,
    )
    .await?;

    let ctx = CocoImportContext {
        coco_path: args.coco_path,
        dataset_id,
        annotation_set_id,
        group: args.group,
        masks: args.masks,
        images: args.images,
        batch_size: args.batch_size,
        concurrency: args.concurrency,
    };

    if args.verify {
        handle_coco_verify(client, &ctx).await
    } else if args.update {
        handle_coco_update(client, &ctx).await
    } else {
        handle_coco_import_normal(client, &ctx).await
    }
}

/// Handle COCO verify mode.
async fn handle_coco_verify(client: &Client, ctx: &CocoImportContext) -> Result<(), Error> {
    use edgefirst_client::coco::studio::{CocoVerifyOptions, verify_coco_import};

    print_coco_header(
        "Verifying COCO import",
        &ctx.coco_path,
        &ctx.dataset_id,
        &ctx.annotation_set_id,
        &ctx.group,
    );

    let pb = create_progress_bar();
    let (tx, mut rx) = tokio::sync::mpsc::channel::<Progress>(100);

    let verify_options = CocoVerifyOptions {
        verify_masks: ctx.masks,
        group: ctx.group.clone(),
    };

    let coco_path_owned = ctx.coco_path.clone();
    let dataset_id = ctx.dataset_id;
    let annotation_set_id = ctx.annotation_set_id;
    let client = client.clone();
    let task = tokio::spawn(async move {
        verify_coco_import(
            &client,
            &coco_path_owned,
            dataset_id,
            annotation_set_id,
            &verify_options,
            Some(tx),
        )
        .await
    });

    while let Some(progress) = rx.recv().await {
        pb.set_length(progress.total as u64);
        pb.set_position(progress.current as u64);
    }

    let result = task.await??;
    pb.finish_and_clear();

    println!("\n{}", result);

    if result.is_valid() {
        println!("Verification passed!");
        Ok(())
    } else {
        Err(Error::InvalidParameters(
            "Verification failed. See details above.".to_owned(),
        ))
    }
}

/// Handle COCO update mode.
async fn handle_coco_update(client: &Client, ctx: &CocoImportContext) -> Result<(), Error> {
    use edgefirst_client::coco::studio::{CocoUpdateOptions, update_coco_annotations};

    print_coco_header(
        "Updating annotations on existing samples",
        &ctx.coco_path,
        &ctx.dataset_id,
        &ctx.annotation_set_id,
        &ctx.group,
    );

    let pb = create_progress_bar();
    let (tx, mut rx) = tokio::sync::mpsc::channel::<Progress>(100);

    let update_options = CocoUpdateOptions {
        include_masks: ctx.masks,
        group: ctx.group.clone(),
        batch_size: ctx.batch_size,
        concurrency: ctx.concurrency,
    };

    let coco_path_owned = ctx.coco_path.clone();
    let dataset_id = ctx.dataset_id;
    let annotation_set_id = ctx.annotation_set_id;
    let client = client.clone();
    let task = tokio::spawn(async move {
        update_coco_annotations(
            &client,
            &coco_path_owned,
            dataset_id,
            annotation_set_id,
            &update_options,
            Some(tx),
        )
        .await
    });

    while let Some(progress) = rx.recv().await {
        pb.set_length(progress.total as u64);
        pb.set_position(progress.current as u64);
    }

    let result = task.await??;
    pb.finish_with_message("done");

    println!(
        "\n✓ Update complete: {} updated, {} not found in Studio, {} total",
        result.updated, result.not_found, result.total_images
    );

    if result.not_found > 0 {
        println!(
            "  Note: {} samples from COCO were not found in Studio. Run import without --update to add them.",
            result.not_found
        );
    }

    Ok(())
}

/// Handle normal COCO import mode.
async fn handle_coco_import_normal(client: &Client, ctx: &CocoImportContext) -> Result<(), Error> {
    use edgefirst_client::coco::studio::{CocoImportOptions, import_coco_to_studio};

    print_coco_header(
        "Importing COCO dataset to Studio",
        &ctx.coco_path,
        &ctx.dataset_id,
        &ctx.annotation_set_id,
        &ctx.group,
    );

    let pb = create_progress_bar();
    let (tx, mut rx) = tokio::sync::mpsc::channel::<Progress>(100);

    let options = CocoImportOptions {
        include_masks: ctx.masks,
        include_images: ctx.images,
        group: ctx.group.clone(),
        batch_size: ctx.batch_size,
        concurrency: ctx.concurrency,
        resume: true,
    };

    let coco_path_owned = ctx.coco_path.clone();
    let dataset_id = ctx.dataset_id;
    let annotation_set_id = ctx.annotation_set_id;
    let client = client.clone();
    let task = tokio::spawn(async move {
        import_coco_to_studio(
            &client,
            &coco_path_owned,
            dataset_id,
            annotation_set_id,
            &options,
            Some(tx),
        )
        .await
    });

    while let Some(progress) = rx.recv().await {
        pb.set_length(progress.total as u64);
        pb.set_position(progress.current as u64);
    }

    let result = task.await??;
    pb.finish_with_message("done");

    if result.skipped > 0 {
        println!(
            "\n✓ Import complete: {} imported, {} skipped (already existed), {} total",
            result.imported, result.skipped, result.total_images
        );
    } else {
        println!("\n✓ Imported {} samples to Studio", result.imported);
    }

    Ok(())
}

/// Handle Studio export to COCO.
#[allow(clippy::too_many_arguments)]
async fn handle_export_coco(
    client: &Client,
    dataset_id: String,
    annotation_set_id: String,
    output: PathBuf,
    groups: Vec<String>,
    masks: bool,
    images: bool,
    pretty: bool,
) -> Result<(), Error> {
    use chrono::Datelike;
    use edgefirst_client::coco::{
        CocoInfo,
        studio::{CocoExportOptions, export_studio_to_coco},
    };
    use indicatif::{ProgressBar, ProgressStyle};

    let output_zip = output.extension().map(|e| e == "zip").unwrap_or(false);

    println!("Exporting Studio dataset to COCO format...");
    println!("  Dataset:        {}", dataset_id);
    println!("  Annotation Set: {}", annotation_set_id);
    println!("  Output:         {:?}", output);
    if !groups.is_empty() {
        println!("  Groups:         {}", groups.join(", "));
    }

    let pb = ProgressBar::new(0);
    pb.set_style(
        ProgressStyle::with_template(
            "{spinner:.green} [{elapsed_precise}] [{bar:40.cyan/blue}] {pos}/{len} ({eta})",
        )
        .unwrap()
        .progress_chars("#>-"),
    );

    let (tx, mut rx) = tokio::sync::mpsc::channel::<Progress>(100);

    let options = CocoExportOptions {
        groups,
        include_masks: masks,
        include_images: images,
        output_zip,
        pretty_json: pretty,
        info: Some(CocoInfo {
            description: Some("Exported from EdgeFirst Studio".to_string()),
            version: Some("1.0".to_string()),
            year: Some(chrono::Utc::now().year() as u32),
            ..Default::default()
        }),
    };

    let dataset_id: DatasetID = dataset_id.try_into()?;
    let annotation_set_id: AnnotationSetID = annotation_set_id.try_into()?;

    let output_clone = output.clone();
    let client = client.clone();
    let task = tokio::spawn(async move {
        export_studio_to_coco(
            &client,
            dataset_id,
            annotation_set_id,
            &output_clone,
            &options,
            Some(tx),
        )
        .await
    });

    while let Some(progress) = rx.recv().await {
        pb.set_length(progress.total as u64);
        pb.set_position(progress.current as u64);
    }

    let count = task.await??;
    pb.finish_with_message("done");

    println!("\n✓ Exported {} annotations to COCO format", count);

    Ok(())
}

/// A writer wrapper that outputs Chrome JSON trace format compatible with
/// Perfetto UI.
///
/// `tracing-chrome` outputs a raw JSON array `[...]`, but Perfetto prefers
/// the object format `{"traceEvents": [...]}`. This wrapper adds the required
/// header and footer.
#[cfg(feature = "trace-file")]
struct ChromeJsonWriter {
    inner: std::fs::File,
    started: bool,
}

#[cfg(feature = "trace-file")]
impl ChromeJsonWriter {
    fn new(path: &std::path::Path) -> std::io::Result<Self> {
        Ok(Self {
            inner: std::fs::File::create(path)?,
            started: false,
        })
    }
}

#[cfg(feature = "trace-file")]
impl std::io::Write for ChromeJsonWriter {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        if !self.started {
            // tracing-chrome starts with "[\n", we prepend the wrapper
            std::io::Write::write_all(&mut self.inner, b"{\"traceEvents\":")?;
            self.started = true;
        }
        std::io::Write::write(&mut self.inner, buf)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        std::io::Write::flush(&mut self.inner)
    }
}

#[cfg(feature = "trace-file")]
impl Drop for ChromeJsonWriter {
    fn drop(&mut self) {
        // tracing-chrome ends with "\n]", we append the closing brace
        if let Err(e) = std::io::Write::write_all(&mut self.inner, b"}") {
            eprintln!("Warning: Failed to write trace file footer: {e}");
        }
        if let Err(e) = std::io::Write::flush(&mut self.inner) {
            eprintln!("Warning: Failed to flush trace file: {e}");
        }
    }
}

/// Trace file format determined by file extension.
#[cfg(feature = "trace-file")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TraceFormat {
    /// Chrome JSON format (.json) - viewable in Perfetto UI and Chrome tracing
    ChromeJson,
    /// Native Perfetto format (.pftrace) - viewable in Perfetto UI
    Perfetto,
}

#[cfg(feature = "trace-file")]
impl TraceFormat {
    fn from_path(path: &std::path::Path) -> Self {
        match path.extension().and_then(|e| e.to_str()) {
            Some("pftrace") => TraceFormat::Perfetto,
            _ => TraceFormat::ChromeJson, // Default to JSON for .json or unknown
        }
    }
}

/// Guard that must be held until program exit to ensure trace files are
/// flushed. Wraps either Chrome or Perfetto flush guards.
#[cfg(feature = "trace-file")]
#[allow(dead_code)] // Fields are intentionally held for RAII, not read
enum TraceGuard {
    Chrome(tracing_chrome::FlushGuard),
    // Perfetto layer doesn't need a guard - it flushes on drop
    Perfetto,
}

/// Initialize logging/tracing based on feature flags and runtime configuration.
///
/// Trace file format is determined by extension:
/// - `.json` → Chrome JSON format (viewable in Perfetto UI and Chrome tracing)
/// - `.pftrace` → Native Perfetto format (viewable in Perfetto UI)
///
/// When `profiling` feature is disabled:
/// - Falls back to standard `env_logger` for minimal overhead
///
/// Returns a guard that must be held until program exit to ensure trace files
/// are flushed.
#[cfg(all(feature = "profiling", feature = "trace-file"))]
fn init_tracing(args: &Args) -> Option<TraceGuard> {
    use tracing_subscriber::prelude::*;

    // Determine log level from verbosity flag
    let default_level = match args.verbose {
        0 => tracing::level_filters::LevelFilter::INFO,
        1 => tracing::level_filters::LevelFilter::DEBUG,
        _ => tracing::level_filters::LevelFilter::TRACE,
    };

    let filter = tracing_subscriber::EnvFilter::builder()
        .with_default_directive(default_level.into())
        .from_env_lossy();

    let fmt_layer = tracing_subscriber::fmt::layer()
        .with_target(false)
        .with_filter(filter);

    // Check for trace file output and determine format
    match args.trace_file.as_ref() {
        Some(path) => {
            match TraceFormat::from_path(path) {
                TraceFormat::ChromeJson => {
                    // Chrome JSON trace file
                    match ChromeJsonWriter::new(path) {
                        Ok(writer) => {
                            let (chrome_layer, guard) = tracing_chrome::ChromeLayerBuilder::new()
                                .writer(writer)
                                .include_args(true)
                                .build();

                            tracing_subscriber::registry()
                                .with(fmt_layer)
                                .with(chrome_layer)
                                .init();

                            eprintln!("Trace output (Chrome JSON): {}", path.display());
                            Some(TraceGuard::Chrome(guard))
                        }
                        Err(e) => {
                            eprintln!("Failed to create trace file '{}': {e}", path.display());
                            tracing_subscriber::registry().with(fmt_layer).init();
                            None
                        }
                    }
                }
                TraceFormat::Perfetto => {
                    // Native Perfetto trace file
                    match std::fs::File::create(path) {
                        Ok(file) => {
                            let perfetto_layer =
                                tracing_perfetto::PerfettoLayer::new(std::sync::Mutex::new(file))
                                    .with_debug_annotations(true); // Enable span field capture

                            tracing_subscriber::registry()
                                .with(fmt_layer)
                                .with(perfetto_layer)
                                .init();

                            eprintln!("Trace output (Perfetto native): {}", path.display());
                            Some(TraceGuard::Perfetto)
                        }
                        Err(e) => {
                            eprintln!("Failed to create trace file '{}': {e}", path.display());
                            tracing_subscriber::registry().with(fmt_layer).init();
                            None
                        }
                    }
                }
            }
        }
        None => {
            // No trace file, just fmt layer
            tracing_subscriber::registry().with(fmt_layer).init();
            None
        }
    }
}

/// Initialize tracing without trace-file support (profiling only, no file
/// output).
#[cfg(all(feature = "profiling", not(feature = "trace-file")))]
fn init_tracing(args: &Args) -> Option<()> {
    use tracing_subscriber::prelude::*;

    // Determine log level from verbosity flag
    let default_level = match args.verbose {
        0 => tracing::level_filters::LevelFilter::INFO,
        1 => tracing::level_filters::LevelFilter::DEBUG,
        _ => tracing::level_filters::LevelFilter::TRACE,
    };

    let filter = tracing_subscriber::EnvFilter::builder()
        .with_default_directive(default_level.into())
        .from_env_lossy();

    let fmt_layer = tracing_subscriber::fmt::layer()
        .with_target(false)
        .with_filter(filter);

    tracing_subscriber::registry().with(fmt_layer).init();

    None
}

#[cfg(not(feature = "profiling"))]
fn init_tracing(args: &Args) -> Option<()> {
    let log_level = match args.verbose {
        0 => "info",
        1 => "debug",
        _ => "trace",
    };

    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or(log_level)).init();

    None
}

/// Parses a `NAME=PERCENT` split target. The percentage must be a number in
/// `[0, 100]` and the name must not be empty.
fn parse_split_target(s: &str) -> Result<SplitTarget, String> {
    let Some((name, pct)) = s.rsplit_once('=') else {
        let name = s.trim();
        if name.is_empty() {
            return Err("group name is empty".to_owned());
        }
        return Ok(SplitTarget {
            name: name.to_owned(),
            percent: 100.0,
        });
    };
    let name = name.trim();
    if name.is_empty() {
        return Err(format!("group name is empty in '{s}'"));
    }
    let percent: f64 = pct
        .trim()
        .parse()
        .map_err(|_| format!("invalid percentage '{pct}' for group '{name}'"))?;
    if !(0.0..=100.0).contains(&percent) {
        return Err(format!(
            "percentage for group '{name}' must be between 0 and 100, got {pct}"
        ));
    }
    Ok(SplitTarget {
        name: name.to_owned(),
        percent,
    })
}

/// Rejects target lists the server would refuse: duplicate names, percentages
/// summing above 100, or every percentage zero.
fn validate_targets(targets: &[SplitTarget]) -> Result<(), Error> {
    let mut seen = std::collections::HashSet::new();
    for target in targets {
        if !seen.insert(target.name.as_str()) {
            return Err(Error::InvalidParameters(format!(
                "group '{}' is given more than once",
                target.name
            )));
        }
    }
    let total: f64 = targets.iter().map(|t| t.percent).sum();
    if total > 100.0 + 1e-9 {
        return Err(Error::InvalidParameters(format!(
            "group percentages sum to {total}, which exceeds 100 (a group given without =PERCENT counts as 100)"
        )));
    }
    if total <= 0.0 {
        return Err(Error::InvalidParameters(
            "group percentages must not all be zero".to_owned(),
        ));
    }
    Ok(())
}

async fn handle_groups(client: &Client, dataset_id: String) -> Result<(), Error> {
    let dataset_id: DatasetID = dataset_id.try_into()?;
    let summary = client.group_summary(dataset_id).await?;
    print!("{}", format_group_summary(&summary));
    Ok(())
}

fn format_group_summary(summary: &GroupSummary) -> String {
    let id_width = summary
        .groups
        .iter()
        .map(|g| g.id.to_string().len())
        .max()
        .unwrap_or(0)
        .max("ID".len());
    let width = summary
        .groups
        .iter()
        .map(|g| g.name.chars().count())
        .max()
        .unwrap_or(0)
        .max("ungrouped".len());
    let mut out = format!(
        "{:>id_width$}  {:<width$}  {:>10}  {:>10}\n",
        "ID", "GROUP", "IMAGES", "SEQUENCES"
    );
    for group in &summary.groups {
        out.push_str(&format!(
            "{:>id_width$}  {:<width$}  {:>10}  {:>10}\n",
            group.id, group.name, group.images, group.sequences
        ));
    }
    out.push_str(&format!(
        "{:>id_width$}  {:<width$}  {:>10}\n",
        "", "ungrouped", summary.ungrouped
    ));
    out.push_str(&format!(
        "{:>id_width$}  {:<width$}  {:>10}\n",
        "", "total", summary.total
    ));
    out.push_str(&format!(
        "Sequences spanning several groups: {}\n",
        summary.mixed_sequences
    ));
    out
}

async fn handle_create_groups(
    client: &Client,
    dataset_id: String,
    names: Vec<String>,
) -> Result<(), Error> {
    let dataset_id: DatasetID = dataset_id.try_into()?;
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    for group in client.create_groups(dataset_id, &names).await? {
        println!("[{}] {}", group.id, group.name);
    }
    Ok(())
}

async fn handle_rename_group(client: &Client, group_id: u64, name: String) -> Result<(), Error> {
    let group = client.rename_group(group_id, &name).await?;
    println!("Renamed group {} to '{}'", group.id, group.name);
    Ok(())
}

async fn handle_delete_group(client: &Client, group_id: u64) -> Result<(), Error> {
    let ungrouped = client.delete_group(group_id).await?;
    println!("Deleted group {group_id}; {ungrouped} images are now ungrouped");
    Ok(())
}

struct SplitGroupsArgs {
    targets: Vec<SplitTarget>,
    from: Vec<String>,
    no_ungrouped: bool,
    all: bool,
    seed: Option<String>,
    dry_run: bool,
    tag: Option<String>,
}

fn format_split_report(report: &SplitReport, dry_run: bool) -> String {
    let width = report
        .groups
        .iter()
        .map(|g| g.name.chars().count())
        .max()
        .unwrap_or(0)
        .max("GROUP".len());
    let mut out = format!(
        "{}Split (scope: {}, seed: {})\n",
        if dry_run { "Dry run: " } else { "" },
        report.scope,
        report.seed
    );
    out.push_str(&format!(
        "{:>8}  {:<width$}  {:>8}  {:>8}  {:>8}  {:>9}\n",
        "ID", "GROUP", "TARGET%", "ACTUAL%", "IMAGES", "SEQUENCES"
    ));
    for g in &report.groups {
        let id = g.id.map_or_else(|| "-".to_owned(), |id| id.to_string());
        let note = match (g.created, g.id) {
            (true, _) => "  (created)",
            (false, None) if dry_run => "  (new)",
            (false, None) => "  (not created)",
            (false, Some(_)) => "",
        };
        out.push_str(&format!(
            "{:>8}  {:<width$}  {:>8.1}  {:>8.1}  {:>8}  {:>9}{}\n",
            id, g.name, g.target_percent, g.achieved_percent, g.images, g.sequences, note
        ));
    }
    out.push_str(&format!("Ungrouped images: {}\n", report.ungrouped));
    out.push_str(&format!(
        "Mixed sequences skipped: {}\n",
        report.skipped_mixed_sequences
    ));
    out
}

/// Prefixes an error with a statement of what had already succeeded, keeping
/// the error variant. Variants without a free-form message get the context on
/// stderr instead.
fn with_context(err: Error, context: &str) -> Error {
    match err {
        Error::RpcError(code, msg) => Error::RpcError(code, format!("{context}: {msg}")),
        other => {
            eprintln!("{context}");
            other
        }
    }
}

/// Parses sample IDs from command-line values.
fn parse_sample_ids(values: &[String]) -> Result<Vec<edgefirst_client::SampleID>, Error> {
    values
        .iter()
        .map(|v| {
            v.trim()
                .parse()
                .map_err(|_| Error::InvalidParameters(format!("invalid sample ID '{v}'")))
        })
        .collect()
}

/// Parses a file with one sample ID per line. Blank lines and surrounding
/// whitespace (including CRLF endings) are ignored.
fn parse_sample_ids_file(content: &str) -> Result<Vec<edgefirst_client::SampleID>, Error> {
    content
        .lines()
        .enumerate()
        .filter(|(_, l)| !l.trim().is_empty())
        .map(|(i, l)| {
            l.trim().parse().map_err(|_| {
                Error::InvalidParameters(format!(
                    "invalid sample ID '{}' on line {}",
                    l.trim(),
                    i + 1
                ))
            })
        })
        .collect()
}

async fn handle_split_groups(
    client: &Client,
    dataset_id: String,
    args: SplitGroupsArgs,
) -> Result<(), Error> {
    let dataset_id: DatasetID = dataset_id.try_into()?;
    validate_targets(&args.targets)?;
    let scope = if args.all {
        SplitScope::All
    } else if !args.from.is_empty() {
        SplitScope::Groups {
            from: args.from,
            include_ungrouped: !args.no_ungrouped,
        }
    } else {
        SplitScope::Ungrouped
    };
    let report = client
        .split_groups(
            dataset_id,
            &args.targets,
            &scope,
            args.seed.as_deref(),
            args.dry_run,
        )
        .await?;
    print!("{}", format_split_report(&report, args.dry_run));

    // The tag is only created once the split has succeeded, so it always
    // captures the new assignment.
    if let Some(tag) = args.tag.filter(|_| !args.dry_run) {
        let tag = client
            .version_tag_create(dataset_id, &tag, None)
            .await
            .map_err(|e| {
                with_context(
                    e,
                    &format!("the split was applied but tag '{tag}' was not created"),
                )
            })?;
        println!("Created tag '{}' at serial {}", tag.name(), tag.serial());
    }
    Ok(())
}

async fn handle_set_group(
    client: &Client,
    dataset_id: String,
    group: Option<String>,
    samples: Vec<String>,
    sequences: Vec<String>,
    from_file: Option<PathBuf>,
) -> Result<(), Error> {
    let dataset_id: DatasetID = dataset_id.try_into()?;
    let selection = if let Some(path) = from_file {
        let content = tokio::fs::read_to_string(&path).await?;
        SampleSelection::Samples(parse_sample_ids_file(&content)?)
    } else if !sequences.is_empty() {
        SampleSelection::Sequences(sequences)
    } else {
        SampleSelection::Samples(parse_sample_ids(&samples)?)
    };
    let empty = match &selection {
        SampleSelection::Samples(ids) => ids.is_empty(),
        SampleSelection::Sequences(ids) => ids.is_empty(),
        _ => false,
    };
    if empty {
        return Err(Error::InvalidParameters(
            "no samples or sequences were selected".to_owned(),
        ));
    }
    let updated = client
        .set_samples_group(dataset_id, group.as_deref(), &selection)
        .await?;
    match group {
        Some(group) => println!("Assigned {updated} images to group '{group}'"),
        None => println!("Removed {updated} images from their group"),
    }
    Ok(())
}

// Version subcommand handlers

async fn handle_version_tag_create(
    client: &Client,
    dataset: String,
    name: String,
    description: Option<String>,
) -> Result<(), Error> {
    let dataset_id: DatasetID = dataset.try_into()?;
    let tag = client
        .version_tag_create(dataset_id, &name, description.as_deref())
        .await?;
    println!("Created tag '{}' at serial {}", tag.name(), tag.serial());
    println!("  Images:          {}", tag.image_count());
    println!("  Labels:          {}", tag.label_count());
    println!("  Annotation Sets: {}", tag.annotation_set_count());
    if !tag.annotation_counts().is_empty() {
        println!(
            "  Annotations:     {}",
            tag.annotation_counts()
                .iter()
                .map(|(k, v)| format!("{k}: {v}"))
                .collect::<Vec<_>>()
                .join(", ")
        );
    }
    if !tag.sensor_counts().is_empty() {
        println!(
            "  Sensors:         {}",
            tag.sensor_counts()
                .iter()
                .map(|(k, v)| format!("{k}: {v}"))
                .collect::<Vec<_>>()
                .join(", ")
        );
    }
    Ok(())
}

async fn handle_version_tag_list(client: &Client, dataset: String) -> Result<(), Error> {
    let dataset_id: DatasetID = dataset.try_into()?;
    let tags = client.version_tag_list(dataset_id).await?;
    if tags.is_empty() {
        println!("No version tags found.");
        return Ok(());
    }
    println!(
        "{:<20} {:<10} {:<25} {:<10}",
        "NAME", "SERIAL", "CREATED", "IMAGES"
    );
    println!("{}", "-".repeat(65));
    for tag in &tags {
        println!(
            "{:<20} {:<10} {:<25} {:<10}",
            tag.name(),
            tag.serial(),
            tag.created_at().format("%Y-%m-%d %H:%M:%S UTC"),
            tag.image_count(),
        );
    }
    Ok(())
}

async fn handle_version_tag_get(
    client: &Client,
    dataset: String,
    name: String,
) -> Result<(), Error> {
    let dataset_id: DatasetID = dataset.try_into()?;
    let tag = client.version_tag_get(dataset_id, &name).await?;
    println!("Tag:               {}", tag.name());
    println!("Serial:            {}", tag.serial());
    println!("Description:       {}", tag.description());
    println!("Created By:        {}", tag.created_by());
    println!(
        "Created At:        {}",
        tag.created_at().format("%Y-%m-%d %H:%M:%S UTC")
    );
    println!("Images:            {}", tag.image_count());
    println!("Labels:            {}", tag.label_count());
    println!("Annotation Sets:   {}", tag.annotation_set_count());
    if !tag.annotation_counts().is_empty() {
        println!(
            "Annotations:       {}",
            tag.annotation_counts()
                .iter()
                .map(|(k, v)| format!("{k}: {v}"))
                .collect::<Vec<_>>()
                .join(", ")
        );
    }
    if !tag.sensor_counts().is_empty() {
        println!(
            "Sensors:           {}",
            tag.sensor_counts()
                .iter()
                .map(|(k, v)| format!("{k}: {v}"))
                .collect::<Vec<_>>()
                .join(", ")
        );
    }
    if let Some(snapshot_id) = tag.snapshot_id() {
        println!("Snapshot ID:       {}", snapshot_id);
    }
    Ok(())
}

async fn handle_version_tag_delete(
    client: &Client,
    dataset: String,
    name: String,
) -> Result<(), Error> {
    let dataset_id: DatasetID = dataset.try_into()?;
    let message = client.version_tag_delete(dataset_id, &name).await?;
    println!("{}", message);
    Ok(())
}

async fn handle_version_tag_restore(
    client: &Client,
    dataset: String,
    name: String,
) -> Result<(), Error> {
    let dataset_id: DatasetID = dataset.try_into()?;
    let result = client.version_tag_restore(dataset_id, &name).await?;
    println!("{}", result.message);
    println!(
        "Restored from tag '{}' (serial {})",
        result.restored_from.tag, result.restored_from.serial
    );
    println!("New serial:        {}", result.new_serial);
    println!(
        "Restored counts:   {} images, {} labels, {} annotation sets",
        result.restored_counts.images,
        result.restored_counts.labels,
        result.restored_counts.annotation_sets,
    );
    Ok(())
}

async fn handle_version_changelog(
    client: &Client,
    dataset: String,
    from: Option<String>,
    to: Option<String>,
    types: Option<Vec<String>>,
    limit: u64,
) -> Result<(), Error> {
    let dataset_id: DatasetID = dataset.try_into()?;
    let response = client
        .version_changelog(
            dataset_id,
            from.as_deref(),
            to.as_deref(),
            types.as_deref(),
            Some(limit),
            None,
        )
        .await?;
    if response.entries.is_empty() {
        println!("No changelog entries found.");
        return Ok(());
    }
    println!("Total entries: {}", response.count);
    println!();
    println!(
        "{:<10} {:<12} {:<16} {:<16} {:<25}",
        "SERIAL", "OPERATION", "ENTITY TYPE", "USERNAME", "CREATED"
    );
    println!("{}", "-".repeat(79));
    for entry in &response.entries {
        println!(
            "{:<10} {:<12} {:<16} {:<16} {:<25}",
            entry.serial(),
            entry.operation(),
            entry.entity_type(),
            entry.username(),
            entry.created_at().format("%Y-%m-%d %H:%M:%S UTC"),
        );
    }
    Ok(())
}

async fn handle_version_current(client: &Client, dataset: String) -> Result<(), Error> {
    let dataset_id: DatasetID = dataset.try_into()?;
    let current = client.version_current(dataset_id).await?;
    println!("Dataset ID:        {}", current.dataset_id);
    println!("Current Serial:    {}", current.current_serial);
    if let Some(ref tag) = current.latest_tag {
        println!(
            "Latest Tag:        {} (serial {})",
            tag.name(),
            tag.serial()
        );
    }
    if !current.tags.is_empty() {
        println!("Tags:              {}", current.tags.len());
        for tag in &current.tags {
            println!("  {} (serial {})", tag.name(), tag.serial());
        }
    }
    if let Some(ref summary) = current.summary {
        println!("Images:            {}", summary.image_count());
        println!("Labels:            {}", summary.label_count());
        println!("Annotation Sets:   {}", summary.annotation_set_count());
    }
    Ok(())
}

async fn handle_version_summary(client: &Client, dataset: String) -> Result<(), Error> {
    let dataset_id: DatasetID = dataset.try_into()?;
    let summary = client.version_summary(dataset_id).await?;
    println!("Dataset ID:        {}", summary.dataset_id());
    println!("Current Serial:    {}", summary.current_serial());
    println!("Images:            {}", summary.image_count());
    println!("Labels:            {}", summary.label_count());
    println!("Annotation Sets:   {}", summary.annotation_set_count());
    if !summary.annotation_counts().is_empty() {
        println!(
            "Annotations:       {}",
            summary
                .annotation_counts()
                .iter()
                .map(|(k, v)| format!("{k}: {v}"))
                .collect::<Vec<_>>()
                .join(", ")
        );
    }
    if !summary.sensor_counts().is_empty() {
        println!(
            "Sensors:           {}",
            summary
                .sensor_counts()
                .iter()
                .map(|(k, v)| format!("{k}: {v}"))
                .collect::<Vec<_>>()
                .join(", ")
        );
    }
    println!(
        "Last Updated:      {}",
        summary.last_updated().format("%Y-%m-%d %H:%M:%S UTC")
    );
    Ok(())
}

async fn run(args: Args) -> Result<(), Error> {
    // Handle version command early - no authentication needed
    if args.cmd == Command::ServerVersion {
        let client = Client::new()?.with_token_path(args.token_path.as_deref())?;
        let client = match args.server {
            Some(server) => client.with_server(&server)?,
            None => client,
        };
        return handle_version(&client).await;
    }

    // Handle sleep command - no authentication needed
    if let Command::Sleep { seconds } = args.cmd {
        return handle_sleep(seconds).await;
    }

    // Handle local file commands - no authentication needed
    match &args.cmd {
        Command::CocoToArrow {
            coco_path,
            output,
            masks,
            group,
            images,
            link,
            rle_to_polygon,
        } => {
            return handle_coco_to_arrow(
                coco_path.clone(),
                output.clone(),
                *masks,
                group.clone(),
                images.clone(),
                *link,
                *rle_to_polygon,
            )
            .await;
        }
        Command::VisdroneToArrow {
            split_dirs,
            output,
            group,
            images,
            link,
            keep_ignored,
        } => {
            return handle_visdrone_to_arrow(
                split_dirs.clone(),
                output.clone(),
                group.clone(),
                *images,
                *link,
                *keep_ignored,
            )
            .await;
        }
        Command::Ade20kToArrow {
            root,
            output,
            group,
            images,
            link,
        } => {
            return handle_ade20k_to_arrow(
                root.clone(),
                output.clone(),
                group.clone(),
                *images,
                *link,
            )
            .await;
        }
        Command::ArrowToCoco {
            arrow_path,
            output,
            masks,
            groups,
            pretty,
        } => {
            return handle_arrow_to_coco(
                arrow_path.clone(),
                output.clone(),
                *masks,
                groups.clone(),
                *pretty,
            )
            .await;
        }
        Command::GenerateArrow {
            folder,
            output,
            detect_sequences,
        } => {
            return handle_generate_arrow(folder.clone(), output.clone(), *detect_sequences);
        }
        Command::ValidateSnapshot { path } => {
            return handle_validate_snapshot(path.clone(), args.verbose > 0);
        }
        #[cfg(feature = "polars")]
        Command::Migrate { input, output } => {
            return handle_migrate(input.clone(), output.clone());
        }
        _ => {}
    }

    // Handle login command specially - ignore existing token, use --server or
    // default saas
    if args.cmd == Command::Login {
        let client = Client::new()?.with_token_path(args.token_path.as_deref())?;
        // For login, use --server if provided, otherwise default to saas
        let server = args.server.as_deref().unwrap_or("");
        let client = client.with_server(server)?;
        return handle_login(client, args.username, args.password).await;
    }

    // For all other commands, implement server selection priority:
    // 1. Token's server (from --token or stored token) - highest priority
    // 2. --server override (used with username/password or when no token)
    // 3. Default saas
    let client = Client::new()?.with_token_path(args.token_path.as_deref())?;

    // Check if using username/password authentication (will get new token)
    let using_credentials = args.username.is_some() && args.password.is_some();

    // Check if there's a stored token (client.server() returns the server from
    // the URL, which was set from the stored token if one exists)
    let has_stored_token = !client.token().await.is_empty();

    // If --token is provided, apply it first to get its server
    let client = match &args.token {
        Some(token) => client.with_token(token)?,
        None => client,
    };
    let effective_token_server = if args.token.is_some() || has_stored_token {
        Some(client.server().to_string())
    } else {
        None
    };

    // Build the client with appropriate server selection
    let client = if using_credentials {
        // Using username/password - honor --server (will get new token for that server)
        let client = match args.server {
            Some(server) => client.with_server(&server)?,
            None => client,
        };
        client
            .with_login(
                args.username.as_ref().unwrap(),
                args.password.as_ref().unwrap(),
            )
            .await?
    } else if let Some(ref token_server) = effective_token_server {
        // Using token - its server takes priority
        if let Some(ref requested_server) = args.server {
            // Normalize: "" and "saas" are equivalent
            let requested_normalized = match requested_server.as_str() {
                "" | "saas" => "saas",
                s => s,
            };
            if requested_normalized != token_server {
                eprintln!(
                    "Warning: --server '{}' will be ignored because your token is for server '{}'.",
                    requested_server, token_server
                );
                eprintln!(
                    "To switch servers, use: edgefirst-client login --server {}",
                    requested_server
                );
            }
        }
        // Token already applied above
        client
    } else {
        // No token available - use --server or default
        match args.server {
            Some(server) => client.with_server(&server)?,
            None => client,
        }
    };

    // Handle logout command
    if args.cmd == Command::Logout {
        return handle_logout(&client).await;
    }

    // Renew token for all other commands
    if let Err(e) = client.renew_token().await {
        // If token renewal fails, remove the corrupted token and ask user to login
        eprintln!("Authentication failed: {}", e);
        eprintln!("\nYour session token is invalid or has expired.");
        eprintln!("Please login again using:");
        eprintln!("  edgefirst-client login");

        // Attempt to clean up the invalid token
        if let Err(logout_err) = client.logout().await {
            eprintln!("Warning: Failed to clear invalid token: {}", logout_err);
        }

        return Err(already_reported());
    }

    // Handle all other commands
    match args.cmd {
        Command::ServerVersion | Command::Login | Command::Logout | Command::Sleep { .. } => {
            unreachable!()
        }
        Command::Token => handle_token(&client).await,
        Command::Organization => handle_organization(&client).await,
        Command::Projects { name } => handle_projects(&client, name).await,
        Command::Project { project_id } => handle_project(&client, project_id).await,
        Command::Datasets {
            project_id,
            annotation_sets,
            labels,
            name,
        } => handle_datasets(&client, project_id, annotation_sets, labels, name).await,
        Command::Dataset {
            dataset_id,
            annotation_sets,
            labels,
            groups,
        } => handle_dataset(&client, dataset_id, annotation_sets, labels, groups).await,
        Command::CreateDataset {
            project_id,
            name,
            description,
        } => handle_create_dataset(&client, project_id, name, description).await,
        Command::DeleteDataset { dataset_id } => handle_delete_dataset(&client, dataset_id).await,
        Command::RecycleBin => handle_recycle_bin(&client).await,
        Command::PurgeRecycleBin { item_ids } => handle_purge_recycle_bin(&client, item_ids).await,
        Command::DeleteSamples {
            dataset_id,
            sample_ids,
        } => handle_delete_samples(&client, dataset_id, sample_ids).await,
        Command::Groups { dataset_id } => handle_groups(&client, dataset_id).await,
        Command::CreateGroups { dataset_id, names } => {
            handle_create_groups(&client, dataset_id, names).await
        }
        Command::RenameGroup { group_id, name } => {
            handle_rename_group(&client, group_id, name).await
        }
        Command::DeleteGroup { group_id } => handle_delete_group(&client, group_id).await,
        Command::SplitGroups {
            dataset_id,
            groups,
            from,
            no_ungrouped,
            all,
            seed,
            dry_run,
            tag,
        } => {
            handle_split_groups(
                &client,
                dataset_id,
                SplitGroupsArgs {
                    targets: groups,
                    from,
                    no_ungrouped,
                    all,
                    seed,
                    dry_run,
                    tag,
                },
            )
            .await
        }
        Command::SetGroup {
            dataset_id,
            group,
            none: _,
            samples,
            sequences,
            from_file,
        } => handle_set_group(&client, dataset_id, group, samples, sequences, from_file).await,
        Command::CreateAnnotationSet {
            dataset_id,
            name,
            description,
        } => handle_create_annotation_set(&client, dataset_id, name, description).await,
        Command::DeleteAnnotationSet { annotation_set_id } => {
            handle_delete_annotation_set(&client, annotation_set_id).await
        }
        Command::DownloadDataset {
            dataset_id,
            groups,
            types,
            output,
            flatten,
            list_types,
            tag,
        } => {
            if list_types {
                println!("Valid sensor types:");
                for type_name in FileType::type_names() {
                    let description = match type_name {
                        "image" => "Standard image files (JPEG, PNG, etc.)",
                        "lidar.pcd" => "LiDAR point cloud data files (.pcd format)",
                        "lidar.png" => "LiDAR depth images (.png format)",
                        "lidar.jpg" => "LiDAR reflectance images (.jpg format)",
                        "radar.pcd" => "Radar point cloud data files (.pcd format)",
                        "radar.png" => "Radar cube data files (.png format)",
                        "all" => "All sensor types (expands to all of the above)",
                        _ => "",
                    };
                    println!("  {:<12} - {}", type_name, description);
                }
                return Ok(());
            }
            let dataset_id = dataset_id.ok_or_else(|| {
                Error::InvalidParameters("Dataset ID is required for download".to_string())
            })?;
            let output = output.unwrap_or_else(|| ".".into());
            let expanded_types = FileType::expand_types(&types);
            handle_download_dataset(
                &client,
                dataset_id,
                groups,
                expanded_types,
                output,
                flatten,
                tag,
            )
            .await
        }
        Command::DownloadAnnotations {
            annotation_set_id,
            groups,
            types,
            output,
            tag,
        } => {
            handle_download_annotations(&client, annotation_set_id, groups, types, output, tag)
                .await
        }
        Command::UploadDataset {
            dataset_id,
            annotation_set_id,
            annotations,
            images,
            groups,
            seed,
        } => {
            handle_upload_dataset(
                &client,
                dataset_id,
                annotation_set_id,
                annotations,
                images,
                groups,
                seed,
            )
            .await
        }
        Command::Experiments { project_id, name } => {
            handle_experiments(&client, project_id, name).await
        }
        Command::Experiment { experiment_id } => handle_experiment(&client, experiment_id).await,
        Command::TrainingSessions {
            experiment_id,
            name,
        } => handle_training_sessions(&client, experiment_id, name).await,
        Command::TrainingSession {
            training_session_id,
            model,
            dataset,
            artifacts,
            monitor,
        } => {
            handle_training_session(
                &client,
                training_session_id,
                model,
                dataset,
                artifacts,
                monitor,
            )
            .await
        }
        Command::DownloadArtifact {
            session_id,
            name,
            output,
        } => handle_download_artifact(&client, session_id, name, output).await,
        Command::UploadArtifact {
            session_id,
            path,
            name,
        } => handle_upload_artifact(&client, session_id, path, name).await,
        Command::StartTrainingSession {
            project_id,
            name,
            experiment_id,
            trainer_type,
            dataset_id,
            annotation_set_id,
            tag,
            train_group,
            val_group,
            params,
            session_name,
            session_description,
            weights_session,
            weights_artifact,
            dry_run,
            local,
            kubernetes,
            monitor,
        } => {
            handle_start_training_session(
                &client,
                StartTrainingSessionArgs {
                    project_id,
                    name,
                    experiment_id,
                    trainer_type,
                    dataset_id,
                    annotation_set_id,
                    tag,
                    train_group,
                    val_group,
                    params,
                    session_name,
                    session_description,
                    weights_session,
                    weights_artifact,
                    dry_run,
                    local,
                    kubernetes,
                    monitor,
                },
            )
            .await
        }
        Command::UpdateTrainingSession {
            session_id,
            name,
            description,
        } => handle_update_training_session(&client, session_id, name, description).await,
        Command::DeleteTrainingSessions { session_ids } => {
            handle_delete_training_sessions(&client, session_ids).await
        }
        Command::TrainerSchemas => handle_trainer_schemas(&client).await,
        Command::TrainerSchema { app, json } => handle_trainer_schema(&client, &app, json).await,
        Command::Tasks {
            stages,
            name,
            workflow,
            status,
            manager,
        } => handle_tasks(&client, stages, name, workflow, status, manager).await,
        Command::Task { task_id, monitor } => handle_task(&client, task_id, monitor).await,
        Command::ValidationSessions { project_id } => {
            handle_validation_sessions(&client, project_id).await
        }
        Command::ValidationSession { session_id } => {
            handle_validation_session(&client, session_id).await
        }
        Command::UpdateValidationSession {
            session_id,
            name,
            description,
        } => handle_update_validation_session(&client, session_id, name, description).await,
        Command::DeleteValidationSessions { session_ids } => {
            handle_delete_validation_sessions(&client, session_ids).await
        }
        Command::ValidatorSchemas { schema_type } => {
            handle_validator_schemas(&client, schema_type).await
        }
        Command::Snapshots => handle_snapshots(&client).await,
        Command::Snapshot { snapshot_id } => handle_snapshot(&client, snapshot_id).await,
        Command::CreateSnapshot {
            source,
            annotation_set,
            description,
            from_path,
            from_dataset,
            monitor,
        } => {
            handle_create_snapshot(
                &client,
                CreateSnapshotParams {
                    source,
                    annotation_set,
                    description,
                    from_path,
                    from_dataset,
                    monitor,
                },
            )
            .await
        }
        Command::DownloadSnapshot {
            snapshot_id,
            output,
        } => handle_download_snapshot(&client, snapshot_id, output).await,
        Command::RestoreSnapshot {
            project_id,
            snapshot_id,
            topics,
            preferred_topic,
            fps,
            autolabel,
            model_session,
            model_artifact,
            autodepth,
            dataset_id,
            annotation_set_id,
            dataset_name,
            dataset_description,
            monitor,
        } => {
            handle_restore_snapshot(
                &client,
                RestoreSnapshotParams {
                    project_id,
                    snapshot_id,
                    topics,
                    preferred_topic,
                    fps,
                    autolabel,
                    model_session,
                    model_artifact,
                    autodepth,
                    dataset_id,
                    annotation_set_id,
                    dataset_name,
                    dataset_description,
                    monitor,
                },
            )
            .await
        }
        Command::DeleteSnapshot { snapshot_id } => {
            handle_delete_snapshot(&client, snapshot_id).await
        }
        Command::Version(cmd) => match cmd {
            VersionCommands::Tag(tag_cmd) => match tag_cmd {
                TagCommands::Create {
                    dataset,
                    name,
                    description,
                } => handle_version_tag_create(&client, dataset, name, description).await,
                TagCommands::List { dataset } => handle_version_tag_list(&client, dataset).await,
                TagCommands::Get { dataset, name } => {
                    handle_version_tag_get(&client, dataset, name).await
                }
                TagCommands::Delete { dataset, name } => {
                    handle_version_tag_delete(&client, dataset, name).await
                }
                TagCommands::Restore { dataset, name } => {
                    handle_version_tag_restore(&client, dataset, name).await
                }
            },
            VersionCommands::Changelog {
                dataset,
                from,
                to,
                types,
                limit,
            } => handle_version_changelog(&client, dataset, from, to, types, limit).await,
            VersionCommands::Current { dataset } => handle_version_current(&client, dataset).await,
            VersionCommands::Summary { dataset } => handle_version_summary(&client, dataset).await,
        },
        // These are handled early without authentication
        Command::GenerateArrow { .. } => unreachable!(),
        Command::ValidateSnapshot { .. } => unreachable!(),
        Command::CocoToArrow { .. } => unreachable!(),
        Command::VisdroneToArrow { .. } => unreachable!(),
        Command::Ade20kToArrow { .. } => unreachable!(),
        Command::ArrowToCoco { .. } => unreachable!(),
        #[cfg(feature = "polars")]
        Command::Migrate { .. } => unreachable!(),
        #[cfg(not(feature = "polars"))]
        Command::Migrate { .. } => {
            return Err(Error::FeatureNotEnabled("polars".to_owned()));
        }
        Command::ImportCoco {
            coco_path,
            project,
            name,
            description,
            dataset,
            annotation_set,
            group,
            masks,
            images,
            batch_size,
            concurrency,
            verify,
            update,
        } => {
            let args = CocoCliImportArgs {
                coco_path,
                project,
                name,
                description,
                dataset,
                annotation_set,
                group,
                masks,
                images,
                batch_size,
                concurrency,
                verify,
                update,
            };
            handle_import_coco(&client, args).await
        }
        Command::UpdateDimensions { dataset_id } => {
            let dataset_id: DatasetID = dataset_id.try_into()?;
            let (tx, mut rx) = tokio::sync::mpsc::channel(1);
            let client_clone = client.clone();
            let task = tokio::spawn(async move {
                client_clone
                    .backfill_sample_dimensions(dataset_id, Some(tx))
                    .await
            });
            while let Some(progress) = rx.recv().await {
                println!(
                    "[{}/{}] {}",
                    progress.current,
                    progress.total,
                    progress.status.as_deref().unwrap_or("")
                );
            }
            let updated = task.await.map_err(Error::JoinError)??;
            println!("Updated dimensions for {} samples", updated);
            Ok(())
        }
        Command::ExportCoco {
            dataset_id,
            annotation_set_id,
            output,
            groups,
            masks,
            images,
            pretty,
        } => {
            handle_export_coco(
                &client,
                dataset_id,
                annotation_set_id,
                output,
                groups,
                masks,
                images,
                pretty,
            )
            .await
        }
    }
}

/// Marker carried inside an I/O error for failures whose message has
/// already been printed.
#[derive(Debug)]
struct AlreadyReported;

impl std::fmt::Display for AlreadyReported {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("failure already reported")
    }
}

impl std::error::Error for AlreadyReported {}

fn already_reported() -> Error {
    Error::IoError(std::io::Error::other(AlreadyReported))
}

fn is_already_reported(error: &Error) -> bool {
    matches!(
        error,
        Error::IoError(e) if e.get_ref().is_some_and(|inner| inner.is::<AlreadyReported>())
    )
}

fn report(error: &Error) -> std::process::ExitCode {
    if is_already_reported(error) {
        return std::process::ExitCode::FAILURE;
    }
    match error {
        Error::ParameterValidation(issues) => {
            eprintln!("{}", render_issues(issues));
            std::process::ExitCode::from(2)
        }
        other => {
            eprintln!("error: {other}");
            std::process::ExitCode::FAILURE
        }
    }
}

fn main() -> std::process::ExitCode {
    #[cfg(unix)]
    // Restore the default SIGPIPE action.
    unsafe {
        libc::signal(libc::SIGPIPE, libc::SIG_DFL);
    }

    let args = Args::parse();

    let runtime = match tokio::runtime::Runtime::new() {
        Ok(runtime) => runtime,
        Err(error) => {
            eprintln!("error: {error}");
            return std::process::ExitCode::FAILURE;
        }
    };

    runtime.block_on(async move {
        let _trace_guard = init_tracing(&args);
        match run(args).await {
            Ok(()) => std::process::ExitCode::SUCCESS,
            Err(error) => report(&error),
        }
    })
}

#[cfg(test)]
mod tests {
    use super::task_finished;
    use edgefirst_client::TaskInfo;

    fn task_info(status: &str, end_date: &str) -> TaskInfo {
        serde_json::from_value(serde_json::json!({
            "id": 0x51e6,
            "type": "trainer",
            "task_description": "us-wd-0.000",
            "status": status,
            "created_date": "2026-12-03T20:58:45Z",
            "end_date": end_date,
        }))
        .expect("TaskInfo from the server's shape")
    }

    const UNFINISHED: &str = "0001-01-01T00:00:00Z";

    #[test]
    fn a_finished_stage_does_not_finish_the_task() {
        assert!(!task_finished(&task_info("complete", UNFINISHED)));
        assert!(!task_finished(&task_info("completed", UNFINISHED)));
        assert!(!task_finished(&task_info("done", UNFINISHED)));
    }

    #[test]
    fn an_end_date_finishes_the_task() {
        assert!(task_finished(&task_info(
            "complete",
            "2026-12-03T21:22:25Z"
        )));
    }

    #[test]
    fn a_running_task_is_unfinished() {
        assert!(!task_finished(&task_info("download", UNFINISHED)));
        assert!(!task_finished(&task_info("queued", UNFINISHED)));
    }

    #[test]
    fn a_failure_finishes_the_task_without_an_end_date() {
        assert!(task_finished(&task_info("failed", UNFINISHED)));
        assert!(task_finished(&task_info("error", UNFINISHED)));
        assert!(task_finished(&task_info("cancelled", UNFINISHED)));
        assert!(task_finished(&task_info("canceled", UNFINISHED)));
    }

    #[cfg(feature = "polars")]
    #[test]
    fn drop_flagged_for_upload_warns_and_leaves_no_flagged_labels() {
        use edgefirst_client::{Annotation, Client, Sample};

        let mut car = Annotation::new();
        car.set_label(Some("car".into()));
        car.set_label_index(Some(3));
        let mut region = Annotation::new();
        region.set_ignore(Some(true));
        let mut other = Annotation::new();
        other.set_label(Some("others".into()));
        other.set_exclude(Some(true));
        let mut sample = Sample::new();
        sample.annotations = vec![car, region, other];
        let mut samples = vec![sample];

        let warning = drop_flagged_for_upload(&mut samples).expect("warning for dropped rows");
        assert_eq!(
            warning,
            "⚠ Skipping 2 annotations flagged ignore/exclude: Studio does not support these flags yet"
        );
        assert_eq!(samples[0].annotations.len(), 1);
        let (names, indices) = Client::collect_labels_from_samples(&samples).unwrap();
        assert_eq!(names, vec!["car".to_string()]);
        assert_eq!(indices, vec![Some(3)]);

        assert_eq!(
            drop_flagged_for_upload(&mut samples),
            None,
            "no warning when nothing dropped"
        );
    }

    #[cfg(feature = "polars")]
    #[test]
    fn drop_label_maps_for_upload_counts_only_class_index_label_maps() {
        use edgefirst_client::{Annotation, MaskData, Sample, format::MaskInterpretation};

        let label_map = || {
            let mut a = Annotation::new();
            a.set_mask(Some(MaskData::encode(&[0, 1, 1, 0], 2, 2, 8).unwrap()));
            a
        };
        let mut instance = Annotation::new();
        instance.set_label(Some("car".into()));
        instance.set_mask(Some(MaskData::encode(&[0, 1, 1, 0], 2, 2, 1).unwrap()));
        let mut sample = Sample::new();
        sample.annotations = vec![label_map(), instance, label_map()];
        let samples = vec![sample];

        let mut binary = samples.clone();
        assert_eq!(
            drop_label_maps_for_upload(&mut binary, MaskInterpretation::Binary),
            None
        );
        assert_eq!(binary[0].annotations.len(), 3);

        let mut class_index = samples;
        let warning = drop_label_maps_for_upload(&mut class_index, MaskInterpretation::ClassIndex)
            .expect("warning for label maps");
        assert_eq!(
            warning,
            "⚠ 2 semantic label maps (mask_interpretation=class_index) are not uploaded: EdgeFirst Studio does not store raster masks yet. Images are uploaded; keep the Arrow file as the source of truth."
        );
        assert_eq!(class_index[0].annotations.len(), 1);
        assert_eq!(
            class_index[0].annotations[0].label().map(String::as_str),
            Some("car")
        );
    }

    use super::*;

    // Type aliases for cleaner test function signatures
    type BoundingBox = (f64, f64, f64, f64); // (cx, cy, w, h)
    type PolygonPoint = (f32, f32); // (x, y)
    type Polygon = Vec<PolygonPoint>;
    type OptionalBox2dData = Option<Vec<Option<BoundingBox>>>;
    type OptionalMaskData = Option<Vec<Option<Polygon>>>;

    #[test]
    fn test_parse_param_types() {
        // JSON values keep their types.
        assert_eq!(
            parse_param("epochs=50").unwrap(),
            ("epochs".to_owned(), Parameter::Integer(50))
        );
        assert_eq!(
            parse_param("learning_rate=0.001").unwrap(),
            ("learning_rate".to_owned(), Parameter::Real(0.001))
        );
        assert_eq!(
            parse_param("augment=true").unwrap(),
            ("augment".to_owned(), Parameter::Boolean(true))
        );
        // Non-JSON values fall back to plain strings.
        assert_eq!(
            parse_param("optimizer=adam").unwrap(),
            ("optimizer".to_owned(), Parameter::String("adam".to_owned()))
        );
        // Values may contain '=' — only the first is the separator.
        assert_eq!(
            parse_param("expr=a=b").unwrap(),
            ("expr".to_owned(), Parameter::String("a=b".to_owned()))
        );
        // A schema group is a JSON object of its parameters.
        assert_eq!(
            parse_param(r#"trainer={"epochs":100,"batch_size":8}"#).unwrap(),
            (
                "trainer".to_owned(),
                Parameter::Object(std::collections::HashMap::from([
                    ("epochs".to_owned(), Parameter::Integer(100)),
                    ("batch_size".to_owned(), Parameter::Integer(8)),
                ]))
            )
        );
    }

    #[test]
    fn test_parse_param_invalid() {
        assert!(parse_param("no-separator").is_err());
        assert!(parse_param("=value").is_err());
    }

    #[test]
    fn test_parse_annotation_type_valid() {
        // Canonical names and documented aliases all resolve.
        assert_eq!(
            parse_annotation_type("box2d").unwrap(),
            AnnotationType::Box2d
        );
        assert_eq!(
            parse_annotation_type("box3d").unwrap(),
            AnnotationType::Box3d
        );
        assert_eq!(
            parse_annotation_type("polygon").unwrap(),
            AnnotationType::Polygon
        );
        assert_eq!(
            parse_annotation_type("seg").unwrap(),
            AnnotationType::Polygon
        );
        assert_eq!(
            parse_annotation_type("mask").unwrap(),
            AnnotationType::Polygon
        );
        assert_eq!(
            parse_annotation_type("raster").unwrap(),
            AnnotationType::Mask
        );
    }

    #[test]
    fn test_parse_annotation_type_invalid_is_rejected() {
        // Unknown values must error rather than silently defaulting to box2d
        // (the library's infallible `From<String>` behaviour).
        let err = parse_annotation_type("keypoint").unwrap_err();
        assert!(err.contains("keypoint"));
        // The message surfaces the canonical types, including the distinct
        // `raster` option; assert on key substrings rather than exact
        // wording/order so message tweaks don't break the test.
        assert!(err.contains("polygon"));
        assert!(err.contains("raster"));
        assert!(parse_annotation_type("polyline").is_err());
        assert!(parse_annotation_type("").is_err());
    }

    #[test]
    fn test_is_valid_image_extension() {
        // Valid extensions
        assert!(is_valid_image_extension("jpg"));
        assert!(is_valid_image_extension("JPG"));
        assert!(is_valid_image_extension("jpeg"));
        assert!(is_valid_image_extension("JPEG"));
        assert!(is_valid_image_extension("png"));
        assert!(is_valid_image_extension("PNG"));
        assert!(is_valid_image_extension("bmp"));
        assert!(is_valid_image_extension("tiff"));
        assert!(is_valid_image_extension("tif"));
        assert!(is_valid_image_extension("webp"));

        // Invalid extensions
        assert!(!is_valid_image_extension("txt"));
        assert!(!is_valid_image_extension("pdf"));
        assert!(!is_valid_image_extension("doc"));
        assert!(!is_valid_image_extension(""));
    }

    #[test]
    fn test_find_image_folder_exists() {
        let temp_dir = std::env::temp_dir();
        let test_folder = temp_dir.join("test_images_folder");
        std::fs::create_dir_all(&test_folder).unwrap();

        let result = find_image_folder(&temp_dir, "test_images_folder");
        assert!(result.is_some());
        assert_eq!(result.unwrap(), test_folder);

        std::fs::remove_dir(&test_folder).unwrap();
    }

    #[test]
    fn test_find_image_folder_not_exists() {
        let temp_dir = std::env::temp_dir();
        let result = find_image_folder(&temp_dir, "nonexistent_folder_12345");
        assert!(result.is_none());
    }

    #[test]
    fn test_find_image_zip_exists() {
        let temp_dir = std::env::temp_dir();
        let test_zip = temp_dir.join("test_images.zip");
        std::fs::File::create(&test_zip).unwrap();

        let result = find_image_zip(&temp_dir, "test_images");
        assert!(result.is_some());
        assert_eq!(result.unwrap(), test_zip);

        std::fs::remove_file(&test_zip).unwrap();
    }

    #[test]
    fn test_find_image_zip_not_exists() {
        let temp_dir = std::env::temp_dir();
        let result = find_image_zip(&temp_dir, "nonexistent_zip_12345");
        assert!(result.is_none());
    }

    #[test]
    fn test_find_image_source_with_folder() {
        let temp_dir = std::env::temp_dir();
        let arrow_file = temp_dir.join("test_annotations.arrow");
        let test_folder = temp_dir.join("test_annotations");
        std::fs::create_dir_all(&test_folder).unwrap();

        let result = find_image_source(&arrow_file);
        assert!(result.is_ok());
        assert_eq!(result.unwrap(), test_folder);

        std::fs::remove_dir(&test_folder).unwrap();
    }

    #[test]
    fn test_find_image_source_with_zip() {
        let temp_dir = std::env::temp_dir();
        let arrow_file = temp_dir.join("test_annotations2.arrow");
        let test_zip = temp_dir.join("test_annotations2.zip");
        std::fs::File::create(&test_zip).unwrap();

        let result = find_image_source(&arrow_file);
        assert!(result.is_ok());
        assert_eq!(result.unwrap(), test_zip);

        std::fs::remove_file(&test_zip).unwrap();
    }

    #[test]
    fn test_determine_images_path_explicit() {
        let temp_dir = std::env::temp_dir();
        let test_folder = temp_dir.join("test_images_explicit");
        std::fs::create_dir_all(&test_folder).unwrap();

        let result = determine_images_path(&None, &Some(test_folder.clone()));
        assert!(result.is_ok());
        assert_eq!(result.unwrap(), test_folder);

        std::fs::remove_dir(&test_folder).unwrap();
    }

    #[test]
    fn test_determine_images_path_from_annotations() {
        let temp_dir = std::env::temp_dir();
        let arrow_file = temp_dir.join("annotations.arrow");
        let test_folder = temp_dir.join("annotations");
        std::fs::create_dir_all(&test_folder).unwrap();

        let result = determine_images_path(&Some(arrow_file), &None);
        assert!(result.is_ok());
        assert_eq!(result.unwrap(), test_folder);

        std::fs::remove_dir(&test_folder).unwrap();
    }

    #[cfg(feature = "polars")]
    mod arrow_parsing_tests {
        use super::*;
        use polars::prelude::*;
        use std::{io::Write, path::PathBuf};

        fn create_test_arrow_file(
            path: &PathBuf,
            names: Vec<&str>,
            groups: Option<Vec<Option<&str>>>,
            labels: Option<Vec<Option<&str>>>,
            box2d_data: OptionalBox2dData,
            mask_data: OptionalMaskData,
        ) -> Result<(), Box<dyn std::error::Error>> {
            // Ensure parent directory exists
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent)?;
            }

            let mut columns = vec![Series::new("name".into(), names).into_column()];

            // Add optional group column
            if let Some(group_values) = groups {
                columns.push(Series::new("group".into(), group_values).into_column());
            }

            // Add optional label column
            if let Some(label_values) = labels {
                columns.push(Series::new("label".into(), label_values).into_column());
            }

            // Add optional box2d column (list of [cx, cy, w, h])
            if let Some(boxes) = box2d_data {
                let list = ListChunked::from_iter(boxes.into_iter().map(|box_opt| {
                    box_opt.map(|(cx, cy, w, h)| {
                        Series::new(
                            PlSmallStr::from_static(""),
                            vec![cx as f32, cy as f32, w as f32, h as f32],
                        )
                    })
                }));

                let mut series = list.into_series();
                series.rename(PlSmallStr::from_static("box2d"));
                columns.push(series.into_column());
            }

            // Add optional mask column (list of polygon coordinates)
            if let Some(masks) = mask_data {
                let list = ListChunked::from_iter(masks.into_iter().map(|mask_opt| {
                    mask_opt.map(|polygon| {
                        let mut coords = Vec::with_capacity(polygon.len() * 2);
                        for (x, y) in polygon {
                            coords.push(x);
                            coords.push(y);
                        }
                        Series::new(PlSmallStr::from_static(""), coords)
                    })
                }));

                let mut series = list.into_series();
                series.rename(PlSmallStr::from_static("mask"));
                columns.push(series.into_column());
            }

            let mut df = DataFrame::new_infer_height(columns)?;

            let mut file = std::fs::File::create(path)?;
            IpcWriter::new(&mut file).finish(&mut df)?;
            Ok(())
        }

        fn create_test_arrow_file_with_frame(
            path: &PathBuf,
            samples: Vec<(&str, &str)>, // (name, frame)
            groups: Option<Vec<Option<&str>>>,
            labels: Option<Vec<Option<&str>>>,
            box2d_data: OptionalBox2dData,
            mask_data: OptionalMaskData,
        ) -> Result<(), Box<dyn std::error::Error>> {
            // Ensure parent directory exists
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent)?;
            }

            let (names, frames): (Vec<_>, Vec<_>) = samples.into_iter().unzip();
            let mut columns = vec![
                Series::new("name".into(), names).into_column(),
                Series::new("frame".into(), frames).into_column(),
            ];

            // Add optional group column
            if let Some(group_values) = groups {
                columns.push(Series::new("group".into(), group_values).into_column());
            }

            // Add optional label column
            if let Some(label_values) = labels {
                columns.push(Series::new("label".into(), label_values).into_column());
            }

            // Add optional box2d column (list of [cx, cy, w, h])
            if let Some(boxes) = box2d_data {
                let list = ListChunked::from_iter(boxes.into_iter().map(|box_opt| {
                    box_opt.map(|(cx, cy, w, h)| {
                        Series::new(
                            PlSmallStr::from_static(""),
                            vec![cx as f32, cy as f32, w as f32, h as f32],
                        )
                    })
                }));

                let mut series = list.into_series();
                series.rename(PlSmallStr::from_static("box2d"));
                columns.push(series.into_column());
            }

            // Add optional mask column (list of polygon coordinates)
            if let Some(masks) = mask_data {
                let list = ListChunked::from_iter(masks.into_iter().map(|mask_opt| {
                    mask_opt.map(|polygon| {
                        let mut coords = Vec::with_capacity(polygon.len() * 2);
                        for (x, y) in polygon {
                            coords.push(x);
                            coords.push(y);
                        }
                        Series::new(PlSmallStr::from_static(""), coords)
                    })
                }));

                let mut series = list.into_series();
                series.rename(PlSmallStr::from_static("mask"));
                columns.push(series.into_column());
            }

            let mut df = DataFrame::new_infer_height(columns)?;

            let mut file = std::fs::File::create(path)?;
            IpcWriter::new(&mut file).finish(&mut df)?;
            Ok(())
        }

        fn create_test_images_dir(
            dir: &PathBuf,
            image_names: Vec<&str>,
        ) -> Result<(), std::io::Error> {
            std::fs::create_dir_all(dir)?;
            for name in image_names {
                let image_path = dir.join(name);
                let mut file = std::fs::File::create(image_path)?;
                // Write minimal valid PNG header
                file.write_all(&[
                    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, // PNG signature
                ])?;
            }
            Ok(())
        }

        #[test]
        fn test_parse_annotations_from_arrow_with_groups() {
            let test_dir = std::env::temp_dir().join("arrow_test_with_groups");
            let arrow_file = test_dir.join("annotations.arrow");
            let images_dir = test_dir.join("images");

            // Create test data
            create_test_arrow_file(
                &arrow_file,
                vec!["image1.jpg", "image2.jpg", "image3.jpg"],
                Some(vec![Some("train"), Some("val"), Some("test")]),
                Some(vec![Some("cat"), Some("dog"), Some("bird")]),
                Some(vec![
                    Some((10.0, 20.0, 30.0, 40.0)),
                    None,
                    Some((5.0, 5.0, 15.0, 15.0)),
                ]),
                None,
            )
            .unwrap();

            create_test_images_dir(&images_dir, vec!["image1.jpg", "image2.jpg", "image3.jpg"])
                .unwrap();

            // Test parsing with annotations
            let progress = indicatif::ProgressBar::hidden();
            let result = parse_annotations_from_arrow(
                &Some(arrow_file.clone()),
                &images_dir,
                true,
                &progress,
            );
            assert!(result.is_ok());
            let samples = result.unwrap();
            assert_eq!(samples.len(), 3);

            // Verify groups are present
            let train_sample = samples
                .iter()
                .find(|s| s.group() == Some(&"train".to_string()));
            assert!(train_sample.is_some());

            let val_sample = samples
                .iter()
                .find(|s| s.group() == Some(&"val".to_string()));
            assert!(val_sample.is_some());

            let test_sample = samples
                .iter()
                .find(|s| s.group() == Some(&"test".to_string()));
            assert!(test_sample.is_some());

            // Verify annotations were parsed
            let cat_sample = samples
                .iter()
                .find(|s| s.image_name.as_deref() == Some("image1.jpg"));
            assert!(cat_sample.is_some());
            let cat_sample = cat_sample.unwrap();
            assert_eq!(cat_sample.annotations.len(), 1);
            assert_eq!(cat_sample.annotations[0].label(), Some(&"cat".to_string()));
            let cat_bbox = cat_sample.annotations[0]
                .box2d()
                .expect("cat sample should include box2d geometry");
            assert!((cat_bbox.width() - 30.0).abs() < f32::EPSILON);
            assert!((cat_bbox.height() - 40.0).abs() < f32::EPSILON);

            // Verify image without box2d has only label annotation
            let dog_sample = samples
                .iter()
                .find(|s| s.image_name.as_deref() == Some("image2.jpg"));
            assert!(dog_sample.is_some());
            let dog_sample = dog_sample.unwrap();
            assert_eq!(dog_sample.annotations.len(), 1);
            assert_eq!(dog_sample.annotations[0].label(), Some(&"dog".to_string()));
            assert!(dog_sample.annotations[0].box2d().is_none());

            // Cleanup
            std::fs::remove_dir_all(&test_dir).ok();
        }

        #[test]
        fn test_parse_annotations_from_arrow_with_masks() {
            let test_dir = std::env::temp_dir().join("arrow_test_with_masks");
            let arrow_file = test_dir.join("annotations.arrow");
            let images_dir = test_dir.join("images");

            create_test_arrow_file(
                &arrow_file,
                vec!["mask1.png"],
                Some(vec![Some("train")]),
                Some(vec![Some("segment")]),
                None,
                Some(vec![Some(vec![
                    (0.0_f32, 0.0_f32),
                    (1.0_f32, 0.0_f32),
                    (1.0_f32, 1.0_f32),
                    (0.0_f32, 1.0_f32),
                ])]),
            )
            .unwrap();

            create_test_images_dir(&images_dir, vec!["mask1.png"]).unwrap();

            let progress = indicatif::ProgressBar::hidden();
            let samples = parse_annotations_from_arrow(
                &Some(arrow_file.clone()),
                &images_dir,
                true,
                &progress,
            )
            .expect("Arrow parsing should succeed");

            assert_eq!(samples.len(), 1);
            let annotations = &samples[0].annotations;
            assert_eq!(
                annotations.len(),
                1,
                "Polygon annotation should be preserved"
            );

            let polygon = annotations[0]
                .polygon()
                .expect("Annotation should include polygon geometry");
            assert_eq!(polygon.rings.len(), 1);
            let ring = &polygon.rings[0];
            assert_eq!(ring.len(), 4);
            assert_eq!(
                ring,
                &vec![
                    (0.0_f32, 0.0_f32),
                    (1.0_f32, 0.0_f32),
                    (1.0_f32, 1.0_f32),
                    (0.0_f32, 1.0_f32),
                ]
            );

            std::fs::remove_dir_all(&test_dir).ok();
        }

        #[test]
        fn test_parse_annotations_from_arrow_without_groups() {
            let test_dir = std::env::temp_dir().join("arrow_test_no_groups");
            let arrow_file = test_dir.join("annotations.arrow");
            let images_dir = test_dir.join("images");

            // Create test data without groups column
            create_test_arrow_file(
                &arrow_file,
                vec!["img1.png", "img2.png"],
                None, // No groups
                Some(vec![Some("person"), Some("car")]),
                None,
                None,
            )
            .unwrap();

            create_test_images_dir(&images_dir, vec!["img1.png", "img2.png"]).unwrap();

            let progress = indicatif::ProgressBar::hidden();
            let result =
                parse_annotations_from_arrow(&Some(arrow_file), &images_dir, true, &progress);
            assert!(result.is_ok());
            let samples = result.unwrap();
            assert_eq!(samples.len(), 2);

            // Verify all groups are None
            for sample in &samples {
                assert!(sample.group().is_none());
            }

            // Cleanup
            std::fs::remove_dir_all(&test_dir).ok();
        }

        #[test]
        fn test_parse_annotations_from_arrow_without_annotations() {
            let test_dir = std::env::temp_dir().join("arrow_test_no_annotations");
            let arrow_file = test_dir.join("annotations.arrow");
            let images_dir = test_dir.join("images");

            create_test_arrow_file(
                &arrow_file,
                vec!["photo1.jpg", "photo2.jpg"],
                Some(vec![Some("train"), Some("val")]),
                None, // No labels
                None, // No boxes
                None,
            )
            .unwrap();

            create_test_images_dir(&images_dir, vec!["photo1.jpg", "photo2.jpg"]).unwrap();

            // Test parsing WITHOUT uploading annotations
            let progress = indicatif::ProgressBar::hidden();
            let result =
                parse_annotations_from_arrow(&Some(arrow_file), &images_dir, false, &progress);
            assert!(result.is_ok());
            let samples = result.unwrap();
            assert_eq!(samples.len(), 2);

            // Verify no annotations were added
            for sample in &samples {
                assert_eq!(sample.annotations.len(), 0);
            }

            // Cleanup
            std::fs::remove_dir_all(&test_dir).ok();
        }

        #[test]
        fn test_parse_annotations_from_arrow_missing_image() {
            let test_dir = std::env::temp_dir().join("arrow_test_missing_image");
            let arrow_file = test_dir.join("annotations.arrow");
            let images_dir = test_dir.join("images");

            create_test_arrow_file(
                &arrow_file,
                vec!["exists.jpg", "missing.jpg"],
                None,
                None,
                None,
                None,
            )
            .unwrap();

            // Only create one image
            create_test_images_dir(&images_dir, vec!["exists.jpg"]).unwrap();

            let progress = indicatif::ProgressBar::hidden();
            let result =
                parse_annotations_from_arrow(&Some(arrow_file), &images_dir, false, &progress);
            assert!(result.is_err());
            assert!(
                result
                    .unwrap_err()
                    .to_string()
                    .contains("No image found for sample")
            );

            // Cleanup
            std::fs::remove_dir_all(&test_dir).ok();
        }

        #[test]
        fn test_parse_annotations_from_arrow_empty_file() {
            let test_dir = std::env::temp_dir().join("arrow_test_empty");
            let arrow_file = test_dir.join("annotations.arrow");
            let images_dir = test_dir.join("images");

            create_test_arrow_file(&arrow_file, vec![], None, None, None, None).unwrap();
            std::fs::create_dir_all(&images_dir).unwrap();

            let progress = indicatif::ProgressBar::hidden();
            let result =
                parse_annotations_from_arrow(&Some(arrow_file), &images_dir, false, &progress);
            assert!(result.is_ok());
            let samples = result.unwrap();
            assert_eq!(samples.len(), 0);

            // Cleanup
            std::fs::remove_dir_all(&test_dir).ok();
        }

        #[test]
        fn test_parse_annotations_from_arrow_none() {
            let images_dir = std::env::temp_dir().join("arrow_test_none");
            std::fs::create_dir_all(&images_dir).unwrap();

            let progress = indicatif::ProgressBar::hidden();
            let result = parse_annotations_from_arrow(&None, &images_dir, false, &progress);
            assert!(result.is_ok());
            let samples = result.unwrap();
            assert_eq!(samples.len(), 0);

            // Cleanup
            std::fs::remove_dir_all(&images_dir).ok();
        }

        #[test]
        fn test_find_image_path_for_sample_zip_not_supported() {
            let test_dir = std::env::temp_dir().join("arrow_test_zip");
            let zip_file = test_dir.join("images.zip");

            // Create a zip file (not a directory)
            std::fs::create_dir_all(&test_dir).unwrap();
            std::fs::File::create(&zip_file).unwrap();

            let progress = indicatif::ProgressBar::hidden();
            let err = build_sensor_file_index(zip_file.as_path(), &progress).unwrap_err();
            // Empty file is not a valid ZIP archive
            assert!(
                err.to_string().contains("Failed to read ZIP archive"),
                "Expected ZIP read error, got: {}",
                err
            );

            // Cleanup
            std::fs::remove_dir_all(&test_dir).ok();
        }

        #[test]
        fn test_frame_normalized_name() {
            let cases = [
                ("deer_042.camera.jpeg", Some("deer_42.camera.jpeg")),
                ("deer_42.camera.jpeg", Some("deer_42.camera.jpeg")),
                ("seq_a_000.jpg", Some("seq_a_0.jpg")),
                ("seq_0007.lidar.pcd", Some("seq_7.lidar.pcd")),
                ("seq_007", Some("seq_7")),
                ("seq_0000000000000000000000042.png", Some("seq_42.png")),
                ("image.jpg", None),
                ("seq_a.jpg", None),
                ("_042.jpg", None),
                ("seq_.jpg", None),
            ];
            for (name, expected) in cases {
                assert_eq!(frame_normalized_name(name).as_deref(), expected, "{name}");
            }
        }

        /// Sequence frames match a differently zero-padded file name;
        /// standalone samples match exactly, so `photo_1` never resolves to
        /// a different image named `photo_01.jpg`. Same for directory and
        /// ZIP sources.
        #[test]
        fn test_find_entries_ignore_frame_zero_padding() {
            let test_dir = std::env::temp_dir().join("arrow_test_frame_padding");
            std::fs::remove_dir_all(&test_dir).ok();
            let dir = test_dir.join("images");
            let files = [
                "deer/deer_042.camera.jpeg",
                "deer/deer_042.lidar.pcd",
                "img_1.jpg",
                "img_01.jpg",
                "photo_01.jpg",
            ];
            for name in files {
                let path = dir.join(name);
                std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                std::fs::File::create(path).unwrap();
            }
            let zip_path = test_dir.join("images.zip");
            let mut zip = ::zip::ZipWriter::new(std::fs::File::create(&zip_path).unwrap());
            for name in files {
                zip.start_file(name, ::zip::write::SimpleFileOptions::default())
                    .unwrap();
            }
            zip.finish().unwrap();

            let progress = indicatif::ProgressBar::hidden();
            for source in [&dir, &zip_path] {
                let index = build_sensor_file_index(source.as_path(), &progress).unwrap();
                let image = |name: &str, sequence_frame: bool| {
                    index
                        .find_image_entry(name, sequence_frame)
                        .map(|(_, filename)| filename)
                };

                assert_eq!(image("deer_42", true).unwrap(), "deer_042.camera.jpeg");
                assert_eq!(image("deer_042", true).unwrap(), "deer_042.camera.jpeg");
                assert_eq!(
                    index
                        .find_sensor_entry("deer_42", ".lidar.pcd", true)
                        .map(|(_, filename)| filename)
                        .as_deref(),
                    Some("deer_042.lidar.pcd")
                );
                assert!(image("deer_43", true).is_err());
                // An exact match wins over a differently padded name.
                assert_eq!(image("img_1", true).unwrap(), "img_1.jpg");
                assert_eq!(image("img_01", true).unwrap(), "img_01.jpg");
                // Standalone samples are exact only.
                assert!(image("photo_1", false).is_err(), "{source:?}");
                assert!(image("deer_42", false).is_err(), "{source:?}");
                assert!(
                    index
                        .find_sensor_entry("deer_42", ".lidar.pcd", false)
                        .is_none()
                );
                assert_eq!(image("photo_01", false).unwrap(), "photo_01.jpg");
            }

            std::fs::remove_dir_all(&test_dir).ok();
        }

        #[test]
        fn test_find_image_path_with_extension_variations() {
            let test_dir = std::env::temp_dir().join("arrow_test_extensions");
            std::fs::create_dir_all(&test_dir).unwrap();

            // Create image with .camera.jpg extension
            let image_path = test_dir.join("image1.camera.jpg");
            std::fs::File::create(&image_path).unwrap();

            // Should find the image when searching for "image1"
            let progress = indicatif::ProgressBar::hidden();
            let sensor_index = build_sensor_file_index(test_dir.as_path(), &progress).unwrap();
            let result = sensor_index.find_image_entry("image1", false);
            assert!(result.is_ok());
            // Verify we got the right filename
            let (path, filename) = result.unwrap();
            assert!(
                path.ends_with("image1.camera.jpg"),
                "Expected path to end with 'image1.camera.jpg', got: {}",
                path
            );
            assert_eq!(filename, "image1.camera.jpg");

            // Cleanup
            std::fs::remove_dir_all(&test_dir).ok();
        }

        #[test]
        fn test_parse_annotations_from_arrow_with_sequences() {
            let test_dir = std::env::temp_dir().join("arrow_test_sequences");
            let arrow_file = test_dir.join("annotations.arrow");
            let images_dir = test_dir.join("images");
            let sequence_dir = images_dir.join("sequence_a");

            // Create Arrow file with frame column to indicate sequence membership
            create_test_arrow_file_with_frame(
                &arrow_file,
                vec![("sequence_a", "1")],
                None,
                None,
                None,
                None,
            )
            .unwrap();

            create_test_images_dir(&sequence_dir, vec!["sequence_a_1.jpg"]).unwrap();

            let progress = indicatif::ProgressBar::hidden();
            let annotations = Some(arrow_file.clone());
            let samples = parse_annotations_from_arrow(&annotations, &images_dir, false, &progress)
                .expect("Arrow parsing should succeed");

            assert_eq!(samples.len(), 1);
            let sample = &samples[0];
            assert_eq!(sample.sequence_name(), Some(&"sequence_a".to_string()));
            assert_eq!(sample.frame_number(), Some(1));

            std::fs::remove_dir_all(&test_dir).ok();
        }

        #[test]
        fn test_parse_annotations_multiple_rows_same_image() {
            let test_dir = std::env::temp_dir().join("arrow_test_multi_annotations");
            let arrow_file = test_dir.join("annotations.arrow");
            let images_dir = test_dir.join("images");

            // Create Arrow file with multiple annotations for same image
            create_test_arrow_file(
                &arrow_file,
                vec!["image1.jpg", "image1.jpg", "image2.jpg"],
                Some(vec![Some("train"), Some("train"), Some("val")]),
                Some(vec![Some("cat"), Some("dog"), Some("bird")]),
                Some(vec![
                    Some((10.0, 10.0, 20.0, 20.0)),
                    Some((30.0, 30.0, 40.0, 40.0)),
                    Some((5.0, 5.0, 10.0, 10.0)),
                ]),
                None,
            )
            .unwrap();

            create_test_images_dir(&images_dir, vec!["image1.jpg", "image2.jpg"]).unwrap();

            let progress = indicatif::ProgressBar::hidden();
            let result =
                parse_annotations_from_arrow(&Some(arrow_file), &images_dir, true, &progress);
            assert!(result.is_ok());
            let samples = result.unwrap();

            // Should have 2 samples (image1 and image2)
            assert_eq!(samples.len(), 2);

            // image1 should have 2 annotations
            let image1_sample = samples
                .iter()
                .find(|s| s.image_name.as_deref() == Some("image1.jpg"));
            assert!(image1_sample.is_some());
            assert_eq!(image1_sample.unwrap().annotations.len(), 2);

            // image2 should have 1 annotation
            let image2_sample = samples
                .iter()
                .find(|s| s.image_name.as_deref() == Some("image2.jpg"));
            assert!(image2_sample.is_some());
            assert_eq!(image2_sample.unwrap().annotations.len(), 1);

            // Cleanup
            std::fs::remove_dir_all(&test_dir).ok();
        }

        #[test]
        fn test_parse_annotations_flattened_structure() {
            // Test parsing annotations when images are in flattened structure
            // (all files in root directory with sequence prefix)
            let test_dir = std::env::temp_dir().join("arrow_test_flattened");
            let arrow_file = test_dir.join("annotations.arrow");
            let images_dir = test_dir.join("images");

            // Create Arrow file with sequence samples (frame column not-null)
            create_test_arrow_file_with_frame(
                &arrow_file,
                vec![("seq_a", "1"), ("seq_a", "2"), ("seq_b", "1")],
                None,
                None,
                None,
                None,
            )
            .unwrap();

            // Create images in FLATTENED structure (all in root, no subdirectories)
            // Filenames have sequence prefix: sequence_name_frame.ext
            create_test_images_dir(
                &images_dir,
                vec![
                    "seq_a_1.camera.jpg",
                    "seq_a_2.camera.jpg",
                    "seq_b_1.camera.jpg",
                ],
            )
            .unwrap();

            let progress = indicatif::ProgressBar::hidden();
            let annotations = Some(arrow_file.clone());
            let samples = parse_annotations_from_arrow(&annotations, &images_dir, false, &progress)
                .expect("Should parse flattened structure");

            assert_eq!(samples.len(), 3, "Should find all 3 sequence samples");

            // Verify sequence metadata is preserved from Arrow file
            let seq_a_samples: Vec<_> = samples
                .iter()
                .filter(|s| s.sequence_name() == Some(&"seq_a".to_string()))
                .collect();
            assert_eq!(
                seq_a_samples.len(),
                2,
                "Should have 2 samples in sequence A"
            );

            let seq_b_samples: Vec<_> = samples
                .iter()
                .filter(|s| s.sequence_name() == Some(&"seq_b".to_string()))
                .collect();
            assert_eq!(seq_b_samples.len(), 1, "Should have 1 sample in sequence B");

            // Verify frame numbers are correct
            for sample in &samples {
                assert!(
                    sample.frame_number().is_some(),
                    "Frame number should be set for sequence samples"
                );
            }

            println!(
                "✓ Flattened structure test passed: {} samples parsed correctly",
                samples.len()
            );

            std::fs::remove_dir_all(&test_dir).ok();
        }

        #[test]
        fn test_parse_annotations_mixed_nested_and_standalone() {
            // Test parsing when dataset has both nested sequences and standalone images
            let test_dir = std::env::temp_dir().join("arrow_test_mixed");
            let arrow_file = test_dir.join("annotations.arrow");
            let images_dir = test_dir.join("images");
            let sequence_dir = images_dir.join("sequence_x");

            // Create Arrow file with both sequence samples (with frames) and standalone
            // (without frames) We'll create two separate Arrow files and merge,
            // or use create_test_arrow_file twice For simplicity, test with all
            // having same structure but verify behavior

            // Create nested structure for sequence
            std::fs::create_dir_all(&sequence_dir).unwrap();
            std::fs::File::create(sequence_dir.join("sequence_x_1.jpg")).unwrap();
            std::fs::File::create(sequence_dir.join("sequence_x_2.jpg")).unwrap();

            // Create standalone image in root
            std::fs::create_dir_all(&images_dir).unwrap();
            std::fs::File::create(images_dir.join("standalone.jpg")).unwrap();

            // Create Arrow file with sequence samples
            create_test_arrow_file_with_frame(
                &arrow_file,
                vec![("sequence_x", "1"), ("sequence_x", "2")],
                None,
                None,
                None,
                None,
            )
            .unwrap();

            let progress = indicatif::ProgressBar::hidden();
            let annotations = Some(arrow_file.clone());
            let samples = parse_annotations_from_arrow(&annotations, &images_dir, false, &progress)
                .expect("Should parse mixed structure");

            assert_eq!(samples.len(), 2, "Should have 2 sequence samples");

            // Check all are sequence samples (since we only added sequence data to Arrow)
            for sample in &samples {
                assert!(
                    sample.sequence_name().is_some(),
                    "All samples should have sequence name"
                );
                assert!(
                    sample.frame_number().is_some(),
                    "All samples should have frame number"
                );
            }

            println!("✓ Mixed structure test passed (sequence samples only)");

            std::fs::remove_dir_all(&test_dir).ok();
        }

        #[test]
        fn test_parse_annotations_inconsistent_groups_fails() {
            // Test that parsing fails when same image has different group values across
            // rows
            let test_dir = std::env::temp_dir().join("arrow_test_inconsistent_groups");
            let arrow_file = test_dir.join("annotations.arrow");
            let images_dir = test_dir.join("images");

            // Create Arrow file with INCONSISTENT groups for same image
            // image1.jpg appears twice with different group values (train vs val)
            create_test_arrow_file(
                &arrow_file,
                vec!["image1.jpg", "image1.jpg"],
                Some(vec![Some("train"), Some("val")]), // INCONSISTENT!
                Some(vec![Some("cat"), Some("dog")]),
                Some(vec![
                    Some((10.0, 10.0, 20.0, 20.0)),
                    Some((30.0, 30.0, 40.0, 40.0)),
                ]),
                None,
            )
            .unwrap();

            create_test_images_dir(&images_dir, vec!["image1.jpg"]).unwrap();

            let progress = indicatif::ProgressBar::hidden();
            let result =
                parse_annotations_from_arrow(&Some(arrow_file), &images_dir, true, &progress);
            assert!(result.is_err(), "Should fail on inconsistent groups");
            let err_msg = result.unwrap_err().to_string();
            assert!(
                err_msg.contains("Inconsistent group"),
                "Error message should mention inconsistent group: {}",
                err_msg
            );
            assert!(
                err_msg.contains("image1"),
                "Error message should mention image name: {}",
                err_msg
            );

            // Cleanup
            std::fs::remove_dir_all(&test_dir).ok();
        }

        #[test]
        fn parse_annotations_without_groups_ignores_group_column() {
            let test_dir = tempfile::tempdir().unwrap();
            let arrow_file = test_dir.path().join("annotations.arrow");
            let images_dir = test_dir.path().join("images");
            create_test_arrow_file(
                &arrow_file,
                vec!["image1.jpg", "image1.jpg"],
                Some(vec![Some("train"), Some("val")]),
                Some(vec![Some("cat"), Some("dog")]),
                Some(vec![
                    Some((10.0, 10.0, 20.0, 20.0)),
                    Some((30.0, 30.0, 40.0, 40.0)),
                ]),
                None,
            )
            .unwrap();
            create_test_images_dir(&images_dir, vec!["image1.jpg"]).unwrap();

            let progress = indicatif::ProgressBar::hidden();
            let samples =
                parse_arrow_samples(&Some(arrow_file), &images_dir, true, false, &progress)
                    .unwrap();
            assert_eq!(samples.len(), 1);
            assert!(samples[0].group.is_none());
            assert_eq!(samples[0].annotations.len(), 2);
            assert!(samples[0].annotations.iter().all(|a| a.group().is_none()));
        }

        #[test]
        fn score_collapse_warning_counts_uploaded_annotations_with_differing_scores() {
            use edgefirst_client::{Annotation, Box2d, Box3d, MaskData, Polygon, Sample};

            let annotation = |box2d: Option<f32>, box3d: Option<f32>, polygon: Option<f32>| {
                let mut a = Annotation::new();
                a.set_box2d(Some(Box2d::new(0.1, 0.1, 0.2, 0.2)));
                a.set_box2d_score(box2d);
                a.set_box3d(Some(Box3d::new(0.0, 0.0, 0.0, 1.0, 1.0, 1.0)));
                a.set_box3d_score(box3d);
                a.set_polygon(Some(Polygon::new(vec![vec![
                    (0.1, 0.1),
                    (0.3, 0.1),
                    (0.3, 0.3),
                ]])));
                a.set_polygon_score(polygon);
                a
            };
            let samples_of = |annotations: Vec<Annotation>| {
                let mut sample = Sample::new();
                sample.annotations = annotations;
                vec![sample]
            };

            let differing = samples_of(vec![
                annotation(Some(0.9), Some(0.9), None),
                annotation(Some(0.5), Some(0.7), None),
                annotation(None, Some(0.3), None),
                annotation(Some(0.4), None, Some(0.6)),
            ]);
            let warning = score_collapse_warning(&differing).expect("warning");
            assert!(warning.starts_with("⚠ 2 annotations"), "{warning}");

            let agreeing = samples_of(vec![
                annotation(Some(0.9), Some(0.9), None),
                annotation(None, Some(0.3), None),
            ]);
            assert_eq!(score_collapse_warning(&agreeing), None);

            let mut masked = annotation(Some(0.25), None, None);
            masked.set_mask(Some(MaskData::encode(&[0, 1, 1, 0], 2, 2, 1).unwrap()));
            masked.set_mask_score(Some(0.75));
            let mut masked = samples_of(vec![masked]);
            assert!(score_collapse_warning(&masked).is_some());
            edgefirst_client::masks_to_polygons(&mut masked);
            assert_eq!(score_collapse_warning(&masked), None);
        }

        #[test]
        fn arrow_group_warning_only_when_column_has_values() {
            let test_dir = tempfile::tempdir().unwrap();
            let read = |name: &str, groups: Option<Vec<Option<&str>>>| {
                let path = test_dir.path().join(name);
                create_test_arrow_file(
                    &path,
                    vec!["image1.jpg", "image2.jpg"],
                    groups,
                    Some(vec![Some("cat"), Some("dog")]),
                    None,
                    None,
                )
                .unwrap();
                edgefirst_client::format::read_dataset_dataframe(&path)
                    .unwrap()
                    .0
            };

            let warning =
                arrow_group_warning(&read("grouped.arrow", Some(vec![Some("train"), None])))
                    .expect("warning");
            assert!(warning.contains("`group` column"), "{warning}");
            assert!(warning.contains("--group"), "{warning}");
            assert!(arrow_group_warning(&read("empty.arrow", Some(vec![None, None]))).is_none());
            assert!(arrow_group_warning(&read("none.arrow", None)).is_none());
        }

        #[test]
        fn test_parse_annotations_consistent_groups_succeeds() {
            // Test that parsing succeeds when same image has consistent group values
            let test_dir = std::env::temp_dir().join("arrow_test_consistent_groups");
            let arrow_file = test_dir.join("annotations.arrow");
            let images_dir = test_dir.join("images");

            // Create Arrow file with CONSISTENT groups for same image
            create_test_arrow_file(
                &arrow_file,
                vec!["image1.jpg", "image1.jpg", "image2.jpg"],
                Some(vec![Some("train"), Some("train"), Some("val")]), // CONSISTENT
                Some(vec![Some("cat"), Some("dog"), Some("bird")]),
                Some(vec![
                    Some((10.0, 10.0, 20.0, 20.0)),
                    Some((30.0, 30.0, 40.0, 40.0)),
                    Some((5.0, 5.0, 10.0, 10.0)),
                ]),
                None,
            )
            .unwrap();

            create_test_images_dir(&images_dir, vec!["image1.jpg", "image2.jpg"]).unwrap();

            let progress = indicatif::ProgressBar::hidden();
            let result =
                parse_annotations_from_arrow(&Some(arrow_file), &images_dir, true, &progress);
            assert!(result.is_ok(), "Should succeed with consistent groups");
            let samples = result.unwrap();
            assert_eq!(samples.len(), 2);

            // Verify groups are correct
            let image1 = samples
                .iter()
                .find(|s| s.image_name.as_deref() == Some("image1.jpg"))
                .unwrap();
            assert_eq!(image1.group(), Some(&"train".to_string()));
            assert_eq!(image1.annotations.len(), 2);

            let image2 = samples
                .iter()
                .find(|s| s.image_name.as_deref() == Some("image2.jpg"))
                .unwrap();
            assert_eq!(image2.group(), Some(&"val".to_string()));
            assert_eq!(image2.annotations.len(), 1);

            // Cleanup
            std::fs::remove_dir_all(&test_dir).ok();
        }

        #[test]
        fn test_parse_annotations_inconsistent_null_vs_value_fails() {
            // Test that parsing fails when same image has null group and non-null group
            let test_dir = std::env::temp_dir().join("arrow_test_null_inconsistent");
            let arrow_file = test_dir.join("annotations.arrow");
            let images_dir = test_dir.join("images");

            // Create Arrow file with null and non-null groups for same image
            create_test_arrow_file(
                &arrow_file,
                vec!["image1.jpg", "image1.jpg"],
                Some(vec![Some("train"), None]), // INCONSISTENT (value vs null)!
                Some(vec![Some("cat"), Some("dog")]),
                Some(vec![
                    Some((10.0, 10.0, 20.0, 20.0)),
                    Some((30.0, 30.0, 40.0, 40.0)),
                ]),
                None,
            )
            .unwrap();

            create_test_images_dir(&images_dir, vec!["image1.jpg"]).unwrap();

            let progress = indicatif::ProgressBar::hidden();
            let result =
                parse_annotations_from_arrow(&Some(arrow_file), &images_dir, true, &progress);
            assert!(
                result.is_err(),
                "Should fail when group is null on some rows but not others"
            );
            let err_msg = result.unwrap_err().to_string();
            assert!(
                err_msg.contains("Inconsistent group"),
                "Error message should mention inconsistent group: {}",
                err_msg
            );

            // Cleanup
            std::fs::remove_dir_all(&test_dir).ok();
        }

        #[test]
        fn test_parse_annotations_all_null_groups_succeeds() {
            // Test that parsing succeeds when all rows for same image have null group
            let test_dir = std::env::temp_dir().join("arrow_test_all_null_groups");
            let arrow_file = test_dir.join("annotations.arrow");
            let images_dir = test_dir.join("images");

            // Create Arrow file with all null groups for same image (consistent)
            create_test_arrow_file(
                &arrow_file,
                vec!["image1.jpg", "image1.jpg"],
                Some(vec![None, None]), // CONSISTENT (both null)
                Some(vec![Some("cat"), Some("dog")]),
                Some(vec![
                    Some((10.0, 10.0, 20.0, 20.0)),
                    Some((30.0, 30.0, 40.0, 40.0)),
                ]),
                None,
            )
            .unwrap();

            create_test_images_dir(&images_dir, vec!["image1.jpg"]).unwrap();

            let progress = indicatif::ProgressBar::hidden();
            let result =
                parse_annotations_from_arrow(&Some(arrow_file), &images_dir, true, &progress);
            assert!(result.is_ok(), "Should succeed when all groups are null");
            let samples = result.unwrap();
            assert_eq!(samples.len(), 1);
            assert_eq!(samples[0].group(), None);
            assert_eq!(samples[0].annotations.len(), 2);

            // Cleanup
            std::fs::remove_dir_all(&test_dir).ok();
        }

        #[test]
        fn test_migrate_parquet_output_writes_valid_parquet() {
            // Regression test: migrate's write path used to be unconditionally
            // Arrow IPC, with default output = input path, so a foreign
            // metadata-less .parquet file got overwritten in place with raw
            // IPC bytes under a .parquet name. The write must dispatch on the
            // output extension the same way coco-to-arrow does.
            let test_dir = std::env::temp_dir().join("migrate_test_parquet_output");
            std::fs::create_dir_all(&test_dir).unwrap();
            let parquet_path = test_dir.join("dataset.parquet");

            // A minimal, metadata-less Parquet dataset file (no
            // schema_version), like an externally-produced Parquet
            // annotation file that has never been through this SDK.
            let mut df = DataFrame::new_infer_height(vec![
                Series::new("name".into(), vec!["sample1"]).into_column(),
                Series::new("frame".into(), vec!["0"]).into_column(),
            ])
            .unwrap();
            {
                let mut file = std::fs::File::create(&parquet_path).unwrap();
                ParquetWriter::new(&mut file).finish(&mut df).unwrap();
            }

            // Migrate in place (no --output supplied).
            handle_migrate(parquet_path.clone(), None).unwrap();

            // The result must still be readable as Parquet, not raw Arrow IPC
            // bytes written under a .parquet name.
            let (migrated_df, metadata) =
                edgefirst_client::format::read_dataset_dataframe(&parquet_path).unwrap();
            assert_eq!(migrated_df.height(), 1);
            assert_eq!(
                metadata.get("schema_version").map(String::as_str),
                Some(edgefirst_client::coco::SCHEMA_VERSION)
            );

            std::fs::remove_dir_all(&test_dir).ok();
        }

        #[test]
        fn parse_annotations_from_arrow_reads_optional_annotation_columns() {
            use edgefirst_client::{Annotation, Box2d, Sample, samples_dataframe};

            let temp = tempfile::TempDir::new().unwrap();
            let images = temp.path().join("images");
            std::fs::create_dir_all(&images).unwrap();
            std::fs::write(images.join("img.jpg"), b"\xFF\xD8\xFF\xD9").unwrap();

            let mut ann = Annotation::new();
            ann.set_name(Some("img".into()));
            ann.set_label(Some("car".into()));
            ann.set_label_index(Some(4));
            ann.set_box2d(Some(Box2d::new(0.1, 0.1, 0.2, 0.2)));
            ann.set_truncation(Some(1));
            ann.set_occlusion(Some(2));
            ann.set_ignore(Some(true));
            ann.set_exclude(Some(true));
            ann.set_box2d_score(Some(0.5));
            let sample = Sample {
                image_name: Some("img.jpg".into()),
                width: Some(100),
                height: Some(100),
                date: Some(chrono::DateTime::from_timestamp_nanos(
                    1_785_637_518_051_835_416,
                )),
                annotations: vec![ann],
                ..Default::default()
            };
            let mut df = samples_dataframe(&[sample]).unwrap();
            let arrow = temp.path().join("ds.arrow");
            edgefirst_client::coco::write_dataset(&mut df, &arrow, Default::default()).unwrap();

            let pb = indicatif::ProgressBar::hidden();
            let samples = parse_annotations_from_arrow(&Some(arrow), &images, true, &pb).unwrap();
            assert_eq!(samples.len(), 1);
            let parsed = &samples[0].annotations[0];
            assert_eq!(parsed.truncation(), Some(1));
            assert_eq!(parsed.occlusion(), Some(2));
            assert_eq!(parsed.ignore(), Some(true));
            assert_eq!(parsed.exclude(), Some(true));
            assert_eq!(parsed.box2d_score(), Some(0.5));
            assert_eq!(
                serde_json::to_value(&samples[0]).unwrap()["date"],
                "2026-08-02T02:25:18.051835416Z"
            );

            // Legacy 2026.04 file: iscrowd only, as UInt32.
            let legacy = temp.path().join("legacy.arrow");
            let mut ldf = df.clone();
            let _ = ldf.drop_in_place("ignore");
            let _ = ldf.drop_in_place("iscrowd");
            ldf.with_column(Series::new("iscrowd".into(), [1u32]).into())
                .unwrap();
            edgefirst_client::coco::write_dataset(&mut ldf, &legacy, Default::default()).unwrap();
            let samples = parse_annotations_from_arrow(&Some(legacy), &images, true, &pb).unwrap();
            assert_eq!(samples[0].annotations[0].ignore(), Some(true));
        }

        #[test]
        fn parse_annotations_from_arrow_reads_tracking_id_column() {
            use edgefirst_client::{Annotation, Box2d, Sample, samples_dataframe};

            let temp = tempfile::TempDir::new().unwrap();
            let images = temp.path().join("images");
            std::fs::create_dir_all(&images).unwrap();
            std::fs::write(images.join("img.jpg"), b"\xFF\xD8\xFF\xD9").unwrap();

            let annotation = |label: &str, object_id: Option<&str>, tracking_id: Option<&str>| {
                let mut ann = Annotation::new();
                ann.set_name(Some("img".into()));
                ann.set_label(Some(label.into()));
                ann.set_box2d(Some(Box2d::new(0.1, 0.1, 0.2, 0.2)));
                ann.set_object_id(object_id.map(String::from));
                ann.set_tracking_id(tracking_id.map(String::from));
                ann
            };
            let sample = |annotations| Sample {
                image_name: Some("img.jpg".into()),
                width: Some(100),
                height: Some(100),
                annotations,
                ..Default::default()
            };
            let pb = indicatif::ProgressBar::hidden();

            let mut df = samples_dataframe(&[sample(vec![
                annotation("car", Some("obj-1"), Some("track-1")),
                annotation("person", None, None),
            ])])
            .unwrap();
            let arrow = temp.path().join("tracked.arrow");
            edgefirst_client::coco::write_dataset(&mut df, &arrow, Default::default()).unwrap();
            let samples = parse_annotations_from_arrow(&Some(arrow), &images, true, &pb).unwrap();
            let parsed = &samples[0].annotations;
            assert_eq!(parsed.len(), 2);
            let car = parsed
                .iter()
                .find(|a| a.label().map(String::as_str) == Some("car"))
                .unwrap();
            assert_eq!(car.tracking_id().map(String::as_str), Some("track-1"));
            assert_eq!(car.object_id().map(String::as_str), Some("obj-1"));
            let person = parsed
                .iter()
                .find(|a| a.label().map(String::as_str) == Some("person"))
                .unwrap();
            assert_eq!(person.tracking_id(), None);
            assert_eq!(person.object_id(), None);

            let mut df = samples_dataframe(&[sample(vec![annotation(
                "car",
                Some("obj-1"),
                Some("track-1"),
            )])])
            .unwrap();
            df.with_column(polars::prelude::Column::new("tracking_id".into(), [""]))
                .unwrap();
            let arrow = temp.path().join("empty-tracking-id.arrow");
            edgefirst_client::coco::write_dataset(&mut df, &arrow, Default::default()).unwrap();
            let samples = parse_annotations_from_arrow(&Some(arrow), &images, true, &pb).unwrap();
            assert_eq!(samples[0].annotations[0].tracking_id(), None);

            let mut df =
                samples_dataframe(&[sample(vec![annotation("car", Some("obj-1"), None)])]).unwrap();
            assert!(df.column("tracking_id").is_err());
            let arrow = temp.path().join("untracked.arrow");
            edgefirst_client::coco::write_dataset(&mut df, &arrow, Default::default()).unwrap();
            let samples = parse_annotations_from_arrow(&Some(arrow), &images, true, &pb).unwrap();
            assert_eq!(samples[0].annotations[0].tracking_id(), None);
            assert_eq!(
                samples[0].annotations[0].object_id().map(String::as_str),
                Some("obj-1")
            );
        }

        #[test]
        fn unstored_column_warnings_name_the_columns_present() {
            let none = polars::df!("name" => ["a"]).unwrap();
            assert!(unstored_column_warnings(&none).is_empty());

            let attributes = polars::df!(
                "name" => ["a"],
                "occlusion" => [1u32],
                "tracking_id" => ["t1"],
            )
            .unwrap();
            assert_eq!(
                unstored_column_warnings(&attributes),
                [
                    "⚠ Studio does not store these annotation columns from upload-dataset; servers that hold them return them through samples.list. Keep the Arrow file as the source of truth: occlusion, tracking_id"
                ]
            );

            let all = polars::df!(
                "name" => ["a"],
                "truncation" => [0u32],
                "category_frequency" => ["f"],
            )
            .unwrap();
            assert_eq!(
                unstored_column_warnings(&all),
                [
                    "⚠ Studio does not store these annotation columns from upload-dataset; servers that hold them return them through samples.list. Keep the Arrow file as the source of truth: truncation",
                    "⚠ Studio does not yet store these annotation columns; keep the Arrow file as the source of truth: category_frequency",
                ]
            );
        }

        #[test]
        fn parse_annotations_from_arrow_reads_timestamp_in_any_unit_or_zone() {
            use edgefirst_client::{Sample, samples_dataframe};

            const NS: i64 = 1_785_637_518_051_835_416;
            let temp = tempfile::TempDir::new().unwrap();
            let images = temp.path().join("images");
            std::fs::create_dir_all(&images).unwrap();
            std::fs::write(images.join("img.jpg"), b"\xFF\xD8\xFF\xD9").unwrap();
            let sample = Sample {
                image_name: Some("img.jpg".into()),
                date: Some(chrono::DateTime::from_timestamp_nanos(NS)),
                ..Default::default()
            };
            let df = samples_dataframe(&[sample]).unwrap();
            let pb = indicatif::ProgressBar::hidden();

            let micros = NS / 1_000;
            let chicago = TimeZone::opt_try_new(Some("America/Chicago")).unwrap();
            let cases: [(&str, Series, i64); 4] = [
                (
                    "ns-utc",
                    Series::new("timestamp".into(), [NS])
                        .into_datetime(TimeUnit::Nanoseconds, Some(TimeZone::UTC)),
                    NS,
                ),
                (
                    "us-chicago",
                    Series::new("timestamp".into(), [micros])
                        .into_datetime(TimeUnit::Microseconds, chicago),
                    micros * 1_000,
                ),
                (
                    "ms-naive",
                    Series::new("timestamp".into(), [NS / 1_000_000])
                        .into_datetime(TimeUnit::Milliseconds, None),
                    NS / 1_000_000 * 1_000_000,
                ),
                ("int64-ns", Series::new("timestamp".into(), [NS]), NS),
            ];
            for (case, column, expected) in cases {
                let mut cdf = df.clone();
                cdf.with_column(column.into()).unwrap();
                let arrow = temp.path().join(format!("{case}.arrow"));
                edgefirst_client::coco::write_dataset(&mut cdf, &arrow, Default::default())
                    .unwrap();
                let samples =
                    parse_annotations_from_arrow(&Some(arrow), &images, true, &pb).unwrap();
                assert_eq!(
                    samples[0].date.and_then(|d| d.timestamp_nanos_opt()),
                    Some(expected),
                    "{case}"
                );
            }

            let mut bad = df.clone();
            bad.with_column(Series::new("timestamp".into(), ["2026-08-02"]).into())
                .unwrap();
            let arrow = temp.path().join("bad.arrow");
            edgefirst_client::coco::write_dataset(&mut bad, &arrow, Default::default()).unwrap();
            let err = parse_annotations_from_arrow(&Some(arrow), &images, true, &pb).unwrap_err();
            assert!(err.to_string().contains("timestamp"), "{err}");
        }

        #[test]
        fn parse_annotations_from_arrow_reads_mask_column() {
            use edgefirst_client::{Annotation, Box2d, MaskData, Sample, samples_dataframe};

            let temp = tempfile::TempDir::new().unwrap();
            let images = temp.path().join("images");
            std::fs::create_dir_all(&images).unwrap();
            std::fs::write(images.join("map.jpg"), b"\xFF\xD8\xFF\xD9").unwrap();
            std::fs::write(images.join("inst.jpg"), b"\xFF\xD8\xFF\xD9").unwrap();

            let label_map = MaskData::encode(&[0, 1, 2, 3], 2, 2, 8).unwrap();
            let mut map_ann = Annotation::new();
            map_ann.set_name(Some("map".into()));
            map_ann.set_mask(Some(label_map.clone()));

            let instance_mask = MaskData::encode(&[1, 1, 1, 1], 2, 2, 1).unwrap();
            let mut inst_ann = Annotation::new();
            inst_ann.set_name(Some("inst".into()));
            inst_ann.set_label(Some("car".into()));
            inst_ann.set_box2d(Some(Box2d::new(0.1, 0.1, 0.2, 0.2)));
            inst_ann.set_mask(Some(instance_mask.clone()));

            let sample = |name: &str, ann: Annotation| Sample {
                image_name: Some(format!("{name}.jpg")),
                width: Some(2),
                height: Some(2),
                annotations: vec![ann],
                ..Default::default()
            };
            let mut df =
                samples_dataframe(&[sample("map", map_ann), sample("inst", inst_ann)]).unwrap();
            let arrow = temp.path().join("ds.arrow");
            edgefirst_client::coco::write_dataset(&mut df, &arrow, Default::default()).unwrap();

            let pb = indicatif::ProgressBar::hidden();
            let samples = parse_annotations_from_arrow(&Some(arrow), &images, true, &pb).unwrap();
            let by_name = |stem: &str| {
                samples
                    .iter()
                    .find(|s| s.image_name.as_deref() == Some(&format!("{stem}.jpg")))
                    .unwrap_or_else(|| panic!("sample {stem} missing"))
            };

            let map = by_name("map");
            assert_eq!(map.annotations.len(), 1, "mask-only row must be kept");
            let parsed = &map.annotations[0];
            assert_eq!(parsed.label(), None);
            assert_eq!(parsed.mask().unwrap().as_bytes(), label_map.as_bytes());

            let inst = &by_name("inst").annotations[0];
            assert_eq!(inst.label().map(String::as_str), Some("car"));
            assert!(inst.box2d().is_some());
            assert_eq!(inst.mask().unwrap().as_bytes(), instance_mask.as_bytes());

            // Upload: the label map is skipped and leaves no empty annotation.
            let mut samples = samples;
            let counts = edgefirst_client::masks_to_polygons(&mut samples);
            assert_eq!((counts.converted, counts.skipped), (1, 1));
            let map = samples
                .iter()
                .find(|s| s.image_name.as_deref() == Some("map.jpg"))
                .unwrap();
            assert!(map.annotations.is_empty());
        }

        #[test]
        fn parse_annotations_from_arrow_omits_attributes_outside_u8_range() {
            use edgefirst_client::{Annotation, Box2d, Sample, samples_dataframe};

            let temp = tempfile::TempDir::new().unwrap();
            let images = temp.path().join("images");
            std::fs::create_dir_all(&images).unwrap();
            std::fs::write(images.join("img.jpg"), b"\xFF\xD8\xFF\xD9").unwrap();

            let mut ann = Annotation::new();
            ann.set_name(Some("img".into()));
            ann.set_label(Some("car".into()));
            ann.set_box2d(Some(Box2d::new(0.1, 0.1, 0.2, 0.2)));
            ann.set_truncation(Some(1));
            ann.set_occlusion(Some(2));
            let sample = Sample {
                image_name: Some("img.jpg".into()),
                width: Some(100),
                height: Some(100),
                annotations: vec![ann],
                ..Default::default()
            };
            let mut df = samples_dataframe(&[sample]).unwrap();
            // A UInt32 column can hold values the u8 attribute cannot; 256
            // must not wrap to 0.
            df.with_column(Column::new("truncation".into(), &[256u32]))
                .unwrap();
            let arrow = temp.path().join("ds.arrow");
            edgefirst_client::coco::write_dataset(&mut df, &arrow, Default::default()).unwrap();

            let pb = indicatif::ProgressBar::hidden();
            let samples = parse_annotations_from_arrow(&Some(arrow), &images, true, &pb).unwrap();
            let parsed = &samples[0].annotations[0];
            assert_eq!(parsed.truncation(), None);
            assert_eq!(parsed.occlusion(), Some(2));
        }

        #[test]
        fn parse_location_from_dataframe_reads_pose_as_roll_pitch_yaw() {
            let pose = Series::new("".into(), [10.0f32, -5.0, 90.0]);
            let location = Series::new("".into(), [45.5f32, -73.5]);
            let df = DataFrame::new(
                1,
                vec![
                    Series::new("pose".into(), [pose]).into(),
                    Series::new("location".into(), [location]).into(),
                ],
            )
            .unwrap();

            let parsed = parse_location_from_dataframe(&df, 0).expect("location");
            let imu = parsed.imu.expect("imu");
            assert!((imu.roll - 10.0).abs() < 1e-6);
            assert!((imu.pitch + 5.0).abs() < 1e-6);
            assert!((imu.yaw - 90.0).abs() < 1e-6);
            let gps = parsed.gps.expect("gps");
            assert!((gps.lat - 45.5).abs() < 1e-4);
            assert!((gps.lon + 73.5).abs() < 1e-4);
        }
    }

    mod group_commands {
        use super::super::*;
        use base64::Engine;
        use serde_json::json;
        use wiremock::{
            Mock, MockServer, ResponseTemplate,
            matchers::{body_partial_json, method, path},
        };

        /// Parses the command line on a thread with an 8 MiB stack, the size
        /// of a main thread's stack on Linux.
        fn parse(args: &[&str]) -> Result<Args, clap::Error> {
            let mut full = vec!["edgefirst-client".to_owned()];
            full.extend(args.iter().map(|a| (*a).to_owned()));
            std::thread::Builder::new()
                .stack_size(8 << 20)
                .spawn(move || Args::try_parse_from(full))
                .unwrap()
                .join()
                .unwrap()
        }

        #[test]
        fn parse_split_target_accepts_name_eq_pct() {
            let target = parse_split_target("val=20.5").unwrap();
            assert_eq!(target.name, "val");
            assert_eq!(target.percent, 20.5);
            assert_eq!(parse_split_target("a=0").unwrap().percent, 0.0);
            assert_eq!(parse_split_target("a=100").unwrap().percent, 100.0);
            let whole = parse_split_target(" train ").unwrap();
            assert_eq!(whole.name, "train");
            assert_eq!(whole.percent, 100.0);
        }

        #[test]
        fn split_groups_rejects_bad_targets() {
            for bad in [
                "",
                "  ",
                "=10",
                "train=",
                "train=101",
                "train=-1",
                "train=abc",
                "train=NaN",
            ] {
                assert!(parse_split_target(bad).is_err(), "{bad} should fail");
            }
            let dup = [
                parse_split_target("a=10").unwrap(),
                parse_split_target("a=20").unwrap(),
            ];
            assert!(validate_targets(&dup).is_err());
            assert!(validate_targets(&dup[..1]).is_ok());
        }

        #[test]
        fn validate_targets_rejects_excess_and_all_zero_sums() {
            let t = |specs: &[&str]| -> Vec<SplitTarget> {
                specs
                    .iter()
                    .map(|s| parse_split_target(s).unwrap())
                    .collect()
            };
            let err = validate_targets(&t(&["train=80", "val=30"])).unwrap_err();
            assert!(matches!(&err, Error::InvalidParameters(m) if m.contains("exceeds 100")));
            let err = validate_targets(&t(&["train=0", "val=0"])).unwrap_err();
            assert!(matches!(&err, Error::InvalidParameters(m) if m.contains("all be zero")));
            assert!(validate_targets(&t(&["train=70", "val=20", "test=10"])).is_ok());
            assert!(validate_targets(&t(&["a=33.3", "b=33.3", "c=33.4"])).is_ok());
        }

        #[test]
        fn split_report_labels_missing_group_by_run_kind() {
            let report: SplitReport = serde_json::from_value(json!({
                "seed": "abc", "scope": "ungrouped",
                "groups": [
                    {"id": null, "name": "train", "created": false, "target_percent": 100.0,
                     "achieved_percent": 0.0, "images": 0, "sequences": 0}
                ],
                "ungrouped": 0, "skipped_mixed_sequences": 0
            }))
            .unwrap();
            assert!(format_split_report(&report, false).contains("(not created)"));
            assert!(!format_split_report(&report, true).contains("(not created)"));
        }

        #[test]
        fn split_groups_tag_conflicts_with_dry_run() {
            let base = ["split-groups", "ds-1", "--group", "a=1"];
            assert!(parse(&[&base[..], &["--dry-run", "--tag", "v1"]].concat()).is_err());
            assert!(parse(&[&base[..], &["--tag", "v1"]].concat()).is_ok());
            assert!(parse(&[&base[..], &["--dry-run"]].concat()).is_ok());
        }

        #[test]
        fn split_groups_from_conflicts_with_all() {
            let base = ["split-groups", "ds-1", "--group", "a=1"];
            assert!(parse(&[&base[..], &["--from", "x", "--all"]].concat()).is_err());
            assert!(parse(&[&base[..], &["--from", "x,y", "--no-ungrouped"]].concat()).is_ok());
            assert!(parse(&[&base[..], &["--no-ungrouped"]].concat()).is_err());
        }

        #[test]
        fn set_group_requires_group_or_none_and_a_selection() {
            assert!(parse(&["set-group", "ds-1", "train", "--samples", "s-1", "s-2"]).is_ok());
            assert!(parse(&["set-group", "ds-1", "--none", "--sequences", "u1"]).is_ok());
            assert!(parse(&["set-group", "ds-1", "--samples", "s-1"]).is_err());
            assert!(parse(&["set-group", "ds-1", "train", "--none", "--samples", "s-1"]).is_err());
            assert!(parse(&["set-group", "ds-1", "train"]).is_err());
            assert!(
                parse(&[
                    "set-group",
                    "ds-1",
                    "train",
                    "--samples",
                    "s-1",
                    "--from-file",
                    "f"
                ])
                .is_err()
            );
        }

        #[test]
        fn split_report_marks_missing_and_created_groups() {
            let report: SplitReport = serde_json::from_value(json!({
                "seed": "abc", "scope": "ungrouped",
                "groups": [
                    {"id": null, "name": "train", "created": false, "target_percent": 70.0,
                     "achieved_percent": 0.0, "images": 0, "sequences": 0},
                    {"id": 5, "name": "val", "created": true, "target_percent": 20.0,
                     "achieved_percent": 66.7, "images": 4, "sequences": 2},
                    {"id": 6, "name": "test", "created": false, "target_percent": 10.0,
                     "achieved_percent": 33.3, "images": 2, "sequences": 1}
                ],
                "ungrouped": 3, "skipped_mixed_sequences": 2
            }))
            .unwrap();
            let text = format_split_report(&report, true);
            assert!(text.starts_with("Dry run: "));
            assert!(text.contains("seed: abc"));
            let lines: Vec<&str> = text.lines().collect();
            assert!(lines[2].contains(" - ") && lines[2].ends_with("(new)"));
            assert!(lines[3].ends_with("(created)"));
            assert!(!lines[4].contains('('));
        }

        #[test]
        fn group_summary_lists_group_ids() {
            let summary: GroupSummary = serde_json::from_value(json!({
                "total": 12, "ungrouped": 2, "mixed_sequences": 1,
                "groups": [
                    {"id": 7, "name": "train", "images": 8, "sequences": 3},
                    {"id": 1042, "name": "val", "images": 2, "sequences": 1}
                ]
            }))
            .unwrap();
            let text = format_group_summary(&summary);
            let lines: Vec<&str> = text.lines().collect();
            let columns = |line: &str| {
                line.split_whitespace()
                    .map(str::to_owned)
                    .collect::<Vec<_>>()
            };
            assert_eq!(columns(lines[0]), ["ID", "GROUP", "IMAGES", "SEQUENCES"]);
            assert_eq!(columns(lines[1]), ["7", "train", "8", "3"]);
            assert_eq!(columns(lines[2]), ["1042", "val", "2", "1"]);
            assert_eq!(columns(lines[3]), ["ungrouped", "2"]);
            assert_eq!(columns(lines[4]), ["total", "12"]);
            let name_column = lines[0].find("GROUP");
            for (line, name) in lines[1..5]
                .iter()
                .zip(["train", "val", "ungrouped", "total"])
            {
                assert_eq!(line.find(name), name_column, "{line}");
            }
            assert_eq!(lines[5], "Sequences spanning several groups: 1");
        }

        #[tokio::test]
        async fn upload_dataset_rejects_invalid_group_targets_before_upload() {
            let server = MockServer::start().await;
            let client = client_for(&server.uri());
            for targets in [["train=70", "train=30"], ["train=80", "val=30"]] {
                let targets = targets
                    .iter()
                    .map(|t| parse_split_target(t).unwrap())
                    .collect();
                let err = handle_upload_dataset(
                    &client,
                    "ds-1".into(),
                    None,
                    None,
                    Some("imgs".into()),
                    targets,
                    None,
                )
                .await
                .unwrap_err();
                assert!(matches!(&err, Error::InvalidParameters(_)), "{err}");
            }
            assert!(server.received_requests().await.unwrap().is_empty());
        }

        #[tokio::test]
        async fn upload_dataset_without_group_skips_split_validation() {
            let server = MockServer::start().await;
            let client = client_for(&server.uri());
            let err = handle_upload_dataset(&client, "ds-1".into(), None, None, None, vec![], None)
                .await
                .unwrap_err();
            assert!(
                matches!(&err, Error::InvalidParameters(m) if m.contains("--annotations or --images")),
                "{err}"
            );
            assert!(server.received_requests().await.unwrap().is_empty());
        }

        fn fake_jwt() -> String {
            let b64 = |b: &[u8]| base64::engine::general_purpose::STANDARD_NO_PAD.encode(b);
            format!(
                "{}.{}.{}",
                b64(b"{\"alg\":\"none\",\"typ\":\"JWT\"}"),
                b64(b"{\"server\":\"test\",\"exp\":2000000000}"),
                b64(b"signature")
            )
        }

        fn client_for(url: &str) -> Client {
            Client::new()
                .unwrap()
                .with_memory_storage()
                .with_token(&fake_jwt())
                .unwrap()
                .with_url(url)
                .unwrap()
        }

        fn rpc_result(result: serde_json::Value) -> serde_json::Value {
            json!({"jsonrpc": "2.0", "id": "0", "result": result})
        }

        fn split_args(tag: Option<&str>) -> SplitGroupsArgs {
            SplitGroupsArgs {
                targets: vec![parse_split_target("train=100").unwrap()],
                from: vec![],
                no_ungrouped: false,
                all: false,
                seed: None,
                dry_run: false,
                tag: tag.map(str::to_owned),
            }
        }

        async fn requests_for(server: &MockServer, rpc_method: &str) -> Vec<serde_json::Value> {
            server
                .received_requests()
                .await
                .unwrap()
                .iter()
                .map(|r| serde_json::from_slice::<serde_json::Value>(&r.body).unwrap())
                .filter(|b| b["method"] == rpc_method)
                .collect()
        }

        #[tokio::test]
        async fn split_groups_tag_not_created_on_failure() {
            let server = MockServer::start().await;
            Mock::given(method("POST"))
                .and(path("/api"))
                .and(body_partial_json(json!({"method": "groups.split"})))
                .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                    "jsonrpc": "2.0", "id": "0",
                    "error": {"code": 101, "message": "no samples to split: empty scope"}
                })))
                .mount(&server)
                .await;

            let client = client_for(&server.uri());
            let result = handle_split_groups(&client, "ds-1".into(), split_args(Some("v1"))).await;

            assert!(result.is_err());
            assert_eq!(requests_for(&server, "groups.split").await.len(), 1);
            assert_eq!(requests_for(&server, "version.tag.create").await.len(), 0);
        }

        #[tokio::test]
        async fn split_groups_tag_created_after_success() {
            let server = MockServer::start().await;
            Mock::given(method("POST"))
                .and(path("/api"))
                .and(body_partial_json(json!({"method": "groups.split"})))
                .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!({
                    "seed": "abc", "scope": "ungrouped",
                    "groups": [{"id": 5, "name": "train", "created": true,
                        "target_percent": 100.0, "achieved_percent": 100.0,
                        "images": 4, "sequences": 2}],
                    "ungrouped": 0, "skipped_mixed_sequences": 0
                }))))
                .mount(&server)
                .await;
            Mock::given(method("POST"))
                .and(path("/api"))
                .and(body_partial_json(json!({"method": "version.tag.create"})))
                .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!({
                    "id": 1, "dataset_id": 1, "name": "v1", "serial": 7,
                    "created_by": "me", "created_at": "2026-01-01T00:00:00Z"
                }))))
                .mount(&server)
                .await;

            let client = client_for(&server.uri());
            handle_split_groups(&client, "ds-1".into(), split_args(Some("v1")))
                .await
                .unwrap();

            let tags = requests_for(&server, "version.tag.create").await;
            assert_eq!(tags.len(), 1);
            assert_eq!(tags[0]["params"]["name"], "v1");
        }

        #[tokio::test]
        async fn split_groups_dry_run_never_tags() {
            let server = MockServer::start().await;
            Mock::given(method("POST"))
                .and(path("/api"))
                .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!({
                    "seed": "abc", "scope": "ungrouped", "groups": [],
                    "ungrouped": 0, "skipped_mixed_sequences": 0
                }))))
                .mount(&server)
                .await;
            let mut args = split_args(Some("v1"));
            args.dry_run = true;
            let client = client_for(&server.uri());
            handle_split_groups(&client, "ds-1".into(), args)
                .await
                .unwrap();
            assert_eq!(requests_for(&server, "version.tag.create").await.len(), 0);
        }

        #[test]
        fn restore_snapshot_flag_relationships() {
            let base = ["restore-snapshot", "p-1", "ss-1"];
            let accepts = |extra: &[&str]| parse(&[&base[..], extra].concat()).is_ok();
            assert!(accepts(&[]));

            assert!(!accepts(&["--annotation-set-id", "as-1"]));
            assert!(accepts(&[
                "--dataset-id",
                "ds-1",
                "--annotation-set-id",
                "as-1"
            ]));

            assert!(accepts(&[
                "--dataset-name",
                "n",
                "--dataset-description",
                "d"
            ]));
            assert!(accepts(&[
                "--dataset-id",
                "ds-1",
                "--dataset-name",
                "",
                "--dataset-description",
                ""
            ]));

            assert!(!accepts(&["--model-session", "t-1"]));
            assert!(!accepts(&["--model-artifact", "m.onnx"]));
            assert!(accepts(&[
                "--model-session",
                "t-1",
                "--model-artifact",
                "m.onnx"
            ]));
            assert!(!accepts(&[
                "--model-session",
                "t-1",
                "--model-artifact",
                "m.onnx",
                "--autolabel",
                "person"
            ]));
            assert!(!accepts(&[
                "--model-artifact",
                "m.onnx",
                "--autolabel",
                "person"
            ]));
            assert!(!accepts(&[
                "--model-session",
                "t-1",
                "--autolabel",
                "person"
            ]));

            for empty in [
                &["--model-session", "t-1", "--model-artifact", ""][..],
                &["--autolabel", "person,"],
                &["--topics", ""],
            ] {
                assert!(!accepts(empty), "{empty:?}");
            }
            assert!(accepts(&[
                "--preferred-topic",
                "",
                "--dataset-name",
                "",
                "--dataset-description",
                ""
            ]));
            assert!(accepts(&["--fps", "0"]));
            assert!(!accepts(&["--fps", "-1"]));
        }

        #[test]
        fn restore_snapshot_maps_flags_onto_options() {
            let mut params = restore_params();
            let options = restore_options(&params).unwrap();
            assert_eq!(options, SnapshotRestoreOptions::default());

            params.preferred_topic = Some(String::new());
            params.dataset_name = Some(String::new());
            params.dataset_description = Some(String::new());
            let options = restore_options(&params).unwrap();
            assert_eq!(options, SnapshotRestoreOptions::default());

            params.autolabel = vec!["person".into()];
            params.dataset_name = Some("n".into());
            params.dataset_description = Some("d".into());
            params.topics = vec!["camera_h264".into()];
            params.preferred_topic = Some("/camera/h264".into());
            params.fps = Some(2);
            params.autodepth = true;
            let options = restore_options(&params).unwrap();
            assert_eq!(
                options,
                SnapshotRestoreOptions::new()
                    .with_destination(RestoreDestination::NewDataset {
                        name: Some("n".into()),
                        description: Some("d".into()),
                    })
                    .with_annotations(RestoreAnnotations::Coco(vec!["person".into()]))
                    .with_topics(["camera_h264"])
                    .with_preferred_topic("/camera/h264")
                    .with_fps(2)
                    .with_autodepth(true)
            );

            let mut params = restore_params();
            params.dataset_id = Some("ds-20".into());
            params.model_session = Some("t-40".into());
            params.model_artifact = Some("m.onnx".into());
            let options = restore_options(&params).unwrap();
            assert_eq!(
                options.destination,
                RestoreDestination::ExistingDataset {
                    dataset_id: DatasetID::from(0x20u64),
                    annotation_set_id: None,
                }
            );
            assert_eq!(
                options.annotations,
                RestoreAnnotations::Model {
                    session: TrainingSessionID::from(0x40u64),
                    artifact: "m.onnx".into(),
                }
            );
        }

        #[test]
        fn restore_snapshot_dataset_id_rejects_a_name_or_description() {
            let mut params = restore_params();
            params.dataset_id = Some("ds-20".into());
            params.dataset_name = Some(String::new());
            params.dataset_description = Some(String::new());
            assert_eq!(
                restore_options(&params).unwrap().destination,
                RestoreDestination::ExistingDataset {
                    dataset_id: DatasetID::from(0x20u64),
                    annotation_set_id: None,
                }
            );

            for (name, description) in [(Some("n"), None), (None, Some("d"))] {
                params.dataset_name = name.map(str::to_owned);
                params.dataset_description = description.map(str::to_owned);
                let err = restore_options(&params).unwrap_err();
                assert!(
                    matches!(&err, Error::InvalidParameters(m) if m.contains("--dataset-id")),
                    "{err:?}"
                );
            }
        }

        fn restore_params() -> RestoreSnapshotParams {
            RestoreSnapshotParams {
                project_id: "p-1".into(),
                snapshot_id: "ss-10".into(),
                topics: vec![],
                preferred_topic: None,
                fps: None,
                autolabel: vec![],
                model_session: None,
                model_artifact: None,
                autodepth: false,
                dataset_id: None,
                annotation_set_id: None,
                dataset_name: None,
                dataset_description: None,
                monitor: false,
            }
        }

        fn restore_result_body(task_id: Option<u64>) -> serde_json::Value {
            let mut result = json!({
                "id": 0x10, "description": "mcap", "dataset_name": "restored",
                "dataset_id": 0x20, "annotation_set_id": 0x30
            });
            if let Some(task_id) = task_id {
                result["task_id"] = json!(task_id);
            }
            rpc_result(result)
        }

        #[tokio::test]
        async fn restore_snapshot_forwards_destination_and_model_options() {
            let server = MockServer::start().await;
            Mock::given(method("POST"))
                .and(path("/api"))
                .and(body_partial_json(json!({"method": "snapshots.restore"})))
                .respond_with(ResponseTemplate::new(200).set_body_json(restore_result_body(None)))
                .mount(&server)
                .await;

            Mock::given(method("POST"))
                .and(path("/api"))
                .and(body_partial_json(json!({"method": "annset.list"})))
                .respond_with(ResponseTemplate::new(200).set_body_json(rpc_result(json!([{
                    "id": 0x30, "dataset_id": 0x20, "name": "annotations", "description": ""
                }]))))
                .mount(&server)
                .await;

            let client = client_for(&server.uri());
            let mut params = restore_params();
            params.topics = vec!["camera_jpeg".into()];
            params.preferred_topic = Some("/camera".into());
            params.fps = Some(5);
            params.model_session = Some("t-40".into());
            params.model_artifact = Some("m.onnx".into());
            params.dataset_id = Some("ds-20".into());
            params.annotation_set_id = Some("as-30".into());
            params.monitor = true;
            handle_restore_snapshot(&client, params).await.unwrap();

            let sent = requests_for(&server, "snapshots.restore").await;
            assert_eq!(sent.len(), 1);
            let p = &sent[0]["params"];
            assert_eq!(p["project_id"], 1);
            assert_eq!(p["snapshot_id"], 0x10);
            assert_eq!(p["enabled_topics"], json!(["camera_jpeg"]));
            assert_eq!(p["preferred_topic"], "/camera");
            assert_eq!(p["fps"], 5);
            assert_eq!(p["train_session_id"], 0x40);
            assert_eq!(p["artifact"], "m.onnx");
            assert_eq!(p["dataset_id"], 0x20);
            assert_eq!(p["annotation_set_id"], 0x30);
            assert!(p.get("dataset_name").is_none());
            assert!(p.get("agtg_pipeline").is_none());
        }

        #[tokio::test]
        async fn restore_snapshot_rejects_malformed_ids_before_any_request() {
            let server = MockServer::start().await;
            let client = client_for(&server.uri());
            let bad: [fn(&mut RestoreSnapshotParams); 4] = [
                |p| p.snapshot_id = "bogus".into(),
                |p| p.dataset_id = Some("bogus".into()),
                |p| {
                    p.dataset_id = Some("ds-1".into());
                    p.annotation_set_id = Some("bogus".into());
                },
                |p| {
                    p.model_session = Some("bogus".into());
                    p.model_artifact = Some("m.onnx".into());
                },
            ];
            for mutate in bad {
                let mut params = restore_params();
                mutate(&mut params);
                let err = handle_restore_snapshot(&client, params).await.unwrap_err();
                assert!(matches!(&err, Error::InvalidParameters(_)), "{err}");
            }
            assert!(server.received_requests().await.unwrap().is_empty());
        }

        #[test]
        fn upload_group_parses_repeated_targets() {
            let args = parse(&[
                "upload-dataset",
                "ds-1",
                "--images",
                "imgs",
                "--group",
                "train=70",
                "--group",
                "val=20",
                "--group",
                "test=10",
                "--seed",
                "abc",
            ])
            .unwrap();
            match args.cmd {
                Command::UploadDataset { groups, seed, .. } => {
                    let names: Vec<_> = groups.iter().map(|t| t.name.as_str()).collect();
                    assert_eq!(names, ["train", "val", "test"]);
                    assert_eq!(groups[1].percent, 20.0);
                    assert_eq!(seed.as_deref(), Some("abc"));
                }
                _ => panic!("expected UploadDataset"),
            }
        }

        #[test]
        fn upload_group_rejects_bad_target_seed_without_group_and_split_flag() {
            assert!(parse(&["upload-dataset", "ds-1", "--group", "train=abc"]).is_err());
            assert!(parse(&["upload-dataset", "ds-1", "--seed", "abc"]).is_err());
            assert!(parse(&["upload-dataset", "ds-1", "--split", "train=70"]).is_err());
        }

        #[cfg(feature = "polars")]
        fn upload_samples(
            sequences: usize,
            frames: usize,
            singles: usize,
        ) -> Vec<edgefirst_client::Sample> {
            use edgefirst_client::{Annotation, Sample};
            let sample = |sequence: Option<String>, image: String| {
                let mut sample = Sample::new();
                sample.sequence_name = sequence;
                sample.image_name = Some(image);
                sample.annotations = vec![Annotation::new()];
                sample
            };
            let mut samples = Vec::new();
            for s in 0..sequences {
                for f in 0..frames {
                    samples.push(sample(Some(format!("seq{s}")), format!("seq{s}_{f}.jpg")));
                }
            }
            for i in 0..singles {
                samples.push(sample(None, format!("img{i}.jpg")));
            }
            samples
        }

        #[cfg(feature = "polars")]
        fn groups_by_image(
            samples: &[edgefirst_client::Sample],
        ) -> std::collections::BTreeMap<String, Option<String>> {
            samples
                .iter()
                .map(|s| (s.image_name.clone().unwrap(), s.group.clone()))
                .collect()
        }

        #[test]
        #[cfg(feature = "polars")]
        fn assign_upload_groups_keeps_sequences_whole_and_is_reproducible() {
            let targets: Vec<SplitTarget> = ["train=70", "val=20", "test=10"]
                .iter()
                .map(|t| parse_split_target(t).unwrap())
                .collect();
            let mut samples = upload_samples(20, 10, 100);
            let outcome = assign_upload_groups(&mut samples, &targets, "abc");
            assert!(outcome.split_sequences.is_empty());
            assert!(outcome.empty_groups.is_empty());
            let tallies = outcome.tallies;

            for s in 0..20 {
                let name = format!("seq{s}");
                let groups: std::collections::BTreeSet<_> = samples
                    .iter()
                    .filter(|x| x.sequence_name.as_deref() == Some(name.as_str()))
                    .map(|x| x.group.clone())
                    .collect();
                assert_eq!(groups.len(), 1, "sequence {name} spans {groups:?}");
            }
            for sample in &samples {
                let group = sample
                    .group
                    .as_deref()
                    .expect("every sample grouped at 100%");
                assert!(
                    sample
                        .annotations
                        .iter()
                        .all(|a| a.group().map(String::as_str) == Some(group))
                );
            }
            let images: Vec<usize> = tallies.iter().map(|t| t.images).collect();
            assert_eq!(images.iter().sum::<usize>(), 300);
            assert!((180..=240).contains(&images[0]), "{images:?}");
            assert!((30..=90).contains(&images[1]), "{images:?}");
            assert!((10..=60).contains(&images[2]), "{images:?}");
            assert_eq!(tallies.iter().map(|t| t.sequences).sum::<usize>(), 20);

            let mut reordered = upload_samples(20, 10, 100);
            reordered.reverse();
            assign_upload_groups(&mut reordered, &targets, "abc");
            assert_eq!(groups_by_image(&reordered), groups_by_image(&samples));

            let differs = ["def", "ghi", "jkl"].iter().any(|seed| {
                let mut other = upload_samples(20, 10, 100);
                assign_upload_groups(&mut other, &targets, seed);
                groups_by_image(&other) != groups_by_image(&samples)
            });
            assert!(differs);
        }

        #[test]
        #[cfg(feature = "polars")]
        fn appended_sequences_warning_names_existing_sequences() {
            let samples = upload_samples(8, 2, 3);
            let existing: Vec<String> = ["seq1", "seq3", "seq4", "seq5", "seq6", "seq7", "other"]
                .iter()
                .map(|s| s.to_string())
                .collect();
            let warning = appended_sequences_warning(&existing, &samples).expect("warning");
            assert!(
                warning.contains("seq1, seq3, seq4, seq5, seq6 and 1 more"),
                "{warning}"
            );
            assert!(!warning.contains("other"), "{warning}");
            assert!(warning.contains("set-group"), "{warning}");
            assert!(appended_sequences_warning(&["other".to_owned()], &samples).is_none());
        }

        #[test]
        #[cfg(feature = "polars")]
        fn assign_upload_groups_leaves_remainder_ungrouped() {
            let targets = vec![parse_split_target("train=50").unwrap()];
            let mut samples = upload_samples(0, 0, 200);
            let tallies = assign_upload_groups(&mut samples, &targets, "abc").tallies;
            let grouped = samples.iter().filter(|s| s.group.is_some()).count();
            assert_eq!(grouped, tallies[0].images);
            assert!((80..=120).contains(&grouped), "{grouped}");
            assert!(
                samples
                    .iter()
                    .all(|s| s.group.is_none() || s.group.as_deref() == Some("train"))
            );
        }

        #[test]
        #[cfg(feature = "polars")]
        fn assign_upload_groups_puts_everything_in_a_single_bare_group() {
            let targets = vec![parse_split_target("train").unwrap()];
            let mut samples = upload_samples(2, 5, 3);
            let outcome = assign_upload_groups(&mut samples, &targets, "abc");
            assert!(samples.iter().all(|s| s.group.as_deref() == Some("train")));
            assert_eq!(outcome.tallies[0].images, 13);
            assert_eq!(outcome.tallies[0].sequences, 2);
            assert!(outcome.split_sequences.is_empty());
            assert!(outcome.empty_groups.is_empty());
            let text = format_upload_groups("abc", &outcome, samples.len());
            assert!(!text.contains('⚠'), "{text}");
        }

        #[test]
        #[cfg(feature = "polars")]
        fn assign_upload_groups_splits_within_a_sequence_when_too_few_sequences() {
            let targets: Vec<SplitTarget> = ["train=70", "val=20", "test=10"]
                .iter()
                .map(|t| parse_split_target(t).unwrap())
                .collect();
            let mut samples = upload_samples(1, 20, 0);
            let outcome = assign_upload_groups(&mut samples, &targets, "abc");
            assert_eq!(outcome.split_sequences, ["seq0"]);
            assert!(outcome.empty_groups.is_empty());
            for (tally, range) in outcome.tallies.iter().zip([10..=18, 1..=8, 1..=6]) {
                assert!(range.contains(&tally.images), "{:?}", outcome.tallies);
                assert_eq!(tally.sequences, 1);
            }
            for sample in &samples {
                let group = sample.group.as_deref();
                assert!(group.is_some());
                assert!(
                    sample
                        .annotations
                        .iter()
                        .all(|a| a.group().map(String::as_str) == group)
                );
            }
            let text = format_upload_groups("abc", &outcome, samples.len());
            assert!(text.contains("⚠") && text.contains("seq0"), "{text}");

            let mut again = upload_samples(1, 20, 0);
            assign_upload_groups(&mut again, &targets, "abc");
            assert_eq!(groups_by_image(&again), groups_by_image(&samples));
        }

        #[test]
        #[cfg(feature = "polars")]
        fn assign_upload_groups_warns_when_a_group_gets_no_samples() {
            let targets: Vec<SplitTarget> = ["train=70", "val=20", "test=10"]
                .iter()
                .map(|t| parse_split_target(t).unwrap())
                .collect();
            let mut samples = upload_samples(0, 0, 2);
            let outcome = assign_upload_groups(&mut samples, &targets, "abc");
            assert_eq!(outcome.empty_groups.len(), 1, "{:?}", outcome.tallies);
            assert!(samples.iter().all(|s| s.group.is_some()));
            let text = format_upload_groups("abc", &outcome, samples.len());
            let empty = &outcome.empty_groups[0];
            assert!(text.contains(&format!("'{empty}'")), "{text}");
        }

        fn split_mock(images: [u64; 2], ungrouped: u64) -> serde_json::Value {
            rpc_result(json!({
                "seed": "abc", "scope": "ungrouped",
                "groups": [
                    {"id": 5, "name": "train", "created": false, "target_percent": 80.0,
                     "achieved_percent": 80.0, "images": images[0], "sequences": 0},
                    {"id": 6, "name": "val", "created": false, "target_percent": 20.0,
                     "achieved_percent": 20.0, "images": images[1], "sequences": 0}
                ],
                "ungrouped": ungrouped, "skipped_mixed_sequences": 0
            }))
        }

        #[test]
        fn sample_ids_from_file_skip_blank_lines_and_crlf() {
            let ids = parse_sample_ids_file("s-1\r\n\r\n  s-2  \n\n\t\ns-a\r\n").unwrap();
            let got: Vec<String> = ids.iter().map(ToString::to_string).collect();
            assert_eq!(got, ["s-1", "s-2", "s-a"]);
        }

        #[test]
        fn sample_ids_from_empty_file_is_empty() {
            assert!(parse_sample_ids_file("").unwrap().is_empty());
            assert!(parse_sample_ids_file("\n  \r\n").unwrap().is_empty());
        }

        #[test]
        fn sample_ids_from_file_report_line_number() {
            let err = parse_sample_ids_file("s-1\n\nbogus\ns-2\n").unwrap_err();
            let msg = err.to_string();
            assert!(msg.contains("line 3"), "{msg}");
            assert!(msg.contains("bogus"), "{msg}");
        }

        #[test]
        fn sample_ids_from_args_report_offending_value() {
            let err = parse_sample_ids(&["s-1".to_owned(), "nope".to_owned()]).unwrap_err();
            assert!(err.to_string().contains("nope"));
        }

        #[tokio::test]
        async fn split_groups_tag_failure_says_split_was_applied() {
            let server = MockServer::start().await;
            Mock::given(method("POST"))
                .and(path("/api"))
                .and(body_partial_json(json!({"method": "groups.split"})))
                .respond_with(ResponseTemplate::new(200).set_body_json(split_mock([8, 2], 0)))
                .mount(&server)
                .await;
            Mock::given(method("POST"))
                .and(path("/api"))
                .and(body_partial_json(json!({"method": "version.tag.create"})))
                .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                    "jsonrpc": "2.0", "id": "0",
                    "error": {"code": 101, "message": "tag exists"}
                })))
                .mount(&server)
                .await;
            let client = client_for(&server.uri());
            let err = handle_split_groups(&client, "ds-1".into(), split_args(Some("v1")))
                .await
                .unwrap_err();
            let msg = err.to_string();
            assert!(
                matches!(&err, Error::RpcError(101, _)),
                "variant not preserved: {err:?}"
            );
            assert!(msg.contains("split was applied"), "{msg}");
            assert!(msg.contains("tag 'v1' was not created"), "{msg}");
            assert!(msg.contains("tag exists"), "{msg}");
        }
    }
}

#[cfg(test)]
mod app_launch_tests {
    use super::{parse_params, render_issues, render_parameter};
    use edgefirst_client::{App, Error, Parameter, ParameterCondition, ParameterIssue};

    fn fixture_app(name: &str) -> App {
        let path = format!(
            "{}/../edgefirst-client/tests/fixtures/apps/{name}.json",
            env!("CARGO_MANIFEST_DIR")
        );
        let text = std::fs::read_to_string(path).expect("read fixture");
        let value: serde_json::Value = serde_json::from_str(&text).expect("parse fixture");
        serde_json::from_value(value.get("result").cloned().unwrap_or(value)).expect("app")
    }

    fn issue(path: &str, message: &str) -> ParameterIssue {
        ParameterIssue {
            path: path.into(),
            message: message.into(),
        }
    }

    #[test]
    fn render_parameter_formats_conditions() {
        let app = fixture_app("fusion");
        let params = app.schema.parameters();
        let mode = params
            .iter()
            .find(|p| {
                p.path == "input.radar.module.mode"
                    && matches!(
                        &p.condition,
                        Some(ParameterCondition::Option { value: Parameter::String(v), .. })
                            if v == "DRVEGRD-171"
                    )
            })
            .expect("mode parameter");
        assert_eq!(
            render_parameter(mode),
            "input.radar.module.mode [select] (default: \"short\", options: [\"short\", \"medium\", \"long\"], when input.radar.module = \"DRVEGRD-171\")"
        );
    }

    #[test]
    fn render_parameter_formats_toggles_and_ranges() {
        let app = fixture_app("modelpack");
        let params = app.schema.parameters();
        let epochs = params
            .iter()
            .find(|p| p.path == "trainer.train.epochs")
            .expect("epochs parameter");
        let line = render_parameter(epochs);
        assert!(line.starts_with("trainer.train.epochs ["), "{line}");
        assert!(line.contains("range: "), "{line}");
    }

    #[test]
    fn render_issues_lists_one_per_line() {
        let issues = vec![
            issue("trainer.train.epochs", "900 is above the maximum 500"),
            issue("model.model_sise", "unknown parameter"),
        ];
        assert_eq!(
            render_issues(&issues),
            "trainer.train.epochs: 900 is above the maximum 500\nmodel.model_sise: unknown parameter"
        );
    }

    #[test]
    fn render_issues_names_request_fields_as_flags() {
        let issues = vec![
            issue("project_id", "a"),
            issue("trainer_type", "b"),
            issue("experiment_id", "c"),
            issue("dataset_id", "d"),
            issue("annotation_set_id", "e"),
            issue("tag_name", "f"),
            issue("train_group", "g"),
            issue("val_group", "h"),
            issue("weights_session", "i"),
            issue("weights_artifact", "j"),
            issue("trainer.train.epochs", "k"),
        ];
        assert_eq!(
            render_issues(&issues),
            "PROJECT_ID: a\n--trainer-type: b\n--experiment-id: c\n--dataset-id: d\n--annotation-set-id: e\n--tag: f\n--train-group: g\n--val-group: h\n--weights-session: i\n--weights-artifact: j\ntrainer.train.epochs: k"
        );
    }

    #[test]
    fn duplicate_param_paths_are_rejected() {
        let args = vec![
            "trainer.train.epochs=10".to_owned(),
            "trainer.train.epochs=20".to_owned(),
        ];
        match parse_params(&args) {
            Err(Error::ParameterValidation(issues)) => assert_eq!(
                issues,
                [issue("trainer.train.epochs", "is given more than once")]
            ),
            other => panic!("unexpected result: {other:?}"),
        }
    }

    #[test]
    fn malformed_params_are_reported_together() {
        let args = vec!["epochs".to_owned(), "=1".to_owned()];
        match parse_params(&args) {
            Err(Error::ParameterValidation(issues)) => assert_eq!(
                issues,
                [
                    issue("--param", "expected PATH=VALUE, got 'epochs'"),
                    issue("--param", "expected PATH=VALUE, got '=1'"),
                ]
            ),
            other => panic!("unexpected result: {other:?}"),
        }
    }

    #[test]
    fn distinct_param_paths_are_collected() {
        let args = vec!["a.b=1".to_owned(), "a.c=x".to_owned()];
        assert_eq!(parse_params(&args).unwrap().len(), 2);
    }
}
