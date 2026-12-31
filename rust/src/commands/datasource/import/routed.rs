//! Import orchestration for Core resources, including input normalization and apply contract handling.

use serde_json::{json, Map, Value};
use std::path::Path;

use crate::common::{message, render_json_value, tool_version, Result};
use crate::grafana_api::{created_org_id, GrafanaApiClient};
use crate::http::JsonHttpClient;

use super::{
    build_datasource_import_dry_run_json_value, build_http_client_for_org_from_api,
    collect_datasource_import_dry_run_report, create_org, describe_datasource_import_mode,
    list_orgs, org_id_string_from_value, DatasourceExportOrgScope, DatasourceExportOrgTargetPlan,
    DatasourceImportArgs,
};

pub(crate) fn resolve_export_org_target_plan(
    admin_client: &JsonHttpClient,
    args: &DatasourceImportArgs,
    scope: &DatasourceExportOrgScope,
) -> Result<DatasourceExportOrgTargetPlan> {
    let orgs = list_orgs(admin_client)?;
    resolve_export_org_target_plan_with_orgs(admin_client, args, scope, &orgs)
}

pub(crate) fn resolve_export_org_target_plan_with_orgs(
    admin_client: &JsonHttpClient,
    args: &DatasourceImportArgs,
    scope: &DatasourceExportOrgScope,
    orgs: &[Map<String, Value>],
) -> Result<DatasourceExportOrgTargetPlan> {
    for org in orgs {
        let org_id_text = org_id_string_from_value(org.get("id"));
        if org_id_text == scope.source_org_id.to_string() {
            return Ok(DatasourceExportOrgTargetPlan {
                source_org_id: scope.source_org_id,
                source_org_name: scope.source_org_name.clone(),
                target_org_id: Some(scope.source_org_id),
                org_action: "exists",
                input_dir: scope.input_dir.clone(),
            });
        }
    }
    if args.dry_run && !args.create_missing_orgs {
        return Ok(DatasourceExportOrgTargetPlan {
            source_org_id: scope.source_org_id,
            source_org_name: scope.source_org_name.clone(),
            target_org_id: None,
            org_action: "missing",
            input_dir: scope.input_dir.clone(),
        });
    }
    if args.dry_run && args.create_missing_orgs {
        return Ok(DatasourceExportOrgTargetPlan {
            source_org_id: scope.source_org_id,
            source_org_name: scope.source_org_name.clone(),
            target_org_id: None,
            org_action: "would-create",
            input_dir: scope.input_dir.clone(),
        });
    }
    if !args.create_missing_orgs {
        return Err(message(format!(
            "Datasource import source orgId {} was not found in destination Grafana. Use --create-missing-orgs to create it from export metadata.",
            scope.source_org_id
        )));
    }
    if scope.source_org_name.trim().is_empty() {
        return Err(message(format!(
            "Datasource import with --create-missing-orgs could not determine an exported org name for source orgId {}.",
            scope.source_org_id
        )));
    }
    crate::common::begin_creation(
        "organization",
        "new",
        &format!("source:{}", scope.source_org_id),
    )?;
    let created = create_org(admin_client, &scope.source_org_name)?;
    let parsed_org_id = created_org_id(&created).map_err(|error| {
        message(format!(
            "{error} Verify destination org '{}' for exported org {} before retrying.",
            scope.source_org_name, scope.source_org_id
        ))
    })?;
    let org = parsed_org_id.to_string();
    crate::common::record_created("organization", &org, &org)?;
    Ok(DatasourceExportOrgTargetPlan {
        source_org_id: scope.source_org_id,
        source_org_name: scope.source_org_name.clone(),
        target_org_id: Some(parsed_org_id),
        org_action: "created",
        input_dir: scope.input_dir.clone(),
    })
}

pub(crate) fn format_routed_datasource_target_org_label(target_org_id: Option<i64>) -> String {
    target_org_id
        .map(|value| value.to_string())
        .unwrap_or_else(|| "<new>".to_string())
}

pub(crate) fn format_routed_datasource_source_org_label(
    source_org_id: i64,
    source_org_name: &str,
) -> String {
    let source_org_name = source_org_name.trim();
    if source_org_name.is_empty() {
        source_org_id.to_string()
    } else {
        format!("{source_org_id}:{source_org_name}")
    }
}

pub(crate) fn format_routed_datasource_scope_summary_fields(
    source_org_id: i64,
    source_org_name: &str,
    org_action: &str,
    target_org_id: Option<i64>,
    input_dir: &Path,
) -> String {
    let source_org_name = if source_org_name.is_empty() {
        "-".to_string()
    } else {
        source_org_name.to_string()
    };
    let target_org_id = format_routed_datasource_target_org_label(target_org_id);
    format!(
        "export orgId={} name={} orgAction={} targetOrgId={} from {}",
        source_org_id,
        source_org_name,
        org_action,
        target_org_id,
        input_dir.display()
    )
}

pub(crate) fn render_routed_datasource_import_org_table(
    rows: &[Vec<String>],
    include_header: bool,
) -> Vec<String> {
    let headers = vec![
        "SOURCE_ORG_ID".to_string(),
        "SOURCE_ORG_NAME".to_string(),
        "ORG_ACTION".to_string(),
        "TARGET_ORG_ID".to_string(),
        "DATASOURCE_COUNT".to_string(),
        "IMPORT_DIR".to_string(),
    ];
    let mut widths: Vec<usize> = headers.iter().map(|item| item.len()).collect();
    for row in rows {
        for (index, value) in row.iter().enumerate() {
            widths[index] = widths[index].max(value.len());
        }
    }
    let format_row = |values: &[String]| -> String {
        values
            .iter()
            .enumerate()
            .map(|(index, value)| format!("{:<width$}", value, width = widths[index]))
            .collect::<Vec<String>>()
            .join("  ")
    };
    let separator = widths
        .iter()
        .map(|width| "-".repeat(*width))
        .collect::<Vec<String>>();
    let mut lines = Vec::new();
    if include_header {
        lines.push(format_row(&headers));
        lines.push(format_row(&separator));
    }
    lines.extend(rows.iter().map(|row| format_row(row)));
    lines
}

