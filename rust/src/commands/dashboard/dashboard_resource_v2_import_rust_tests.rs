use super::{DashboardCliArgs, DashboardCommand, DashboardImportInputFormat};
use clap::Parser;
use serde_json::{json, Value};
use std::fs;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::thread;
use tempfile::tempdir;

use super::import::{
    dashboard_v2_managed_source, dashboard_v2_resources_equal, discover_dashboard_v2_resources,
    import_dashboards_with_client, import_dashboards_with_request,
    normalize_dashboard_v2_create_payload, normalize_dashboard_v2_update_payload,
    validate_import_output_columns, validate_resource_v2_import_args,
};

#[cfg(unix)]
#[test]
fn artifact_guard_no_overwrite_rejects_dangling_symlink() {
    let temp = tempdir().unwrap();
    let output = temp.path().join("export.json");
    let target = temp.path().join("unrelated.json");
    std::os::unix::fs::symlink(&target, &output).unwrap();
    assert!(super::files::write_dashboard(&json!({}), &output, false).is_err());
    assert!(!target.exists());
}

fn spawn_resource_v2_server(
    responses: Vec<(&'static str, &'static str)>,
) -> (String, Arc<Mutex<Vec<String>>>, thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let requests = Arc::new(Mutex::new(Vec::new()));
    let captured = Arc::clone(&requests);
    let address = listener.local_addr().unwrap();
    let handle = thread::spawn(move || {
        for (status, body) in responses {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = Vec::new();
            let mut buffer = [0_u8; 4096];
            loop {
                let count = stream.read(&mut buffer).unwrap();
                assert_ne!(count, 0, "client closed before sending a complete request");
                request.extend_from_slice(&buffer[..count]);
                let Some(header_end) = request.windows(4).position(|part| part == b"\r\n\r\n")
                else {
                    continue;
                };
                let headers = String::from_utf8_lossy(&request[..header_end + 4]);
                let content_length = headers
                    .lines()
                    .find_map(|line| {
                        line.to_ascii_lowercase()
                            .strip_prefix("content-length: ")
                            .map(str::to_string)
                    })
                    .and_then(|value| value.parse::<usize>().ok())
                    .unwrap_or(0);
                if request.len() >= header_end + 4 + content_length {
                    break;
                }
            }
            captured
                .lock()
                .unwrap()
                .push(String::from_utf8_lossy(&request).into_owned());
            let response = format!(
                "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            stream.write_all(response.as_bytes()).unwrap();
        }
    });
    (format!("http://{address}"), requests, handle)
}

fn parse_resource_v2_import(extra: &[&str]) -> super::ImportArgs {
    let mut argv = vec![
        "grafana-util",
        "import",
        "--input-dir",
        "./resource-v2",
        "--input-format",
        "resource-v2",
    ];
    argv.extend_from_slice(extra);
    match DashboardCliArgs::try_parse_from(argv).unwrap().command {
        DashboardCommand::Import(args) => args,
        _ => panic!("expected dashboard import"),
    }
}

#[test]
fn missing_only_v2_creates_only_absent_names_and_skips_concurrent_creation() {
    let temp = tempdir().unwrap();
    for name in ["existing", "late", "new"] {
        write_resource(&temp.path().join(format!("{name}.json")), name);
    }
    let mut args = parse_resource_v2_import(&["--missing-only", "--yes"]);
    args.input_dir = temp.path().into();
    let mut late_reads = 0;
    let mut writes = Vec::new();
    let count = import_dashboards_with_request(
        |method, path, _, body| {
            if method == reqwest::Method::POST {
                assert!(path.ends_with("/dashboards"));
                let payload = body.unwrap();
                writes.push(payload["metadata"]["name"].clone());
                return Ok(Some(payload.clone()));
            }
            assert_eq!(method, reqwest::Method::GET);
            if path.ends_with("/dashboards") {
                return Ok(Some(json!({"kind":"DashboardList","apiVersion":"dashboard.grafana.app/v2","metadata":{},"items":[]})));
            }
            let name = path.rsplit('/').next().unwrap();
            if name == "late" {
                late_reads += 1;
            }
            if name == "existing" || (name == "late" && late_reads == 2) {
                return Ok(Some(json!({"apiVersion":"dashboard.grafana.app/v2","kind":"Dashboard",
                    "metadata":{"name":name,"namespace":"default","resourceVersion":"7","annotations":{"grafana.app/managerId":"managed"}},
                    "spec":{"title":"live","elements":{}}})));
            }
            Err(crate::common::api_response(404, path, "missing"))
        },
        &args,
    ).unwrap();
    assert_eq!(count, 1);
    assert_eq!(writes, [json!("new")]);
}

#[test]
fn v2_stale_fingerprint_rejects_update_without_put() {
    let temp = tempdir().unwrap();
    let mut args = parse_resource_v2_import(&["--overwrite", "--if-match", &"0".repeat(64)]);
    args.input_dir = temp.path().into();
    let mut dashboard = json!({"kind":"Dashboard","apiVersion":"dashboard.grafana.app/v2",
        "metadata":{"name":"cpu","namespace":"default","resourceVersion":"8","uid":"abc"},
        "spec":{"title":"New","elements":{}}});
    fs::write(temp.path().join("cpu.json"), dashboard.to_string()).unwrap();
    dashboard["spec"]["title"] = json!("Live");
    let error = import_dashboards_with_request(|method,path,_,_| {
        assert_eq!(method, reqwest::Method::GET);
        if path.ends_with("/dashboards") {
            return Ok(Some(json!({"kind":"DashboardList","apiVersion":"dashboard.grafana.app/v2","metadata":{},"items":[]})));
        }
        assert!(path.ends_with("/dashboards/cpu"));
        Ok(Some(dashboard.clone()))
    },&args).unwrap_err();
    assert!(
        error.to_string().contains("changed after preview"),
        "{error}"
    );
}

#[test]
fn comparison_ignores_server_added_deprecated_internal_id_label() {
    let desired = json!({"apiVersion":"dashboard.grafana.app/v2","kind":"Dashboard","metadata":{"name":"cpu","namespace":"default"},"spec":{"title":"CPU","elements":{}}});
    let mut live = desired.clone();
    live["metadata"]["labels"] = json!({"grafana.app/deprecatedInternalID":"123"});
    live["metadata"]["resourceVersion"] = json!("9");
    assert!(dashboard_v2_resources_equal(&desired, &live).unwrap());
}

#[test]
fn mutation_payload_strips_server_owned_deprecated_internal_id_label() {
    let source = json!({
        "apiVersion":"dashboard.grafana.app/v2",
        "kind":"Dashboard",
        "metadata":{
            "name":"cpu",
            "labels":{
                "grafana.app/deprecatedInternalID":"123",
                "example.com/team":"observability"
            }
        },
        "spec":{"title":"CPU","elements":{}}
    });

    let payload = normalize_dashboard_v2_create_payload(&source, "default", None, "").unwrap();
    assert_eq!(
        payload.pointer("/metadata/labels/example.com~1team"),
        Some(&json!("observability"))
    );
    assert!(payload
        .pointer("/metadata/labels/grafana.app~1deprecatedInternalID")
        .is_none());
}

#[test]
fn comparison_ignores_grafana_v2_schema_defaults_added_after_create() {
    let desired = json!({
        "apiVersion":"dashboard.grafana.app/v2",
        "kind":"Dashboard",
        "metadata":{"name":"cpu","namespace":"default"},
        "spec":{"title":"CPU","elements":{}}
    });
    let live = json!({
        "apiVersion":"dashboard.grafana.app/v2",
        "kind":"Dashboard",
        "metadata":{"name":"cpu","namespace":"default","resourceVersion":"9"},
        "spec":{
            "annotations":null,
            "cursorSync":"",
            "elements":{},
            "layout":{"kind":"GridLayout","spec":{"items":null}},
            "links":null,
            "preload":false,
            "tags":null,
            "timeSettings":{
                "from":"",
                "to":"",
                "autoRefresh":"",
                "autoRefreshIntervals":null,
                "hideTimepicker":false,
                "fiscalYearStartMonth":0
            },
            "title":"CPU",
            "variables":null
        }
    });

    assert!(dashboard_v2_resources_equal(&desired, &live).unwrap());
}

#[test]
fn ownership_detection_uses_explicit_metadata_signals_not_arbitrary_text() {
    let ordinary = json!({
        "metadata": {
            "annotations": {"example.com/note": "repository migration dashboard"}
        }
    });
    assert_eq!(dashboard_v2_managed_source(&ordinary), None);

    let git_sync = json!({
        "metadata": {
            "annotations": {"grafana.app/managedBy": "repository"}
        }
    });
    assert_eq!(
        dashboard_v2_managed_source(&git_sync),
        Some("Git Sync-managed")
    );

    let provisioned = json!({"metadata": {"provisioned": true}});
    assert_eq!(
        dashboard_v2_managed_source(&provisioned),
        Some("file-provisioned")
    );

    let plugin_managed = json!({"metadata": {"managedBy": {"kind": "plugin"}}});
    assert_eq!(
        dashboard_v2_managed_source(&plugin_managed),
        Some("managed-unknown")
    );
}

#[test]
fn parser_accepts_resource_v2_input_format_and_namespace() {
    let args = parse_resource_v2_import(&["--resource-namespace", "stacks-123"]);
    assert_eq!(args.input_format, DashboardImportInputFormat::ResourceV2);
    assert_eq!(args.resource_namespace.as_deref(), Some("stacks-123"));
}

#[test]
fn parser_defaults_dashboard_import_to_auto() {
    let args =
        match DashboardCliArgs::try_parse_from(["grafana-util", "import", "--input-dir", "./raw"])
            .unwrap()
            .command
        {
            DashboardCommand::Import(args) => args,
            _ => panic!("expected dashboard import"),
        };
    assert_eq!(args.input_format, DashboardImportInputFormat::Auto);
    assert_eq!(args.resource_namespace, None);
}

#[test]
fn parser_preserves_explicit_classic_import_mode() {
    let args = match DashboardCliArgs::try_parse_from([
        "grafana-util",
        "import",
        "--input-dir",
        "./raw",
        "--input-format",
        "raw",
    ])
    .unwrap()
    .command
    {
        DashboardCommand::Import(args) => args,
        _ => panic!("expected dashboard import"),
    };

    assert_eq!(args.input_format, DashboardImportInputFormat::Raw);
}

#[test]
fn output_format_is_preview_only_at_parser_and_runtime_boundaries() {
    let parser_error = DashboardCliArgs::try_parse_from([
        "grafana-util",
        "import",
        "--input-dir",
        "./raw",
        "--yes",
        "--output-format",
        "json",
    ])
    .unwrap_err()
    .to_string();
    assert!(parser_error.contains("--yes"), "{parser_error}");

    let mut args = parse_resource_v2_import(&["--dry-run", "--output-format", "json"]);
    args.dry_run = false;
    args.yes = true;
    let mut requested = false;
    let runtime_error = import_dashboards_with_request(
        |_, _, _, _| {
            requested = true;
            Ok(None)
        },
        &args,
    )
    .unwrap_err()
    .to_string();
    assert!(runtime_error.contains("--output-format"), "{runtime_error}");
    assert!(!requested);
}

#[test]
fn import_output_columns_are_validated_for_the_selected_input_lane() {
    let resource_args =
        parse_resource_v2_import(&["--dry-run", "--table", "--output-columns", "uid"]);
    let resource_error = validate_import_output_columns(&resource_args)
        .unwrap_err()
        .to_string();
    assert!(resource_error.contains("uid"), "{resource_error}");
    assert!(resource_error.contains("resource-v2"), "{resource_error}");

    let classic_args = match DashboardCliArgs::try_parse_from([
        "grafana-util",
        "import",
        "--input-dir",
        "./raw",
        "--dry-run",
        "--table",
        "--output-columns",
        "namespace",
    ])
    .unwrap()
    .command
    {
        DashboardCommand::Import(args) => args,
        _ => panic!("expected dashboard import"),
    };
    let classic_error = validate_import_output_columns(&classic_args)
        .unwrap_err()
        .to_string();
    assert!(classic_error.contains("namespace"), "{classic_error}");
    assert!(classic_error.contains("classic"), "{classic_error}");
}

#[test]
fn resource_v2_rejects_each_incompatible_classic_flag() {
    let cases: &[(&[&str], &str)] = &[
        (&["--org-id", "2"], "--org-id"),
        (&["--use-export-org"], "--use-export-org"),
        (&["--use-export-org", "--only-org-id", "2"], "--only-org-id"),
        (
            &["--use-export-org", "--create-missing-orgs"],
            "--create-missing-orgs",
        ),
        (
            &["--require-matching-export-org"],
            "--require-matching-export-org",
        ),
        (
            &["--require-matching-folder-path"],
            "--require-matching-folder-path",
        ),
        (&["--ensure-folders"], "--ensure-folders"),
        (&["--strict-schema"], "--strict-schema"),
        (
            &["--strict-schema", "--target-schema-version", "42"],
            "--target-schema-version",
        ),
    ];

    for (flags, expected_flag) in cases {
        let args = parse_resource_v2_import(flags);
        let error = validate_resource_v2_import_args(&args)
            .unwrap_err()
            .to_string();
        assert!(
            error.contains(expected_flag),
            "expected {expected_flag} in {error}"
        );
    }
}

#[test]
fn incompatible_resource_v2_flags_fail_before_discovery_or_network() {
    let args = parse_resource_v2_import(&["--org-id", "2"]);
    let mut requests = 0;
    let error = import_dashboards_with_request(
        |_method, _path, _params, _payload| {
            requests += 1;
            Ok(None)
        },
        &args,
    )
    .unwrap_err()
    .to_string();
    assert!(error.contains("--org-id"));
    assert_eq!(requests, 0);
}

fn write_resource(path: &std::path::Path, name: &str) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(
        path,
        serde_json::to_string_pretty(&json!({
            "apiVersion": "dashboard.grafana.app/v2",
            "kind": "Dashboard",
            "metadata": {"name": name},
            "spec": {"title": name, "elements": {}}
        }))
        .unwrap(),
    )
    .unwrap();
}

