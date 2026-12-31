//! Route combined dashboard exports back into their destination orgs.
//!
//! Each source org is resolved independently, then the import args are rebound
//! to the matching destination org so dry-run and live execution stay isolated.

use reqwest::Method;
use serde_json::Value;
use std::collections::BTreeMap;

use crate::common::{message, Result};

use super::lookup::ImportLookupCache;
use super::render::{
    build_import_dry_run_json_value, build_routed_import_dry_run_json_document,
    build_routed_import_org_row, describe_dashboard_import_mode,
    format_routed_import_scope_summary_fields, render_routed_import_org_table, ImportDryRunReport,
};
use super::validation::{
    discover_export_org_import_scopes, resolve_target_org_plan_for_export_scope_with_request,
    ExportOrgImportScope, ExportOrgTargetPlan,
};

fn routed_plan<F>(
    request: &mut F,
    cache: &mut ImportLookupCache,
    args: &super::ImportArgs,
    scope: &ExportOrgImportScope,
) -> Result<(ExportOrgTargetPlan, usize)>
where
    F: FnMut(Method, &str, &[(String, String)], Option<&Value>) -> Result<Option<Value>>,
{
    let count = super::dashboard_files_for_import(&scope.input_dir)?.len();
    // A missing destination only needs creation if there is something to import.
    let mut options = args.clone();
    if count == 0 {
        options.dry_run = true;
        options.create_missing_orgs = false;
    }
    let plan =
        resolve_target_org_plan_for_export_scope_with_request(request, cache, &options, scope)?;
    Ok((plan, count))
}

type Plan = (ExportOrgTargetPlan, usize);
type Preview = (ImportDryRunReport, Option<String>);

fn resolve_plans<F>(mut request: F, args: &super::ImportArgs) -> Result<Vec<Plan>>
where
    F: FnMut(Method, &str, &[(String, String)], Option<&Value>) -> Result<Option<Value>>,
{
    let mut cache = ImportLookupCache::default();
    discover_export_org_import_scopes(args)?
        .iter()
        .map(|scope| routed_plan(&mut request, &mut cache, args, scope))
        .collect()
}

fn aggregate(
    args: &super::ImportArgs,
    plans: &[Plan],
    tokens: &BTreeMap<i64, String>,
) -> Result<Option<String>> {
    if !super::fingerprint::supported(args) {
        return Ok(None);
    }
    let mut review = super::fingerprint::Fingerprint::new(args)?;
    review.add(&"routed-v1")?;
    for (plan, count) in plans {
        let token = plan.target_org_id.and_then(|id| tokens.get(&id));
        if *count > 0 && token.is_none() {
            if args.if_match.is_some() || plan.target_org_id.is_some() {
                return Err(message(
                    "Missing destination organization review. Run --dry-run again.",
                ));
            }
            // An unresolved destination cannot be guarded until it exists.
            return Ok(None);
        }
        review.add(&(
            plan.source_org_id,
            &plan.source_org_name,
            plan.target_org_id,
            count,
            token,
        ))?;
    }
    review.finish(args)
}

#[cfg(test)]
pub(crate) fn build_routed_import_dry_run_json_with_request<F, G>(
    request_json: F,
    mut collect_preview_for_org: G,
    args: &super::ImportArgs,
) -> Result<String>
where
    F: FnMut(Method, &str, &[(String, String)], Option<&Value>) -> Result<Option<Value>>,
    G: FnMut(i64, &super::ImportArgs) -> Result<ImportDryRunReport>,
{
    let plans = resolve_plans(request_json, args)?;
    preview(
        &plans,
        |id, scoped| collect_preview_for_org(id, scoped).map(|r| (r, None)),
        args,
    )
    .map(|(json, _)| json)
}

