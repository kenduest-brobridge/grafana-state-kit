//! Import orchestration for Dashboard resources, including input normalization and apply contract handling.

use serde_json::{Map, Value};
use std::path::Path;

use crate::common::{
    build_shared_diff_document, message, render_json_value, string_field, value_as_object, Result,
    SharedDiffSummary,
};
use crate::dashboard::{
    build_import_payload, build_preserved_web_import_document,
    fetch_dashboard_if_exists_with_request, load_export_metadata, DashboardImportInputFormat,
    DashboardSourceKind, DiffArgs, ImportArgs, DEFAULT_FOLDER_UID,
};

fn import_options(args: &DiffArgs) -> ImportArgs {
    ImportArgs {
        input_format: args.input_format.unwrap_or(if args.input_dir.is_file() {
            DashboardImportInputFormat::Auto
        } else {
            DashboardImportInputFormat::Raw
        }),
        resource_namespace: args.resource_namespace.clone(),
        import_folder_uid: args.import_folder_uid.clone(),
        map_datasource: args.map_datasource.clone(),
        ..ImportArgs::for_source(args.common.clone(), args.input_dir.clone())
    }
}

pub(crate) fn build_compare_document(
    dashboard: &Map<String, Value>,
    folder_uid: Option<&str>,
) -> Value {
    let mut compare = Map::new();
    compare.insert("dashboard".to_string(), Value::Object(dashboard.clone()));
    if let Some(folder_uid) = folder_uid
        .filter(|value| !value.is_empty())
        .filter(|value| *value != DEFAULT_FOLDER_UID)
    {
        compare.insert(
            "folderUid".to_string(),
            Value::String(folder_uid.to_string()),
        );
    }
    Value::Object(compare)
}

fn build_local_compare_document(
    document: &Value,
    folder_uid_override: Option<&str>,
) -> Result<Value> {
    let payload = build_import_payload(document, folder_uid_override, false, "")?;
    build_payload_compare_document(&payload)
}

fn build_payload_compare_document(payload: &Value) -> Result<Value> {
    let payload_object =
        value_as_object(payload, "Dashboard import payload must be a JSON object.")?;
    let dashboard = payload_object
        .get("dashboard")
        .and_then(Value::as_object)
        .ok_or_else(|| message("Dashboard import payload is missing dashboard."))?;
    let folder_uid = payload_object.get("folderUid").and_then(Value::as_str);
    Ok(build_compare_document(dashboard, folder_uid))
}

fn build_remote_compare_document(payload: &Value) -> Result<Value> {
    let dashboard = build_preserved_web_import_document(payload)?;
    let dashboard_object =
        value_as_object(&dashboard, "Unexpected dashboard payload from Grafana.")?;
    let folder_uid = crate::dashboard::files::dashboard_folder_uid(payload)?;
    Ok(build_compare_document(dashboard_object, folder_uid))
}

fn without_revision(mut document: Value) -> Value {
    if let Some(dashboard) = document["dashboard"].as_object_mut() {
        dashboard.remove("version");
    }
    document
}

pub(super) fn import_matches_live(payload: &Value, existing: &Value) -> Result<bool> {
    let local = without_revision(build_payload_compare_document(payload)?);
    let remote = without_revision(build_remote_compare_document(existing)?);
    Ok(local == remote)
}

pub(crate) fn reviewed_import_action(
    action: &'static str,
    payload: &Value,
    existing: Option<&Value>,
    uid: &str,
) -> Result<(&'static str, String)> {
    let Some(existing) = existing else {
        if action == "would-update" {
            return Err(message(format!(
                "Missing live dashboard for update uid={uid}."
            )));
        }
        return Ok((action, String::new()));
    };
    let review = super::target::build_dashboard_target_review(existing)?;
    let reason = super::target::build_dashboard_target_review_reason(&review);
    if action != "would-update" {
        return Ok((action, reason));
    }
    if super::target::dashboard_target_review_is_blocked(&review) {
        return Ok(("would-fail-existing", reason));
    }
    super::target::target_version(&existing["dashboard"], uid)?;
    if import_matches_live(payload, existing)? {
        return Ok(("no_change", reason));
    }
    Ok((action, reason))
}

