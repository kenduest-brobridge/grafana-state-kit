use clap::{ArgAction, Args};
use std::path::PathBuf;

use crate::common::DiffOutputFormat;

use super::super::alert_cli_commands::{
    AlertCommandOutputFormat, AlertListOutputFormat, AlertResourceKind,
};
use super::AlertCommonArgs;

use super::super::super::DEFAULT_OUTPUT_DIR;

/// Arguments for exporting alerting resources from Grafana.
#[derive(Debug, Clone, Args)]
pub struct AlertExportArgs {
    #[command(flatten)]
    pub common: AlertCommonArgs,
    #[arg(
        long,
        default_value = DEFAULT_OUTPUT_DIR,
        help = "Directory to write exported alerting resources into. Export writes files under raw/."
    )]
    pub output_dir: PathBuf,
    #[arg(
        long,
        default_value_t = false,
        help = "Write rule, contact-point, mute-timing, and template files directly into their resource directories instead of nested subdirectories."
    )]
    pub flat: bool,
    #[arg(
        long,
        default_value_t = false,
        help = "Overwrite local export files. Grafana stays unchanged."
    )]
    pub overwrite: bool,
}

/// Arguments for importing alerting resources from a local export directory.
#[derive(Debug, Clone, Args)]
pub struct AlertImportArgs {
    #[command(flatten)]
    pub common: AlertCommonArgs,
    #[arg(
        value_name = "PATH",
        conflicts_with = "input_dir",
        help = "Indexed alert export, raw/ or a resource directory such as raw/rules."
    )]
    pub path: Option<PathBuf>,
    #[arg(
        required_unless_present = "path",
        long = "input-dir",
        help = "Import an indexed alert export or a resource directory."
    )]
    pub input_dir: Option<PathBuf>,
    #[arg(
        long,
        value_enum,
        conflicts_with_all = ["json", "yes"],
        help = "Render the preview as text or JSON.",
        help_heading = "Output Options"
    )]
    pub output_format: Option<AlertCommandOutputFormat>,
    #[arg(
        long = "overwrite",
        default_value_t = false,
        help = "Write to Grafana, including the policy tree. Preview with --dry-run first. Writing requires --if-match and backs up existing resources."
    )]
    pub replace_existing: bool,
    #[arg(
        long,
        conflicts_with_all = ["replace_existing", "if_match", "backup_dir"],
        help = "Create only missing rules, contact points and mute timings. Skip existing resources. Missing templates block the write."
    )]
    pub missing_only: bool,
    #[arg(
        long,
        default_value_t = false,
        help = "Preview without writing, including when using --overwrite."
    )]
    pub dry_run: bool,
    #[arg(
        long,
        conflicts_with = "dry_run",
        help = "Write a create-only import. Optional with --overwrite."
    )]
    pub yes: bool,
    #[arg(
        long,
        requires = "replace_existing",
        value_name = "DIR",
        help = "Override the automatic backup location with a new private directory."
    )]
    pub backup_dir: Option<PathBuf>,
    #[arg(
        long,
        requires = "replace_existing",
        value_name = "SHA256|@FILE",
        value_parser = crate::common::parse_preview_fingerprint,
        help = "Required when writing with --overwrite. Use the preview fingerprint or @preview.json."
    )]
    pub if_match: Option<String>,
    #[arg(
        long,
        default_value_t = false,
        conflicts_with = "yes",
        help = "Shortcut for --output-format json (preview only).",
        help_heading = "Output Options"
    )]
    pub json: bool,
    #[arg(
        long,
        help = "JSON file that maps source dashboard UIDs to target dashboard UIDs for linked alert-rule repair during import."
    )]
    pub dashboard_uid_map: Option<PathBuf>,
    #[arg(
        long,
        help = "JSON file that maps source dashboard UID and source panel ID to a target panel ID for linked alert-rule repair during import."
    )]
    pub panel_id_map: Option<PathBuf>,
}

