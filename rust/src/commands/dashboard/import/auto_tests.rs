use super::*;
use clap::Parser;
use reqwest::Method;
use serde_json::json;
use std::fs;
use tempfile::tempdir;

fn write_json(path: &std::path::Path, value: &serde_json::Value) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(
        path,
        format!("{}\n", serde_json::to_string_pretty(value).unwrap()),
    )
    .unwrap();
}

fn classic_dashboard(uid: &str) -> serde_json::Value {
    json!({
        "meta": {"folderUid": "general"},
        "dashboard": {"id": null, "uid": uid, "title": "CPU", "panels": []}
    })
}

fn resource_v2(name: &str, namespace: Option<&str>) -> serde_json::Value {
    let mut value = json!({
        "apiVersion": "dashboard.grafana.app/v2",
        "kind": "Dashboard",
        "metadata": {"name": name},
        "spec": {"title": "CPU", "elements": {}}
    });
    if let Some(namespace) = namespace {
        value["metadata"]["namespace"] = json!(namespace);
    }
    value
}

fn import_args(input_dir: &std::path::Path) -> crate::dashboard::ImportArgs {
    match crate::dashboard::DashboardCliArgs::try_parse_from([
        "grafana-util",
        "import",
        "--input-dir",
        input_dir.to_str().unwrap(),
        "--dry-run",
    ])
    .unwrap()
    .command
    {
        crate::dashboard::DashboardCommand::Import(args) => args,
        _ => panic!("expected dashboard import"),
    }
}

fn diff_args(input_dir: &Path) -> crate::dashboard::DiffArgs {
    match crate::dashboard::DashboardCliArgs::try_parse_from([
        "grafana-util",
        "diff",
        "--input-dir",
        input_dir.to_str().unwrap(),
    ])
    .unwrap()
    .command
    {
        crate::dashboard::DashboardCommand::Diff(args) => args,
        _ => panic!("expected dashboard diff"),
    }
}

#[test]
fn default_directory_diff_probes_once_and_only_falls_back_on_collection_404() {
    let temp = tempdir().unwrap();
    let root = temp.path();
    write_json(
        &root.join("classic/raw/cpu.json"),
        &classic_dashboard("cpu"),
    );
    write_json(
        &root.join("resource-v2/objects/cpu.json"),
        &resource_v2("cpu", Some("team")),
    );
    let mut args = diff_args(root);
    let collection = "/apis/dashboard.grafana.app/v2/namespaces/team/dashboards";
    let raw = "/api/dashboards/uid/cpu";
    for status in [200, 401, 403, 404, 500] {
        let mut calls = Vec::new();
        let result = super::super::compare::diff_dashboards_with_request(
            |method, path, _, _| {
                assert_eq!(method, Method::GET);
                calls.push(path.to_string());
                if path == collection {
                    if status != 200 {
                        return Err(crate::common::api_response(status, path, "failure"));
                    }
                    return Ok(Some(json!({
                        "apiVersion":"dashboard.grafana.app/v2","kind":"DashboardList","items":[]
                    })));
                }
                Err(crate::common::api_response(404, path, "missing"))
            },
            &args,
        );
        if matches!(status, 200 | 404) {
            assert_eq!(result.unwrap(), 1);
            let item = format!("{collection}/cpu");
            assert_eq!(calls, [collection, if status == 200 { &item } else { raw }]);
        } else {
            assert_eq!(result.unwrap_err().status_code(), Some(status));
            assert_eq!(calls, [collection]);
        }
    }
    args.input_format = Some(DashboardImportInputFormat::Raw);
    args.input_dir = root.join("classic/raw");
    let count = super::super::compare::diff_dashboards_with_request(
        |_, path, _, _| {
            assert_eq!(path, raw);
            Err(crate::common::api_response(404, path, "missing"))
        },
        &args,
    )
    .unwrap();
    assert_eq!(count, 1);
}

#[test]
fn empty_classic_export_is_indexed_and_rejects_stale_files() {
    let temp = tempdir().unwrap();
    let mut args = match crate::dashboard::DashboardCliArgs::try_parse_from([
        "grafana-util",
        "export",
        "--output-dir",
        temp.path().to_str().unwrap(),
        "--without-prompt",
        "--without-provisioning",
    ])
    .unwrap()
    .command
    {
        crate::dashboard::DashboardCommand::Export(args) => args,
        _ => panic!("expected export"),
    };
    args.overwrite = true;
    let export = || {
        crate::dashboard::export::export_dashboards_with_request(
            |_, path, _, _| match path {
                "/api/org" => Ok(Some(json!({"id": 1, "name": "Main"}))),
                "/api/datasources" | "/api/search" => Ok(Some(json!([]))),
                _ => panic!("unexpected request {path}"),
            },
            &args,
        )
    };
    assert_eq!(export().unwrap(), 0);
    assert_eq!(
        super::super::compare::diff_dashboards_with_request(
            |_, path, _, _| panic!("unexpected request {path}"),
            &diff_args(temp.path()),
        )
        .unwrap(),
        0
    );
    let inventory = inventory_dashboard_import_source(temp.path()).unwrap();
    assert!(inventory.raw);
    assert!(
        inventory_dashboard_import_source(&temp.path().join("raw"))
            .unwrap()
            .raw
    );
    assert!(
        crate::dashboard::discover_dashboard_files(&temp.path().join("raw"))
            .unwrap()
            .is_empty()
    );
    fs::write(
        temp.path().join("raw/stale.json"),
        r#"{"uid":"stale","title":"old"}"#,
    )
    .unwrap();
    assert!(inventory_dashboard_import_source(temp.path()).is_err());
    assert!(export()
        .unwrap_err()
        .to_string()
        .contains("existing dashboard files"));
}

