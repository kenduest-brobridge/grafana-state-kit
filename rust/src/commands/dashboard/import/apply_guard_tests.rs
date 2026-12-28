use reqwest::Method;
use serde_json::{json, Value};
use std::fs;

use crate::common::{api_response, message, Result};
use crate::dashboard::dashboard_rust_tests::make_import_args;
use crate::dashboard::{ImportArgs, FOLDER_INVENTORY_FILENAME};

fn write_flat_raw_export(root: &std::path::Path, dashboard: Value) {
    fs::write(root.join("cpu.json"), dashboard.to_string()).unwrap();
    fs::write(
        root.join(FOLDER_INVENTORY_FILENAME),
        json!([{
            "uid": "infra",
            "title": "Infra",
            "path": "Platform / Infra",
            "parentUid": "platform",
            "org": "Main Org",
            "orgId": "1"
        }])
        .to_string(),
    )
    .unwrap();
}

#[allow(clippy::type_complexity)]
fn import_request<'a>(
    destination_folder_uid: &'a str,
    folder_exists: bool,
    writes: &'a mut Vec<Value>,
) -> impl FnMut(Method, &str, &[(String, String)], Option<&Value>) -> Result<Option<Value>> + 'a {
    move |method, path, _, payload| match (method.as_str(), path) {
        ("GET", "/api/org") => Ok(Some(json!({"id":1}))),
        ("GET", "/api/search") => Ok(Some(json!([{
            "uid": "cpu-main",
            "folderUid": destination_folder_uid
        }]))),
        ("GET", "/api/dashboards/uid/cpu-main") => Ok(Some(json!({
            "dashboard": {"id": 1, "uid": "cpu-main", "title": "Live CPU", "schemaVersion":38, "panels": [], "version": 3},
            "meta": {"folderUid": destination_folder_uid}
        }))),
        ("GET", "/api/folders/infra") if folder_exists => Ok(Some(json!({
            "uid": "infra",
            "title": "Infra",
            "parents": [{"uid": "platform", "title": "Platform"}]
        }))),
        ("GET", "/api/folders/infra") => Err(api_response(404, path, "folder not found")),
        ("POST", "/api/dashboards/db") => {
            writes.push(payload.unwrap().clone());
            Ok(Some(json!({"status": "success"})))
        }
        _ => Err(message(format!("Unexpected request: {method} {path}"))),
    }
}

fn folder_guard_args(root: &std::path::Path) -> ImportArgs {
    write_flat_raw_export(
        root,
        json!({
            "dashboard": {"uid": "cpu-main", "title": "Exported CPU", "schemaVersion": 38, "panels": []},
            "meta": {"folderUid": "infra"}
        }),
    );
    let mut args = make_import_args(root.to_path_buf());
    args.replace_existing = true;
    args.require_matching_folder_path = true;
    args
}

#[test]
fn dashboard_backup_precedes_writes_and_refuses_reuse() {
    let temp = tempfile::tempdir().unwrap();
    let input = temp.path().join("input");
    fs::create_dir(&input).unwrap();
    let backup = temp.path().join("before");
    let mut args = folder_guard_args(&input);
    args.backup_dir = Some(backup.clone());
    let mut writes = Vec::new();
    args.dry_run = true;
    super::apply::import_dashboards_with_request(import_request("infra", true, &mut writes), &args)
        .unwrap();
    assert!(!backup.exists());
    args.dry_run = false;
    let saved = backup.join("raw/000001.json");
    {
        let mut request = import_request("infra", true, &mut writes);
        super::apply::import_dashboards_with_request(
            |method, path, params, body| {
                if method == Method::POST {
                    let live: Value = serde_json::from_slice(&fs::read(&saved).unwrap()).unwrap();
                    assert_eq!(live["dashboard"]["title"], "Live CPU");
                    assert_eq!(live["meta"]["folderUid"], "infra");
                }
                request(method, path, params, body)
            },
            &args,
        )
        .unwrap();
    }
    assert_eq!(writes.len(), 1);
    let original = fs::read(&saved).unwrap();
    for dir in [
        backup,
        temp.path().join("missing/backup"),
        input.join("nested"),
    ] {
        args.backup_dir = Some(dir);
        assert!(super::apply::import_dashboards_with_request(
            import_request("infra", true, &mut writes),
            &args
        )
        .is_err());
        assert_eq!(writes.len(), 1);
        assert_eq!(fs::read(&saved).unwrap(), original);
    }
}

