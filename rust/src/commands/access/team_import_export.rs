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
    add_team_member_with_request, checked_team_id, create_team_with_request,
    iter_teams_with_request, list_team_members_with_request, match_team, normalize_access_identity,
    remove_team_member_with_request, team_member_identity, team_member_is_admin,
    update_team_members_with_request, user_id_from_record,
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

#[derive(Default, PartialEq)]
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

    Ok(ResolvedTeamMemberships {
        members,
        admins,
        merged,
        target_keys: seen_email_keys,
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

type Record = Map<String, Value>;

struct TeamPlan<'a> {
    index: usize,
    name: String,
    record: &'a Record,
    existing: Option<&'a Record>,
    desired: ResolvedTeamMemberships,
    action: Action,
}

enum Action {
    Create,
    Skip,
    Blocked(String),
    Update {
        id: String,
        additions: Vec<usize>,
        removals: Vec<(String, String)>,
        expected: BTreeMap<String, (bool, String)>,
    },
}

fn plan_team<'a>(
    args: &TeamImportArgs,
    index: usize,
    record: &'a Record,
    existing: Option<&'a Record>,
    membership: Result<ResolvedTeamMemberships>,
) -> Result<TeamPlan<'a>> {
    let name = string_field(record, "name", "");
    let mut plan = TeamPlan {
        index,
        name,
        record,
        existing,
        desired: ResolvedTeamMemberships::default(),
        action: Action::Create,
    };
    plan.desired = match membership {
        Ok(desired) => desired,
        Err(error) if args.dry_run => {
            plan.action = Action::Blocked(error.to_string());
            plan.existing = None;
            return Ok(plan);
        }
        Err(error) => return Err(error),
    };
    let Some(team) = existing else {
        return Ok(plan);
    };
    let id = checked_team_id(team)?;
    if !args.replace_existing {
        plan.action = Action::Skip;
        return Ok(plan);
    }
    let admins = parse_access_identity_list(&team["admins"]);
    let mut expected = BTreeMap::new();
    let mut removals = BTreeMap::new();
    for identity in parse_access_identity_list(&team["members"]) {
        let key = normalize_access_identity(&identity);
        let user_id = scalar_text(team["memberUserIds"].get(&identity));
        if plan.desired.target_keys.contains(&key) {
            expected.insert(key, (admins.contains(&identity), user_id));
        } else {
            removals.insert(key, (identity, user_id));
        }
    }
    if !removals.is_empty() {
        recovery::members::confirm_removal("Team", &plan.name, args.dry_run, args.yes)?;
    }
    let writes_membership = !plan.desired.merged.is_empty() || !removals.is_empty();
    if let Some(reason) = crate::access::team_runtime::membership_blocker(team, writes_membership) {
        if !args.dry_run {
            return Err(message(format!(
                "Team import blocked for {}: {reason}",
                plan.name
            )));
        }
        plan.action = Action::Blocked(reason.into());
        return Ok(plan);
    }
    // Retained members keep their role until the bulk update. New members start as viewers.
    let mut additions = Vec::new();
    for (position, member) in plan.desired.merged.iter().enumerate() {
        if let std::collections::btree_map::Entry::Vacant(entry) =
            expected.entry(normalize_access_identity(&member.email))
        {
            additions.push(position);
            entry.insert((false, member.user_id.clone()));
        }
    }
    plan.action = Action::Update {
        id,
        additions,
        removals: removals.into_values().collect(),
        expected,
    };
    Ok(plan)
}

struct TeamWriteProgress<'a> {
    org: &'a str,
    id: &'a str,
    recovery: &'static str,
    added: usize,
    removed: usize,
}

impl TeamWriteProgress<'_> {
    fn failure(
        &self,
        step: &'static str,
    ) -> impl FnOnce(crate::common::GrafanaCliError) -> crate::common::GrafanaCliError + '_ {
        move |error| {
            error.with_context(format!(
                "org={} team={} step={step}. Acknowledged membership writes: added={}, removed={}. A failed write may have taken effect. {} Verify live state before retrying",
                self.org, self.id, self.added, self.removed, self.recovery
            ))
        }
    }
}

