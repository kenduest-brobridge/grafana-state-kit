//! Read only the identities and memberships that an overwrite can affect.

use crate::access::render::{normalize_org_role, scalar_text, value_bool};
use crate::access::team_import_export_diff::parse_access_identity_list;
use crate::access::team_runtime::{
    checked_team_id, iter_teams_with_request, list_team_members_with_request,
    normalize_access_identity, team_matcher, team_member_identity, team_member_is_admin,
    user_id_from_record,
};
use crate::access::user::{
    get_user_with_request, list_user_teams_with_request, query_global_users, query_org_users,
};
use crate::access::{Scope, TeamImportArgs, UserImportArgs, DEFAULT_PAGE_SIZE};
use crate::common::{message, string_field, Result};
use reqwest::Method;
use serde_json::{json, Map, Value};
use std::collections::BTreeSet;

type Record = Map<String, Value>;

pub(in crate::access) fn confirm_removal(
    kind: &str,
    identity: &str,
    dry_run: bool,
    yes: bool,
) -> Result<()> {
    if !dry_run && !yes {
        return Err(message(format!(
            "{kind} import would remove team memberships for {identity}. Add --yes to confirm."
        )));
    }
    Ok(())
}

pub(in crate::access) fn validate_roster(record: &Record, key: &str) -> Result<()> {
    if let Some(value) = record.get(key) {
        if !value.as_array().is_some_and(|items| {
            items
                .iter()
                .all(|item| item.as_str().is_some_and(|s| !s.trim().is_empty()))
        }) {
            return Err(message(format!(
                "Access import {key} must be an array of nonempty identities."
            )));
        }
    }
    Ok(())
}

pub(in crate::access) fn org_identity_matches(user: &Record, identity: &str) -> bool {
    ["login", "email", "userId", "id"]
        .iter()
        .any(|key| scalar_text(user.get(*key)) == identity)
}

pub(in crate::access) fn profile_name(desired: &Record, current: &str) -> String {
    if desired.contains_key("recoveryTarget")
        && desired.get("name").and_then(Value::as_str) == Some("")
    {
        return String::new();
    }
    string_field(desired, "name", current)
}

fn identities(record: &Record, key: &str) -> Vec<String> {
    parse_access_identity_list(record.get(key).unwrap_or(&Value::Null))
}

fn unique<'a>(mut matches: impl Iterator<Item = &'a Record>) -> Result<Option<&'a Record>> {
    let first = matches.next();
    if matches.next().is_some() {
        return Err(message(
            "Ambiguous access target. Check the import identities.",
        ));
    }
    Ok(first)
}

fn selected_fields(record: &Record, keys: &[&str]) -> Record {
    record
        .iter()
        .filter(|(key, value)| {
            keys.contains(&key.as_str()) && !value.is_object() && !value.is_array()
        })
        .map(|(key, value)| (key.clone(), value.clone()))
        .collect()
}

fn admin_flag(user: &Record) -> Option<bool> {
    ["isGrafanaAdmin", "isAdmin", "grafanaAdmin"]
        .iter()
        .find_map(|key| value_bool(user.get(*key)))
}

fn check_external_user(
    scope: &Scope,
    identity: &str,
    desired: &Record,
    live: &Record,
) -> Result<()> {
    let blocked = |reason: &str| message(format!("User import blocked for {identity}: {reason}"));
    if value_bool(live.get("isExternal")) == Some(true)
        && ["login", "email", "name"].iter().any(|field| {
            let current = string_field(live, field, "");
            if *field == "name" {
                profile_name(desired, &current) != current
            } else {
                string_field(desired, field, &current) != current
            }
        })
    {
        return Err(blocked(
            "external user profile cannot be updated through Grafana user API",
        ));
    }
    let role = normalize_org_role(desired.get("orgRole"));
    let global = normalize_org_role(live.get("orgRole"));
    let current = if *scope == Scope::Global && !global.is_empty() {
        global
    } else {
        normalize_org_role(live.get("role"))
    };
    if value_bool(live.get("isExternallySynced")) == Some(true)
        && !role.is_empty()
        && role != current
    {
        return Err(blocked(
            "externally synced user orgRole cannot be updated through Grafana org user API",
        ));
    }
    let admin = value_bool(desired.get("grafanaAdmin"));
    if value_bool(live.get("isGrafanaAdminExternallySynced")) == Some(true)
        && admin.is_some()
        && admin
            != value_bool(live.get("isGrafanaAdmin")).or_else(|| value_bool(live.get("isAdmin")))
    {
        return Err(blocked(
            "externally synced grafanaAdmin cannot be updated through Grafana permissions API",
        ));
    }
    Ok(())
}

