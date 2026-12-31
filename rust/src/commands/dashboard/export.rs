//! Export dashboards into staged artifact trees.
//!
//! Responsibilities:
//! - Resolve dashboards from live/org metadata and normalize folder hierarchy.
//! - Render staged export variants (`raw`, `prompt`, `provisioning`) using shared helpers.
//! - Build dashboard export metadata/index artifacts and stream operator-facing progress/output.
use reqwest::Method;
use serde_json::{Map, Value};
use std::collections::BTreeSet;
use std::path::Path;

use crate::common::{encode_resource_path_segment, message, value_as_object, Result};
use crate::grafana_api::DashboardResourceClient;
use crate::http::JsonHttpClient;

use super::list::{list_orgs_with_request, org_id_value};
use super::{
    build_api_client, build_http_client, build_http_client_for_org,
    build_http_client_for_org_from_api, ExportArgs,
};
#[path = "export_batch.rs"]
mod export_batch;
use export_batch::ExportBatch;
#[path = "export_paths.rs"]
mod export_paths;
#[path = "export_provisioning.rs"]
mod export_provisioning;
#[path = "export_render.rs"]
mod export_render;
#[path = "export_resource.rs"]
mod export_resource;
#[path = "export_root_bundle.rs"]
mod export_root_bundle;
#[path = "export_scope.rs"]
mod export_scope;
#[path = "export_share.rs"]
mod export_share;
#[path = "export_support.rs"]
mod export_support;

pub use self::export_paths::{build_export_variant_dirs, build_output_path};
use self::export_provisioning::{build_provisioning_config, write_yaml_document};
#[allow(unused_imports)]
pub(crate) use self::export_render::{format_export_progress_line, format_export_verbose_line};
pub(super) use self::export_resource::dashboard_resource_namespace;
use self::export_resource::validate_portable_v2_export_args;
use self::export_root_bundle::write_all_orgs_root_export_bundle;
#[allow(unused_imports)]
pub(crate) use self::export_scope::{
    export_dashboards_in_scope_with_fetchers, export_dashboards_in_scope_with_request,
    ScopeExportResult,
};
use self::export_support::{
    build_all_orgs_output_dir, build_permission_bundle_document, build_used_datasource_summaries,
    collect_library_panel_exports_with_request, collect_permission_export_documents,
    collect_permission_export_documents_with_fetcher, PermissionExportTarget,
};

const HISTORY_VERSION_FETCH_CONCURRENCY: usize = 8;

fn check_all_orgs_output_dir(output_dir: &Path, orgs: &[Map<String, Value>]) -> Result<()> {
    let expected: BTreeSet<_> = orgs
        .iter()
        .map(|org| build_all_orgs_output_dir(output_dir, org))
        .collect();
    let entries = match std::fs::read_dir(output_dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error.into()),
    };
    for entry in entries {
        let entry = entry?;
        let path = entry.path();
        if !entry.file_name().to_string_lossy().starts_with("org_") {
            continue;
        }
        let kind = entry.file_type()?;
        if kind.is_symlink() {
            return Err(message(format!(
                "Cannot export dashboards through a linked organization directory: {}.",
                path.display()
            )));
        }
        if kind.is_dir() && !expected.contains(&path) {
            return Err(message(format!(
                "Cannot export all organizations over an existing directory for an absent or renamed organization: {}. Use an empty output directory.",
                path.display()
            )));
        }
    }
    Ok(())
}

