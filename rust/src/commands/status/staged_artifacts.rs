//! Staged artifact loading and builder helpers.

use super::staged_support::{
    load_access_export_records, load_json_array_value, load_json_object_value,
    load_object_from_value, object_field_count, staged_inputs, value_is_truthy,
};
use crate::access::{
    ACCESS_EXPORT_KIND_ORGS, ACCESS_EXPORT_KIND_SERVICE_ACCOUNTS, ACCESS_EXPORT_KIND_TEAMS,
    ACCESS_EXPORT_KIND_USERS, ACCESS_ORG_EXPORT_FILENAME, ACCESS_SERVICE_ACCOUNT_EXPORT_FILENAME,
    ACCESS_TEAM_EXPORT_FILENAME, ACCESS_USER_EXPORT_FILENAME,
};
use crate::common::{message, Result};
use crate::dashboard::{
    build_export_inspection_summary_document, build_export_inspection_summary_for_variant,
    PROVISIONING_EXPORT_SUBDIR, RAW_EXPORT_SUBDIR,
};
use crate::datasource::{load_datasource_export_root_manifest, DatasourceExportRootScopeKind};
use crate::project_status::StagedInputs;
use crate::sync::{
    build_sync_bundle_preflight_document, build_sync_promotion_preflight_document,
    build_sync_summary_document, load_datasource_provisioning_records,
};
use serde::Serialize;
use serde_json::{Map, Value};
use std::collections::BTreeSet;
use std::path::Path;

pub const STAGED_SCHEMA_VERSION: i64 = 1;
pub const ARTIFACT_DASHBOARD_EXPORT_KIND: &str = "dashboard-export";
pub const ARTIFACT_DATASOURCE_EXPORT_KIND: &str = "datasource-export";
pub const ARTIFACT_ALERT_EXPORT_KIND: &str = "alert-export";
pub const ARTIFACT_ACCESS_USER_EXPORT_KIND: &str = ACCESS_EXPORT_KIND_USERS;
pub const ARTIFACT_ACCESS_TEAM_EXPORT_KIND: &str = ACCESS_EXPORT_KIND_TEAMS;
pub const ARTIFACT_ACCESS_ORG_EXPORT_KIND: &str = ACCESS_EXPORT_KIND_ORGS;
pub const ARTIFACT_ACCESS_SERVICE_ACCOUNT_EXPORT_KIND: &str = ACCESS_EXPORT_KIND_SERVICE_ACCOUNTS;
pub const ARTIFACT_SYNC_SUMMARY_KIND: &str = "sync-summary";
pub const ARTIFACT_BUNDLE_PREFLIGHT_KIND: &str = "bundle-preflight";
pub const ARTIFACT_PROMOTION_PREFLIGHT_KIND: &str = "promotion-preflight";
pub const DATASOURCE_EXPORT_METADATA_FILENAME: &str = "export-metadata.json";

/// Stable input field used by staged artifact entries.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StagedInputField {
    pub name: String,
    pub value: String,
}

/// Stable staged artifact entry.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StagedArtifact {
    pub kind: String,
    pub title: String,
    pub inputs: Vec<StagedInputField>,
    pub document: Value,
}

#[derive(Default)]
pub(crate) struct StagedInputOverrides<'a> {
    pub(crate) availability: Option<&'a Value>,
    pub(crate) extra_artifacts: &'a [StagedArtifact],
}

fn bundle_context_required(args: &StagedInputs) -> bool {
    args.source_bundle.is_some()
        || args.target_inventory.is_some()
        || args.mapping_file.is_some()
        || args.availability_file.is_some()
}

fn validate_bundle_context(args: &StagedInputs) -> Result<()> {
    if !bundle_context_required(args) {
        return Ok(());
    }
    if args.source_bundle.is_none() || args.target_inventory.is_none() {
        return Err(message(
            "Overview bundle and promotion preflights require both --source-bundle and --target-inventory.",
        ));
    }
    Ok(())
}

