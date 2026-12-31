//! Import orchestration for Core resources, including input normalization and apply contract handling.

use serde_json::{json, Map, Value};

use crate::common::{message, render_json_value, safe_shell_quote, string_field, Result};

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

#[path = "import_guard.rs"]
mod guard;
#[path = "missing_routes.rs"]
mod missing_routes;
use guard::AlertImportPolicy;

fn alert_preview(args: &AlertCliArgs, verb: &str, dir: &std::path::Path) -> Option<String> {
    let path = safe_shell_quote(dir.canonicalize().ok()?.to_str()?)?;
    let mut command = format!("grafana-util alert {verb} {path}");
    if let Some(profile) = &args.profile {
        command.push_str(&format!(" --profile={}", safe_shell_quote(profile)?));
    }
    Some(command)
}

fn missing_import_preview(args: &AlertCliArgs, dir: &std::path::Path) -> Option<String> {
    let mut command = alert_preview(args, "import", dir)?;
    command.push_str(" --missing-only");
    with_linkage(args, command)
}

fn with_linkage(args: &AlertCliArgs, mut command: String) -> Option<String> {
    for (flag, path) in [
        ("--dashboard-uid-map", &args.dashboard_uid_map),
        ("--panel-id-map", &args.panel_id_map),
    ] {
        if let Some(path) = path {
            command.push_str(&format!(" {flag}={}", safe_shell_quote(path.to_str()?)?));
        }
    }
    Some(command)
}

#[cfg(test)]
#[test]
fn missing_alert_preview_keeps_linkage_without_write_flags_or_credentials() {
    let temp = tempfile::tempdir().unwrap();
    let source = temp.path().join("team's backup");
    std::fs::create_dir(&source).unwrap();
    let mut args = super::parse_cli_from([
        "alert",
        "restore",
        "./backup",
        "--profile",
        "dev's team",
        "--url",
        "https://private.invalid",
        "--token",
        "secret",
        "--dashboard-uid-map",
        "dashboard map",
        "--panel-id-map",
        "panel's map",
        "--yes",
        "--if-match",
        &"ab".repeat(32),
    ]);
    let command = missing_import_preview(&args, &source).unwrap();
    let diff = with_linkage(&args, alert_preview(&args, "diff", &source).unwrap()).unwrap();
    assert_eq!(
        diff,
        command
            .replace("alert import", "alert diff")
            .replace(" --missing-only", "")
    );
    assert_eq!(
        command,
        format!(
            "grafana-util alert import {} --profile={} --missing-only --dashboard-uid-map='dashboard map' --panel-id-map={}",
            safe_shell_quote(source.canonicalize().unwrap().to_str().unwrap()).unwrap(),
            safe_shell_quote("dev's team").unwrap(),
            safe_shell_quote("panel's map").unwrap()
        )
    );
    args.panel_id_map = Some("unsafe\npath".into());
    assert!(missing_import_preview(&args, &source).is_none());
    args.panel_id_map = None;
    args.profile = Some("unsafe\rprofile".into());
    assert!(missing_import_preview(&args, &source).is_none());
}

fn fetch_live_compare_document(
    client: &GrafanaAlertClient,
    kind: &str,
    payload: &Map<String, Value>,
) -> Result<Option<Value>> {
    crate::alert::live::fetch_live_compare_document_with_request(
        |method, path, params, body| client.alerting().request_json(method, path, params, body),
        kind,
        payload,
    )
}

#[test]
fn contact_import_output_only_displays_safe_uids() {
    let mut payload = json!({"name":"private-name"}).as_object().unwrap().clone();
    for uid in [
        None,
        Some(""),
        Some("private\nname"),
        Some("https://private.example"),
    ] {
        if let Some(uid) = uid {
            payload.insert("uid".into(), json!(uid));
        }
        assert_eq!(
            display_identity(CONTACT_POINT_KIND, &payload),
            "<unavailable>"
        );
    }
    payload.insert("uid".into(), json!("ops_1.eu-west"));
    assert_eq!(
        display_identity(CONTACT_POINT_KIND, &payload),
        "ops_1.eu-west"
    );
    assert_eq!(display_identity(TEMPLATE_KIND, &payload), "private-name");
}

