//! User import workflow helpers.
//!
//! Maintainer notes:
//! - Global import may create missing users, but org-scoped import cannot invent
//!   new org users by login/email; it only reconciles users Grafana can already
//!   resolve in that org.
//! - Team membership removals are destructive and stay behind `--yes`, even when
//!   other profile or role updates in the same record are non-destructive.

use reqwest::Method;
use serde_json::{Map, Value};
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use crate::access::recovery::{self, Recovery};
use crate::access::render::{
    access_import_summary_line, bool_label, format_table, map_get_text, normalize_org_role,
    scalar_text, value_bool,
};
use crate::access::team_runtime::{
    checked_team_id, iter_teams_with_request, lookup_team_by_name, match_team,
};
use crate::common::{
    load_json_object_file, message, render_json_value, string_field, value_as_object, Result,
};

use super::super::{
    build_access_import_dry_run_row, build_access_import_dry_run_rows, build_auth_context,
    build_user_import_dry_run_document, create_user_with_request, normalize_access_identity,
    parse_access_identity_list, request_object, update_user_org_role_with_request,
    update_user_permissions_with_request, update_user_with_request, user_id_json_value,
    validate_user_import_dry_run_output, Scope, UserImportArgs, ACCESS_EXPORT_KIND_USERS,
    ACCESS_EXPORT_METADATA_FILENAME, ACCESS_EXPORT_VERSION, ACCESS_USER_EXPORT_FILENAME,
};

pub(crate) fn load_access_import_records(
    input_dir: &Path,
    expected_kind: &str,
) -> Result<Vec<Map<String, Value>>> {
    let path = input_dir.join(ACCESS_USER_EXPORT_FILENAME);
    if !path.is_file() {
        return Err(message(format!(
            "Access import file not found: {}",
            path.display()
        )));
    }

    // Accept the legacy bare-array export shape, but prefer the bundled object
    // so kind/version checks can stop incompatible imports early.
    let raw = fs::read_to_string(&path)?;
    let payload: Value = serde_json::from_str(&raw)?;
    let records = match payload {
        Value::Array(values) => values,
        Value::Object(object) => {
            if let Some(kind) = object.get("kind").and_then(Value::as_str) {
                if kind != expected_kind {
                    return Err(message(format!(
                        "Access import kind mismatch in {}: expected {}, got {}",
                        path.display(),
                        expected_kind,
                        kind
                    )));
                }
            }
            if let Some(version) = object.get("version").and_then(Value::as_i64) {
                if version > ACCESS_EXPORT_VERSION {
                    return Err(message(format!(
                        "Unsupported access import version {} in {}. Supported <= {}.",
                        version,
                        path.display(),
                        ACCESS_EXPORT_VERSION
                    )));
                }
            }
            object
                .get("records")
                .cloned()
                .ok_or_else(|| {
                    message(format!(
                        "Access import bundle is missing records list: {}",
                        path.display()
                    ))
                })?
                .as_array()
                .ok_or_else(|| {
                    message(format!(
                        "Access import records must be a list in {}",
                        path.display()
                    ))
                })?
                .to_vec()
        }
        _ => {
            return Err(message(format!(
                "Unsupported access import payload in {}",
                path.display()
            )))
        }
    };

    let metadata_path = input_dir.join(ACCESS_EXPORT_METADATA_FILENAME);
    if metadata_path.is_file() {
        let _metadata = load_json_object_file(&metadata_path, "Access import metadata")?;
    }

    let mut normalized = Vec::new();
    for value in records {
        normalized.push(
            value_as_object(
                &value,
                &format!("Access import entry in {}", path.display()),
            )?
            .clone(),
        );
    }
    Ok(normalized)
}

fn add_team_member_for_user_with_request<F>(
    mut request_json: F,
    team_id: &str,
    user_id: &str,
) -> Result<()>
where
    F: FnMut(Method, &str, &[(String, String)], Option<&Value>) -> Result<Option<Value>>,
{
    let _ = request_object(
        &mut request_json,
        Method::POST,
        &format!("/api/teams/{team_id}/members"),
        &[],
        Some(&Value::Object(Map::from_iter(vec![(
            "userId".to_string(),
            user_id_json_value(user_id),
        )]))),
        &format!("Unexpected team-member add response for team {team_id} user {user_id}"),
    )?;
    Ok(())
}

