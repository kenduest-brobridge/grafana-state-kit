#![cfg(feature = "tui")]

use std::collections::BTreeMap;

use reqwest::Method;
use serde_json::{Map, Value};

use crate::common::{message, string_field, value_as_object, Result};
use crate::grafana_api::DashboardResourceClient;

use super::build_preserved_web_import_document;
use super::import_interactive::{InteractiveImportDiffData, InteractiveImportReview};
use super::import_lookup::{
    apply_folder_path_guard_to_action, build_folder_path_match_result,
    determine_dashboard_import_action_with_client, determine_dashboard_import_action_with_request,
    determine_import_folder_uid_override_with_client,
    determine_import_folder_uid_override_with_request, fetch_dashboard_if_exists_cached,
    fetch_dashboard_if_exists_cached_with_client, resolve_dashboard_import_folder_path_with_client,
    resolve_dashboard_import_folder_path_with_request,
    resolve_existing_dashboard_folder_path_with_client,
    resolve_existing_dashboard_folder_path_with_request, ImportLookupCache,
};

fn review_source(
    args: &super::ImportArgs,
    dashboard_file: &std::path::Path,
    uid: &str,
) -> Result<(Value, BTreeMap<String, super::FolderInventoryItem>)> {
    let resolved_import = super::import::resolve_import_source(args)?;
    let metadata = super::load_export_metadata(
        resolved_import.metadata_dir(),
        Some(super::import::import_metadata_variant(args)),
    )?;
    let document = super::import::MappedDashboards::review_document(
        args,
        dashboard_file,
        resolved_import.metadata_dir(),
        metadata.as_ref(),
    )?;
    let dashboard = super::extract_dashboard_object(value_as_object(
        &document,
        "Dashboard payload must be a JSON object.",
    )?)?;
    if string_field(dashboard, "uid", super::DEFAULT_UNKNOWN_UID) != uid {
        return Err(message(
            "Dashboard UID changed. Restart the import to review it.",
        ));
    }
    if args.strict_schema {
        super::validate::validate_dashboard_import_document(
            &document,
            dashboard_file,
            true,
            args.target_schema_version,
        )?;
    }
    let folder_inventory =
        super::load_folder_inventory(resolved_import.metadata_dir(), metadata.as_ref())?;
    let folders_by_uid: BTreeMap<String, super::FolderInventoryItem> = folder_inventory
        .into_iter()
        .map(|item| (item.uid.clone(), item))
        .collect();
    Ok((document, folders_by_uid))
}

