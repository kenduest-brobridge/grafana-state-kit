//! Resolve the configured artifact root before selecting a run and lane.

use std::path::PathBuf;

use crate::common::{validation, Result};
use crate::profile_config::{
    load_profile_config_file, resolve_artifact_root_path, resolve_profile_config_path,
};

#[path = "../../../common/artifact_workspace.rs"]
mod paths;
pub use paths::*;

pub(crate) fn resolve_artifact_run(
    profile: Option<&str>,
    selector: &RunSelector,
) -> Result<ArtifactRunResolution> {
    let config_path = resolve_profile_config_path();
    let config = if config_path.try_exists()? {
        Some(load_profile_config_file(&config_path)?)
    } else {
        None
    };
    let root = resolve_artifact_root_path(config.as_ref(), &config_path);
    paths::resolve_run_at_root(&root, profile, selector)
}

pub fn resolve_input_lane(
    profile: Option<&str>,
    lane_path: &str,
    run: Option<&str>,
    run_id: Option<&str>,
) -> Result<Option<PathBuf>> {
    let selector = selector_from_flags(run, run_id)
        .map_err(validation)?
        .unwrap_or(RunSelector::Latest);
    Ok(Some(
        resolve_artifact_run(profile, &selector)?
            .run_root
            .join(lane_path),
    ))
}