fn build_dashboard_artifact(
    path: &Path,
    input_name: &str,
    title: &str,
    expected_variant: &str,
) -> Result<StagedArtifact> {
    let summary = build_export_inspection_summary_for_variant(path, expected_variant)?;
    let document = serde_json::to_value(build_export_inspection_summary_document(&summary))?;
    Ok(StagedArtifact {
        kind: ARTIFACT_DASHBOARD_EXPORT_KIND.to_string(),
        title: title.to_string(),
        inputs: staged_inputs(&[(input_name, path.display().to_string())]),
        document,
    })
}

fn build_access_export_artifact(
    path: &Path,
    payload_filename: &str,
    kind: &str,
    title: &str,
) -> Result<StagedArtifact> {
    let records = load_access_export_records(
        path,
        payload_filename,
        kind,
        "Overview access export bundle",
    )?;
    let document = Value::Object(Map::from_iter([
        ("kind".to_string(), Value::String(kind.to_string())),
        (
            "schemaVersion".to_string(),
            Value::Number(STAGED_SCHEMA_VERSION.into()),
        ),
        (
            "summary".to_string(),
            Value::Object(Map::from_iter([(
                "recordCount".to_string(),
                Value::Number((records.len() as i64).into()),
            )])),
        ),
        (
            "records".to_string(),
            Value::Array(records.into_iter().map(Value::Object).collect()),
        ),
    ]));
    Ok(StagedArtifact {
        kind: kind.to_string(),
        title: title.to_string(),
        inputs: staged_inputs(&[("exportDir", path.display().to_string())]),
        document,
    })
}

fn build_datasource_artifact(
    title: &str,
    input_name: &str,
    input_value: &Path,
    raw_datasources: Vec<Value>,
) -> Result<StagedArtifact> {
    let datasource_count = raw_datasources.len();
    let mut org_ids = BTreeSet::new();
    let mut types = BTreeSet::new();
    let mut default_count = 0usize;
    for item in &raw_datasources {
        let datasource = item.as_object().cloned().ok_or_else(|| {
            message(format!(
                "Overview datasource inventory entry must be a JSON object: {}",
                input_value.display()
            ))
        })?;
        let org_id = datasource
            .get("orgId")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim()
            .to_string();
        let org_name = datasource
            .get("org")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim()
            .to_string();
        let org_key = if !org_id.is_empty() { org_id } else { org_name };
        if !org_key.is_empty() {
            org_ids.insert(org_key);
        }
        let datasource_type = datasource
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim()
            .to_string();
        if !datasource_type.is_empty() {
            types.insert(datasource_type);
        }
        if value_is_truthy(datasource.get("isDefault")) {
            default_count += 1;
        }
    }

    let document = Value::Object(Map::from_iter([
        (
            "kind".to_string(),
            Value::String(ARTIFACT_DATASOURCE_EXPORT_KIND.to_string()),
        ),
        (
            "schemaVersion".to_string(),
            Value::Number(STAGED_SCHEMA_VERSION.into()),
        ),
        (
            "summary".to_string(),
            Value::Object(Map::from_iter([
                (
                    "datasourceCount".to_string(),
                    Value::Number((datasource_count as i64).into()),
                ),
                (
                    "orgCount".to_string(),
                    Value::Number((org_ids.len() as i64).into()),
                ),
                (
                    "defaultCount".to_string(),
                    Value::Number((default_count as i64).into()),
                ),
                (
                    "typeCount".to_string(),
                    Value::Number((types.len() as i64).into()),
                ),
            ])),
        ),
        ("datasources".to_string(), Value::Array(raw_datasources)),
    ]));

    Ok(StagedArtifact {
        kind: ARTIFACT_DATASOURCE_EXPORT_KIND.to_string(),
        title: title.to_string(),
        inputs: staged_inputs(&[(input_name, input_value.display().to_string())]),
        document,
    })
}