fn execute_team<F>(
    request: &mut F,
    args: &TeamImportArgs,
    org: &str,
    plan: TeamPlan<'_>,
) -> Result<()>
where
    F: FnMut(Method, &str, &[(String, String)], Option<&Value>) -> Result<Option<Value>>,
{
    let TeamPlan {
        index,
        name,
        record,
        existing,
        desired,
        action,
    } = plan;
    if matches!(action, Action::Skip) {
        println!("Skipped team {name} ({index})");
        return Ok(());
    }
    // The approved removal and provisioning decisions are valid only for this snapshot.
    recovery::ensure_unchanged(org, recovery::current_org(request, &args.common)?.as_str())?;
    if !desired.merged.is_empty() {
        let fresh = resolve_team_memberships_for_bulk(
            &list_org_users_with_request(recovery::strict_read(request))?,
            &parse_access_identity_list(record.get("members").unwrap_or(&Value::Null)),
            &parse_access_identity_list(record.get("admins").unwrap_or(&Value::Null)),
        )?;
        recovery::ensure_unchanged(&desired, &fresh)?;
    }
    if args.replace_existing {
        let current = recovery::members::teams(
            &mut recovery::strict_read(request),
            args,
            std::slice::from_ref(record),
        )?;
        recovery::ensure_unchanged(existing, current[0].as_ref())?;
    } else {
        let inventory = iter_teams_with_request(recovery::strict_read(request), None)?;
        recovery::ensure_unchanged(None, match_team(&inventory, &name)?)?;
    }
    let mut progress = TeamWriteProgress {
        org,
        id: "unconfirmed",
        recovery:
            "Check the creation journal against the input row. New teams are excluded from backups.",
        added: 0,
        removed: 0,
    };
    match action {
        Action::Create => {
            crate::common::begin_creation("access-team", org, &format!("row:{index}"))?;
            let created = create_team_with_request(
                &mut *request,
                &serde_json::json!({"name": name, "email": string_field(record, "email", "")}),
            )
            .map_err(progress.failure("create team"))?;
            let id = checked_team_id(&created).map_err(progress.failure("verify created ID"))?;
            progress.id = &id;
            recovery::created("access-team", org, &id)
                .map_err(progress.failure("record creation"))?;
            if !desired.merged.is_empty() {
                // Grafana can automatically add the creator as a team admin.
                let existing_ids = list_team_members_with_request(&mut *request, &id)
                    .map_err(progress.failure("read initial membership"))?
                    .iter()
                    .map(user_id_from_record)
                    .collect::<BTreeSet<_>>();
                for member in &desired.merged {
                    if !existing_ids.contains(&member.user_id) {
                        add_team_member_with_request(&mut *request, &id, &member.user_id)
                            .map_err(progress.failure("add member"))?;
                        progress.added += 1;
                    }
                }
                update_team_members_with_request(request, &id, desired.members, desired.admins)
                    .map_err(progress.failure("apply roles"))?;
            }
            println!("Created team {name}");
        }
        Action::Update {
            id,
            additions,
            removals,
            mut expected,
        } => {
            progress.id = &id;
            progress.recovery =
                "Compare live membership with the Access backup before deciding whether to restore.";
            for position in additions {
                add_team_member_with_request(&mut *request, &id, &desired.merged[position].user_id)
                    .map_err(progress.failure("add member"))?;
                progress.added += 1;
            }
            for (_, user_id) in removals {
                remove_team_member_with_request(&mut *request, &id, &user_id)
                    .map_err(progress.failure("remove member"))?;
                progress.removed += 1;
            }
            let current = list_team_members_with_request(recovery::strict_read(request), &id)
                .map_err(progress.failure("read membership"))?;
            recovery::ensure_unchanged(expected.len(), current.len())
                .map_err(progress.failure("verify membership"))?;
            for member in current {
                let identity = normalize_access_identity(&team_member_identity(&member));
                recovery::ensure_unchanged(
                    expected.remove(&identity),
                    Some((team_member_is_admin(&member), user_id_from_record(&member))),
                )
                .map_err(progress.failure("verify membership"))?;
            }
            update_team_members_with_request(request, &id, desired.members, desired.admins)
                .map_err(progress.failure("apply roles"))?;
            println!("Updated team {name}");
        }
        Action::Skip | Action::Blocked(_) => return Err(message("Unexpected team import action.")),
    }
    Ok(())
}