#[test]
fn created_alert_uid_never_uses_a_contact_name_or_settings() {
    let mut payload = json!({"name":"private","settings":{"url":"private"}})
        .as_object()
        .unwrap()
        .clone();
    let mut response = Map::new();
    assert_eq!(created_uid(&payload, &response), None);
    payload.insert("uid".into(), json!("requested"));
    assert_eq!(created_uid(&payload, &response), Some("requested"));
    response.insert("uid".into(), json!("assigned"));
    assert_eq!(created_uid(&payload, &response), Some("assigned"));
    response.insert("uid".into(), json!("https://private.example"));
    assert_eq!(created_uid(&payload, &response), None);
}

fn display_identity(kind: &str, payload: &Map<String, Value>) -> String {
    if kind == CONTACT_POINT_KIND {
        let uid = payload.get("uid").and_then(Value::as_str).unwrap_or("");
        return super::contact_secrets::safe_contact_uid(uid).to_owned();
    }
    build_resource_identity(kind, payload)
}

fn created_uid<'a>(
    payload: &'a Map<String, Value>,
    result: &'a Map<String, Value>,
) -> Option<&'a str> {
    [result, payload]
        .into_iter()
        .filter_map(|body| body.get("uid")?.as_str())
        .find(|uid| !uid.is_empty())
        .filter(|uid| super::contact_secrets::safe_contact_uid(uid) != "<unavailable>")
}

fn import_resource_document(
    client: &GrafanaAlertClient,
    row: &guard::ImportRow<'_>,
    org: &str,
    index: usize,
) -> Result<(&'static str, String)> {
    let payload = &row.payload;
    let update = row.live.is_some();
    let identity = build_resource_identity(&row.kind, payload);
    // Template creation also uses PUT. Contact points have a separate UID recheck.
    if row.kind == TEMPLATE_KIND || (update && row.kind != CONTACT_POINT_KIND) {
        guard::recheck_before_put(row, |key| guard::read_live(client, &row.kind, key, None))?;
    }
    if !update {
        let key = created_uid(payload, &Map::new())
            .map(str::to_owned)
            .unwrap_or_else(|| format!("row:{}", index + 1));
        crate::common::begin_creation(&row.kind, org, &key)?;
    }
    let result = match row.kind.as_str() {
        RULE_KIND if update => client.update_alert_rule(&identity, payload)?,
        RULE_KIND => client.create_alert_rule(payload)?,
        CONTACT_POINT_KIND => match &row.live {
            Some(expected) => {
                crate::alert::recheck_contact(&identity, expected, &client.list_contact_points()?)?;
                client.update_contact_point(&identity, payload)?
            }
            None => client.create_contact_point(payload)?,
        },
        MUTE_TIMING_KIND if update => client.update_mute_timing(&identity, payload)?,
        MUTE_TIMING_KIND => client.create_mute_timing(payload)?,
        TEMPLATE_KIND => {
            let mut body = payload.clone();
            let version = row
                .live
                .as_ref()
                .and_then(|live| live.get("version"))
                .cloned()
                .unwrap_or(json!(""));
            body.insert("version".into(), version);
            client.update_template(&identity, &body)?
        }
        POLICIES_KIND => client.update_notification_policies(payload)?,
        _ => unreachable!(),
    };
    if !update {
        let id = match row.kind.as_str() {
            RULE_KIND | CONTACT_POINT_KIND => created_uid(payload, &result)
                .unwrap_or_else(|| {
                    eprintln!(
                        "Created {} without a usable UID. Check Grafana before manual cleanup.",
                        row.kind
                    );
                    "unknown"
                })
                .to_owned(),
            _ => identity,
        };
        return Ok(("created", id));
    }
    let key = match row.kind.as_str() {
        CONTACT_POINT_KIND => return Ok(("updated", display_identity(&row.kind, payload))),
        RULE_KIND => "uid",
        POLICIES_KIND => "receiver",
        _ => "name",
    };
    Ok(("updated", string_field(&result, key, &identity)))
}

#[test]
fn migration_checks_unbundled_empty_receiver_before_import() {
    let no_contact = || Ok(&[][..]);
    assert!(check_empty_receiver("grafana-default-email", no_contact)
        .unwrap_err()
        .to_string()
        .contains("raw/rules"));
    check_empty_receiver("empty", || unreachable!()).unwrap();
    let contacts = [json!({"name":"empty"}).as_object().unwrap().clone()];
    check_empty_receiver("other", || Ok(&contacts)).unwrap();
    let denied = check_empty_receiver("other", || {
        Err(crate::common::api_response(403, "contacts", "denied"))
    })
    .unwrap_err();
    assert_eq!(denied.status_code(), Some(403));
}

