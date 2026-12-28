//! Import edge-case dashboard regression tests for dry-run/dependency/folder-lookup behavior.
#![allow(unused_imports)]

use super::super::super::test_support;
use super::super::super::test_support::{
    import_dashboards_with_request, ImportArgs, DATASOURCE_INVENTORY_FILENAME,
    EXPORT_METADATA_FILENAME, FOLDER_INVENTORY_FILENAME, TOOL_SCHEMA_VERSION,
};
use super::{
    make_basic_common_args, make_common_args, make_import_args,
    with_dashboard_import_live_preflight, write_basic_raw_export,
    write_combined_export_root_metadata,
};
use crate::common::api_response;
use crate::dashboard::DashboardImportInputFormat;
use serde_json::{json, Value};
use std::fs;
use std::path::PathBuf;
use tempfile::tempdir;

#[test]
fn classic_preview_groups_dependency_failures_without_writing() {
    let root = tempdir().unwrap();
    for uid in ["cpu", "ram"] {
        fs::write(
            root.path().join(format!("{uid}.json")),
            json!({
                "uid":uid,"title":uid,"schemaVersion":39,
                "panels":[
                    {"type":format!("{uid}-panel"),"datasource":{"uid":format!("{uid}-source")}},
                    {"type":"other-panel","datasource":{"uid":"other-source"}}
                ]
            })
            .to_string(),
        )
        .unwrap();
    }
    let mut args = make_import_args(root.path().to_owned());
    args.dry_run = true;
    let mut calls = Vec::new();
    let err = import_dashboards_with_request(
        |method, path, _, _| {
            assert_eq!(method, reqwest::Method::GET);
            calls.push(path.to_owned());
            match path {
                "/api/search" | "/api/plugins" | "/api/datasources" => Ok(Some(json!([]))),
                _ => panic!("unexpected {path}"),
            }
        },
        &args,
    )
    .unwrap_err()
    .to_string();
    for expected in [
        "cpu-panel",
        "ram-panel",
        "cpu-source",
        "ram-source",
        "other-panel",
        "other-source",
    ] {
        assert!(err.contains(expected), "{err}");
    }
    for path in ["/api/datasources", "/api/plugins"] {
        assert_eq!(calls.iter().filter(|p| *p == path).count(), 1);
    }
}

#[test]
fn classic_import_keeps_legacy_datasource_variables() {
    let root = tempdir().unwrap();
    fs::write(root.path().join("cpu.json"),json!({
        "uid":"cpu","title":"CPU","schemaVersion":39,
        "panels":[{"datasource":"[[ds]]"},{"datasource":{"uid":"[[source]]","type":"prometheus"}}]
    }).to_string()).unwrap();
    for preview in [true, false] {
        let mut args = make_import_args(root.path().to_owned());
        args.dry_run = preview;
        let mut writes = 0;
        import_dashboards_with_request(
            |_, path, _, body| match path {
                "/api/search" | "/api/datasources" => Ok(Some(json!([]))),
                "/api/dashboards/uid/cpu" => Err(api_response(404, path, "missing")),
                "/api/dashboards/db" => {
                    let panels = &body.unwrap()["dashboard"]["panels"];
                    assert_eq!(panels[0]["datasource"], "[[ds]]");
                    assert_eq!(panels[1]["datasource"]["uid"], "[[source]]");
                    writes += 1;
                    Ok(Some(json!({"status":"success"})))
                }
                _ => panic!("unexpected {path}"),
            },
            &args,
        )
        .unwrap();
        assert_eq!(writes, usize::from(!preview));
    }
}

#[test]
fn classic_datasource_names_are_checked_before_preview_and_write() {
    let root = tempdir().unwrap();
    for (reference, name) in [
        (json!("MissingProm"), "MissingProm"),
        (json!({"name":"MissingProm"}), "MissingProm"),
        (json!("DS_MissingProm"), "DS_MissingProm"),
        (json!({"name":"DS_MissingProm"}), "DS_MissingProm"),
    ] {
        fs::write(
            root.path().join("cpu.json"),
            json!({"uid":"cpu","title":"CPU","schemaVersion":39,
                "panels":[{"datasource":reference},{"datasource":"$dynamic"},{"datasource":"-- Mixed --"}]
            }).to_string(),
        ).unwrap();
        for dry_run in [false, true] {
            let mut args = make_import_args(root.path().to_owned());
            args.dry_run = dry_run;
            for available in [false, true] {
                let mut writes = 0;
                let result = import_dashboards_with_request(
                    |_, path, _, _| match path {
                        "/api/search" => Ok(Some(json!([]))),
                        "/api/datasources" if available => Ok(Some(
                            json!([{"name":name,"uid":"metrics","type":"prometheus"}]),
                        )),
                        "/api/datasources" => Ok(Some(json!([]))),
                        "/api/dashboards/uid/cpu" => Err(api_response(404, path, "missing")),
                        "/api/dashboards/db" => {
                            writes += 1;
                            Ok(Some(json!({"status":"success"})))
                        }
                        _ => panic!("unexpected {path}"),
                    },
                    &args,
                );
                assert_eq!(writes, usize::from(available && !dry_run));
                if available {
                    result.unwrap();
                } else {
                    let error = result.unwrap_err().to_string();
                    assert!(error.contains(name) && error.contains("cpu"), "{error}");
                }
            }
        }
    }
}