pub(crate) fn build_interactive_import_review_with_request<F>(
    request_json: &mut F,
    lookup_cache: &mut ImportLookupCache,
    args: &super::ImportArgs,
    dashboard_file: &std::path::Path,
    uid: &str,
    source_folder_path: &str,
) -> Result<InteractiveImportReview>
where
    F: FnMut(Method, &str, &[(String, String)], Option<&Value>) -> Result<Option<Value>>,
{
    let (document, folders_by_uid) = review_source(args, dashboard_file, uid)?;
    let effective_replace_existing = args.replace_existing || args.update_existing_only;
    let folder_uid_override = determine_import_folder_uid_override_with_request(
        request_json,
        lookup_cache,
        uid,
        args.import_folder_uid.as_deref(),
        effective_replace_existing,
    )?;
    let payload = super::build_import_payload(
        &document,
        folder_uid_override.as_deref(),
        effective_replace_existing,
        &args.import_message,
    )?;
    let action = determine_dashboard_import_action_with_request(
        request_json,
        lookup_cache,
        &payload,
        args.replace_existing,
        args.update_existing_only,
    )?;
    let destination_folder_path = if args.require_matching_folder_path {
        resolve_existing_dashboard_folder_path_with_request(request_json, lookup_cache, uid)?
    } else {
        None
    };
    let (
        folder_paths_match,
        reason,
        normalized_source_folder_path,
        normalized_destination_folder_path,
    ) = if args.require_matching_folder_path {
        build_folder_path_match_result(
            Some(source_folder_path),
            destination_folder_path.as_deref(),
            destination_folder_path.is_some(),
            true,
        )
    } else {
        (true, "", source_folder_path.to_string(), None::<String>)
    };
    let action = apply_folder_path_guard_to_action(action, folder_paths_match);
    let prefer_live_folder_path =
        folder_uid_override.is_some() && args.import_folder_uid.is_none() && !uid.is_empty();
    let folder_path = resolve_dashboard_import_folder_path_with_request(
        request_json,
        lookup_cache,
        &payload,
        &folders_by_uid,
        prefer_live_folder_path,
    )?;
    let (action, target_reason) = super::import_compare::reviewed_import_action(
        action,
        &payload,
        lookup_cache
            .dashboards_by_uid
            .get(uid)
            .and_then(Option::as_ref),
        uid,
    )?;
    let (destination, action_label) = super::import_render::describe_import_action(action);
    let (diff_status, diff_summary_lines, diff_structural_lines, diff_raw_lines, diff_model) =
        build_interactive_import_diff_summary_with_request(
            request_json,
            lookup_cache,
            &document,
            &payload,
            uid,
            action,
        )?;
    if args.backup_dir.is_some() || !args.map_datasource.is_empty() {
        lookup_cache
            .reviewed_sources
            .insert(dashboard_file.to_path_buf(), document);
    }
    Ok(InteractiveImportReview {
        action: action.to_string(),
        destination: destination.to_string(),
        action_label: action_label.to_string(),
        folder_path,
        source_folder_path: normalized_source_folder_path,
        destination_folder_path: normalized_destination_folder_path.unwrap_or_default(),
        reason: if target_reason.starts_with("target=") {
            target_reason
        } else {
            reason.to_string()
        },
        diff_status,
        diff_summary_lines,
        diff_structural_lines,
        diff_raw_lines,
        diff_model,
    })
}

#[allow(dead_code)]
pub(crate) fn build_interactive_import_review_with_client(
    client: &DashboardResourceClient<'_>,
    lookup_cache: &mut ImportLookupCache,
    args: &super::ImportArgs,
    dashboard_file: &std::path::Path,
    uid: &str,
    source_folder_path: &str,
) -> Result<InteractiveImportReview> {
    let (document, folders_by_uid) = review_source(args, dashboard_file, uid)?;
    let effective_replace_existing = args.replace_existing || args.update_existing_only;
    let folder_uid_override = determine_import_folder_uid_override_with_client(
        client,
        lookup_cache,
        uid,
        args.import_folder_uid.as_deref(),
        effective_replace_existing,
    )?;
    let payload = super::build_import_payload(
        &document,
        folder_uid_override.as_deref(),
        effective_replace_existing,
        &args.import_message,
    )?;
    let action = determine_dashboard_import_action_with_client(
        client,
        lookup_cache,
        &payload,
        args.replace_existing,
        args.update_existing_only,
    )?;
    let destination_folder_path = if args.require_matching_folder_path {
        resolve_existing_dashboard_folder_path_with_client(client, lookup_cache, uid)?
    } else {
        None
    };
    let (
        folder_paths_match,
        reason,
        normalized_source_folder_path,
        normalized_destination_folder_path,
    ) = if args.require_matching_folder_path {
        build_folder_path_match_result(
            Some(source_folder_path),
            destination_folder_path.as_deref(),
            destination_folder_path.is_some(),
            true,
        )
    } else {
        (true, "", source_folder_path.to_string(), None::<String>)
    };
    let action = apply_folder_path_guard_to_action(action, folder_paths_match);
    let prefer_live_folder_path =
        folder_uid_override.is_some() && args.import_folder_uid.is_none() && !uid.is_empty();
    let folder_path = resolve_dashboard_import_folder_path_with_client(
        client,
        lookup_cache,
        &payload,
        &folders_by_uid,
        prefer_live_folder_path,
    )?;
    let (action, target_reason) = super::import_compare::reviewed_import_action(
        action,
        &payload,
        lookup_cache
            .dashboards_by_uid
            .get(uid)
            .and_then(Option::as_ref),
        uid,
    )?;
    let (destination, action_label) = super::import_render::describe_import_action(action);
    let (diff_status, diff_summary_lines, diff_structural_lines, diff_raw_lines, diff_model) =
        build_interactive_import_diff_summary_with_client(
            client,
            lookup_cache,
            &document,
            &payload,
            uid,
            action,
        )?;
    if args.backup_dir.is_some() || !args.map_datasource.is_empty() {
        lookup_cache
            .reviewed_sources
            .insert(dashboard_file.to_path_buf(), document);
    }
    Ok(InteractiveImportReview {
        action: action.to_string(),
        destination: destination.to_string(),
        action_label: action_label.to_string(),
        folder_path,
        source_folder_path: normalized_source_folder_path,
        destination_folder_path: normalized_destination_folder_path.unwrap_or_default(),
        reason: if target_reason.starts_with("target=") {
            target_reason
        } else {
            reason.to_string()
        },
        diff_status,
        diff_summary_lines,
        diff_structural_lines,
        diff_raw_lines,
        diff_model,
    })
}