// Some Grafana versions export an implicit "empty" receiver which older targets reject.
fn check_empty_receiver<'a>(
    current: &str,
    contacts: impl FnOnce() -> Result<&'a [Map<String, Value>]>,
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

struct ImportInput<'a> {
    path: &'a std::path::Path,
    document: Value,
    kind: String,
    key: String,
    payload: Map<String, Value>,
}

struct ImportPlan<'a> {
    rows: Vec<guard::ImportRow<'a>>,
    fingerprint: Option<String>,
    org: String,
    missing: usize,
    existing: usize,
}

fn plan_import<'a>(
    args: &AlertCliArgs,
    input_dir: &std::path::Path,
    inputs: Vec<ImportInput<'a>>,
    linkage_mappings: &AlertLinkageMappings,
    client: &GrafanaAlertClient,
    target_url: &str,
    mode: AlertImportPolicy,
) -> Result<ImportPlan<'a>> {
    let restore = mode == AlertImportPolicy::Restore;
    let mut rows = Vec::with_capacity(inputs.len());
    let mut blocked = std::collections::BTreeMap::new();
    let mut planning = guard::PlanningIndex::new(args.dry_run);
    for ImportInput {
        path,
        document,
        kind,
        key,
        payload,
    } in inputs
    {
        let live = if !restore
            && kind == CONTACT_POINT_KIND
            && payload.get("uid").and_then(Value::as_str) == Some("")
        {
            let contacts = planning.contact_inventory(|| client.list_contact_points())?;
            let current = guard::check_unaddressable_contact(contacts, &payload)?;
            if !args.missing_only {
                eprintln!(
                    "Skipping unchanged contact point with empty UID: {}",
                    path.display()
                );
                continue;
            }
            Some(current.clone())
        } else {
            guard::read_live(client, &kind, &key, Some(&mut planning))?
        };
        if args.missing_only && live.is_none() {
            if let Err(error) = guard::require_create_only_route(&kind, &key) {
                blocked.insert(path, error);
            }
        }
        let payload = if mode.skip(live.is_some()) || blocked.contains_key(path) {
            payload
        } else {
            if kind == CONTACT_POINT_KIND {
                crate::alert::validate_contact_write(&payload, live.as_ref())?;
            }
            prepare_import_payload_for_target(client, &kind, &payload, &document, linkage_mappings)?
        };
        rows.push(guard::ImportRow {
            path,
            kind,
            payload,
            live,
        });
    }
    missing_routes::check(args, input_dir, &rows, blocked)?;
    if let Some(policy) = rows.iter().find(|row| {
        row.kind == POLICIES_KIND
            && !mode.skip(row.live.is_some())
            && row.payload["receiver"] == "empty"
    }) {
        if !rows.iter().any(|row| {
            row.kind == CONTACT_POINT_KIND
                && row.payload["name"] == "empty"
                && (!restore || row.live.is_some())
        }) {
            let current = policy
                .live
                .as_ref()
                .and_then(|live| live["receiver"].as_str())
                .unwrap_or_default();
            check_empty_receiver(current, || {
                planning.contact_inventory(|| client.list_contact_points())
            })?;
        }
    }
    drop(planning);
    let (fingerprint, org) = if args.replace_existing {
        let org = client.current_org_id()?;
        (
            Some(guard::fingerprint(target_url, org, &rows, restore)?),
            org.to_string(),
        )
    } else {
        (None, "current".to_owned())
    };
    if args
        .if_match
        .as_ref()
        .is_some_and(|token| Some(token) != fingerprint.as_ref())
    {
        return Err(message("Alert import or restore changed since preview. Review the command, inputs and target again before writing."));
    }
    let (missing, existing) = guard::count_missing_and_existing(&rows);
    Ok(ImportPlan {
        rows,
        fingerprint,
        org,
        missing,
        existing,
    })
}

