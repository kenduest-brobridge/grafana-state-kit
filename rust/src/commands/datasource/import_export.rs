//! Datasource import/export orchestration.
//!
//! Maintainer notes:
//! - Only recovery updates can preserve withheld placeholders without a secret map.
//! - Resolve all existing org scopes and save their snapshots before writing.

use crate::common::{message, Result};
use crate::connection::{build_api_client, build_http_client_for_org_from_api};
use crate::http::JsonHttpClient;
use datasource_import_dry_run::{review, Review};

use super::render_import_table;
use super::{DatasourceImportArgs, DatasourceImportInputFormat};

#[path = "export/support.rs"]
mod datasource_export_support;
#[path = "import/dry_run.rs"]
mod datasource_import_dry_run;
#[path = "import/dry_run_output.rs"]
mod datasource_import_dry_run_output;
#[path = "import/dry_run_review.rs"]
mod datasource_import_dry_run_review;
#[path = "import/routed.rs"]
mod datasource_import_export_routed;
#[path = "import/support.rs"]
mod datasource_import_export_support;
#[path = "import/payload.rs"]
mod datasource_import_payload;
#[path = "import/plan.rs"]
mod datasource_import_plan;
#[path = "import/dry_run_secret_visibility.rs"]
mod datasource_import_secret_visibility;
#[cfg(test)]
pub(crate) use datasource_import_secret_visibility::build_import_secret_visibility_entries;
#[path = "import/recovery.rs"]
mod recovery;

pub(crate) use datasource_export_support::{
    build_all_orgs_export_index, build_all_orgs_export_metadata, build_all_orgs_output_dir,
    build_datasource_export_metadata, build_datasource_provisioning_document, build_export_index,
    build_export_records, build_list_records, datasource_list_column_ids,
    describe_datasource_import_mode, render_data_source_csv, render_data_source_json,
    render_data_source_summary_line, render_data_source_table, resolve_target_client,
    validate_import_org_auth, write_yaml_file, DATASOURCE_PROVISIONING_FILENAME,
    DATASOURCE_PROVISIONING_SUBDIR,
};
pub(crate) use datasource_import_dry_run::collect_datasource_import_dry_run_report;
pub(crate) use datasource_import_dry_run_output::{
    build_datasource_import_dry_run_json_value, print_datasource_import_dry_run_report,
};
#[cfg(test)]
#[allow(unused_imports)]
pub(crate) use datasource_import_dry_run_review::{
    build_datasource_import_dry_run_review_envelope,
    build_datasource_import_dry_run_review_projection, DatasourceImportDryRunReviewProjection,
};
#[allow(unused_imports)]
pub(crate) use datasource_import_export_routed::{
    build_routed_datasource_import_dry_run_json, format_routed_datasource_import_summary_line,
    format_routed_datasource_scope_summary_fields, format_routed_datasource_source_org_label,
    format_routed_datasource_target_org_label, render_routed_datasource_import_org_table,
    resolve_export_org_target_plan, resolve_export_org_target_plan_with_orgs,
};
#[allow(unused_imports)]
pub(crate) use datasource_import_export_support::{
    classify_datasource_export_root_scope_kind, create_org,
    discover_datasource_inventory_scope_dirs, discover_export_org_import_scopes, fetch_current_org,
    list_orgs, load_datasource_export_root_manifest,
    load_datasource_inventory_records_from_export_root, load_diff_record_values,
    load_import_records, org_id_string_from_value, resolve_datasource_export_root_dir,
    validate_matching_export_org, DatasourceExportOrgScope, DatasourceExportOrgTargetPlan,
    DatasourceExportRootManifest, DatasourceExportRootScopeKind, DatasourceImportDryRunReport,
    DatasourceImportRecord, DATASOURCE_EXPORT_FILENAME, EXPORT_METADATA_FILENAME, ROOT_INDEX_KIND,
};
#[cfg(test)]
#[allow(unused_imports)]
pub(crate) use datasource_import_payload::build_import_payload;
#[allow(unused_imports)]
pub(crate) use datasource_import_payload::{
    build_import_payload_with_secret_values, parse_secret_values_inputs,
};
#[allow(unused_imports)]
pub(crate) use datasource_import_plan::{
    prepare_datasource_import_plan_with_target_resolver, DatasourceUpdateTargetEvidence,
    PreparedDatasourceImportPlan, PreparedDatasourceImportRequest,
};

