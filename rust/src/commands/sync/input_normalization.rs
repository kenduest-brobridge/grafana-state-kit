//! Normalization helpers for task-first `grafana-util workspace` workflows.
//!
//! This module is intentionally small and boring: it owns the input assembly
//! and normalization steps that convert repo-local staged inputs into the
//! canonical shapes consumed by scan/test/preview/package workflows.

use std::path::PathBuf;

use super::{
    load_json_array_file, load_json_value, load_sync_bundle_input_artifacts,
    workspace_discovery::DiscoveredChangeInputs, ChangeCheckArgs, ChangeStagedInputsArgs, Result,
    SyncBundleInputSelection,
};
use crate::common::message;
use crate::dashboard::{
    load_dashboard_source, DashboardImportInputFormat, InspectExportInputType,
    LoadedDashboardSource,
};
use crate::project_status::StagedInputs;
use serde_json::Value;

#[derive(Default)]
pub(crate) struct NormalizedChangeDashboardInputs {
    pub(crate) _dashboard_source: Option<LoadedDashboardSource>,
    pub(crate) dashboard_export_dir: Option<PathBuf>,
    pub(crate) dashboard_provisioning_dir: Option<PathBuf>,
}

impl SyncBundleInputSelection {
    pub(super) fn with_discovered_exports(mut self, discovered: &DiscoveredChangeInputs) -> Self {
        if self.dashboard_export_dir.is_none() && self.dashboard_provisioning_dir.is_none() {
            self.dashboard_export_dir = discovered.dashboard_export_dir.clone();
            if self.dashboard_export_dir.is_none() {
                self.dashboard_provisioning_dir = discovered.dashboard_provisioning_dir.clone();
            }
        }
        if self.datasource_export_file.is_none() && self.datasource_provisioning_file.is_none() {
            self.datasource_provisioning_file = discovered.datasource_provisioning_file.clone();
        }
        if self.alert_export_dir.is_none() {
            self.alert_export_dir = discovered.alert_export_dir.clone();
        }
        self
    }
}

fn explicit_exports(inputs: &ChangeStagedInputsArgs) -> SyncBundleInputSelection {
    SyncBundleInputSelection {
        dashboard_export_dir: inputs.dashboard_export_dir.clone(),
        dashboard_provisioning_dir: inputs.dashboard_provisioning_dir.clone(),
        alert_export_dir: inputs.alert_export_dir.clone(),
        datasource_export_file: inputs.datasource_export_file.clone(),
        datasource_provisioning_file: inputs.datasource_provisioning_file.clone(),
        ..Default::default()
    }
}

pub(crate) fn resolve_staged_inputs(
    inputs: &ChangeStagedInputsArgs,
    discovered: &DiscoveredChangeInputs,
) -> StagedInputs {
    let empty = DiscoveredChangeInputs::default();
    let explicit = explicit_exports(inputs);
    // A selected plan source replaces discovery of competing sources. Scan and
    // test can still report multiple explicitly selected artifacts together.
    let explicit_plan = inputs.desired_file.is_some() || inputs.source_bundle.is_some();
    let plan = if explicit_plan || explicit.has_inputs() {
        &empty
    } else {
        discovered
    };
    let access = if inputs.source_bundle.is_some() {
        &empty
    } else {
        discovered
    };
    let exports = if explicit_plan {
        explicit
    } else {
        explicit.with_discovered_exports(discovered)
    };
    let context = if inputs.source_bundle.is_some() {
        discovered
    } else {
        plan
    };
    StagedInputs {
        dashboard_export_dir: exports.dashboard_export_dir,
        dashboard_provisioning_dir: exports.dashboard_provisioning_dir,
        datasource_export_dir: None,
        datasource_export_file: exports.datasource_export_file,
        datasource_provisioning_file: exports.datasource_provisioning_file,
        access_user_export_dir: inputs
            .access_user_export_dir
            .clone()
            .or_else(|| access.access_user_export_dir.clone()),
        access_team_export_dir: inputs
            .access_team_export_dir
            .clone()
            .or_else(|| access.access_team_export_dir.clone()),
        access_org_export_dir: inputs
            .access_org_export_dir
            .clone()
            .or_else(|| access.access_org_export_dir.clone()),
        access_service_account_export_dir: inputs
            .access_service_account_export_dir
            .clone()
            .or_else(|| access.access_service_account_export_dir.clone()),
        desired_file: inputs
            .desired_file
            .clone()
            .or_else(|| plan.desired_file.clone()),
        source_bundle: inputs
            .source_bundle
            .clone()
            .or_else(|| plan.source_bundle.clone()),
        alert_export_dir: exports.alert_export_dir,
        target_inventory: context.target_inventory.clone(),
        availability_file: context.availability_file.clone(),
        mapping_file: context.mapping_file.clone(),
    }
}