#[test]
fn empty_import_requires_a_valid_index_and_metadata() {
    let temp = tempdir().unwrap();
    fs::create_dir(temp.path().join("raw")).unwrap();
    write_json(
        &temp.path().join("index.json"),
        &json!({
            "kind": crate::dashboard::ROOT_INDEX_KIND,
            "schemaVersion": crate::dashboard::TOOL_SCHEMA_VERSION,
            "items": [], "variants": {"raw": "raw/index.json"}
        }),
    );
    assert!(inventory_dashboard_import_source(temp.path()).is_err());
    assert!(crate::dashboard::discover_dashboard_files(&temp.path().join("raw")).is_err());
    let raw = temp.path().join("raw");
    let mut metadata = json!({
        "schemaVersion": crate::dashboard::TOOL_SCHEMA_VERSION,
        "kind": crate::dashboard::ROOT_INDEX_KIND,
        "variant": "raw", "dashboardCount": 0, "indexFile": "index.json"
    });
    write_json(&raw.join("export-metadata.json"), &metadata);
    write_json(&raw.join("index.json"), &json!([]));
    assert!(crate::dashboard::discover_dashboard_files(&raw)
        .unwrap()
        .is_empty());
    write_json(&raw.join("index.json"), &json!({}));
    assert!(crate::dashboard::discover_dashboard_files(&raw).is_err());
    write_json(&raw.join("index.json"), &json!([]));
    metadata["dashboardCount"] = json!(1);
    write_json(&raw.join("export-metadata.json"), &metadata);
    assert!(crate::dashboard::discover_dashboard_files(&raw).is_err());
}

#[test]
fn empty_native_export_routes_and_rejects_inconsistent_inputs() {
    let temp = tempdir().unwrap();
    let root = temp.path();
    let lane = root.join("resource-v2");
    fs::create_dir_all(lane.join("objects")).unwrap();
    let metadata = |variant| {
        json!({
            "schemaVersion": crate::dashboard::TOOL_SCHEMA_VERSION,
            "kind": crate::dashboard::ROOT_INDEX_KIND,
            "variant": variant, "dashboardCount": 0, "indexFile": "index.json"
        })
    };
    write_json(&root.join("export-metadata.json"), &metadata("root"));
    write_json(
        &root.join("index.json"),
        &json!({
            "kind": crate::dashboard::ROOT_INDEX_KIND,
            "schemaVersion": crate::dashboard::TOOL_SCHEMA_VERSION,
            "items": [], "variants": {"resource-v2": "resource-v2/index.json"}
        }),
    );
    write_json(&lane.join("export-metadata.json"), &metadata("resource-v2"));
    write_json(&lane.join("index.json"), &json!([]));

    assert!(inventory_dashboard_import_source(root).unwrap().resource_v2);
    assert!(
        inventory_dashboard_import_source(&lane)
            .unwrap()
            .resource_v2
    );
    assert!(
        super::super::resource_v2::discover_dashboard_v2_resources(root)
            .unwrap()
            .is_empty()
    );
    assert!(
        super::super::resource_v2::discover_dashboard_v2_resources(&lane)
            .unwrap()
            .is_empty()
    );
    let args = import_args(root);
    let mut probe = |_: Method, _: &str, _: &[(String, String)], _: Option<&Value>| {
        Ok(Some(json!({
            "apiVersion": "dashboard.grafana.app/v2", "kind": "DashboardList",
            "metadata": {}, "items": []
        })))
    };
    assert_eq!(
        resolve_auto_import_with_request(&mut probe, &args)
            .unwrap()
            .args
            .input_format,
        DashboardImportInputFormat::ResourceV2
    );
    assert_eq!(
        super::super::resource_v2::run_dashboard_v2_import_with_request_preflight(
            &mut probe,
            super::super::apply::ImportContext::validated(&args, &args, None).unwrap(),
            false
        )
        .unwrap(),
        0
    );
    let mut denied = |_: Method, _: &str, _: &[(String, String)], _: Option<&Value>| {
        Err(crate::common::api_response(403, "probe", "denied"))
    };
    assert_eq!(
        resolve_auto_import_with_request(&mut denied, &args)
            .unwrap_err()
            .status_code(),
        Some(403)
    );
    let mut missing = |_: Method, _: &str, _: &[(String, String)], _: Option<&Value>| {
        Err(crate::common::api_response(404, "probe", "missing"))
    };
    assert!(resolve_auto_import_with_request(&mut missing, &args)
        .unwrap_err()
        .to_string()
        .contains("no Classic raw artifact"));

    let raw = root.join("classic/raw");
    fs::create_dir_all(&raw).unwrap();
    write_json(&raw.join("export-metadata.json"), &metadata("raw"));
    write_json(&raw.join("index.json"), &json!([]));
    write_json(
        &root.join("index.json"),
        &json!({
            "kind": crate::dashboard::ROOT_INDEX_KIND,
            "schemaVersion": crate::dashboard::TOOL_SCHEMA_VERSION,
            "items": [], "variants": {"raw": "classic/raw/index.json", "resource-v2": "resource-v2/index.json"}
        }),
    );
    let inventory = inventory_dashboard_import_source(root).unwrap();
    assert!(inventory.raw && inventory.resource_v2);
    assert_eq!(
        resolve_auto_import_with_request(&mut missing, &args)
            .unwrap()
            .args
            .input_format,
        DashboardImportInputFormat::Raw
    );
    write_json(&raw.join("stale.json"), &classic_dashboard("stale"));
    assert!(inventory_dashboard_import_source(root).is_err());
    fs::remove_file(raw.join("stale.json")).unwrap();

    write_json(&lane.join("index.json"), &json!({}));
    assert!(inventory_dashboard_import_source(root).is_err());
    assert!(super::super::resource_v2::discover_dashboard_v2_resources(root).is_err());
    write_json(&lane.join("index.json"), &json!([]));
    write_json(&lane.join("stale.json"), &resource_v2("stale", None));
    assert!(super::super::resource_v2::discover_dashboard_v2_resources(&lane).is_err());
    assert!(inventory_dashboard_import_source(&lane).is_err());
    fs::remove_file(lane.join("stale.json")).unwrap();
    write_json(
        &lane.join("objects/stale.json"),
        &resource_v2("stale", None),
    );
    assert!(inventory_dashboard_import_source(root).is_err());
    assert!(inventory_dashboard_import_source(&lane).is_err());
    assert!(inventory_dashboard_import_source(&lane.join("objects")).is_err());
    assert!(super::super::resource_v2::discover_dashboard_v2_resources(&lane).is_err());
    assert!(
        super::super::resource_v2::discover_dashboard_v2_resources(&lane.join("objects")).is_err()
    );

    let v1 = root.join("resource-v1");
    fs::create_dir_all(v1.join("objects")).unwrap();
    write_json(&v1.join("export-metadata.json"), &metadata("resource-v1"));
    write_json(&v1.join("index.json"), &json!([]));
    write_json(
        &root.join("index.json"),
        &json!({
            "kind": crate::dashboard::ROOT_INDEX_KIND,
            "schemaVersion": crate::dashboard::TOOL_SCHEMA_VERSION,
            "items": [], "variants": {"resource-v1": "resource-v1/index.json"}
        }),
    );
    assert!(inventory_dashboard_import_source(root).unwrap().resource_v1);
    assert!(resolve_auto_import_with_request(&mut probe, &args)
        .unwrap_err()
        .to_string()
        .contains("resource-v1 import is not supported"));
}