pub(crate) fn import_datasources_with_client(
    client: &JsonHttpClient,
    args: &DatasourceImportArgs,
) -> Result<usize> {
    if args.dry_run {
        let report = collect_datasource_import_dry_run_report(client, args)?;
        print_datasource_import_dry_run_report(&report, args)?;
        return Ok(0);
    }

    let reviewed = review(client, args)?;
    let plan = prepare(args, &reviewed)?;
    recovery::save(args, std::iter::once(&reviewed))?;
    execute(client, &reviewed, &plan)
}

fn prepare(args: &DatasourceImportArgs, reviewed: &Review) -> Result<PreparedDatasourceImportPlan> {
    let secret_values = parse_secret_values_inputs(
        args.secret_values.as_deref(),
        args.secret_values_file.as_deref(),
    )?;
    prepare_datasource_import_plan_with_target_resolver(
        &reviewed.records,
        &reviewed.live,
        args.replace_existing || args.update_existing_only,
        args.update_existing_only,
        secret_values.as_ref(),
        |uid, _| {
            reviewed
                .targets
                .get(uid)
                .map(datasource_import_plan::target_evidence_from_datasource)
                .ok_or_else(|| message("Missing reviewed datasource target."))
        },
    )
}

fn execute(
    client: &JsonHttpClient,
    reviewed: &Review,
    plan: &PreparedDatasourceImportPlan,
) -> Result<usize> {
    crate::common::report_import_target(
        "Datasource",
        client.base_url(),
        &reviewed.report.target_org_id,
        &format!(
            "create={} update={} skip={}",
            plan.would_create, plan.would_update, plan.would_skip
        ),
    );
    let input_dir = &reviewed.report.input_dir;
    let mut progress = crate::common::ImportProgress::new(plan.requests.len());
    for (index, request) in plan.requests.iter().enumerate() {
        let id = request.payload["uid"]
            .as_str()
            .filter(|s| !s.is_empty())
            .or_else(|| request.payload["name"].as_str())
            .unwrap_or_default();
        progress.start(index, id);
        (|| -> Result<()> {
            if request.method == reqwest::Method::PUT {
                datasource_import_plan::fetch_update_target(client, id, id)
                    .and_then(|full| reviewed.check_target(id, &full))?;
            }
            if request.method == reqwest::Method::POST {
                let key = crate::grafana_api::datasource_uid(&request.payload["uid"])
                    .map(str::to_owned)
                    .unwrap_or_else(|| format!("row:{}", index + 1));
                crate::common::begin_creation("datasource", &reviewed.report.target_org_id, &key)?;
            }
            let response = client.request_json(
                request.method.clone(),
                &request.path,
                &[],
                Some(&request.payload),
            )?;
            if request.method == reqwest::Method::POST {
                let created = crate::grafana_api::created_datasource_id(
                    &response.unwrap_or_default(),
                    request
                        .payload
                        .as_object()
                        .ok_or_else(|| message("Datasource import payload must be an object."))?,
                )?;
                progress.acknowledge();
                crate::common::record_created(
                    "datasource",
                    &reviewed.report.target_org_id,
                    &created,
                )?;
            } else {
                progress.acknowledge();
            }
            Ok(())
        })()
        .inspect_err(|_| {
            progress.report("Datasource");
        })?;
    }
    println!(
        "Imported {} datasource(s) from {}; updated {}, skipped {}, blocked {}",
        plan.would_create + plan.would_update,
        input_dir.display(),
        plan.would_update,
        plan.would_skip,
        0usize
    );
    Ok(plan.would_create + plan.would_update)
}