pub(crate) fn normalize_change_dashboard_inputs(
    dashboard_export_dir: Option<&PathBuf>,
    dashboard_provisioning_dir: Option<&PathBuf>,
) -> Result<NormalizedChangeDashboardInputs> {
    let mut dashboard_source = None;
    let mut normalized_export_dir = None;
    let mut normalized_provisioning_dir = None;

    if let Some(path) = dashboard_export_dir {
        let resolved = load_dashboard_source(
            path,
            DashboardImportInputFormat::Raw,
            Some(InspectExportInputType::Raw),
            false,
        )?;
        normalized_export_dir = Some(resolved.input_dir.clone());
        dashboard_source = Some(resolved);
    } else if let Some(path) = dashboard_provisioning_dir {
        let resolved =
            load_dashboard_source(path, DashboardImportInputFormat::Provisioning, None, false)?;
        normalized_provisioning_dir = Some(resolved.input_dir.clone());
        dashboard_source = Some(resolved);
    }

    Ok(NormalizedChangeDashboardInputs {
        _dashboard_source: dashboard_source,
        dashboard_export_dir: normalized_export_dir,
        dashboard_provisioning_dir: normalized_provisioning_dir,
    })
}

pub(crate) fn resolve_check_inputs(
    args: &ChangeCheckArgs,
    discovered: &DiscoveredChangeInputs,
) -> StagedInputs {
    let mut inputs = resolve_staged_inputs(&args.inputs, discovered);
    // An explicit preflight can accompany other artifacts in a multi-input test.
    if args.target_inventory.is_some()
        || args.mapping_file.is_some()
        || (args.availability_file.is_some() && !args.fetch_live)
    {
        inputs.source_bundle = inputs
            .source_bundle
            .or_else(|| discovered.source_bundle.clone());
        inputs.target_inventory = discovered.target_inventory.clone();
        inputs.mapping_file = discovered.mapping_file.clone();
        inputs.availability_file = discovered.availability_file.clone();
    } else if args.fetch_live {
        inputs.availability_file = discovered.availability_file.clone();
    }
    inputs.target_inventory = args.target_inventory.clone().or(inputs.target_inventory);
    inputs.availability_file = args.availability_file.clone().or(inputs.availability_file);
    inputs.mapping_file = args.mapping_file.clone().or(inputs.mapping_file);
    inputs
}

pub(super) fn preview_sources(
    inputs: &ChangeStagedInputsArgs,
    discovered: &DiscoveredChangeInputs,
) -> Result<StagedInputs> {
    if inputs.dashboard_export_dir.is_some() && inputs.dashboard_provisioning_dir.is_some() {
        return Err(message(
            "Workspace preview accepts only one dashboard source: --dashboard-export-dir or --dashboard-provisioning-dir.",
        ));
    }
    let has_plan = inputs.desired_file.is_some() || inputs.source_bundle.is_some();
    if (inputs.desired_file.is_some() && inputs.source_bundle.is_some())
        || (has_plan && explicit_exports(inputs).has_inputs())
    {
        return Err(message("Workspace preview accepts one source: --desired-file, --source-bundle, or export/provisioning inputs."));
    }
    Ok(resolve_staged_inputs(inputs, discovered))
}

fn build_change_bundle_specs(selected: &StagedInputs) -> Result<Option<Vec<Value>>> {
    let selection = SyncBundleInputSelection {
        dashboard_export_dir: selected.dashboard_export_dir.clone(),
        dashboard_provisioning_dir: selected.dashboard_provisioning_dir.clone(),
        alert_export_dir: selected.alert_export_dir.clone(),
        datasource_export_file: selected.datasource_export_file.clone(),
        datasource_provisioning_file: selected.datasource_provisioning_file.clone(),
        ..Default::default()
    };
    if !selection.has_inputs() {
        return Ok(None);
    }
    let artifacts = load_sync_bundle_input_artifacts(&selection)?;

    let mut desired_specs = Vec::new();
    desired_specs.extend(artifacts.dashboards);
    desired_specs.extend(artifacts.datasources);
    desired_specs.extend(artifacts.folders);
    desired_specs.extend(artifacts.alerts);
    Ok(Some(desired_specs))
}

