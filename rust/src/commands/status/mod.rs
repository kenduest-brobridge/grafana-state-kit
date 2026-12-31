//! Shared status command surface.
//!
//! Maintainer note:
//! - This module owns the top-level `grafana-util status staged/live ...` help and schema surface.
//! - It should stay focused on command args, shared rendering, and high-level
//!   staged/live aggregation handoff.
//! - Domain-specific staged/live producer logic belongs in the owning domain
//!   modules, not here.

mod capabilities;
mod cli;
pub(crate) mod contract;
mod live;
pub(crate) mod model;
pub mod overview;
#[cfg(test)]
#[path = "overview/tests.rs"]
mod overview_rust_tests;
#[cfg(test)]
#[path = "tests.rs"]
mod project_status_cli_rust_tests;
pub(crate) mod project_status_live;
pub(crate) mod staged;
mod support;
#[cfg(feature = "tui")]
mod tui;
pub(crate) use capabilities::STATUS_CAPABILITIES_HELP_TEXT;
pub use capabilities::{run_status_capabilities, StatusCapabilitiesArgs};

use self::live::build_live_project_status;
use crate::common::{render_json_value, set_json_color_choice, Result as CommonResult};
pub(crate) use crate::project_status::render_project_status_text;
use crate::project_status::ProjectStatus;
use crate::project_status::StagedInputs;
use crate::project_status_staged::build_staged_project_status;
use crate::project_status_staged::staged_artifacts::build_staged_artifacts;
use crate::tabular_output::{print_lines, render_summary_csv, render_summary_table, render_yaml};

pub use self::cli::{
    ProjectStatusCliArgs, ProjectStatusLiveArgs, ProjectStatusOutputFormat,
    ProjectStatusStagedArgs, ProjectStatusSubcommand,
};
pub(crate) use self::cli::{
    LIVE_ABOUT, PROJECT_STATUS_LIVE_HELP_TEXT, PROJECT_STATUS_STAGED_HELP_TEXT,
};

impl From<&ProjectStatusStagedArgs> for StagedInputs {
    fn from(args: &ProjectStatusStagedArgs) -> Self {
        Self {
            dashboard_export_dir: args.dashboard_export_dir.clone(),
            dashboard_provisioning_dir: args.dashboard_provisioning_dir.clone(),
            datasource_export_dir: args.datasource_export_dir.clone(),
            datasource_provisioning_file: args.datasource_provisioning_file.clone(),
            access_user_export_dir: args.access_user_export_dir.clone(),
            access_team_export_dir: args.access_team_export_dir.clone(),
            access_org_export_dir: args.access_org_export_dir.clone(),
            access_service_account_export_dir: args.access_service_account_export_dir.clone(),
            desired_file: args.desired_file.clone(),
            source_bundle: args.source_bundle.clone(),
            target_inventory: args.target_inventory.clone(),
            alert_export_dir: args.alert_export_dir.clone(),
            availability_file: args.availability_file.clone(),
            mapping_file: args.mapping_file.clone(),
            datasource_export_file: None,
        }
    }
}

#[cfg(feature = "tui")]
// Interactive rendering path for status documents in TUI.
fn run_project_status_interactive(status: ProjectStatus) -> CommonResult<()> {
    tui::run_project_status_interactive(status)
}

#[cfg(not(feature = "tui"))]
#[allow(dead_code)]
// Non-TUI fallback keeps all entrypoints compile-time complete.
fn run_project_status_interactive(_status: ProjectStatus) -> CommonResult<()> {
    Err(crate::common::tui_feature_required(
        "Project-status interactive mode",
    ))
}