fn print_routed_preview_table(
    args: &DatasourceImportArgs,
    plans: &[(DatasourceExportOrgTargetPlan, usize)],
) -> Result<()> {
    let org_rows = plans
        .iter()
        .map(|(plan, count)| {
            vec![
                plan.source_org_id.to_string(),
                if plan.source_org_name.is_empty() {
                    "-".to_string()
                } else {
                    plan.source_org_name.clone()
                },
                plan.org_action.to_string(),
                format_routed_datasource_target_org_label(plan.target_org_id),
                count.to_string(),
                plan.input_dir.display().to_string(),
            ]
        })
        .collect::<Vec<_>>();
    let source_org_labels = plans
        .iter()
        .map(|(plan, _)| {
            format_routed_datasource_source_org_label(plan.source_org_id, &plan.source_org_name)
        })
        .collect::<Vec<_>>();
    for line in render_routed_datasource_import_org_table(&org_rows, !args.no_header) {
        println!("{line}");
    }
    let existing_org_count = plans
        .iter()
        .filter(|(plan, _)| plan.org_action == "exists")
        .count();
    let missing_org_count = plans
        .iter()
        .filter(|(plan, _)| plan.org_action == "missing")
        .count();
    let would_create_org_count = plans
        .iter()
        .filter(|(plan, _)| plan.org_action == "would-create")
        .count();
    println!(
        "{}",
        format_routed_datasource_import_summary_line(
            org_rows.len(),
            &source_org_labels,
            existing_org_count,
            missing_org_count,
            would_create_org_count,
            plans.iter().map(|(_, count)| count).sum(),
            args.input_dir
                .as_ref()
                .ok_or_else(|| message("Datasource import requires --input-dir or --local."))?,
        )
    );
    Ok(())
}