#[test]
fn guarded_backup_rejects_late_provisioned_target_before_first_write() {
    let temp = tempfile::tempdir().unwrap();
    let input = temp.path().join("input");
    fs::create_dir(&input).unwrap();
    for uid in ["a", "b"] {
        fs::write(
            input.join(format!("{uid}.json")),
            json!({"uid":uid,"title":"new","schemaVersion":40,"panels":[]}).to_string(),
        )
        .unwrap();
    }
    let mut args = make_import_args(input);
    args.replace_existing = true;
    args.dry_run = false;
    args.backup_dir = Some(temp.path().join("before"));
    let mut writes = 0;
    let error = super::apply::import_dashboards_with_request(|method,path,_,_| {
        if method == Method::POST {
            writes += 1;
            return Ok(Some(json!({"status":"success"})));
        }
        let uid = path.strip_prefix("/api/dashboards/uid/").unwrap();
        Ok(Some(json!({"dashboard":{"uid":uid,"id":1,"version":1,"title":"old","schemaVersion":40,"panels":[]},"meta":{"provisioned":uid=="b"}})))
    },&args).unwrap_err();
    assert!(error.to_string().contains("file-provisioned"), "{error}");
    assert_eq!(writes, 0);
}

#[test]
fn classic_overwrite_preview_rejects_missing_schema_before_issuing_fingerprint() {
    let temp = tempfile::tempdir().unwrap();
    let mut args = folder_guard_args(temp.path());
    write_flat_raw_export(
        temp.path(),
        json!({"uid":"cpu-main","title":"CPU","panels":[]}),
    );
    for preview in [true, false] {
        args.dry_run = preview;
        let mut writes = Vec::new();
        let error = super::apply::import_dashboards_with_request(
            import_request("infra", true, &mut writes),
            &args,
        )
        .unwrap_err();
        assert!(
            error.to_string().contains("missing-schema-version"),
            "{error}"
        );
        assert!(writes.is_empty());
    }
}

#[test]
fn stale_batch_fingerprint_stops_before_first_write() {
    let temp = tempfile::tempdir().unwrap();
    let mut args = folder_guard_args(temp.path());
    args.dry_run = false;
    args.if_match = Some("0".repeat(64));
    let mut writes = Vec::new();
    let result = super::apply::import_dashboards_with_request(
        import_request("infra", true, &mut writes),
        &args,
    );
    assert!(writes.is_empty());
    assert!(result.unwrap_err().to_string().contains("changed"));
}

#[test]
fn classic_duplicate_uid_cannot_skip_against_a_stale_no_change_snapshot() {
    let temp = tempfile::tempdir().unwrap();
    let old = json!({"uid":"cpu","title":"Old","schemaVersion":39,"panels":[]});
    let mut new = old.clone();
    new["title"] = json!("New");
    fs::write(temp.path().join("a.json"), new.to_string()).unwrap();
    fs::write(temp.path().join("b.json"), old.to_string()).unwrap();
    let mut live = json!({"dashboard":old,"meta":{}});
    live["dashboard"]["id"] = json!(7);
    live["dashboard"]["version"] = json!(9);
    let mut args = make_import_args(temp.path().into());
    args.replace_existing = true;
    for preview in [false, true] {
        args.dry_run = preview;
        let mut writes = 0;
        let result = super::apply::import_dashboards_with_request(
            |method, path, _, _| match (method.as_str(), path) {
                ("GET", "/api/dashboards/uid/cpu") => Ok(Some(live.clone())),
                ("GET", "/api/org") => Ok(Some(json!({"id":1}))),
                ("POST", "/api/dashboards/db") => {
                    writes += 1;
                    Ok(Some(json!({"status":"success","uid":"cpu"})))
                }
                _ => panic!("Unexpected request {method} {path}"),
            },
            &args,
        );
        assert_eq!(writes, 0, "{result:?}");
        let error = result.unwrap_err().to_string();
        for detail in ["Duplicate dashboard UID", "cpu", "a.json", "b.json"] {
            assert!(error.contains(detail), "{error}");
        }
    }
}