fn write_combined_root(root: &std::path::Path) {
    write_json(
        &root.join("classic/raw/cpu.json"),
        &classic_dashboard("cpu"),
    );
    write_json(
        &root.join("resource-v2/objects/cpu.json"),
        &resource_v2("cpu", Some("team-ops")),
    );
    write_json(
        &root.join("index.json"),
        &json!({
            "kind": crate::dashboard::ROOT_INDEX_KIND,
            "items": [{
                "raw_path": "classic/raw/cpu.json",
                "resource_v2_path": "resource-v2/objects/cpu.json"
            }]
        }),
    );
}

#[test]
fn moved_combined_export_keeps_classic_and_native_paths() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("renamed");
    write_combined_root(&root);
    write_json(
        &root.join("index.json"),
        &json!({
            "kind": crate::dashboard::ROOT_INDEX_KIND,
            "variants": {"raw":"old/classic/raw/index.json","resource-v2":"old/resource-v2/index.json"},
            "items":[{"raw_path":"old/classic/raw/cpu.json","resource_v2_path":"old/resource-v2/objects/cpu.json"}]
        }),
    );
    let inventory = inventory_dashboard_import_source(&root).unwrap();
    assert!(inventory.raw && inventory.resource_v2);
    write_json(
        &root.join("old/classic/raw/cpu.json"),
        &classic_dashboard("cpu"),
    );
    assert!(inventory_dashboard_import_source(&root)
        .unwrap_err()
        .to_string()
        .contains("Ambiguous"));
}

#[test]
fn aggregate_index_resolves_relative_output_prefix_once() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("backup");
    for lane in ["raw", "classic/raw", "resource-v2/objects"] {
        let relative = std::path::PathBuf::from("org_1_Main")
            .join(lane)
            .join("cpu.json");
        let recorded = std::path::Path::new("backup").join(&relative);
        assert_eq!(super::indexed_path(&root, &recorded).unwrap(), relative);
        let duplicate = root.join(&recorded);
        std::fs::create_dir_all(duplicate.parent().unwrap()).unwrap();
        std::fs::write(duplicate, "{}").unwrap();
        assert!(super::indexed_path(&root, &recorded).is_err());
    }
}

#[test]
fn indexed_auto_rejects_partial_or_misdirected_restores() {
    let temp = tempdir().unwrap();
    write_combined_root(temp.path());
    write_json(
        &temp.path().join("classic/raw/memory.json"),
        &classic_dashboard("memory"),
    );
    for item in [
        json!({"uid":"memory","raw_path":"classic/raw/memory.json"}),
        json!({"uid":"memory","raw_path":"classic/raw/cpu.json","resource_v2_path":"resource-v2/objects/cpu.json"}),
    ] {
        write_json(
            &temp.path().join("index.json"),
            &json!({
                "kind": crate::dashboard::ROOT_INDEX_KIND,
                "items":[{"uid":"cpu","raw_path":"classic/raw/cpu.json","resource_v2_path":"resource-v2/objects/cpu.json"},item]
            }),
        );
        assert!(
            inventory_dashboard_import_source(temp.path()).is_err(),
            "{item}"
        );
    }
}

#[test]
fn inventory_classifies_a_direct_classic_raw_tree() {
    let temp = tempdir().unwrap();
    write_json(&temp.path().join("cpu.json"), &classic_dashboard("cpu"));

    let inventory = inventory_dashboard_import_source(temp.path()).unwrap();

    assert!(inventory.raw);
    assert!(!inventory.provisioning);
    assert!(!inventory.resource_v1);
    assert!(!inventory.resource_v2);
}

