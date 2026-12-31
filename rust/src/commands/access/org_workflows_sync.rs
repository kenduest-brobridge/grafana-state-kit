use reqwest::Method;
use serde_json::{json, Map, Value};

use crate::access::recovery::{self, Recovery};
use crate::common::{
    message, render_json_value, string_field, value_as_object, write_json_file, Result,
};

use super::super::super::render::{
    access_export_summary_line, access_import_summary_line, scalar_text, value_bool,
};
use super::super::super::{
    OrgExportArgs, OrgImportArgs, ACCESS_EXPORT_KIND_ORGS, ACCESS_EXPORT_METADATA_FILENAME,
    ACCESS_EXPORT_VERSION, ACCESS_ORG_EXPORT_FILENAME,
};
use super::super::org_import_export_diff::{
    assert_not_overwrite, build_org_export_metadata, load_org_import_records,
};
use super::super::{
    add_user_to_org_with_request, create_organization_with_request, list_org_users_with_request,
    list_organizations_with_request, normalize_org_row, normalize_org_user_row,
    update_org_user_role_with_request, update_organization_with_request, validate_basic_auth_only,
};

fn org_user_role_change_blocker(user: &Map<String, Value>) -> Option<String> {
    if value_bool(user.get("isExternallySynced")).unwrap_or(false) {
        Some(
            "externally synced user orgRole cannot be updated through Grafana org user API"
                .to_string(),
        )
    } else {
        None
    }
}

fn org_user_role_target_evidence(user: &Map<String, Value>) -> String {
    let mut details = Vec::new();
    for (label, value) in [
        ("userId", scalar_text(user.get("userId"))),
        ("id", scalar_text(user.get("id"))),
        ("login", string_field(user, "login", "")),
        ("email", string_field(user, "email", "")),
        ("currentRole", string_field(user, "role", "")),
    ] {
        if !value.is_empty() {
            details.push(format!("{label}={value}"));
        }
    }
    if let Some(is_externally_synced) = value_bool(user.get("isExternallySynced")) {
        details.push(format!("isExternallySynced={is_externally_synced}"));
    }
    if let Some(is_provisioned) = value_bool(user.get("isProvisioned")) {
        details.push(format!("isProvisioned={is_provisioned}"));
    }
    details.join(" ")
}

pub(crate) fn export_orgs_with_request<F>(
    mut request_json: F,
    args: &OrgExportArgs,
) -> Result<usize>
where
    F: FnMut(Method, &str, &[(String, String)], Option<&Value>) -> Result<Option<Value>>,
{
    validate_basic_auth_only(&args.common)?;
    let payload_path = args.output_dir.join(ACCESS_ORG_EXPORT_FILENAME);
    let metadata_path = args.output_dir.join(ACCESS_EXPORT_METADATA_FILENAME);
    assert_not_overwrite(&payload_path, args.dry_run, args.overwrite)?;
    assert_not_overwrite(&metadata_path, args.dry_run, args.overwrite)?;
    let mut records = list_organizations_with_request(&mut request_json)?
        .into_iter()
        .map(|item| normalize_org_row(&item))
        .collect::<Vec<Map<String, Value>>>();
    records.retain(|row| {
        if let Some(org_id) = args.org_id {
            if scalar_text(row.get("id")) != org_id.to_string() {
                return false;
            }
        }
        if let Some(name) = &args.name {
            return string_field(row, "name", "") == *name;
        }
        true
    });
    if args.with_users {
        for row in records.iter_mut() {
            let org_id = scalar_text(row.get("id"));
            let users = list_org_users_with_request(&mut request_json, &org_id)?
                .into_iter()
                .map(|user| normalize_org_user_row(&user))
                .map(Value::Object)
                .collect::<Vec<Value>>();
            row.insert(
                "userCount".to_string(),
                Value::String(users.len().to_string()),
            );
            row.insert("users".to_string(), Value::Array(users));
        }
    }
    if !args.dry_run {
        write_json_file(
            &payload_path,
            &Value::Object(Map::from_iter(vec![
                (
                    "kind".to_string(),
                    Value::String(ACCESS_EXPORT_KIND_ORGS.to_string()),
                ),
                (
                    "version".to_string(),
                    Value::Number(ACCESS_EXPORT_VERSION.into()),
                ),
                (
                    "records".to_string(),
                    Value::Array(records.iter().cloned().map(Value::Object).collect()),
                ),
            ])),
            args.overwrite,
        )?;
        write_json_file(
            &metadata_path,
            &Value::Object(build_org_export_metadata(
                &args.common.url,
                args.common.profile.as_deref(),
                &args.output_dir,
                records.len(),
                args.with_users,
                args.org_id,
                args.name.as_deref(),
            )),
            args.overwrite,
        )?;
    }
    println!(
        "{}",
        access_export_summary_line(
            "org",
            records.len(),
            &args.common.url,
            &payload_path.to_string_lossy(),
            &metadata_path.to_string_lossy(),
            args.dry_run,
        )
    );
    Ok(records.len())
}