pub(in crate::access) fn users<F>(
    request: &mut F,
    args: &UserImportArgs,
    records: &[Record],
) -> Result<Vec<Option<Record>>>
where
    F: FnMut(Method, &str, &[(String, String)], Option<&Value>) -> Result<Option<Value>>,
{
    user_snapshots(request, args, records, None)
}

pub(in crate::access) fn recheck_user<F>(
    request: &mut F,
    args: &UserImportArgs,
    record: &Record,
    expected: Option<&Record>,
) -> Result<()>
where
    F: FnMut(Method, &str, &[(String, String)], Option<&Value>) -> Result<Option<Value>>,
{
    let login = string_field(record, "login", "");
    let email = string_field(record, "email", "");
    let identity = if login.is_empty() { &email } else { &login };
    // Creates, renames and numeric org identities need the full matching rules.
    let query = match (&args.scope, expected) {
        (Scope::Org, Some(_)) if !identity.bytes().all(|b| b.is_ascii_digit()) => {
            Some(identity.as_str())
        }
        (Scope::Global, Some(user))
            if (login.is_empty() || string_field(user, "login", "") == login)
                && (email.is_empty() || string_field(user, "email", "") == email) =>
        {
            // Grafana searches login and email by substring. Check both when
            // the login query cannot also find every exact email match.
            if !login.is_empty() && !email.is_empty() && !email.contains(&login) {
                let rows = query_global_users(&mut *request, DEFAULT_PAGE_SIZE, Some(&email))?;
                let matched = unique(
                    rows.iter()
                        .filter(|row| string_field(row, "email", "") == email),
                )?;
                super::ensure_unchanged(
                    Some(user_id_from_record(user)),
                    matched.map(user_id_from_record),
                )?;
            }
            Some(identity.as_str())
        }
        _ => None,
    };
    let current = user_snapshots(request, args, std::slice::from_ref(record), query)?;
    super::ensure_unchanged(expected, current[0].as_ref())
}