#[test]
fn classic_mapped_preflight_checks_pinned_documents_after_source_removal() {
    let temp = tempfile::tempdir().unwrap();
    let first = temp.path().join("cpu.json");
    let second = temp.path().join("mem.json");
    fs::write(
        &first,
        json!({"uid":"cpu","title":"CPU","schemaVersion":39,"panels":[]}).to_string(),
    )
    .unwrap();
    fs::write(
        &second,
        json!({"uid":"mem","title":"Mem","schemaVersion":39,
            "panels":[{"datasource":{"uid":"old","type":"prometheus"}}]
        })
        .to_string(),
    )
    .unwrap();
    let mut args = make_import_args(temp.path().into());
    args.map_datasource = vec!["old=stage".into()];
    args.dry_run = false;
    let mapped = super::apply::datasource_mapping::MappedDashboards::prepare(
        &args,
        &[first, second.clone()],
        temp.path(),
        None,
    )
    .unwrap();
    fs::remove_file(second).unwrap();
    let error = super::validation::validate_dashboard_import_dependencies_with_request(
        |method, path, _, _| match (method.as_str(), path) {
            ("GET", "/api/datasources") => Ok(Some(json!([]))),
            _ => panic!("Unexpected request {method} {path}"),
        },
        temp.path(),
        &mapped,
        false,
        None,
    )
    .unwrap_err()
    .to_string();
    assert!(error.contains("stage") && error.contains("mem"), "{error}");
}

#[test]
fn classic_selected_preflight_ignores_unselected_duplicates_and_dependencies() {
    let temp = tempfile::tempdir().unwrap();
    let selected = temp.path().join("selected.json");
    let mut doc = json!({"uid":"cpu","title":"CPU","schemaVersion":39,"panels":[]});
    fs::write(&selected, doc.to_string()).unwrap();
    doc["panels"] = json!([{"datasource":{"uid":"missing","type":"prometheus"}}]);
    fs::write(temp.path().join("other.json"), doc.to_string()).unwrap();
    let mut args = make_import_args(temp.path().into());
    args.interactive = true;
    args.dry_run = false;
    let mapped = super::apply::datasource_mapping::MappedDashboards::prepare(
        &args,
        &[selected],
        temp.path(),
        None,
    )
    .unwrap();
    super::validation::validate_dashboard_import_dependencies_with_request(
        |_, path, _, _| panic!("Unexpected request {path}"),
        temp.path(),
        &mapped,
        false,
        None,
    )
    .unwrap();
}