fn org_snapshots<F>(
    mut request_json: F,
    args: &OrgImportArgs,
    records: &[Map<String, Value>],
    source: &[Map<String, Value>],
) -> Result<Vec<Option<Map<String, Value>>>>
where
    F: FnMut(Method, &str, &[(String, String)], Option<&Value>) -> Result<Option<Value>>,
{
    let live_orgs = list_organizations_with_request(recovery::strict_read(&mut request_json))?;
    let mut targets = Vec::with_capacity(records.len());
    for (record, original) in records.iter().zip(source) {
        let desired_name = string_field(record, "name", "");
        let exported_id = scalar_text(record.get("id"));
        let mut matches = live_orgs.iter().filter(|org| {
            // Match by stable exported id when present, but still allow
            // name-based reconciliation for bundles that only carry names.
            string_field(org, "name", "") == desired_name
                || (!exported_id.is_empty() && scalar_text(org.get("id")) == exported_id)
        });
        let Some(existing) = matches.next() else {
            targets.push(None);
            continue;
        };
        if matches.next().is_some() {
            return Err(message(
                "Organization name and ID match different destinations.",
            ));
        }
        let mut snapshot = normalize_org_row(existing);
        let id = scalar_text(snapshot.get("id"));
        let mut users = Vec::new();
        let desired = record["users"].as_array().expect("normalized users");
        if args.replace_existing && !desired.is_empty() {
            let live = list_org_users_with_request(recovery::strict_read(&mut request_json), &id)?;
            for user in desired {
                let identity = user["login"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .or_else(|| user["email"].as_str())
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| message("Missing organization user identity."))?;
                let mut candidates = live.iter().filter(|u| {
                    string_field(u, "login", "") == identity
                        || string_field(u, "email", "") == identity
                });
                if let Some(current) = candidates.next() {
                    let mut saved = normalize_org_user_row(current);
                    if original.contains_key("recoveryTarget") && saved["userId"] != user["userId"]
                    {
                        return Err(message("Organization backup user ID no longer matches."));
                    }
                    if candidates.next().is_some()
                        || saved["userId"] == ""
                        || saved["orgRole"] == ""
                    {
                        return Err(message(
                            "Cannot back up an ambiguous or incomplete organization user.",
                        ));
                    }
                    if let Some(blocker) = org_user_role_change_blocker(current) {
                        saved.insert("isExternallySynced".into(), Value::Bool(true));
                        let desired_role = user["orgRole"]
                            .as_str()
                            .filter(|s| !s.is_empty())
                            .unwrap_or("Viewer");
                        if !args.dry_run && saved["orgRole"] != desired_role {
                            return Err(message(blocker));
                        }
                    }
                    users.push(Value::Object(saved));
                } else if original.contains_key("recoveryTarget") {
                    return Err(message("Organization backup user is no longer a member."));
                }
            }
        }
        snapshot.insert("users".into(), Value::Array(users));
        targets.push(Some(snapshot));
    }
    Ok(targets)
}