fn remove_team_member_for_user_with_request<F>(
    mut request_json: F,
    team_id: &str,
    user_id: &str,
) -> Result<()>
where
    F: FnMut(Method, &str, &[(String, String)], Option<&Value>) -> Result<Option<Value>>,
{
    let _ = request_object(
        &mut request_json,
        Method::DELETE,
        &format!("/api/teams/{team_id}/members/{user_id}"),
        &[],
        None,
        &format!("Unexpected team-member remove response for team {team_id} user {user_id}"),
    )?;
    Ok(())
}

fn mark_user_import_row_blocked(row: &mut Map<String, Value>, blocker: &str) {
    row.insert("status".to_string(), Value::String("blocked".to_string()));
    row.insert("blocked".to_string(), Value::Bool(true));
    row.insert(
        "blockers".to_string(),
        Value::Array(vec![Value::String(blocker.to_string())]),
    );
}

fn attach_user_target(row: &mut Map<String, Value>, user: &Map<String, Value>) {
    let mut target = Map::new();
    for (source, dest) in [
        ("id", "targetId"),
        ("userId", "targetId"),
        ("uid", "targetUid"),
        ("login", "login"),
        ("email", "email"),
    ] {
        let value = scalar_text(user.get(source));
        if !value.is_empty() && !target.contains_key(dest) {
            target.insert(dest.to_string(), Value::String(value));
        }
    }
    for key in [
        "isExternal",
        "isExternallySynced",
        "isGrafanaAdminExternallySynced",
        "isProvisioned",
    ] {
        if let Some(value) = value_bool(user.get(key)) {
            target.insert(key.to_string(), Value::Bool(value));
        }
    }
    if let Some(Value::Array(labels)) = user.get("authLabels") {
        target.insert("authLabels".to_string(), Value::Array(labels.clone()));
    }
    if !target.is_empty() {
        row.insert("target".to_string(), Value::Object(target));
    }
}

type Record = Map<String, Value>;
type TeamIds = std::collections::BTreeMap<String, String>;

enum Change {
    Profile(Record),
    Role(String),
    Admin(bool),
    AddTeam(String, String),
    RemoveTeam(String, String),
}

impl Change {
    fn blocker(&self, existing: &Record) -> Option<&'static str> {
        let (field, reason) = match self {
            Self::Profile(_) => (
                "isExternal",
                "external user profile cannot be updated through Grafana user API",
            ),
            Self::Role(_) => (
                "isExternallySynced",
                "externally synced user orgRole cannot be updated through Grafana org user API",
            ),
            Self::Admin(_) => (
                "isGrafanaAdminExternallySynced",
                "externally synced grafanaAdmin cannot be updated through Grafana permissions API",
            ),
            Self::AddTeam(..) | Self::RemoveTeam(..) => return None,
        };
        (value_bool(existing.get(field)) == Some(true)).then_some(reason)
    }
}

enum Action {
    Skip,
    Create { role: String, admin: Option<bool> },
    Update { id: String, changes: Vec<Change> },
}

struct UserPlan<'a> {
    index: usize,
    identity: String,
    record: &'a Record,
    existing: Option<&'a Record>,
    action: Action,
}

