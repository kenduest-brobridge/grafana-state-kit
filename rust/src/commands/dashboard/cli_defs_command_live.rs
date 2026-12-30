//! CLI definitions for live dashboard fetch, clone, browse, delete, and diff workflows.

use clap::{Args, ValueEnum};
use std::path::PathBuf;

use super::super::super::{DEFAULT_IMPORT_MESSAGE, DEFAULT_PAGE_SIZE};
use super::super::cli_defs_shared::{CommonCliArgs, DryRunOutputFormat};
use crate::common::DiffOutputFormat;

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum CloneFolderOutputFormat {
    Text,
    Table,
    Json,
}

/// Arguments for editing one live dashboard through an external editor.
#[derive(Debug, Clone, Args)]
pub struct EditLiveArgs {
    #[command(flatten)]
    pub common: CommonCliArgs,
    #[arg(long = "dashboard-uid", help = "Live Grafana dashboard UID to edit.")]
    pub dashboard_uid: String,
    #[arg(
        long,
        help = "Write the edited dashboard draft to this file path instead of using ./<uid>.edited.json."
    )]
    pub output: Option<PathBuf>,
    #[arg(
        long,
        default_value_t = false,
        help = "Apply the edited dashboard back to Grafana immediately instead of writing a local draft file."
    )]
    pub apply_live: bool,
    #[arg(
        long,
        default_value_t = false,
        conflicts_with = "apply_live",
        help = "After writing the local draft, automatically run the equivalent dashboard publish --dry-run preview against Grafana."
    )]
    pub publish_dry_run: bool,
    #[arg(
        long,
        default_value = DEFAULT_IMPORT_MESSAGE,
        help = "Revision message to use when --apply-live writes the edited dashboard back to Grafana."
    )]
    pub message: String,
    #[arg(
        long,
        default_value_t = false,
        help = "Acknowledge the live writeback when --apply-live is set."
    )]
    pub yes: bool,
}

/// Arguments for fetching one live dashboard into a local draft file.
#[derive(Debug, Clone, Args)]
pub struct GetArgs {
    #[command(flatten)]
    pub common: CommonCliArgs,
    #[arg(
        value_name = "UID",
        conflicts_with = "dashboard_uid",
        required_unless_present = "dashboard_uid",
        help = "Print a dashboard draft as JSON. Use --output to save it instead."
    )]
    pub uid: Option<String>,
    #[arg(
        long = "dashboard-uid",
        requires = "output",
        help = "Existing file workflow. Specify the UID and --output."
    )]
    pub dashboard_uid: Option<String>,
    #[arg(
        long,
        conflicts_with = "output",
        help = "Print only the UID and management source as JSON (api-managed, git-sync-managed, file-provisioned, or managed-unknown)."
    )]
    pub ownership: bool,
    #[arg(
        long,
        help = "Write the draft to a new file without overwriting an existing one."
    )]
    pub output: Option<PathBuf>,
}

/// Arguments for cloning one live dashboard into a local draft file.
#[derive(Debug, Clone, Args)]
pub struct CloneLiveArgs {
    #[command(flatten)]
    pub common: CommonCliArgs,
    #[arg(long = "source-uid", help = "Live Grafana dashboard UID to clone.")]
    pub source_uid: String,
    #[arg(long, help = "Write the cloned dashboard draft to this file path.")]
    pub output: PathBuf,
    #[arg(
        long,
        help = "Override the cloned dashboard title. Defaults to the source title."
    )]
    pub name: Option<String>,
    #[arg(
        long,
        help = "Override the cloned dashboard UID. Defaults to the source UID."
    )]
    pub uid: Option<String>,
    #[arg(
        long = "folder-uid",
        help = "Override the cloned dashboard folder UID in the preserved Grafana metadata."
    )]
    pub folder_uid: Option<String>,
}

