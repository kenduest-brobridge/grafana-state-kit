//! Import orchestration for Core resources, including input normalization and apply contract handling.

use serde_json::{json, Map, Value};

use crate::common::{message, render_json_value, string_field, Result};

use super::alert_client::GrafanaAlertClient;
use super::alert_compare_support::{
    build_compare_diff_text, build_compare_document, build_resource_identity,
    serialize_compare_document,
};
use super::alert_linkage_support::rewrite_rule_dashboard_linkage;
use super::alert_support::{
    discover_alert_export_files, normalize_compare_payload, AlertLinkageMappings,
};
use super::{
    build_alert_diff_document, build_alert_import_dry_run_document, build_auth_context,
    AlertCliArgs, CONTACT_POINT_KIND, MUTE_TIMING_KIND, POLICIES_KIND, RULE_KIND, TEMPLATE_KIND,
};

#[cfg(test)]
#[test]
fn journey_alert_export_root_requires_an_exact_inventory() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let raw = root.join("raw/rules");
    std::fs::create_dir_all(&raw).unwrap();
    let file = raw.join("cpu.json");
    std::fs::write(&file, "{}").unwrap();
    let mut index = super::alert_support::build_empty_root_index();
    index.insert("rules".into(), json!([{"path":file,"kind":RULE_KIND}]));
    assert!(discover_alert_export_files(root).is_err());
    std::fs::write(root.join("index.json"), json!(index).to_string()).unwrap();
    let files = discover_alert_export_files(root).unwrap();
    assert_eq!(files.len(), 1);
    assert_eq!(files[0].path, file);
    let relative = root.file_name().unwrap().to_str().unwrap();
    for prefix in ["../escape", "unrelated", relative] {
        let path = format!("{prefix}/raw/rules/cpu.json");
        index.insert("rules".into(), json!([{"path":path,"kind":RULE_KIND}]));
        std::fs::write(root.join("index.json"), json!(index).to_string()).unwrap();
        assert_eq!(
            discover_alert_export_files(root).is_ok(),
            prefix == relative
        );
    }
    std::fs::write(raw.join("extra.json"), "{}").unwrap();
    assert!(discover_alert_export_files(root).is_err());
}

#[test]
fn journey_alert_export_root_rejects_retargeted_documents() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let raw = root.join("raw/rules");
    std::fs::create_dir_all(&raw).unwrap();
    let file = raw.join("cpu.json");
    let mut index = super::alert_support::build_empty_root_index();
    index.insert(
        "rules".into(),
        json!([{"path":file,"kind":RULE_KIND,"uid":"cpu","title":"CPU High",
                "folderUID":"infra","ruleGroup":"alerts"}]),
    );
    std::fs::write(root.join("index.json"), json!(index).to_string()).unwrap();
    let mut rule = super::build_rule_export_document(
        json!({"uid":"cpu","title":"CPU High","folderUID":"infra","ruleGroup":"alerts",
               "condition":"C","data":[]})
        .as_object()
        .unwrap(),
    );
    std::fs::write(&file, rule.to_string()).unwrap();
    let files = discover_alert_export_files(root).unwrap();
    assert_eq!(files[0].load().unwrap().2["uid"], "cpu");
    rule["spec"]["uid"] = json!("different-rule");
    let policy =
        super::build_policies_export_document(json!({"receiver":"ops"}).as_object().unwrap());
    let mut accepted = Vec::new();
    for document in [rule, policy] {
        std::fs::write(&file, document.to_string()).unwrap();
        if let Ok((_, kind, payload)) = files[0].load() {
            accepted.push((kind, payload.get("uid").cloned()));
        }
    }
    assert!(
        accepted.is_empty(),
        "accepted mismatched targets {accepted:?}"
    );
}