fn build_datasource_export_artifact(path: &Path) -> Result<StagedArtifact> {
    let metadata_path = path.join(DATASOURCE_EXPORT_METADATA_FILENAME);
    let manifest = load_datasource_export_root_manifest(&metadata_path).map_err(|_| {
        message(format!(
            "Overview datasource export root is not supported: {}",
            metadata_path.display()
        ))
    })?;
    if !matches!(
        manifest.scope_kind,
        DatasourceExportRootScopeKind::OrgRoot
            | DatasourceExportRootScopeKind::AllOrgsRoot
            | DatasourceExportRootScopeKind::WorkspaceRoot
    ) {
        return Err(message(format!(
            "Overview datasource export root is not supported: {}",
            metadata_path.display()
        )));
    }

    let datasources_file = manifest.metadata.datasources_file.as_str();
    let datasources_path = path.join(datasources_file);
    let raw_datasources =
        load_json_array_value(&datasources_path, "Overview datasource inventory")?;
    build_datasource_artifact("Datasource export", "exportDir", path, raw_datasources)
}

fn build_datasource_provisioning_artifact(path: &Path) -> Result<StagedArtifact> {
    build_datasource_artifact(
        "Datasource provisioning",
        "datasourceProvisioningFile",
        path,
        load_datasource_provisioning_records(path)?,
    )
}

fn build_sync_summary_artifact(path: &Path) -> Result<StagedArtifact> {
    let raw_specs = load_json_array_value(path, "Overview desired sync input")?;
    let document = build_sync_summary_document(&raw_specs)?;
    Ok(StagedArtifact {
        kind: ARTIFACT_SYNC_SUMMARY_KIND.to_string(),
        title: "Sync summary".to_string(),
        inputs: staged_inputs(&[("desiredFile", path.display().to_string())]),
        document,
    })
}

fn build_access_user_export_artifact(path: &Path) -> Result<StagedArtifact> {
    build_access_export_artifact(
        path,
        ACCESS_USER_EXPORT_FILENAME,
        ARTIFACT_ACCESS_USER_EXPORT_KIND,
        "Access user export",
    )
}

fn build_access_team_export_artifact(path: &Path) -> Result<StagedArtifact> {
    build_access_export_artifact(
        path,
        ACCESS_TEAM_EXPORT_FILENAME,
        ARTIFACT_ACCESS_TEAM_EXPORT_KIND,
        "Access team export",
    )
}

fn build_access_org_export_artifact(path: &Path) -> Result<StagedArtifact> {
    build_access_export_artifact(
        path,
        ACCESS_ORG_EXPORT_FILENAME,
        ARTIFACT_ACCESS_ORG_EXPORT_KIND,
        "Access org export",
    )
}

fn build_access_service_account_export_artifact(path: &Path) -> Result<StagedArtifact> {
    build_access_export_artifact(
        path,
        ACCESS_SERVICE_ACCOUNT_EXPORT_FILENAME,
        ARTIFACT_ACCESS_SERVICE_ACCOUNT_EXPORT_KIND,
        "Access service-account export",
    )
}

fn build_dashboard_export_artifact(path: &Path) -> Result<StagedArtifact> {
    build_dashboard_artifact(path, "exportDir", "Dashboard export", RAW_EXPORT_SUBDIR)
}

fn build_dashboard_provisioning_artifact(path: &Path) -> Result<StagedArtifact> {
    build_dashboard_artifact(
        path,
        "dashboardProvisioningDir",
        "Dashboard provisioning",
        PROVISIONING_EXPORT_SUBDIR,
    )
}