fn preview_team(plan: &TeamPlan<'_>, structured: bool, rows: &mut Vec<Record>) {
    let name = &plan.name;
    let index = plan.index;
    let row = |action: &str, detail: &str| {
        let mut row = build_team_import_dry_run_row(index, name, action, detail);
        if let Some(team) = plan.existing {
            attach_team_target(&mut row, team);
        }
        row
    };
    match &plan.action {
        Action::Create => {
            if structured {
                let mut create = row("create", "would create team");
                if !plan.desired.merged.is_empty() {
                    create.insert(
                        "desired".into(),
                        serde_json::json!({
                            "members": plan.desired.members, "admins": plan.desired.admins
                        }),
                    );
                }
                rows.push(create);
            } else {
                println!("Would create team {name}");
            }
        }
        Action::Skip => {
            if structured {
                let mut skip = row("skip", "existing and --overwrite was not set.");
                skip.insert("status".into(), Value::String("skipped".into()));
                rows.push(skip);
            } else {
                println!("Skipped team {name} ({index})");
            }
        }
        Action::Blocked(reason) => {
            if structured {
                let mut blocked = row("blocked", reason);
                mark_team_import_row_blocked(&mut blocked, reason);
                rows.push(blocked);
            } else {
                println!("Blocked team {name} import: {reason}");
            }
        }
        Action::Update {
            additions,
            removals,
            expected,
            ..
        } => {
            for &position in additions {
                let member = &plan.desired.merged[position];
                if structured {
                    rows.push(row(
                        "add-member",
                        &format!(
                            "would add team member {} as {}",
                            member.identity, member.email
                        ),
                    ));
                } else {
                    println!("Would add team {name} member {}", member.email);
                }
            }
            for (identity, _) in removals {
                if structured {
                    rows.push(row(
                        "remove-member",
                        &format!("would remove team member {identity}"),
                    ));
                } else {
                    println!("Would remove team {name} member {identity}");
                }
            }
            // Only regular members who were already admins lose their role in the bulk PUT.
            for email in &plan.desired.members {
                let Some((true, _)) = expected.get(&normalize_access_identity(email)) else {
                    continue;
                };
                if structured {
                    rows.push(row(
                        "demote-admin",
                        &format!("would demote team admin {email} to member"),
                    ));
                } else {
                    println!("Would demote team {name} admin {email} to member");
                }
            }
            if structured {
                rows.push(row("updated", "would update team"));
            } else {
                println!("Updated team {name}");
            }
        }
    }
}

#[test]
fn team_preview_only_demotes_retained_admins_becoming_regular_members() {
    use serde_json::json;

    let users: Vec<Record> = serde_json::from_value(json!([
        {"userId": 1, "login": "alice", "email": "alice@example.com"},
        {"userId": 2, "login": "bob", "email": "bob@example.com"},
        {"userId": 3, "login": "carol", "email": "carol@example.com"}
    ]))
    .unwrap();
    let desired = resolve_team_memberships_for_bulk(
        &users,
        &["alice".into(), "bob".into(), "carol".into()],
        &["bob@example.com".into()],
    )
    .unwrap();
    let record = Record::new();
    let plan = TeamPlan {
        index: 1,
        name: "Ops".into(),
        record: &record,
        existing: None,
        desired,
        action: Action::Update {
            id: "1".into(),
            additions: vec![],
            removals: vec![("dave@example.com".into(), "4".into())],
            expected: BTreeMap::from([
                ("alice@example.com".into(), (true, "1".into())),
                ("bob@example.com".into(), (true, "2".into())),
                ("carol@example.com".into(), (false, "3".into())),
            ]),
        },
    };
    let mut rows = Vec::new();
    preview_team(&plan, true, &mut rows);
    let demotions: Vec<_> = rows
        .iter()
        .filter(|row| row["action"] == "demote-admin")
        .collect();
    assert_eq!(demotions.len(), 1);
    assert_eq!(
        demotions[0]["detail"],
        "would demote team admin alice@example.com to member"
    );
}

