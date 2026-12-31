//! Shared staged project-status assembly reused by overview and status flows.

#[path = "staged_artifacts.rs"]
pub(crate) mod staged_artifacts;
#[path = "staged_support.rs"]
pub(crate) mod staged_support;

use crate::access::{build_access_domain_status, AccessDomainStatusInputs};
use crate::alert::build_alert_project_status_domain as build_alert_domain_status;
use crate::dashboard::build_dashboard_domain_status;
use crate::datasource::project_status::staged::build_datasource_domain_status;
use crate::project_status::build_project_status as build_shared_project_status;
use crate::project_status::freshness::{
    project_status_age_seconds_from_metadata, project_status_freshness_parts_from_ages,
    ProjectStatusFreshnessParts,
};
use crate::project_status::{ProjectDomainStatus, ProjectStatus, ProjectStatusFreshness};
use crate::sync::{
    build_promotion_domain_status, build_sync_domain_status, SyncDomainStatusInputs,
};
use staged_artifacts::{
    StagedArtifact, ARTIFACT_ACCESS_ORG_EXPORT_KIND, ARTIFACT_ACCESS_SERVICE_ACCOUNT_EXPORT_KIND,
    ARTIFACT_ACCESS_TEAM_EXPORT_KIND, ARTIFACT_ACCESS_USER_EXPORT_KIND, ARTIFACT_ALERT_EXPORT_KIND,
    ARTIFACT_BUNDLE_PREFLIGHT_KIND, ARTIFACT_DASHBOARD_EXPORT_KIND,
    ARTIFACT_DATASOURCE_EXPORT_KIND, ARTIFACT_PROMOTION_PREFLIGHT_KIND, ARTIFACT_SYNC_SUMMARY_KIND,
};
use std::fs;
use std::path::Path;
use std::time::SystemTime;

const PROJECT_DOMAIN_COUNT: usize = 6;

fn artifact_input_ages_seconds(artifact: &StagedArtifact) -> Vec<u64> {
    let now = SystemTime::now();
    artifact
        .inputs
        .iter()
        .filter_map(|input| {
            let path = Path::new(&input.value);
            let metadata = fs::metadata(path).ok()?;
            project_status_age_seconds_from_metadata(now, &metadata)
        })
        .collect()
}

fn build_project_status_freshness(
    freshness: ProjectStatusFreshnessParts,
) -> ProjectStatusFreshness {
    ProjectStatusFreshness {
        status: freshness.status,
        source_count: freshness.source_count,
        newest_age_seconds: freshness.newest_age_seconds,
        oldest_age_seconds: freshness.oldest_age_seconds,
    }
}

fn domain_freshness(
    artifacts: &[StagedArtifact],
    supported_kinds: &[&str],
) -> ProjectStatusFreshness {
    let mut ages = Vec::new();
    for artifact in artifacts {
        if supported_kinds.contains(&artifact.kind.as_str()) {
            ages.extend(artifact_input_ages_seconds(artifact));
        }
    }
    build_project_status_freshness(project_status_freshness_parts_from_ages(ages.len(), &ages))
}

fn attach_domain_freshness(
    mut domain: ProjectDomainStatus,
    freshness: ProjectStatusFreshness,
) -> ProjectDomainStatus {
    domain.freshness = freshness;
    domain
}

fn find_artifact<'a>(artifacts: &'a [StagedArtifact], kind: &str) -> Option<&'a StagedArtifact> {
    artifacts.iter().find(|artifact| artifact.kind == kind)
}

fn build_dashboard_project_status_domain(
    artifacts: &[StagedArtifact],
) -> Option<ProjectDomainStatus> {
    build_dashboard_domain_status(
        find_artifact(artifacts, ARTIFACT_DASHBOARD_EXPORT_KIND).map(|artifact| &artifact.document),
    )
    .map(|domain| {
        attach_domain_freshness(
            domain,
            domain_freshness(artifacts, &[ARTIFACT_DASHBOARD_EXPORT_KIND]),
        )
    })
}