#[test]
fn plugin_preflight_reports_missing_or_unreadable_panels_before_writes() {
    let root = tempdir().unwrap();
    fs::write(
        root.path().join("cpu.json"),
        json!({
            "uid":"cpu","title":"CPU","schemaVersion":39,
            "panels":[{"type":"row","panels":[{"type":"lab-special-panel"}]}]
        })
        .to_string(),
    )
    .unwrap();
    for dry_run in [true, false] {
        let mut args = make_import_args(root.path().to_owned());
        args.dry_run = dry_run;
        for (code, expected) in [
            (200, "lab-special-panel"),
            (201, "Unexpected plugin"),
            (403, "403"),
            (500, "500"),
            (204, "Unexpected plugin"),
        ] {
            let error = import_dashboards_with_request(
                |method, path, _, _| {
                    assert_eq!(method, reqwest::Method::GET);
                    match (path, code) {
                        ("/api/search", _) => Ok(Some(json!([]))),
                        ("/api/plugins", 200) => Ok(Some(json!([{"id":"row"}]))),
                        ("/api/plugins", 201) => Ok(Some(json!([{"id":"lab-special-panel"},{}]))),
                        ("/api/plugins", 204) => Ok(None),
                        ("/api/plugins", _) => Err(api_response(code, path, "denied")),
                        _ => panic!("unexpected {path}"),
                    }
                },
                &args,
            )
            .unwrap_err()
            .to_string();
            assert!(error.contains(expected), "{error}");
        }
        let mut writes = 0;
        import_dashboards_with_request(
            |method, path, _, _| match path {
                "/api/search" => Ok(Some(json!([]))),
                "/api/plugins" => Ok(Some(json!([{"id":"lab-special-panel"}]))),
                "/api/dashboards/uid/cpu" => Err(api_response(404, path, "missing")),
                "/api/dashboards/db" => {
                    assert_eq!(method, reqwest::Method::POST);
                    writes += 1;
                    Ok(Some(json!({"status":"success"})))
                }
                _ => panic!("unexpected {path}"),
            },
            &args,
        )
        .unwrap();
        assert_eq!(writes, usize::from(!dry_run));
    }
}

#[test]
fn migration_blocks_unverifiable_datasource_types_before_preview_and_write() {
    let temp = tempdir().unwrap();
    let raw = temp.path().join("raw");
    write_basic_raw_export(
        &raw,
        "1",
        "Dev",
        "cpu",
        "CPU",
        "metrics",
        "prometheus",
        "timeseries",
        "ops",
        "Ops",
        "expr",
        "up",
    );
    for (reference, target, expected) in [
        (
            json!({"uid":"metrics"}),
            json!([{"uid":"metrics","name":"Metrics","type":"loki"}]),
            "type mismatch",
        ),
        (
            json!({"uid":"metrics","type":"prometheus"}),
            json!([{"uid":"metrics","name":"Metrics"}]),
            "missing type",
        ),
        (
            json!({"uid":"metrics","type":"prometheus"}),
            json!([{"uid":"metrics","type":"loki"},{"uid":"metrics","type":"prometheus"}]),
            "duplicate",
        ),
    ] {
        fs::write(
            raw.join("dash.json"),
            json!({"dashboard":{"uid":"cpu","title":"CPU","schemaVersion":38,
                "panels":[{"datasource":reference}]}})
            .to_string(),
        )
        .unwrap();
        for dry_run in [true, false] {
            let mut args = make_import_args(raw.clone());
            args.dry_run = dry_run;
            let err = import_dashboards_with_request(
                |method, path, _, _| {
                    assert_eq!(method, reqwest::Method::GET);
                    assert_eq!(path, "/api/datasources");
                    Ok(Some(target.clone()))
                },
                &args,
            )
            .unwrap_err()
            .to_string();
            assert!(err.contains(expected) && err.contains("metrics"), "{err}");
        }
    }
}