fn preview(
    plans: &[Plan],
    mut collect: impl FnMut(i64, &super::ImportArgs) -> Result<Preview>,
    args: &super::ImportArgs,
) -> Result<(String, usize)> {
    let mut tokens = BTreeMap::new();
    let mut checked = 0;
    let mut orgs = Vec::new();
    let mut imports = Vec::new();
    for (target_plan, dashboard_count) in plans {
        let report = if let Some(id) = target_plan.target_org_id.filter(|_| *dashboard_count > 0) {
            let scoped = scoped_args(args, target_plan, id);
            let (report, token) = collect(id, &scoped)?;
            if let Some(token) = token {
                tokens.insert(id, token);
            }
            if !args.json && (!args.table || args.missing_only) {
                print_scope(target_plan);
                checked += super::apply::apply_render::render_dry_run_report(
                    report,
                    super::apply::ImportContext::validated(&scoped, &scoped, None)?,
                    None,
                )?;
                continue;
            }
            super::replay::suggest_missing(&scoped, &scoped, report.skipped_missing_count);
            Some(report)
        } else {
            if !args.json && !args.table {
                print_scope(target_plan);
            }
            None
        };
        if !args.json {
            continue;
        }
        orgs.push(serde_json::json!({
            "sourceOrgId": target_plan.source_org_id,
            "sourceOrgName": target_plan.source_org_name,
            "orgAction": target_plan.org_action,
            "targetOrgId": target_plan.target_org_id,
            "dashboardCount": dashboard_count,
            "importDir": target_plan.input_dir.display().to_string(),
        }));
        let preview = if let Some(report) = report {
            build_import_dry_run_json_value(&report)
        } else {
            serde_json::json!({
                "mode": describe_dashboard_import_mode(args.policy()),
                "folders": [],
                "dashboards": [],
                "summary": {
                    "importDir": target_plan.input_dir.display().to_string(),
                    "folderCount": 0,
                    "missingFolders": 0,
                    "mismatchedFolders": 0,
                    "dashboardCount": dashboard_count,
                    "missingDashboards": 0,
                    "skippedMissingDashboards": 0,
                    "skippedExistingDashboards": 0,
                    "skippedFolderMismatchDashboards": 0,
                }
            })
        };
        let mut import_entry = serde_json::Map::new();
        import_entry.insert(
            "sourceOrgId".to_string(),
            Value::from(target_plan.source_org_id),
        );
        import_entry.insert(
            "sourceOrgName".to_string(),
            Value::from(target_plan.source_org_name.clone()),
        );
        import_entry.insert("orgAction".to_string(), Value::from(target_plan.org_action));
        import_entry.insert(
            "targetOrgId".to_string(),
            target_plan
                .target_org_id
                .map(Value::from)
                .unwrap_or(Value::Null),
        );
        if let Some(preview_object) = preview.as_object() {
            for (key, value) in preview_object {
                import_entry.insert(key.clone(), value.clone());
            }
        }
        imports.push(Value::Object(import_entry));
    }
    let token = aggregate(args, plans, &tokens)?;
    let json = if args.json {
        build_routed_import_dry_run_json_document(&orgs, &imports, token.as_deref())?
    } else {
        String::new()
    };
    Ok((json, checked))
}

fn print_scope(plan: &ExportOrgTargetPlan) {
    println!(
        "Importing {}",
        format_routed_import_scope_summary_fields(
            plan.source_org_id,
            &plan.source_org_name,
            plan.org_action,
            plan.target_org_id,
            &plan.input_dir,
        )
    );
}

fn scoped_args(args: &super::ImportArgs, plan: &ExportOrgTargetPlan, id: i64) -> super::ImportArgs {
    let mut scoped = args.clone();
    scoped.org_id = Some(id);
    scoped.use_export_org = false;
    scoped.if_match = None;
    scoped.only_org_id.clear();
    scoped.create_missing_orgs = false;
    scoped.input_dir.clone_from(&plan.input_dir);
    scoped
}

#[cfg(test)]
pub(crate) fn import_dashboards_by_export_org_with_request<F, G, H>(
    request: F,
    import: G,
    mut preview: H,
    args: &super::ImportArgs,
) -> Result<usize>
where
    F: FnMut(Method, &str, &[(String, String)], Option<&Value>) -> Result<Option<Value>>,
    G: FnMut(i64, &super::ImportArgs) -> Result<usize>,
    H: FnMut(i64, &super::ImportArgs) -> Result<ImportDryRunReport>,
{
    run(
        request,
        import,
        |id, scoped| preview(id, scoped).map(|r| (r, None)),
        super::apply::review_org,
        args,
    )
}