#[test]
fn classic_no_change_respects_content_folder_and_update_policy() {
    let temp = tempfile::tempdir().unwrap();
    let source = json!({"uid":"cpu-main","title":"CPU","version":1,"schemaVersion":39,
        "panels":[{"id":1,"type":"timeseries","version":2}]});
    fs::write(temp.path().join("cpu.json"), source.to_string()).unwrap();
    for scenario in [
        "same",
        "update-only",
        "panel",
        "folder",
        "schema",
        "blocked",
    ] {
        let mut args = make_import_args(temp.path().into());
        args.update_existing_only = scenario == "update-only";
        args.replace_existing = !args.update_existing_only;
        if scenario == "folder" {
            args.import_folder_uid = Some("infra".into());
        }
        let mut live = json!({"dashboard":source,"meta":{"folderUid":"ops"}});
        live["dashboard"]["id"] = json!(7);
        live["dashboard"]["version"] = json!(9);
        match scenario {
            "panel" => live["dashboard"]["panels"][0]["version"] = json!(3),
            "schema" => live["dashboard"]["schemaVersion"] = json!(40),
            "blocked" => live["meta"]["provisioned"] = json!(true),
            _ => {}
        }
        let mut writes = Vec::new();
        let mut request =
            |method: Method, path: &str, _: &[(String, String)], body: Option<&Value>| match (
                method.as_str(),
                path,
            ) {
                ("GET", "/api/dashboards/uid/cpu-main") => Ok(Some(live.clone())),
                ("GET", "/api/plugins") => Ok(Some(json!([{"id":"timeseries","type":"panel"}]))),
                ("GET", "/api/datasources") => Ok(Some(json!([]))),
                ("POST", "/api/dashboards/db") => {
                    writes.push(body.unwrap().clone());
                    Ok(Some(json!({"status":"success"})))
                }
                _ => panic!("Unexpected request {method} {path}"),
            };
        let preview =
            super::dry_run::collect_import_dry_run_report_with_request(&mut request, &args)
                .unwrap();
        let expected = match scenario {
            "same" | "update-only" => "no_change",
            "blocked" => "blocked-existing",
            _ => "update",
        };
        assert_eq!(preview.dashboard_records[0][2], expected, "{scenario}");
        let report = super::render::build_import_dry_run_json_value(&preview);
        assert_eq!(
            report["summary"]["noChangeDashboards"],
            usize::from(expected == "no_change")
        );
        args.dry_run = false;
        let result = super::apply::import_dashboards_with_request(request, &args);
        if scenario == "blocked" {
            assert!(result.unwrap_err().to_string().contains("file-provisioned"));
        } else {
            assert_eq!(result.unwrap(), usize::from(expected == "update"));
        }
        assert_eq!(
            writes.len(),
            usize::from(expected == "update"),
            "{scenario}"
        );
        if let Some(write) = writes.first() {
            assert_eq!(write["dashboard"]["version"], 9);
            assert_eq!(write["overwrite"], false);
        }
    }
}

#[test]
fn classic_create_only_does_not_send_source_version_as_update_authority() {
    let temp = tempfile::tempdir().unwrap();
    let mut args = make_import_args(temp.path().to_path_buf());
    args.dry_run = false;
    args.replace_existing = false;
    let path = temp.path().join("cpu.json");
    let document = json!({"dashboard":{"id":2,"uid":"cpu-main","title":"CPU","version":1,"schemaVersion":39,"panels":[]}});
    fs::write(&path, document.to_string()).unwrap();
    let mut writes = Vec::new();
    super::apply::import_dashboards_with_request(
        |method, path, _, body| match (method.as_str(), path) {
            ("GET", "/api/search") => Ok(Some(json!([]))),
            ("POST", "/api/dashboards/db") => {
                writes.push(body.unwrap().clone());
                Ok(Some(json!({"status":"success"})))
            }
            _ => panic!("Unexpected request {method} {path}"),
        },
        &args,
    )
    .unwrap();
    assert_eq!(writes.len(), 1);
    assert_eq!(writes[0]["overwrite"], false);
    assert!(writes[0]["dashboard"].get("version").is_none());
    assert_eq!(writes[0]["dashboard"]["schemaVersion"], 39);
    assert_eq!(fs::read_to_string(path).unwrap(), document.to_string());
}