fn build_interactive_import_diff_summary_with_request<F>(
    request_json: &mut F,
    lookup_cache: &mut ImportLookupCache,
    local_document: &Value,
    payload: &Value,
    uid: &str,
    action: &str,
) -> Result<InteractiveImportDiffData>
where
    F: FnMut(Method, &str, &[(String, String)], Option<&Value>) -> Result<Option<Value>>,
{
    if uid.is_empty() {
        return Ok((
            "new dashboard".to_string(),
            vec!["No live dashboard exists yet; import would create a new item.".to_string()],
            vec!["No live dashboard exists yet.".to_string()],
            vec![
                "REMOTE <missing>".to_string(),
                "LOCAL <new dashboard payload>".to_string(),
            ],
            None,
        ));
    }
    let Some(remote_payload) = fetch_dashboard_if_exists_cached(request_json, lookup_cache, uid)?
    else {
        return Ok((
            "new dashboard".to_string(),
            vec!["No live dashboard exists yet; import would create a new item.".to_string()],
            vec!["No live dashboard exists yet.".to_string()],
            vec![
                "REMOTE <missing>".to_string(),
                "LOCAL <new dashboard payload>".to_string(),
            ],
            None,
        ));
    };
    let payload_object =
        value_as_object(payload, "Dashboard import payload must be a JSON object.")?;
    let local_dashboard = payload_object
        .get("dashboard")
        .and_then(Value::as_object)
        .ok_or_else(|| message("Dashboard import payload is missing dashboard."))?;
    let remote_dashboard_value = build_preserved_web_import_document(&remote_payload)?;
    let remote_dashboard = value_as_object(
        &remote_dashboard_value,
        "Unexpected dashboard payload from Grafana.",
    )?;
    let local_title = string_field(local_dashboard, "title", uid);
    let remote_title = string_field(remote_dashboard, "title", uid);
    let local_folder_uid = payload_object
        .get("folderUid")
        .and_then(Value::as_str)
        .unwrap_or("");
    let remote_folder_uid = value_as_object(
        &remote_payload,
        "Unexpected dashboard payload from Grafana.",
    )?
    .get("meta")
    .and_then(Value::as_object)
    .map(|meta| string_field(meta, "folderUid", ""))
    .unwrap_or_default();
    let local_tags = join_tags(local_dashboard.get("tags"));
    let remote_tags = join_tags(remote_dashboard.get("tags"));
    let local_panels = panel_count(local_document);
    let remote_panels = panel_count(&remote_dashboard_value);
    let local_variables = variable_count(local_document);
    let remote_variables = variable_count(&remote_dashboard_value);

    let mut summary_lines = Vec::new();
    if local_title != remote_title {
        summary_lines.push(format!(
            "Title: {} -> {}",
            display_text(&remote_title),
            display_text(&local_title)
        ));
    }
    if local_folder_uid != remote_folder_uid {
        summary_lines.push(format!(
            "Folder UID: {} -> {}",
            display_text(&remote_folder_uid),
            display_text(local_folder_uid)
        ));
    }
    if local_tags != remote_tags {
        summary_lines.push(format!(
            "Tags: {} -> {}",
            display_text(&remote_tags),
            display_text(&local_tags)
        ));
    }
    if local_panels != remote_panels {
        summary_lines.push(format!("Panels: {} -> {}", remote_panels, local_panels));
    }
    let mut structural_lines = summary_lines.clone();
    if local_variables != remote_variables {
        structural_lines.push(format!(
            "Variables: {} -> {}",
            remote_variables, local_variables
        ));
    }
    let raw_lines = build_raw_diff_lines(&remote_payload, payload)?;
    let diff_model = Some(build_interactive_import_review_diff_model(
        InteractiveImportReviewDiffInput {
            uid,
            live: InteractiveImportReviewSnapshot {
                title: &remote_title,
                folder_uid: &remote_folder_uid,
                tags: &remote_tags,
                panels: remote_panels,
            },
            desired: InteractiveImportReviewSnapshot {
                title: &local_title,
                folder_uid: local_folder_uid,
                tags: &local_tags,
                panels: local_panels,
            },
            action,
        },
    )?);

    if action == "would-update" && summary_lines.is_empty() {
        summary_lines.push("Dashboard content differs. See the raw diff.".to_string());
        if structural_lines.is_empty() {
            structural_lines.clone_from(&summary_lines);
        }
    }
    if action == "no_change" || summary_lines.is_empty() {
        Ok((
            "matches live".to_string(),
            vec!["Import payload already matches the live dashboard shape.".to_string()],
            vec![
                "Title, folder, tags, panels, and variables match the live dashboard.".to_string(),
            ],
            raw_lines,
            diff_model,
        ))
    } else {
        Ok((
            "changed".to_string(),
            summary_lines,
            structural_lines,
            raw_lines,
            diff_model,
        ))
    }
}