pub(super) fn run<F, G, H>(
    request_json: F,
    mut import_for_org: G,
    collect_preview_for_org: H,
    mut review: impl FnMut(i64, &super::ImportArgs) -> Result<(String, Vec<Value>)>,
    args: &super::ImportArgs,
) -> Result<usize>
where
    F: FnMut(Method, &str, &[(String, String)], Option<&Value>) -> Result<Option<Value>>,
    G: FnMut(i64, &super::ImportArgs) -> Result<usize>,
    H: FnMut(i64, &super::ImportArgs) -> Result<Preview>,
{
    let resolved_plans = resolve_plans(request_json, args)?;
    let mut imported_count = 0;
    let preview_only = args.is_preview();
    if preview_only && (args.json || args.missing_only || super::fingerprint::supported(args)) {
        let (json, checked) = preview(&resolved_plans, collect_preview_for_org, args)?;
        if !args.table {
            print!("{json}");
            return Ok(checked);
        }
    }
    // Dry-run table output uses the same resolved plan but intentionally stops
    // short of any destination org write.
    if preview_only && args.table {
        let org_rows: Vec<_> = resolved_plans
            .iter()
            .map(|(plan, count)| build_routed_import_org_row(plan, *count))
            .collect();
        for line in render_routed_import_org_table(&org_rows, !args.no_header) {
            println!("{line}");
        }
        return Ok(0);
    }
    let mut tokens = BTreeMap::new();
    if !preview_only && (args.backup_dir.is_some() || args.if_match.is_some()) {
        let mut staged = None;
        let mut count = 0;
        let mut orgs = Vec::new();
        for (plan, size) in &resolved_plans {
            if *size == 0 {
                continue;
            }
            let id = plan
                .target_org_id
                .ok_or_else(|| message("Missing destination organization."))?;
            let scoped = scoped_args(args, plan, id);
            let (token, documents) = review(id, &scoped).map_err(|e| {
                e.with_context(format!(
                    "Dashboard import preflight failed for orgId={id}. No writes attempted"
                ))
            })?;
            tokens.insert(id, token);
            if let Some(dir) = args.backup_dir.as_deref().filter(|_| !documents.is_empty()) {
                let staged = match &staged {
                    Some(existing) => existing,
                    None => staged.insert(
                        super::backup::staging(dir)
                            .map_err(|err| crate::common::backup_failure(dir, err))?,
                    ),
                };
                super::backup::stage_org(staged.path(), id, &plan.source_org_name, &documents)
                    .map_err(|err| crate::common::backup_failure(dir, err))?;
                orgs.push(serde_json::json!({"org":plan.source_org_name,"orgId":id.to_string(),"dashboardCount":documents.len()}));
                count += documents.len();
            }
        }
        if args.if_match.is_some() {
            aggregate(args, &resolved_plans, &tokens)?;
        }
        if let Some(dir) = args.backup_dir.as_deref() {
            if let Some(staged) = staged {
                super::backup::publish_orgs(staged, dir, orgs, count)
                    .map_err(|err| crate::common::backup_failure(dir, err))?;
                eprintln!("Saved {count} existing dashboards to {dir:?}.");
                if let Some(command) = super::backup::routed_recovery_preview(args, dir) {
                    eprintln!("Preview recovery on the same server with Basic auth and the same connection settings:\n  {command}");
                } else {
                    eprintln!("To preview recovery, use dashboard import --input-format raw --use-export-org --update-existing-only --dry-run with the backup orgs directory and the same server and Basic auth connection settings.");
                }
            } else {
                eprintln!("No dashboard overwrites to back up.");
            }
        }
    }
    for (target_plan, dashboard_count) in resolved_plans {
        if dashboard_count == 0 {
            if !args.table {
                println!(
                    "Skipping empty export orgId={} (0 dashboards).",
                    target_plan.source_org_id
                );
            }
            continue;
        }
        if !args.table {
            print_scope(&target_plan);
        }
        // Unresolved export-org scopes are still listed in preview output, but
        // only resolved destination orgs are eligible for live writes.
        let Some(target_org_id) = target_plan.target_org_id else {
            continue;
        };
        // Rebind the args to the destination org and disable export-org
        // expansion so each routed import stays scoped to one org at a time.
        let mut scoped_args = scoped_args(args, &target_plan, target_org_id);
        if args.backup_dir.is_some() || args.if_match.is_some() {
            scoped_args.backup_dir = None;
            if !preview_only {
                scoped_args.if_match = Some(
                    tokens
                        .remove(&target_org_id)
                        .ok_or_else(|| message("Missing organization review."))?,
                );
            }
        }
        imported_count += import_for_org(target_org_id, &scoped_args).map_err(|error| {
            message(format!(
                "Dashboard routed import failed for {}: {}",
                format_routed_import_scope_summary_fields(
                    target_plan.source_org_id,
                    &target_plan.source_org_name,
                    target_plan.org_action,
                    target_plan.target_org_id,
                    &target_plan.input_dir,
                ),
                error
            ))
        })?;
    }
    Ok(imported_count)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dashboard::dashboard_rust_tests::make_import_args;
    use serde_json::json;

    #[test]
    fn routed_fingerprint_checks_all_scopes_before_backup_or_writes() {
        let tmp = tempfile::tempdir().unwrap();
        let input = tmp.path().join("source");
        let before = tmp.path().join("before");
        std::fs::create_dir(&input).unwrap();
        let doc = json!({"dashboard":{"id":1,"uid":"cpu","title":"cpu","version":1,"panels":[],"schemaVersion":39},"meta":{}});
        for id in [1, 2] {
            super::super::backup::stage_org(&input, id, "org", std::slice::from_ref(&doc)).unwrap();
        }
        fn orgs(
            method: Method,
            path: &str,
            _: &[(String, String)],
            _: Option<&Value>,
        ) -> Result<Option<Value>> {
            assert_eq!(method, Method::GET);
            assert_eq!(path, "/api/orgs");
            Ok(Some(json!([{"id":1,"name":"one"},{"id":2,"name":"two"}])))
        }
        let mut args = make_import_args(input);
        args.use_export_org = true;
        args.update_existing_only = true;
        args.json = true;
        let plans = resolve_plans(orgs, &args).unwrap();
        let (json, _) = preview(
            &plans,
            |id, scoped| {
                assert!(scoped.if_match.is_none());
                let report = ImportDryRunReport {
                    mode: "update".into(),
                    input_dir: scoped.input_dir.clone(),
                    folder_statuses: vec![],
                    dashboard_records: vec![],
                    skipped_missing_count: 0,
                    skipped_folder_mismatch_count: 0,
                };
                Ok((report, Some(id.to_string())))
            },
            &args,
        )
        .unwrap();
        let payload: Value = serde_json::from_str(&json).unwrap();
        let token = payload["ifMatch"].as_str().unwrap();
        assert_eq!(token.len(), 64);
        args.if_match = Some(token.to_owned());
        args.json = false;
        args.dry_run = false;
        for backup in [false, true] {
            args.backup_dir = backup.then(|| before.clone());
            for stale in [true, false] {
                let mut writes = vec![];
                let result = run(
                    orgs,
                    |id, scoped| {
                        assert_eq!(scoped.if_match, Some(id.to_string()));
                        assert!(scoped.backup_dir.is_none());
                        assert_eq!(before.exists(), backup);
                        writes.push(id);
                        Ok(1)
                    },
                    |_, _| panic!("unexpected preview"),
                    |id, _| {
                        Ok((
                            if stale && id == 2 {
                                "changed".into()
                            } else {
                                id.to_string()
                            },
                            vec![doc.clone()],
                        ))
                    },
                    &args,
                );
                if stale {
                    assert!(result
                        .unwrap_err()
                        .to_string()
                        .contains("changed after preview"));
                    assert!(writes.is_empty() && !before.exists());
                } else {
                    assert_eq!(result.unwrap(), 2);
                    assert_eq!(writes, [1, 2]);
                }
            }
        }
    }

    #[test]
    fn all_org_snapshots_precede_writes_and_recover_same_uid_separately() {
        let tmp = tempfile::tempdir().unwrap();
        let input = tmp.path().join("source");
        std::fs::create_dir(&input).unwrap();
        let doc = |title: String| json!({"dashboard":{"id":1,"uid":"cpu","title":title,"version":1,"panels":[],"schemaVersion":39},"meta":{}});
        for id in [1, 2] {
            super::super::backup::stage_org(&input, id, "org", &[doc("new".into())]).unwrap();
        }
        let mut args = make_import_args(input);
        args.dry_run = false;
        args.use_export_org = true;
        args.replace_existing = true;
        super::super::select_destination(&mut args).unwrap();
        let before = args.backup_dir.clone().unwrap();
        for fail in [true, false] {
            let mut writes = Vec::new();
            let result = run(
                |method, path, _, _| {
                    assert_eq!(method, Method::GET);
                    assert_eq!(path, "/api/orgs");
                    Ok(Some(json!([{"id":1,"name":"one"},{"id":2,"name":"two"}])))
                },
                |id, scoped| {
                    assert!(before.join("orgs/org_2/raw/000001.json").is_file());
                    assert!(scoped.backup_dir.is_none());
                    assert_eq!(scoped.if_match, Some(id.to_string()));
                    writes.push(id);
                    Ok(1)
                },
                |_, _| panic!("unexpected preview"),
                |id, _| {
                    if fail && id == 2 {
                        return Err(message("second org denied"));
                    }
                    Ok((id.to_string(), vec![doc(format!("old {id}"))]))
                },
                &args,
            );
            if fail {
                assert!(result
                    .unwrap_err()
                    .to_string()
                    .contains("second org denied"));
                assert!(writes.is_empty() && !before.exists());
            } else {
                assert_eq!(result.unwrap(), 2);
                assert_eq!(writes, [1, 2]);
            }
        }
        args.input_dir = before.join("orgs");
        args.backup_dir = None;
        args.use_export_org = false;
        assert!(super::super::backup::check_destination(&args).is_err());
        args.use_export_org = true;
        let scopes = discover_export_org_import_scopes(&args).unwrap();
        assert_eq!(scopes.len(), 2);
        for scope in scopes {
            let saved =
                crate::dashboard::load_json_file(&scope.input_dir.join("000001.json")).unwrap();
            assert_eq!(saved, doc(format!("old {}", scope.source_org_id)));
        }
        std::fs::rename(args.input_dir.join("org_2"), args.input_dir.join("missing")).unwrap();
        assert!(discover_export_org_import_scopes(&args).is_err());
    }
}
