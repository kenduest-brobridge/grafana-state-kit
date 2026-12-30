//! Team export/import workflow helpers.
//!
//! Maintainer notes:
//! - Team import is a two-phase sync: ensure the team and member identities
//!   exist first, then apply the admin/member role split with the bulk update.
//! - Membership removals are destructive and must remain behind `--yes`.

use reqwest::Method;
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};

use crate::common::{message, render_json_value, string_field, write_json_file, Result};

use crate::access::recovery::{self, Recovery};
use crate::access::render::{
    access_export_summary_line, access_import_summary_line, format_table, map_get_text,
    normalize_team_row, scalar_text, value_bool,
};
use crate::access::team_import_export_diff::{
    assert_not_overwrite, build_team_access_export_metadata, build_team_import_dry_run_document,
    build_team_import_dry_run_row, build_team_import_dry_run_rows, load_team_import_records,
    parse_access_identity_list, validate_team_import_dry_run_output,
};
use crate::access::team_runtime::{
    add_team_member_with_request, create_team_with_request, iter_teams_with_request,
    list_team_members_with_request, normalize_access_identity, remove_team_member_with_request,
    team_member_identity, team_member_is_admin, update_team_members_with_request,
    user_id_from_record,
};
use crate::access::user::list_org_users_with_request;
use crate::access::{
    TeamExportArgs, TeamImportArgs, ACCESS_EXPORT_KIND_TEAMS, ACCESS_EXPORT_METADATA_FILENAME,
    ACCESS_EXPORT_VERSION, ACCESS_TEAM_EXPORT_FILENAME,
};

#[derive(PartialEq)]
struct ResolvedTeamMember {
    identity: String,
    email: String,
    user_id: String,
}

#[derive(PartialEq)]
struct ResolvedTeamMemberships {
    members: Vec<String>,
    admins: Vec<String>,
    merged: Vec<ResolvedTeamMember>,
    target_keys: BTreeSet<String>,
}

fn mark_team_import_row_blocked(row: &mut Map<String, Value>, blocker: &str) {
    row.insert("status".to_string(), Value::String("blocked".to_string()));
    row.insert("blocked".to_string(), Value::Bool(true));
    row.insert(
        "blockers".to_string(),
        Value::Array(vec![Value::String(blocker.to_string())]),
    );
}

fn attach_team_target(row: &mut Map<String, Value>, team: &Map<String, Value>) {
    let mut target = Map::new();
    for (source, dest) in [
        ("id", "targetId"),
        ("teamId", "targetId"),
        ("uid", "targetUid"),
        ("memberCount", "memberCount"),
    ] {
        let value = scalar_text(team.get(source));
        if !value.is_empty() && !target.contains_key(dest) {
            target.insert(dest.to_string(), Value::String(value));
        }
    }
    if let Some(is_provisioned) = value_bool(team.get("isProvisioned")) {
        target.insert("isProvisioned".to_string(), Value::Bool(is_provisioned));
    }
    if !target.is_empty() {
        row.insert("target".to_string(), Value::Object(target));
    }
}

fn resolve_team_memberships_for_bulk(
    users: &[Map<String, Value>],
    record_members: &[String],
    record_admins: &[String],
) -> Result<ResolvedTeamMemberships> {
    let mut seen_email_keys = BTreeSet::new();
    let mut members = Vec::new();
    let mut admins = Vec::new();
    let mut merged = Vec::new();

    for (identity, admin) in record_admins
        .iter()
        .map(|identity| (identity, true))
        .chain(record_members.iter().map(|identity| (identity, false)))
    {
        let mut matches = users
            .iter()
            .filter(|user| recovery::members::org_identity_matches(user, identity));
        let user = matches
            .next()
            .ok_or_else(|| message(format!("Grafana org user lookup did not find {identity}.")))?;
        if matches.next().is_some() {
            return Err(message(format!(
                "Ambiguous team member identity: {identity}"
            )));
        }
        let email = string_field(user, "email", "");
        if email.is_empty() {
            return Err(message(format!(
                "Team member identity {identity} resolved without an email; Grafana bulk team membership updates require user emails."
            )));
        }
        let user_id = user_id_from_record(user);
        if user_id.is_empty() {
            return Err(message(format!(
                "Team member lookup did not return an id: {}",
                identity
            )));
        }
        let email_key = normalize_access_identity(&email);
        if !seen_email_keys.insert(email_key) {
            continue;
        }
        if admin {
            admins.push(email.clone());
        } else {
            members.push(email.clone());
        }
        merged.push(ResolvedTeamMember {
            identity: identity.clone(),
            email,
            user_id,
        });
    }

    let target_keys = merged
        .iter()
        .map(|member| normalize_access_identity(&member.email))
        .collect::<BTreeSet<String>>();

    Ok(ResolvedTeamMemberships {
        members,
        admins,
        merged,
        target_keys,
    })
}