pub(crate) fn serialize_compare_document(document: &Value) -> Result<String> {
    Ok(serde_json::to_string(document)?)
}

pub(crate) fn build_compare_diff_text_with_labels(
    base_compare: &Value,
    new_compare: &Value,
    base_label: &str,
    new_label: &str,
    context_lines: usize,
) -> Result<String> {
    let remote = serde_json::to_string_pretty(base_compare)? + "\n";
    let local = serde_json::to_string_pretty(new_compare)? + "\n";
    let limit = remote.lines().count().max(local.lines().count());
    Ok(similar::TextDiff::from_lines(&remote, &local)
        .unified_diff()
        .context_radius(context_lines.min(limit))
        .header(base_label, new_label)
        .to_string())
}

#[cfg(test)]
#[test]
fn dashboard_diff_context_limits_unchanged_lines() {
    let old = serde_json::json!({"a":1,"b":2,"c":"old","d":4,"e":5});
    let mut new = old.clone();
    new["c"] = Value::from("new");
    let diff =
        |n| build_compare_diff_text_with_labels(&old, &new, "old.json", "new.json", n).unwrap();
    let compact = diff(0);
    assert!(
        compact.starts_with("--- old.json\n+++ new.json\n@@ "),
        "{compact}"
    );
    assert!(compact.contains("-  \"c\": \"old\""));
    assert!(compact.contains("+  \"c\": \"new\""));
    assert!(!compact.contains("\"b\""));
    let nearby = diff(1);
    assert!(nearby.contains("   \"b\": 2,"));
    assert!(!nearby.contains("\"e\""));
    assert!(diff(usize::MAX).contains("   \"e\": 5"));
}

fn build_compare_diff_text(
    remote_compare: &Value,
    local_compare: &Value,
    uid: &str,
    dashboard_file: &Path,
    context_lines: usize,
) -> Result<String> {
    build_compare_diff_text_with_labels(
        remote_compare,
        local_compare,
        &format!("grafana:{uid}"),
        &dashboard_file.display().to_string(),
        context_lines,
    )
}