#[test]
fn inventory_classifies_resource_v2_and_infers_its_namespace() {
    let temp = tempdir().unwrap();
    write_json(
        &temp.path().join("objects/cpu.json"),
        &resource_v2("cpu", Some("team-ops")),
    );

    let inventory = inventory_dashboard_import_source(temp.path()).unwrap();

    assert!(inventory.resource_v2);
    assert!(!inventory.raw);
    assert_eq!(inventory.resource_v2_namespace(None).unwrap(), "team-ops");
    assert_eq!(
        inventory
            .resource_v2_namespace(Some("destination"))
            .unwrap(),
        "destination"
    );
}

#[test]
fn artifact_guard_rejects_external_v2_in_auto_and_explicit_modes() {
    let temp = tempdir().unwrap();
    let mut doc = resource_v2("cpu", None);
    let path = temp.path().join("renamed.json");
    for marker in [
        "grafana.app/export-label",
        "grafana.app/export-datasource-name",
    ] {
        doc["spec"]["annotations"] =
            json!([{"spec":{"query":{"group":"prometheus","labels":{(marker):"SECRET"}}}}]);
        write_json(&path, &doc);
        for error in [
            inventory_dashboard_import_source(temp.path())
                .unwrap_err()
                .to_string(),
            super::super::discover_dashboard_v2_resources(temp.path())
                .unwrap_err()
                .to_string(),
        ] {
            assert!(error.contains("datasource") && !error.contains("SECRET"));
        }
    }
    doc["spec"]["annotations"] = json!([]);
    doc["spec"]["labels"] = json!({"grafana.app/export-label":"unrelated"});
    write_json(&path, &doc);
    assert!(
        inventory_dashboard_import_source(temp.path())
            .unwrap()
            .resource_v2
    );
}

#[test]
fn artifact_guard_rejects_nested_prompt_and_summary_in_classic_inputs() {
    let temp = tempdir().unwrap();
    let mut wrapped = classic_dashboard("cpu");
    wrapped["dashboard"]["__inputs"] = json!([{"type":"datasource","name":"DS"}]);
    for doc in [
        wrapped,
        json!({"schema":"grafana-util.resource-review/v1","redacted":true,"importable":false}),
    ] {
        write_json(&temp.path().join("renamed.json"), &doc);
        assert!(inventory_dashboard_import_source(temp.path()).is_err());
        assert!(crate::dashboard::files::build_import_payload(&doc, None, false, "").is_err());
    }
}

#[test]
fn inventory_rejects_malformed_resource_v2_documents_as_resource_input() {
    let temp = tempdir().unwrap();
    write_json(
        &temp.path().join("objects/cpu.json"),
        &json!({
            "apiVersion": "dashboard.grafana.app/v2",
            "kind": "Dashboard"
        }),
    );

    let error = inventory_dashboard_import_source(temp.path()).unwrap_err();

    assert!(error.to_string().contains("resource-v2"));
    assert!(error.to_string().contains("metadata.name"));
}

#[test]
fn resource_v2_namespace_defaults_only_when_documents_omit_it() {
    let temp = tempdir().unwrap();
    write_json(
        &temp.path().join("objects/cpu.json"),
        &resource_v2("cpu", None),
    );

    let inventory = inventory_dashboard_import_source(temp.path()).unwrap();

    assert_eq!(inventory.resource_v2_namespace(None).unwrap(), "default");
}

#[test]
fn resource_v2_namespace_treats_omitted_documents_as_default_for_conflict_checks() {
    let temp = tempdir().unwrap();
    write_json(
        &temp.path().join("objects/explicit.json"),
        &resource_v2("explicit", Some("team-a")),
    );
    write_json(
        &temp.path().join("objects/implicit.json"),
        &resource_v2("implicit", None),
    );

    let inventory = inventory_dashboard_import_source(temp.path()).unwrap();
    let error = inventory.resource_v2_namespace(None).unwrap_err();

    assert!(error.to_string().contains("multiple namespaces"));
    assert!(error.to_string().contains("default"));
    assert!(error.to_string().contains("team-a"));
}

#[test]
fn resource_v2_namespace_conflict_requires_an_explicit_override() {
    let temp = tempdir().unwrap();
    write_json(
        &temp.path().join("objects/cpu.json"),
        &resource_v2("cpu", Some("team-a")),
    );
    write_json(
        &temp.path().join("objects/memory.json"),
        &resource_v2("memory", Some("team-b")),
    );

    let inventory = inventory_dashboard_import_source(temp.path()).unwrap();
    let error = inventory.resource_v2_namespace(None).unwrap_err();

    assert!(error.to_string().contains("multiple namespaces"));
    assert!(error.to_string().contains("--resource-namespace"));
}

#[test]
fn inventory_uses_a_combined_export_index_for_independent_raw_and_v2_lanes() {
    let temp = tempdir().unwrap();
    write_json(
        &temp.path().join("classic/raw/cpu.json"),
        &classic_dashboard("cpu"),
    );
    write_json(
        &temp.path().join("resource-v2/objects/cpu.json"),
        &resource_v2("cpu", Some("default")),
    );
    write_json(
        &temp.path().join("index.json"),
        &json!({
            "kind": crate::dashboard::ROOT_INDEX_KIND,
            "items": [{
                "raw_path": "classic/raw/cpu.json",
                "resource_v2_path": "resource-v2/objects/cpu.json"
            }]
        }),
    );

    let inventory = inventory_dashboard_import_source(temp.path()).unwrap();

    assert!(inventory.raw);
    assert!(inventory.resource_v2);
    assert_eq!(inventory.resource_v2_namespace(None).unwrap(), "default");
}