fn plan_user<'a>(
    args: &UserImportArgs,
    index: usize,
    record: &'a Record,
    existing: Option<&'a Record>,
    teams: &TeamIds,
) -> Result<UserPlan<'a>> {
    let login = string_field(record, "login", "");
    let email = string_field(record, "email", "");
    let identity = if login.is_empty() {
        email.clone()
    } else {
        login.clone()
    };
    let mut plan = UserPlan {
        index,
        identity,
        record,
        existing,
        action: Action::Skip,
    };
    if !args.replace_existing {
        return Ok(plan);
    }
    let role = normalize_org_role(record.get("orgRole"));
    let admin = value_bool(record.get("grafanaAdmin"));
    let Some(user) = existing else {
        if args.scope == Scope::Org {
            return Err(message(format!(
                "User import cannot create missing org users by login/email: {}",
                plan.identity
            )));
        }
        if string_field(record, "password", "").is_empty() {
            return Err(message(format!(
                "Missing password for new user import entry {index}: {}",
                plan.identity
            )));
        }
        plan.action = Action::Create { role, admin };
        return Ok(plan);
    };

    let mut changes = Vec::new();
    let current_login = string_field(user, "login", "");
    let current_email = string_field(user, "email", "");
    let current_name = string_field(user, "name", "");
    let login = if login.is_empty() {
        current_login.clone()
    } else {
        login
    };
    let email = if email.is_empty() {
        current_email.clone()
    } else {
        email
    };
    let name = recovery::members::profile_name(record, &current_name);
    if login != current_login || email != current_email || name != current_name {
        changes.push(Change::Profile(Record::from_iter([
            ("login".into(), Value::String(login)),
            ("email".into(), Value::String(email)),
            ("name".into(), Value::String(name)),
        ])));
    }
    // The snapshot normalizes both global and org-scoped roles into orgRole.
    if !role.is_empty() && role != normalize_org_role(user.get("orgRole")) {
        changes.push(Change::Role(role));
    }
    if let Some(admin) = admin {
        if Some(admin) != value_bool(user.get("isGrafanaAdmin")) {
            changes.push(Change::Admin(admin));
        }
    }
    if args.scope == Scope::Org && user.contains_key("teamIds") {
        let mut current = std::collections::BTreeMap::new();
        for name in parse_access_identity_list(&user["teams"]) {
            let id = scalar_text(user["teamIds"].get(&name));
            if id.is_empty() {
                return Err(message("Missing reviewed team ID."));
            }
            current.insert(normalize_access_identity(&name), (name, id));
        }
        let desired = parse_access_identity_list(record.get("teams").unwrap_or(&Value::Null));
        let mut keys = BTreeSet::new();
        for name in desired {
            let key = normalize_access_identity(&name);
            if !current.contains_key(&key) {
                let id = teams
                    .get(&name)
                    .ok_or_else(|| message("Missing reviewed team ID."))?;
                changes.push(Change::AddTeam(name, id.clone()));
            }
            keys.insert(key);
        }
        for (key, (name, id)) in current {
            if !keys.contains(&key) {
                recovery::members::confirm_removal("User", &plan.identity, args.dry_run, args.yes)?;
                changes.push(Change::RemoveTeam(name, id));
            }
        }
    }
    if !args.dry_run {
        if let Some(reason) = changes.iter().find_map(|change| change.blocker(user)) {
            return Err(message(format!(
                "User import blocked for {}: {reason}",
                plan.identity
            )));
        }
    }
    plan.action = Action::Update {
        id: crate::access::team_runtime::user_id_from_record(user),
        changes,
    };
    Ok(plan)
}

fn print_skip(plan: &UserPlan<'_>) {
    let label = if plan.existing.is_some() {
        "existing user"
    } else {
        "user"
    };
    println!("Skipped {label} {} ({})", plan.identity, plan.index);
}

fn preview_user(plan: &UserPlan<'_>, structured: bool, rows: &mut Vec<Record>) {
    let identity = &plan.identity;
    let mut emit = |action: &str, detail: &str, blocked: Option<&str>, text: String| {
        if !structured {
            if let Some(reason) = blocked {
                println!("Blocked user {identity} import: {reason}");
            } else {
                println!("{text}");
            }
            return;
        }
        let mut row = build_access_import_dry_run_row(
            plan.index,
            identity,
            action,
            blocked.unwrap_or(detail),
        );
        if let Some(reason) = blocked {
            mark_user_import_row_blocked(&mut row, reason);
        }
        if let Action::Update { .. } = plan.action {
            if let Some(user) = plan.existing {
                attach_user_target(&mut row, user);
            }
        }
        rows.push(row);
    };
    match &plan.action {
        Action::Skip => {
            if !structured {
                return print_skip(plan);
            }
            let state = if plan.existing.is_some() {
                "existing"
            } else {
                "missing"
            };
            emit(
                "skip",
                &format!("{state} and --overwrite was not set."),
                None,
                String::new(),
            );
        }
        Action::Create { .. } => emit(
            "create",
            "would create user",
            None,
            format!("Would create user {identity}"),
        ),
        Action::Update { changes, .. } => {
            for change in changes {
                let blocked = plan.existing.and_then(|user| change.blocker(user));
                match change {
                    Change::Profile(_) => emit(
                        "update-profile",
                        "would update user profile",
                        blocked,
                        format!("Would update user {identity} profile"),
                    ),
                    Change::Role(role) => emit(
                        "update-org-role",
                        &format!("would update orgRole -> {role}"),
                        blocked,
                        format!("Would update orgRole for user {identity} -> {role}"),
                    ),
                    Change::Admin(admin) => {
                        let label = bool_label(Some(*admin));
                        emit(
                            "update-admin",
                            &format!("would update grafanaAdmin -> {label}"),
                            blocked,
                            format!("Would update grafanaAdmin for user {identity} -> {label}"),
                        );
                    }
                    Change::AddTeam(name, _) => emit(
                        "add-team",
                        &format!("would add user to team {name}"),
                        None,
                        format!("Would add user {identity} to team {name}"),
                    ),
                    Change::RemoveTeam(name, _) => emit(
                        "remove-team",
                        &format!("would remove user from team {name}"),
                        None,
                        format!("Would remove user {identity} from team {name}"),
                    ),
                }
            }
            emit(
                "updated",
                "would update user",
                None,
                format!("Updated user {identity}"),
            );
        }
    }
}

