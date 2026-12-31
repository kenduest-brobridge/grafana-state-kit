use std::path::{Path, PathBuf};

use crate::common::Result;

use crate::artifact_workspace::{
    resolve_artifact_run, selector_from_flags, ArtifactRunResolution, RunSelector,
};

pub(super) fn prepare_snapshot_export_artifact_run(
    args: &mut super::super::SnapshotExportArgs,
) -> Result<Option<ArtifactRunResolution>> {
    let Some(selector) = selector_from_flags(args.run.as_deref(), args.run_id.as_deref())
        .map_err(crate::common::message)?
    else {
        return Ok(None);
    };
    let resolved = resolve_artifact_run(args.common.profile.as_deref(), &selector)?;
    if args.output_dir.as_path() == Path::new("snapshot") {
        args.output_dir = resolved.run_root.clone();
    }
    Ok(Some(resolved))
}

pub(super) fn record_snapshot_latest_run(resolved: &ArtifactRunResolution) -> Result<()> {
    resolved.record_latest()
}

pub(super) fn resolve_snapshot_review_input_dir(
    args: &super::super::SnapshotReviewArgs,
) -> Result<PathBuf> {
    let selector = selector_from_flags(args.run.as_deref(), args.run_id.as_deref())
        .map_err(crate::common::message)?
        .or(args.local.then_some(RunSelector::Latest));
    if let Some(selector) = selector {
        let resolved = resolve_artifact_run(None, &selector)?;
        if args.input_dir.as_path() == Path::new("snapshot") {
            return Ok(resolved.run_root);
        }
    }
    Ok(args.input_dir.clone())
}

pub fn build_snapshot_paths(output_dir: &Path) -> super::super::SnapshotPaths {
    let access = output_dir.join(super::super::SNAPSHOT_ACCESS_DIR);
    super::super::SnapshotPaths {
        dashboards: output_dir.join(super::super::SNAPSHOT_DASHBOARD_DIR),
        datasources: output_dir.join(super::super::SNAPSHOT_DATASOURCE_DIR),
        access_users: access.join(super::super::SNAPSHOT_ACCESS_USERS_DIR),
        access_teams: access.join(super::super::SNAPSHOT_ACCESS_TEAMS_DIR),
        access_orgs: access.join(super::super::SNAPSHOT_ACCESS_ORGS_DIR),
        access_service_accounts: access.join(super::super::SNAPSHOT_ACCESS_SERVICE_ACCOUNTS_DIR),
        access,
        metadata: output_dir.join(super::super::SNAPSHOT_METADATA_FILENAME),
    }
}
