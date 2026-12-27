//! Import orchestration for Dashboard resources, including input normalization and apply contract handling.

use serde_json::{Map, Value};
use std::path::Path;

use crate::common::{
    build_shared_diff_document, message, render_json_value, string_field, value_as_object, Result,
    SharedDiffSummary,
};
use crate::dashboard::{
    build_import_payload, build_preserved_web_import_document,
    fetch_dashboard_if_exists_with_request, load_export_metadata, DashboardSourceKind, DiffArgs,
    DEFAULT_FOLDER_UID,
};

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
    let payload_object = value_as_object(payload, "Unexpected dashboard payload from Grafana.")?;
    let meta = payload_object
        .get("meta")
        .map(|value| value_as_object(value, "Unexpected dashboard meta from Grafana."))
        .transpose()?;
    let folder_uid = match meta.and_then(|meta| meta.get("folderUid")) {
        None | Some(Value::Null) => None,
        Some(Value::String(uid)) => Some(uid.as_str()),
        Some(_) => return Err(message("Unexpected dashboard meta.folderUid from Grafana.")),
    };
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
    let resolved = super::resolve_diff_source(args)?;
    let expected_variant = DashboardSourceKind::from_import_input_format(args.input_format)
        .expected_variant()
        .ok_or_else(|| message("Dashboard diff local mode requires an export-backed source."))?;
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
    let dashboard_files = super::dashboard_files_for_import(resolved.dashboard_dir())?;
    let mapped = super::apply::datasource_mapping::MappedDashboards::prepare_classic(
        &args.map_datasource,
        &dashboard_files,
        resolved.metadata_dir(),
        metadata.as_ref(),
    )?;
    let mut differences = 0;
    let mut rows = Vec::new();
    for dashboard_file in &dashboard_files {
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
                    dashboard_file.display()
                );
            }
            rows.push(serde_json::json!({
                "domain": "dashboard",
                "resourceKind": "dashboard",
                "identity": uid,
                "status": "missing-remote",
                "path": dashboard_file.display().to_string(),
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
                dashboard_file,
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
                "path": dashboard_file.display().to_string(),
                "changedFields": ["dashboard"],
                "diffText": diff_text,
                "contextLines": args.context_lines,
            }));
            differences += 1;
        } else {
            if matches!(args.output_format, crate::common::DiffOutputFormat::Text) {
                println!("Diff matched uid={} for {}", uid, dashboard_file.display());
            }
            rows.push(serde_json::json!({
                "domain": "dashboard",
                "resourceKind": "dashboard",
                "identity": uid,
                "status": "same",
                "path": dashboard_file.display().to_string(),
                "changedFields": Vec::<String>::new(),
                "diffText": Value::Null,
                "contextLines": args.context_lines,
            }));
        }
    }
    match args.output_format {
        crate::common::DiffOutputFormat::Text => {
            println!(
                "Diff checked {} dashboard(s); {} difference(s) found.",
                dashboard_files.len(),
                differences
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
                        checked: dashboard_files.len(),
                        same,
                        different,
                        missing_remote,
                        extra_remote: 0,
                        ambiguous: 0,
                    },
                    &rows,
                ))?
            );
        }
    }
    Ok(differences)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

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
