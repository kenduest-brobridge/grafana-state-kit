use crate::common::{message, Result};
use std::path::{Path, PathBuf};

use super::{DashboardCliArgs, DashboardCommand};

use crate::artifact_workspace::{
    resolve_artifact_run, selector_from_flags, ArtifactRunResolution, RunSelector,
};

fn dashboard_artifact_lane_path(run_root: &Path) -> PathBuf {
    crate::artifact_workspace::lane_root_path(
        run_root,
        crate::artifact_workspace::ArtifactLane::Dashboards,
    )
}

pub(super) fn prepare_dashboard_export_artifact_run(
    args: &mut super::ExportArgs,
) -> Result<Option<ArtifactRunResolution>> {
    let Some(selector) = selector_from_flags(args.run.as_deref(), args.run_id.as_deref())
        .map_err(crate::common::message)?
    else {
        return Ok(None);
    };
    let resolved = resolve_artifact_run(args.common.profile.as_deref(), &selector)?;
    if args.output_dir.as_path() == Path::new(super::DEFAULT_EXPORT_DIR) {
        args.output_dir = dashboard_artifact_lane_path(&resolved.run_root);
    }
    Ok(Some(resolved))
}

pub(super) fn record_dashboard_latest_run(resolved: &ArtifactRunResolution) -> Result<()> {
    resolved.record_latest()
}

fn resolve_dashboard_local_artifact_input(
    profile: Option<&str>,
    run: Option<&str>,
    run_id: Option<&str>,
    local: bool,
) -> Result<Option<PathBuf>> {
    let Some(selector) = selector_from_flags(run, run_id)
        .map_err(message)?
        .or(local.then_some(RunSelector::Latest))
    else {
        return Ok(None);
    };
    let resolved = resolve_artifact_run(profile, &selector)?;
    Ok(Some(dashboard_artifact_lane_path(&resolved.run_root)))
}

fn is_empty_path(path: &Path) -> bool {
    path.as_os_str().is_empty()
}

fn materialize_dashboard_required_artifact_input(
    profile: Option<&str>,
    input_dir: &mut PathBuf,
    run: Option<&str>,
    run_id: Option<&str>,
    local: bool,
    command_name: &str,
) -> Result<()> {
    if is_empty_path(input_dir) {
        if let Some(resolved) = resolve_dashboard_local_artifact_input(profile, run, run_id, local)?
        {
            *input_dir = resolved;
            return Ok(());
        }
        return Err(message(format!(
            "{command_name} requires PATH, --input-dir or artifact workspace selection with --local, --run, or --run-id."
        )));
    }
    Ok(())
}

pub(super) fn materialize_dashboard_artifact_args(args: &mut DashboardCliArgs) -> Result<()> {
    match &mut args.command {
        DashboardCommand::Browse(inner)
            if inner.input_dir.is_none() && inner.workspace.is_none() =>
        {
            if let Some(input_dir) = resolve_dashboard_local_artifact_input(
                inner.common.profile.as_deref(),
                inner.run.as_deref(),
                inner.run_id.as_deref(),
                inner.local,
            )? {
                inner.input_dir = Some(input_dir);
            }
        }
        DashboardCommand::Summary(inner) if inner.input_dir.is_none() => {
            if let Some(input_dir) = resolve_dashboard_local_artifact_input(
                inner.common.profile.as_deref(),
                inner.run.as_deref(),
                inner.run_id.as_deref(),
                inner.local,
            )? {
                inner.input_dir = Some(input_dir);
            }
        }
        DashboardCommand::Import(inner) => {
            materialize_dashboard_required_artifact_input(
                inner.common.profile.as_deref(),
                &mut inner.input_dir,
                inner.run.as_deref(),
                inner.run_id.as_deref(),
                inner.local,
                "dashboard import",
            )?;
        }
        DashboardCommand::Diff(inner) => {
            materialize_dashboard_required_artifact_input(
                inner.common.profile.as_deref(),
                &mut inner.input_dir,
                inner.run.as_deref(),
                inner.run_id.as_deref(),
                inner.local,
                "dashboard diff",
            )?;
        }
        _ => {}
    }
    Ok(())
}