#[test]
fn migration_checks_explicit_datasource_uid_before_preview_and_write() {
    let temp = tempdir().unwrap();
    let raw = temp.path().join("raw");
    write_basic_raw_export(
        &raw,
        "1",
        "Dev",
        "cpu",
        "CPU",
        "metrics",
        "prometheus",
        "timeseries",
        "ops",
        "Ops",
        "expr",
        "up",
    );
    for dry_run in [true, false] {
        for (target, expected) in [
            (
                json!([{"uid":"stage","name":"metrics","type":"prometheus"}]),
                "candidate UID \"stage\"",
            ),
            (
                json!([{"uid":"metrics","name":"metrics","type":"loki"}]),
                "type mismatch",
            ),
            (
                json!([{"uid":"a","name":"metrics","type":"prometheus"},{"uid":"b","name":"metrics","type":"prometheus"}]),
                "ambiguous",
            ),
        ] {
            let mut args = make_import_args(raw.clone());
            args.dry_run = dry_run;
            let err = import_dashboards_with_request(
                |method, path, _, _| {
                    assert_eq!(method, reqwest::Method::GET);
                    match path {
                        "/api/datasources" => Ok(Some(target.clone())),
                        "/api/plugins" => Ok(Some(json!([{"id":"timeseries"}]))),
                        _ => Err(test_support::message(format!("unexpected {path}"))),
                    }
                },
                &args,
            )
            .unwrap_err()
            .to_string();
            assert!(err.contains(expected) && err.contains("metrics"), "{err}");
        }
    }
}

#[test]
fn migration_ensure_folders_uses_raw_index_for_unwrapped_dashboard() {
    let temp = tempdir().unwrap();
    let raw = temp.path().join("raw");
    write_basic_raw_export(
        &raw,
        "1",
        "Dev",
        "cpu",
        "CPU",
        "metrics",
        "prometheus",
        "timeseries",
        "ops",
        "Ops",
        "expr",
        "up",
    );
    fs::write(
        raw.join("dash.json"),
        r#"{"uid":"cpu","title":"CPU","schemaVersion":38}"#,
    )
    .unwrap();
    fs::write(
        raw.join("index.json"),
        r#"[{"uid":"cpu","folderUid":"ops","folderPath":"Ops","orgId":"1"}]"#,
    )
    .unwrap();
    let mut args = make_import_args(raw);
    args.dry_run = false;
    args.ensure_folders = true;
    let mut posted = false;
    import_dashboards_with_request(
        |method, path, _, body| match path {
            "/api/search" => Ok(Some(json!([]))),
            "/api/dashboards/uid/cpu" => Err(api_response(404, path, "not found")),
            "/api/folders/ops" => Ok(Some(json!({"uid":"ops","title":"Ops"}))),
            "/api/dashboards/db" => {
                assert_eq!(method, reqwest::Method::POST);
                assert_eq!(body.unwrap()["folderUid"], "ops");
                posted = true;
                Ok(Some(json!({"status":"success","uid":"cpu"})))
            }
            _ => panic!("unexpected {path}"),
        },
        &args,
    )
    .unwrap();
    assert!(posted);
    for dry_run in [true, false] {
        args.dry_run = dry_run;
        let err = import_dashboards_with_request(
            |_, path, _, _| match path {
                "/api/search" => Ok(Some(json!([]))),
                "/api/dashboards/uid/cpu" => Err(api_response(404, path, "not found")),
                "/api/folders/ops" => Ok(Some(json!({"uid":"ops","title":"Other"}))),
                _ => panic!("unexpected {path}"),
            },
            &args,
        )
        .unwrap_err();
        assert!(err.to_string().contains("Folder conflict"), "{err}");
    }
}