fn render_import_preview(
    args: &AlertCliArgs,
    input_dir: &std::path::Path,
    mode: AlertImportPolicy,
    plan: &ImportPlan<'_>,
) -> Result<()> {
    let ImportPlan {
        rows,
        fingerprint,
        missing,
        existing,
        ..
    } = plan;
    let restore = mode == AlertImportPolicy::Restore;
    let mut preview = Vec::new();
    for row in rows {
        let identity = display_identity(&row.kind, &row.payload);
        let action = mode.action(row.live.is_some());
        if args.json {
            preview.push(json!({"path": row.path.to_string_lossy(), "kind": row.kind, "identity": identity, "action": action}));
        } else {
            println!(
                "Dry-run {} -> kind={} id={} action={action}",
                row.path.display(),
                row.kind,
                identity
            );
        }
    }
    if args.json {
        let mut report = build_alert_import_dry_run_document(&preview);
        if restore {
            report["mode"] = json!("restore");
            report["summary"]["wouldSkipMissing"] = json!(missing);
        } else if args.missing_only {
            report["mode"] = json!("missing-only");
            report["summary"]["wouldSkipExisting"] = json!(existing);
        }
        if let Some(token) = fingerprint {
            report["ifMatch"] = json!(token);
        }
        print!("{}", render_json_value(&report)?);
    } else {
        println!(
            "Dry-run checked {} alerting resource files from {}",
            rows.len(),
            input_dir.display()
        );
        println!(
            "{}={missing} {}={existing}",
            mode.action(false),
            mode.action(true)
        );
        if mode == AlertImportPolicy::Create && *existing > 0 {
            println!("Preview again with --missing-only to skip existing resources or --overwrite --dry-run to update them.");
        } else if fingerprint.is_none() && *missing > 0 {
            println!("To write, repeat with --yes.");
        }
    }
    if let Some(token) = fingerprint
        .as_ref()
        .filter(|_| rows.iter().any(|row| !restore || row.live.is_some()))
    {
        if restore {
            eprintln!("To write, keep the same inputs and target. Omit preview output flags and use --if-match {token} --yes");
        } else {
            eprintln!("To write, keep the same inputs and target. Omit --dry-run and preview output flags and use --overwrite --if-match {token}");
        }
    }
    Ok(())
}