fn build_datasource_project_status_domain(
    artifacts: &[StagedArtifact],
) -> Option<ProjectDomainStatus> {
    build_datasource_domain_status(
        find_artifact(artifacts, ARTIFACT_DATASOURCE_EXPORT_KIND)
            .map(|artifact| &artifact.document),
    )
    .map(|domain| {
        attach_domain_freshness(
            domain,
            domain_freshness(artifacts, &[ARTIFACT_DATASOURCE_EXPORT_KIND]),
        )
    })
}

fn build_alert_project_status_domain(artifacts: &[StagedArtifact]) -> Option<ProjectDomainStatus> {
    build_alert_domain_status(
        find_artifact(artifacts, ARTIFACT_ALERT_EXPORT_KIND).map(|artifact| &artifact.document),
    )
    .map(|domain| {
        attach_domain_freshness(
            domain,
            domain_freshness(artifacts, &[ARTIFACT_ALERT_EXPORT_KIND]),
        )
    })
}

fn build_access_project_status_domain(artifacts: &[StagedArtifact]) -> Option<ProjectDomainStatus> {
    build_access_domain_status(AccessDomainStatusInputs {
        user_export_document: find_artifact(artifacts, ARTIFACT_ACCESS_USER_EXPORT_KIND)
            .map(|artifact| &artifact.document),
        team_export_document: find_artifact(artifacts, ARTIFACT_ACCESS_TEAM_EXPORT_KIND)
            .map(|artifact| &artifact.document),
        org_export_document: find_artifact(artifacts, ARTIFACT_ACCESS_ORG_EXPORT_KIND)
            .map(|artifact| &artifact.document),
        service_account_export_document: find_artifact(
            artifacts,
            ARTIFACT_ACCESS_SERVICE_ACCOUNT_EXPORT_KIND,
        )
        .map(|artifact| &artifact.document),
    })
    .map(|domain| {
        attach_domain_freshness(
            domain,
            domain_freshness(
                artifacts,
                &[
                    ARTIFACT_ACCESS_USER_EXPORT_KIND,
                    ARTIFACT_ACCESS_TEAM_EXPORT_KIND,
                    ARTIFACT_ACCESS_ORG_EXPORT_KIND,
                    ARTIFACT_ACCESS_SERVICE_ACCOUNT_EXPORT_KIND,
                ],
            ),
        )
    })
}

fn build_sync_project_status_domain(artifacts: &[StagedArtifact]) -> Option<ProjectDomainStatus> {
    build_sync_domain_status(SyncDomainStatusInputs {
        summary_document: find_artifact(artifacts, ARTIFACT_SYNC_SUMMARY_KIND)
            .map(|artifact| &artifact.document),
        bundle_preflight_document: find_artifact(artifacts, ARTIFACT_BUNDLE_PREFLIGHT_KIND)
            .map(|artifact| &artifact.document),
    })
    .map(|domain| {
        attach_domain_freshness(
            domain,
            domain_freshness(
                artifacts,
                &[ARTIFACT_SYNC_SUMMARY_KIND, ARTIFACT_BUNDLE_PREFLIGHT_KIND],
            ),
        )
    })
}

fn build_project_status_domains(artifacts: &[StagedArtifact]) -> Vec<ProjectDomainStatus> {
    [
        build_dashboard_project_status_domain(artifacts),
        build_datasource_project_status_domain(artifacts),
        build_alert_project_status_domain(artifacts),
        build_access_project_status_domain(artifacts),
        build_sync_project_status_domain(artifacts),
        build_promotion_domain_status(
            find_artifact(artifacts, ARTIFACT_PROMOTION_PREFLIGHT_KIND)
                .map(|artifact| &artifact.document),
        )
        .map(|domain| {
            attach_domain_freshness(
                domain,
                domain_freshness(artifacts, &[ARTIFACT_PROMOTION_PREFLIGHT_KIND]),
            )
        }),
    ]
    .into_iter()
    .flatten()
    .collect()
}

pub(crate) fn build_staged_project_status(artifacts: &[StagedArtifact]) -> ProjectStatus {
    let ages = artifacts
        .iter()
        .flat_map(artifact_input_ages_seconds)
        .collect::<Vec<_>>();
    build_shared_project_status(
        "staged-only",
        PROJECT_DOMAIN_COUNT,
        build_project_status_freshness(project_status_freshness_parts_from_ages(ages.len(), &ages)),
        build_project_status_domains(artifacts),
    )
}