#[derive(Default)]
struct ImportReport {
    blocked: usize,
    created: usize,
    updated: usize,
    skipped: usize,
    rows: Vec<Record>,
}

fn report_batch(
    args: &TeamImportArgs,
    report: ImportReport,
    digest: Option<String>,
) -> Result<usize> {
    let ImportReport {
        blocked,
        created,
        updated,
        skipped,
        rows: dry_run_rows,
    } = report;
    let processed = created + updated + skipped + blocked;
    if args.dry_run && (args.table || args.json) {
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

    let mut summary = access_import_summary_line(
        "team",
        processed,
        created,
        updated,
        skipped,
        &args.input_dir.to_string_lossy(),
    );
    if blocked > 0 {
        summary.push_str(&format!(" blocked={blocked}"));
    }
    println!("{summary}");
    Ok(processed)
}

struct ResolvedBatch {
    memberships: Vec<Result<ResolvedTeamMemberships>>,
    resolved_ids: BTreeMap<String, (String, String)>,
}

fn resolve_batch<F>(
    request: &mut F,
    args: &TeamImportArgs,
    records: &[Record],
) -> Result<ResolvedBatch>
where
    F: FnMut(Method, &str, &[(String, String)], Option<&Value>) -> Result<Option<Value>>,
{
    let mut memberships = Vec::with_capacity(records.len());
    let mut org_users = None;
    let mut resolved_ids = BTreeMap::new();
    let mut names = BTreeSet::new();
    for record in records {
        let key = normalize_access_identity(&string_field(record, "name", ""));
        if key.is_empty() || !names.insert(key) {
            return Err(message("Missing or duplicate team name in import."));
        }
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
            memberships.push(Ok(ResolvedTeamMemberships::default()));
            continue;
        }
        let users = match &org_users {
            Some(users) => users,
            None => org_users.insert(list_org_users_with_request(recovery::strict_read(request))?),
        };
        match resolve_team_memberships_for_bulk(users, &members, &admins) {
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
                memberships.push(Ok(resolved));
            }
            Err(error) if args.dry_run => memberships.push(Err(error)),
            Err(error) => return Err(error),
        }
    }

    Ok(ResolvedBatch {
        memberships,
        resolved_ids,
    })
}

pub(crate) fn import_teams_with_request<F>(
    mut request_json: F,
    args: &TeamImportArgs,
) -> Result<usize>
where
    F: FnMut(Method, &str, &[(String, String)], Option<&Value>) -> Result<Option<Value>>,
{
    crate::common::ImportMode::require_intent(args.dry_run, args.replace_existing || args.yes)?;
    validate_team_import_dry_run_output(args)?;
    let records = load_team_import_records(&args.input_dir, ACCESS_EXPORT_KIND_TEAMS)?;

    let ResolvedBatch {
        memberships,
        resolved_ids,
    } = resolve_batch(&mut request_json, args, &records)?;
    let mut org = String::new();
    if args.replace_existing || !args.dry_run {
        org = recovery::current_org(&mut request_json, &args.common)?;
    }
    let targets = if args.replace_existing {
        recovery::members::teams(
            &mut recovery::strict_read(&mut request_json),
            args,
            &records,
        )?
    } else {
        let inventory = iter_teams_with_request(recovery::strict_read(&mut request_json), None)?;
        let lookup = crate::access::team_runtime::team_matcher(&inventory, records.len());
        records
            .iter()
            .map(|record| Ok(lookup(&string_field(record, "name", ""))?.cloned()))
            .collect::<Result<Vec<_>>>()?
    };
    // Reject the whole batch before preparing a backup or starting any writes.
    let plans = records
        .iter()
        .zip(&targets)
        .zip(memberships)
        .enumerate()
        .map(|(index, ((record, target), membership))| {
            plan_team(args, index + 1, record, target.as_ref(), membership)
        })
        .collect::<Result<Vec<_>>>()?;
    let digest = if args.replace_existing {
        Some(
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
            .prepare(&records, &targets, &serde_json::json!(resolved_ids))?,
        )
    } else {
        if !args.dry_run {
            crate::common::report_import_target(
                "access team",
                &crate::access::build_auth_context(&args.common)?.url,
                &org,
                &format!("create-only input={}", records.len()),
            );
        }

        None
    };
    let mut report = ImportReport::default();
    for plan in plans {
        let (created, updated, skipped) = (report.created, report.updated, report.skipped);
        match plan.action {
            Action::Create => report.created += 1,
            Action::Skip => report.skipped += 1,
            Action::Update { .. } => report.updated += 1,
            Action::Blocked(_) => report.blocked += 1,
        }
        if args.dry_run {
            preview_team(&plan, args.table || args.json, &mut report.rows);
        } else {
            let index = plan.index;
            execute_team(&mut request_json, args, &org, plan).map_err(|error| {
                error.with_context(format!(
                    "Team import stopped at row {index}. Earlier rows: created={created}, updated={updated}, skipped={skipped}. Check the team and its membership for partial changes before retrying"
                ))
            })?;
        }
    }
    report_batch(args, report, digest)
}