#[test]
fn import_dashboards_with_dry_run_surfaces_target_review_evidence() {
    let temp = tempdir().unwrap();
    let raw_dir = temp.path().join("raw");
    fs::create_dir_all(&raw_dir).unwrap();
    fs::write(
        raw_dir.join(EXPORT_METADATA_FILENAME),
        serde_json::to_string_pretty(&json!({
            "kind": "grafana-utils-dashboard-export-index",
            "schemaVersion": TOOL_SCHEMA_VERSION,
            "variant": "raw",
            "dashboardCount": 1,
            "indexFile": "index.json",
            "format": "grafana-web-import-preserve-uid"
        }))
        .unwrap(),
    )
    .unwrap();
    fs::write(
        raw_dir.join("dash.json"),
        serde_json::to_string_pretty(&json!({
            "dashboard": {"id": 7, "uid": "abc", "title": "CPU", "schemaVersion": 39}
        }))
        .unwrap(),
    )
    .unwrap();
    let args = ImportArgs {
        common: make_common_args("http://127.0.0.1:3000".to_string()),
        org_id: None,
        use_export_org: false,
        only_org_id: Vec::new(),
        create_missing_orgs: false,
        input_dir: raw_dir,
        local: false,
        run: None,
        run_id: None,
        input_format: DashboardImportInputFormat::Raw,
        resource_namespace: None,
        import_folder_uid: None,
        ensure_folders: false,
        replace_existing: true,
        update_existing_only: false,
        require_matching_folder_path: false,
        require_matching_export_org: false,
        strict_schema: false,
        target_schema_version: None,
        if_match: None,
        backup_dir: None,
        import_message: "sync dashboards".to_string(),
        map_datasource: Vec::new(),
        interactive: false,
        dry_run: true,
        table: false,
        json: true,
        output_format: None,
        no_header: false,
        output_columns: Vec::new(),
        list_columns: false,
        progress: false,
        verbose: false,
    };

    let report = test_support::import::collect_import_dry_run_report_with_request(
        |_method, path, _params, _payload| match path {
            "/api/datasources" => Ok(Some(json!([]))),
            "/api/plugins" => Ok(Some(json!([]))),
            "/api/search" => Ok(Some(json!([{"uid": "abc", "folderUid": "infra"}]))),
            "/api/dashboards/uid/abc" => Ok(Some(json!({
                "dashboard": {"id": 7, "uid": "abc", "title": "CPU"},
                "meta": {
                    "folderUid": "infra",
                    "provisioned": false,
                    "provisionedExternalId": "dashboards/cpu.json",
                    "managedBy": {"kind": "repo", "id": "grafana-dashboard-repo"},
                    "repository": "grafana-dashboard-repo"
                }
            }))),
            "/api/folders/infra" => Ok(Some(json!({
                "uid": "infra",
                "title": "Infra"
            }))),
            _ => Err(test_support::message(format!("unexpected path {path}"))),
        },
        &args,
    )
    .unwrap();

    assert_eq!(report.dashboard_records.len(), 1);
    assert_eq!(report.dashboard_records[0][2], "blocked-existing");
    assert!(report.dashboard_records[0][6].contains("target=blocked"));
    assert!(report.dashboard_records[0][6].contains("ownership=git-sync-managed"));
    assert!(report.dashboard_records[0][6].contains("provisionedExternalId=present"));
    assert!(!report.dashboard_records[0][6].contains("dashboards/cpu.json"));

    let value: Value = serde_json::from_str(
        &test_support::import::render_import_dry_run_json(
            &report.mode,
            &report.folder_statuses,
            &report.dashboard_records,
            &report.input_dir,
            report.skipped_missing_count,
            report.skipped_folder_mismatch_count,
        )
        .unwrap(),
    )
    .unwrap();
    assert_eq!(value["summary"]["targetWarningCount"], json!(0));
    assert_eq!(value["summary"]["targetBlockedCount"], json!(1));
}

#[test]
fn import_dashboards_with_dry_run_warns_on_unknown_managed_metadata() {
    let temp = tempdir().unwrap();
    let raw_dir = temp.path().join("raw");
    fs::create_dir_all(&raw_dir).unwrap();
    fs::write(
        raw_dir.join(EXPORT_METADATA_FILENAME),
        serde_json::to_string_pretty(&json!({
            "kind": "grafana-utils-dashboard-export-index",
            "schemaVersion": TOOL_SCHEMA_VERSION,
            "variant": "raw",
            "dashboardCount": 1,
            "indexFile": "index.json",
            "format": "grafana-web-import-preserve-uid"
        }))
        .unwrap(),
    )
    .unwrap();
    fs::write(
        raw_dir.join("dash.json"),
        serde_json::to_string_pretty(&json!({
            "dashboard": {"id": 7, "uid": "abc", "title": "CPU", "schemaVersion": 39}
        }))
        .unwrap(),
    )
    .unwrap();
    let args = ImportArgs {
        common: make_common_args("http://127.0.0.1:3000".to_string()),
        org_id: None,
        use_export_org: false,
        only_org_id: Vec::new(),
        create_missing_orgs: false,
        input_dir: raw_dir,
        local: false,
        run: None,
        run_id: None,
        input_format: DashboardImportInputFormat::Raw,
        resource_namespace: None,
        import_folder_uid: None,
        ensure_folders: false,
        replace_existing: true,
        update_existing_only: false,
        require_matching_folder_path: false,
        require_matching_export_org: false,
        strict_schema: false,
        target_schema_version: None,
        if_match: None,
        backup_dir: None,
        import_message: "sync dashboards".to_string(),
        map_datasource: Vec::new(),
        interactive: false,
        dry_run: true,
        table: false,
        json: true,
        output_format: None,
        no_header: false,
        output_columns: Vec::new(),
        list_columns: false,
        progress: false,
        verbose: false,
    };

    let report = test_support::import::collect_import_dry_run_report_with_request(
        |_method, path, _params, _payload| match path {
            "/api/datasources" => Ok(Some(json!([]))),
            "/api/plugins" => Ok(Some(json!([]))),
            "/api/search" => Ok(Some(json!([{"uid": "abc", "folderUid": "infra"}]))),
            "/api/dashboards/uid/abc" => Ok(Some(json!({
                "dashboard": {"id": 7, "uid": "abc", "title": "Live CPU", "version": 3},
                "meta": {
                    "folderUid": "infra",
                    "managedBy": {"kind": "plugin", "id": "custom-owner"}
                }
            }))),
            "/api/folders/infra" => Ok(Some(json!({
                "uid": "infra",
                "title": "Infra"
            }))),
            _ => Err(test_support::message(format!("unexpected path {path}"))),
        },
        &args,
    )
    .unwrap();

    assert_eq!(report.dashboard_records[0][2], "update");
    assert!(report.dashboard_records[0][6].contains("target=warn"));
    assert!(report.dashboard_records[0][6].contains("ownership=managed-unknown"));

    let value: Value = serde_json::from_str(
        &test_support::import::render_import_dry_run_json(
            &report.mode,
            &report.folder_statuses,
            &report.dashboard_records,
            &report.input_dir,
            report.skipped_missing_count,
            report.skipped_folder_mismatch_count,
        )
        .unwrap(),
    )
    .unwrap();
    assert_eq!(value["summary"]["targetWarningCount"], json!(1));
    assert_eq!(value["summary"]["targetBlockedCount"], json!(0));
}