/// Arguments for cloning dashboards from one live folder into another.
#[derive(Debug, Clone, Args)]
pub struct CloneFolderArgs {
    #[command(flatten)]
    pub common: CommonCliArgs,
    #[arg(
        long,
        default_value_t = DEFAULT_PAGE_SIZE,
        help = "Dashboard search page size used to resolve source folder dashboards."
    )]
    pub page_size: usize,
    #[arg(
        long = "source-folder-uid",
        conflicts_with = "source_path",
        help = "Source Grafana folder UID to duplicate dashboards from."
    )]
    pub source_folder_uid: Option<String>,
    #[arg(
        long = "source-path",
        conflicts_with = "source_folder_uid",
        help = "Source Grafana folder path to duplicate dashboards from, for example 'Platform / Infra'."
    )]
    pub source_path: Option<String>,
    #[arg(
        long = "target-folder-uid",
        help = "Destination Grafana folder UID for copied dashboards."
    )]
    pub target_folder_uid: String,
    #[arg(
        long = "target-folder-title",
        requires = "create_target_folder",
        help = "Destination folder title to use when --create-target-folder creates the target root folder."
    )]
    pub target_folder_title: Option<String>,
    #[arg(
        long = "target-parent-folder-uid",
        help = "Parent folder UID to use when --create-target-folder creates the target root folder."
    )]
    pub target_parent_folder_uid: Option<String>,
    #[arg(
        long = "create-target-folder",
        default_value_t = false,
        help = "Create missing destination folders before importing cloned dashboards."
    )]
    pub create_target_folder: bool,
    #[arg(
        long,
        default_value_t = false,
        help = "Also clone dashboards from child folders, creating a matching target subtree."
    )]
    pub recursive: bool,
    #[arg(
        long = "uid-prefix",
        allow_hyphen_values = true,
        help = "Prefix to add to every cloned dashboard UID."
    )]
    pub uid_prefix: Option<String>,
    #[arg(
        long = "uid-suffix",
        default_value = "-copy",
        allow_hyphen_values = true,
        help = "Suffix to add to every cloned dashboard UID."
    )]
    pub uid_suffix: String,
    #[arg(
        long = "title-prefix",
        allow_hyphen_values = true,
        help = "Prefix to add to every cloned dashboard title."
    )]
    pub title_prefix: Option<String>,
    #[arg(
        long = "title-suffix",
        allow_hyphen_values = true,
        help = "Suffix to add to every cloned dashboard title."
    )]
    pub title_suffix: Option<String>,
    #[arg(
        long = "overwrite",
        help = "Write the clone and overwrite existing target dashboard UIDs. Add --dry-run to preview."
    )]
    pub replace_existing: bool,
    #[arg(
        long,
        default_value = "Cloned by grafana-utils dashboard clone-folder",
        help = "Revision message to use when writing cloned dashboards."
    )]
    pub message: String,
    #[arg(
        long,
        default_value_t = false,
        help = "Write the folder clone. Optional with --overwrite."
    )]
    pub yes: bool,
    #[arg(
        long,
        default_value_t = false,
        help = "Preview the folder clone without changing Grafana."
    )]
    pub dry_run: bool,
    #[arg(
        long,
        default_value_t = false,
        help = "For --dry-run only, render a compact table instead of plain text."
    )]
    pub table: bool,
    #[arg(
        long,
        default_value_t = false,
        help = "For --dry-run only, render one JSON document."
    )]
    pub json: bool,
    #[arg(
        long,
        value_enum,
        conflicts_with_all = ["table", "json"],
        help = "Alternative single-flag output selector for clone-folder dry-run output."
    )]
    pub output_format: Option<CloneFolderOutputFormat>,
    #[arg(
        long,
        default_value_t = false,
        help = "For table output, omit the table header row."
    )]
    pub no_header: bool,
}

