//! Datasource runtime artifact workspace resolution.

use std::path::PathBuf;

use crate::artifact_workspace::{lane_root_path, resolve_artifact_run, ArtifactLane, RunSelector};
use crate::common::Result;

use crate::datasource::datasource_cli_defs::ArtifactRunMode;

fn datasource_run_selector(
    run: Option<ArtifactRunMode>,
    run_id: Option<&str>,
    default_run: RunSelector,
) -> RunSelector {
    if let Some(run_id) = run_id {
        return RunSelector::RunId(run_id.to_string());
    }
    match run {
        Some(ArtifactRunMode::Timestamp) => RunSelector::Timestamp,
        Some(ArtifactRunMode::Latest) => RunSelector::Latest,
        None => default_run,
    }
}

fn datasource_artifact_lane_path(
    profile: Option<&str>,
    selector: RunSelector,
    lane: ArtifactLane,
    update_latest: bool,
) -> Result<PathBuf> {
    let run = resolve_artifact_run(profile, &selector)?;
    if update_latest {
        run.record_latest()?;
    }
    Ok(lane_root_path(&run.run_root, lane))
}

pub(super) fn resolve_datasource_artifact_input_dir(
    profile: Option<&str>,
    run: Option<ArtifactRunMode>,
    run_id: Option<&str>,
) -> Result<PathBuf> {
    datasource_artifact_lane_path(
        profile,
        datasource_run_selector(run, run_id, RunSelector::Latest),
        ArtifactLane::Datasources,
        false,
    )
}

pub(super) fn resolve_datasource_export_output_dir(
    args: &super::DatasourceExportArgs,
) -> Result<PathBuf> {
    if let Some(output_dir) = &args.output_dir {
        return Ok(output_dir.clone());
    }
    if args.run.is_none() && args.run_id.is_none() {
        return Ok(PathBuf::from("datasources"));
    }
    datasource_artifact_lane_path(
        args.common.profile.as_deref(),
        datasource_run_selector(args.run, args.run_id.as_deref(), RunSelector::Timestamp),
        ArtifactLane::Datasources,
        !args.dry_run,
    )
}
