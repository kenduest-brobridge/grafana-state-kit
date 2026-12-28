//! Import-focused dashboard regression tests.
#![allow(unused_imports)]

use super::dashboard_rust_tests::{
    make_basic_common_args, make_common_args, make_import_args,
    with_dashboard_import_live_preflight, write_basic_raw_export,
    write_combined_export_root_metadata,
};
use super::test_support;
use super::test_support::{
    build_import_auth_context, import_dashboards_with_org_clients, import_dashboards_with_request,
    ImportArgs, EXPORT_METADATA_FILENAME, TOOL_SCHEMA_VERSION,
};
use crate::common::GrafanaCliError;
use crate::dashboard::import_lookup::resolve_source_dashboard_folder_path;
use crate::dashboard::import_validation::{
    discover_export_org_import_scopes, validate_dashboard_import_dependencies_with_request,
};
use serde_json::{json, Value};
use std::fs;
use std::path::Path;
use tempfile::tempdir;

#[cfg(test)]
#[path = "import_routed_scope_rust_tests.rs"]
mod import_routed_scope_rust_tests;

#[cfg(test)]
#[path = "import_routed_reporting_rust_tests.rs"]
mod import_routed_reporting_rust_tests;

#[test]
fn empty_export_org_uses_metadata_without_creating_a_missing_target() {
    let temp = tempdir().unwrap();
    let raw = temp.path().join("org_2_Ops/raw");
    fs::create_dir_all(&raw).unwrap();
    fs::write(raw.join("index.json"), "[]").unwrap();
    fs::write(
        raw.join(EXPORT_METADATA_FILENAME),
        json!({
            "kind": "grafana-utils-dashboard-export-index",
            "schemaVersion": TOOL_SCHEMA_VERSION, "variant": "raw",
            "dashboardCount": 0, "indexFile": "index.json", "orgId": "2", "org": "Ops"
        })
        .to_string(),
    )
    .unwrap();
    let mut args = make_import_args(temp.path().to_path_buf());
    args.use_export_org = true;
    args.create_missing_orgs = true;
    args.dry_run = false;
    let scopes = discover_export_org_import_scopes(&args).unwrap();
    assert_eq!(scopes[0].source_org_id, 2);
    assert_eq!(scopes[0].source_org_name, "Ops");
    let count = test_support::import::import_dashboards_by_export_org_with_request(
        |method, _, _, _| {
            assert_eq!(method, reqwest::Method::GET);
            Ok(Some(json!([])))
        },
        |_, _| panic!("empty scope dispatched"),
        |_, _| unreachable!(),
        &args,
    )
    .unwrap();
    assert_eq!(count, 0);
    fs::write(raw.join("old.json"), r#"{"dashboard":{"uid":"old"}}"#).unwrap();
    assert!(discover_export_org_import_scopes(&args).is_err());
    let direct = make_import_args(raw.clone());
    let error = import_dashboards_with_request(
        |_, _, _, _| panic!("stale dashboard must be rejected locally"),
        &direct,
    )
    .unwrap_err();
    assert!(error.to_string().contains("zero dashboards"));
    fs::remove_file(raw.join("old.json")).unwrap();
    write_combined_export_root_metadata(temp.path(), &[("2", "Ops", "org_2_Ops")]);
    assert!(discover_export_org_import_scopes(&args).is_err());
}

#[test]
fn empty_export_org_list_needs_matching_root_index() {
    let temp = tempdir().unwrap();
    let mut args = make_import_args(temp.path().to_path_buf());
    args.use_export_org = true;
    let mut metadata = json!({
        "kind": crate::dashboard::ROOT_INDEX_KIND, "schemaVersion": TOOL_SCHEMA_VERSION,
        "variant": "root", "scopeKind": "all-orgs-root", "dashboardCount": 0,
        "orgCount": 0, "orgs": [], "indexFile": "index.json"
    });
    fs::write(
        temp.path().join(EXPORT_METADATA_FILENAME),
        metadata.to_string(),
    )
    .unwrap();
    assert!(discover_export_org_import_scopes(&args).is_err());
    metadata["items"] = json!([]);
    fs::write(temp.path().join("index.json"), metadata.to_string()).unwrap();
    assert!(discover_export_org_import_scopes(&args).unwrap().is_empty());
    args.only_org_id = vec![1];
    assert!(discover_export_org_import_scopes(&args).is_err());
}

#[test]
fn discover_export_org_import_scopes_reports_json_error_for_invalid_index_file() {
    let temp = tempdir().unwrap();
    let input_dir = temp.path().join("imports");
    let raw_dir = input_dir.join("org_1").join("raw");
    fs::create_dir_all(&raw_dir).unwrap();
    fs::write(raw_dir.join("index.json"), "[").unwrap();

    let mut args = super::dashboard_rust_tests::make_import_args(input_dir);
    args.use_export_org = true;

    let error = discover_export_org_import_scopes(&args).unwrap_err();
    assert!(matches!(error, GrafanaCliError::Json(_)));
}

#[test]
fn discover_export_org_import_scopes_resolves_repo_root_git_sync_raw_tree() {
    let temp = tempdir().unwrap();
    let repo_root = temp.path();
    fs::create_dir_all(repo_root.join(".git")).unwrap();
    let raw_dir = repo_root.join("dashboards/git-sync/raw/org_1/raw");
    fs::create_dir_all(&raw_dir).unwrap();
    super::dashboard_rust_tests::write_basic_raw_export(
        &raw_dir,
        "1",
        "Main Org",
        "cpu-main",
        "CPU Main",
        "prom-main",
        "prometheus",
        "timeseries",
        "infra",
        "Infra",
        "expr",
        "up",
    );

    let mut args = super::dashboard_rust_tests::make_import_args(repo_root.to_path_buf());
    args.use_export_org = true;

    let scopes = discover_export_org_import_scopes(&args).unwrap();
    assert_eq!(scopes.len(), 1);
    assert_eq!(scopes[0].source_org_id, 1);
    assert_eq!(scopes[0].source_org_name, "Main Org");
    assert_eq!(scopes[0].input_dir, raw_dir);
}

#[test]
fn resolve_source_dashboard_folder_path_reports_validation_error_for_unrelated_path() {
    let temp = tempdir().unwrap();
    let input_dir = temp.path().join("imports");
    fs::create_dir_all(&input_dir).unwrap();
    let dashboard_file = temp.path().join("other").join("dash.json");
    let folders_by_uid = std::collections::BTreeMap::new();

    let error = resolve_source_dashboard_folder_path(
        &json!({}),
        &dashboard_file,
        &input_dir,
        &folders_by_uid,
    )
    .unwrap_err();
    assert!(matches!(error, GrafanaCliError::Validation(_)));
    assert!(error
        .to_string()
        .contains("Failed to resolve import-relative dashboard path"));
}

#[test]
fn import_dependency_preflight_rejects_dashboard_v2_resource_before_availability_checks() {
    let temp = tempdir().unwrap();
    let input_dir = temp.path().join("raw");
    fs::create_dir_all(&input_dir).unwrap();
    fs::write(
        input_dir.join("v2.json"),
        serde_json::to_string_pretty(&json!({
            "apiVersion": "dashboard.grafana.app/v2",
            "kind": "Dashboard",
            "metadata": {"name": "v2-main"},
            "spec": {
                "title": "V2 Main",
                "elements": {}
            }
        }))
        .unwrap(),
    )
    .unwrap();

    let error = validate_dashboard_import_dependencies_with_request(
        |_method, path, _params, _payload| {
            Err(crate::common::message(format!("unexpected path {path}")))
        },
        &input_dir,
        &Default::default(),
        false,
        None,
    )
    .unwrap_err()
    .to_string();

    assert!(error.contains("Refusing dashboard import"));
    assert!(error.contains("dashboard v2 resources are not supported yet"));
}