#[test]
fn discovers_standalone_resource_v2_directory_in_path_order() {
    let temp = tempdir().unwrap();
    write_resource(&temp.path().join("objects/z.json"), "z-dashboard");
    write_resource(&temp.path().join("objects/a.json"), "a-dashboard");
    fs::write(temp.path().join("_folder.json"), "{}").unwrap();
    fs::create_dir_all(temp.path().join("history")).unwrap();
    write_resource(&temp.path().join("history/old.json"), "old-dashboard");
    fs::write(
        temp.path().join("history/v1.history.json"),
        json!({"kind":"grafana-util-dashboard-history-export"}).to_string(),
    )
    .unwrap();
    fs::write(
        temp.path().join("objects/folder.json"),
        serde_json::to_string(&json!({
            "apiVersion": "folder.grafana.app/v1",
            "kind": "Folder",
            "metadata": {"name": "ignored"},
            "spec": {}
        }))
        .unwrap(),
    )
    .unwrap();

    let resources = discover_dashboard_v2_resources(temp.path()).unwrap();
    assert_eq!(
        resources
            .iter()
            .map(|resource| resource.name.as_str())
            .collect::<Vec<_>>(),
        vec!["a-dashboard", "z-dashboard"]
    );
}

#[test]
fn discovers_combined_export_root_from_resource_v2_index_paths_only() {
    let temp = tempdir().unwrap();
    write_resource(
        &temp.path().join("resource-v2/objects/cpu.json"),
        "cpu-dashboard",
    );
    fs::create_dir_all(temp.path().join("raw")).unwrap();
    fs::write(
        temp.path().join("raw/classic.json"),
        "{\"title\":\"Classic\"}",
    )
    .unwrap();
    fs::write(
        temp.path().join("index.json"),
        serde_json::to_string_pretty(&json!({
            "schemaVersion": 1,
            "kind": super::ROOT_INDEX_KIND,
            "items": [{
                "uid": "cpu-dashboard",
                "title": "CPU",
                "folderTitle": "General",
                "org": "Main",
                "orgId": "1",
                "raw_path": temp.path().join("raw/classic.json"),
                "resource_v2_path": "resource-v2/objects/cpu.json"
            }],
            "variants": {"raw": "raw/index.json", "prompt": null, "provisioning": null, "resource-v2": "resource-v2/index.json"}
        }))
        .unwrap(),
    )
    .unwrap();

    let resources = discover_dashboard_v2_resources(temp.path()).unwrap();
    assert_eq!(resources.len(), 1);
    assert_eq!(resources[0].name, "cpu-dashboard");
}