pub(crate) fn export_teams_with_request<F>(
    mut request_json: F,
    args: &TeamExportArgs,
) -> Result<usize>
where
    F: FnMut(Method, &str, &[(String, String)], Option<&Value>) -> Result<Option<Value>>,
{
    let teams = iter_teams_with_request(&mut request_json, None)?;
    let mut records = teams
        .into_iter()
        .map(|team| normalize_team_row(&team))
        .collect::<Vec<Map<String, Value>>>();
    records.sort_by(|left, right| {
        let lhs = map_get_text(left, "name");
        let rhs = map_get_text(right, "name");
        lhs.cmp(&rhs)
            .then_with(|| map_get_text(left, "id").cmp(&map_get_text(right, "id")))
    });

    if args.with_members {
        for row in &mut records {
            let team_id = map_get_text(row, "id");
            let mut members: Vec<String> = Vec::new();
            let mut admins: Vec<String> = Vec::new();
            for member in list_team_members_with_request(&mut request_json, &team_id)? {
                let identity = team_member_identity(&member);
                if identity.is_empty() {
                    continue;
                }
                if team_member_is_admin(&member) {
                    admins.push(identity.clone());
                }
                members.push(identity);
            }
            members.sort();
            members.dedup();
            admins.sort();
            admins.dedup();
            // Export admins separately even though they are also members so
            // import can rebuild both presence and admin-state deterministically.
            row.insert(
                "members".to_string(),
                Value::Array(members.iter().cloned().map(Value::String).collect()),
            );
            row.insert(
                "admins".to_string(),
                Value::Array(admins.iter().cloned().map(Value::String).collect()),
            );
        }
    }

    let teams_path = args.output_dir.join(ACCESS_TEAM_EXPORT_FILENAME);
    let metadata_path = args.output_dir.join(ACCESS_EXPORT_METADATA_FILENAME);
    assert_not_overwrite(&teams_path, args.dry_run, args.overwrite)?;
    assert_not_overwrite(&metadata_path, args.dry_run, args.overwrite)?;

    if !args.dry_run {
        let payload = Value::Object(Map::from_iter(vec![
            (
                "kind".to_string(),
                Value::String(ACCESS_EXPORT_KIND_TEAMS.to_string()),
            ),
            (
                "version".to_string(),
                Value::Number((ACCESS_EXPORT_VERSION).into()),
            ),
            (
                "records".to_string(),
                Value::Array(records.iter().cloned().map(Value::Object).collect()),
            ),
        ]));
        write_json_file(&teams_path, &payload, args.overwrite)?;
        write_json_file(
            &metadata_path,
            &Value::Object(build_team_access_export_metadata(
                &args.common.url,
                args.common.profile.as_deref(),
                &args.output_dir,
                records.len(),
                args.with_members,
            )),
            args.overwrite,
        )?;
    }

    println!(
        "{}",
        access_export_summary_line(
            "team",
            records.len(),
            &args.common.url,
            &teams_path.to_string_lossy(),
            &metadata_path.to_string_lossy(),
            args.dry_run,
        )
    );

    Ok(records.len())
}