#[test]
fn journey_dashboard_output_dir_named_raw_is_not_a_variant() {
    let temp = tempdir().unwrap();
    let root = temp.path().join("raw");
    let raw = root.join("raw");
    write_json(&raw.join("cpu.json"), &classic_dashboard("cpu"));
    write_json(
        &root.join("index.json"),
        &json!({
            "kind":crate::dashboard::ROOT_INDEX_KIND,"schemaVersion":1,
            "items":[{"raw_path":"raw/raw/cpu.json"}]
        }),
    );
    verify_export_variant(&root, &raw, "raw").unwrap();
}

#[test]
fn migration_renamed_export_uses_recorded_variant_prefix_only() {
    let temp = tempdir().unwrap();
    let root = temp.path().join("mapped");
    let raw = root.join("raw");
    write_json(&raw.join("cpu.json"), &classic_dashboard("cpu"));
    let index = root.join("index.json");
    let mut data = json!({
        "kind":crate::dashboard::ROOT_INDEX_KIND,"schemaVersion":1,
        "variants":{"raw":"./backup/raw/index.json"},
        "items":[{"raw_path":"./backup/raw/cpu.json"}]
    });
    write_json(&index, &data);
    assert!(inventory_dashboard_import_source(&root).unwrap().raw);
    verify_export_variant(&root, &raw, "raw").unwrap();
    data["items"][0]["raw_path"] = json!("./other/raw/cpu.json");
    write_json(&index, &data);
    assert!(inventory_dashboard_import_source(&root).is_err());
    data["items"][0]["raw_path"] = json!("./backup/raw/../raw/cpu.json");
    write_json(&index, &data);
    assert!(inventory_dashboard_import_source(&root).is_err());
}

#[test]
fn journey_relative_export_prefix_is_not_joined_twice() {
    let temp = tempdir().unwrap();
    let root = temp.path().join("backup");
    let path = root.join("raw/cpu.json");
    write_json(&path, &classic_dashboard("cpu"));
    write_json(
        &root.join("index.json"),
        &json!({
            "kind":crate::dashboard::ROOT_INDEX_KIND,"schemaVersion":1,
            "items":[{"raw_path":"backup/raw/cpu.json"}]
        }),
    );
    assert!(inventory_dashboard_import_source(&root).unwrap().raw);
    let raw = root.join("raw");
    verify_export_variant(&root, &raw, "raw").unwrap();
    write_json(&raw.join("stale.json"), &classic_dashboard("stale"));
    assert!(verify_export_variant(&root, &raw, "raw").is_err());
    write_json(
        &root.join("backup/raw/cpu.json"),
        &classic_dashboard("other"),
    );
    assert!(inventory_dashboard_import_source(&root).is_err());
}

#[test]
fn inventory_rejects_an_export_index_path_that_escapes_the_input_root() {
    let temp = tempdir().unwrap();
    let outside = tempdir().unwrap();
    write_json(&outside.path().join("cpu.json"), &classic_dashboard("cpu"));
    write_json(
        &temp.path().join("index.json"),
        &json!({
            "kind": crate::dashboard::ROOT_INDEX_KIND,
            "items": [{"raw_path": outside.path().join("cpu.json")}]
        }),
    );

    let error = inventory_dashboard_import_source(temp.path()).unwrap_err();

    assert!(error.to_string().contains("outside input root"));
}

#[test]
fn inventory_rejects_mixed_classic_and_resource_documents_without_an_export_index() {
    let temp = tempdir().unwrap();
    write_json(&temp.path().join("cpu.json"), &classic_dashboard("cpu"));
    write_json(
        &temp.path().join("memory.json"),
        &resource_v2("memory", Some("default")),
    );

    let error = inventory_dashboard_import_source(temp.path()).unwrap_err();

    assert!(error.to_string().contains("mixed dashboard schemas"));
}

#[test]
fn auto_routing_rejects_grafana_ui_prompt_documents() {
    let temp = tempdir().unwrap();
    write_json(
        &temp.path().join("cpu.json"),
        &json!({
            "__inputs": [],
            "__requires": [],
            "dashboard": {"uid": "cpu", "title": "CPU", "panels": []}
        }),
    );
    let args = import_args(temp.path());

    let error =
        resolve_auto_import_with_request(&mut |_method, _path, _params, _payload| Ok(None), &args)
            .unwrap_err();

    assert!(error.to_string().contains("Grafana UI prompt"));
}

#[test]
fn inventory_recognizes_a_provisioning_root() {
    let temp = tempdir().unwrap();
    fs::create_dir_all(temp.path().join("provisioning")).unwrap();
    fs::write(
        temp.path().join("provisioning/dashboards.yaml"),
        "apiVersion: 1\nproviders: []\n",
    )
    .unwrap();
    write_json(
        &temp.path().join("dashboards/cpu.json"),
        &classic_dashboard("cpu"),
    );

    let inventory = inventory_dashboard_import_source(temp.path()).unwrap();

    assert!(inventory.provisioning);
    assert!(!inventory.raw);
}

#[cfg(unix)]
#[test]
fn inventory_rejects_a_symlinked_known_lane_directory() {
    let temp = tempdir().unwrap();
    let outside = tempdir().unwrap();
    write_json(&outside.path().join("cpu.json"), &resource_v2("cpu", None));
    fs::create_dir_all(temp.path().join("resource-v2")).unwrap();
    std::os::unix::fs::symlink(outside.path(), temp.path().join("resource-v2/objects")).unwrap();

    let error = inventory_dashboard_import_source(temp.path()).unwrap_err();

    assert!(error.to_string().contains("symbolic links"));
}