#[test]
fn classic_target_requires_a_positive_numeric_id_before_preview_or_write() {
    let temp = tempfile::tempdir().unwrap();
    let mut args = make_import_args(temp.path().into());
    args.replace_existing = true;
    fs::write(
        temp.path().join("cpu.json"),
        json!({"id":2,"uid":"cpu-main","title":"CPU","schemaVersion":39}).to_string(),
    )
    .unwrap();
    for id in [
        None,
        Some(json!(null)),
        Some(json!("9")),
        Some(json!(0)),
        Some(json!(-1)),
        Some(json!(1.5)),
        Some(json!(u64::MAX)),
    ] {
        let mut target = json!({"dashboard":{"uid":"cpu-main","version":7}});
        if let Some(id) = id {
            target["dashboard"]["id"] = id;
        }
        for preview in [false, true] {
            args.dry_run = preview;
            let error = super::apply::import_dashboards_with_request(
                |method, path, _, _| match (method.as_str(), path) {
                    ("GET", "/api/search") => Ok(Some(json!([]))),
                    ("GET", "/api/dashboards/uid/cpu-main") => Ok(Some(target.clone())),
                    ("GET", "/api/org") => Ok(Some(json!({"id":1}))),
                    _ => panic!("Unexpected request {method} {path} for {target}"),
                },
                &args,
            )
            .unwrap_err();
            assert!(error.to_string().contains("dashboard ID"), "{error}");
        }
    }
}

#[test]
fn classic_replace_uses_target_revision_and_propagates_conflicts() {
    let temp = tempfile::tempdir().unwrap();
    let mut args = make_import_args(temp.path().to_path_buf());
    args.dry_run = false;
    args.replace_existing = true;
    fs::write(
        temp.path().join("cpu.json"),
        json!({"dashboard":{"id":2,"uid":"cpu-main","title":"CPU","version":2,"schemaVersion":39}})
            .to_string(),
    )
    .unwrap();
    args.dry_run = true;
    for version in [json!(null), json!(0), json!("1")] {
        let error = super::apply::import_dashboards_with_request(
            |method, path, _, _| match (method.as_str(), path) {
                ("GET", "/api/search") => Ok(Some(json!([]))),
                ("GET", "/api/dashboards/uid/cpu-main") => Ok(Some(
                    json!({"dashboard":{"uid":"cpu-main","version":version}}),
                )),
                ("GET", "/api/org") => Ok(Some(json!({"id":1}))),
                _ => panic!("Unexpected request {method} {path}"),
            },
            &args,
        )
        .unwrap_err();
        assert!(error.to_string().contains("current version"));
    }
    args.dry_run = false;
    for scenario in ["changed", "appeared", "unversioned"] {
        let mut writes = Vec::new();
        let error = super::apply::import_dashboards_with_request(
            |method, path, _, body| match (method.as_str(), path) {
                ("GET", "/api/search") => Ok(Some(json!([]))),
                ("GET", "/api/dashboards/uid/cpu-main") => match scenario {
                    "appeared" => Err(api_response(404, path, "missing")),
                    "unversioned" => Ok(Some(json!({"dashboard":{"uid":"cpu-main"}}))),
                    _ => Ok(Some(
                        json!({"dashboard":{"id":9,"uid":"cpu-main","version":7}}),
                    )),
                },
                ("POST", "/api/dashboards/db") => {
                    writes.push(body.unwrap().clone());
                    Err(api_response(409, path, "version mismatch"))
                }
                _ => panic!("Unexpected request {method} {path}"),
            },
            &args,
        )
        .unwrap_err();
        if scenario == "unversioned" {
            assert!(error.to_string().contains("current version"));
            assert!(writes.is_empty());
            continue;
        }
        assert_eq!(writes.len(), 1, "{error}");
        assert_eq!(writes[0]["overwrite"], false);
        assert_eq!(error.status_code(), Some(409), "{error}");
        let dashboard = &writes[0]["dashboard"];
        if scenario == "changed" {
            assert_eq!(dashboard["id"], 9);
            assert_eq!(dashboard["version"], 7);
        } else {
            assert!(dashboard["id"].is_null());
            assert!(dashboard.get("version").is_none());
        }
    }
}

