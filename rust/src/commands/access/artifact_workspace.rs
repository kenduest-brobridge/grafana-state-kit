//! Access artifact workspace path resolution.

use std::path::PathBuf;

use crate::artifact_workspace::{lane_root_path, resolve_artifact_run, ArtifactLane, RunSelector};
use crate::common::Result;

use super::cli_defs::{AccessArtifactRunMode, AccessPlanResource};

pub(crate) fn access_run_selector(
    run: Option<AccessArtifactRunMode>,
    run_id: Option<&str>,
    default_run: RunSelector,
) -> RunSelector {
    if let Some(run_id) = run_id {
        return RunSelector::RunId(run_id.to_string());
    }
    match run {
        Some(AccessArtifactRunMode::Timestamp) => RunSelector::Timestamp,
        Some(AccessArtifactRunMode::Latest) => RunSelector::Latest,
        None => default_run,
    }
}

pub(crate) fn access_lane_path(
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

pub(crate) fn access_run_root(
    profile: Option<&str>,
    selector: RunSelector,
    update_latest: bool,
) -> Result<PathBuf> {
    let run = resolve_artifact_run(profile, &selector)?;
    if update_latest {
        run.record_latest()?;
    }
    Ok(run.run_root.join("access"))
}

pub(crate) fn lane_for_plan_resource(resource: &AccessPlanResource) -> Option<ArtifactLane> {
    match resource {
        AccessPlanResource::User => Some(ArtifactLane::AccessUsers),
        AccessPlanResource::Team => Some(ArtifactLane::AccessTeams),
        AccessPlanResource::Org => Some(ArtifactLane::AccessOrgs),
        AccessPlanResource::ServiceAccount => Some(ArtifactLane::AccessServiceAccounts),
        AccessPlanResource::All => None,
    }
}