#[cfg(unix)]
#[test]
fn inventory_rejects_a_symlinked_export_index() {
    let temp = tempdir().unwrap();
    let outside = tempdir().unwrap();
    write_json(&temp.path().join("cpu.json"), &classic_dashboard("cpu"));
    write_json(
        &outside.path().join("index.json"),
        &json!({
            "kind": crate::dashboard::ROOT_INDEX_KIND,
            "items": [{"raw_path": "cpu.json"}]
        }),
    );
    std::os::unix::fs::symlink(
        outside.path().join("index.json"),
        temp.path().join("index.json"),
    )
    .unwrap();

    let error = inventory_dashboard_import_source(temp.path()).unwrap_err();

    assert!(error.to_string().contains("symbolic links"));
    assert!(error.to_string().contains("index.json"));
}

#[cfg(unix)]
#[test]
fn inventory_rejects_an_indexed_file_symlink_inside_the_input_root() {
    let temp = tempdir().unwrap();
    write_json(&temp.path().join("cpu.json"), &classic_dashboard("cpu"));
    std::os::unix::fs::symlink("cpu.json", temp.path().join("linked.json")).unwrap();
    write_json(
        &temp.path().join("index.json"),
        &json!({
            "kind": crate::dashboard::ROOT_INDEX_KIND,
            "items": [{"raw_path": "linked.json"}]
        }),
    );

    let error = inventory_dashboard_import_source(temp.path()).unwrap_err();

    assert!(error.to_string().contains("symbolic links"));
    assert!(error.to_string().contains("linked.json"));
}

#[test]
fn auto_routing_selects_direct_classic_input_without_a_resource_probe() {
    let temp = tempdir().unwrap();
    write_json(&temp.path().join("cpu.json"), &classic_dashboard("cpu"));
    let args = import_args(temp.path());
    let mut requested = false;

    let resolved = resolve_auto_import_with_request(
        &mut |_method, _path, _params, _payload| {
            requested = true;
            Ok(None)
        },
        &args,
    )
    .unwrap();

    assert_eq!(
        resolved.args.input_format,
        crate::dashboard::DashboardImportInputFormat::Raw
    );
    assert!(!requested);
    assert!(!resolved.resource_v2_preflight_complete);
    assert!(resolved
        .decision
        .unwrap()
        .stderr_line("import")
        .contains("/api/dashboards/db"));
}

#[test]
fn unsafe_namespace_is_also_redacted_from_the_api_path() {
    let decision = DashboardAutoRoutingDecision {
        selected: "resource-v2",
        namespace: Some("token=secret".into()),
        api: "/apis/dashboard.grafana.app/v2/namespaces/token%3Dsecret/dashboards".into(),
        fallback: "disabled",
        reason: "available".into(),
    };
    assert!(!decision.stderr_line("import").contains("secret"));
}

#[test]
fn mixed_backup_shows_how_to_compare_the_import_format() {
    let temp = tempdir().unwrap();
    write_combined_root(temp.path());
    let mut args = import_args(temp.path());
    args.input_format = DashboardImportInputFormat::Raw;
    let raw = resolve_auto_import_with_request(&mut |_, _, _, _| unreachable!(), &args).unwrap();
    assert_eq!(
        selection_stderr_line(&raw, "diff"),
        "Dashboard input format: selected=raw"
    );
    args.input_format = DashboardImportInputFormat::Auto;
    args.ensure_folders = true;
    let classic =
        resolve_auto_import_with_request(&mut |_, _, _, _| unreachable!(), &args).unwrap();
    let line = selection_stderr_line(&classic, "import");
    assert!(
        line.contains("--ensure-folders") && line.contains("diff --input-format raw"),
        "{line}"
    );
}

#[test]
fn auto_routing_prefers_resource_v2_when_the_exact_collection_is_served() {
    let temp = tempdir().unwrap();
    write_combined_root(temp.path());
    let args = import_args(temp.path());
    let mut captured = None;

    let resolved = resolve_auto_import_with_request(
        &mut |method, path, params, _payload| {
            captured = Some((method, path.to_string(), params.to_vec()));
            Ok(Some(json!({
                "apiVersion": "dashboard.grafana.app/v2",
                "kind": "DashboardList",
                "items": [],
                "metadata": {}
            })))
        },
        &args,
    )
    .unwrap();

    assert_eq!(
        resolved.args.input_format,
        crate::dashboard::DashboardImportInputFormat::ResourceV2
    );
    assert_eq!(
        resolved.args.resource_namespace.as_deref(),
        Some("team-ops")
    );
    assert!(resolved.resource_v2_preflight_complete);
    let line = selection_stderr_line(&resolved, "import");
    assert!(
        line.contains("dashboard diff on the same target") && line.contains("team-ops"),
        "{line}"
    );
    let (method, path, params) = captured.unwrap();
    assert_eq!(method, Method::GET);
    assert_eq!(
        path,
        "/apis/dashboard.grafana.app/v2/namespaces/team-ops/dashboards"
    );
    assert_eq!(params, vec![("limit".to_string(), "1".to_string())]);
}

#[test]
fn auto_routing_uses_its_own_raw_artifact_only_after_a_v2_404() {
    let temp = tempdir().unwrap();
    write_combined_root(temp.path());
    let args = import_args(temp.path());

    let resolved = resolve_auto_import_with_request(
        &mut |_method, path, _params, _payload| {
            Err(crate::common::api_response(
                404,
                path.to_string(),
                "not found".to_string(),
            ))
        },
        &args,
    )
    .unwrap();

    assert_eq!(
        resolved.args.input_format,
        crate::dashboard::DashboardImportInputFormat::Raw
    );
    assert!(!resolved.resource_v2_preflight_complete);
    let line = selection_stderr_line(&resolved, "diff");
    assert!(line.contains("import --input-format raw"), "{line}");
    assert!(line.contains("resource-v2 unavailable (404)"), "{line}");
    assert!(line.contains("classic raw"), "{line}");
}