#[test]
fn import_dashboards_with_dry_run_skips_post_requests() {
    let temp = tempdir().unwrap();
    let raw_dir = temp.path().join("raw");
    fs::create_dir_all(&raw_dir).unwrap();
    fs::write(
        raw_dir.join(EXPORT_METADATA_FILENAME),
        serde_json::to_string_pretty(&json!({
            "kind": "grafana-utils-dashboard-export-index",
            "schemaVersion": TOOL_SCHEMA_VERSION,
            "variant": "raw",
            "dashboardCount": 1,
            "indexFile": "index.json",
            "format": "grafana-web-import-preserve-uid"
        }))
        .unwrap(),
    )
    .unwrap();
    fs::write(
        raw_dir.join("dash.json"),
        serde_json::to_string_pretty(&json!({
            "dashboard": {"id": 7, "uid": "abc", "title": "CPU", "schemaVersion": 39}
        }))
        .unwrap(),
    )
    .unwrap();
    let args = ImportArgs {
        common: make_common_args("http://127.0.0.1:3000".to_string()),
        org_id: None,
        use_export_org: false,
        only_org_id: Vec::new(),
        create_missing_orgs: false,
        input_dir: raw_dir,
        local: false,
        run: None,
        run_id: None,
        input_format: DashboardImportInputFormat::Raw,
        resource_namespace: None,
        import_folder_uid: None,
        ensure_folders: false,
        replace_existing: true,
        update_existing_only: false,
        require_matching_folder_path: false,
        require_matching_export_org: false,
        strict_schema: false,
        target_schema_version: None,
        if_match: None,
        backup_dir: None,
        import_message: "sync dashboards".to_string(),
        map_datasource: Vec::new(),
        interactive: false,
        dry_run: true,
        table: false,
        json: false,
        output_format: None,
        no_header: false,
        output_columns: Vec::new(),
        list_columns: false,
        progress: false,
        verbose: false,
    };

    let count = import_dashboards_with_request(
        with_dashboard_import_live_preflight(
            json!([]),
            json!([]),
            |_method, path, _params, _payload| match path {
                "/api/org" => Ok(Some(json!({"id":1}))),
                "/api/dashboards/uid/abc" => Ok(Some(json!({
                    "dashboard": {"id": 7, "uid": "abc", "title": "CPU", "version": 3},
                    "meta": {"folderUid": "old-folder"}
                }))),
                "/api/folders/old-folder" => Ok(None),
                "/api/dashboards/db" => {
                    Err(test_support::message("dry-run must not post dashboards"))
                }
                _ => Err(test_support::message(format!("unexpected path {path}"))),
            },
        ),
        &args,
    )
    .unwrap();

    assert_eq!(count, 1);
}