#[test]
fn journey_alert_export_root_checks_names_and_uids_but_not_policy_receiver() {
    for (dir, kind, field, body) in [
        (
            "contact-points",
            CONTACT_POINT_KIND,
            "uid",
            json!({"uid":"ops","name":"Support","type":"email","settings":{}}),
        ),
        (
            "mute-timings",
            MUTE_TIMING_KIND,
            "name",
            json!({"name":"ops","time_intervals":[]}),
        ),
        (
            "templates",
            TEMPLATE_KIND,
            "name",
            json!({"name":"ops","template":"test"}),
        ),
        (
            "policies",
            POLICIES_KIND,
            "receiver",
            json!({"receiver":"ops"}),
        ),
    ] {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let raw = root.join("raw").join(dir);
        std::fs::create_dir_all(&raw).unwrap();
        let file = raw.join("ops.json");
        let mut index = super::alert_support::build_empty_root_index();
        index.insert(dir.into(), json!([{"path":file,"kind":kind,(field):"ops"}]));
        std::fs::write(root.join("index.json"), json!(index).to_string()).unwrap();
        let mut doc = json!({"apiVersion":super::TOOL_API_VERSION,"kind":kind,"spec":body});
        std::fs::write(&file, doc.to_string()).unwrap();
        let files = discover_alert_export_files(root).unwrap();
        assert_eq!(files[0].load().unwrap().1, kind);
        doc["spec"][field] = json!("changed");
        std::fs::write(&file, doc.to_string()).unwrap();
        assert_eq!(files[0].load().is_ok(), kind == POLICIES_KIND, "{kind}");
        assert!(discover_alert_export_files(&raw).unwrap()[0].load().is_ok());
    }
}

fn count_policy_documents(kind: &str, policies_seen: usize) -> Result<usize> {
    if kind != POLICIES_KIND {
        return Ok(policies_seen);
    }
    let next = policies_seen + 1;
    if next > 1 {
        return Err(message(
            "Multiple notification policy documents found in import set. Import only one policy tree at a time.",
        ));
    }
    Ok(next)
}

fn prepare_import_payload_for_target(
    client: &GrafanaAlertClient,
    kind: &str,
    payload: &Map<String, Value>,
    document: &Value,
    linkage_mappings: &AlertLinkageMappings,
) -> Result<Map<String, Value>> {
    if kind == RULE_KIND {
        return rewrite_rule_dashboard_linkage(client, payload, document, linkage_mappings);
    }
    Ok(payload.clone())
}

fn determine_rule_import_action(
    client: &GrafanaAlertClient,
    payload: &Map<String, Value>,
    replace_existing: bool,
) -> Result<&'static str> {
    let uid = string_field(payload, "uid", "");
    if uid.is_empty() {
        return Ok("would-create");
    }
    match client.get_alert_rule(&uid) {
        Ok(_) if replace_existing => Ok("would-update"),
        Ok(_) => Ok("would-fail-existing"),
        Err(error) if error.status_code() == Some(404) => Ok("would-create"),
        Err(error) => Err(error),
    }
}

fn determine_contact_point_import_action(
    client: &GrafanaAlertClient,
    payload: &Map<String, Value>,
    replace_existing: bool,
) -> Result<&'static str> {
    let uid = string_field(payload, "uid", "");
    let exists = client
        .list_contact_points()?
        .into_iter()
        .any(|item| string_field(&item, "uid", "") == uid);
    if exists {
        if replace_existing {
            Ok("would-update")
        } else {
            Ok("would-fail-existing")
        }
    } else {
        Ok("would-create")
    }
}

fn determine_mute_timing_import_action(
    client: &GrafanaAlertClient,
    payload: &Map<String, Value>,
    replace_existing: bool,
) -> Result<&'static str> {
    let name = string_field(payload, "name", "");
    let exists = client
        .list_mute_timings()?
        .into_iter()
        .any(|item| string_field(&item, "name", "") == name);
    if exists {
        if replace_existing {
            Ok("would-update")
        } else {
            Ok("would-fail-existing")
        }
    } else {
        Ok("would-create")
    }
}