pub(crate) fn export_dashboards_with_request<F>(
    mut request_json: F,
    args: &ExportArgs,
) -> Result<usize>
where
    F: FnMut(Method, &str, &[(String, String)], Option<&Value>) -> Result<Option<Value>>,
{
    validate_portable_v2_export_args(args)?;
    if args.all_orgs {
        let mut total = 0usize;
        let mut root_items = Vec::new();
        let mut root_folders = Vec::new();
        let mut org_summaries = Vec::new();
        let orgs = list_orgs_with_request(&mut request_json)?;
        check_all_orgs_output_dir(&args.output_dir, &orgs)?;
        export_scope::check_index_paths(&args.output_dir)?;
        let mut batch = ExportBatch::new(&args.output_dir, args.dry_run);
        for org in orgs {
            let org_id = org_id_value(&org)?;
            let scope_result = export_dashboards_in_scope_with_request(
                &mut request_json,
                args,
                Some(&org),
                Some(org_id),
            )?;
            batch.append(scope_result.batch);
            total += scope_result.exported_count;
            if let Some(root_index) = scope_result.root_index {
                root_items.extend(root_index.items);
                root_folders.extend(root_index.folders);
            }
            if let Some(org_summary) = scope_result.org_summary {
                org_summaries.push(org_summary);
            }
        }
        write_all_orgs_root_export_bundle(
            &mut batch,
            &args.output_dir,
            &root_items,
            &root_folders,
            org_summaries,
            &args.common.url,
            args.common.profile.as_deref(),
        )?;
        batch.publish()?;
        Ok(total)
    } else {
        Ok(
            export_dashboards_in_scope_with_request(&mut request_json, args, None, args.org_id)?
                .exported_count,
        )
    }
}

pub fn export_dashboards_with_client(client: &JsonHttpClient, args: &ExportArgs) -> Result<usize> {
    validate_portable_v2_export_args(args)?;
    if args.all_orgs {
        return export_dashboards_with_request(
            |method, path, params, payload| client.request_json(method, path, params, payload),
            args,
        );
    }
    let permission_fetcher = |target: &PermissionExportTarget| {
        fetch_permission_target_with_client(client, target, args.org_id)
    };
    let history_version_fetcher = |uid: &str, version: i64| {
        fetch_history_version_with_client(client, uid, version, args.org_id)
    };
    Ok(export_dashboards_in_scope_with_fetchers(
        &mut |method, path, params, payload| client.request_json(method, path, params, payload),
        args,
        None,
        args.org_id,
        &permission_fetcher,
        &history_version_fetcher,
        HISTORY_VERSION_FETCH_CONCURRENCY,
    )?
    .exported_count)
}