#[test]
fn import_dashboards_rejects_missing_dependencies_before_dashboard_lookup() {
    let temp = tempdir().unwrap();
    let raw_dir = temp.path().join("raw");
    fs::create_dir_all(&raw_dir).unwrap();
    fs::write(
        raw_dir.join(EXPORT_METADATA_FILENAME),
        serde_json::to_string_pretty(&json!({
            "kind": "grafana-utils-dashboard-export-index",
            "schemaVersion": TOOL_SCHEMA_VERSION,
            "variant": "raw",
            "dashboardCount": 1,
            "indexFile": "index.json",
            "format": "grafana-web-import-preserve-uid"
        }))
        .unwrap(),
    )
    .unwrap();
    fs::write(
        raw_dir.join("dash.json"),
        serde_json::to_string_pretty(&json!({
            "dashboard": {
                "id": 7,
                "uid": "abc",
                "title": "CPU",
                "schemaVersion": 38,
                "panels": [
                    {
                        "type": "row",
                        "panels": [
                            {
                                "type": "timeseries",
                                "datasource": {
                                    "uid": "prom-main",
                                    "name": "Prometheus Main"
                                }
                            }
                        ]
                    }
                ]
            }
        }))
        .unwrap(),
    )
    .unwrap();
    let args = ImportArgs {
        common: make_common_args("http://127.0.0.1:3000".to_string()),
        org_id: None,
        use_export_org: false,
        only_org_id: Vec::new(),
        create_missing_orgs: false,
        input_dir: raw_dir,
        local: false,
        run: None,
        run_id: None,
        input_format: DashboardImportInputFormat::Raw,
        resource_namespace: None,
        import_folder_uid: None,
        ensure_folders: false,
        replace_existing: false,
        update_existing_only: false,
        require_matching_folder_path: false,
        require_matching_export_org: false,
        strict_schema: false,
        target_schema_version: None,
        if_match: None,
        backup_dir: None,
        import_message: "sync dashboards".to_string(),
        map_datasource: Vec::new(),
        interactive: false,
        dry_run: false,
        table: false,
        json: false,
        output_format: None,
        no_header: false,
        output_columns: Vec::new(),
        list_columns: false,
        progress: false,
        verbose: false,
    };
    let mut calls = Vec::new();

    let error = import_dashboards_with_request(
        |method, path, _params, _payload| {
            calls.push(format!("{} {}", method.as_str(), path));
            match path {
                "/api/org" => Ok(Some(json!({"id": 1, "name": "Main Org."}))),
                "/api/datasources" => Ok(Some(json!([
                    {"uid": "other", "name": "Other", "type": "loki"}
                ]))),
                "/api/plugins" => Ok(Some(json!([
                    {"id": "row"}
                ]))),
                "/api/dashboards/db" => Err(test_support::message("preflight should block POST")),
                "/api/dashboards/uid/abc" => {
                    Err(test_support::message("preflight should block lookup"))
                }
                _ => Err(test_support::message(format!("unexpected path {path}"))),
            }
        },
        &args,
    )
    .unwrap_err();

    assert!(error
        .to_string()
        .contains("Refusing dashboard import because preflight reports"));
    assert_eq!(calls, vec!["GET /api/datasources".to_string()]);
}

#[test]
fn import_dashboards_skips_dependency_preflight_for_dependency_free_dashboards() {
    let temp = tempdir().unwrap();
    let raw_dir = temp.path().join("raw");
    fs::create_dir_all(&raw_dir).unwrap();
    fs::write(
        raw_dir.join(EXPORT_METADATA_FILENAME),
        serde_json::to_string_pretty(&json!({
            "kind": "grafana-utils-dashboard-export-index",
            "schemaVersion": TOOL_SCHEMA_VERSION,
            "variant": "raw",
            "dashboardCount": 1,
            "indexFile": "index.json",
            "format": "grafana-web-import-preserve-uid"
        }))
        .unwrap(),
    )
    .unwrap();
    fs::write(
        raw_dir.join("dash.json"),
        serde_json::to_string_pretty(&json!({
            "dashboard": {
                "id": 7,
                "uid": "abc",
                "title": "CPU",
                "schemaVersion": 38
            }
        }))
        .unwrap(),
    )
    .unwrap();
    let args = ImportArgs {
        common: make_common_args("http://127.0.0.1:3000".to_string()),
        org_id: None,
        use_export_org: false,
        only_org_id: Vec::new(),
        create_missing_orgs: false,
        input_dir: raw_dir,
        local: false,
        run: None,
        run_id: None,
        input_format: DashboardImportInputFormat::Raw,
        resource_namespace: None,
        import_folder_uid: None,
        ensure_folders: false,
        replace_existing: false,
        update_existing_only: false,
        require_matching_folder_path: false,
        require_matching_export_org: false,
        strict_schema: false,
        target_schema_version: None,
        if_match: None,
        backup_dir: None,
        import_message: "sync dashboards".to_string(),
        map_datasource: Vec::new(),
        interactive: false,
        dry_run: false,
        table: false,
        json: false,
        output_format: None,
        no_header: false,
        output_columns: Vec::new(),
        list_columns: false,
        progress: false,
        verbose: false,
    };
    let mut calls = Vec::new();

    let count = import_dashboards_with_request(
        |method, path, _params, payload| {
            calls.push(format!("{} {}", method.as_str(), path));
            match (method, path) {
                (reqwest::Method::POST, "/api/dashboards/db") => {
                    let payload = payload.cloned().unwrap();
                    assert_eq!(payload["dashboard"]["uid"], "abc");
                    Ok(Some(json!({"status": "success"})))
                }
                (reqwest::Method::GET, "/api/datasources")
                | (reqwest::Method::GET, "/api/plugins")
                | (reqwest::Method::GET, "/api/dashboards/uid/abc") => {
                    Err(test_support::message(format!("unexpected lookup {path}")))
                }
                _ => Err(test_support::message(format!("unexpected path {path}"))),
            }
        },
        &args,
    )
    .unwrap();

    assert_eq!(count, 1);
    assert_eq!(calls, vec!["POST /api/dashboards/db".to_string()]);
}