fn determine_template_import_action(
    client: &GrafanaAlertClient,
    payload: &Map<String, Value>,
    replace_existing: bool,
) -> Result<&'static str> {
    let name = string_field(payload, "name", "");
    let exists = client
        .list_templates()?
        .into_iter()
        .any(|item| string_field(&item, "name", "") == name);
    if exists {
        if replace_existing {
            Ok("would-update")
        } else {
            Ok("would-fail-existing")
        }
    } else {
        Ok("would-create")
    }
}

fn determine_import_action(
    client: &GrafanaAlertClient,
    kind: &str,
    payload: &Map<String, Value>,
    replace_existing: bool,
) -> Result<&'static str> {
    match kind {
        RULE_KIND => determine_rule_import_action(client, payload, replace_existing),
        CONTACT_POINT_KIND => {
            determine_contact_point_import_action(client, payload, replace_existing)
        }
        MUTE_TIMING_KIND => determine_mute_timing_import_action(client, payload, replace_existing),
        TEMPLATE_KIND => determine_template_import_action(client, payload, replace_existing),
        POLICIES_KIND => Ok("would-update"),
        _ => unreachable!(),
    }
}

fn fetch_live_compare_document(
    client: &GrafanaAlertClient,
    kind: &str,
    payload: &Map<String, Value>,
) -> Result<Option<Value>> {
    match kind {
        RULE_KIND => {
            let uid = string_field(payload, "uid", "");
            if uid.is_empty() {
                return Ok(None);
            }
            match client.get_alert_rule(&uid) {
                Ok(remote) => Ok(Some(build_compare_document(
                    kind,
                    &normalize_compare_payload(kind, &remote),
                ))),
                Err(error) if error.status_code() == Some(404) => Ok(None),
                Err(error) => Err(error),
            }
        }
        CONTACT_POINT_KIND => {
            let uid = string_field(payload, "uid", "");
            let remote = client
                .list_contact_points()?
                .into_iter()
                .find(|item| string_field(item, "uid", "") == uid);
            Ok(remote
                .map(|item| build_compare_document(kind, &normalize_compare_payload(kind, &item))))
        }
        MUTE_TIMING_KIND => {
            let name = string_field(payload, "name", "");
            let remote = client
                .list_mute_timings()?
                .into_iter()
                .find(|item| string_field(item, "name", "") == name);
            Ok(remote
                .map(|item| build_compare_document(kind, &normalize_compare_payload(kind, &item))))
        }
        TEMPLATE_KIND => {
            let name = string_field(payload, "name", "");
            match client.get_template(&name) {
                Ok(remote) => Ok(Some(build_compare_document(
                    kind,
                    &normalize_compare_payload(kind, &remote),
                ))),
                Err(error) if error.status_code() == Some(404) => Ok(None),
                Err(error) => Err(error),
            }
        }
        POLICIES_KIND => {
            let remote = client.get_notification_policies()?;
            Ok(Some(build_compare_document(
                kind,
                &normalize_compare_payload(kind, &remote),
            )))
        }
        _ => unreachable!(),
    }
}

fn import_rule_document(
    client: &GrafanaAlertClient,
    payload: &Map<String, Value>,
    replace_existing: bool,
) -> Result<(String, String)> {
    let uid = string_field(payload, "uid", "");
    if replace_existing && !uid.is_empty() {
        match client.get_alert_rule(&uid) {
            Ok(_) => {
                let result = client.update_alert_rule(&uid, payload)?;
                return Ok(("updated".to_string(), string_field(&result, "uid", &uid)));
            }
            Err(error) if error.status_code() == Some(404) => {}
            Err(error) => return Err(error),
        }
    }
    let result = client.create_alert_rule(payload)?;
    Ok(("created".to_string(), string_field(&result, "uid", &uid)))
}