fn execute_user<F>(
    request: &mut F,
    args: &UserImportArgs,
    plan: &UserPlan<'_>,
    org: &str,
    teams: &TeamIds,
) -> Result<()>
where
    F: FnMut(Method, &str, &[(String, String)], Option<&Value>) -> Result<Option<Value>>,
{
    if matches!(plan.action, Action::Skip) {
        return Ok(());
    }
    recovery::ensure_unchanged(org, recovery::current_org(request, &args.common)?.as_str())?;
    let record = plan.record;
    if args.scope == Scope::Org {
        for name in parse_access_identity_list(record.get("teams").unwrap_or(&Value::Null)) {
            if plan
                .existing
                .and_then(|user| user.get("teamIds"))
                .and_then(|ids| ids.get(&name))
                .is_none()
            {
                let team = lookup_team_by_name(recovery::strict_read(request), &name)?;
                recovery::ensure_unchanged(teams.get(&name), Some(&checked_team_id(&team)?))?;
            }
        }
    }
    let check = |request: &mut F, expected: Option<&Record>| {
        recovery::members::recheck_user(&mut recovery::strict_read(request), args, record, expected)
    };
    check(request, plan.existing)?;
    match (&plan.action, plan.existing) {
        (Action::Create { role, admin }, None) => {
            let payload = serde_json::json!({
                "login": string_field(record, "login", ""),
                "email": string_field(record, "email", ""),
                "name": string_field(record, "name", ""),
                "password": string_field(record, "password", ""),
            });
            crate::common::begin_creation("access-user", org, &format!("row:{}", plan.index))?;
            let created = create_user_with_request(&mut *request, &payload)?;
            let id = scalar_text(created.get("id"));
            recovery::created("access-user", org, &id)?;
            let partial = |step: &str| {
                format!(
                    "Created user ID {id} (row {}), but the {step} update was not confirmed. \
                     Check the account's organization role and Grafana admin permissions before retrying. \
                     Preview the import again to reconcile the existing account",
                    plan.index
                )
            };
            if !role.is_empty() {
                update_user_org_role_with_request(&mut *request, &id, role)
                    .map_err(|err| err.with_context(partial("orgRole")))?;
            }
            if let Some(admin) = admin {
                update_user_permissions_with_request(&mut *request, &id, *admin)
                    .map_err(|err| err.with_context(partial("grafanaAdmin")))?;
            }
        }
        (Action::Update { id, changes }, Some(existing)) => {
            let mut expected = existing.clone();
            // Recheck profile, role and admin writes before the next operation.
            // Membership changes form a single ordered add-then-remove phase.
            let mut verify = false;
            for change in changes {
                if verify {
                    check(request, Some(&expected))?;
                }
                verify = true;
                match change {
                    Change::Profile(profile) => {
                        update_user_with_request(
                            &mut *request,
                            id,
                            &Value::Object(profile.clone()),
                        )?;
                        expected.extend(profile.clone());
                    }
                    Change::Role(role) => {
                        update_user_org_role_with_request(&mut *request, id, role)?;
                        expected.insert("orgRole".into(), Value::String(role.clone()));
                        if expected.contains_key("role") {
                            expected.insert("role".into(), Value::String(role.clone()));
                        }
                    }
                    Change::Admin(admin) => {
                        update_user_permissions_with_request(&mut *request, id, *admin)?;
                        for key in ["isAdmin", "isGrafanaAdmin", "grafanaAdmin"] {
                            if expected.contains_key(key) {
                                expected.insert(key.into(), Value::Bool(*admin));
                            }
                        }
                    }
                    Change::AddTeam(_, team_id) => {
                        add_team_member_for_user_with_request(&mut *request, team_id, id)?;
                        verify = false;
                    }
                    Change::RemoveTeam(_, team_id) => {
                        remove_team_member_for_user_with_request(&mut *request, team_id, id)?;
                        verify = false;
                    }
                }
            }
            if verify && existing.contains_key("teamIds") {
                check(request, Some(&expected))?;
            }
        }
        _ => {
            return Err(message(
                "User import plan does not match the reviewed target.",
            ))
        }
    }
    Ok(())
}