fn build_interactive_import_diff_summary_with_client(
    client: &DashboardResourceClient<'_>,
    lookup_cache: &mut ImportLookupCache,
    local_document: &Value,
    payload: &Value,
    uid: &str,
    action: &str,
) -> Result<InteractiveImportDiffData> {
    if uid.is_empty() {
        return Ok((
            "new dashboard".to_string(),
            vec!["No live dashboard exists yet; import would create a new item.".to_string()],
            vec!["No live dashboard exists yet.".to_string()],
            vec![
                "REMOTE <missing>".to_string(),
                "LOCAL <new dashboard payload>".to_string(),
            ],
            None,
        ));
    }
    let Some(remote_payload) =
        fetch_dashboard_if_exists_cached_with_client(client, lookup_cache, uid)?
    else {
        return Ok((
            "new dashboard".to_string(),
            vec!["No live dashboard exists yet; import would create a new item.".to_string()],
            vec!["No live dashboard exists yet.".to_string()],
            vec![
                "REMOTE <missing>".to_string(),
                "LOCAL <new dashboard payload>".to_string(),
            ],
            None,
        ));
    };
    let payload_object =
        value_as_object(payload, "Dashboard import payload must be a JSON object.")?;
    let local_dashboard = payload_object
        .get("dashboard")
        .and_then(Value::as_object)
        .ok_or_else(|| message("Dashboard import payload is missing dashboard."))?;
    let remote_dashboard_value = build_preserved_web_import_document(&remote_payload)?;
    let remote_dashboard = value_as_object(
        &remote_dashboard_value,
        "Unexpected dashboard payload from Grafana.",
    )?;
    let local_title = string_field(local_dashboard, "title", uid);
    let remote_title = string_field(remote_dashboard, "title", uid);
    let local_folder_uid = payload_object
        .get("folderUid")
        .and_then(Value::as_str)
        .unwrap_or("");
    let remote_folder_uid = value_as_object(
        &remote_payload,
        "Unexpected dashboard payload from Grafana.",
    )?
    .get("meta")
    .and_then(Value::as_object)
    .map(|meta| string_field(meta, "folderUid", ""))
    .unwrap_or_default();
    let local_tags = join_tags(local_dashboard.get("tags"));
    let remote_tags = join_tags(remote_dashboard.get("tags"));
    let local_panels = panel_count(local_document);
    let remote_panels = panel_count(&remote_dashboard_value);
    let local_variables = variable_count(local_document);
    let remote_variables = variable_count(&remote_dashboard_value);

    let mut summary_lines = Vec::new();
    if local_title != remote_title {
        summary_lines.push(format!(
            "Title: {} -> {}",
            display_text(&remote_title),
            display_text(&local_title)
        ));
    }
    if local_folder_uid != remote_folder_uid {
        summary_lines.push(format!(
            "Folder UID: {} -> {}",
            display_text(&remote_folder_uid),
            display_text(local_folder_uid)
        ));
    }
    if local_tags != remote_tags {
        summary_lines.push(format!(
            "Tags: {} -> {}",
            display_text(&remote_tags),
            display_text(&local_tags)
        ));
    }
    if local_panels != remote_panels {
        summary_lines.push(format!("Panels: {} -> {}", remote_panels, local_panels));
    }
    let mut structural_lines = summary_lines.clone();
    if local_variables != remote_variables {
        structural_lines.push(format!(
            "Variables: {} -> {}",
            remote_variables, local_variables
        ));
    }
    let raw_lines = build_raw_diff_lines(&remote_payload, payload)?;
    let diff_model = Some(build_interactive_import_review_diff_model(
        InteractiveImportReviewDiffInput {
            uid,
            live: InteractiveImportReviewSnapshot {
                title: &remote_title,
                folder_uid: &remote_folder_uid,
                tags: &remote_tags,
                panels: remote_panels,
            },
            desired: InteractiveImportReviewSnapshot {
                title: &local_title,
                folder_uid: local_folder_uid,
                tags: &local_tags,
                panels: local_panels,
            },
            action,
        },
    )?);

    if action == "would-update" && summary_lines.is_empty() {
        summary_lines.push("Dashboard content differs. See the raw diff.".to_string());
        if structural_lines.is_empty() {
            structural_lines.clone_from(&summary_lines);
        }
    }
    if action == "no_change" || summary_lines.is_empty() {
        Ok((
            "matches live".to_string(),
            vec!["Import payload already matches the live dashboard shape.".to_string()],
            vec![
                "Title, folder, tags, panels, and variables match the live dashboard.".to_string(),
            ],
            raw_lines,
            diff_model,
        ))
    } else {
        Ok((
            "changed".to_string(),
            summary_lines,
            structural_lines,
            raw_lines,
            diff_model,
        ))
    }
}