fn build_alert_export_artifact(path: &Path) -> Result<StagedArtifact> {
    let index_path = path.join("index.json");
    let root_index = load_object_from_value(&index_path, "Overview alert export index")?;
    if root_index.get("schemaVersion").and_then(Value::as_i64)
        != Some(crate::alert::TOOL_SCHEMA_VERSION)
        || root_index.get("apiVersion").and_then(Value::as_i64)
            != Some(crate::alert::TOOL_API_VERSION)
        || root_index.get("kind").and_then(Value::as_str) != Some(crate::alert::ROOT_INDEX_KIND)
    {
        return Err(message(format!(
            "Overview alert export root is not supported: {}",
            index_path.display()
        )));
    }

    let document = Value::Object(Map::from_iter([
        (
            "kind".to_string(),
            Value::String(ARTIFACT_ALERT_EXPORT_KIND.to_string()),
        ),
        (
            "schemaVersion".to_string(),
            Value::Number(STAGED_SCHEMA_VERSION.into()),
        ),
        (
            "summary".to_string(),
            Value::Object(Map::from_iter([
                (
                    "ruleCount".to_string(),
                    Value::Number((object_field_count(&root_index, "rules") as i64).into()),
                ),
                (
                    "contactPointCount".to_string(),
                    Value::Number(
                        (object_field_count(&root_index, "contact-points") as i64).into(),
                    ),
                ),
                (
                    "muteTimingCount".to_string(),
                    Value::Number((object_field_count(&root_index, "mute-timings") as i64).into()),
                ),
                (
                    "policyCount".to_string(),
                    Value::Number((object_field_count(&root_index, "policies") as i64).into()),
                ),
                (
                    "templateCount".to_string(),
                    Value::Number((object_field_count(&root_index, "templates") as i64).into()),
                ),
            ])),
        ),
        (
            "rules".to_string(),
            Value::Array(
                root_index
                    .get("rules")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default(),
            ),
        ),
        (
            "contactPoints".to_string(),
            Value::Array(
                root_index
                    .get("contact-points")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default(),
            ),
        ),
        (
            "muteTimings".to_string(),
            Value::Array(
                root_index
                    .get("mute-timings")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default(),
            ),
        ),
        (
            "policies".to_string(),
            Value::Array(
                root_index
                    .get("policies")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default(),
            ),
        ),
        (
            "templates".to_string(),
            Value::Array(
                root_index
                    .get("templates")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default(),
            ),
        ),
    ]));

    Ok(StagedArtifact {
        kind: ARTIFACT_ALERT_EXPORT_KIND.to_string(),
        title: "Alert export".to_string(),
        inputs: staged_inputs(&[("exportDir", path.display().to_string())]),
        document,
    })
}

fn build_bundle_preflight_artifact(
    source_bundle: &Path,
    target_inventory: &Path,
    availability_file: Option<&Path>,
    availability: Option<&Value>,
) -> Result<StagedArtifact> {
    let source_bundle_document =
        load_json_object_value(source_bundle, "Overview source bundle input")?;
    let target_inventory_document =
        load_json_object_value(target_inventory, "Overview target inventory input")?;
    let availability_document = match (availability, availability_file) {
        (Some(document), _) => Some(document.clone()),
        (None, Some(path)) => Some(load_json_object_value(path, "Overview availability input")?),
        (None, None) => None,
    };
    let document = build_sync_bundle_preflight_document(
        &source_bundle_document,
        &target_inventory_document,
        availability_document.as_ref(),
    )?;
    let mut inputs = vec![
        StagedInputField {
            name: "sourceBundle".to_string(),
            value: source_bundle.display().to_string(),
        },
        StagedInputField {
            name: "targetInventory".to_string(),
            value: target_inventory.display().to_string(),
        },
    ];
    if let Some(path) = availability_file {
        inputs.push(StagedInputField {
            name: "availabilityFile".to_string(),
            value: path.display().to_string(),
        });
    }
    if availability.is_some() {
        inputs.push(StagedInputField {
            name: "availabilitySource".to_string(),
            value: "live".to_string(),
        });
    }
    Ok(StagedArtifact {
        kind: ARTIFACT_BUNDLE_PREFLIGHT_KIND.to_string(),
        title: "Sync bundle preflight".to_string(),
        inputs,
        document,
    })
}