/// Restore only resources that still exist on the target.
#[derive(Debug, Clone, Args)]
pub struct AlertRestoreArgs {
    #[command(flatten)]
    pub common: AlertCommonArgs,
    #[arg(
        value_name = "PATH",
        help = "Classic alert backup, export or resource directory."
    )]
    pub path: PathBuf,
    #[arg(
        long,
        conflicts_with = "yes",
        help = "Preview updates without writing (default)."
    )]
    pub dry_run: bool,
    #[arg(
        long,
        requires = "if_match",
        help = "Back up and update existing resources."
    )]
    pub yes: bool,
    #[arg(
        long,
        value_name = "DIR",
        help = "Override the automatic backup location with a new private directory."
    )]
    pub backup_dir: Option<PathBuf>,
    #[arg(
        long,
        value_name = "SHA256|@FILE",
        value_parser = crate::common::parse_preview_fingerprint,
        help = "Required with --yes. Use @preview.json or the ifMatch fingerprint from the restore preview."
    )]
    pub if_match: Option<String>,
    #[arg(
        long,
        value_enum,
        conflicts_with_all = ["json", "yes"],
        help = "Render the preview as text or JSON.",
        help_heading = "Output Options"
    )]
    pub output_format: Option<AlertCommandOutputFormat>,
    #[arg(
        long,
        conflicts_with = "yes",
        help = "Shortcut for --output-format json (preview only).",
        help_heading = "Output Options"
    )]
    pub json: bool,
    #[arg(
        long,
        help = "JSON map of source to target dashboard UIDs for linked rules."
    )]
    pub dashboard_uid_map: Option<PathBuf>,
    #[arg(
        long,
        help = "JSON map of source dashboard UIDs and panel IDs to target panel IDs."
    )]
    pub panel_id_map: Option<PathBuf>,
}

/// Arguments for diffing local alert exports against live Grafana state.
#[derive(Debug, Clone, Args)]
pub struct AlertDiffArgs {
    #[command(flatten)]
    pub common: AlertCommonArgs,
    #[arg(
        value_name = "PATH",
        conflicts_with = "diff_dir",
        help = "Indexed alert export, raw/ or a resource directory such as raw/rules."
    )]
    pub path: Option<PathBuf>,
    #[arg(
        required_unless_present = "path",
        long,
        help = "Compare an indexed alert export or a resource directory against Grafana."
    )]
    pub diff_dir: Option<PathBuf>,
    #[arg(
        long,
        default_value_t = false,
        conflicts_with = "output_format",
        help = "Shortcut for --output-format json.",
        help_heading = "Output Options"
    )]
    pub json: bool,
    #[arg(
        long = "output-format",
        value_enum,
        default_value_t = DiffOutputFormat::Text,
        help = "Render diff output as text or JSON.",
        help_heading = "Output Options"
    )]
    pub output_format: DiffOutputFormat,
    #[arg(
        long,
        help = "Map source dashboard UIDs to target UIDs for comparison using a JSON file."
    )]
    pub dashboard_uid_map: Option<PathBuf>,
    #[arg(
        long,
        help = "Map source dashboard UIDs and panel IDs to target panel IDs for comparison using a JSON file."
    )]
    pub panel_id_map: Option<PathBuf>,
}

/// Struct definition for AlertListArgs.
#[derive(Debug, Clone, Args)]
pub struct AlertListArgs {
    #[command(flatten)]
    pub common: AlertCommonArgs,
    #[arg(
        long,
        conflicts_with = "all_orgs",
        help = "List alerting resources from this Grafana org ID. This requires Basic auth."
    )]
    pub org_id: Option<i64>,
    #[arg(
        long,
        default_value_t = false,
        conflicts_with = "org_id",
        help = "Enumerate all visible Grafana orgs and aggregate alerting inventory across them. This requires Basic auth."
    )]
    pub all_orgs: bool,
    #[arg(
        long,
        default_value_t = false,
        conflicts_with_all = ["table", "csv", "json", "yaml", "output_format"],
        help = "Render list output as plain text.",
        help_heading = "Output Options"
    )]
    pub text: bool,
    #[arg(
        long,
        default_value_t = false,
        conflicts_with_all = ["text", "csv", "json", "yaml", "output_format"],
        help = "Render list output as a table. This is the default.",
        help_heading = "Output Options"
    )]
    pub table: bool,
    #[arg(
        long,
        default_value_t = false,
        conflicts_with_all = ["text", "table", "json", "yaml", "output_format"],
        help = "Render list output as CSV.",
        help_heading = "Output Options"
    )]
    pub csv: bool,
    #[arg(
        long,
        default_value_t = false,
        conflicts_with_all = ["text", "table", "csv", "yaml", "output_format"],
        help = "Render list output as JSON.",
        help_heading = "Output Options"
    )]
    pub json: bool,
    #[arg(
        long,
        default_value_t = false,
        conflicts_with_all = ["text", "table", "csv", "json", "output_format"],
        help = "Render list output as YAML.",
        help_heading = "Output Options"
    )]
    pub yaml: bool,
    #[arg(
        long,
        value_enum,
        conflicts_with_all = ["text", "table", "csv", "json", "yaml"],
        help = "Alternative single-flag output selector. Use text, table, csv, json, or yaml.",
        help_heading = "Output Options"
    )]
    pub output_format: Option<AlertListOutputFormat>,
    #[arg(
        long,
        default_value_t = false,
        help = "Omit the table header row.",
        help_heading = "Output Options"
    )]
    pub no_header: bool,
}