pub(crate) fn diff_dashboards_with_request<F>(mut request_json: F, args: &DiffArgs) -> Result<usize>
where
    F: FnMut(reqwest::Method, &str, &[(String, String)], Option<&Value>) -> Result<Option<Value>>,
{
    let import_args = import_options(args);
    let single = super::single_file::prepare(&import_args)?;
    let import_args = single.as_ref().map_or(&import_args, |(_, scoped)| scoped);
    let resolved = super::auto::resolve_auto_import_with_request(&mut request_json, import_args)?;
    eprintln!(
        "{}",
        super::auto::selection_stderr_line(
            &resolved,
            "diff",
            args.input_format.is_none() && !args.input_dir.is_file(),
        )
    );
    let mut scoped = args.clone();
    scoped.input_dir = resolved.args.input_dir.clone();
    scoped.input_format = Some(resolved.args.input_format);
    scoped.resource_namespace = resolved.args.resource_namespace.clone();
    let source_path = single.as_ref().map(|_| args.input_dir.as_path());
    let args = &scoped;
    if args.input_format == Some(DashboardImportInputFormat::ResourceV2) {
        return diff_resource_v2_with_request(
            &mut request_json,
            args,
            &resolved.args,
            source_path,
            resolved.resource_v2_preflight_complete,
        );
    }
    if args.resource_namespace.is_some() {
        return Err(message(
            "--resource-namespace requires --input-format resource-v2.",
        ));
    }
    let expected_variant =
        DashboardSourceKind::from_import_input_format(resolved.args.input_format)
            .expected_variant()
            .ok_or_else(|| {
                message("Dashboard diff local mode requires an export-backed source.")
            })?;
    let resolved = super::resolve_diff_source(args)?;
    let metadata = load_export_metadata(resolved.metadata_dir(), Some(expected_variant))?;
    let indexed = if expected_variant == "raw" && args.import_folder_uid.is_none() {
        let folders =
            crate::dashboard::load_folder_inventory(resolved.metadata_dir(), metadata.as_ref())?;
        if folders.is_empty() {
            Default::default()
        } else {
            let folders = folders
                .into_iter()
                .map(|folder| (folder.uid.clone(), folder))
                .collect();
            super::lookup::read_indexed_folders(resolved.metadata_dir(), &folders)?
        }
    } else {
        Default::default()
    };
    let dashboard_files = resolved.dashboard_files(metadata.as_ref())?;
    let mapped = super::apply::datasource_mapping::MappedDashboards::prepare_classic(
        &args.map_datasource,
        &dashboard_files,
        resolved.metadata_dir(),
        metadata.as_ref(),
    )?;
    let mut differences = 0;
    let mut rows = Vec::new();
    for dashboard_file in &dashboard_files {
        let display_file = source_path.unwrap_or(dashboard_file);
        let document = mapped.load(dashboard_file)?;
        let payload = build_import_payload(&document, None, false, "")?;
        let payload_object =
            value_as_object(&payload, "Dashboard import payload must be a JSON object.")?;
        let dashboard = payload_object
            .get("dashboard")
            .and_then(Value::as_object)
            .ok_or_else(|| message("Dashboard import payload is missing dashboard."))?;
        let uid = string_field(dashboard, "uid", "");
        let local_folder = args.import_folder_uid.as_deref().or_else(|| {
            indexed
                .get(&uid)
                .filter(|_| document.pointer("/meta/folderUid").is_none())
                .map(String::as_str)
        });
        let local_compare = build_local_compare_document(&document, local_folder)?;
        let Some(remote_payload) = fetch_dashboard_if_exists_with_request(&mut request_json, &uid)?
        else {
            if matches!(args.output_format, crate::common::DiffOutputFormat::Text) {
                println!(
                    "Diff missing in Grafana for uid={} from {}",
                    uid,
                    display_file.display()
                );
            }
            rows.push(serde_json::json!({
                "domain": "dashboard",
                "resourceKind": "dashboard",
                "identity": uid,
                "status": "missing-remote",
                "path": display_file.display().to_string(),
                "changedFields": Vec::<String>::new(),
                "diffText": Value::Null,
                "contextLines": args.context_lines,
            }));
            differences += 1;
            continue;
        };
        let remote_compare = build_remote_compare_document(&remote_payload)?;
        let (local_compare, remote_compare) = if args.ignore_version {
            (
                without_revision(local_compare),
                without_revision(remote_compare),
            )
        } else {
            (local_compare, remote_compare)
        };
        if local_compare != remote_compare {
            let diff_text = build_compare_diff_text(
                &remote_compare,
                &local_compare,
                &uid,
                display_file,
                args.context_lines,
            )?;
            if matches!(args.output_format, crate::common::DiffOutputFormat::Text) {
                println!("{diff_text}");
            }
            rows.push(serde_json::json!({
                "domain": "dashboard",
                "resourceKind": "dashboard",
                "identity": uid,
                "status": "different",
                "path": display_file.display().to_string(),
                "changedFields": ["dashboard"],
                "diffText": diff_text,
                "contextLines": args.context_lines,
            }));
            differences += 1;
        } else {
            if matches!(args.output_format, crate::common::DiffOutputFormat::Text) {
                println!("Diff matched uid={} for {}", uid, display_file.display());
            }
            rows.push(serde_json::json!({
                "domain": "dashboard",
                "resourceKind": "dashboard",
                "identity": uid,
                "status": "same",
                "path": display_file.display().to_string(),
                "changedFields": Vec::<String>::new(),
                "diffText": Value::Null,
                "contextLines": args.context_lines,
            }));
        }
    }
    render_diff_rows(args, &rows, dashboard_files.len(), differences)?;
    Ok(differences)
}

