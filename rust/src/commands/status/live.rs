//! Live project status runtime orchestration.
//!
//! Responsibilities:
//! - Collect live inventory and include workflows with explicit file inputs.
//! - Aggregate live findings across orgs and score combined freshness/severity.
//! - Emit a stable status document for `project-status` reporting.

#[path = "live_discovery.rs"]
mod live_discovery;
#[path = "live_domains.rs"]
mod live_domains;
#[path = "live_multi_org.rs"]
mod live_multi_org;
#[cfg(test)]
#[path = "live_tests.rs"]
mod tests;

use serde_json::Value;
use std::fs::Metadata;
use std::path::PathBuf;
use std::thread;

use crate::access::build_access_live_read_failed_domain_status;
use crate::alert::build_alert_live_read_failed_domain_status;
use crate::common::{load_json_object_file, message, Result};
use crate::dashboard::build_live_dashboard_read_failed_domain_status;
use crate::datasource::project_status::live::build_live_datasource_read_failed_domain_status;
use crate::project_status::freshness::{
    build_live_project_status_freshness_from_parts, project_status_freshness_parts_from_ages,
    project_status_freshness_parts_from_samples, ProjectStatusFreshnessSample,
};
use crate::project_status::{
    build_project_status, ProjectDomainStatus, ProjectStatus, ProjectStatusFreshness,
};
use crate::project_status_command::support::{
    build_live_project_status_api_client, project_status_live,
};
use crate::project_status_command::ProjectStatusLiveArgs;

use self::live_discovery::build_live_status_discovery;
use self::live_domains::{
    append_live_read_error_next_action, build_live_access_status, build_live_alert_status,
    build_live_dashboard_and_datasource_statuses, build_live_promotion_status,
    build_live_sync_status,
};
use self::live_multi_org::{
    build_live_multi_org_domain_status, build_live_multi_org_domain_status_pair,
    build_scoped_live_org_clients, ScopedLiveOrgClient,
};

const PROJECT_STATUS_LIVE_SCOPE: &str = "live";
const PROJECT_STATUS_LIVE_ALL_ORGS_MODE_SUFFIX: &str = "-all-orgs";
const PROJECT_STATUS_LIVE_ALL_ORGS_AGGREGATE: &str = "multi-org-aggregate";
const PROJECT_STATUS_LIVE_INSTANCE_SOURCE: &str = "api-health";

enum AllOrgScopedClients {
    OrgListFailed(String),
    Scoped(Result<Vec<ScopedLiveOrgClient>>),
}

fn build_dashboard_datasource_statuses_with_optional_all_org_scope(
    client: &crate::http::JsonHttpClient,
    all_org_scope: Option<&AllOrgScopedClients>,
) -> (ProjectDomainStatus, ProjectDomainStatus) {
    match all_org_scope {
        Some(AllOrgScopedClients::Scoped(Ok(clients))) if !clients.is_empty() => {
            build_live_multi_org_domain_status_pair(
                clients,
                build_live_dashboard_and_datasource_statuses,
            )
            .unwrap_or_else(|error| {
                (
                    append_live_read_error_next_action(
                        build_live_dashboard_read_failed_domain_status(
                            "live-dashboard-search",
                            "restore dashboard/org read access, then re-run live status --all-orgs",
                        ),
                        &error,
                    ),
                    append_live_read_error_next_action(
                        build_live_datasource_read_failed_domain_status(
                            "live-datasource-list",
                            "restore datasource/org read access, then re-run live status --all-orgs",
                        ),
                        &error,
                    ),
                )
            })
        }
        Some(AllOrgScopedClients::Scoped(Ok(_))) | None => {
            build_live_dashboard_and_datasource_statuses(client)
        }
        Some(AllOrgScopedClients::Scoped(Err(error))) => (
            append_live_read_error_next_action(
                build_live_dashboard_read_failed_domain_status(
                    "live-dashboard-search",
                    "restore dashboard/org read access, then re-run live status --all-orgs",
                ),
                error,
            ),
            append_live_read_error_next_action(
                build_live_datasource_read_failed_domain_status(
                    "live-datasource-list",
                    "restore datasource/org read access, then re-run live status --all-orgs",
                ),
                error,
            ),
        ),
        Some(AllOrgScopedClients::OrgListFailed(error)) => (
            append_live_read_error_next_action(
                build_live_dashboard_read_failed_domain_status(
                    "live-org-list",
                    "restore org list access, then re-run live status --all-orgs",
                ),
                error,
            ),
            append_live_read_error_next_action(
                build_live_datasource_read_failed_domain_status(
                    "live-org-list",
                    "restore org list access, then re-run live status --all-orgs",
                ),
                error,
            ),
        ),
    }
}