fn import_contact_point_document(
    client: &GrafanaAlertClient,
    payload: &Map<String, Value>,
    replace_existing: bool,
) -> Result<(String, String)> {
    let uid = string_field(payload, "uid", "");
    if replace_existing && !uid.is_empty() {
        let existing: Vec<String> = client
            .list_contact_points()?
            .into_iter()
            .map(|item| string_field(&item, "uid", ""))
            .collect();
        if existing.iter().any(|item| item == &uid) {
            let result = client.update_contact_point(&uid, payload)?;
            return Ok(("updated".to_string(), string_field(&result, "uid", &uid)));
        }
    }
    let result = client.create_contact_point(payload)?;
    Ok(("created".to_string(), string_field(&result, "uid", &uid)))
}

fn import_mute_timing_document(
    client: &GrafanaAlertClient,
    payload: &Map<String, Value>,
    replace_existing: bool,
) -> Result<(String, String)> {
    let name = string_field(payload, "name", "");
    if replace_existing && !name.is_empty() {
        let existing: Vec<String> = client
            .list_mute_timings()?
            .into_iter()
            .map(|item| string_field(&item, "name", ""))
            .collect();
        if existing.iter().any(|item| item == &name) {
            let result = client.update_mute_timing(&name, payload)?;
            return Ok(("updated".to_string(), string_field(&result, "name", &name)));
        }
    }
    let result = client.create_mute_timing(payload)?;
    Ok(("created".to_string(), string_field(&result, "name", &name)))
}

fn import_template_document(
    client: &GrafanaAlertClient,
    payload: &Map<String, Value>,
    replace_existing: bool,
) -> Result<(String, String)> {
    let name = string_field(payload, "name", "");
    let existing_templates = client.list_templates()?;
    let exists = existing_templates
        .iter()
        .any(|item| string_field(item, "name", "") == name);
    if exists && !replace_existing {
        return Err(message(format!(
            "Template {name:?} already exists. Use --replace-existing."
        )));
    }

    let mut template_payload = payload.clone();
    if exists {
        let current = client.get_template(&name)?;
        template_payload.insert(
            "version".to_string(),
            Value::String(string_field(&current, "version", "")),
        );
    } else {
        template_payload.insert("version".to_string(), Value::String(String::new()));
    }

    let result = client.update_template(&name, &template_payload)?;
    Ok((
        (if exists { "updated" } else { "created" }).to_string(),
        string_field(&result, "name", &name),
    ))
}

fn import_policies_document(
    client: &GrafanaAlertClient,
    payload: &Map<String, Value>,
) -> Result<(String, String)> {
    client.update_notification_policies(payload)?;
    Ok((
        "updated".to_string(),
        string_field(payload, "receiver", "root"),
    ))
}

fn import_resource_document(
    client: &GrafanaAlertClient,
    kind: &str,
    payload: &Map<String, Value>,
    args: &AlertCliArgs,
) -> Result<(String, String)> {
    match kind {
        RULE_KIND => import_rule_document(client, payload, args.replace_existing),
        CONTACT_POINT_KIND => import_contact_point_document(client, payload, args.replace_existing),
        MUTE_TIMING_KIND => import_mute_timing_document(client, payload, args.replace_existing),
        TEMPLATE_KIND => import_template_document(client, payload, args.replace_existing),
        POLICIES_KIND => import_policies_document(client, payload),
        _ => unreachable!(),
    }
}

#[test]
fn migration_checks_unbundled_empty_receiver_before_import() {
    let no_contact = || Ok(Vec::new());
    assert!(check_empty_receiver("grafana-default-email", no_contact)
        .unwrap_err()
        .to_string()
        .contains("raw/rules"));
    check_empty_receiver("empty", || unreachable!()).unwrap();
    check_empty_receiver("other", || {
        Ok(vec![json!({"name":"empty"}).as_object().unwrap().clone()])
    })
    .unwrap();
    let denied = check_empty_receiver("other", || {
        Err(crate::common::api_response(403, "contacts", "denied"))
    })
    .unwrap_err();
    assert_eq!(denied.status_code(), Some(403));
}