#[test]
fn classic_target_search_miss_does_not_allow_overwrite() {
    let temp = tempfile::tempdir().unwrap();
    let mut args = folder_guard_args(temp.path());
    args.require_matching_folder_path = false;
    let request = |method: Method, path: &str, _: &[(String, String)], _: Option<&Value>| match (
        method.as_str(),
        path,
    ) {
        ("GET", "/api/search") => Ok(Some(json!([]))),
        ("GET", "/api/dashboards/uid/cpu-main") => Ok(Some(json!({
            "dashboard": {"uid":"cpu-main"}, "meta": {"provisioned": true}
        }))),
        _ => panic!("Unexpected request: {method} {path}"),
    };
    let preview =
        super::dry_run::collect_import_dry_run_report_with_request(request, &args).unwrap();
    assert!(preview.dashboard_records[0][6].contains("file-provisioned"));
    args.dry_run = false;
    let error = super::apply::import_dashboards_with_request(request, &args).unwrap_err();
    assert!(error.to_string().contains("file-provisioned"));
}

#[test]
fn classic_target_read_must_succeed_before_write() {
    let temp = tempfile::tempdir().unwrap();
    let mut args = folder_guard_args(temp.path());
    args.require_matching_folder_path = false;
    args.dry_run = false;
    for status in [401, 403, 500, 200] {
        let error = super::apply::import_dashboards_with_request(
            |method, path, _, _| match (method.as_str(), path) {
                ("GET", "/api/search") => Ok(Some(json!([]))),
                ("GET", "/api/dashboards/uid/cpu-main") if status == 200 => {
                    Ok(Some(json!({"dashboard":{"uid":"wrong"}})))
                }
                ("GET", "/api/dashboards/uid/cpu-main") => {
                    Err(api_response(status, path, "failed"))
                }
                _ => panic!("Unexpected request: {method} {path}"),
            },
            &args,
        )
        .unwrap_err();
        if status != 200 {
            assert_eq!(error.status_code(), Some(status));
        } else {
            assert!(error.to_string().contains("cpu-main"));
        }
    }
}

#[test]
fn classic_target_update_only_skips_stale_search_hit() {
    let temp = tempfile::tempdir().unwrap();
    let mut args = folder_guard_args(temp.path());
    args.require_matching_folder_path = false;
    args.replace_existing = false;
    args.update_existing_only = true;
    args.dry_run = false;
    let count = super::apply::import_dashboards_with_request(
        |method, path, _, _| match (method.as_str(), path) {
            ("GET", "/api/search") => Ok(Some(json!([{"uid":"cpu-main","folderUid":"infra"}]))),
            ("GET", "/api/dashboards/uid/cpu-main") => Err(api_response(404, path, "gone")),
            _ => panic!("Unexpected request: {method} {path}"),
        },
        &args,
    )
    .unwrap();
    assert_eq!(count, 0);
}

#[test]
fn flat_raw_index_guards_updates_without_implicitly_ensuring_folders() {
    let temp = tempfile::tempdir().unwrap();
    let mut args = make_import_args(temp.path().into());
    args.replace_existing = true;
    args.require_matching_folder_path = true;
    for (file, value) in [
        (
            "cpu.json",
            json!({"uid":"cpu-main","title":"CPU","schemaVersion":38,"panels":[]}),
        ),
        (
            "index.json",
            json!([{"uid":"cpu-main","folderUid":"infra","folderPath":"Infra","orgId":"1"}]),
        ),
        (
            FOLDER_INVENTORY_FILENAME,
            json!([{"uid":"infra","title":"Infra","path":"Infra","org":"Main","orgId":"1"}]),
        ),
    ] {
        fs::write(temp.path().join(file), value.to_string()).unwrap();
    }
    let mut writes = Vec::new();
    let preview = super::dry_run::collect_import_dry_run_report_with_request(
        import_request("general", true, &mut writes),
        &args,
    )
    .unwrap();
    args.dry_run = false;
    let imported = super::apply::import_dashboards_with_request(
        import_request("general", true, &mut writes),
        &args,
    )
    .unwrap();
    assert_eq!(preview.dashboard_records[0][2], "skip-folder-mismatch");
    assert_eq!(imported, 0);
    assert!(writes.is_empty());

    let imported = super::apply::import_dashboards_with_request(
        |method, path, _, payload| match (method.as_str(), path) {
            ("GET", "/api/dashboards/uid/cpu-main") => Err(api_response(404, path, "missing")),
            ("GET", "/api/search") => Ok(Some(json!([]))),
            ("POST", "/api/dashboards/db") => {
                assert!(payload.unwrap().get("folderUid").is_none());
                Ok(Some(json!({"status":"success","uid":"cpu-main"})))
            }
            _ => panic!("Unexpected {method} {path}"),
        },
        &args,
    )
    .unwrap();
    assert_eq!(imported, 1);
}