pub(crate) fn export_dashboards_with_org_clients(args: &ExportArgs) -> Result<usize> {
    validate_portable_v2_export_args(args)?;
    if args.all_orgs {
        let admin_api = build_api_client(&args.common)?;
        let admin_dashboard = DashboardResourceClient::new(admin_api.http_client());
        let mut total = 0usize;
        let mut root_items = Vec::new();
        let mut root_folders = Vec::new();
        let mut org_summaries = Vec::new();
        let orgs = admin_dashboard.list_orgs()?;
        check_all_orgs_output_dir(&args.output_dir, &orgs)?;
        export_scope::check_index_paths(&args.output_dir)?;
        let mut batch = ExportBatch::new(&args.output_dir, args.dry_run);
        for org in orgs {
            let org_id = org_id_value(&org)?;
            let org_client = build_http_client_for_org_from_api(&admin_api, org_id)?;
            let permission_fetcher = |target: &PermissionExportTarget| {
                fetch_permission_target_with_client(&org_client, target, None)
            };
            let history_version_fetcher = |uid: &str, version: i64| {
                fetch_history_version_with_client(&org_client, uid, version, None)
            };
            let scope_result = export_dashboards_in_scope_with_fetchers(
                &mut |method, path, params, payload| {
                    org_client.request_json(method, path, params, payload)
                },
                args,
                Some(&org),
                None,
                &permission_fetcher,
                &history_version_fetcher,
                HISTORY_VERSION_FETCH_CONCURRENCY,
            )?;
            batch.append(scope_result.batch);
            total += scope_result.exported_count;
            if let Some(root_index) = scope_result.root_index {
                root_items.extend(root_index.items);
                root_folders.extend(root_index.folders);
            }
            if let Some(org_summary) = scope_result.org_summary {
                org_summaries.push(org_summary);
            }
        }
        write_all_orgs_root_export_bundle(
            &mut batch,
            &args.output_dir,
            &root_items,
            &root_folders,
            org_summaries,
            &args.common.url,
            args.common.profile.as_deref(),
        )?;
        batch.publish()?;
        Ok(total)
    } else if let Some(org_id) = args.org_id {
        let org_client = build_http_client_for_org(&args.common, org_id)?;
        let permission_fetcher = |target: &PermissionExportTarget| {
            fetch_permission_target_with_client(&org_client, target, None)
        };
        let history_version_fetcher = |uid: &str, version: i64| {
            fetch_history_version_with_client(&org_client, uid, version, None)
        };
        Ok(export_dashboards_in_scope_with_fetchers(
            &mut |method, path, params, payload| {
                org_client.request_json(method, path, params, payload)
            },
            args,
            None,
            None,
            &permission_fetcher,
            &history_version_fetcher,
            HISTORY_VERSION_FETCH_CONCURRENCY,
        )?
        .exported_count)
    } else {
        let client = build_http_client(&args.common)?;
        let dashboard = DashboardResourceClient::new(&client);
        let current_org = if args.single.dashboard_uid.is_none() {
            Some(dashboard.fetch_current_org()?)
        } else {
            None
        };
        let permission_fetcher = |target: &PermissionExportTarget| {
            fetch_permission_target_with_client(&client, target, None)
        };
        let history_version_fetcher = |uid: &str, version: i64| {
            fetch_history_version_with_client(&client, uid, version, None)
        };
        Ok(export_dashboards_in_scope_with_fetchers(
            &mut |method, path, params, payload| client.request_json(method, path, params, payload),
            args,
            current_org.as_ref(),
            None,
            &permission_fetcher,
            &history_version_fetcher,
            HISTORY_VERSION_FETCH_CONCURRENCY,
        )?
        .exported_count)
    }
}

fn fetch_history_version_with_client(
    client: &JsonHttpClient,
    uid: &str,
    version: i64,
    org_id_override: Option<i64>,
) -> Result<Map<String, Value>> {
    let path = format!(
        "/api/dashboards/uid/{}/versions/{version}",
        encode_resource_path_segment(uid)
    );
    let params = org_id_override
        .map(|org_id| vec![("orgId".to_string(), org_id.to_string())])
        .unwrap_or_default();
    let version_payload = client
        .request_json(Method::GET, &path, &params, None)?
        .ok_or_else(|| {
            message(format!(
                "Dashboard history version {version} was not returned."
            ))
        })?;
    let version_object = value_as_object(
        &version_payload,
        "Unexpected dashboard history version payload from Grafana.",
    )?;
    version_object
        .get("data")
        .and_then(Value::as_object)
        .cloned()
        .ok_or_else(|| message("Dashboard history version payload did not include dashboard data."))
}

fn fetch_permission_target_with_client(
    client: &JsonHttpClient,
    target: &PermissionExportTarget,
    org_id_override: Option<i64>,
) -> Result<Vec<Map<String, Value>>> {
    let path = match target.resource_kind {
        "folder" => format!(
            "/api/folders/{}/permissions",
            encode_resource_path_segment(&target.resource_uid)
        ),
        "dashboard" => format!(
            "/api/dashboards/uid/{}/permissions",
            encode_resource_path_segment(&target.resource_uid)
        ),
        other => {
            return Err(message(format!(
                "Unsupported permission export resource kind {other}."
            )))
        }
    };
    let params = org_id_override
        .map(|org_id| vec![("orgId".to_string(), org_id.to_string())])
        .unwrap_or_default();
    match client.request_json(Method::GET, &path, &params, None)? {
        Some(Value::Array(items)) => items
            .into_iter()
            .map(|item| {
                value_as_object(
                    &item,
                    &format!(
                        "Unexpected {} permissions payload for UID {}.",
                        target.resource_kind, target.resource_uid
                    ),
                )
                .cloned()
            })
            .collect(),
        Some(_) => Err(message(format!(
            "Unexpected {} permissions payload for UID {}.",
            target.resource_kind, target.resource_uid
        ))),
        None => Ok(Vec::new()),
    }
}