// Some Grafana versions export an implicit "empty" receiver which older targets reject.
fn check_empty_receiver(
    current: &str,
    contacts: impl FnOnce() -> Result<Vec<Map<String, Value>>>,
) -> Result<()> {
    if current == "empty"
        || contacts()?
            .iter()
            .any(|row| row.get("name").and_then(Value::as_str) == Some("empty"))
    {
        return Ok(());
    }
    Err(message("The target lacks the exported notification receiver 'empty'. Import the raw/rules directory for rules only, or configure a valid receiver before retrying."))
}

pub(crate) fn import_alerting_resources(args: &AlertCliArgs) -> Result<()> {
    let client = GrafanaAlertClient::new(&build_auth_context(args)?)?;
    let input_dir = args
        .input_dir
        .as_ref()
        .ok_or_else(|| message("Import directory is required for alerting import."))?;
    let resource_files = discover_alert_export_files(input_dir)?;
    let linkage_mappings = AlertLinkageMappings::load(
        args.dashboard_uid_map.as_deref(),
        args.panel_id_map.as_deref(),
    )?;
    let mut policies_seen = 0usize;
    let mut dry_run_rows: Vec<Value> = Vec::new();

    if args.json && !args.dry_run {
        return Err(message(
            "--json for alert import is only supported with --dry-run.",
        ));
    }

    let mut prepared = Vec::with_capacity(resource_files.len());
    for file in &resource_files {
        let (document, kind, payload) = file.load()?;
        policies_seen = count_policy_documents(&kind, policies_seen)?;
        let payload = prepare_import_payload_for_target(
            &client,
            &kind,
            &payload,
            &document,
            &linkage_mappings,
        )?;
        prepared.push((&file.path, kind, payload));
    }

    if prepared.iter().any(|(_, kind, body)| {
        kind == POLICIES_KIND && body.get("receiver").and_then(Value::as_str) == Some("empty")
    }) && !prepared.iter().any(|(_, kind, body)| {
        kind == CONTACT_POINT_KIND && body.get("name").and_then(Value::as_str) == Some("empty")
    }) {
        let current = client.get_notification_policies()?;
        check_empty_receiver(&string_field(&current, "receiver", ""), || {
            client.list_contact_points()
        })?;
    }
    let mut progress = crate::common::ImportProgress::new(prepared.len());
    for (index, (resource_file, kind, payload)) in prepared.into_iter().enumerate() {
        let identity = build_resource_identity(&kind, &payload);
        if args.dry_run {
            let action = determine_import_action(&client, &kind, &payload, args.replace_existing)?;
            if args.json {
                dry_run_rows.push(json!({
                    "path": resource_file.to_string_lossy().to_string(),
                    "kind": kind,
                    "identity": identity,
                    "action": action,
                }));
                continue;
            }
            println!(
                "Dry-run {} -> kind={} id={} action={}",
                resource_file.display(),
                kind,
                identity,
                action
            );
            continue;
        }

        progress.start(index, &format!("{kind}/{identity}"));
        let (action, identity) = import_resource_document(&client, &kind, &payload, args)
            .inspect_err(|_| progress.report("Alert"))?;
        progress.acknowledge();
        println!(
            "Imported {} -> kind={} id={} action={}",
            resource_file.display(),
            kind,
            identity,
            action
        );
    }

    if args.dry_run {
        if args.json {
            print!(
                "{}",
                render_json_value(&build_alert_import_dry_run_document(&dry_run_rows))?
            );
            return Ok(());
        }
        println!(
            "Dry-run checked {} alerting resource files from {}",
            resource_files.len(),
            input_dir.display()
        );
    } else {
        println!(
            "Imported {} alerting resource files from {}",
            resource_files.len(),
            input_dir.display()
        );
    }
    Ok(())
}