#[test]
fn indexed_v2_rejects_partial_or_misdirected_restores() {
    let temp = tempdir().unwrap();
    write_resource(&temp.path().join("cpu.json"), "cpu");
    write_resource(&temp.path().join("other.json"), "other");
    fs::write(temp.path().join("folder.json"), r#"{"kind":"Folder"}"#).unwrap();
    for item in [
        json!({"uid":"memory"}),
        json!({"uid":"memory","resource_v2_path":"cpu.json"}),
        json!({"uid":"memory","resource_v2_path":"other.json"}),
        json!({"uid":"memory","resource_v2_path":"folder.json"}),
    ] {
        fs::write(
            temp.path().join("index.json"),
            json!({
                "kind": super::ROOT_INDEX_KIND,
                "items":[{"uid":"cpu","resource_v2_path":"cpu.json"},item]
            })
            .to_string(),
        )
        .unwrap();
        assert!(
            discover_dashboard_v2_resources(temp.path()).is_err(),
            "{item}"
        );
    }
}

#[test]
fn resource_v2_discovery_rejects_duplicates_mixed_versions_and_malformed_documents() {
    let duplicate = tempdir().unwrap();
    write_resource(&duplicate.path().join("a.json"), "same");
    write_resource(&duplicate.path().join("b.json"), "same");
    assert!(discover_dashboard_v2_resources(duplicate.path())
        .unwrap_err()
        .to_string()
        .contains("Duplicate"));

    let mixed = tempdir().unwrap();
    write_resource(&mixed.path().join("v2.json"), "v2");
    fs::write(
        mixed.path().join("v1.json"),
        serde_json::to_string(&json!({
            "apiVersion": "dashboard.grafana.app/v1",
            "kind": "Dashboard",
            "metadata": {"name": "v1"},
            "spec": {}
        }))
        .unwrap(),
    )
    .unwrap();
    assert!(discover_dashboard_v2_resources(mixed.path())
        .unwrap_err()
        .to_string()
        .contains("dashboard.grafana.app/v1"));

    let malformed = tempdir().unwrap();
    fs::write(
        malformed.path().join("bad.json"),
        serde_json::to_string(&json!({
            "apiVersion": "dashboard.grafana.app/v2",
            "kind": "Dashboard",
            "metadata": {"generateName": "generated-"},
            "spec": []
        }))
        .unwrap(),
    )
    .unwrap();
    let error = discover_dashboard_v2_resources(malformed.path())
        .unwrap_err()
        .to_string();
    assert!(error.contains("metadata.generateName") || error.contains("metadata.name"));

    let list_envelope = tempdir().unwrap();
    write_resource(&list_envelope.path().join("dashboard.json"), "dashboard");
    fs::write(
        list_envelope.path().join("list.json"),
        serde_json::to_string(&json!({
            "apiVersion": "dashboard.grafana.app/v2",
            "kind": "DashboardList",
            "items": []
        }))
        .unwrap(),
    )
    .unwrap();
    let resources = discover_dashboard_v2_resources(list_envelope.path()).unwrap();
    assert_eq!(resources.len(), 1);
    assert_eq!(resources[0].name, "dashboard");
}

#[test]
fn combined_root_rejects_resource_paths_outside_the_selected_export_root() {
    let root = tempdir().unwrap();
    let outside = tempdir().unwrap();
    write_resource(&outside.path().join("outside.json"), "outside");
    fs::write(
        root.path().join("index.json"),
        serde_json::to_string_pretty(&json!({
            "schemaVersion": 1,
            "kind": super::ROOT_INDEX_KIND,
            "items": [{
                "uid": "outside",
                "resource_v2_path": outside.path().join("outside.json")
            }]
        }))
        .unwrap(),
    )
    .unwrap();

    let error = discover_dashboard_v2_resources(root.path())
        .unwrap_err()
        .to_string();
    assert!(error.contains("outside input root"), "{error}");
}

#[cfg(unix)]
#[test]
fn combined_v2_rejects_internal_symlinks_before_resolving_paths() {
    use std::os::unix::fs::symlink;
    let root = tempdir().unwrap();
    let path = root.path();
    write_resource(&path.join("actual.json"), "other");
    symlink("actual.json", path.join("linked.json")).unwrap();
    let index = json!({"schemaVersion":1,"kind":super::ROOT_INDEX_KIND,
        "items":[{"uid":"cpu","resource_v2_path":"linked.json"}]});
    fs::write(path.join("index.json"), index.to_string()).unwrap();
    let err = discover_dashboard_v2_resources(path).unwrap_err();
    assert!(err.to_string().contains("symbolic link"), "{err}");
}

#[cfg(unix)]
#[test]
fn standalone_discovery_rejects_symlinked_resources_outside_input_root() {
    use std::os::unix::fs::symlink;

    let root = tempdir().unwrap();
    let outside = tempdir().unwrap();
    write_resource(&outside.path().join("outside.json"), "outside");
    symlink(
        outside.path().join("outside.json"),
        root.path().join("linked.json"),
    )
    .unwrap();

    let error = discover_dashboard_v2_resources(root.path())
        .unwrap_err()
        .to_string();
    assert!(error.contains("symbolic link"), "{error}");
}

#[test]
fn create_and_update_payloads_match_schema_preserving_golden() {
    let fixture: Value = serde_json::from_str(include_str!(
        "../../../../tests/fixtures/dashboard_resource_v2_import_golden.json"
    ))
    .unwrap();
    let create = normalize_dashboard_v2_create_payload(
        &fixture["source"],
        "target",
        Some("target-folder"),
        "Promote v2 dashboard",
    )
    .unwrap();
    let update = normalize_dashboard_v2_update_payload(
        &fixture["source"],
        &fixture["live"],
        "target",
        Some("target-folder"),
        "Promote v2 dashboard",
    )
    .unwrap();

    assert_eq!(create, fixture["create"]);
    assert_eq!(update, fixture["update"]);
    assert_eq!(create["spec"], fixture["source"]["spec"]);
    assert_eq!(update["spec"], fixture["source"]["spec"]);
}

#[test]
fn v2_migration_checks_fixed_queries_and_library_panels_without_rebinding_variables() {
    let temp = tempdir().unwrap();
    let path = temp.path().join("cpu.json");
    let mut args = parse_resource_v2_import(&[]);
    args.input_dir = temp.path().to_owned();
    for dry in [true, false] {
        args.dry_run = dry;
        args.yes = !dry;
        for (spec, reason) in [
            (
                json!({"elements":{"cpu":{"kind":"Panel","spec":{"data":{"spec":{"queries":[
                    {"spec":{"query":{"kind":"DataQuery","group":"prometheus","datasource":{"name":"${source}"}}}},
                    {"spec":{"query":{"kind":"DataQuery","group":"prometheus","datasource":{"name":"missing-metrics"}}}}
                ]}}}}}}),
                "missing-metrics",
            ),
            (
                json!({"elements":{"cpu":{"kind":"LibraryPanel","spec":{"libraryPanel":{"uid":"shared-cpu","name":"CPU"}}}}}),
                "shared-cpu",
            ),
        ] {
            let mut doc = json!({"apiVersion":"dashboard.grafana.app/v2","kind":"Dashboard","metadata":{"name":"cpu"},"spec":spec});
            doc["spec"]["title"] = json!("CPU");
            fs::write(&path, doc.to_string()).unwrap();
            let result = import_dashboards_with_request(
                |method, path, _, _| {
                    assert_eq!(method, reqwest::Method::GET);
                    if path.ends_with("/dashboards") {
                        return Ok(Some(
                            json!({"kind":"DashboardList","apiVersion":"dashboard.grafana.app/v2","metadata":{},"items":[]}),
                        ));
                    }
                    if path == "/api/org" {
                        return Ok(Some(json!({"id":1})));
                    }
                    if path == "/api/datasources" {
                        return Ok(Some(json!([])));
                    }
                    Err(crate::common::api_response(404, path, "not found"))
                },
                &args,
            );
            assert!(result.unwrap_err().to_string().contains(reason));
        }
    }
}

#[test]
fn v2_migration_checks_only_fixed_queries_in_the_current_org() {
    let temp = tempdir().unwrap();
    let mut args = parse_resource_v2_import(&["--dry-run"]);
    args.input_dir = temp.path().to_owned();
    for (name, org, expected) in [
        ("${source}", 2, None),
        ("metrics", 2, Some("current organization")),
        ("metrics", 1, Some("type mismatch")),
    ] {
        let doc = json!({
            "apiVersion":"dashboard.grafana.app/v2","kind":"Dashboard","metadata":{"name":"cpu"},
            "spec":{"title":"CPU","elements":{},"variables":[{"kind":"QueryVariable","spec":{
                "query":{"kind":"DataQuery","group":"prometheus","datasource":{"name":name}}
            }}]}
        });
        fs::write(temp.path().join("cpu.json"), doc.to_string()).unwrap();
        let result = import_dashboards_with_request(
            |method, path, _, _| {
                assert_eq!(method, reqwest::Method::GET);
                if path.ends_with("/dashboards") {
                    return Ok(Some(
                        json!({"kind":"DashboardList","apiVersion":"dashboard.grafana.app/v2","metadata":{},"items":[]}),
                    ));
                }
                match path {
                    "/api/org" => {
                        assert_eq!(name, "metrics");
                        Ok(Some(json!({"id":org})))
                    }
                    "/api/datasources" => {
                        assert_eq!(org, 1);
                        Ok(Some(json!([{"uid":"metrics","type":"loki"}])))
                    }
                    _ => Err(crate::common::api_response(404, path, "not found")),
                }
            },
            &args,
        );
        match expected {
            Some(reason) => assert!(result.unwrap_err().to_string().contains(reason)),
            None => assert_eq!(result.unwrap(), 1),
        }
    }
}

#[test]
fn migration_library_checks_preserve_errors_and_cache_verified_panels_only() {
    use super::import::validation::check_library_panels;
    let mut checked = std::collections::BTreeSet::new();
    let ids = || std::collections::BTreeSet::from(["shared".to_string()]);
    for status in [401, 403, 500] {
        let err = check_library_panels(ids(), &mut checked, |path| {
            Err(crate::common::api_response(status, path, "failed"))
        })
        .unwrap_err();
        assert_eq!(err.status_code(), Some(status));
    }
    for response in [
        None,
        Some(json!({"result":{"uid":"other","kind":1}})),
        Some(json!({"result":{"uid":"shared","kind":2}})),
    ] {
        assert!(check_library_panels(ids(), &mut checked, |_| Ok(response.clone())).is_err());
    }
    check_library_panels(ids(), &mut checked, |path| {
        assert_eq!(path, "/api/library-elements/shared");
        Ok(Some(json!({"result":{"uid":"shared","kind":1}})))
    })
    .unwrap();
    check_library_panels(ids(), &mut checked, |_| unreachable!()).unwrap();
}

#[test]
fn resource_v2_item_rejects_managed_writes_without_exposing_identity() {
    let temp = tempdir().unwrap();
    write_resource(&temp.path().join("cpu.json"), "cpu");
    let mut args = parse_resource_v2_import(&["--overwrite"]);
    args.input_dir = temp.path().to_path_buf();
    for (annotations, ownership) in [
        (
            json!({"grafana.app/repoName":"private-id"}),
            "Git Sync-managed",
        ),
        (
            json!({"grafana.app/managerId":"private-id"}),
            "managed-unknown",
        ),
        (
            json!({"grafana.app/managerId":"private-id","grafana.app/repoName":"old"}),
            "managed-unknown",
        ),
    ] {
        let live = json!({
            "apiVersion":"dashboard.grafana.app/v2","kind":"Dashboard",
            "metadata":{"name":"cpu","namespace":"default","resourceVersion":"7","annotations":annotations},
            "spec":{"title":"old","elements":{}}
        });
        assert_eq!(dashboard_v2_managed_source(&live), Some(ownership));
        let error = import_dashboards_with_request(
            |method, path, _, _| {
                assert_eq!(method, reqwest::Method::GET);
                if path.ends_with("/dashboards") {
                    return Ok(Some(json!({"kind":"DashboardList","apiVersion":"dashboard.grafana.app/v2","metadata":{},"items":[]})));
                }
                Ok(Some(live.clone()))
            },
            &args,
        )
        .unwrap_err()
        .to_string();
        assert!(error.contains(ownership));
        assert!(!error.contains("private-id"));
    }
}

#[test]
fn resource_v2_item_read_errors_and_missing_update_version_stop_review_and_apply() {
    let temp = tempdir().unwrap();
    write_resource(&temp.path().join("cpu.json"), "cpu");
    let mut args = parse_resource_v2_import(&["--overwrite"]);
    args.input_dir = temp.path().to_path_buf();
    for dry_run in [true, false] {
        args.dry_run = dry_run;
        for status in [Some(401), Some(403), Some(500), None] {
            let error = import_dashboards_with_request(
                |method, path, _, _| {
                    assert_eq!(method, reqwest::Method::GET);
                    if path.ends_with("/dashboards") {
                        return Ok(Some(json!({"kind":"DashboardList","apiVersion":"dashboard.grafana.app/v2","metadata":{},"items":[]})));
                    }
                    if let Some(code) = status {
                        return Err(crate::common::api_response(code, path, "failed"));
                    }
                    Ok(Some(json!({
                        "apiVersion":"dashboard.grafana.app/v2","kind":"Dashboard",
                        "metadata":{"name":"cpu","namespace":"default"},
                        "spec":{"title":"old","elements":{}}
                    })))
                },
                &args,
            )
            .unwrap_err();
            assert_eq!(error.status_code(), status);
            if status.is_none() {
                assert!(error.to_string().contains("metadata.resourceVersion"));
            }
        }
    }
}

#[test]
fn resource_v2_rejects_malformed_metadata_before_preview_or_write() {
    let temp = tempdir().unwrap();
    let mut args = parse_resource_v2_import(&[]);
    args.input_dir = temp.path().to_path_buf();
    for field in ["labels", "annotations"] {
        let mut resource = json!({
            "apiVersion":"dashboard.grafana.app/v2", "kind":"Dashboard",
            "metadata":{"name":"cpu"}, "spec":{"title":"cpu"}
        });
        resource["metadata"][field] = json!("invalid");
        fs::write(temp.path().join("cpu.json"), resource.to_string()).unwrap();
        for dry_run in [true, false] {
            args.dry_run = dry_run;
            args.yes = !dry_run;
            let error = import_dashboards_with_request(
                |method, path, _, _| {
                    assert_eq!(method, reqwest::Method::GET);
                    if path.ends_with("/dashboards") {
                        return Ok(Some(json!({"kind":"DashboardList","apiVersion":"dashboard.grafana.app/v2","metadata":{},"items":[]})));
                    }
                    Err(crate::common::api_response(404, path, "not found"))
                },
                &args,
            )
            .unwrap_err();
            assert!(error.to_string().contains(field), "{error}");
        }
    }
}

#[test]
fn v2_unrestorable_backup_stops_before_put() {
    let temp = tempdir().unwrap();
    let input = temp.path().join("input");
    fs::create_dir(&input).unwrap();
    write_resource(&input.join("cpu.json"), "cpu");
    let mut args = parse_resource_v2_import(&["--overwrite"]);
    args.input_dir = input;
    let destination = temp.path().join("before");
    args.backup_dir = Some(destination.clone());
    let error = import_dashboards_with_request(|method,path,_,_| {
        assert_eq!(method, reqwest::Method::GET);
        if path.ends_with("/dashboards") {
            return Ok(Some(json!({"kind":"DashboardList","apiVersion":"dashboard.grafana.app/v2","metadata":{},"items":[]})));
        }
        Ok(Some(json!({"apiVersion":"dashboard.grafana.app/v2","kind":"Dashboard",
            "metadata":{"name":"cpu","namespace":"default","generateName":"foo-","resourceVersion":"7"},
            "spec":{"title":"old","elements":{}}})))
    }, &args).unwrap_err();
    assert!(error.to_string().contains("generateName"), "{error}");
    assert!(!destination.exists());
}

#[test]
fn resource_v2_no_change_does_not_publish_an_automatic_backup() {
    let temp = tempdir().unwrap();
    let mut args = parse_resource_v2_import(&["--overwrite", "--yes"]);
    args.input_dir = temp.path().join("input");
    write_resource(&args.input_dir.join("cpu.json"), "cpu");
    super::import::select_destination(&mut args).unwrap();
    let backup = args.backup_dir.as_ref().unwrap();
    import_dashboards_with_request(|method,path,_,_| {
        assert_eq!(method, reqwest::Method::GET);
        if path.ends_with("/dashboards") {
            return Ok(Some(json!({"kind":"DashboardList","apiVersion":"dashboard.grafana.app/v2","metadata":{},"items":[]})));
        }
        Ok(Some(json!({"apiVersion":"dashboard.grafana.app/v2","kind":"Dashboard",
            "metadata":{"name":"cpu","namespace":"default","resourceVersion":"7"},
            "spec":{"title":"cpu","elements":{}}})))
    }, &args).unwrap();
    assert!(!backup.exists());
}

#[test]
fn resource_v2_item_update_writes_reviewed_spec_with_live_version() {
    let temp = tempdir().unwrap();
    let destination = tempdir().unwrap();
    write_resource(&temp.path().join("cpu.json"), "cpu");
    let mut args = parse_resource_v2_import(&["--overwrite"]);
    args.backup_dir = Some(destination.path().join("before"));
    args.input_dir = temp.path().to_path_buf();
    for dry_run in [true, false] {
        args.dry_run = dry_run;
        let mut writes = 0;
        import_dashboards_with_request(
            |method, path, _, payload| {
                if path.ends_with("/dashboards") {
                    assert_eq!(method, reqwest::Method::GET);
                    return Ok(Some(json!({"kind":"DashboardList","apiVersion":"dashboard.grafana.app/v2","metadata":{},"items":[]})));
                }
                assert!(path.ends_with("/dashboards/cpu"));
                if method == reqwest::Method::GET {
                    return Ok(Some(json!({
                        "apiVersion":"dashboard.grafana.app/v2","kind":"Dashboard",
                        "metadata":{"name":"cpu","namespace":"default","resourceVersion":"7"},
                        "spec":{"title":"old","elements":{}}
                    })));
                }
                assert_eq!(method, reqwest::Method::PUT);
                let saved = destination.path().join("before/resource-v2/objects/000001.json");
                let snapshot: Value = serde_json::from_slice(&fs::read(saved).unwrap()).unwrap();
                assert_eq!(snapshot["spec"]["title"], "old");
                let payload = payload.unwrap();
                assert_eq!(payload["metadata"]["resourceVersion"], "7");
                assert_eq!(payload["spec"]["title"], "cpu");
                writes += 1;
                Ok(Some(payload.clone()))
            },
            &args,
        )
        .unwrap();
        assert_eq!(writes, if dry_run { 0 } else { 1 });
    }
}

#[test]
fn resource_v2_dry_run_reads_without_mutation() {
    let temp = tempdir().unwrap();
    write_resource(&temp.path().join("cpu.json"), "cpu-dashboard");
    let args = match DashboardCliArgs::try_parse_from([
        "grafana-util",
        "import",
        "--input-dir",
        temp.path().to_str().unwrap(),
        "--input-format",
        "resource-v2",
        "--resource-namespace",
        "default",
        "--dry-run",
        "--json",
    ])
    .unwrap()
    .command
    {
        DashboardCommand::Import(args) => args,
        _ => unreachable!(),
    };
    let mut methods = Vec::new();
    let count = import_dashboards_with_request(|method, path, _, _| {
        methods.push(method.clone());
        if path.ends_with("/dashboards") {
            return Ok(Some(json!({"kind":"DashboardList","apiVersion":"dashboard.grafana.app/v2","metadata":{},"items":[]})));
        }
        Err(crate::common::api_response(404, path.to_string(), "not found".to_string()))
    }, &args).unwrap();
    assert_eq!(count, 1);
    assert!(methods.iter().all(|method| *method == reqwest::Method::GET));
}

#[test]
fn auto_unindexed_v2_limits_preview_and_apply_to_inventoried_objects() {
    let temp = tempdir().unwrap();
    for (path, name, namespace) in [
        ("resource-v2/objects/cpu.json", "cpu", "default"),
        ("stale/other.json", "other", "org-2"),
    ] {
        let path = temp.path().join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let resource = json!({
            "apiVersion": "dashboard.grafana.app/v2",
            "kind": "Dashboard",
            "metadata": {"name": name, "namespace": namespace},
            "spec": {"title": name, "elements": {}}
        });
        fs::write(path, resource.to_string()).unwrap();
    }
    let mut args = parse_resource_v2_import(&[]);
    args.input_dir = temp.path().into();
    args.input_format = DashboardImportInputFormat::Auto;
    let collection = "/apis/dashboard.grafana.app/v2/namespaces/default/dashboards";
    let mut reads = Vec::new();
    let mut writes = Vec::new();
    for preview in [true, false] {
        args.dry_run = preview;
        args.yes = !preview;
        import_dashboards_with_request(
            |method, path, _, payload| match (method.as_str(), path) {
                ("GET", path) if path == collection => Ok(Some(json!({
                    "kind":"DashboardList","apiVersion":"dashboard.grafana.app/v2",
                    "metadata":{},"items":[]
                }))),
                ("GET", path) => {
                    reads.push(path.to_owned());
                    Err(crate::common::api_response(404, path, "missing"))
                }
                ("POST", path) if !preview && path == collection => {
                    writes.push(payload.unwrap()["metadata"]["name"].clone());
                    Ok(payload.cloned())
                }
                _ => panic!("Unexpected {method} {path}"),
            },
            &args,
        )
        .unwrap();
    }
    assert_eq!(writes, [json!("cpu")]);
    assert_eq!(reads, vec![format!("{collection}/cpu"); 2]);
}

#[test]
fn resource_v2_plugin_inventory_is_advisory_and_loaded_once_per_batch() {
    for (group, inventory) in [
        ("timeseries", "unused"),
        ("canvas", "unused"),
        ("barchart", "unused"),
        ("qa-special-panel", "missing"),
        ("qa-special-panel", "installed"),
        ("qa-special-panel", "denied"),
        ("qa-special-panel", "malformed"),
    ] {
        let temp = tempdir().unwrap();
        for uid in ["cpu", "memory"] {
            let document = json!({
                "kind": "Dashboard", "apiVersion": "dashboard.grafana.app/v2",
                "metadata": {"name":uid,"namespace":"default"},
                "spec":{"title":uid,"elements":{
                    "panel-1":{"kind":"Panel","spec":{"vizConfig":{
                        "kind":"VizConfig","group":group,
                        "spec":{"options":{"vizConfig":{"group":"ignored-panel"}}}
                    }}},
                    "other":{"kind":"LibraryPanel","spec":{"vizConfig":{"group":"ignored-panel"}}}
                }}
            });
            fs::write(
                temp.path().join(format!("{uid}.json")),
                document.to_string(),
            )
            .unwrap();
        }
        for dry_run in [true, false] {
            let mut args = parse_resource_v2_import(&[]);
            args.input_dir = temp.path().into();
            args.dry_run = dry_run;
            args.yes = !dry_run;
            let mut reads = 0;
            let mut writes = 0;
            import_dashboards_with_request(
                |method, path, _, payload| {
                    if method == reqwest::Method::POST {
                        assert_eq!(reads, usize::from(inventory != "unused"));
                        assert_eq!(payload.unwrap()["spec"]["elements"]["panel-1"]["spec"]["vizConfig"]["group"], group);
                        writes += 1;
                        return Ok(payload.cloned());
                    }
                    assert_eq!(method, reqwest::Method::GET);
                    if path == "/api/plugins" {
                        reads += 1;
                        return match inventory {
                            "missing" => Ok(Some(json!([]))),
                            "installed" => Ok(Some(json!([{"id":group}]))),
                            "denied" => Err(crate::common::api_response(403, path, "private response")),
                            "malformed" => Ok(Some(json!([{"id":null}]))),
                            _ => panic!("unexpected plugin inventory"),
                        };
                    }
                    if path.ends_with("/dashboards") {
                        return Ok(Some(json!({"kind":"DashboardList","apiVersion":"dashboard.grafana.app/v2","metadata":{},"items":[]})));
                    }
                    assert!(path.contains("/dashboards/"), "{path}");
                    Err(crate::common::api_response(404, path, "missing"))
                },
                &args,
            ).unwrap();
            assert_eq!(reads, usize::from(inventory != "unused"));
            assert_eq!(writes, if dry_run { 0 } else { 2 });
        }
    }
}

#[test]
fn resource_v2_live_create_uses_v2_collection_only() {
    let temp = tempdir().unwrap();
    write_resource(&temp.path().join("cpu.json"), "cpu-dashboard");
    let args = match DashboardCliArgs::try_parse_from([
        "grafana-util",
        "import",
        "--yes",
        "--input-dir",
        temp.path().to_str().unwrap(),
        "--input-format",
        "resource-v2",
        "--resource-namespace",
        "default",
    ])
    .unwrap()
    .command
    {
        DashboardCommand::Import(args) => args,
        _ => unreachable!(),
    };
    let mut writes = Vec::new();
    let count = import_dashboards_with_request(|method, path, _, payload| {
        if method == reqwest::Method::GET && path.ends_with("/dashboards") {
            return Ok(Some(json!({"kind":"DashboardList","apiVersion":"dashboard.grafana.app/v2","metadata":{},"items":[]})));
        }
        if method == reqwest::Method::GET {
            return Err(crate::common::api_response(404, path.to_string(), "not found".to_string()));
        }
        writes.push((method.clone(), path.to_string()));
        Ok(payload.cloned())
    }, &args).unwrap();
    assert_eq!(count, 1);
    assert_eq!(
        writes,
        vec![(
            reqwest::Method::POST,
            "/apis/dashboard.grafana.app/v2/namespaces/default/dashboards".to_string()
        )]
    );
}

#[test]
fn direct_v2_overwrite_rejects_drift_without_a_preview_token() {
    let temp = tempdir().unwrap();
    write_resource(&temp.path().join("cpu.json"), "cpu");
    let mut args = parse_resource_v2_import(&["--overwrite"]);
    args.input_dir = temp.path().into();
    let mut reads = 0;
    let error = import_dashboards_with_request(
        |method, path, _, _| {
            assert_eq!(method, reqwest::Method::GET);
            if path.ends_with("/dashboards") {
                return Ok(Some(json!({"kind":"DashboardList","apiVersion":"dashboard.grafana.app/v2","metadata":{},"items":[]})));
            }
            assert!(path.ends_with("/dashboards/cpu"));
            reads += 1;
            Ok(Some(json!({
                "kind":"Dashboard","apiVersion":"dashboard.grafana.app/v2",
                "metadata":{"name":"cpu","namespace":"default","resourceVersion":reads.to_string()},
                "spec":{"title":"Old","elements":{}}
            })))
        },
        &args,
    )
    .unwrap_err();
    assert_eq!(reads, 2);
    assert!(
        error.to_string().contains("changed after review"),
        "{error}"
    );
}

#[test]
fn classic_client_creates_missing_folder_once_before_caching_it() {
    use super::import::lookup::{ensure_folder_inventory_entry_with_client, ImportLookupCache};
    let (base_url, requests, handle) = spawn_resource_v2_server(vec![
        ("404 Not Found", r#"{"message":"missing"}"#),
        ("200 OK", r#"{"uid":"ops","title":"Ops"}"#),
    ]);
    let client = crate::http::JsonHttpClient::new(crate::http::JsonHttpClientConfig {
        base_url,
        headers: Vec::new(),
        timeout_secs: 5,
        verify_ssl: false,
    })
    .unwrap();
    let dashboard = crate::grafana_api::DashboardResourceClient::new(&client);
    let mut cache = ImportLookupCache::default();
    let folders = std::collections::BTreeMap::from([(
        "ops".into(),
        super::FolderInventoryItem {
            uid: "ops".into(),
            title: "Ops".into(),
            path: "Ops".into(),
            parent_uid: None,
            org: String::new(),
            org_id: "1".into(),
        },
    )]);
    for _ in 0..2 {
        ensure_folder_inventory_entry_with_client(&dashboard, &mut cache, &folders, "ops").unwrap();
    }
    assert_eq!(requests.lock().unwrap().len(), 2);
    handle.join().unwrap();
    let requests = requests.lock().unwrap();
    assert!(requests[0].starts_with("GET /api/folders/ops "));
    assert!(requests[1].starts_with("POST /api/folders "));
    assert!(requests[1].contains(r#""uid":"ops""#));
}

#[test]
fn production_client_entrypoint_routes_resource_v2_to_native_api() {
    let temp = tempdir().unwrap();
    write_resource(&temp.path().join("cpu.json"), "cpu");
    let args = match super::parse_cli_from([
        "grafana-util",
        "import",
        "--yes",
        "--input-dir",
        temp.path().to_str().unwrap(),
        "--input-format",
        "resource-v2",
    ])
    .command
    {
        DashboardCommand::Import(args) => args,
        _ => unreachable!(),
    };
    let (base_url, requests, handle) = spawn_resource_v2_server(vec![
        (
            "200 OK",
            r#"{"apiVersion":"dashboard.grafana.app/v2","kind":"DashboardList","metadata":{},"items":[]}"#,
        ),
        ("404 Not Found", r#"{"message":"not found"}"#),
        (
            "201 Created",
            r#"{"apiVersion":"dashboard.grafana.app/v2","kind":"Dashboard","metadata":{"namespace":"default","name":"cpu"},"spec":{"title":"cpu","elements":{}}}"#,
        ),
    ]);
    let client = crate::http::JsonHttpClient::new(crate::http::JsonHttpClientConfig {
        base_url,
        headers: Vec::new(),
        timeout_secs: 5,
        verify_ssl: false,
    })
    .unwrap();

    assert_eq!(import_dashboards_with_client(&client, &args).unwrap(), 1);
    // A preview makes fewer requests. Fail before waiting for a missing write.
    assert_eq!(requests.lock().unwrap().len(), 3);
    handle.join().unwrap();
    let requests = requests.lock().unwrap();
    assert!(requests[2].starts_with("POST "));
    assert!(requests
        .iter()
        .all(|request| request.contains("/apis/dashboard.grafana.app/v2/")));
    assert!(requests
        .iter()
        .all(|request| !request.contains("/api/dashboards/db")));
}

#[test]
fn interrupted_v2_import_reports_only_writes_and_marks_timeout_unconfirmed() {
    let temp = tempdir().unwrap();
    for name in ["already-there", "alpha", "bravo", "charlie"] {
        write_resource(&temp.path().join(format!("{name}.json")), name);
    }
    let mut args = parse_resource_v2_import(&["--missing-only", "--yes"]);
    args.input_dir = temp.path().into();
    let mut attempts = Vec::new();
    let error = import_dashboards_with_request(
        |method, path, _, payload| {
            if method == reqwest::Method::GET {
                if path.ends_with("/dashboards") {
                    return Ok(Some(json!({"kind":"DashboardList","apiVersion":"dashboard.grafana.app/v2","metadata":{},"items":[]})));
                }
                if path.ends_with("/already-there") {
                    return Ok(Some(json!({"kind":"Dashboard","apiVersion":"dashboard.grafana.app/v2",
                        "metadata":{"name":"already-there","namespace":"default"},"spec":{"title":"old","elements":{}}})));
                }
                return Err(crate::common::api_response(404, path, "missing"));
            }
            assert_eq!(method, reqwest::Method::POST);
            let name = payload.unwrap()["metadata"]["name"].as_str().unwrap();
            attempts.push(name.to_owned());
            if name == "bravo" {
                return Err(crate::common::message("write timeout"));
            }
            Ok(payload.cloned())
        },
        &args,
    ).unwrap_err().to_string();
    assert_eq!(attempts, ["alpha", "bravo"]);
    assert!(
        error.contains("completed=[alpha]; unconfirmed=bravo; not-attempted=[charlie]"),
        "{error}"
    );
    assert!(!error.contains("already-there"));
}

#[test]
fn resource_v2_partial_apply_preserves_status_and_reports_truthful_partition() {
    let temp = tempdir().unwrap();
    write_resource(&temp.path().join("a.json"), "alpha");
    write_resource(&temp.path().join("b.json"), "bravo");
    let args = match DashboardCliArgs::try_parse_from([
        "grafana-util",
        "import",
        "--yes",
        "--input-dir",
        temp.path().to_str().unwrap(),
        "--input-format",
        "resource-v2",
    ])
    .unwrap()
    .command
    {
        DashboardCommand::Import(args) => args,
        _ => unreachable!(),
    };
    let mut writes = Vec::new();
    let error = import_dashboards_with_request(
        |method, path, _, payload| {
            if method == reqwest::Method::GET && path.ends_with("/dashboards") {
                return Ok(Some(json!({
                    "kind":"DashboardList",
                    "apiVersion":"dashboard.grafana.app/v2",
                    "metadata":{},
                    "items":[]
                })));
            }
            if method == reqwest::Method::GET {
                return Err(crate::common::api_response(404, path, "not found"));
            }
            let name = payload
                .and_then(|value| value.pointer("/metadata/name"))
                .and_then(serde_json::Value::as_str)
                .unwrap()
                .to_string();
            writes.push(name.clone());
            if name == "bravo" {
                return Err(crate::common::api_response(
                    409,
                    path,
                    "resourceVersion conflict",
                ));
            }
            Ok(payload.cloned())
        },
        &args,
    )
    .unwrap_err();

    assert_eq!(writes, ["alpha", "bravo"]);
    assert_eq!(error.status_code(), Some(409));
    let rendered = error.to_string();
    assert!(rendered.contains("completed=[alpha]"), "{rendered}");
    assert!(rendered.contains("failed=bravo"), "{rendered}");
    assert!(rendered.contains("not-attempted=[]"), "{rendered}");
    assert!(rendered.contains("no rollback was attempted"), "{rendered}");
}

#[test]
fn resource_v2_rejects_malformed_probe_and_mismatched_item_identity() {
    let temp = tempdir().unwrap();
    write_resource(&temp.path().join("cpu.json"), "cpu");
    let args = match DashboardCliArgs::try_parse_from([
        "grafana-util",
        "import",
        "--input-dir",
        temp.path().to_str().unwrap(),
        "--input-format",
        "resource-v2",
        "--dry-run",
    ])
    .unwrap()
    .command
    {
        DashboardCommand::Import(args) => args,
        _ => unreachable!(),
    };

    let malformed_probe = import_dashboards_with_request(
        |_method, _path, _, _| {
            Ok(Some(json!({
                "apiVersion":"dashboard.grafana.app/v1",
                "kind":"DashboardList",
                "items":[]
            })))
        },
        &args,
    )
    .unwrap_err()
    .to_string();
    assert!(malformed_probe.contains("discovery"), "{malformed_probe}");

    let mismatched_item = import_dashboards_with_request(
        |_method, path, _, _| {
            if path.ends_with("/dashboards") {
                return Ok(Some(json!({
                    "apiVersion":"dashboard.grafana.app/v2",
                    "kind":"DashboardList",
                    "items":[]
                })));
            }
            Ok(Some(json!({
                "apiVersion":"dashboard.grafana.app/v2",
                "kind":"Dashboard",
                "metadata":{"name":"memory","resourceVersion":"1"},
                "spec":{}
            })))
        },
        &args,
    )
    .unwrap_err()
    .to_string();
    assert!(mismatched_item.contains("cpu"), "{mismatched_item}");
    assert!(mismatched_item.contains("Unexpected"), "{mismatched_item}");
}

#[test]
fn resource_v2_validates_write_response_identity_and_redacts_failure_secrets() {
    let temp = tempdir().unwrap();
    write_resource(&temp.path().join("cpu.json"), "cpu");
    let args = match DashboardCliArgs::try_parse_from([
        "grafana-util",
        "import",
        "--yes",
        "--input-dir",
        temp.path().to_str().unwrap(),
        "--input-format",
        "resource-v2",
    ])
    .unwrap()
    .command
    {
        DashboardCommand::Import(args) => args,
        _ => unreachable!(),
    };

    let mismatched = import_dashboards_with_request(
        |method, path, _, _| {
            if method == reqwest::Method::GET && path.ends_with("/dashboards") {
                return Ok(Some(json!({
                    "apiVersion":"dashboard.grafana.app/v2",
                    "kind":"DashboardList",
                    "items":[]
                })));
            }
            if method == reqwest::Method::GET {
                return Err(crate::common::api_response(404, path, "not found"));
            }
            Ok(Some(json!({
                "apiVersion":"dashboard.grafana.app/v2",
                "kind":"Dashboard",
                "metadata":{"name":"memory"},
                "spec":{}
            })))
        },
        &args,
    )
    .unwrap_err()
    .to_string();
    assert!(mismatched.contains("cpu"), "{mismatched}");

    let secret_error = import_dashboards_with_request(
        |method, path, _, _| {
            if method == reqwest::Method::GET && path.ends_with("/dashboards") {
                return Ok(Some(json!({
                    "apiVersion":"dashboard.grafana.app/v2",
                    "kind":"DashboardList",
                    "items":[]
                })));
            }
            if method == reqwest::Method::GET {
                return Err(crate::common::api_response(404, path, "not found"));
            }
            Err(crate::common::api_response(
                403,
                path,
                "Authorization: Bearer abc123 token=hunter2",
            ))
        },
        &args,
    )
    .unwrap_err();
    assert_eq!(secret_error.status_code(), Some(403));
    let rendered = secret_error.to_string();
    assert!(!rendered.contains("abc123"), "{rendered}");
    assert!(!rendered.contains("hunter2"), "{rendered}");
    assert!(
        rendered.to_ascii_lowercase().contains("redacted"),
        "{rendered}"
    );
}