fn diff_resource_v2_with_request<F>(
    request: &mut F,
    args: &DiffArgs,
    import_args: &ImportArgs,
    source_path: Option<&Path>,
    preflight_complete: bool,
) -> Result<usize>
where
    F: FnMut(reqwest::Method, &str, &[(String, String)], Option<&Value>) -> Result<Option<Value>>,
{
    use super::resource_v2::{
        comparable_resource, discover_dashboard_v2_resources, normalize_dashboard_v2_create_payload,
    };
    use crate::grafana_api::{
        dashboard_resource_item_path, dashboard_resource_path,
        validate_dashboard_resource_v2_list_response, validate_dashboard_resource_v2_response,
        DashboardResourceApiVersion,
    };

    let namespace = args
        .resource_namespace
        .as_deref()
        .unwrap_or("default")
        .trim();
    if namespace.is_empty() {
        return Err(message("--resource-namespace must be non-empty."));
    }
    let mut resources = discover_dashboard_v2_resources(&args.input_dir)?;
    super::apply::datasource_mapping::map_v2(import_args, &mut resources)?;
    let collection = dashboard_resource_path(DashboardResourceApiVersion::V2, namespace)?;
    if !preflight_complete {
        match request(reqwest::Method::GET, &collection, &[("limit".into(), "1".into())], None) {
        Ok(value) => { validate_dashboard_resource_v2_list_response(value, namespace)?; }
        Err(error) if error.status_code() == Some(404) => return Err(message(format!(
            "Grafana does not serve dashboard.grafana.app/v2 in namespace {namespace}; no classic API fallback was attempted."
        ))),
        Err(error) => return Err(error),
    }
    }
    let mut rows = Vec::new();
    let mut differences = 0;
    for resource in &resources {
        let display_path = source_path.unwrap_or(&resource.path);
        let desired = normalize_dashboard_v2_create_payload(
            &resource.document,
            namespace,
            args.import_folder_uid.as_deref(),
            "",
        )?;
        let local = comparable_resource(&desired)?;
        let path = dashboard_resource_item_path(
            DashboardResourceApiVersion::V2,
            namespace,
            &resource.name,
        )?;
        let remote = match request(reqwest::Method::GET, &path, &[], None) {
            Ok(value) => Some(validate_dashboard_resource_v2_response(
                value,
                namespace,
                &resource.name,
            )?),
            Err(error) if error.status_code() == Some(404) => None,
            Err(error) => return Err(error),
        };
        let (status, diff_text) = match remote {
            None => ("missing-remote", None),
            Some(remote) => {
                let remote = comparable_resource(&remote)?;
                if local == remote {
                    ("same", None)
                } else {
                    (
                        "different",
                        Some(build_compare_diff_text(
                            &remote,
                            &local,
                            &resource.name,
                            display_path,
                            args.context_lines,
                        )?),
                    )
                }
            }
        };
        if status != "same" {
            differences += 1;
        }
        if matches!(args.output_format, crate::common::DiffOutputFormat::Text) {
            match status {
                "same" => println!(
                    "Diff matched uid={} for {}",
                    resource.name,
                    display_path.display()
                ),
                "missing-remote" => println!(
                    "Diff missing in Grafana for uid={} from {}",
                    resource.name,
                    display_path.display()
                ),
                _ => println!("{}", diff_text.as_deref().unwrap_or_default()),
            }
        }
        rows.push(serde_json::json!({
            "domain": "dashboard", "resourceKind": "dashboard", "identity": resource.name,
            "status": status, "path": display_path.display().to_string(),
            "changedFields": if status == "different" { vec!["dashboard"] } else { vec![] },
            "diffText": diff_text, "contextLines": args.context_lines,
        }));
    }
    render_diff_rows(args, &rows, resources.len(), differences)?;
    Ok(differences)
}