pub(crate) fn import_teams_with_request<F>(
    mut request_json: F,
    args: &TeamImportArgs,
) -> Result<usize>
where
    F: FnMut(Method, &str, &[(String, String)], Option<&Value>) -> Result<Option<Value>>,
{
    validate_team_import_dry_run_output(args)?;
    let records = load_team_import_records(&args.input_dir, ACCESS_EXPORT_KIND_TEAMS)?;
    let mut memberships = Vec::with_capacity(records.len());
    let mut resolved_ids = BTreeMap::new();
    for record in &records {
        if record.contains_key("recoveryTarget") && !args.replace_existing && !args.dry_run {
            return Err(message(
                "Use --overwrite with a team backup to verify the original target.",
            ));
        }
        recovery::members::validate_roster(record, "members")?;
        recovery::members::validate_roster(record, "admins")?;
        let members = parse_access_identity_list(record.get("members").unwrap_or(&Value::Null));
        let admins = parse_access_identity_list(record.get("admins").unwrap_or(&Value::Null));
        if members.is_empty() && admins.is_empty() {
            memberships.push(Ok(None));
            continue;
        }
        let users = list_org_users_with_request(recovery::strict_read(&mut request_json))?;
        match resolve_team_memberships_for_bulk(&users, &members, &admins) {
            Ok(resolved) => {
                for member in &resolved.merged {
                    if record.contains_key("recoveryTarget")
                        && record
                            .get("memberUserIds")
                            .and_then(|ids| ids.get(&member.identity))
                            .and_then(Value::as_str)
                            != Some(member.user_id.as_str())
                    {
                        return Err(message("Team backup member ID no longer matches."));
                    }
                    resolved_ids.insert(
                        member.identity.clone(),
                        (member.user_id.clone(), member.email.clone()),
                    );
                }
                memberships.push(Ok(Some(resolved)));
            }
            Err(error) if args.dry_run => memberships.push(Err(error)),
            Err(error) => return Err(error),
        }
    }
    let mut targets = None;
    let mut digest = None;
    let mut org = String::new();
    if args.replace_existing || !args.dry_run {
        org = recovery::current_org(&mut request_json, &args.common)?;
    }
    if args.replace_existing {
        let live = recovery::members::teams(
            &mut recovery::strict_read(&mut request_json),
            args,
            &records,
        )?;
        digest = Some(
            Recovery {
                kind: ACCESS_EXPORT_KIND_TEAMS,
                filename: ACCESS_TEAM_EXPORT_FILENAME,
                scope: "access team",
                url: &crate::access::build_auth_context(&args.common)?.url,
                org: &org,
                source: &args.input_dir,
                destination: args.backup_dir.as_deref(),
                expected: args.if_match.as_deref(),
                preview: args.dry_run,
                json: args.json,
            }
            .prepare(&records, &live, &serde_json::json!(resolved_ids))?,
        );
        targets = Some(live);
    } else if !args.dry_run {
        crate::common::report_import_target(
            "access team",
            &crate::access::build_auth_context(&args.common)?.url,
            &org,
            &format!("create-only input={}", records.len()),
        );
    }
    let mut created = 0usize;
    let mut updated = 0usize;
    let mut skipped = 0usize;
    let mut processed = 0usize;
    let mut dry_run_rows: Vec<Map<String, Value>> = Vec::new();
    let is_dry_run_table_or_json = args.dry_run && (args.table || args.json);

    for (index, (record, membership)) in records.iter().zip(memberships).enumerate() {
        processed += 1;
        let team_name = string_field(record, "name", "");
        if team_name.is_empty() {
            return Err(message(format!(
                "Access team import record {} in {} is missing name.",
                index + 1,
                args.input_dir.display()
            )));
        }

        let resolved_memberships = match membership {
            Ok(resolved) => resolved,
            Err(error) => {
                let detail = error.to_string();
                if is_dry_run_table_or_json {
                    let mut row =
                        build_team_import_dry_run_row(index + 1, &team_name, "blocked", &detail);
                    mark_team_import_row_blocked(&mut row, &detail);
                    dry_run_rows.push(row);
                } else {
                    println!("Blocked team {} import: {}", team_name, detail);
                }
                updated += 1;
                continue;
            }
        };
        let has_membership_payload = resolved_memberships.is_some();
        let target_keys = resolved_memberships
            .as_ref()
            .map(|resolved| resolved.target_keys.clone())
            .unwrap_or_default();

        let existing = if let Some(live) = &targets {
            live[index].clone()
        } else {
            iter_teams_with_request(recovery::strict_read(&mut request_json), Some(&team_name))?
                .into_iter()
                .find(|team| string_field(team, "name", "") == team_name)
        };

        if args.replace_existing && !args.dry_run {
            recovery::ensure_unchanged(
                &org,
                &recovery::current_org(&mut request_json, &args.common)?,
            )?;
            if let Some(resolved) = &resolved_memberships {
                let fresh = resolve_team_memberships_for_bulk(
                    &list_org_users_with_request(recovery::strict_read(&mut request_json))?,
                    &parse_access_identity_list(record.get("members").unwrap_or(&Value::Null)),
                    &parse_access_identity_list(record.get("admins").unwrap_or(&Value::Null)),
                )?;
                recovery::ensure_unchanged(resolved, &fresh)?;
            }
            let current = recovery::members::teams(
                &mut recovery::strict_read(&mut request_json),
                args,
                std::slice::from_ref(record),
            )?;
            recovery::ensure_unchanged(&existing, &current[0])?;
        }

        let existing_team_id = existing.as_ref().and_then(|team| {
            let team_id = scalar_text(team.get("teamId"));
            if team_id.is_empty() {
                let id = scalar_text(team.get("id"));
                if id.is_empty() {
                    None
                } else {
                    Some(id)
                }
            } else {
                Some(team_id)
            }
        });

        if existing_team_id.is_none() {
            if args.dry_run {
                if is_dry_run_table_or_json {
                    let mut row = build_team_import_dry_run_row(
                        index + 1,
                        &team_name,
                        "create",
                        "would create team",
                    );
                    if let Some(resolved) = resolved_memberships.as_ref() {
                        row.insert(
                            "desired".to_string(),
                            Value::Object(Map::from_iter(vec![
                                (
                                    "members".to_string(),
                                    Value::Array(
                                        resolved
                                            .members
                                            .iter()
                                            .cloned()
                                            .map(Value::String)
                                            .collect(),
                                    ),
                                ),
                                (
                                    "admins".to_string(),
                                    Value::Array(
                                        resolved
                                            .admins
                                            .iter()
                                            .cloned()
                                            .map(Value::String)
                                            .collect(),
                                    ),
                                ),
                            ])),
                        );
                    }
                    dry_run_rows.push(row);
                } else {
                    println!("Would create team {}", team_name);
                }
                created += 1;
                continue;
            }

            crate::common::begin_creation("access-team", &org, &format!("row:{}", index + 1))?;
            let created_team = create_team_with_request(
                &mut request_json,
                &Value::Object(Map::from_iter([
                    ("name".to_string(), Value::String(team_name.clone())),
                    (
                        "email".to_string(),
                        Value::String(string_field(record, "email", "")),
                    ),
                ])),
            )?;
            let team_id = {
                let team_id = scalar_text(created_team.get("teamId"));
                if team_id.is_empty() {
                    scalar_text(created_team.get("id"))
                } else {
                    team_id
                }
            };
            if team_id.is_empty() {
                return Err(message(format!(
                    "Team import did not return team id for {}",
                    team_name
                )));
            }

            recovery::created("access-team", &org, &team_id)?;
            if let Some(resolved) = resolved_memberships {
                // Grafana can automatically add the creator as a team admin.
                let existing_ids = list_team_members_with_request(&mut request_json, &team_id)?
                    .iter()
                    .map(user_id_from_record)
                    .collect::<BTreeSet<_>>();
                for member in resolved.merged.iter() {
                    if existing_ids.contains(&member.user_id) {
                        continue;
                    }
                    add_team_member_with_request(&mut request_json, &team_id, &member.user_id)?;
                }

                if !resolved.members.is_empty() || !resolved.admins.is_empty() {
                    let _ = update_team_members_with_request(
                        &mut request_json,
                        &team_id,
                        resolved.members,
                        resolved.admins,
                    )?;
                }
            }

            println!("Created team {}", team_name);
            created += 1;
            continue;
        }

        let team_id = existing_team_id.unwrap();
        if !args.replace_existing {
            skipped += 1;
            if is_dry_run_table_or_json {
                let mut row = build_team_import_dry_run_row(
                    index + 1,
                    &team_name,
                    "skip",
                    "existing and --overwrite was not set.",
                );
                if let Some(team) = existing.as_ref() {
                    attach_team_target(&mut row, team);
                }
                row.insert("status".to_string(), Value::String("skipped".to_string()));
                dry_run_rows.push(row);
            } else {
                println!("Skipped team {} ({})", team_name, index + 1);
            }
            continue;
        }

        let existing_is_provisioned = existing
            .as_ref()
            .and_then(|team| value_bool(team.get("isProvisioned")))
            .unwrap_or(false);

        let mut existing_members = BTreeMap::<String, (String, bool, String)>::new();
        let team = existing.as_ref().expect("matched team");
        let admins = parse_access_identity_list(&team["admins"]);
        for identity in parse_access_identity_list(&team["members"]) {
            let id = scalar_text(team["memberUserIds"].get(&identity));
            let admin = admins.contains(&identity);
            existing_members.insert(normalize_access_identity(&identity), (identity, admin, id));
        }

        let remove_keys: Vec<String> = existing_members
            .keys()
            .filter(|identity| !target_keys.contains(*identity))
            .cloned()
            .collect();
        if !args.dry_run && !remove_keys.is_empty() && !args.yes {
            return Err(message(format!(
                "Team import would remove team memberships for {}. Add --yes to confirm.",
                team_name
            )));
        }

        if existing_is_provisioned && (has_membership_payload || !remove_keys.is_empty()) {
            let detail = "provisioned team memberships cannot be changed";
            if args.dry_run {
                if is_dry_run_table_or_json {
                    let mut row =
                        build_team_import_dry_run_row(index + 1, &team_name, "blocked", detail);
                    mark_team_import_row_blocked(&mut row, detail);
                    if let Some(team) = existing.as_ref() {
                        attach_team_target(&mut row, team);
                    }
                    dry_run_rows.push(row);
                } else {
                    println!("Blocked team {} import: {}", team_name, detail);
                }
                updated += 1;
                continue;
            }
            return Err(message(format!(
                "Team import blocked for {team_name}: {detail}"
            )));
        }

        if !args.dry_run {
            // For existing teams, converge to the exported membership set before
            // sending the admin/member payload split that finalizes role state.
            if let Some(resolved) = resolved_memberships.as_ref() {
                for member in resolved.merged.iter() {
                    let key = normalize_access_identity(&member.email);
                    if existing_members.contains_key(&key) {
                        continue;
                    }
                    add_team_member_with_request(&mut request_json, &team_id, &member.user_id)?;
                    existing_members
                        .insert(key, (member.email.clone(), false, member.user_id.clone()));
                }
            }

            if !remove_keys.is_empty() {
                for key in remove_keys.iter() {
                    if let Some((_, _, user_id)) = existing_members.remove(key.as_str()) {
                        if !user_id.is_empty() {
                            remove_team_member_with_request(&mut request_json, &team_id, &user_id)?;
                        }
                    }
                }
            }

            // Compare the post-add/remove state before replacing member roles.
            // Retained members keep their previous role and new members start as viewers.
            let current =
                list_team_members_with_request(recovery::strict_read(&mut request_json), &team_id)?;
            recovery::ensure_unchanged(existing_members.len(), current.len())?;
            for member in current {
                let identity = normalize_access_identity(&team_member_identity(&member));
                let expected = existing_members
                    .remove(&identity)
                    .map(|(_, admin, id)| (admin, id));
                recovery::ensure_unchanged(
                    expected,
                    Some((team_member_is_admin(&member), user_id_from_record(&member))),
                )?;
            }
            let _ = update_team_members_with_request(
                &mut request_json,
                &team_id,
                resolved_memberships
                    .as_ref()
                    .map(|resolved| resolved.members.clone())
                    .unwrap_or_default(),
                resolved_memberships
                    .as_ref()
                    .map(|resolved| resolved.admins.clone())
                    .unwrap_or_default(),
            )?;
        }

        if args.dry_run {
            if let Some(resolved) = resolved_memberships.as_ref() {
                for member in resolved.merged.iter() {
                    let key = normalize_access_identity(&member.email);
                    if !existing_members.contains_key(&key) {
                        if is_dry_run_table_or_json {
                            let mut row = build_team_import_dry_run_row(
                                index + 1,
                                &team_name,
                                "add-member",
                                &format!(
                                    "would add team member {} as {}",
                                    member.identity, member.email
                                ),
                            );
                            if let Some(team) = existing.as_ref() {
                                attach_team_target(&mut row, team);
                            }
                            dry_run_rows.push(row);
                        } else {
                            println!("Would add team {} member {}", team_name, member.email);
                        }
                    }
                }
            }
            for key in remove_keys.iter() {
                if let Some((identity, _, _)) = existing_members.get(key.as_str()) {
                    if is_dry_run_table_or_json {
                        let mut row = build_team_import_dry_run_row(
                            index + 1,
                            &team_name,
                            "remove-member",
                            &format!("would remove team member {identity}"),
                        );
                        if let Some(team) = existing.as_ref() {
                            attach_team_target(&mut row, team);
                        }
                        dry_run_rows.push(row);
                    } else {
                        println!("Would remove team {} member {}", team_name, identity);
                    }
                }
            }
        }

        updated += 1;
        if is_dry_run_table_or_json {
            let mut row = build_team_import_dry_run_row(
                index + 1,
                &team_name,
                "updated",
                "would update team",
            );
            if let Some(team) = existing.as_ref() {
                attach_team_target(&mut row, team);
            }
            dry_run_rows.push(row);
        } else {
            println!("Updated team {}", team_name);
        }
    }

    if args.dry_run && is_dry_run_table_or_json {
        if args.json {
            print!(
                "{}",
                render_json_value(&recovery::preview(
                    build_team_import_dry_run_document(
                        &dry_run_rows,
                        processed,
                        created,
                        updated,
                        skipped,
                        &args.input_dir,
                    ),
                    digest
                ))?
            );
            return Ok(0);
        }
        if args.table {
            for line in format_table(
                &["INDEX", "IDENTITY", "ACTION", "STATUS", "DETAIL"],
                &build_team_import_dry_run_rows(&dry_run_rows),
            ) {
                println!("{line}");
            }
        }
    }

    println!(
        "{}",
        access_import_summary_line(
            "team",
            processed,
            created,
            updated,
            skipped,
            &args.input_dir.to_string_lossy(),
        )
    );
    Ok(processed)
}