pub(crate) fn load_preview_desired_specs(selected: &StagedInputs) -> Result<Vec<Value>> {
    if let Some(path) = selected.desired_file.as_ref() {
        return load_json_array_file(path, "Workspace desired input");
    }
    if let Some(path) = selected.source_bundle.as_ref() {
        let source_bundle = load_json_value(path, "Workspace package input")?;
        let bundle = source_bundle
            .as_object()
            .ok_or_else(|| message("Workspace package input must be a JSON object."))?;
        let mut desired_specs = Vec::new();
        for key in ["dashboards", "datasources", "folders", "alerts"] {
            if let Some(items) = bundle.get(key) {
                desired_specs.extend(super::json::require_json_array(items, key)?.iter().cloned());
            }
        }
        return Ok(desired_specs);
    }
    if let Some(specs) = build_change_bundle_specs(selected)? {
        return Ok(specs);
    }
    Err(message(
        "Workspace preview could not find a staged desired file, workspace package, or staged export/provisioning inputs.",
    ))
}

#[cfg(test)]
mod input_normalization_tests {
    use super::*;
    use crate::common::CliColorChoice;
    use crate::connection::CommonCliArgs;
    use crate::sync::{ChangeInspectArgs, ChangeOutputArgs, SyncOutputFormat};
    use std::fs;
    use tempfile::tempdir;

    fn staged_inputs(
        dashboard_export_dir: Option<&str>,
        dashboard_provisioning_dir: Option<&str>,
    ) -> ChangeStagedInputsArgs {
        ChangeStagedInputsArgs {
            workspace: PathBuf::from("."),
            desired_file: None,
            source_bundle: None,
            dashboard_export_dir: dashboard_export_dir.map(PathBuf::from),
            dashboard_provisioning_dir: dashboard_provisioning_dir.map(PathBuf::from),
            alert_export_dir: None,
            datasource_export_file: None,
            datasource_provisioning_file: None,
            access_user_export_dir: None,
            access_team_export_dir: None,
            access_org_export_dir: None,
            access_service_account_export_dir: None,
        }
    }

    #[test]
    fn resolve_staged_inputs_preserves_access_staged_inputs() {
        let args = ChangeInspectArgs {
            inputs: ChangeStagedInputsArgs {
                workspace: PathBuf::from("."),
                desired_file: None,
                source_bundle: None,
                dashboard_export_dir: None,
                dashboard_provisioning_dir: None,
                alert_export_dir: None,
                datasource_export_file: None,
                datasource_provisioning_file: None,
                access_user_export_dir: Some(PathBuf::from("./access-users")),
                access_team_export_dir: Some(PathBuf::from("./access-teams")),
                access_org_export_dir: Some(PathBuf::from("./access-orgs")),
                access_service_account_export_dir: Some(PathBuf::from("./access-service-accounts")),
            },
            output: ChangeOutputArgs {
                output_format: SyncOutputFormat::Json,
                output_file: None,
                also_stdout: false,
            },
        };

        let overview = resolve_staged_inputs(&args.inputs, &Default::default());

        assert_eq!(
            overview.access_user_export_dir,
            Some(PathBuf::from("./access-users"))
        );
        assert_eq!(
            overview.access_team_export_dir,
            Some(PathBuf::from("./access-teams"))
        );
        assert_eq!(
            overview.access_org_export_dir,
            Some(PathBuf::from("./access-orgs"))
        );
        assert_eq!(
            overview.access_service_account_export_dir,
            Some(PathBuf::from("./access-service-accounts"))
        );
    }