#[test]
fn flat_export_folder_guard_updates_matching_folder_in_preview_and_apply() {
    let temp = tempfile::tempdir().unwrap();
    let mut args = folder_guard_args(temp.path());
    let mut writes = Vec::new();
    let preview = super::dry_run::collect_import_dry_run_report_with_request(
        import_request("infra", true, &mut writes),
        &args,
    )
    .unwrap();
    assert_eq!(preview.dashboard_records[0][2], "update");
    assert_eq!(preview.dashboard_records[0][4], "Platform / Infra");
    assert!(writes.is_empty());

    args.dry_run = false;
    let imported = super::apply::import_dashboards_with_request(
        import_request("infra", true, &mut writes),
        &args,
    )
    .unwrap();
    assert_eq!(imported, 1);
    assert_eq!(writes.len(), 1);
    assert_eq!(writes[0]["folderUid"], "infra");
}

#[test]
fn flat_export_folder_guard_skips_general_target_in_preview_and_apply() {
    let temp = tempfile::tempdir().unwrap();
    let mut args = folder_guard_args(temp.path());
    let mut writes = Vec::new();
    let preview = super::dry_run::collect_import_dry_run_report_with_request(
        import_request("general", true, &mut writes),
        &args,
    )
    .unwrap();
    assert_eq!(preview.dashboard_records[0][2], "skip-folder-mismatch");
    assert!(writes.is_empty());

    args.dry_run = false;
    let imported = super::apply::import_dashboards_with_request(
        import_request("general", true, &mut writes),
        &args,
    )
    .unwrap();
    assert_eq!(imported, 0);
    assert!(writes.is_empty());
}

#[test]
fn folder_guard_skips_existing_target_with_unknown_folder_path() {
    let temp = tempfile::tempdir().unwrap();
    let mut args = folder_guard_args(temp.path());
    let mut writes = Vec::new();
    let preview = super::dry_run::collect_import_dry_run_report_with_request(
        import_request("infra", false, &mut writes),
        &args,
    )
    .unwrap();
    assert_eq!(preview.dashboard_records[0][2], "skip-folder-mismatch");
    assert!(preview.dashboard_records[0][6].starts_with("folder-path-unknown"));
    assert!(writes.is_empty());

    args.dry_run = false;
    let imported = super::apply::import_dashboards_with_request(
        import_request("infra", false, &mut writes),
        &args,
    )
    .unwrap();
    assert_eq!(imported, 0);
    assert!(writes.is_empty());
}

#[test]
fn update_existing_only_skips_dashboard_without_uid() {
    let temp = tempfile::tempdir().unwrap();
    fs::write(
        temp.path().join("cpu.json"),
        json!({"title": "New CPU", "schemaVersion": 38, "panels": []}).to_string(),
    )
    .unwrap();
    fs::write(
        temp.path().join("mem.json"),
        json!({"uid":"","title":"New Mem","schemaVersion":38,"panels":[]}).to_string(),
    )
    .unwrap();
    let mut args = make_import_args(temp.path().to_path_buf());
    args.update_existing_only = true;
    let mut writes = Vec::new();
    let preview = super::dry_run::collect_import_dry_run_report_with_request(
        import_request("general", true, &mut writes),
        &args,
    )
    .unwrap();
    assert_eq!(preview.dashboard_records[0][2], "skip-missing");
    assert_eq!(preview.skipped_missing_count, 2);

    args.dry_run = false;
    let imported = super::apply::import_dashboards_with_request(
        import_request("general", true, &mut writes),
        &args,
    )
    .unwrap();
    assert_eq!(imported, 0);
    assert!(writes.is_empty());
}