struct InteractiveImportReviewSnapshot<'a> {
    title: &'a str,
    folder_uid: &'a str,
    tags: &'a str,
    panels: usize,
}

struct InteractiveImportReviewDiffInput<'a> {
    uid: &'a str,
    live: InteractiveImportReviewSnapshot<'a>,
    desired: InteractiveImportReviewSnapshot<'a>,
    action: &'a str,
}

fn build_interactive_import_review_diff_model(
    input: InteractiveImportReviewDiffInput<'_>,
) -> Result<crate::review_diff::ReviewDiffModel> {
    let mut live = Map::new();
    live.insert(
        "title".to_string(),
        Value::String(input.live.title.to_string()),
    );
    live.insert(
        "folderUid".to_string(),
        Value::String(input.live.folder_uid.to_string()),
    );
    live.insert(
        "tags".to_string(),
        Value::String(input.live.tags.to_string()),
    );
    live.insert("panels".to_string(), Value::from(input.live.panels));

    let mut desired = Map::new();
    desired.insert(
        "title".to_string(),
        Value::String(input.desired.title.to_string()),
    );
    desired.insert(
        "folderUid".to_string(),
        Value::String(input.desired.folder_uid.to_string()),
    );
    desired.insert(
        "tags".to_string(),
        Value::String(input.desired.tags.to_string()),
    );
    desired.insert("panels".to_string(), Value::from(input.desired.panels));

    let mut changed_fields = Vec::new();
    if input.live.title != input.desired.title {
        changed_fields.push("title".to_string());
    }
    if input.live.folder_uid != input.desired.folder_uid {
        changed_fields.push("folderUid".to_string());
    }
    if input.live.tags != input.desired.tags {
        changed_fields.push("tags".to_string());
    }
    if input.live.panels != input.desired.panels {
        changed_fields.push("panels".to_string());
    }

    crate::review_diff::build_review_diff_model(crate::review_diff::ReviewDiffInput {
        title: format!("dashboard {}", input.uid),
        action: input.action.to_string(),
        live: Some(&live),
        desired: Some(&desired),
        changed_fields,
    })
}