fn build_promotion_preflight_artifact(
    source_bundle: &Path,
    target_inventory: &Path,
    mapping_file: Option<&Path>,
    availability_file: Option<&Path>,
    availability: Option<&Value>,
) -> Result<StagedArtifact> {
    let source_bundle_document =
        load_json_object_value(source_bundle, "Overview source bundle input")?;
    let target_inventory_document =
        load_json_object_value(target_inventory, "Overview target inventory input")?;
    let mapping_document = match mapping_file {
        None => None,
        Some(path) => Some(load_json_object_value(
            path,
            "Overview promotion mapping input",
        )?),
    };
    let availability_document = match (availability, availability_file) {
        (Some(document), _) => Some(document.clone()),
        (None, Some(path)) => Some(load_json_object_value(path, "Overview availability input")?),
        (None, None) => None,
    };
    let document = build_sync_promotion_preflight_document(
        &source_bundle_document,
        &target_inventory_document,
        availability_document.as_ref(),
        mapping_document.as_ref(),
    )?;
    let mut inputs = vec![
        StagedInputField {
            name: "sourceBundle".to_string(),
            value: source_bundle.display().to_string(),
        },
        StagedInputField {
            name: "targetInventory".to_string(),
            value: target_inventory.display().to_string(),
        },
    ];
    if let Some(path) = mapping_file {
        inputs.push(StagedInputField {
            name: "mappingFile".to_string(),
            value: path.display().to_string(),
        });
    }
    if let Some(path) = availability_file {
        inputs.push(StagedInputField {
            name: "availabilityFile".to_string(),
            value: path.display().to_string(),
        });
    }
    if availability.is_some() {
        inputs.push(StagedInputField {
            name: "availabilitySource".to_string(),
            value: "live".to_string(),
        });
    }
    Ok(StagedArtifact {
        kind: ARTIFACT_PROMOTION_PREFLIGHT_KIND.to_string(),
        title: "Sync promotion preflight".to_string(),
        inputs,
        document,
    })
}

pub(crate) fn build_staged_artifacts(args: &StagedInputs) -> Result<Vec<StagedArtifact>> {
    build_staged_artifacts_with_inputs(args, &StagedInputOverrides::default())
}

pub(crate) fn build_staged_artifacts_with_inputs(
    args: &StagedInputs,
    inputs: &StagedInputOverrides<'_>,
) -> Result<Vec<StagedArtifact>> {
    if !args.has_sources() && !bundle_context_required(args) && inputs.extra_artifacts.is_empty() {
        return Err(message("Overview requires at least one input artifact."));
    }
    validate_bundle_context(args)?;

    let mut artifacts = Vec::new();
    if let Some(path) = args.dashboard_export_dir.as_deref() {
        artifacts.push(build_dashboard_export_artifact(path)?);
    }
    if let Some(path) = args.dashboard_provisioning_dir.as_deref() {
        artifacts.push(build_dashboard_provisioning_artifact(path)?);
    }
    if let Some(path) = args.datasource_export_file.as_deref() {
        artifacts.push(build_datasource_artifact(
            "Datasource inventory",
            "datasourceExportFile",
            path,
            load_json_array_value(path, "Overview datasource inventory input")?,
        )?);
    } else if let Some(path) = args.datasource_provisioning_file.as_deref() {
        artifacts.push(build_datasource_provisioning_artifact(path)?);
    } else if let Some(path) = args.datasource_export_dir.as_deref() {
        artifacts.push(build_datasource_export_artifact(path)?);
    }
    if let Some(path) = args.access_user_export_dir.as_deref() {
        artifacts.push(build_access_user_export_artifact(path)?);
    }
    if let Some(path) = args.access_team_export_dir.as_deref() {
        artifacts.push(build_access_team_export_artifact(path)?);
    }
    if let Some(path) = args.access_org_export_dir.as_deref() {
        artifacts.push(build_access_org_export_artifact(path)?);
    }
    if let Some(path) = args.access_service_account_export_dir.as_deref() {
        artifacts.push(build_access_service_account_export_artifact(path)?);
    }
    if let Some(path) = args.desired_file.as_deref() {
        artifacts.push(build_sync_summary_artifact(path)?);
    }
    if let Some(path) = args.alert_export_dir.as_deref() {
        artifacts.push(build_alert_export_artifact(path)?);
    }
    if let (Some(source_bundle), Some(target_inventory)) = (
        args.source_bundle.as_deref(),
        args.target_inventory.as_deref(),
    ) {
        artifacts.push(build_bundle_preflight_artifact(
            source_bundle,
            target_inventory,
            args.availability_file.as_deref(),
            inputs.availability,
        )?);
        if args.mapping_file.is_some() {
            artifacts.push(build_promotion_preflight_artifact(
                source_bundle,
                target_inventory,
                args.mapping_file.as_deref(),
                args.availability_file.as_deref(),
                inputs.availability,
            )?);
        }
    }
    artifacts.extend_from_slice(inputs.extra_artifacts);
    Ok(artifacts)
}