fn build_status_with_optional_all_org_scope<F, G>(
    root_client: &crate::http::JsonHttpClient,
    all_org_scope: Option<&AllOrgScopedClients>,
    mut build_status: F,
    build_read_failed: G,
    domain_source: &str,
    domain_action: &str,
) -> ProjectDomainStatus
where
    F: FnMut(&crate::http::JsonHttpClient) -> ProjectDomainStatus,
    G: Fn(&str, &str) -> ProjectDomainStatus,
{
    match all_org_scope {
        Some(AllOrgScopedClients::Scoped(Ok(clients))) if !clients.is_empty() => {
            build_live_multi_org_domain_status(clients, build_status).unwrap_or_else(|error| {
                append_live_read_error_next_action(
                    build_read_failed(domain_source, domain_action),
                    error,
                )
            })
        }
        Some(AllOrgScopedClients::Scoped(Ok(_))) | None => build_status(root_client),
        Some(AllOrgScopedClients::Scoped(Err(error))) => append_live_read_error_next_action(
            build_read_failed(domain_source, domain_action),
            error,
        ),
        Some(AllOrgScopedClients::OrgListFailed(error)) => append_live_read_error_next_action(
            build_read_failed(
                "live-org-list",
                "restore org list access, then re-run live status --all-orgs",
            ),
            error,
        ),
    }
}

fn load_optional_project_status_document_with_metadata(
    path: Option<&PathBuf>,
    label: &str,
) -> Result<Option<(Value, Metadata)>> {
    path.map(|path| {
        let document = load_json_object_file(path, label).map_err(|error| match error {
            crate::common::GrafanaCliError::Io(_) | crate::common::GrafanaCliError::Json(_) => {
                error.with_context(format!("{label} {}", path.display()))
            }
            _ => error,
        })?;
        let metadata = std::fs::metadata(path)
            .map_err(|error| message(format!("Failed to stat {}: {}", path.display(), error)))?;
        Ok((document, metadata))
    })
    .transpose()
}