fn join_tags(value: Option<&Value>) -> String {
    value
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>()
                .join(", ")
        })
        .unwrap_or_default()
}

fn display_text(value: &str) -> String {
    if value.is_empty() {
        "-".to_string()
    } else {
        value.to_string()
    }
}

fn panel_count(document: &Value) -> usize {
    let Ok(object) = value_as_object(document, "Dashboard payload must be a JSON object.") else {
        return 0;
    };
    let Ok(dashboard) = super::extract_dashboard_object(object) else {
        return 0;
    };
    dashboard
        .get("panels")
        .and_then(Value::as_array)
        .map(Vec::len)
        .unwrap_or(0)
}

fn variable_count(document: &Value) -> usize {
    let Ok(object) = value_as_object(document, "Dashboard payload must be a JSON object.") else {
        return 0;
    };
    let Ok(dashboard) = super::extract_dashboard_object(object) else {
        return 0;
    };
    dashboard
        .get("templating")
        .and_then(Value::as_object)
        .and_then(|templating| templating.get("list"))
        .and_then(Value::as_array)
        .map(Vec::len)
        .unwrap_or(0)
}

fn build_raw_diff_lines(remote_payload: &Value, payload: &Value) -> Result<Vec<String>> {
    Ok(super::import::compare::build_compare_diff_text_with_labels(
        remote_payload,
        payload,
        "REMOTE",
        "LOCAL",
        3,
    )?
    .lines()
    .take(24)
    .map(str::to_string)
    .collect())
}

#[cfg(test)]
mod tests {
    use crate::common::message;
    use crate::dashboard::dashboard_rust_tests::{make_import_args, write_basic_raw_export};
    use crate::dashboard::import_interactive::{
        load_interactive_import_items, InteractiveImportReviewState, InteractiveImportState,
    };
    use reqwest::Method;
    use serde_json::json;
    use tempfile::tempdir;

    #[test]
    fn interactive_mapping_matches_live_only_after_rewriting_the_source() {
        let temp = tempdir().unwrap();
        let file = temp.path().join("cpu.json");
        let source = json!({"uid":"cpu","title":"CPU","panels":[
            {"datasource":{"type":"prometheus","uid":"old"}}
        ]});
        std::fs::write(&file, source.to_string()).unwrap();
        let mut args = make_import_args(temp.path().into());
        args.interactive = true;
        args.replace_existing = true;
        args.map_datasource = vec!["old=new".into()];
        assert!(super::review_source(&args, &file, "different").is_err());
        for (uid, action) in [("old", "update"), ("new", "no_change")] {
            let mut cache = crate::dashboard::import_lookup::ImportLookupCache::default();
            let mut live = json!({"dashboard":source,"meta":{}});
            live["dashboard"]["id"] = json!(7);
            live["dashboard"]["version"] = json!(9);
            live["dashboard"]["panels"][0]["datasource"]["uid"] = json!(uid);
            let review = super::build_interactive_import_review_with_request(
                &mut |_, path, _, _| {
                    assert_eq!(path, "/api/dashboards/uid/cpu");
                    Ok(Some(live.clone()))
                },
                &mut cache,
                &args,
                &file,
                "cpu",
                "General",
            )
            .unwrap();
            assert_eq!(review.action_label, action);
            let reviewed = &cache.reviewed_sources[&file];
            assert_eq!(reviewed["panels"][0]["datasource"]["uid"], "new");
        }
    }