pub(crate) fn import_datasources_by_export_org(args: &DatasourceImportArgs) -> Result<usize> {
    let admin_api = build_api_client(&args.common)?;
    let admin_client = admin_api.http_client();
    let scopes = discover_export_org_import_scopes(args)?;

    let orgs = list_orgs(admin_client)?;
    let mut plans = Vec::new();
    let mut routing = args.clone();
    routing.dry_run = true;
    let mut pending = Vec::new();
    let mut sources = std::collections::BTreeMap::new();
    let mut new_org_rows = std::collections::BTreeMap::new();
    for scope in scopes {
        let plan = resolve_export_org_target_plan_with_orgs(admin_client, &routing, &scope, &orgs)?;
        let metadata = &scope.metadata;
        let records = &scope.records;
        if plan.target_org_id.is_none() && (args.create_missing_orgs || !args.dry_run) {
            if !args.create_missing_orgs || scope.source_org_name.trim().is_empty() {
                return Err(message(format!(
                    "Missing destination org {}. Check --create-missing-orgs and source org names.",
                    scope.source_org_id
                )));
            }
            if metadata.recovery.is_some() {
                return Err(message(
                    "Cannot create an organization while restoring a datasource backup.",
                ));
            }
            // Preview does not require secret values. Validate any supplied map before creation.
            if !args.dry_run || args.secret_values.is_some() || args.secret_values_file.is_some() {
                let secrets = parse_secret_values_inputs(
                    args.secret_values.as_deref(),
                    args.secret_values_file.as_deref(),
                )?;
                prepare_datasource_import_plan_with_target_resolver(
                    records,
                    &[],
                    args.replace_existing,
                    args.update_existing_only,
                    secrets.as_ref(),
                    |_, _| unreachable!("an empty org has no updates"),
                )?;
            } else if !args.update_existing_only {
                let mut needs_secrets = false;
                for record in records {
                    if record.secure_json_data_placeholders.is_some() {
                        crate::datasource_secret::build_secret_placeholder_plan(
                            &record.to_inventory_record(),
                        )?;
                        needs_secrets = true;
                    }
                }
                if needs_secrets {
                    eprintln!("Datasource creation for source org {} requires --secret-values or --secret-values-file at write time.", scope.source_org_id);
                }
            }
            if !args.dry_run {
                pending.push(scope);
                continue;
            }
            if args.json {
                new_org_rows.insert(
                    scope.source_org_id,
                    datasource_import_export_routed::new_org_preview_rows(
                        records,
                        &metadata.datasources_file,
                        args.update_existing_only,
                    ),
                );
            }
        }
        let datasource_count = records.len();
        sources.insert(scope.source_org_id, (scope.metadata, scope.records));
        plans.push((plan, datasource_count));
    }
    if args.dry_run && args.table && !args.json {
        print_routed_preview_table(args, &plans)?;
    }
    let mut prepared = Vec::new();
    let mut tokens = Vec::new();
    let mut reports = std::collections::BTreeMap::new();
    let scope_count = plans.len() + pending.len();
    for (plan, _) in &plans {
        if args.dry_run && !args.table && !args.json {
            println!(
                "{}",
                format_routed_datasource_scope_summary_fields(
                    plan.source_org_id,
                    &plan.source_org_name,
                    plan.org_action,
                    plan.target_org_id,
                    &plan.input_dir,
                )
            );
        }
        let Some(id) = plan.target_org_id else {
            continue;
        };
        let scoped = scoped_args(args, id, plan.input_dir.clone());
        let client = build_http_client_for_org_from_api(&admin_api, id)?;
        let (metadata, records) = sources
            .remove(&plan.source_org_id)
            .ok_or_else(|| message("Missing routed datasource source."))?;
        let reviewed =
            datasource_import_dry_run::review_records(&client, &scoped, metadata, records)?;
        if let Some(token) = &reviewed.report.if_match {
            tokens.push(token.clone());
        }
        if args.dry_run {
            if args.json {
                reports.insert(plan.source_org_id, reviewed.report);
            } else {
                print_datasource_import_dry_run_report(&reviewed.report, args)?;
            }
        } else {
            let writes = prepare(&scoped, &reviewed)?;
            prepared.push((client, reviewed, writes));
        }
    }
    let token = recovery::routed_digest(args, &tokens, scope_count)?;
    if args.dry_run && args.json {
        println!(
            "{}",
            build_routed_datasource_import_dry_run_json(
                args,
                &plans,
                &reports,
                new_org_rows,
                token
            )?
        );
        return Ok(0);
    }
    if let Some(token) = token {
        if args.dry_run {
            println!("ifMatch: {token}");
        }
    }
    if args.dry_run {
        return Ok(0);
    }
    recovery::save(args, prepared.iter().map(|(_, reviewed, _)| reviewed))?;
    for scope in pending {
        crate::common::report_import_target(
            "Datasource",
            admin_client.base_url(),
            "new",
            &format!("create organization for source org {}", scope.source_org_id),
        );
        let plan = resolve_export_org_target_plan(admin_client, args, &scope)?;
        if plan.org_action != "created" {
            return Err(message(format!(
                "Destination org ID {} now exists and may have been assigned to an earlier creation in this import. No datasources were written. Check the creation journal and verify the source and destination IDs before retrying, even for a single org.",
                scope.source_org_id
            )));
        }
        let id = plan
            .target_org_id
            .ok_or_else(|| message("Missing new destination org ID."))?;
        let scoped = scoped_args(args, id, plan.input_dir);
        let client = build_http_client_for_org_from_api(&admin_api, id)?;
        let reviewed = datasource_import_dry_run::review_records(
            &client,
            &scoped,
            scope.metadata,
            scope.records,
        )?;
        if !reviewed.targets.is_empty() {
            return Err(message(
                "Unexpected existing datasource in newly created organization. Preview again.",
            ));
        }
        let writes = prepare(&scoped, &reviewed)?;
        prepared.push((client, reviewed, writes));
    }
    let mut imported = 0;
    for (client, reviewed, plan) in prepared {
        imported += execute(&client, &reviewed, &plan).map_err(|error| {
            error.with_context(format!(
                "Datasource import for org {}",
                reviewed.report.target_org_id
            ))
        })?;
    }
    Ok(imported)
}