#[cfg(test)]
mod export_tests {
    use super::*;
    use crate::connection::CommonCliArgs;
    use crate::dashboard::{build_root_export_index, build_variant_index};
    use serde_json::json;
    use serde_json::Map;
    use std::fs;
    use tempfile::tempdir;

    fn make_common_args(base_url: String) -> CommonCliArgs {
        CommonCliArgs {
            color: crate::common::CliColorChoice::Auto,
            profile: None,
            url: base_url,
            api_token: Some("token".to_string()),
            username: None,
            password: None,
            prompt_password: false,
            prompt_token: false,
            timeout: 30,
            verify_ssl: false,
        }
    }

    #[test]
    fn dashboard_export_indexes_include_folder_identity_metadata() {
        let mut summary = Map::new();
        summary.insert("uid".to_string(), json!("cpu-main"));
        summary.insert("title".to_string(), json!("CPU Main"));
        summary.insert("folderTitle".to_string(), json!("Infra"));
        summary.insert("folderUid".to_string(), json!("infra"));
        summary.insert("orgName".to_string(), json!("Main Org"));
        summary.insert("orgId".to_string(), json!("1"));
        let mut item = super::super::build_dashboard_index_item(&summary, "cpu-main");
        item.folder_path = "Platform / Team / Infra".to_string();
        item.raw_path = Some("/tmp/export/raw/Platform/Team/Infra/CPU.json".to_string());

        let variant_index = build_variant_index(
            &[item.clone()],
            |item| item.raw_path.as_deref(),
            "grafana-web-import-preserve-uid",
        );
        let root_index = build_root_export_index(&[item], None, None, None, &[]);

        assert_eq!(variant_index[0].folder_uid, "infra");
        assert_eq!(variant_index[0].folder_path, "Platform / Team / Infra");
        assert_eq!(root_index.items[0].folder_uid, "infra");
        assert_eq!(root_index.items[0].folder_path, "Platform / Team / Infra");
    }

    #[test]
    fn library_panel_export_encodes_reserved_uid_delimiters() {
        let uid = "shared/main?orgId=2#frag %one";
        let mut calls = Vec::new();
        let _ = collect_library_panel_exports_with_request(
            |method, path, _, _| {
                calls.push((method, path.to_string()));
                Ok(None)
            },
            &json!({"dashboard": {"panels": [{"libraryPanel": {"uid": uid}}]}}),
        )
        .unwrap();
        assert_eq!(
            calls,
            vec![(
                Method::GET,
                "/api/library-elements/shared%2Fmain%3ForgId%3D2%23frag%20%25one".to_string()
            )]
        );
    }

    fn validation_export_args(output_dir: std::path::PathBuf) -> ExportArgs {
        ExportArgs {
            common: make_common_args("http://127.0.0.1:3000".to_string()),
            output_dir,
            run: None,
            run_id: None,
            page_size: 500,
            org_id: None,
            all_orgs: false,
            flat: false,
            overwrite: true,
            without_dashboard_raw: true,
            without_dashboard_prompt: false,
            without_dashboard_provisioning: true,
            include_history: false,
            native: false,
            portable_v2: false,
            single: Default::default(),
            resource_format: crate::dashboard::DashboardResourceFormat::None,
            resource_namespace: None,
            provisioning_provider_name: "grafana-utils-dashboards".to_string(),
            provisioning_provider_org_id: None,
            provisioning_provider_path: None,
            provisioning_provider_disable_deletion: false,
            provisioning_provider_allow_ui_updates: false,
            provisioning_provider_update_interval_seconds: 30,
            dry_run: false,
            progress: false,
            verbose: false,
        }
    }