/// Compare exported dashboard content with a live destination.
#[derive(Debug, Clone, Args)]
pub struct DeleteArgs {
    #[command(flatten)]
    pub common: CommonCliArgs,
    #[arg(
        long,
        default_value_t = DEFAULT_PAGE_SIZE,
        help = "Dashboard search page size used to resolve delete selectors."
    )]
    pub page_size: usize,
    #[arg(
        long,
        help = "Delete dashboards from one explicit Grafana org ID instead of the current org. Use this when the same Basic auth credentials can reach multiple orgs."
    )]
    pub org_id: Option<i64>,
    #[arg(
        long,
        help = "Dashboard UID to delete.",
        help_heading = "Target Options"
    )]
    pub uid: Option<String>,
    #[arg(
        long,
        help = "Grafana folder path root to delete recursively, for example 'Platform / Infra'.",
        help_heading = "Target Options"
    )]
    pub path: Option<String>,
    #[arg(
        long,
        default_value_t = false,
        help = "With --path, also delete matched Grafana folders after deleting dashboards in the subtree.",
        help_heading = "Target Options"
    )]
    pub delete_folders: bool,
    #[arg(
        long,
        default_value_t = false,
        help = "Acknowledge the live dashboard delete. Required unless --dry-run or --prompt is set.",
        help_heading = "Safety Options"
    )]
    pub yes: bool,
    #[arg(
        long = "prompt",
        alias = "interactive",
        default_value_t = false,
        help = "Prompt for the delete selector, preview the delete plan, and confirm in the terminal.",
        help_heading = "Safety Options"
    )]
    pub prompt: bool,
    #[arg(
        long,
        default_value_t = false,
        help = "Preview what dashboard delete would do without changing Grafana.",
        help_heading = "Output Options"
    )]
    pub dry_run: bool,
    #[arg(
        long,
        default_value_t = false,
        help = "For --dry-run only, render a compact table instead of plain text.",
        help_heading = "Output Options"
    )]
    pub table: bool,
    #[arg(
        long,
        default_value_t = false,
        help = "For --dry-run only, render one JSON document.",
        help_heading = "Output Options"
    )]
    pub json: bool,
    #[arg(
        long,
        value_enum,
        conflicts_with_all = ["table", "json"],
        help = "Alternative single-flag output selector for dashboard delete dry-run output. Use text, table, or json.",
        help_heading = "Output Options"
    )]
    pub output_format: Option<DryRunOutputFormat>,
    #[arg(
        long,
        default_value_t = false,
        help = "For --dry-run --table only, omit the table header row.",
        help_heading = "Output Options"
    )]
    pub no_header: bool,
}

/// Arguments for browsing the live dashboard tree in a TUI.
#[derive(Debug, Clone, Args)]
pub struct BrowseArgs {
    #[command(flatten)]
    pub common: CommonCliArgs,
    #[arg(
        long,
        conflicts_with = "input_dir",
        help = "Browse dashboards from this repo/workspace root instead of pointing directly at one local export tree. Use this for a repo-backed Git Sync tree or a workspace export root that contains dashboards/.",
        help_heading = "Input Options"
    )]
    pub workspace: Option<PathBuf>,
    #[arg(
        long = "input-dir",
        conflicts_with = "workspace",
        help = "Browse dashboards from this local export tree instead of live Grafana. Point this at a raw export root, an all-orgs export root, or a provisioning root when you want to inspect files without calling Grafana.",
        help_heading = "Input Options"
    )]
    pub input_dir: Option<PathBuf>,
    #[arg(
        long = "local",
        default_value_t = false,
        conflicts_with_all = ["workspace", "input_dir"],
        help = "Browse dashboards from the latest artifact workspace dashboard run instead of live Grafana.",
        help_heading = "Input Options"
    )]
    pub local: bool,
    #[arg(
        long = "run",
        value_name = "latest|timestamp",
        conflicts_with_all = ["workspace", "input_dir", "run_id"],
        help = "Browse dashboards from an artifact workspace dashboard run.",
        help_heading = "Input Options"
    )]
    pub run: Option<String>,
    #[arg(
        long = "run-id",
        value_name = "NAME",
        conflicts_with_all = ["workspace", "input_dir", "run"],
        help = "Browse dashboards from this artifact workspace run id.",
        help_heading = "Input Options"
    )]
    pub run_id: Option<String>,
    #[arg(
        long,
        value_enum,
        default_value_t = super::DashboardImportInputFormat::Raw,
        help = "Interpret --workspace or --input-dir as raw export files or Grafana file-provisioning artifacts. Use provisioning to accept either the provisioning/ root or its dashboards/ subdirectory.",
        help_heading = "Input Options"
    )]
    pub input_format: super::DashboardImportInputFormat,
    #[arg(
        long,
        default_value_t = DEFAULT_PAGE_SIZE,
        help = "Dashboard search page size used to build the live browser tree.",
        help_heading = "Selection Options"
    )]
    pub page_size: usize,
    #[arg(
        long,
        conflicts_with = "all_orgs",
        help = "Browse dashboards from one explicit Grafana org ID instead of the current org.",
        help_heading = "Selection Options"
    )]
    pub org_id: Option<i64>,
    #[arg(
        long,
        default_value_t = false,
        conflicts_with = "org_id",
        help = "Enumerate all visible Grafana orgs and browse the dashboard tree across them. Prefer Basic auth when you need cross-org browse because API tokens are often scoped to one org.",
        help_heading = "Selection Options"
    )]
    pub all_orgs: bool,
    #[arg(
        long,
        help = "Optional folder path root to open instead of the full dashboard tree, for example 'Platform / Infra'.",
        help_heading = "Selection Options"
    )]
    pub path: Option<String>,
}