fn stamp_live_domain_freshness(
    mut domain: ProjectDomainStatus,
    samples: &[ProjectStatusFreshnessSample<'_>],
) -> ProjectDomainStatus {
    let freshness = if samples.is_empty() {
        project_status_freshness_parts_from_ages(domain.source_kinds.len(), &[])
    } else {
        project_status_freshness_parts_from_samples(samples)
    };
    domain.freshness = build_live_project_status_freshness_from_parts(freshness);
    domain
}

fn build_live_overall_freshness(domains: &[ProjectDomainStatus]) -> ProjectStatusFreshness {
    let mut ages = Vec::new();
    let mut source_count = 0usize;
    for domain in domains {
        source_count += domain.freshness.source_count;
        if let Some(age) = domain.freshness.newest_age_seconds {
            ages.push(age);
        }
        if let Some(age) = domain.freshness.oldest_age_seconds {
            ages.push(age);
        }
    }
    build_live_project_status_freshness_from_parts(project_status_freshness_parts_from_ages(
        source_count,
        &ages,
    ))
}

pub(crate) fn build_live_project_status(args: &ProjectStatusLiveArgs) -> Result<ProjectStatus> {
    let api = build_live_project_status_api_client(args)?;
    let client = api.http_client().clone();
    let sync_summary_document = load_optional_project_status_document_with_metadata(
        args.sync_summary_file.as_ref(),
        "Project status sync summary input",
    )?;
    let bundle_preflight_document = load_optional_project_status_document_with_metadata(
        args.bundle_preflight_file.as_ref(),
        "Project status bundle preflight input",
    )?;
    let promotion_summary_document = load_optional_project_status_document_with_metadata(
        args.promotion_summary_file.as_ref(),
        "Project status promotion summary input",
    )?;
    let promotion_mapping_document = load_optional_project_status_document_with_metadata(
        args.mapping_file.as_ref(),
        "Project status mapping input",
    )?;
    let availability_document = load_optional_project_status_document_with_metadata(
        args.availability_file.as_ref(),
        "Project status availability input",
    )?;
    let all_org_scoped_clients = if args.all_orgs {
        Some(match project_status_live::list_visible_orgs(&client) {
            Ok(orgs) if orgs.is_empty() => AllOrgScopedClients::Scoped(Ok(Vec::new())),
            Ok(orgs) => AllOrgScopedClients::Scoped(build_scoped_live_org_clients(&api, &orgs)),
            Err(error) => {
                AllOrgScopedClients::OrgListFailed(project_status_live::read_diagnostic(&error))
            }
        })
    } else {
        None
    };
    let ((dashboard_status, datasource_status), alert_status, access_status, discovery) =
        thread::scope(|scope| {
            let dashboard_datasource_handle = scope.spawn(|| {
                build_dashboard_datasource_statuses_with_optional_all_org_scope(
                    &client,
                    all_org_scoped_clients.as_ref(),
                )
            });
            let alert_handle = scope.spawn(|| {
                build_status_with_optional_all_org_scope(
                    &client,
                    all_org_scoped_clients.as_ref(),
                    build_live_alert_status,
                    build_alert_live_read_failed_domain_status,
                    "alert",
                    "restore alert/org read access, then re-run live status --all-orgs",
                )
            });
            let access_handle = scope.spawn(|| {
                build_status_with_optional_all_org_scope(
                    &client,
                    all_org_scoped_clients.as_ref(),
                    build_live_access_status,
                    build_access_live_read_failed_domain_status,
                    "grafana-utils-access-live-org-users",
                    "restore access/org read access, then re-run live status --all-orgs",
                )
            });
            let discovery_handle = scope.spawn(|| build_live_status_discovery(&client));

            (
                dashboard_datasource_handle
                    .join()
                    .expect("live dashboard/datasource status collector panicked"),
                alert_handle
                    .join()
                    .expect("live alert status collector panicked"),
                access_handle
                    .join()
                    .expect("live access status collector panicked"),
                discovery_handle
                    .join()
                    .expect("live discovery collector panicked"),
            )
        });
    let mut domains = vec![
        dashboard_status,
        datasource_status,
        alert_status,
        access_status,
    ];
    if sync_summary_document.is_some() || bundle_preflight_document.is_some() {
        domains.push(build_live_sync_status(
            sync_summary_document.as_ref().map(|(document, _)| document),
            bundle_preflight_document
                .as_ref()
                .map(|(document, _)| document),
            sync_summary_document.as_ref().map(|(_, metadata)| metadata),
            bundle_preflight_document
                .as_ref()
                .map(|(_, metadata)| metadata),
        ));
    }
    if promotion_summary_document.is_some()
        || promotion_mapping_document.is_some()
        || availability_document.is_some()
    {
        domains.push(build_live_promotion_status(
            promotion_summary_document
                .as_ref()
                .map(|(document, _)| document),
            promotion_mapping_document
                .as_ref()
                .map(|(document, _)| document),
            availability_document.as_ref().map(|(document, _)| document),
            promotion_summary_document
                .as_ref()
                .map(|(_, metadata)| metadata),
            promotion_mapping_document
                .as_ref()
                .map(|(_, metadata)| metadata),
            availability_document.as_ref().map(|(_, metadata)| metadata),
        ));
    }
    let overall_freshness = build_live_overall_freshness(&domains);
    let mut status = build_project_status(
        PROJECT_STATUS_LIVE_SCOPE,
        domains.len(),
        overall_freshness,
        domains,
    );
    status.discovery = Some(discovery);
    Ok(status)
}