fn user_snapshots<F>(
    request: &mut F,
    args: &UserImportArgs,
    records: &[Record],
    query: Option<&str>,
) -> Result<Vec<Option<Record>>>
where
    F: FnMut(Method, &str, &[(String, String)], Option<&Value>) -> Result<Option<Value>>,
{
    if records.is_empty() {
        return Ok(Vec::new());
    }
    let inventory = match args.scope {
        Scope::Org => query_org_users(&mut *request, query)?,
        Scope::Global => query_global_users(&mut *request, DEFAULT_PAGE_SIZE, query)?,
    };
    let mut org_users = None;
    let mut snapshots = Vec::with_capacity(records.len());
    for (index, record) in records.iter().enumerate() {
        if args.replace_existing && args.scope == Scope::Org {
            validate_roster(record, "teams")?;
        }
        let login = string_field(record, "login", "");
        let email = string_field(record, "email", "");
        let identity = if login.is_empty() { &email } else { &login };
        if identity.is_empty() {
            return Err(message(format!(
                "Access user import record {} in {} lacks login or email.",
                index + 1,
                args.input_dir.display()
            )));
        }
        let matched = unique(inventory.iter().filter(|user| match args.scope {
            Scope::Global => {
                (!login.is_empty() && string_field(user, "login", "") == login)
                    || (!email.is_empty() && string_field(user, "email", "") == email)
            }
            Scope::Org => org_identity_matches(user, identity),
        }))?;
        let Some(user) = matched else {
            if args.replace_existing && !args.dry_run {
                if args.scope == Scope::Org {
                    return Err(message(format!(
                        "User import cannot create missing org users by login/email: {identity}"
                    )));
                }
                if string_field(record, "password", "").is_empty() {
                    return Err(message(format!(
                        "Missing password for new user import entry {}: {identity}",
                        index + 1
                    )));
                }
            }
            snapshots.push(None);
            continue;
        };
        let id = user_id_from_record(user);
        if id.is_empty() {
            return Err(message(format!(
                "User import record {} resolved without id: {}",
                index + 1,
                identity
            )));
        }
        let mut snapshot = selected_fields(
            user,
            &[
                "id",
                "userId",
                "uid",
                "login",
                "email",
                "name",
                "role",
                "orgRole",
                "isGrafanaAdmin",
                "isAdmin",
                "isExternal",
                "isExternallySynced",
                "isGrafanaAdminExternallySynced",
                "isProvisioned",
            ],
        );
        let mut role = normalize_org_role(user.get("orgRole"));
        if role.is_empty() || args.scope == Scope::Org {
            role = normalize_org_role(user.get("role"));
        }
        if args.replace_existing
            && role.is_empty()
            && !normalize_org_role(record.get("orgRole")).is_empty()
        {
            if args.scope == Scope::Global {
                let rows = match &org_users {
                    Some(rows) => rows,
                    None => org_users.insert(query_org_users(&mut *request, query)?),
                };
                if let Some(member) = unique(rows.iter().filter(|r| user_id_from_record(r) == id))?
                {
                    role = normalize_org_role(member.get("role"));
                    if value_bool(member.get("isExternallySynced")) == Some(true) {
                        snapshot.insert("isExternallySynced".into(), Value::Bool(true));
                    }
                }
            }
            if role.is_empty() {
                return Err(message(
                    "Cannot back up the current organization role for this user.",
                ));
            }
        }
        if !role.is_empty() {
            snapshot.insert("orgRole".into(), Value::String(role));
        }
        let mut admin = admin_flag(user);
        if args.replace_existing
            && admin.is_none()
            && value_bool(record.get("grafanaAdmin")).is_some()
        {
            let detail = get_user_with_request(&mut *request, &id)?;
            admin = admin_flag(&detail);
            if admin.is_none() || user_id_from_record(&detail) != id {
                return Err(message(
                    "Cannot back up the current Grafana admin status for this user.",
                ));
            }
            if value_bool(detail.get("isGrafanaAdminExternallySynced")) == Some(true) {
                snapshot.insert("isGrafanaAdminExternallySynced".into(), Value::Bool(true));
            }
        }
        if let Some(admin) = admin {
            snapshot.insert("isGrafanaAdmin".into(), Value::Bool(admin));
            snapshot.insert("grafanaAdmin".into(), Value::Bool(admin));
        }
        let desired = identities(record, "teams");
        let restore = record
            .get("restoreTeamMemberships")
            .and_then(Value::as_bool)
            == Some(true);
        if args.replace_existing && args.scope == Scope::Org && (!desired.is_empty() || restore) {
            let mut teams = BTreeSet::new();
            let mut team_ids = Record::new();
            let mut seen_names = BTreeSet::new();
            let mut seen_ids = BTreeSet::new();
            for team in list_user_teams_with_request(&mut *request, &id)? {
                let name = string_field(&team, "name", "");
                if name.trim().is_empty() {
                    return Err(message("Cannot back up an unnamed user team."));
                }
                let team_id = checked_team_id(&team)?;
                if !seen_names.insert(normalize_access_identity(&name))
                    || !seen_ids.insert(team_id.clone())
                {
                    return Err(message("Ambiguous team membership name or ID."));
                }
                team_ids.insert(name.clone(), Value::String(team_id));
                teams.insert(name);
            }
            snapshot.insert("teams".into(), json!(teams));
            snapshot.insert("teamIds".into(), Value::Object(team_ids));
            snapshot.insert("restoreTeamMemberships".into(), Value::Bool(true));
        }
        if args.replace_existing && !args.dry_run {
            check_external_user(&args.scope, identity, record, &snapshot)?;
        }
        snapshots.push(Some(snapshot));
    }
    Ok(snapshots)
}