#[cfg(test)]
mod interrupted_team_tests {
    use super::*;
    use crate::access::{parse_cli_from, AccessCommand, TeamCommand};
    use serde_json::json;

    #[test]
    fn team_import_interrupted_role_write_identifies_recovery_evidence() {
        for existing in [false, true] {
            let root = tempfile::tempdir().unwrap();
            let input = root.path().join("input");
            std::fs::create_dir(&input).unwrap();
            std::fs::write(
                input.join("teams.json"),
                r#"[{"name":"Ops","admins":["alice"]}]"#,
            )
            .unwrap();
            let AccessCommand::Team {
                command: TeamCommand::Import(mut args),
            } = parse_cli_from([
                "grafana-util access",
                "team",
                "import",
                "--input-dir",
                input.to_str().unwrap(),
                "--url",
                "https://grafana.example.invalid",
                "--token",
                "fixture",
                "--yes",
            ])
            .command
            else {
                unreachable!()
            };
            args.replace_existing = existing;
            args.backup_dir = existing.then(|| root.path().join("backup"));
            let mut added = false;
            let mut attempted = false;
            let error = import_teams_with_request(
                |method, path, _, _| {
                    assert!(!attempted, "unexpected request after failed role write");
                    match (method, path) {
                        (Method::GET, "/api/org") => Ok(Some(json!({"id":1}))),
                        (Method::GET, "/api/org/users") => Ok(Some(json!([
                            {"userId":7,"login":"alice","email":"alice@example.com"}
                        ]))),
                        (Method::GET, "/api/teams/search") if existing => {
                            Ok(Some(json!({"teams":[{"id":3,"name":"Ops"}]})))
                        }
                        (Method::GET, "/api/teams/search") => Ok(Some(json!({"teams":[]}))),
                        (Method::POST, "/api/teams") if !existing => Ok(Some(json!({"teamId":3}))),
                        (Method::GET, "/api/teams/3/members") if added => Ok(Some(json!([
                            {"userId":7,"email":"alice@example.com","permission":0}
                        ]))),
                        (Method::GET, "/api/teams/3/members") => Ok(Some(json!([]))),
                        (Method::POST, "/api/teams/3/members") if !added => {
                            added = true;
                            Ok(Some(json!({"message":"ok"})))
                        }
                        (Method::PUT, "/api/teams/3/members") if added => {
                            attempted = true;
                            Err(crate::common::api_response(503, path, "unavailable"))
                        }
                        _ => panic!("unexpected request {path}"),
                    }
                },
                &args,
            )
            .unwrap_err();
            assert!(attempted, "role write not reached: {error}");
            assert_eq!(error.status_code(), Some(503), "{error}");
            let text = error.to_string();
            assert!(text.contains("org=1 team=3 step=apply roles"));
            assert!(text.contains("added=1, removed=0"));
            assert!(text.contains("Verify live state before retrying"));
            assert!(!text.contains("alice@example.com"));
            if existing {
                assert!(text.contains("Compare live membership with the Access backup"));
                assert!(root.path().join("backup/teams.json").is_file());
            } else {
                assert!(text.contains("Check the creation journal"));
            }
        }
    }
}