/// Arguments for building a staged alert apply plan.
#[derive(Debug, Clone, Args)]
pub struct AlertPlanArgs {
    #[command(flatten)]
    pub common: AlertCommonArgs,
    #[arg(
        value_name = "PATH",
        conflicts_with = "desired_dir",
        help = "Desired alert definitions directory."
    )]
    pub path: Option<PathBuf>,
    #[arg(
        required_unless_present = "path",
        long,
        help = "Directory containing the desired alert resource definitions to plan from."
    )]
    pub desired_dir: Option<PathBuf>,
    #[arg(
        long,
        value_name = "FILE",
        help = "Save a new JSON plan for alert apply while keeping the terminal preview."
    )]
    pub save_plan: Option<PathBuf>,
    #[arg(
        long,
        default_value_t = false,
        help = "Mark live-only alert resources as delete candidates in the staged plan."
    )]
    pub prune: bool,
    #[arg(
        long,
        help = "JSON file that maps source dashboard UIDs to target dashboard UIDs for linked alert-rule repair during planning."
    )]
    pub dashboard_uid_map: Option<PathBuf>,
    #[arg(
        long,
        help = "JSON file that maps source dashboard UID and source panel ID to a target panel ID for linked alert-rule repair during planning."
    )]
    pub panel_id_map: Option<PathBuf>,
    #[arg(
        long = "output-format",
        value_enum,
        default_value_t = AlertCommandOutputFormat::Text,
        help = "Render plan output as text or json."
    )]
    pub output_format: AlertCommandOutputFormat,
}

/// Arguments for applying a reviewed alert plan.
#[derive(Debug, Clone, Args)]
pub struct AlertApplyArgs {
    #[command(flatten)]
    pub common: AlertCommonArgs,
    #[arg(long, help = "JSON file containing the reviewed alert plan document.")]
    pub plan_file: PathBuf,
    #[arg(
        long,
        action = ArgAction::SetTrue,
        required = true,
        help = "Explicit acknowledgement required before alert apply execution is allowed."
    )]
    pub approve: bool,
    #[arg(
        long = "output-format",
        value_enum,
        default_value_t = AlertCommandOutputFormat::Text,
        help = "Render apply output as text or json."
    )]
    pub output_format: AlertCommandOutputFormat,
}

/// Arguments for deleting one managed alert resource.
#[derive(Debug, Clone, Args)]
pub struct AlertDeleteArgs {
    #[command(flatten)]
    pub common: AlertCommonArgs,
    #[arg(long, value_enum, help = "Alert resource kind to delete.")]
    pub kind: AlertResourceKind,
    #[arg(
        long,
        help = "Explicit resource identity for the selected delete kind."
    )]
    pub identity: String,
    #[arg(
        long,
        default_value_t = false,
        help = "Allow notification policy tree reset when deleting the policy-tree resource kind."
    )]
    pub allow_policy_reset: bool,
    #[arg(
        long = "output-format",
        value_enum,
        default_value_t = AlertCommandOutputFormat::Text,
        help = "Render delete preview or execution output as text or json."
    )]
    pub output_format: AlertCommandOutputFormat,
}