    #[test]
    fn classic_no_change_interactive_distinguishes_nested_edits() {
        let temp = tempdir().unwrap();
        let file = temp.path().join("cpu.json");
        let source = json!({"uid":"cpu","title":"CPU","version":1,"panels":[{"id":1,"version":2}]});
        std::fs::write(&file, source.to_string()).unwrap();
        let mut args = make_import_args(temp.path().into());
        args.replace_existing = true;
        for (version, action, status) in
            [(2, "no_change", "matches live"), (3, "update", "changed")]
        {
            let mut cache = crate::dashboard::import_lookup::ImportLookupCache::default();
            let mut live = json!({"dashboard":source,"meta":{}});
            live["dashboard"]["id"] = json!(7);
            live["dashboard"]["version"] = json!(9);
            live["dashboard"]["panels"][0]["version"] = json!(version);
            let review = super::build_interactive_import_review_with_request(
                &mut |_, path, _, _| {
                    assert_eq!(path, "/api/dashboards/uid/cpu");
                    Ok(Some(live.clone()))
                },
                &mut cache,
                &args,
                &file,
                "cpu",
                "General",
            )
            .unwrap();
            assert_eq!(review.action_label, action);
            assert_eq!(review.diff_status, status);
        }
    }

    #[test]
    fn interactive_import_review_diff_model_uses_shared_changed_field_projection() {
        let model = super::build_interactive_import_review_diff_model(
            super::InteractiveImportReviewDiffInput {
                uid: "cpu-main",
                live: super::InteractiveImportReviewSnapshot {
                    title: "CPU Old",
                    folder_uid: "ops",
                    tags: "gold, ops",
                    panels: 2,
                },
                desired: super::InteractiveImportReviewSnapshot {
                    title: "CPU Main",
                    folder_uid: "infra",
                    tags: "",
                    panels: 1,
                },
                action: "would-update",
            },
        )
        .unwrap();

        assert_eq!(model.title, "dashboard cpu-main");
        assert_eq!(model.action, "would-update");
        assert_eq!(model.live_lines.len(), 4);
        assert_eq!(model.desired_lines.len(), 4);
        assert!(model
            .live_lines
            .iter()
            .any(|line| line.marker == '-' && line.content.contains("title")));
        assert!(model
            .desired_lines
            .iter()
            .any(|line| line.marker == '+' && line.content.contains("folderUid")));
        assert!(model.live_lines.iter().all(|line| line.changed));
        assert!(model.desired_lines.iter().all(|line| line.changed));
    }

    #[test]
    fn interactive_import_resolves_focused_review_to_update_existing() {
        let temp = tempdir().unwrap();
        let raw_dir = temp.path().join("raw");
        write_basic_raw_export(
            &raw_dir,
            "1",
            "Main Org.",
            "cpu-main",
            "CPU Main",
            "prom-main",
            "prometheus",
            "timeseries",
            "infra",
            "Infra",
            "expr",
            "rate(cpu[5m])",
        );
        let mut args = make_import_args(raw_dir.clone());
        args.backup_dir = Some(temp.path().join("before"));
        let items = load_interactive_import_items(&args).unwrap();
        let mut state = InteractiveImportState::new(items, "create-only".to_string(), false);
        let mut cache = crate::dashboard::import_lookup::ImportLookupCache::default();

        state.resolve_focused_review_with_request(
            &mut |method, path, _params, _payload| match (method.clone(), path) {
                (Method::GET, "/api/search") => Ok(Some(json!([
                    {"uid":"cpu-main","title":"CPU Main","folderUid":"infra"}
                ]))),
                (Method::GET, "/api/dashboards/uid/cpu-main") => Ok(Some(json!({
                    "dashboard": {
                        "uid":"cpu-main",
                        "title":"CPU Main",
                        "tags":[],
                        "panels":[{"id":1}]
                    },
                    "meta": {"folderUid":"infra"}
                }))),
                (Method::GET, "/api/folders/infra") => Ok(Some(json!({
                    "uid":"infra",
                    "title":"Infra"
                }))),
                _ => Err(message(format!("unexpected request {method} {path}"))),
            },
            &mut cache,
            &args,
        );

        let item = state.selected_item().unwrap();
        assert_eq!(
            cache.reviewed_sources.get(&item.path),
            Some(&super::super::load_json_file(&item.path).unwrap())
        );
        match &item.review {
            InteractiveImportReviewState::Resolved(review) => {
                assert_eq!(review.action, "would-fail-existing");
                assert_eq!(review.destination, "exists");
                assert_eq!(review.action_label, "blocked-existing");
                assert_eq!(review.folder_path, "Infra");
                assert_eq!(review.diff_status, "matches live");
                assert!(review.diff_summary_lines[0].contains("already matches"));
            }
            other => panic!("expected resolved review, got {other:?}"),
        }
    }