fn scoped_args(
    args: &DatasourceImportArgs,
    id: i64,
    directory: std::path::PathBuf,
) -> DatasourceImportArgs {
    DatasourceImportArgs {
        path: None,
        input_dir: Some(directory),
        org_id: Some(id),
        use_export_org: false,
        only_org_id: Vec::new(),
        create_missing_orgs: false,
        if_match: None,
        ..args.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Map, Value};
    use std::fs;
    use tempfile::tempdir;

    #[test]
    fn datasource_creation_records_only_verified_identifiers() {
        let payload = json!({"name":"private", "uid":"new-1"});
        let payload = payload.as_object().unwrap();
        let validate = crate::grafana_api::created_datasource_id;
        let generated = json!({"name":"requested"});
        let generated = generated.as_object().unwrap();
        assert!(validate(&json!({"datasource":{"uid":"unrelated"}}), generated).is_err());
        assert_eq!(
            validate(
                &json!({"datasource":{"uid":"assigned","name":"requested"}}),
                generated
            )
            .unwrap(),
            "assigned"
        );
        assert_eq!(
            validate(
                &json!({"datasource":{"uid":"new-1", "id":3},"id":3,"name":"private"}),
                payload
            )
            .unwrap(),
            "new-1"
        );
        for response in [
            Value::Null,
            json!({"message":"ok"}),
            json!({"uid":"new-1"}),
            json!({"datasource":{"uid":"other"}}),
            json!({"datasource":{"uid":"new-1"},"name":"other"}),
            json!({"datasource":{"uid":"new-1","id":3},"id":4}),
            json!({"datasource":{"uid":"https://bad/"}}),
        ] {
            assert!(validate(&response, payload).is_err(), "{response}");
        }
    }

    #[test]
    fn build_import_payload_resolves_secret_placeholders_into_secure_json_data() {
        let record = DatasourceImportRecord {
            uid: "loki-main".to_string(),
            name: "Loki Main".to_string(),
            datasource_type: "loki".to_string(),
            access: "proxy".to_string(),
            url: "http://loki:3100".to_string(),
            is_default: false,
            org_name: String::new(),
            org_id: "1".to_string(),
            basic_auth: Some(true),
            basic_auth_user: "loki-user".to_string(),
            database: "logs-main".to_string(),
            json_data: json!({
                "httpMethod": "POST",
                "httpHeaderName1": "X-Scope-OrgID",
            })
            .as_object()
            .cloned(),
            read_only: None,
            version: None,
            api_version: None,
            secure_json_data_placeholders: json!({
                "basicAuthPassword": "${secret:loki-basic-auth}",
                "httpHeaderValue1": "${secret:loki-tenant-token}",
            })
            .as_object()
            .cloned(),
            user: "query-user".to_string(),
            with_credentials: Some(true),
        };
        let secret_values = json!({
            "loki-basic-auth": "secret-value",
            "loki-tenant-token": "tenant-token",
        });

        let payload =
            build_import_payload_with_secret_values(&record, secret_values.as_object()).unwrap();

        assert_eq!(
            payload["secureJsonData"]["basicAuthPassword"],
            json!("secret-value")
        );
        assert_eq!(
            payload["secureJsonData"]["httpHeaderValue1"],
            json!("tenant-token")
        );
    }

    #[test]
    fn prepare_datasource_import_plan_resolves_all_payloads_before_writes() {
        let records = vec![
            DatasourceImportRecord {
                uid: "prom-main".to_string(),
                name: "Prometheus Main".to_string(),
                datasource_type: "prometheus".to_string(),
                access: "proxy".to_string(),
                url: "http://prometheus:9090".to_string(),
                is_default: false,
                org_name: String::new(),
                org_id: "1".to_string(),
                basic_auth: None,
                basic_auth_user: String::new(),
                database: String::new(),
                json_data: None,
                read_only: None,
                version: None,
                api_version: None,
                secure_json_data_placeholders: None,
                user: String::new(),
                with_credentials: None,
            },
            DatasourceImportRecord {
                uid: "loki-main".to_string(),
                name: "Loki Main".to_string(),
                datasource_type: "loki".to_string(),
                access: "proxy".to_string(),
                url: "http://loki:3100".to_string(),
                is_default: false,
                org_name: String::new(),
                org_id: "1".to_string(),
                basic_auth: Some(true),
                basic_auth_user: "loki-user".to_string(),
                database: "logs-main".to_string(),
                json_data: json!({
                    "httpMethod": "POST",
                    "httpHeaderName1": "X-Scope-OrgID",
                })
                .as_object()
                .cloned(),
                read_only: None,
                version: None,
                api_version: None,
                secure_json_data_placeholders: json!({
                    "basicAuthPassword": "${secret:loki-basic-auth}",
                    "httpHeaderValue1": "${secret:loki-tenant-token}",
                })
                .as_object()
                .cloned(),
                user: "query-user".to_string(),
                with_credentials: Some(true),
            },
        ];
        let live = Vec::<Map<String, Value>>::new();
        let secret_values = json!({
            "loki-basic-auth": "secret-value",
            "loki-tenant-token": "tenant-token",
        });

        let plan = datasource_import_plan::prepare_datasource_import_plan_with_target_resolver(
            &records,
            &live,
            false,
            false,
            secret_values.as_object(),
            |_, _| unreachable!("target resolver is not used for create-only plan test"),
        )
        .unwrap();

        assert_eq!(plan.would_create, 2);
        assert_eq!(plan.would_update, 0);
        assert_eq!(plan.would_skip, 0);
        assert_eq!(plan.requests.len(), 2);
        assert_eq!(plan.requests[1].method, reqwest::Method::POST);
        assert_eq!(plan.requests[1].path, "/api/datasources");
        assert_eq!(
            plan.requests[1].payload["secureJsonData"]["basicAuthPassword"],
            json!("secret-value")
        );
        assert_eq!(
            plan.requests[1].payload["secureJsonData"]["httpHeaderValue1"],
            json!("tenant-token")
        );
    }

    #[test]
    fn prepare_datasource_import_plan_updates_by_uid_with_target_version() {
        let records = vec![DatasourceImportRecord {
            uid: "prom-main".to_string(),
            name: "Prometheus Main".to_string(),
            datasource_type: "prometheus".to_string(),
            access: "proxy".to_string(),
            url: "http://prometheus:9090".to_string(),
            org_id: "1".to_string(),
            ..Default::default()
        }];
        let live = vec![json!({
            "id": 42,
            "uid": "prom-main",
            "name": "Prometheus Main",
            "type": "prometheus"
        })
        .as_object()
        .unwrap()
        .clone()];

        let plan = datasource_import_plan::prepare_datasource_import_plan_with_target_resolver(
            &records,
            &live,
            true,
            false,
            None,
            |target_uid, _identity| {
                assert_eq!(target_uid, "prom-main");
                Ok(datasource_import_plan::DatasourceUpdateTargetEvidence {
                    uid: "prom-main".to_string(),
                    version: Some(7),
                    read_only: false,
                })
            },
        )
        .unwrap();

        assert_eq!(plan.would_update, 1);
        assert_eq!(plan.requests[0].method, reqwest::Method::PUT);
        assert_eq!(plan.requests[0].path, "/api/datasources/uid/prom-main");
        assert_eq!(plan.requests[0].payload["uid"], json!("prom-main"));
        assert_eq!(plan.requests[0].payload["version"], json!(7));
    }

    #[test]
    fn prepare_datasource_import_plan_blocks_read_only_target_before_writes() {
        let records = vec![DatasourceImportRecord {
            uid: "prom-main".to_string(),
            name: "Prometheus Main".to_string(),
            datasource_type: "prometheus".to_string(),
            access: "proxy".to_string(),
            url: "http://prometheus:9090".to_string(),
            org_id: "1".to_string(),
            ..Default::default()
        }];
        let live = vec![json!({
            "id": 42,
            "uid": "prom-main",
            "name": "Prometheus Main",
            "type": "prometheus"
        })
        .as_object()
        .unwrap()
        .clone()];

        let error = datasource_import_plan::prepare_datasource_import_plan_with_target_resolver(
            &records,
            &live,
            true,
            false,
            None,
            |_target_uid, _identity| {
                Ok(datasource_import_plan::DatasourceUpdateTargetEvidence {
                    uid: "prom-main".to_string(),
                    version: Some(7),
                    read_only: true,
                })
            },
        )
        .err()
        .unwrap();

        assert!(error.to_string().contains("read-only"));
        assert!(error.to_string().contains("Grafana provisioning"));
    }

    #[test]
    fn parse_secret_values_inputs_reads_json_file() {
        let temp = tempdir().unwrap();
        let path = temp.path().join("secret-values.json");
        fs::write(&path, "{\n  \"loki-basic-auth\": \"secret-value\"\n}\n").unwrap();

        let values = parse_secret_values_inputs(None, Some(&path))
            .unwrap()
            .expect("values");

        assert_eq!(values["loki-basic-auth"], json!("secret-value"));
    }
}