    #[test]
    fn resolve_check_inputs_preserves_access_staged_inputs() {
        let args = ChangeCheckArgs {
            inputs: ChangeStagedInputsArgs {
                workspace: PathBuf::from("."),
                desired_file: None,
                source_bundle: None,
                dashboard_export_dir: None,
                dashboard_provisioning_dir: None,
                alert_export_dir: None,
                datasource_export_file: None,
                datasource_provisioning_file: None,
                access_user_export_dir: Some(PathBuf::from("./access-users")),
                access_team_export_dir: Some(PathBuf::from("./access-teams")),
                access_org_export_dir: Some(PathBuf::from("./access-orgs")),
                access_service_account_export_dir: Some(PathBuf::from("./access-service-accounts")),
            },
            availability_file: None,
            target_inventory: None,
            mapping_file: None,
            fetch_live: false,
            common: CommonCliArgs {
                color: CliColorChoice::Auto,
                profile: None,
                url: String::new(),
                api_token: None,
                username: None,
                password: None,
                prompt_password: false,
                prompt_token: false,
                timeout: crate::connection::DEFAULT_TIMEOUT,
                verify_ssl: false,
            },
            org_id: None,
            output: ChangeOutputArgs {
                output_format: SyncOutputFormat::Json,
                output_file: None,
                also_stdout: false,
            },
        };

        let status = resolve_check_inputs(&args, &Default::default());

        assert_eq!(
            status.access_user_export_dir,
            Some(PathBuf::from("./access-users"))
        );
        assert_eq!(
            status.access_team_export_dir,
            Some(PathBuf::from("./access-teams"))
        );
        assert_eq!(
            status.access_org_export_dir,
            Some(PathBuf::from("./access-orgs"))
        );
        assert_eq!(
            status.access_service_account_export_dir,
            Some(PathBuf::from("./access-service-accounts"))
        );
    }

    #[test]
    fn test_keeps_explicit_preflight_alongside_explicit_exports() {
        use crate::sync::{SyncCliArgs, SyncGroupCommand};
        use clap::Parser;

        let parsed = SyncCliArgs::parse_from([
            "grafana-util",
            "test",
            "--dashboard-export-dir",
            "selected",
            "--target-inventory",
            "target.json",
        ]);
        let SyncGroupCommand::Check(args) = parsed.command else {
            panic!("expected test");
        };
        let discovered = DiscoveredChangeInputs {
            desired_file: Some("stale.json".into()),
            source_bundle: Some("bundle.json".into()),
            target_inventory: Some("stale-target.json".into()),
            ..Default::default()
        };
        let selected = resolve_check_inputs(&args, &discovered);
        assert_eq!(
            selected.dashboard_export_dir,
            args.inputs.dashboard_export_dir
        );
        assert_eq!(selected.source_bundle, discovered.source_bundle);
        assert_eq!(selected.target_inventory, args.target_inventory);
        assert!(selected.desired_file.is_none());
    }