struct UserBatch<'a> {
    plans: Vec<UserPlan<'a>>,
    org: String,
    teams: TeamIds,
}

// Validate raw names before the general identity parser folds case and deduplicates.
fn check_team_names(records: &[Record], targets: &[Option<Record>]) -> Result<()> {
    let mut names = std::collections::BTreeMap::new();
    for row in records.iter().chain(targets.iter().flatten()) {
        if let Some(Value::Array(teams)) = row.get("teams") {
            for name in teams.iter().filter_map(Value::as_str).map(str::trim) {
                let key = normalize_access_identity(name);
                if names.insert(key, name).is_some_and(|old| old != name) {
                    return Err(message(
                        "Conflicting team name capitalization. Use the exact Grafana team name.",
                    ));
                }
            }
        }
    }
    Ok(())
}

fn plan_batch<'a, F>(
    request_json: &mut F,
    args: &UserImportArgs,
    records: &'a [Record],
    targets: &'a [Option<Record>],
) -> Result<UserBatch<'a>>
where
    F: FnMut(Method, &str, &[(String, String)], Option<&Value>) -> Result<Option<Value>>,
{
    let mut resolved_teams = TeamIds::new();
    let mut org = String::new();
    if args.replace_existing {
        org = recovery::current_org(request_json, &args.common)?;
        if args.scope == Scope::Org {
            check_team_names(records, targets)?;
            let mut inventory = None;
            for (record, target) in records.iter().zip(targets) {
                let Some(target) = target else { continue };
                for name in parse_access_identity_list(record.get("teams").unwrap_or(&Value::Null))
                {
                    let old_id = target.get("teamIds").and_then(|ids| ids.get(&name));
                    let id = if let Some(id) = old_id {
                        scalar_text(Some(id))
                    } else {
                        let teams = match &inventory {
                            Some(teams) => teams,
                            None => inventory.insert(iter_teams_with_request(
                                recovery::strict_read(request_json),
                                None,
                            )?),
                        };
                        let team = match_team(teams, &name)?.ok_or_else(|| {
                            message(format!("Grafana team lookup did not find {name}."))
                        })?;
                        checked_team_id(team)?
                    };
                    if id.is_empty()
                        || resolved_teams.get(&name).is_some_and(|old| old != &id)
                        || (record.contains_key("recoveryTarget")
                            && record
                                .get("teamIds")
                                .and_then(|ids| ids.get(&name))
                                .and_then(Value::as_str)
                                != Some(id.as_str()))
                    {
                        return Err(message(
                            "Missing or changed user team ID. Review the team before import.",
                        ));
                    }
                    resolved_teams.insert(name, id);
                }
            }
        }
    }

    // Reject a blocked later row before creating the backup or writing any user.
    let plans = records
        .iter()
        .zip(targets)
        .enumerate()
        .map(|(index, (record, existing))| {
            plan_user(args, index + 1, record, existing.as_ref(), &resolved_teams)
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(UserBatch {
        plans,
        org,
        teams: resolved_teams,
    })
}

pub(crate) fn import_users_with_request<F>(
    mut request_json: F,
    args: &UserImportArgs,
) -> Result<usize>
where
    F: FnMut(Method, &str, &[(String, String)], Option<&Value>) -> Result<Option<Value>>,
{
    crate::common::ImportMode::require_intent(args.dry_run, args.replace_existing)?;
    let context = build_auth_context(&args.common)?;
    validate_user_import_dry_run_output(args)?;
    let records = load_access_import_records(&args.input_dir, ACCESS_EXPORT_KIND_USERS)?;
    let targets = recovery::members::users(
        &mut recovery::strict_read(&mut request_json),
        args,
        &records,
    )?;
    let batch = plan_batch(&mut request_json, args, &records, &targets)?;
    let digest = if args.replace_existing {
        Some(
            Recovery {
                kind: ACCESS_EXPORT_KIND_USERS,
                filename: ACCESS_USER_EXPORT_FILENAME,
                scope: match args.scope {
                    Scope::Global => "access user global",
                    Scope::Org => "access user org",
                },
                url: &context.url,
                org: &batch.org,
                source: &args.input_dir,
                destination: args.backup_dir.as_deref(),
                expected: args.if_match.as_deref(),
                preview: args.dry_run,
                json: args.json,
            }
            .prepare(&records, &targets, &serde_json::json!(batch.teams))?,
        )
    } else {
        None
    };

    let report = if args.dry_run {
        preview_batch(&batch.plans, args.table || args.json)
    } else {
        execute_batch(&mut request_json, args, &batch)?
    };
    report_batch(report, args, digest)
}

#[derive(Default)]
struct ImportReport {
    created: usize,
    updated: usize,
    skipped: usize,
    dry_run_rows: Vec<Record>,
}

impl ImportReport {
    fn count(&mut self, action: &Action) {
        match action {
            Action::Skip => self.skipped += 1,
            Action::Create { .. } => self.created += 1,
            Action::Update { .. } => self.updated += 1,
        }
    }

    fn completed(&mut self, plan: &UserPlan<'_>) {
        self.count(&plan.action);
        match plan.action {
            Action::Skip => print_skip(plan),
            Action::Create { .. } => println!("Created user {}", plan.identity),
            Action::Update { .. } => println!("Updated user {}", plan.identity),
        }
    }
}

fn preview_batch(plans: &[UserPlan<'_>], structured: bool) -> ImportReport {
    let mut report = ImportReport::default();
    for plan in plans {
        preview_user(plan, structured, &mut report.dry_run_rows);
        report.count(&plan.action);
    }
    report
}

fn execute_batch<F>(
    request: &mut F,
    args: &UserImportArgs,
    batch: &UserBatch<'_>,
) -> Result<ImportReport>
where
    F: FnMut(Method, &str, &[(String, String)], Option<&Value>) -> Result<Option<Value>>,
{
    let mut report = ImportReport::default();
    for plan in &batch.plans {
        execute_user(request, args, plan, &batch.org, &batch.teams).map_err(|error| {
                error.with_context(format!(
                    "User import stopped at row {}. Earlier rows: created={}, updated={}, skipped={}. Check the current row for partial changes before retrying",
                    plan.index, report.created, report.updated, report.skipped
                ))
            })?;
        report.completed(plan);
    }
    Ok(report)
}

fn report_batch(
    report: ImportReport,
    args: &UserImportArgs,
    digest: Option<String>,
) -> Result<usize> {
    let ImportReport {
        created,
        updated,
        skipped,
        dry_run_rows,
    } = report;
    let processed = created + updated + skipped;
    if args.dry_run {
        if args.table {
            for line in format_table(
                &["INDEX", "IDENTITY", "ACTION", "STATUS", "DETAIL"],
                &build_access_import_dry_run_rows(&dry_run_rows),
            ) {
                println!("{line}");
            }
        } else if args.json {
            print!(
                "{}",
                render_json_value(&recovery::preview(
                    build_user_import_dry_run_document(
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
    }

    println!(
        "{}",
        access_import_summary_line(
            "user",
            processed,
            created,
            updated,
            skipped,
            &args.input_dir.to_string_lossy(),
        )
    );
    Ok(processed)
}