    #[test]
    fn interactive_import_resolves_skip_missing_for_update_existing_only() {
        let temp = tempdir().unwrap();
        let raw_dir = temp.path().join("raw");
        write_basic_raw_export(
            &raw_dir,
            "1",
            "Main Org.",
            "cpu-main",
            "CPU Main",
            "prom-main",
            "prometheus",
            "timeseries",
            "infra",
            "Infra",
            "expr",
            "rate(cpu[5m])",
        );
        let mut args = make_import_args(raw_dir.clone());
        args.update_existing_only = true;
        let items = load_interactive_import_items(&args).unwrap();
        let mut state =
            InteractiveImportState::new(items, "update-or-skip-missing".to_string(), false);
        let mut cache = crate::dashboard::import_lookup::ImportLookupCache::default();

        state.resolve_focused_review_with_request(
            &mut |method, path, _params, _payload| match (method.clone(), path) {
                (Method::GET, "/api/dashboards/uid/cpu-main") => {
                    Err(crate::common::api_response(404, path, "missing"))
                }
                _ => Err(message(format!("unexpected request {method} {path}"))),
            },
            &mut cache,
            &args,
        );

        let item = state.selected_item().unwrap();
        match &item.review {
            InteractiveImportReviewState::Resolved(review) => {
                assert_eq!(review.action, "would-skip-missing");
                assert_eq!(review.action_label, "skip-missing");
                assert_eq!(review.destination, "missing");
                assert_eq!(review.diff_status, "new dashboard");
            }
            other => panic!("expected resolved review, got {other:?}"),
        }
    }

    #[test]
    fn interactive_import_review_surfaces_changed_live_summary() {
        let temp = tempdir().unwrap();
        let raw_dir = temp.path().join("raw");
        write_basic_raw_export(
            &raw_dir,
            "1",
            "Main Org.",
            "cpu-main",
            "CPU Main",
            "prom-main",
            "prometheus",
            "timeseries",
            "infra",
            "Infra",
            "expr",
            "rate(cpu[5m])",
        );
        let args = make_import_args(raw_dir.clone());
        let items = load_interactive_import_items(&args).unwrap();
        let mut state = InteractiveImportState::new(items, "create-only".to_string(), false);
        let mut cache = crate::dashboard::import_lookup::ImportLookupCache::default();

        state.resolve_focused_review_with_request(
            &mut |method, path, _params, _payload| match (method.clone(), path) {
                (Method::GET, "/api/search") => Ok(Some(json!([
                    {"uid":"cpu-main","title":"CPU Overview","folderUid":"ops"}
                ]))),
                (Method::GET, "/api/dashboards/uid/cpu-main") => Ok(Some(json!({
                    "dashboard": {
                        "uid":"cpu-main",
                        "title":"CPU Overview",
                        "tags":["gold","ops"],
                        "panels":[{"id":1},{"id":2}]
                    },
                    "meta": {"folderUid":"ops"}
                }))),
                (Method::GET, "/api/folders/infra") => Ok(Some(json!({
                    "uid":"infra",
                    "title":"Infra"
                }))),
                _ => Err(message(format!("unexpected request {method} {path}"))),
            },
            &mut cache,
            &args,
        );

        let item = state.selected_item().unwrap();
        match &item.review {
            InteractiveImportReviewState::Resolved(review) => {
                assert_eq!(review.diff_status, "changed");
                assert!(review
                    .diff_summary_lines
                    .iter()
                    .any(|line| line.contains("Title:")));
                assert!(review
                    .diff_summary_lines
                    .iter()
                    .any(|line| line.contains("Folder UID:")));
                assert!(review
                    .diff_summary_lines
                    .iter()
                    .any(|line| line.contains("Tags:")));
                assert!(review
                    .diff_summary_lines
                    .iter()
                    .any(|line| line.contains("Panels:")));
            }
            other => panic!("expected resolved review, got {other:?}"),
        }
    }
}