    #[test]
    fn select_preview_dashboard_sources_prefers_explicit_export_input() {
        let inputs = staged_inputs(Some("./dashboards/raw"), None);
        let discovered_provisioning = PathBuf::from("./dashboards/provisioning");
        let selected = preview_sources(
            &inputs,
            &DiscoveredChangeInputs {
                dashboard_provisioning_dir: Some(discovered_provisioning),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(selected.dashboard_export_dir, inputs.dashboard_export_dir);
        assert!(selected.dashboard_provisioning_dir.is_none());
    }

    fn write_nested_dashboard_raw_fixture(root: &std::path::Path) {
        fs::create_dir_all(root).unwrap();
        fs::write(
            root.join("export-metadata.json"),
            serde_json::to_string_pretty(&serde_json::json!({
                "kind": "grafana-utils-dashboard-export-index",
                "schemaVersion": 1,
                "variant": "raw",
                "dashboardCount": 1,
                "indexFile": "index.json",
                "format": "grafana-web-import-preserve-uid",
                "foldersFile": "folders.json"
            }))
            .unwrap(),
        )
        .unwrap();
        fs::write(
            root.join("folders.json"),
            serde_json::to_string_pretty(&serde_json::json!([
                {"uid": "general", "title": "General", "path": "General"}
            ]))
            .unwrap(),
        )
        .unwrap();
        fs::write(
            root.join("cpu-main.json"),
            serde_json::to_string_pretty(&serde_json::json!({
                "dashboard": {
                    "uid": "cpu-main",
                    "title": "CPU Main",
                    "panels": []
                },
                "meta": {"folderUid": "general"}
            }))
            .unwrap(),
        )
        .unwrap();
    }

    #[test]
    fn select_preview_dashboard_sources_prefers_explicit_provisioning_input() {
        let inputs = staged_inputs(None, Some("./dashboards/provisioning"));
        let discovered_export = PathBuf::from("./dashboards/raw");
        let selected = preview_sources(
            &inputs,
            &DiscoveredChangeInputs {
                dashboard_export_dir: Some(discovered_export),
                ..Default::default()
            },
        )
        .unwrap();
        assert!(selected.dashboard_export_dir.is_none());
        assert_eq!(
            selected.dashboard_provisioning_dir,
            inputs.dashboard_provisioning_dir
        );
    }

    #[test]
    fn build_change_bundle_specs_preserves_nested_raw_org_source_paths() {
        let temp = tempdir().unwrap();
        let dashboard_export_dir = temp
            .path()
            .join("dashboards")
            .join("raw")
            .join("org_1_Main_Org")
            .join("raw");
        write_nested_dashboard_raw_fixture(&dashboard_export_dir);
        let inputs = staged_inputs(None, None);

        let selected = preview_sources(
            &inputs,
            &DiscoveredChangeInputs {
                dashboard_export_dir: Some(dashboard_export_dir),
                ..Default::default()
            },
        )
        .unwrap();
        let specs = load_preview_desired_specs(&selected).unwrap();

        let dashboard = specs
            .iter()
            .find(|item| item["kind"] == "dashboard")
            .unwrap();
        assert_eq!(
            dashboard["sourcePath"],
            serde_json::json!("org_1_Main_Org/raw/cpu-main.json")
        );
    }

    #[test]
    fn build_change_bundle_specs_prefers_explicit_datasource_inventory() {
        let temp = tempdir().unwrap();
        let inventory_file = temp.path().join("selected-datasources.json");
        fs::write(
            &inventory_file,
            serde_json::json!([{"uid": "selected", "name": "Selected", "type": "prometheus"}])
                .to_string(),
        )
        .unwrap();
        let mut inputs = staged_inputs(None, None);
        inputs.datasource_export_file = Some(inventory_file);
        let discovered_provisioning = temp.path().join("not-selected.yaml");

        let selected = preview_sources(
            &inputs,
            &DiscoveredChangeInputs {
                datasource_provisioning_file: Some(discovered_provisioning),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(
            selected.datasource_export_file,
            inputs.datasource_export_file
        );
        assert!(selected.datasource_provisioning_file.is_none());
        let specs = load_preview_desired_specs(&selected).unwrap();

        assert_eq!(specs.len(), 1);
        assert_eq!(specs[0]["uid"], serde_json::json!("selected"));
    }

    #[test]
    fn load_preview_desired_specs_prefers_explicit_bundle_over_discovered_desired() {
        let temp = tempdir().unwrap();
        let bundle_file = temp.path().join("selected-bundle.json");
        fs::write(
            &bundle_file,
            super::super::build_sync_source_bundle_document(
                &[serde_json::json!({"kind": "dashboard", "uid": "selected", "body": {"title": "Selected"}})],
                &[], &[], &[], None, None,
            )
            .unwrap()
            .to_string(),
        )
        .unwrap();
        let mut inputs = staged_inputs(None, None);
        inputs.source_bundle = Some(bundle_file);
        let discovered_desired = temp.path().join("not-selected.json");

        let selected = preview_sources(
            &inputs,
            &DiscoveredChangeInputs {
                desired_file: Some(discovered_desired),
                ..Default::default()
            },
        )
        .unwrap();
        let specs = load_preview_desired_specs(&selected).unwrap();

        assert_eq!(specs.len(), 1);
        assert_eq!(specs[0]["uid"], serde_json::json!("selected"));
    }

    #[test]
    fn select_preview_dashboard_sources_rejects_two_explicit_dashboard_inputs() {
        let inputs = staged_inputs(Some("./dashboards/raw"), Some("./dashboards/provisioning"));
        let error = preview_sources(&inputs, &Default::default()).unwrap_err();

        assert_eq!(
            error.to_string(),
            "Workspace preview accepts only one dashboard source: --dashboard-export-dir or --dashboard-provisioning-dir."
        );
    }
}