#[test]
fn import_dashboards_with_shared_folder_lookup_reuses_folder_fetch_in_dry_run() {
    use std::cell::RefCell;
    use std::rc::Rc;

    let temp = tempdir().unwrap();
    let raw_dir = temp.path().join("raw");
    fs::create_dir_all(&raw_dir).unwrap();
    fs::write(
        raw_dir.join(EXPORT_METADATA_FILENAME),
        serde_json::to_string_pretty(&json!({
            "kind": "grafana-utils-dashboard-export-index",
            "schemaVersion": TOOL_SCHEMA_VERSION,
            "variant": "raw",
            "dashboardCount": 2,
            "indexFile": "index.json",
            "format": "grafana-web-import-preserve-uid"
        }))
        .unwrap(),
    )
    .unwrap();
    fs::write(
        raw_dir.join("index.json"),
        serde_json::to_string_pretty(&json!([
            {
                "uid": "abc",
                "title": "CPU",
                "path": "dash-a.json",
                "format": "grafana-web-import-preserve-uid"
            },
            {
                "uid": "def",
                "title": "Memory",
                "path": "dash-b.json",
                "format": "grafana-web-import-preserve-uid"
            }
        ]))
        .unwrap(),
    )
    .unwrap();
    fs::write(
        raw_dir.join("dash-a.json"),
        serde_json::to_string_pretty(&json!({
            "dashboard": {
                "id": 7,
                "uid": "abc",
                "title": "CPU"
            },
            "meta": {
                "folderUid": "old-folder"
            }
        }))
        .unwrap(),
    )
    .unwrap();
    fs::write(
        raw_dir.join("dash-b.json"),
        serde_json::to_string_pretty(&json!({
            "dashboard": {
                "id": 8,
                "uid": "def",
                "title": "Memory"
            },
            "meta": {
                "folderUid": "old-folder"
            }
        }))
        .unwrap(),
    )
    .unwrap();

    let mut args = make_import_args(raw_dir);
    args.table = true;
    let calls: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(Vec::new()));
    let calls_for_request = Rc::clone(&calls);

    let count = import_dashboards_with_request(
        move |method, path, _params, _payload| {
            calls_for_request
                .borrow_mut()
                .push(format!("{} {}", method.as_str(), path));
            match (method, path) {
                (reqwest::Method::GET, "/api/search") => Ok(Some(json!([]))),
                (reqwest::Method::GET, "/api/datasources") => Ok(Some(json!([]))),
                (reqwest::Method::GET, "/api/plugins") => Ok(Some(json!([]))),
                (reqwest::Method::GET, "/api/dashboards/uid/abc") => Err(api_response(
                    404,
                    "http://127.0.0.1:3000/api/dashboards/uid/abc",
                    "{\"message\":\"not found\"}",
                )),
                (reqwest::Method::GET, "/api/dashboards/uid/def") => Err(api_response(
                    404,
                    "http://127.0.0.1:3000/api/dashboards/uid/def",
                    "{\"message\":\"not found\"}",
                )),
                (reqwest::Method::GET, "/api/folders/old-folder") => Ok(Some(json!({
                    "uid": "old-folder",
                    "title": "Old Folder",
                    "parents": []
                }))),
                (reqwest::Method::POST, "/api/dashboards/db") => {
                    Err(test_support::message("dry-run must not post dashboards"))
                }
                _ => Err(test_support::message(format!("unexpected path {path}"))),
            }
        },
        &args,
    )
    .unwrap();

    assert_eq!(count, 2);
    assert_eq!(
        calls
            .borrow()
            .iter()
            .filter(|entry| entry.as_str() == "GET /api/folders/old-folder")
            .count(),
        1
    );
}