pub(crate) fn diff_alerting_resources(args: &AlertCliArgs) -> Result<()> {
    let client = GrafanaAlertClient::new(&build_auth_context(args)?)?;
    let diff_dir = args
        .diff_dir
        .as_ref()
        .ok_or_else(|| message("Diff directory is required for alerting diff."))?;
    let resource_files = discover_alert_export_files(diff_dir)?;
    let linkage_mappings = AlertLinkageMappings::load(
        args.dashboard_uid_map.as_deref(),
        args.panel_id_map.as_deref(),
    )?;
    let mut policies_seen = 0usize;
    let mut differences = 0usize;
    let mut diff_rows: Vec<Value> = Vec::new();

    for file in &resource_files {
        let resource_file = &file.path;
        let (document, kind, payload) = file.load()?;
        let payload = prepare_import_payload_for_target(
            &client,
            &kind,
            &payload,
            &document,
            &linkage_mappings,
        )?;
        policies_seen = count_policy_documents(&kind, policies_seen)?;
        let identity = build_resource_identity(&kind, &payload);
        let local_compare =
            build_compare_document(&kind, &normalize_compare_payload(&kind, &payload));
        let remote_compare = fetch_live_compare_document(&client, &kind, &payload)?;

        if let Some(remote_compare) = remote_compare {
            if serialize_compare_document(&local_compare)?
                == serialize_compare_document(&remote_compare)?
            {
                if matches!(
                    args.diff_output,
                    Some(crate::common::DiffOutputFormat::Json)
                ) {
                    diff_rows.push(json!({
                        "domain": "alert",
                        "resourceKind": kind,
                        "identity": identity,
                        "status": "same",
                        "path": resource_file.to_string_lossy().to_string(),
                        "changedFields": Vec::<String>::new(),
                    }));
                    continue;
                }
                println!(
                    "Diff same {} -> kind={} id={}",
                    resource_file.display(),
                    kind,
                    identity
                );
                continue;
            }

            if matches!(
                args.diff_output,
                Some(crate::common::DiffOutputFormat::Json)
            ) {
                diff_rows.push(json!({
                    "domain": "alert",
                    "resourceKind": kind,
                    "identity": identity,
                    "status": "different",
                    "path": resource_file.to_string_lossy().to_string(),
                    "changedFields": ["spec"],
                }));
                differences += 1;
                continue;
            }
            println!(
                "Diff different {} -> kind={} id={}",
                resource_file.display(),
                kind,
                identity
            );
            print!(
                "{}",
                build_compare_diff_text(&remote_compare, &local_compare, &identity, resource_file)?
            );
            differences += 1;
            continue;
        }

        if matches!(
            args.diff_output,
            Some(crate::common::DiffOutputFormat::Json)
        ) {
            diff_rows.push(json!({
                "domain": "alert",
                "resourceKind": kind,
                "identity": identity,
                "status": "missing-remote",
                "path": resource_file.to_string_lossy().to_string(),
                "changedFields": Vec::<String>::new(),
            }));
            differences += 1;
            continue;
        }
        println!(
            "Diff missing-remote {} -> kind={} id={}",
            resource_file.display(),
            kind,
            identity
        );
        print!(
            "{}",
            build_compare_diff_text(&json!({}), &local_compare, &identity, resource_file)?
        );
        differences += 1;
    }

    if matches!(
        args.diff_output,
        Some(crate::common::DiffOutputFormat::Json)
    ) {
        print!(
            "{}",
            render_json_value(&build_alert_diff_document(&diff_rows))?
        );
    }

    if differences > 0 {
        return Err(message(format!(
            "Found {differences} alerting differences across {} files.",
            resource_files.len()
        )));
    }

    if !matches!(
        args.diff_output,
        Some(crate::common::DiffOutputFormat::Json)
    ) {
        println!(
            "No alerting differences across {} files.",
            resource_files.len()
        );
    }
    Ok(())
}