pub(in crate::access) fn teams<F>(
    request: &mut F,
    args: &TeamImportArgs,
    records: &[Record],
) -> Result<Vec<Option<Record>>>
where
    F: FnMut(Method, &str, &[(String, String)], Option<&Value>) -> Result<Option<Value>>,
{
    let mut snapshots = Vec::with_capacity(records.len());
    let inventory = iter_teams_with_request(&mut *request, None)?;
    let lookup = team_matcher(&inventory, records.len());
    for (index, record) in records.iter().enumerate() {
        let name = string_field(record, "name", "");
        if name.is_empty() {
            return Err(message(format!(
                "Access team import record {} in {} is missing name.",
                index + 1,
                args.input_dir.display()
            )));
        }
        let Some(team) = lookup(&name)? else {
            snapshots.push(None);
            continue;
        };
        let id = checked_team_id(team)?;
        if record.contains_key("recoveryTarget")
            && (checked_team_id(record)? != id
                || record.contains_key("uid") && record.get("uid") != team.get("uid"))
        {
            return Err(message("Access team backup target changed."));
        }
        let mut snapshot = selected_fields(
            team,
            &[
                "id",
                "teamId",
                "uid",
                "name",
                "email",
                "memberCount",
                "isProvisioned",
            ],
        );
        let mut members = BTreeSet::new();
        let mut admins = BTreeSet::new();
        let mut member_ids = Record::new();
        let mut member_keys = BTreeSet::new();
        for member in list_team_members_with_request(&mut *request, &id)? {
            let identity = team_member_identity(&member);
            if identity.trim().is_empty() {
                return Err(message(
                    "Cannot back up a team member without an email or login.",
                ));
            }
            if !member_keys.insert(normalize_access_identity(&identity)) {
                return Err(message(format!(
                    "Ambiguous team member identity in team {id}."
                )));
            }
            if team_member_is_admin(&member) {
                admins.insert(identity.clone());
            }
            let user_id = user_id_from_record(&member);
            if user_id.is_empty() {
                return Err(message("Cannot back up a team member without a user ID."));
            }
            member_ids.insert(identity.clone(), Value::String(user_id));
            members.insert(identity);
        }
        snapshot.insert("members".into(), json!(members));
        snapshot.insert("admins".into(), json!(admins));
        snapshot.insert("memberUserIds".into(), Value::Object(member_ids));
        snapshots.push(Some(snapshot));
    }
    Ok(snapshots)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::access::{parse_cli_from, AccessCommand, TeamCommand, UserCommand};

    fn import(kind: &str) -> AccessCommand {
        parse_cli_from([
            "grafana-util access",
            kind,
            "import",
            "--input-dir",
            "snapshot",
            "--overwrite",
            "--yes",
        ])
        .command
    }

    fn record(value: Value) -> Record {
        value.as_object().unwrap().clone()
    }

    #[test]
    fn rechecks_limit_reads_to_the_reviewed_identity_and_detect_drift() {
        let AccessCommand::User {
            command: UserCommand::Import(mut args),
        } = import("user")
        else {
            unreachable!()
        };
        args.scope = Scope::Global;
        let desired = record(json!({"login":"alice","email":"alice@example.invalid"}));
        let expected =
            record(json!({"id":7,"login":"alice","email":"alice@example.invalid","name":"Alice"}));
        let mut reads = 0;
        for name in ["Alice", "changed"] {
            let result = recheck_user(
                &mut |method, path, params, _| {
                    assert_eq!(method, Method::GET);
                    assert_eq!(path, "/api/users");
                    assert!(params
                        .iter()
                        .any(|(key, value)| key == "query" && value == "alice"));
                    reads += 1;
                    Ok(Some(
                        json!([{"id":7,"login":"alice","email":"alice@example.invalid","name":name}]),
                    ))
                },
                &args,
                &desired,
                Some(&expected),
            );
            assert_eq!(result.is_ok(), name == "Alice");
        }
        assert_eq!(reads, 2);
    }

    #[test]
    fn rechecks_never_ignore_an_independent_email_collision() {
        let AccessCommand::User {
            command: UserCommand::Import(mut args),
        } = import("user")
        else {
            unreachable!()
        };
        args.scope = Scope::Global;
        let desired = record(json!({"login":"alice","email":"team@example.invalid"}));
        let expected = record(json!({"id":7,"login":"alice","email":"team@example.invalid"}));
        let error = recheck_user(
            &mut |_, _, params, _| {
                let q = params.iter().find(|(key, _)| key == "query").unwrap();
                Ok(Some(if q.1 == "team@example.invalid" {
                    json!([expected, {"id":9,"login":"other","email":"team@example.invalid"}])
                } else {
                    json!([expected])
                }))
            },
            &args,
            &desired,
            Some(&expected),
        )
        .unwrap_err();
        assert!(error.to_string().contains("Ambiguous"));
    }

    #[test]
    fn team_import_rejects_invalid_rosters_and_propagates_preview_read_errors() {
        let AccessCommand::Team {
            command: TeamCommand::Import(mut args),
        } = import("team")
        else {
            unreachable!()
        };
        let root = tempfile::tempdir().unwrap();
        args.input_dir = root.path().to_owned();
        let path = root.path().join("teams.json");
        for bad in [json!("alice"), json!(["alice", null]), json!([" "])] {
            std::fs::write(&path, json!([{"name":"Ops","admins":bad}]).to_string()).unwrap();
            let error = crate::access::team::import_teams_with_request(
                |_, path, _, _| panic!("unexpected request {path}"),
                &args,
            )
            .unwrap_err();
            assert!(error.to_string().contains("admins"));
        }
        args.dry_run = true;
        std::fs::write(&path, r#"[{"name":"Ops","members":["alice"]}]"#).unwrap();
        let error = crate::access::team::import_teams_with_request(
            |_, path, _, _| {
                assert_eq!(path, "/api/org/users");
                Err(crate::common::api_response(403, path, ""))
            },
            &args,
        )
        .unwrap_err();
        assert!(error.to_string().contains("403"));
    }

    #[test]
    fn user_backup_restores_explicit_empty_name_only_on_recovery() {
        let AccessCommand::User {
            command: UserCommand::Import(mut args),
        } = import("user")
        else {
            unreachable!()
        };
        let root = tempfile::tempdir().unwrap();
        args.common.url = "https://grafana.invalid".into();
        args.common.api_token = Some("fixture".into());
        args.input_dir = root.path().join("source");
        std::fs::create_dir(&args.input_dir).unwrap();
        let mut name = String::new();
        for (index, expected) in ["Alice", "Alice", ""].iter().enumerate() {
            if index < 2 {
                let desired = if index == 0 { "Alice" } else { "" };
                std::fs::write(
                    args.input_dir.join("users.json"),
                    json!([{"login":"alice","name":desired}]).to_string(),
                )
                .unwrap();
            } else {
                args.input_dir = root.path().join("backup0");
            }
            args.backup_dir = Some(root.path().join(format!("backup{index}")));
            crate::access::user::import_users_with_request(
                |method, path, _, body| match (method, path) {
                    (Method::GET, "/api/org") => Ok(Some(json!({"id":1}))),
                    (Method::GET, "/api/org/users") => {
                        Ok(Some(json!([{"userId":7,"login":"alice","name":name}])))
                    }
                    (Method::PUT, "/api/users/7") => {
                        name = body.unwrap()["name"].as_str().unwrap().into();
                        Ok(Some(json!({})))
                    }
                    _ => panic!("unexpected request {path}"),
                },
                &args,
            )
            .unwrap();
            assert_eq!(name, *expected);
        }
    }

    #[test]
    fn user_snapshot_preserves_positions_roles_and_explicit_empty_membership() {
        let AccessCommand::User {
            command: UserCommand::Import(mut args),
        } = import("user")
        else {
            unreachable!()
        };
        args.dry_run = true;
        let snapshots = users(
            &mut |method, path, _, _| {
                assert_eq!(method, Method::GET);
                match path {
                    "/api/org/users" => Ok(Some(json!([{
                        "userId": 7, "login": "alice", "role": "Viewer",
                        "isGrafanaAdmin": false, "password": "omitted"
                    }]))),
                    "/api/users/7/teams" => Ok(Some(json!([]))),
                    _ => panic!("unexpected request {path}"),
                }
            },
            &args,
            &[
                record(json!({"login": "missing"})),
                record(json!({"login": "alice", "teams": ["ops"]})),
            ],
        )
        .unwrap();
        assert!(snapshots[0].is_none());
        let alice = snapshots[1].as_ref().unwrap();
        assert_eq!(alice["userId"], 7);
        assert_eq!(alice["orgRole"], "Viewer");
        assert_eq!(alice["grafanaAdmin"], false);
        assert_eq!(alice["teams"], json!([]));
        assert_eq!(alice["restoreTeamMemberships"], true);
        assert!(!alice.contains_key("password"));
    }

    #[test]
    fn access_recovery_resolves_hidden_role_and_admin_only_for_requested_changes() {
        let AccessCommand::User {
            command: UserCommand::Import(mut args),
        } = import("user")
        else {
            unreachable!()
        };
        args.scope = Scope::Global;
        let desired = [record(
            json!({"login":"alice", "orgRole":"Editor", "grafanaAdmin":true}),
        )];
        let snapshot = users(
            &mut |_, path, _, _| match path {
                "/api/users" => Ok(Some(json!([{"id":7,"login":"alice"}]))),
                "/api/org/users" => Ok(Some(json!([{"userId":7,"role":"Viewer"}]))),
                "/api/users/7" => Ok(Some(json!({"id":7,"isGrafanaAdmin":false}))),
                _ => panic!("unexpected request {path}"),
            },
            &args,
            &desired,
        )
        .unwrap();
        let user = snapshot[0].as_ref().unwrap();
        assert_eq!(user["orgRole"], "Viewer");
        assert_eq!(user["grafanaAdmin"], false);
        let error = users(
            &mut |_, path, _, _| match path {
                "/api/users" => Ok(Some(json!([{"id":7,"login":"alice", "role":"Viewer"}]))),
                "/api/users/7" => Ok(Some(json!({"id":8,"isGrafanaAdmin":false}))),
                _ => panic!("unexpected request {path}"),
            },
            &args,
            &desired,
        )
        .unwrap_err();
        assert!(error.to_string().contains("admin status"));
    }

    #[test]
    fn user_snapshot_blocks_only_changed_externally_managed_fields() {
        let live = record(json!({
            "isExternal":true, "isExternallySynced":true,
            "isGrafanaAdminExternallySynced":true,
            "name":"Alice", "role":"Editor", "isAdmin":false
        }));
        let unchanged = record(json!({"name":"Alice","orgRole":"editor","grafanaAdmin":"false"}));
        check_external_user(&Scope::Org, "alice", &unchanged, &live).unwrap();
        for changed in [
            json!({"name":"Bob"}),
            json!({"orgRole":"Admin"}),
            json!({"grafanaAdmin":true}),
        ] {
            assert!(check_external_user(&Scope::Org, "alice", &record(changed), &live).is_err());
        }
    }

    #[test]
    fn user_snapshot_rejects_conflicting_global_identities_and_failed_reads() {
        let AccessCommand::User {
            command: UserCommand::Import(mut args),
        } = import("user")
        else {
            unreachable!()
        };
        args.scope = Scope::Global;
        let records = [record(
            json!({"login": "alice", "email": "bob@example.org"}),
        )];
        let error = users(
            &mut |_, path, _, _| {
                assert_eq!(path, "/api/users");
                Ok(Some(json!([
                    {"id": 1, "login": "alice"},
                    {"id": 2, "login": "bob", "email": "bob@example.org"}
                ])))
            },
            &args,
            &records,
        )
        .unwrap_err();
        assert!(error.to_string().contains("Ambiguous"));
        let error = users(
            &mut |_, path, _, _| Err(crate::common::api_response(403, path, "")),
            &args,
            &records,
        )
        .unwrap_err();
        assert!(error.to_string().contains("403"));
        for (scope, reason) in [
            (Scope::Global, "Missing password"),
            (Scope::Org, "cannot create missing org users"),
        ] {
            args.scope = scope;
            let error = users(&mut |_, _, _, _| Ok(Some(json!([]))), &args, &records).unwrap_err();
            assert!(error.to_string().contains(reason));
        }
    }

    #[test]
    fn team_batch_matches_single_lookup_for_name_and_id_collisions() {
        let inventory = [
            record(json!({"id":1,"teamId":"1","name":"Ops"})),
            record(json!({"id":2,"name":"QA"})),
            record(json!({"id":3,"name":" qa "})),
            record(json!({"id":4,"name":"Dev"})),
            record(json!({"id":5,"teamId":"4"})),
        ];
        let lookup = team_matcher(&inventory, 3);
        for name in ["Ops", "ops", "QA", "Dev", "Missing", ""] {
            let single = crate::access::team_runtime::match_team(&inventory, name);
            assert_eq!(
                lookup(name).map_err(|error| error.to_string()),
                single.map_err(|error| error.to_string()),
                "{name}"
            );
        }
    }

    #[test]
    fn team_recovery_checks_both_id_and_uid_before_roster_reads() {
        let AccessCommand::Team {
            command: TeamCommand::Import(args),
        } = import("team")
        else {
            unreachable!()
        };
        let records = [record(json!({
            "name":"Ops", "id":3, "uid":"target", "recoveryTarget":"backup"
        }))];
        for (id, uid) in [(4, "target"), (3, "Target")] {
            let error = teams(
                &mut |method, path, _, _| {
                    assert_eq!(method, Method::GET);
                    assert_eq!(path, "/api/teams/search");
                    Ok(Some(json!({"teams":[{"id":id,"uid":uid,"name":"Ops"}]})))
                },
                &args,
                &records,
            )
            .unwrap_err();
            assert!(error.to_string().contains("target changed"));
        }
    }

    #[test]
    fn team_snapshot_rejects_duplicate_member_identities() {
        let AccessCommand::Team {
            command: TeamCommand::Import(args),
        } = import("team")
        else {
            unreachable!()
        };
        for duplicate in ["bob", " BOB "] {
            let error = teams(
                &mut |method, path, _, _| {
                    assert_eq!(method, Method::GET);
                    match path {
                        "/api/teams/search" => Ok(Some(json!({"teams":[{"id":3,"name":"ops"}]}))),
                        "/api/teams/3/members" => Ok(Some(json!([
                            {"userId":8, "login":"bob", "permission":4},
                            {"userId":9, "login":duplicate, "permission":0}
                        ]))),
                        _ => panic!("unexpected request {path}"),
                    }
                },
                &args,
                &[record(json!({"name":"ops","members":[]}))],
            )
            .unwrap_err();
            assert!(error.to_string().contains("Ambiguous team member identity"));
        }
    }

    #[test]
    fn team_snapshot_includes_admins_and_member_ids() {
        let AccessCommand::Team {
            command: TeamCommand::Import(args),
        } = import("team")
        else {
            unreachable!()
        };
        let records = [record(json!({"name":"ops", "members":[]}))];
        let mut request =
            |method: Method, path: &str, _: &[(String, String)], _: Option<&Value>| {
                assert_eq!(method, Method::GET);
                match path {
                    "/api/teams/search" => Ok(Some(json!({"teams":[{"id":3,"name":"ops"}]}))),
                    "/api/teams/3/members" => Ok(Some(json!([
                        {"userId":8, "email":"a@example.org", "permission":4},
                        {"userId":9, "login":"bob", "permission":0}
                    ]))),
                    _ => panic!("unexpected request {path}"),
                }
            };
        let snapshots = teams(&mut request, &args, &records).unwrap();
        let ops = snapshots[0].as_ref().unwrap();
        assert_eq!(ops["members"], json!(["a@example.org", "bob"]));
        assert_eq!(ops["admins"], json!(["a@example.org"]));
        assert_eq!(ops["memberUserIds"]["a@example.org"], "8");
    }
}