pub(crate) fn build_project_status_summary_rows(
    status: &ProjectStatus,
) -> Vec<(&'static str, String)> {
    vec![
        ("status", status.overall.status.clone()),
        ("scope", status.scope.clone()),
        ("domainCount", status.overall.domain_count.to_string()),
        ("presentCount", status.overall.present_count.to_string()),
        ("blockedCount", status.overall.blocked_count.to_string()),
        ("blockerCount", status.overall.blocker_count.to_string()),
        ("warningCount", status.overall.warning_count.to_string()),
        ("freshnessStatus", status.overall.freshness.status.clone()),
        (
            "freshnessSourceCount",
            status.overall.freshness.source_count.to_string(),
        ),
        (
            "freshnessNewestAgeSeconds",
            status
                .overall
                .freshness
                .newest_age_seconds
                .map(|value| value.to_string())
                .unwrap_or_default(),
        ),
        (
            "freshnessOldestAgeSeconds",
            status
                .overall
                .freshness
                .oldest_age_seconds
                .map(|value| value.to_string())
                .unwrap_or_default(),
        ),
        ("topBlockerCount", status.top_blockers.len().to_string()),
        ("nextActionCount", status.next_actions.len().to_string()),
    ]
}

/// Build the staged status document without rendering it.
pub fn execute_project_status_staged(
    args: &ProjectStatusStagedArgs,
) -> CommonResult<ProjectStatus> {
    let artifacts = build_staged_artifacts(&StagedInputs::from(args))?;
    Ok(build_staged_project_status(&artifacts))
}

/// Build the live status document without rendering it.
pub fn execute_project_status_live(args: &ProjectStatusLiveArgs) -> CommonResult<ProjectStatus> {
    build_live_project_status(args)
}

pub fn run_project_status_staged(args: ProjectStatusStagedArgs) -> CommonResult<()> {
    // Staged status is deterministic and artifact-driven; it never touches live Grafana.
    let status = execute_project_status_staged(&args)?;
    match args.output_format {
        ProjectStatusOutputFormat::Table => {
            print_lines(&render_summary_table(&build_project_status_summary_rows(
                &status,
            )));
            Ok(())
        }
        ProjectStatusOutputFormat::Csv => {
            print_lines(&render_summary_csv(&build_project_status_summary_rows(
                &status,
            )));
            Ok(())
        }
        ProjectStatusOutputFormat::Text => {
            for line in render_project_status_text(&status) {
                println!("{line}");
            }
            Ok(())
        }
        ProjectStatusOutputFormat::Json => {
            println!("{}", render_json_value(&status)?);
            Ok(())
        }
        ProjectStatusOutputFormat::Yaml => {
            println!("{}", render_yaml(&status)?);
            Ok(())
        }
        #[cfg(feature = "tui")]
        ProjectStatusOutputFormat::Interactive => run_project_status_interactive(status),
    }
}

pub fn run_project_status_live(args: ProjectStatusLiveArgs) -> CommonResult<()> {
    // Live status is the operational contract that refreshes live domain state and folds
    // it into the same shared status output schema used by staged mode.
    let status = execute_project_status_live(&args)?;
    match args.output_format {
        ProjectStatusOutputFormat::Table => {
            print_lines(&render_summary_table(&build_project_status_summary_rows(
                &status,
            )));
            Ok(())
        }
        ProjectStatusOutputFormat::Csv => {
            print_lines(&render_summary_csv(&build_project_status_summary_rows(
                &status,
            )));
            Ok(())
        }
        ProjectStatusOutputFormat::Text => {
            for line in render_project_status_text(&status) {
                println!("{line}");
            }
            Ok(())
        }
        ProjectStatusOutputFormat::Json => {
            println!("{}", render_json_value(&status)?);
            Ok(())
        }
        ProjectStatusOutputFormat::Yaml => {
            println!("{}", render_yaml(&status)?);
            Ok(())
        }
        #[cfg(feature = "tui")]
        ProjectStatusOutputFormat::Interactive => run_project_status_interactive(status),
    }
}

pub fn run_project_status_cli(args: ProjectStatusCliArgs) -> CommonResult<()> {
    // CLI boundary: parse color choice, then route to either staged or live runner.
    set_json_color_choice(args.color);
    match args.command {
        ProjectStatusSubcommand::Capabilities(inner) => run_status_capabilities(inner),
        ProjectStatusSubcommand::Staged(inner) => run_project_status_staged(inner),
        ProjectStatusSubcommand::Live(inner) => run_project_status_live(inner),
    }
}