    #[test]
    fn export_rejects_dashboard_response_with_wrong_or_missing_uid() {
        for dashboard in [
            json!({"uid": "other", "title": "Other"}),
            json!({"title": "Missing"}),
            json!(null),
        ] {
            let temp = tempdir().unwrap();
            let args = validation_export_args(temp.path().join("dashboards"));
            let result = export_dashboards_with_request(
                |_, path, _, _| match path {
                    "/api/org" => Ok(Some(json!({"id": 1, "name": "Main Org"}))),
                    "/api/datasources" => Ok(Some(json!([]))),
                    "/api/search" => Ok(Some(
                        json!([{"uid": "expected", "title": "Expected", "folderTitle": "General"}]),
                    )),
                    "/api/dashboards/uid/expected" => Ok(Some(json!({"dashboard": dashboard}))),
                    _ => Err(crate::common::message(format!("unexpected request {path}"))),
                },
                &args,
            );
            assert!(result.is_err(), "accepted dashboard: {dashboard}");
            assert!(!args
                .output_dir
                .join("prompt/General/expected.json")
                .exists());
        }
    }

    #[test]
    fn interrupted_batch_preserves_previous_dashboard_and_index() {
        let temp = tempdir().unwrap();
        let mut args = validation_export_args(temp.path().to_owned());
        args.flat = true;
        let dashboard = temp.path().join("prompt/a.json");
        let index = temp.path().join("index.json");
        fs::create_dir(temp.path().join("prompt")).unwrap();
        fs::write(&dashboard, "old dashboard").unwrap();
        fs::write(&index, "old index").unwrap();
        let result = export_dashboards_with_request(
            |_, path, _, _| match path {
                "/api/org" => Ok(Some(json!({"id":1,"name":"Main Org"}))),
                "/api/datasources" => Ok(Some(json!([]))),
                "/api/search" => Ok(Some(
                    json!([{"uid":"a","title":"A"},{"uid":"b","title":"B"}]),
                )),
                "/api/dashboards/uid/a" => Ok(Some(json!({"dashboard":{"uid":"a","title":"A"}}))),
                "/api/dashboards/uid/b" => Err(message("interrupted second read")),
                _ => panic!("unexpected request {path}"),
            },
            &args,
        );
        assert!(result
            .unwrap_err()
            .to_string()
            .contains("interrupted second read"));
        assert_eq!(fs::read_to_string(dashboard).unwrap(), "old dashboard");
        assert_eq!(fs::read_to_string(index).unwrap(), "old index");
    }