#[test]
fn unindexed_dual_export_limits_preview_and_apply_to_classic_after_404() {
    let temp = tempdir().unwrap();
    let raw = temp.path().join("classic/raw");
    write_json(
        &raw.join("General/cpu.json"),
        &json!({"uid":"cpu","title":"Classic","schemaVersion":38}),
    );
    write_json(
        &raw.join("index.json"),
        &json!([{"uid":"cpu","folderUid":"leaf","folderPath":"Ops","orgId":"1"}]),
    );
    write_json(
        &raw.join("folders.json"),
        &json!([{"uid":"leaf","title":"Ops","path":"Ops","orgId":"1","org":"Main"}]),
    );
    write_json(
        &temp.path().join("resource-v2/objects/cpu.json"),
        &resource_v2("cpu", None),
    );
    for (preview, ensure_folders) in [(true, false), (false, false), (true, true), (false, true)] {
        let mut args = import_args(temp.path());
        args.dry_run = preview;
        args.yes = !preview;
        args.json = preview;
        args.ensure_folders = ensure_folders;
        let mut writes = 0;
        let mut probes = 0;
        let mut request =
            |method: Method, path: &str, _: &[(String, String)], body: Option<&Value>| match (
                method.as_str(),
                path,
            ) {
                ("GET", "/apis/dashboard.grafana.app/v2/namespaces/default/dashboards") => {
                    probes += 1;
                    Err(crate::common::api_response(404, path, "unsupported"))
                }
                ("GET", "/api/search") => Ok(Some(json!([]))),
                ("GET", "/api/dashboards/uid/cpu") => {
                    Err(crate::common::api_response(404, path, "missing"))
                }
                ("GET", "/api/folders/leaf") if ensure_folders => {
                    Ok(Some(json!({"uid":"leaf","title":"Ops"})))
                }
                ("POST", "/api/dashboards/db") if !preview => {
                    writes += 1;
                    assert_eq!(body.unwrap()["dashboard"]["title"], "Classic");
                    if ensure_folders {
                        assert_eq!(body.unwrap()["folderUid"], "leaf");
                    }
                    Ok(Some(json!({"status":"success","uid":"cpu"})))
                }
                _ => panic!("Unexpected {method} {path}"),
            };
        if preview {
            let resolved = resolve_auto_import_with_request(&mut request, &args).unwrap();
            let report = super::super::dry_run::collect_import_dry_run_report_with_request(
                request,
                &resolved.args,
            )
            .unwrap();
            assert_eq!(report.dashboard_records.len(), 1);
            if ensure_folders {
                assert_eq!(report.dashboard_records[0][4], "Ops");
            }
        } else {
            super::super::apply::import_dashboards_with_request(request, &args).unwrap();
        }
        assert_eq!(probes, usize::from(!ensure_folders));
        assert_eq!(writes, usize::from(!preview));
    }
}

#[test]
fn unindexed_dual_export_cannot_bypass_a_root_manifest_with_missing_index() {
    let temp = tempdir().unwrap();
    write_json(
        &temp.path().join("classic/raw/cpu.json"),
        &classic_dashboard("cpu"),
    );
    write_json(
        &temp.path().join("export-metadata.json"),
        &json!({
            "kind": crate::dashboard::ROOT_INDEX_KIND,
            "schemaVersion": crate::dashboard::TOOL_SCHEMA_VERSION,
            "variant": "root",
            "dashboardCount": 1,
            "indexFile": "index.json"
        }),
    );
    let error = super::super::apply::import_dashboards_with_request(
        |method, path, _, _| panic!("Unexpected {method} {path}"),
        &import_args(temp.path()),
    )
    .unwrap_err();
    assert!(
        error.to_string().contains("index does not match"),
        "{error}"
    );
}

#[test]
fn unindexed_dual_export_rejects_duplicate_raw_directories() {
    let temp = tempdir().unwrap();
    for path in ["classic/raw/cpu.json", "raw/cpu.json"] {
        write_json(&temp.path().join(path), &classic_dashboard("cpu"));
    }
    let error = inventory_dashboard_import_source(temp.path()).unwrap_err();
    assert!(
        error.to_string().contains("multiple Classic raw"),
        "{error}"
    );
}

#[cfg(unix)]
#[test]
fn unindexed_dual_export_rejects_symlinked_classic_parent() {
    let temp = tempdir().unwrap();
    let external = tempdir().unwrap();
    write_json(
        &external.path().join("raw/cpu.json"),
        &classic_dashboard("cpu"),
    );
    std::os::unix::fs::symlink(external.path(), temp.path().join("classic")).unwrap();
    let error = inventory_dashboard_import_source(temp.path()).unwrap_err();
    assert!(error.to_string().contains("symbolic links"), "{error}");
}

#[test]
fn auto_routing_rejects_a_malformed_v2_success_without_classic_fallback() {
    let temp = tempdir().unwrap();
    write_combined_root(temp.path());
    let args = import_args(temp.path());

    let error = resolve_auto_import_with_request(
        &mut |_method, _path, _params, _payload| {
            Ok(Some(json!({
                "apiVersion": "dashboard.grafana.app/v2",
                "kind": "Dashboard",
                "items": []
            })))
        },
        &args,
    )
    .unwrap_err();

    assert!(error.to_string().contains("items array"));
    assert!(!error.to_string().contains("classic raw"));
}

#[test]
fn auto_routing_never_treats_resource_authorization_failure_as_unsupported() {
    let temp = tempdir().unwrap();
    write_combined_root(temp.path());
    let args = import_args(temp.path());

    let error = resolve_auto_import_with_request(
        &mut |_method, path, _params, _payload| {
            Err(crate::common::api_response(
                403,
                path.to_string(),
                "forbidden".to_string(),
            ))
        },
        &args,
    )
    .unwrap_err();

    assert_eq!(error.status_code(), Some(403));
}