/// Arguments for deleting live dashboards by UID or folder path.
#[derive(Debug, Clone, Args)]
pub struct DiffArgs {
    #[command(flatten)]
    pub common: CommonCliArgs,
    #[arg(
        long = "input-dir",
        default_value = "",
        value_parser = crate::artifact_workspace::artifact_path_parser(),
        hide_default_value = true,
        help = "Compare one Classic or v2 dashboard file, a Classic backup root or raw/ directory, or a native v2 backup. For provisioning, select the provisioning/ root or its dashboards/ subdirectory."
    )]
    pub input_dir: PathBuf,
    #[arg(
        long = "local",
        default_value_t = false,
        conflicts_with = "input_dir",
        help = "Compare dashboards from the latest artifact workspace dashboard run instead of an explicit input directory."
    )]
    pub local: bool,
    #[arg(
        long = "run",
        value_name = "latest|timestamp",
        conflicts_with_all = ["input_dir", "run_id"],
        help = "Compare dashboards from an artifact workspace dashboard run."
    )]
    pub run: Option<String>,
    #[arg(
        long = "run-id",
        value_name = "NAME",
        conflicts_with_all = ["input_dir", "run"],
        help = "Compare dashboards from this artifact workspace run id."
    )]
    pub run_id: Option<String>,
    #[arg(
        long,
        value_parser = super::cli_defs_command_local::parse_dashboard_import_input_format,
        help = "Detect files and directories as in dashboard import (auto, default). Choose raw for Classic, provisioning for Grafana file-provisioning artifacts, or resource-v2 for native dashboards."
    )]
    pub input_format: Option<super::DashboardImportInputFormat>,
    #[arg(
        long,
        help = "Override the target namespace for resource-v2 dashboards. Auto uses the input namespace when present, otherwise default."
    )]
    pub resource_namespace: Option<String>,
    #[arg(
        long,
        help = "Override the destination Grafana folder UID when comparing imported dashboards."
    )]
    pub import_folder_uid: Option<String>,
    #[arg(
        long,
        help = "Ignore only the dashboard's top-level version when comparing revisions."
    )]
    pub ignore_version: bool,
    #[arg(
        long = "map-datasource",
        value_name = "OLD=NEW",
        help = "Map fixed local datasource UIDs as in dashboard import. Repeat for multiple mappings."
    )]
    pub map_datasource: Vec<String>,
    #[arg(
        long,
        default_value_t = 3,
        help = "Number of unified diff context lines."
    )]
    pub context_lines: usize,
    #[arg(
        long,
        conflicts_with = "output_format",
        help = "Shortcut for --output-format json."
    )]
    pub json: bool,
    #[arg(
        long = "output-format",
        value_enum,
        default_value_t = DiffOutputFormat::Text,
        default_value_if("json", "true", "json"),
        help = "Render diff output as text or json."
    )]
    pub output_format: DiffOutputFormat,
}