pub(crate) fn format_routed_datasource_import_summary_line(
    org_count: usize,
    source_org_labels: &[String],
    existing_org_count: usize,
    missing_org_count: usize,
    would_create_org_count: usize,
    datasource_count: usize,
    input_dir: &Path,
) -> String {
    let source_org_labels = if source_org_labels.is_empty() {
        "<none>".to_string()
    } else {
        format!("[{}]", source_org_labels.join(", "))
    };
    format!(
        "Routed datasource import summary: orgs={} sources={} existing={} missing={} would-create={} datasources={} from {}",
        org_count,
        source_org_labels,
        existing_org_count,
        missing_org_count,
        would_create_org_count,
        datasource_count,
        input_dir.display()
    )
}

pub(super) fn new_org_preview_rows(
    records: &[super::DatasourceImportRecord],
    file: &str,
    update_only: bool,
) -> Vec<Value> {
    records.iter().enumerate().map(|(index, record)| {
        let entry = crate::datasource::resolve_match(record, &[], false, update_only);
        json!({
            "uid": record.uid, "name": record.name, "type": record.datasource_type,
            "matchBasis": entry.match_basis, "destination": entry.destination,
            "action": entry.action, "orgId": null, "file": format!("{file}#{index}"),
            "targetUid": null, "targetVersion": null, "targetReadOnly": null, "blockedReason": null
        })
    }).collect()
}

pub(crate) fn build_routed_datasource_import_dry_run_json(
    args: &DatasourceImportArgs,
    admin_api: &GrafanaApiClient,
    plans: &[(DatasourceExportOrgTargetPlan, usize)],
    mut new_org_rows: std::collections::BTreeMap<i64, Vec<Value>>,
) -> Result<String> {
    let mut orgs = Vec::new();
    let mut imports = Vec::new();
    let mut tokens = Vec::new();
    for (plan, datasource_count) in plans {
        orgs.push(json!({
            "sourceOrgId": plan.source_org_id,
            "sourceOrgName": plan.source_org_name,
            "orgAction": plan.org_action,
            "targetOrgId": plan.target_org_id,
            "datasourceCount": *datasource_count,
            "importDir": plan.input_dir.display().to_string(),
        }));
        let preview = if let Some(target_org_id) = plan.target_org_id {
            let scoped_args = super::scoped_args(args, target_org_id, plan.input_dir.clone());
            let scoped_client = build_http_client_for_org_from_api(admin_api, target_org_id)?;
            let report = collect_datasource_import_dry_run_report(&scoped_client, &scoped_args)?;
            if let Some(token) = &report.if_match {
                tokens.push(token.clone());
            }
            build_datasource_import_dry_run_json_value(&report)
        } else {
            let rows = new_org_rows.remove(&plan.source_org_id).unwrap_or_default();
            let planned = rows.len();
            json!({
                "mode": describe_datasource_import_mode(args.replace_existing, args.update_existing_only),
                "sourceOrgId": plan.source_org_id.to_string(),
                "targetOrgId": Value::Null,
                "datasources": rows,
                "summary": {
                    "datasourceCount": *datasource_count,
                    "wouldCreate": if args.update_existing_only { 0 } else { planned },
                    "wouldUpdate": 0,
                    "wouldSkip": if args.update_existing_only { planned } else { 0 },
                    "wouldBlock": 0
                }
            })
        };
        let mut import_entry = serde_json::Map::new();
        import_entry.insert("sourceOrgId".to_string(), Value::from(plan.source_org_id));
        import_entry.insert(
            "sourceOrgName".to_string(),
            Value::from(plan.source_org_name.clone()),
        );
        import_entry.insert("orgAction".to_string(), Value::from(plan.org_action));
        import_entry.insert(
            "targetOrgId".to_string(),
            plan.target_org_id.map(Value::from).unwrap_or(Value::Null),
        );
        if let Some(object) = preview.as_object() {
            for (key, value) in object {
                import_entry.insert(key.clone(), value.clone());
            }
        }
        imports.push(Value::Object(import_entry));
    }
    let summary = json!({
        "orgCount": orgs.len(),
        "sourceOrgLabels": plans.iter().map(|(plan, _)| format_routed_datasource_source_org_label(plan.source_org_id, &plan.source_org_name)).collect::<Vec<_>>(),
        "existingOrgCount": plans.iter().filter(|(plan, _)| plan.org_action == "exists").count(),
        "missingOrgCount": plans.iter().filter(|(plan, _)| plan.org_action == "missing").count(),
        "wouldCreateOrgCount": plans.iter().filter(|(plan, _)| plan.org_action == "would-create").count(),
        "datasourceCount": plans.iter().map(|(_, count)| count).sum::<usize>(),
    });
    let token = super::recovery::routed_digest(args, &tokens, imports.len())?;
    render_json_value(&json!({
        "ifMatch": token,
        "kind": "grafana-util-datasource-import-dry-run-routed",
        "schemaVersion": 1,
        "toolVersion": tool_version(),
        "reviewRequired": true,
        "reviewed": false,
        "mode": describe_datasource_import_mode(args.replace_existing, args.update_existing_only),
        "orgs": orgs,
        "imports": imports,
        "summary": summary,
    }))
}