#[test]
fn auto_routing_rejects_resource_v2_only_input_when_the_api_is_missing() {
    let temp = tempdir().unwrap();
    write_json(
        &temp.path().join("objects/cpu.json"),
        &resource_v2("cpu", Some("default")),
    );
    let args = import_args(temp.path());

    let error = resolve_auto_import_with_request(
        &mut |_method, path, _params, _payload| {
            Err(crate::common::api_response(
                404,
                path.to_string(),
                "not found".to_string(),
            ))
        },
        &args,
    )
    .unwrap_err();

    assert!(error.to_string().contains("no Classic raw artifact"));
    assert!(error.to_string().contains("no lossy fallback"));
}

#[test]
fn auto_and_explicit_v2_reject_the_same_classic_flags_before_probing() {
    let temp = tempdir().unwrap();
    write_json(
        &temp.path().join("objects/cpu.json"),
        &resource_v2("cpu", Some("default")),
    );
    type SetFlag = fn(&mut ImportArgs);
    let cases: &[(&str, SetFlag)] = &[
        ("--org-id", |a| a.org_id = Some(1)),
        ("--only-org-id", |a| a.only_org_id.push(1)),
        ("--use-export-org", |a| a.use_export_org = true),
        ("--create-missing-orgs", |a| a.create_missing_orgs = true),
        ("--require-matching-export-org", |a| {
            a.require_matching_export_org = true
        }),
        ("--require-matching-folder-path", |a| {
            a.require_matching_folder_path = true
        }),
        ("--ensure-folders", |a| a.ensure_folders = true),
        ("--strict-schema", |a| a.strict_schema = true),
        ("--target-schema-version", |a| {
            a.target_schema_version = Some(41)
        }),
    ];
    for &(flag, set) in cases {
        let mut args = import_args(temp.path());
        set(&mut args);
        let auto = resolve_auto_import_with_request(
            &mut |_, _, _, _| panic!("unexpected probe for {flag}"),
            &args,
        )
        .unwrap_err();
        args.input_format = DashboardImportInputFormat::ResourceV2;
        let explicit = super::super::validate_resource_v2_import_args(&args).unwrap_err();
        for error in [auto, explicit] {
            assert!(error.to_string().starts_with(flag), "{flag}: {error}");
        }
    }
}

#[test]
fn explicit_input_mode_bypasses_auto_inventory_and_capability_probes() {
    let temp = tempdir().unwrap();
    let mut args = import_args(temp.path());
    args.input_format = crate::dashboard::DashboardImportInputFormat::Raw;
    let mut requested = false;

    let resolved = resolve_auto_import_with_request(
        &mut |_method, _path, _params, _payload| {
            requested = true;
            Ok(None)
        },
        &args,
    )
    .unwrap();

    assert_eq!(
        resolved.args.input_format,
        crate::dashboard::DashboardImportInputFormat::Raw
    );
    assert!(resolved.decision.is_none());
    assert!(!requested);
    assert_eq!(
        selection_stderr_line(&resolved, "import"),
        "Dashboard input format: selected=raw"
    );
    for (format, name) in [
        (DashboardImportInputFormat::Provisioning, "provisioning"),
        (DashboardImportInputFormat::ResourceV2, "resource-v2"),
    ] {
        args.input_format = format;
        let resolved =
            resolve_auto_import_with_request(&mut |_, _, _, _| unreachable!(), &args).unwrap();
        assert_eq!(
            selection_stderr_line(&resolved, "diff"),
            format!("Dashboard input format: selected={name}")
        );
    }
}

#[test]
fn auto_import_reuses_the_successful_v2_preflight_for_apply() {
    let temp = tempdir().unwrap();
    write_combined_root(temp.path());
    let args = import_args(temp.path());
    let collection_path =
        dashboard_resource_path(DashboardResourceApiVersion::V2, "team-ops").unwrap();
    let mut collection_requests = 0;
    let mut classic_requests = 0;

    crate::dashboard::import::import_dashboards_with_request(
        &mut |_method: Method,
              path: &str,
              _params: &[(String, String)],
              _payload: Option<&Value>| {
            if path == collection_path {
                collection_requests += 1;
                return Ok(Some(json!({
                    "apiVersion": "dashboard.grafana.app/v2",
                    "kind": "DashboardList",
                    "items": [],
                    "metadata": {}
                })));
            }
            if path.starts_with("/apis/dashboard.grafana.app/v2/") {
                return Err(crate::common::api_response(
                    404,
                    path.to_string(),
                    "not found".to_string(),
                ));
            }
            classic_requests += 1;
            Ok(None)
        },
        &args,
    )
    .unwrap();

    assert_eq!(collection_requests, 1);
    assert_eq!(classic_requests, 0);
}

#[test]
fn auto_import_rejects_invalid_runtime_output_before_capability_probe() {
    let temp = tempdir().unwrap();
    write_json(
        &temp.path().join("objects/cpu.json"),
        &resource_v2("cpu", Some("default")),
    );
    let mut args = import_args(temp.path());
    args.dry_run = false;
    args.yes = true;
    args.table = true;
    let mut requests = 0;

    let error = crate::dashboard::import::import_dashboards_with_request(
        &mut |_method: Method,
              _path: &str,
              _params: &[(String, String)],
              _payload: Option<&Value>| {
            requests += 1;
            Ok(Some(json!({
                "apiVersion": "dashboard.grafana.app/v2",
                "kind": "DashboardList",
                "items": [],
                "metadata": {}
            })))
        },
        &args,
    )
    .unwrap_err();

    assert!(error.to_string().contains("--table"));
    assert_eq!(requests, 0);
}