fn render_diff_rows(
    args: &DiffArgs,
    rows: &[Value],
    checked: usize,
    differences: usize,
) -> Result<()> {
    match args.output_format {
        crate::common::DiffOutputFormat::Text => {
            println!(
                "Diff checked {} dashboard(s); {} difference(s) found.",
                checked, differences
            );
        }
        crate::common::DiffOutputFormat::Json => {
            let same = rows
                .iter()
                .filter(|row| row.get("status").and_then(Value::as_str) == Some("same"))
                .count();
            let different = rows
                .iter()
                .filter(|row| row.get("status").and_then(Value::as_str) == Some("different"))
                .count();
            let missing_remote = rows
                .iter()
                .filter(|row| row.get("status").and_then(Value::as_str) == Some("missing-remote"))
                .count();
            print!(
                "{}",
                render_json_value(&build_shared_diff_document(
                    "grafana-util-dashboard-diff",
                    1,
                    SharedDiffSummary {
                        checked,
                        same,
                        different,
                        missing_remote,
                        extra_remote: 0,
                        ambiguous: 0,
                    },
                    rows,
                ))?
            );
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::Parser;
    use serde_json::json;

    fn v2_args(path: &Path) -> DiffArgs {
        use crate::dashboard::test_support::{DashboardCliArgs, DashboardCommand};
        let DashboardCommand::Diff(args) = DashboardCliArgs::try_parse_from([
            "grafana-util",
            "diff",
            "--input-dir",
            path.to_str().unwrap(),
            "--input-format",
            "resource-v2",
            "--resource-namespace",
            "team",
            "--output-format",
            "json",
        ])
        .unwrap()
        .command
        else {
            panic!("expected diff")
        };
        args
    }

    #[test]
    fn single_files_detect_classic_and_v2_without_flags_and_preserve_source() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("selected.json");
        std::fs::write(dir.path().join("sibling.json"), "{}").unwrap();
        let mut args = v2_args(&path);
        args.input_format = None;
        args.resource_namespace = None;
        for native in [false, true] {
            let document = if native {
                json!({"apiVersion":"dashboard.grafana.app/v2","kind":"Dashboard","metadata":{"name":"cpu","namespace":"team"},"spec":{"title":"CPU"}})
            } else {
                json!({"uid":"cpu","title":"CPU"})
            };
            let original = document.to_string();
            std::fs::write(&path, &original).unwrap();
            let mut calls = Vec::new();
            let count = diff_dashboards_with_request(|method, endpoint, _, _| {
                assert_eq!(method, reqwest::Method::GET);
                calls.push(endpoint.to_string());
                if endpoint.ends_with("/dashboards") {
                    Ok(Some(json!({"apiVersion":"dashboard.grafana.app/v2","kind":"DashboardList","items":[]})))
                } else if native {
                    Ok(Some(document.clone()))
                } else {
                    Ok(Some(json!({"dashboard":document,"meta":{}})))
                }
            }, &args).unwrap();
            assert_eq!(count, 0);
            assert_eq!(std::fs::read_to_string(&path).unwrap(), original);
            assert!(calls.iter().any(|endpoint| if native {
                endpoint.contains("/namespaces/team/dashboards/cpu")
            } else {
                endpoint == "/api/dashboards/uid/cpu"
            }));
            if native {
                args.input_format = Some(DashboardImportInputFormat::Raw);
                let error = diff_dashboards_with_request(
                    |_, _, _, _| panic!("format mismatch must fail before network"),
                    &args,
                )
                .unwrap_err();
                assert!(error
                    .to_string()
                    .contains("requires --input-format auto or resource-v2"));
                args.input_format = None;
            }
        }
    }

    #[test]
    fn auto_format_parses_and_propagates_v2_authorization_errors() {
        use crate::dashboard::test_support::{DashboardCliArgs, DashboardCommand};
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("cpu.json");
        std::fs::write(&path, json!({"apiVersion":"dashboard.grafana.app/v2","kind":"Dashboard","metadata":{"name":"cpu"},"spec":{}}).to_string()).unwrap();
        let DashboardCommand::Diff(args) = DashboardCliArgs::try_parse_from([
            "grafana-util",
            "diff",
            "--input-dir",
            path.to_str().unwrap(),
            "--input-format",
            "auto",
        ])
        .unwrap()
        .command
        else {
            panic!("expected diff")
        };
        assert_eq!(args.input_format, Some(DashboardImportInputFormat::Auto));
        let error = diff_dashboards_with_request(
            |_, path, _, _| Err(crate::common::api_response(403, path, "forbidden")),
            &args,
        )
        .unwrap_err();
        assert_eq!(error.status_code(), Some(403));
    }

    #[test]
    fn resource_v2_diff_maps_local_dataquery_and_rejects_unmatched_mapping() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("cpu.json");
        let document = json!({"apiVersion":"dashboard.grafana.app/v2","kind":"Dashboard","metadata":{"name":"cpu","namespace":"team"},"spec":{"variables":[{"kind":"QueryVariable","spec":{"query":{"kind":"DataQuery","group":"prometheus","datasource":{"name":"old"},"spec":{"expr":"old"}}}}]}});
        std::fs::write(&path, document.to_string()).unwrap();
        let mut target = document.clone();
        target["spec"]["variables"][0]["spec"]["query"]["datasource"]["name"] = json!("new");
        let mut args = v2_args(dir.path());
        args.map_datasource = vec!["old=new".into()];
        let count = diff_dashboards_with_request(|_, endpoint, _, _| Ok(Some(if endpoint.ends_with("/dashboards") { json!({"apiVersion":"dashboard.grafana.app/v2","kind":"DashboardList","items":[]}) } else { target.clone() })), &args).unwrap();
        assert_eq!(count, 0);
        args.map_datasource = vec!["missing=new".into()];
        assert!(diff_dashboards_with_request(
            |_, _, _, _| panic!("invalid mapping must fail before network"),
            &args
        )
        .is_err());
    }

    #[test]
    fn resource_v2_diff_uses_native_identity_and_ignores_server_metadata() {
        let dir = tempfile::tempdir().unwrap();
        let source = json!({"apiVersion":"dashboard.grafana.app/v2", "kind":"Dashboard",
            "metadata":{"name":"cpu", "namespace":"old", "annotations":{"grafana.app/folder":"folder"}},
            "spec":{"title":"CPU"}});
        std::fs::write(dir.path().join("cpu.json"), source.to_string()).unwrap();
        let mut live = source.clone();
        live["metadata"]["namespace"] = json!("team");
        live["metadata"]["resourceVersion"] = json!("7");
        live["metadata"]["annotations"]["grafana.app/updatedBy"] = json!("user");
        let args = v2_args(dir.path());
        let list =
            json!({"apiVersion":"dashboard.grafana.app/v2", "kind":"DashboardList", "items":[]});
        for (changed, expected) in [(false, 0), (true, 1)] {
            let mut target = live.clone();
            if changed {
                target["metadata"]["annotations"]["grafana.app/folder"] = json!("other");
            }
            let mut calls = Vec::new();
            let count = diff_dashboards_with_request(
                |method, path, _, _| {
                    assert_eq!(method, reqwest::Method::GET);
                    calls.push(path.to_string());
                    Ok(Some(if path.ends_with("/dashboards") {
                        list.clone()
                    } else {
                        target.clone()
                    }))
                },
                &args,
            )
            .unwrap();
            assert_eq!(count, expected);
            assert_eq!(
                calls,
                [
                    "/apis/dashboard.grafana.app/v2/namespaces/team/dashboards",
                    "/apis/dashboard.grafana.app/v2/namespaces/team/dashboards/cpu"
                ]
            );
        }
    }

    #[test]
    fn resource_v2_diff_distinguishes_missing_from_api_errors() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("cpu.json"), json!({"apiVersion":"dashboard.grafana.app/v2", "kind":"Dashboard", "metadata":{"name":"cpu"}, "spec":{}}).to_string()).unwrap();
        let args = v2_args(dir.path());
        let list =
            json!({"apiVersion":"dashboard.grafana.app/v2", "kind":"DashboardList", "items":[]});
        for status in [404, 401, 403, 500] {
            let result = diff_dashboards_with_request(
                |_, path, _, _| {
                    if path.ends_with("/dashboards") {
                        Ok(Some(list.clone()))
                    } else {
                        Err(crate::common::api_response(status, "test", "failure"))
                    }
                },
                &args,
            );
            if status == 404 {
                assert_eq!(result.unwrap(), 1);
            } else {
                assert_eq!(result.unwrap_err().status_code(), Some(status));
            }
        }
        assert!(diff_dashboards_with_request(|_, _, _, _| Ok(Some(json!({}))), &args).is_err());
        let error = diff_dashboards_with_request(
            |_, _, _, _| Err(crate::common::api_response(404, "test", "failure")),
            &args,
        )
        .unwrap_err();
        assert!(error.to_string().contains("does not serve"));
        assert!(diff_dashboards_with_request(
            |_, path, _, _| if path.ends_with("/dashboards") {
                Ok(Some(list.clone()))
            } else {
                Ok(Some(json!({"apiVersion":"dashboard.grafana.app/v2", "kind":"Dashboard", "metadata":{"name":"other", "namespace":"team"}, "spec":{}})))
            },
            &args,
        ).is_err());
    }

    #[test]
    fn malformed_remote_folder_cannot_match_a_root_dashboard() {
        let raw = json!({"dashboard":{"uid":"cpu","title":"CPU"}});
        let payload = build_import_payload(&raw, None, true, "").unwrap();
        for meta in [json!([]), json!({"folderUid":42})] {
            let mut live = raw.clone();
            live["meta"] = meta;
            assert!(build_remote_compare_document(&live).is_err());
            assert!(import_matches_live(&payload, &live).is_err());
        }
        for meta in [
            json!({}),
            json!({"folderUid":null}),
            json!({"folderUid":""}),
        ] {
            let mut live = raw.clone();
            live["meta"] = meta;
            assert!(import_matches_live(&payload, &live).unwrap());
        }
    }

    #[test]
    fn compare_local_document_normalizes_raw_wrapper_and_provisioning_projection_equally() {
        let raw_export_document = json!({
            "dashboard": {
                "id": 7,
                "uid": "cpu-main",
                "title": "CPU Main",
                "schemaVersion": 38,
                "panels": [{
                    "id": 11,
                    "title": "CPU",
                    "type": "timeseries"
                }]
            },
            "meta": {
                "folderUid": "legacy-folder",
                "folderTitle": "Legacy Folder"
            }
        });
        let provisioning_projection = json!({
            "uid": "cpu-main",
            "title": "CPU Main",
            "schemaVersion": 38,
            "panels": [{
                "id": 11,
                "title": "CPU",
                "type": "timeseries"
            }]
        });

        let raw_compare =
            build_local_compare_document(&raw_export_document, Some("team-folder")).unwrap();
        let provisioning_compare =
            build_local_compare_document(&provisioning_projection, Some("team-folder")).unwrap();

        assert_eq!(raw_compare, provisioning_compare);
        assert_eq!(raw_compare["dashboard"]["id"], Value::Null);
        assert_eq!(raw_compare["folderUid"], "team-folder");
    }

    #[test]
    fn compare_local_document_keeps_provisioning_as_classic_dashboard_contract() {
        let provisioning_projection = json!({
            "uid": "cpu-main",
            "title": "CPU Main",
            "schemaVersion": 38,
            "templating": {
                "list": [{
                    "name": "env",
                    "type": "query"
                }]
            },
            "panels": [{
                "id": 11,
                "title": "CPU",
                "type": "timeseries"
            }]
        });

        let compare = build_local_compare_document(&provisioning_projection, None).unwrap();

        assert_eq!(
            compare,
            json!({
                "dashboard": {
                    "id": null,
                    "uid": "cpu-main",
                    "title": "CPU Main",
                    "schemaVersion": 38,
                    "templating": {
                        "list": [{
                            "name": "env",
                            "type": "query"
                        }]
                    },
                    "panels": [{
                        "id": 11,
                        "title": "CPU",
                        "type": "timeseries"
                    }]
                }
            })
        );
    }
}