pub(crate) fn import_orgs_with_request<F>(
    mut request_json: F,
    args: &OrgImportArgs,
) -> Result<usize>
where
    F: FnMut(Method, &str, &[(String, String)], Option<&Value>) -> Result<Option<Value>>,
{
    crate::common::ImportMode::require_intent(args.dry_run, args.replace_existing)?;
    validate_basic_auth_only(&args.common)?;
    if args.json && !args.dry_run {
        return Err(message(
            "--json for org import requires a preview. Add --dry-run.",
        ));
    }
    let source = load_org_import_records(&args.input_dir)?;
    let records = source
        .iter()
        .map(normalize_org_row)
        .collect::<Vec<Map<String, Value>>>();
    let mut processed = 0usize;
    let mut created = 0usize;
    let mut updated = 0usize;
    let mut skipped = 0usize;
    let targets = org_snapshots(&mut request_json, args, &records, &source)?;
    let digest = if args.replace_existing {
        let guard = Recovery {
            kind: ACCESS_EXPORT_KIND_ORGS,
            filename: ACCESS_ORG_EXPORT_FILENAME,
            scope: "access org",
            url: &crate::access::cli_defs::build_auth_context_no_org_id(&args.common)?.url,
            org: "server",
            source: &args.input_dir,
            destination: args.backup_dir.as_deref(),
            expected: args.if_match.as_deref(),
            preview: args.dry_run,
            json: args.json,
        };
        Some(guard.prepare(&source, &targets, &Value::Null)?)
    } else {
        None
    };
    let mut rows = Vec::new();
    for (record, existing) in records.into_iter().zip(targets) {
        processed += 1;
        let desired_name = string_field(&record, "name", "");
        if desired_name.is_empty() {
            return Err(message("Organization import record is missing name."));
        }
        let exported_id = scalar_text(record.get("id"));
        let existing_found = existing.is_some();
        if args.replace_existing && !args.dry_run {
            let current = org_snapshots(
                &mut request_json,
                args,
                std::slice::from_ref(&record),
                std::slice::from_ref(&source[processed - 1]),
            )?;
            recovery::ensure_unchanged(&existing, &current[0])?;
        }
        let mut changes = Vec::new();
        let mut blocked_reason = None;
        if !args.replace_existing {
            skipped += 1;
            if args.json {
                let detail = if existing_found {
                    "existing org"
                } else {
                    "missing org"
                };
                rows.push(Map::from_iter([
                    ("index".into(), json!(processed.to_string())),
                    ("identity".into(), json!(desired_name)),
                    ("action".into(), json!("skip")),
                    ("status".into(), json!("skipped")),
                    ("blocked".into(), json!(false)),
                    (
                        "detail".into(),
                        json!(format!("{detail}, --overwrite was not set")),
                    ),
                ]));
            } else if existing_found {
                println!("Skipped existing org {}", desired_name);
            } else {
                println!(
                    "Skipped org {}: missing and --overwrite was not set.",
                    desired_name
                );
            }
            continue;
        }

        let mut wrote_org = false;
        let mut has_changes = false;
        let org_id = if let Some(existing) = existing.as_ref() {
            let existing_id = scalar_text(existing.get("id"));
            if !exported_id.is_empty()
                && exported_id == existing_id
                && string_field(existing, "name", "") != desired_name
            {
                // Same exported org id but different current name means rename,
                // not create. This preserves downstream user-role sync in-place.
                has_changes = true;
                if args.json {
                    changes.push(
                        json!({"action": "rename", "from": existing["name"], "to": desired_name}),
                    );
                } else if args.dry_run {
                    println!(
                        "Would rename org {} -> {}",
                        string_field(existing, "name", ""),
                        desired_name
                    );
                } else {
                    let payload = Value::Object(Map::from_iter(vec![(
                        "name".to_string(),
                        Value::String(desired_name.clone()),
                    )]));
                    let _ = update_organization_with_request(
                        &mut request_json,
                        &existing_id,
                        &payload,
                    )?;
                    wrote_org = true;
                }
            }
            existing_id
        } else if args.dry_run {
            created += 1;
            if !args.json {
                println!("Would create org {}", desired_name);
            }
            String::new()
        } else {
            let payload = json!({"name": desired_name});
            crate::common::begin_creation("access-org", "server", &format!("row:{processed}"))?;
            let created_payload = create_organization_with_request(&mut request_json, &payload)?;
            created += 1;
            let created_id = scalar_text(created_payload.get("orgId"));
            recovery::created("access-org", "server", &created_id)?;
            created_id
        };

        if !org_id.is_empty() || (args.dry_run && !existing_found) {
            let desired_users = match record.get("users") {
                Some(Value::Array(values)) => values
                    .iter()
                    .filter_map(|item| value_as_object(item, "Unexpected org user record.").ok())
                    .map(normalize_org_user_row)
                    .collect::<Vec<Map<String, Value>>>(),
                _ => Vec::new(),
            };
            let live_users = if let Some(target) = &existing {
                target["users"]
                    .as_array()
                    .expect("snapshot users")
                    .iter()
                    .filter_map(Value::as_object)
                    .cloned()
                    .collect()
            } else if desired_users.is_empty() || args.dry_run {
                Vec::new()
            } else {
                list_org_users_with_request(&mut request_json, &org_id)?
            };
            for desired_user in desired_users {
                let login = string_field(&desired_user, "login", "");
                let email = string_field(&desired_user, "email", "");
                let identity = if !login.is_empty() { login } else { email };
                if identity.is_empty() {
                    continue;
                }
                let desired_role = {
                    let role = string_field(&desired_user, "orgRole", "");
                    if role.is_empty() {
                        "Viewer".to_string()
                    } else {
                        role
                    }
                };
                let existing_user = live_users.iter().find(|user| {
                    string_field(user, "login", "") == identity
                        || string_field(user, "email", "") == identity
                });
                // After a rename or prior membership write, check just the next
                // affected identity so our own changes do not count as drift.
                if wrote_org {
                    let users = list_org_users_with_request(
                        recovery::strict_read(&mut request_json),
                        &org_id,
                    )?;
                    let mut matches = users.iter().filter(|user| {
                        string_field(user, "login", "") == identity
                            || string_field(user, "email", "") == identity
                    });
                    let current = matches.next();
                    recovery::ensure_unchanged(matches.next().is_some(), false)?;
                    recovery::ensure_unchanged(
                        existing_user.map(normalize_org_user_row),
                        current.map(normalize_org_user_row),
                    )?;
                    recovery::ensure_unchanged(
                        existing_user.and_then(org_user_role_change_blocker),
                        current.and_then(org_user_role_change_blocker),
                    )?;
                }
                match existing_user {
                    Some(user) => {
                        let current_role =
                            string_field(user, "orgRole", &string_field(user, "role", ""));
                        if current_role != desired_role {
                            has_changes = true;
                            let blocker = org_user_role_change_blocker(user);
                            if args.json {
                                changes.push(json!({
                                    "action": "updateRole", "identity": identity,
                                    "userId": user.get("userId"), "from": current_role,
                                    "to": desired_role, "blockedReason": blocker
                                }));
                                if blocker.is_some() {
                                    blocked_reason = blocker;
                                }
                            } else if args.dry_run {
                                if let Some(blocker) = blocker {
                                    println!(
                                        "Blocked org user role update {} -> {} in org {} ({})",
                                        identity,
                                        desired_role,
                                        desired_name,
                                        org_user_role_target_evidence(user)
                                    );
                                    println!("  blocker: {blocker}");
                                } else {
                                    println!(
                                        "Would update org user role {} -> {} in org {} ({})",
                                        identity,
                                        desired_role,
                                        desired_name,
                                        org_user_role_target_evidence(user)
                                    );
                                }
                            } else {
                                if let Some(blocker) = blocker {
                                    return Err(message(format!(
                                        "Org import blocked for {} user {}: {} ({})",
                                        desired_name,
                                        identity,
                                        blocker,
                                        org_user_role_target_evidence(user)
                                    )));
                                }
                                let user_id = {
                                    let user_id = scalar_text(user.get("userId"));
                                    if user_id.is_empty() {
                                        scalar_text(user.get("id"))
                                    } else {
                                        user_id
                                    }
                                };
                                let _ = update_org_user_role_with_request(
                                    &mut request_json,
                                    &org_id,
                                    &user_id,
                                    &desired_role,
                                )?;
                                wrote_org = true;
                            }
                        }
                    }
                    None => {
                        // Import adds missing listed users, but intentionally does
                        // not remove extra live users absent from the bundle.
                        has_changes = true;
                        if args.json {
                            changes.push(json!({
                                "action": "addUser", "identity": identity, "role": desired_role
                            }));
                        } else if args.dry_run {
                            println!(
                                "Would add org user {} -> {} in org {}",
                                identity, desired_role, desired_name
                            );
                        } else {
                            let _ = add_user_to_org_with_request(
                                &mut request_json,
                                &org_id,
                                &identity,
                                &desired_role,
                            )?;
                            wrote_org = true;
                        }
                    }
                }
            }
        }
        let unchanged = existing_found && !has_changes;
        if unchanged {
            skipped += 1;
            if !args.json {
                println!("Unchanged org {}", desired_name);
            }
        } else if existing_found {
            updated += 1;
            if !args.json {
                let verb = if args.dry_run {
                    "Would update"
                } else {
                    "Updated"
                };
                println!("{verb} org {desired_name}");
            }
        }
        if args.json {
            let action = if unchanged {
                "skip"
            } else if existing_found {
                "update"
            } else {
                "create"
            };
            let blocked = blocked_reason.is_some();
            rows.push(Map::from_iter([
                ("index".into(), json!(processed.to_string())),
                ("identity".into(), json!(desired_name)),
                ("targetId".into(), json!(existing_found.then_some(org_id))),
                ("action".into(), json!(action)),
                (
                    "status".into(),
                    json!(if blocked {
                        "blocked"
                    } else if unchanged {
                        "skipped"
                    } else {
                        "planned"
                    }),
                ),
                ("blocked".into(), json!(blocked)),
                ("blockedReason".into(), json!(blocked_reason)),
                ("detail".into(), json!(format!("would {action} org"))),
                ("changes".into(), Value::Array(changes)),
            ]));
        }
    }

    if args.json {
        let document = crate::access::build_access_import_dry_run_document(
            "org",
            &rows,
            processed,
            created,
            updated,
            skipped,
            &args.input_dir,
        );
        print!(
            "{}",
            render_json_value(&recovery::preview(document, digest))?
        );
        return Ok(0);
    }
    println!(
        "{}",
        access_import_summary_line(
            "org",
            processed,
            created,
            updated,
            skipped,
            &args.input_dir.to_string_lossy(),
        )
    );
    Ok(0)
}