pub(crate) fn import_alerting_resources(args: &AlertCliArgs) -> Result<()> {
    let input_dir = args
        .input_dir
        .as_deref()
        .ok_or_else(|| message("Missing alert import directory."))?;
    guard::validate_options(args, input_dir)?;
    let resource_files = discover_alert_export_files(input_dir)?;
    let linkage_mappings = AlertLinkageMappings::load(
        args.dashboard_uid_map.as_deref(),
        args.panel_id_map.as_deref(),
    )?;
    let mut policies_seen = 0usize;
    let mut seen = std::collections::HashSet::new();
    let mut inputs = Vec::with_capacity(resource_files.len());
    for file in &resource_files {
        let (document, kind, payload) = file.load()?;
        policies_seen = count_policy_documents(&kind, policies_seen)?;
        let key = guard::validate_payload(&kind, &payload)?;
        if !key.is_empty() && !seen.insert((kind.clone(), key.to_string())) {
            return Err(message(format!(
                "Duplicate {kind} identity in the alert import."
            )));
        }
        inputs.push(ImportInput {
            path: &file.path,
            document,
            kind,
            key: key.to_owned(),
            payload,
        });
    }
    let context = build_auth_context(args)?;
    let client = GrafanaAlertClient::new(&context)?;
    let mode = AlertImportPolicy::from_args(args);
    let restore = mode == AlertImportPolicy::Restore;
    let plan = plan_import(
        args,
        input_dir,
        inputs,
        &linkage_mappings,
        &client,
        &context.url,
        mode,
    )?;
    if restore && plan.missing > 0 {
        if let Some(command) = missing_import_preview(args, input_dir) {
            eprintln!("Restore skips missing resources. To preview creation, reuse the same target and credentials:\n  {command}");
        } else {
            eprintln!("Restore skips missing resources. Preview creation with grafana-util alert import --missing-only using the same input, mappings, target and credentials.");
        }
    }
    if args.dry_run {
        return render_import_preview(args, input_dir, mode, &plan);
    }
    let ImportPlan {
        mut rows,
        org,
        missing,
        existing,
        ..
    } = plan;
    rows.retain(|row| {
        let skip = mode.skip(row.live.is_some());
        if skip {
            let action = if restore {
                "skip-missing"
            } else {
                "skip-existing"
            };
            eprintln!("Skipped {} action={action}", row.path.display());
        }
        !skip
    });
    let (create, update) = guard::count_missing_and_existing(&rows);
    if update > 0 {
        if !args.replace_existing {
            return Err(message(
                "Existing alert resources found. Preview with --overwrite --dry-run before writing.",
            ));
        }
        let dir = match &args.backup_dir {
            Some(dir) => dir.clone(),
            None => crate::common::automatic_backup_dir(input_dir)?,
        };
        guard::save_backup(&dir, &rows)?;
        eprintln!("Saved replaced alert resources. Grafana may withhold secrets.");
        if let Some(command) = alert_preview(args, "restore", &dir) {
            eprintln!("Preview recovery on the same target:\n  {command}");
        } else {
            eprintln!("Preview recovery with grafana-util alert restore {:?}", dir);
        }
    }
    // The preview does not need organization identity unless it fingerprints an overwrite.
    // Resolve it before a create-only write so retained receipts identify the real target.
    let org = if !rows.is_empty() && !args.replace_existing {
        client.current_org_id()?.to_string()
    } else {
        org
    };
    if !rows.is_empty() {
        crate::common::report_import_target(
            if restore {
                "alert restore"
            } else {
                "alert import"
            },
            &context.url,
            &org,
            &format!("create={create} update={update}"),
        );
    }
    let mut progress = crate::common::ImportProgress::new(rows.len());
    let verb = if restore { "Restored" } else { "Imported" };
    for (index, row) in rows.iter().enumerate() {
        let display_id = display_identity(&row.kind, &row.payload);
        progress.start(index, &format!("{}/{display_id}", row.kind));
        let report_failure = |progress: &crate::common::ImportProgress| {
            if progress.report("Alert") {
                if let Some(command) = alert_preview(args, "diff", input_dir)
                    .and_then(|command| with_linkage(args, command))
                {
                    eprintln!("Compare on the same target with the same credentials:\n  {command}");
                }
            }
        };
        let (action, identity) = import_resource_document(&client, row, &org, index)
            .inspect_err(|_| report_failure(&progress))?;
        progress.acknowledge();
        if row.live.is_none() {
            crate::common::record_created(&row.kind, &org, &identity)
                .inspect_err(|_| report_failure(&progress))?;
        }
        println!(
            "{verb} {} -> kind={} id={identity} action={action}",
            row.path.display(),
            row.kind
        );
    }
    println!(
        "{verb} {} alerting resource files from {}",
        rows.len(),
        input_dir.display()
    );
    if args.missing_only {
        println!("created={missing} skipped-existing={existing}");
    } else if restore {
        println!("updated={existing} skipped-missing={missing}");
    } else {
        println!("created={missing} updated={existing}");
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
        let contact = kind == CONTACT_POINT_KIND;
        let identity = display_identity(&kind, &payload);
        let resource_file = if contact && resource_file.to_string_lossy().contains(char::is_control)
        {
            std::path::Path::new("<unavailable>")
        } else {
            resource_file.as_path()
        };
        let local_compare =
            build_compare_document(&kind, &normalize_compare_payload(&kind, &payload));
        let remote_compare = fetch_live_compare_document(&client, &kind, &payload)?;
        let status = match &remote_compare {
            None => "missing-remote",
            Some(remote)
                if serialize_compare_document(&local_compare)?
                    == serialize_compare_document(remote)? =>
            {
                "same"
            }
            Some(_) => "different",
        };
        if status != "same" {
            differences += 1;
        }
        let remote = remote_compare.unwrap_or_else(|| json!({}));
        if matches!(
            args.diff_output,
            Some(crate::common::DiffOutputFormat::Json)
        ) {
            let mut row = json!({
                "domain": "alert",
                "resourceKind": kind,
                "identity": identity,
                "status": status,
                "path": resource_file.to_string_lossy(),
                "changedFields": Vec::<String>::new(),
            });
            if contact {
                let (fields, unknown) =
                    super::alert_compare_support::contact_changes(&remote, &local_compare);
                row["changedFields"] = json!(fields);
                row["unknownChangedFieldCount"] = json!(unknown);
            } else if status == "different" {
                row["changedFields"] = json!(["spec"]);
            }
            diff_rows.push(row);
            continue;
        }
        println!(
            "Diff {status} {} -> kind={} id={}",
            resource_file.display(),
            kind,
            identity
        );
        if status != "same" {
            print!(
                "{}",
                build_compare_diff_text(&remote, &local_compare, &identity, resource_file)?
            );
        }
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
        return Err(crate::common::GrafanaCliError::AlertDifferences {
            differences,
            checked: resource_files.len(),
        });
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