#[test]
fn import_dashboards_with_dry_run_summary_skips_unneeded_folder_lookup() {
    use std::cell::RefCell;
    use std::rc::Rc;

    let temp = tempdir().unwrap();
    let raw_dir = temp.path().join("raw");
    fs::create_dir_all(&raw_dir).unwrap();
    fs::write(
        raw_dir.join(EXPORT_METADATA_FILENAME),
        serde_json::to_string_pretty(&json!({
            "kind": "grafana-utils-dashboard-export-index",
            "schemaVersion": TOOL_SCHEMA_VERSION,
            "variant": "raw",
            "dashboardCount": 1,
            "indexFile": "index.json",
            "format": "grafana-web-import-preserve-uid"
        }))
        .unwrap(),
    )
    .unwrap();
    fs::write(
        raw_dir.join("dash.json"),
        serde_json::to_string_pretty(&json!({
            "dashboard": {
                "id": 7,
                "uid": "abc",
                "schemaVersion": 39,
                "title": "CPU"
            },
            "meta": {
                "folderUid": "old-folder"
            }
        }))
        .unwrap(),
    )
    .unwrap();

    let mut args = make_import_args(raw_dir);
    args.replace_existing = true;
    args.dry_run = true;

    let calls: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(Vec::new()));
    let calls_for_request = Rc::clone(&calls);

    let count = import_dashboards_with_request(
        move |method, path, _params, _payload| {
            calls_for_request
                .borrow_mut()
                .push(format!("{} {}", method.as_str(), path));
            match (method, path) {
                (reqwest::Method::GET, "/api/org") => Ok(Some(json!({"id":1}))),
                (reqwest::Method::GET, "/api/search") => Ok(Some(json!([]))),
                (reqwest::Method::GET, "/api/dashboards/uid/abc") => Ok(Some(json!({
                    "dashboard": {"id": 7, "uid": "abc", "title": "CPU", "version": 3},
                    "meta": {"folderUid": "new-folder"}
                }))),
                _ => Err(test_support::message(format!("unexpected path {path}"))),
            }
        },
        &args,
    )
    .unwrap();

    assert_eq!(count, 1);
    assert_eq!(
        calls.borrow().as_slice(),
        ["GET /api/org", "GET /api/dashboards/uid/abc"]
    );
}

#[test]
fn import_dashboards_with_dry_run_uses_search_summary_for_missing_action_lookup() {
    use std::cell::RefCell;
    use std::rc::Rc;

    let temp = tempdir().unwrap();
    let raw_dir = temp.path().join("raw");
    fs::create_dir_all(&raw_dir).unwrap();
    fs::write(
        raw_dir.join(EXPORT_METADATA_FILENAME),
        serde_json::to_string_pretty(&json!({
            "kind": "grafana-utils-dashboard-export-index",
            "schemaVersion": TOOL_SCHEMA_VERSION,
            "variant": "raw",
            "dashboardCount": 2,
            "indexFile": "index.json"
        }))
        .unwrap(),
    )
    .unwrap();
    fs::write(
        raw_dir.join("dash-a.json"),
        serde_json::to_string_pretty(&json!({"dashboard":{"uid":"abc","title":"CPU"}})).unwrap(),
    )
    .unwrap();
    fs::write(
        raw_dir.join("dash-b.json"),
        serde_json::to_string_pretty(&json!({"dashboard":{"uid":"def","title":"Mem"}})).unwrap(),
    )
    .unwrap();

    let args = make_import_args(raw_dir);
    let calls: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(Vec::new()));
    let calls_for_request = Rc::clone(&calls);

    let count = import_dashboards_with_request(
        move |_method, path, _params, _payload| {
            calls_for_request.borrow_mut().push(format!("GET {path}"));
            match path {
                "/api/search" => Ok(Some(json!([]))),
                "/api/dashboards/db" => {
                    Err(test_support::message("dry-run must not post dashboards"))
                }
                _ => Err(test_support::message(format!("unexpected path {path}"))),
            }
        },
        &args,
    )
    .unwrap();

    assert_eq!(count, 2);
    assert_eq!(
        calls
            .borrow()
            .iter()
            .filter(|entry| entry.starts_with("GET /api/dashboards/uid/"))
            .count(),
        0
    );
    assert_eq!(
        calls
            .borrow()
            .iter()
            .filter(|entry| entry == &"GET /api/search")
            .count(),
        1
    );
}