    #[test]
    fn flat_export_preserves_dashboard_uid_colliding_with_index() {
        let temp = tempdir().unwrap();
        let mut args = validation_export_args(temp.path().join("dashboards"));
        args.flat = true;
        let result = export_dashboards_with_request(
            |_, path, _, _| match path {
                "/api/org" => Ok(Some(json!({"id": 1, "name": "Main Org"}))),
                "/api/datasources" => Ok(Some(json!([]))),
                "/api/search" => Ok(Some(
                    json!([{"uid": "index", "title": "Index", "folderTitle": "General"}]),
                )),
                "/api/dashboards/uid/index" => Ok(Some(
                    json!({"dashboard": {"uid": "index", "title": "Index"}}),
                )),
                _ => Err(crate::common::message(format!("unexpected request {path}"))),
            },
            &args,
        );
        assert_eq!(result.unwrap(), 1);
        let dashboard: Value = serde_json::from_slice(
            &fs::read(args.output_dir.join("prompt/dashboard~index.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(dashboard["uid"], "index");
        let index: Value =
            serde_json::from_slice(&fs::read(args.output_dir.join("prompt/index.json")).unwrap())
                .unwrap();
        assert!(index.is_array());
    }

    #[test]
    fn export_dashboards_with_request_includes_live_library_panel_elements_in_prompt_variant() {
        let temp = tempdir().unwrap();
        let args = ExportArgs {
            common: make_common_args("http://127.0.0.1:3000".to_string()),
            output_dir: temp.path().join("dashboards"),
            run: None,
            run_id: None,
            page_size: 500,
            org_id: None,
            all_orgs: false,
            flat: false,
            overwrite: true,
            without_dashboard_raw: true,
            without_dashboard_prompt: false,
            without_dashboard_provisioning: true,
            include_history: false,
            native: false,
            portable_v2: false,
            single: Default::default(),
            resource_format: crate::dashboard::DashboardResourceFormat::None,
            resource_namespace: None,
            provisioning_provider_name: "grafana-utils-dashboards".to_string(),
            provisioning_provider_org_id: None,
            provisioning_provider_path: None,
            provisioning_provider_disable_deletion: false,
            provisioning_provider_allow_ui_updates: false,
            provisioning_provider_update_interval_seconds: 30,
            dry_run: false,
            progress: false,
            verbose: false,
        };

        let count = export_dashboards_with_request(
            |method, path, params, payload| {
                let scoped_org = params
                    .iter()
                    .find(|(key, _)| key == "orgId")
                    .map(|(_, value)| value.as_str());
                match (method.as_str(), path, scoped_org) {
                    ("GET", "/api/org", None) => Ok(Some(json!({"id": 1, "name": "Main Org"}))),
                    ("GET", "/api/search", None) => Ok(Some(json!([
                        {
                            "uid": "cpu-main",
                            "title": "CPU Main",
                            "folderTitle": "General"
                        }
                    ]))),
                    ("GET", "/api/datasources", None) => Ok(Some(json!([
                        {
                            "uid": "prom-main",
                            "name": "Prometheus Main",
                            "type": "prometheus",
                            "url": "http://prometheus:9090",
                            "access": "proxy",
                            "isDefault": true
                        }
                    ]))),
                    ("GET", "/api/dashboards/uid/cpu-main", None) => Ok(Some(json!({
                        "dashboard": {
                            "id": 7,
                            "uid": "cpu-main",
                            "title": "CPU Main",
                            "panels": [
                                {
                                    "id": 1,
                                    "type": "graph",
                                    "datasource": {"uid": "prom-main", "type": "prometheus"},
                                    "libraryPanel": {"uid": "shared-panel", "name": "Shared Panel"},
                                    "targets": []
                                }
                            ]
                        }
                    }))),
                    ("GET", "/api/library-elements/shared-panel", None) => Ok(Some(json!({
                        "result": {
                            "uid": "shared-panel",
                            "name": "Shared Panel",
                            "kind": 1,
                            "type": "graph",
                            "model": {
                                "type": "graph",
                                "datasource": {"uid": "prom-main", "type": "prometheus"}
                            }
                        }
                    }))),
                    _ => Err(crate::common::message(format!(
                        "unexpected request path={path} payload={payload:?}"
                    ))),
                }
            },
            &args,
        )
        .unwrap();

        assert_eq!(count, 1);
        let prompt_path = args.output_dir.join("prompt/General/cpu-main.json");
        assert!(prompt_path.is_file());
        let prompt: Value =
            serde_json::from_str(&fs::read_to_string(prompt_path).unwrap()).unwrap();
        assert_eq!(
            prompt["__elements"]["shared-panel"]["name"],
            json!("Shared Panel")
        );
        assert_eq!(prompt["__elements"]["shared-panel"]["kind"], json!(1));
        assert_eq!(prompt["__elements"]["shared-panel"]["type"], json!("graph"));
        assert!(
            prompt["__elements"]["shared-panel"]["model"]["datasource"]["uid"]
                .as_str()
                .is_some_and(|value| value.starts_with("${DS_"))
        );
    }
}
