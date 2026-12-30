//! Import orchestration for Dashboard resources, including input normalization and apply contract handling.

use reqwest::Method;
use serde_json::Value;
use std::collections::BTreeMap;

use crate::common::{string_field, value_as_object, Result};
use crate::dashboard::{
    build_import_payload, extract_dashboard_object, format_folder_inventory_status_line,
    load_export_metadata, load_folder_inventory, validate, FolderInventoryItem,
    FolderInventoryStatus, ImportArgs,
};
use crate::grafana_api::DashboardResourceClient;
use crate::http::JsonHttpClient;

use super::lookup::{
    apply_folder_path_guard_to_action, build_folder_path_match_result,
    collect_folder_inventory_statuses_cached, collect_folder_inventory_statuses_with_client,
    determine_dashboard_import_action_with_client, determine_dashboard_import_action_with_request,
    determine_import_folder_uid_override_with_client,
    determine_import_folder_uid_override_with_request,
    resolve_dashboard_import_folder_path_with_client,
    resolve_dashboard_import_folder_path_with_request,
    resolve_existing_dashboard_folder_path_with_client,
    resolve_existing_dashboard_folder_path_with_request, ImportLookupCache,
};
use super::render::{
    build_folder_inventory_dry_run_record, build_import_dry_run_record,
    describe_dashboard_import_mode, render_folder_inventory_dry_run_table, ImportDryRunReport,
};

#[derive(Default)]
struct PreviewChecks {
    datasources: super::validation::PreviewDatasources,
    plugins: Option<std::collections::BTreeSet<String>>,
    libraries: std::collections::BTreeSet<String>,
    failures: Vec<String>,
}

fn raw_folder_advisory_index(
    args: &ImportArgs,
    root: &std::path::Path,
    folders: &BTreeMap<String, FolderInventoryItem>,
) -> BTreeMap<String, String> {
    if args.ensure_folders
        || args.import_folder_uid.is_some()
        || folders.is_empty()
        || args.update_existing_only
        || args.input_format != crate::dashboard::DashboardImportInputFormat::Raw
    {
        return BTreeMap::new();
    }
    // An optional advisory must not make an otherwise valid preview fail.
    super::lookup::read_indexed_folders(root, folders).unwrap_or_default()
}

fn append_raw_folder_advisory(
    reason: &mut String,
    args: &ImportArgs,
    document: &Value,
    payload: &Value,
    uid: &str,
    action: &str,
    index: &BTreeMap<String, String>,
) {
    if args.ensure_folders
        || document.get("dashboard").is_some()
        || payload.get("folderUid").is_some()
        || action != "would-create"
        || !index.contains_key(uid)
    {
        return;
    }
    if !reason.is_empty() {
        reason.push_str("; ");
    }
    reason.push_str("source-folder: this dashboard would go to General. To recreate missing source folders and preserve placement, preview with --ensure-folders");
}

impl PreviewChecks {
    fn check<F>(
        &mut self,
        dashboard: &Value,
        uid: &str,
        root: &std::path::Path,
        mut request: F,
    ) -> Result<bool>
    where
        F: FnMut(Method, &str, &[(String, String)], Option<&Value>) -> Result<Option<Value>>,
    {
        let before = self.failures.len();
        // Only known dependency problems are independent. Stop on access, transport or response errors.
        let mut record = |result| match result {
            Ok(()) => Ok(()),
            Err(crate::common::GrafanaCliError::Validation(detail)) => {
                self.failures.push(detail);
                Ok(())
            }
            Err(error) => Err(error),
        };
        for library in crate::dashboard::export_prompt::collect_library_panel_uids(dashboard) {
            record(
                super::validation::check_library_panels(
                    [library].into(),
                    &mut self.libraries,
                    |path| request(Method::GET, path, &[], None),
                )
                .map_err(|error| match error {
                    crate::common::GrafanaCliError::Validation(reason) => {
                        crate::common::validation(format!("Dashboard {uid:?}: {reason}"))
                    }
                    other => other,
                }),
            )?;
        }
        record(self.datasources.check(dashboard, uid, root, || {
            crate::dashboard::list_datasources_with_request(&mut request)
        }))?;
        record(super::validation::check_panel_plugins(
            dashboard,
            uid,
            &mut self.plugins,
            || request(Method::GET, "/api/plugins", &[], None),
        ))?;
        Ok(self.failures.len() == before)
    }

    fn finish(self) -> Result<()> {
        if self.failures.is_empty() {
            return Ok(());
        }
        Err(crate::common::validation(self.failures.join("\n")))
    }
}

#[cfg(feature = "tui")]
fn cancelled_preview(args: &ImportArgs) -> (ImportDryRunReport, Option<String>) {
    eprintln!("Interactive dry-run cancelled.");
    (
        ImportDryRunReport {
            mode: describe_dashboard_import_mode(
                args.replace_existing,
                args.update_existing_only,
                args.missing_only,
            )
            .to_string(),
            input_dir: args.input_dir.clone(),
            folder_statuses: Vec::new(),
            dashboard_records: Vec::new(),
            skipped_missing_count: 0,
            skipped_folder_mismatch_count: 0,
        },
        None,
    )
}

pub(crate) fn collect_import_dry_run_report_with_request<F>(
    request_json: F,
    args: &ImportArgs,
) -> Result<ImportDryRunReport>
where
    F: FnMut(Method, &str, &[(String, String)], Option<&Value>) -> Result<Option<Value>>,
{
    preview_with_request(request_json, args, false).map(|(report, _)| report)
}

pub(super) fn preview_with_request<F>(
    mut request_json: F,
    args: &ImportArgs,
    routed: bool,
) -> Result<(ImportDryRunReport, Option<String>)>
where
    F: FnMut(Method, &str, &[(String, String)], Option<&Value>) -> Result<Option<Value>>,
{
    let resolved_import = super::resolve_import_source(args)?;
    let mut lookup_cache = ImportLookupCache::default();
    let metadata = load_export_metadata(
        resolved_import.metadata_dir(),
        Some(super::import_metadata_variant(args)),
    )?;
    super::validation::validate_matching_export_org_with_request(
        &mut request_json,
        &mut lookup_cache,
        args,
        resolved_import.metadata_dir(),
        metadata.as_ref(),
        None,
    )?;
    let folder_inventory = if args.ensure_folders {
        super::load_required_folder_inventory(resolved_import.metadata_dir(), metadata.as_ref())?
    } else if args.require_matching_folder_path || args.dry_run {
        load_folder_inventory(resolved_import.metadata_dir(), metadata.as_ref())?
    } else {
        Vec::new()
    };
    let folder_statuses = if args.ensure_folders {
        collect_folder_inventory_statuses_cached(
            &mut request_json,
            &mut lookup_cache,
            &folder_inventory,
        )?
    } else {
        Vec::new()
    };
    let folders_by_uid: BTreeMap<String, FolderInventoryItem> = folder_inventory
        .into_iter()
        .map(|item| (item.uid.clone(), item))
        .collect();
    let discovered_dashboard_files = resolved_import.dashboard_files(metadata.as_ref())?;
    let dashboard_files = {
        #[cfg(feature = "tui")]
        {
            match super::selected_dashboard_files(
                &mut request_json,
                &mut lookup_cache,
                args,
                &resolved_import,
                resolved_import.dashboard_dir(),
                discovered_dashboard_files.clone(),
            )? {
                Some(files) => files,
                None if args.interactive => return Ok(cancelled_preview(args)),
                None => discovered_dashboard_files,
            }
        }
        #[cfg(not(feature = "tui"))]
        {
            super::selected_dashboard_files(
                args,
                &resolved_import,
                resolved_import.dashboard_dir(),
                discovered_dashboard_files.clone(),
            )?
            .unwrap_or(discovered_dashboard_files)
        }
    };
    let mut checks = PreviewChecks::default();
    let effective_replace_existing = args.replace_existing || args.update_existing_only;
    let indexed =
        super::lookup::indexed_folders(args, resolved_import.metadata_dir(), &folders_by_uid)?;
    let advisory_index =
        raw_folder_advisory_index(args, resolved_import.metadata_dir(), &folders_by_uid);
    let mut dashboard_records: Vec<[String; 8]> = Vec::new();
    let mapped = super::apply::datasource_mapping::MappedDashboards::prepare(
        args,
        &dashboard_files,
        resolved_import.metadata_dir(),
        metadata.as_ref(),
    )?;
    mapped.verify_review(args, &lookup_cache)?;
    let mut review = super::fingerprint::Fingerprint::classic(args, &indexed, &folders_by_uid)?;
    let mut seen = BTreeMap::new();
    for dashboard_file in &dashboard_files {
        let document = mapped.load(dashboard_file)?;
        if args.strict_schema || super::fingerprint::supported(args) {
            validate::validate_dashboard_import_document(
                &document,
                dashboard_file,
                args.strict_schema,
                args.target_schema_version,
            )?;
        }
        let document_object =
            value_as_object(&document, "Dashboard payload must be a JSON object.")?;
        let dashboard = extract_dashboard_object(document_object)?;
        let uid = string_field(dashboard, "uid", "");
        super::validation::record_dashboard_uid(&mut seen, &uid, dashboard_file)?;
        if args.missing_only {
            super::lookup::missing_only_uid(&uid)?;
            if super::lookup::fetch_dashboard_if_exists_cached(
                &mut request_json,
                &mut lookup_cache,
                &uid,
            )?
            .is_some()
            {
                dashboard_records.push(build_import_dry_run_record(
                    dashboard_file,
                    &uid,
                    "would-skip-existing",
                    "",
                    "",
                    None,
                    "",
                ));
                continue;
            }
        }
        let source_folder_path = if args.require_matching_folder_path || args.json || args.table {
            Some(super::lookup::resolve_indexed_source_folder_path(
                indexed.get(&uid),
                &document,
                dashboard_file,
                resolved_import.dashboard_dir(),
                &folders_by_uid,
            )?)
        } else {
            None
        };
        let folder_uid_override = determine_import_folder_uid_override_with_request(
            &mut request_json,
            &mut lookup_cache,
            &uid,
            args.import_folder_uid.as_deref(),
            effective_replace_existing,
        )?;
        let payload = build_import_payload(
            &document,
            super::lookup::indexed_folder(
                folder_uid_override.as_deref(),
                args.ensure_folders,
                &indexed,
                &document,
                &uid,
                &folders_by_uid,
                |id| Ok(lookup_cache.folders_by_uid.get(id).cloned().flatten()),
            )?,
            effective_replace_existing,
            &args.import_message,
        )?;
        if !checks.check(
            &payload["dashboard"],
            &uid,
            resolved_import.metadata_dir(),
            &mut request_json,
        )? {
            continue;
        }
        let action = determine_dashboard_import_action_with_request(
            &mut request_json,
            &mut lookup_cache,
            &payload,
            args.replace_existing,
            args.update_existing_only,
        )?;
        let destination_folder_path = if args.require_matching_folder_path {
            resolve_existing_dashboard_folder_path_with_request(
                &mut request_json,
                &mut lookup_cache,
                &uid,
            )?
        } else {
            None
        };
        if args.require_matching_folder_path {
            review.add(&(&source_folder_path, &destination_folder_path))?;
        }
        let (
            folder_paths_match,
            folder_match_reason,
            normalized_source_folder_path,
            normalized_destination_folder_path,
        ) = if args.require_matching_folder_path {
            build_folder_path_match_result(
                source_folder_path.as_deref(),
                destination_folder_path.as_deref(),
                matches!(action, "would-update" | "would-fail-existing"),
                true,
            )
        } else {
            (
                true,
                "",
                source_folder_path.unwrap_or_default(),
                None::<String>,
            )
        };
        let action = apply_folder_path_guard_to_action(action, folder_paths_match);
        let existing_dashboard = if action == "would-create" {
            None
        } else {
            super::lookup::fetch_dashboard_if_exists_cached(
                &mut request_json,
                &mut lookup_cache,
                &uid,
            )?
        };
        review.dashboard(&document, existing_dashboard.as_ref())?;
        let (action, target_reason) = super::compare::reviewed_import_action(
            action,
            &payload,
            existing_dashboard.as_ref(),
            &uid,
        )?;
        let mut reason = folder_match_reason.to_string();
        append_raw_folder_advisory(
            &mut reason,
            args,
            &document,
            &payload,
            &uid,
            action,
            &advisory_index,
        );
        if !target_reason.is_empty() {
            if !reason.is_empty() {
                reason.push_str("; ");
            }
            reason.push_str(&target_reason);
        }
        let needs_dry_run_folder_path = args.table || args.json || args.verbose || args.progress;
        let folder_path = if needs_dry_run_folder_path {
            let prefer_live_folder_path = folder_uid_override.is_some()
                && args.import_folder_uid.is_none()
                && !uid.is_empty();
            resolve_dashboard_import_folder_path_with_request(
                &mut request_json,
                &mut lookup_cache,
                &payload,
                &folders_by_uid,
                prefer_live_folder_path,
            )?
        } else {
            String::new()
        };
        dashboard_records.push(build_import_dry_run_record(
            dashboard_file,
            &uid,
            action,
            &folder_path,
            &normalized_source_folder_path,
            normalized_destination_folder_path.as_deref(),
            &reason,
        ));
    }
    checks.finish()?;
    let token = if routed {
        review.verify(args)?
    } else {
        review.finish(args)?
    };
    Ok((
        ImportDryRunReport {
            mode: describe_dashboard_import_mode(
                args.replace_existing,
                args.update_existing_only,
                args.missing_only,
            )
            .to_string(),
            input_dir: args.input_dir.clone(),
            folder_statuses,
            skipped_missing_count: if args.update_existing_only {
                dashboard_records
                    .iter()
                    .filter(|record| record[2] == "skip-missing")
                    .count()
            } else {
                0
            },
            skipped_folder_mismatch_count: dashboard_records
                .iter()
                .filter(|record| record[2] == "skip-folder-mismatch")
                .count(),
            dashboard_records,
        },
        token,
    ))
}

pub(crate) fn collect_import_dry_run_report_with_client(
    client: &JsonHttpClient,
    args: &ImportArgs,
) -> Result<(ImportDryRunReport, Option<String>)> {
    let resolved_import = super::resolve_import_source(args)?;
    let dashboard_client = DashboardResourceClient::new(client);
    let mut lookup_cache = ImportLookupCache::default();
    let metadata = load_export_metadata(
        resolved_import.metadata_dir(),
        Some(super::import_metadata_variant(args)),
    )?;
    super::validation::validate_matching_export_org_with_client(
        &dashboard_client,
        args,
        resolved_import.metadata_dir(),
        metadata.as_ref(),
        None,
    )?;
    let folder_inventory = if args.ensure_folders {
        super::load_required_folder_inventory(resolved_import.metadata_dir(), metadata.as_ref())?
    } else if args.require_matching_folder_path || args.dry_run {
        load_folder_inventory(resolved_import.metadata_dir(), metadata.as_ref())?
    } else {
        Vec::new()
    };
    let folder_statuses = if args.ensure_folders {
        collect_folder_inventory_statuses_with_client(
            &dashboard_client,
            &mut lookup_cache,
            &folder_inventory,
        )?
    } else {
        Vec::new()
    };
    let folders_by_uid: BTreeMap<String, FolderInventoryItem> = folder_inventory
        .into_iter()
        .map(|item| (item.uid.clone(), item))
        .collect();
    let discovered_dashboard_files = resolved_import.dashboard_files(metadata.as_ref())?;
    let dashboard_files = {
        #[cfg(feature = "tui")]
        {
            match super::selected_dashboard_files(
                &mut |method, path, params, payload| {
                    client.request_json(method, path, params, payload)
                },
                &mut lookup_cache,
                args,
                &resolved_import,
                resolved_import.dashboard_dir(),
                discovered_dashboard_files.clone(),
            )? {
                Some(files) => files,
                None if args.interactive => return Ok(cancelled_preview(args)),
                None => discovered_dashboard_files,
            }
        }
        #[cfg(not(feature = "tui"))]
        {
            super::selected_dashboard_files(
                args,
                &resolved_import,
                resolved_import.dashboard_dir(),
                discovered_dashboard_files.clone(),
            )?
            .unwrap_or(discovered_dashboard_files)
        }
    };
    let mut checks = PreviewChecks::default();
    let effective_replace_existing = args.replace_existing || args.update_existing_only;
    let indexed =
        super::lookup::indexed_folders(args, resolved_import.metadata_dir(), &folders_by_uid)?;
    let advisory_index =
        raw_folder_advisory_index(args, resolved_import.metadata_dir(), &folders_by_uid);
    let mut dashboard_records: Vec<[String; 8]> = Vec::new();
    let mapped = super::apply::datasource_mapping::MappedDashboards::prepare(
        args,
        &dashboard_files,
        resolved_import.metadata_dir(),
        metadata.as_ref(),
    )?;
    mapped.verify_review(args, &lookup_cache)?;
    let mut review = super::fingerprint::Fingerprint::classic(args, &indexed, &folders_by_uid)?;
    let mut seen = BTreeMap::new();
    for dashboard_file in &dashboard_files {
        let document = mapped.load(dashboard_file)?;
        if args.strict_schema || super::fingerprint::supported(args) {
            validate::validate_dashboard_import_document(
                &document,
                dashboard_file,
                args.strict_schema,
                args.target_schema_version,
            )?;
        }
        let document_object =
            value_as_object(&document, "Dashboard payload must be a JSON object.")?;
        let dashboard = extract_dashboard_object(document_object)?;
        let uid = string_field(dashboard, "uid", "");
        super::validation::record_dashboard_uid(&mut seen, &uid, dashboard_file)?;
        if args.missing_only {
            super::lookup::missing_only_uid(&uid)?;
            if super::lookup::fetch_dashboard_if_exists_cached_with_client(
                &dashboard_client,
                &mut lookup_cache,
                &uid,
            )?
            .is_some()
            {
                dashboard_records.push(build_import_dry_run_record(
                    dashboard_file,
                    &uid,
                    "would-skip-existing",
                    "",
                    "",
                    None,
                    "",
                ));
                continue;
            }
        }
        let source_folder_path = if args.require_matching_folder_path || args.json || args.table {
            Some(super::lookup::resolve_indexed_source_folder_path(
                indexed.get(&uid),
                &document,
                dashboard_file,
                resolved_import.dashboard_dir(),
                &folders_by_uid,
            )?)
        } else {
            None
        };
        let folder_uid_override = determine_import_folder_uid_override_with_client(
            &dashboard_client,
            &mut lookup_cache,
            &uid,
            args.import_folder_uid.as_deref(),
            effective_replace_existing,
        )?;
        let payload = build_import_payload(
            &document,
            super::lookup::indexed_folder(
                folder_uid_override.as_deref(),
                args.ensure_folders,
                &indexed,
                &document,
                &uid,
                &folders_by_uid,
                |id| Ok(lookup_cache.folders_by_uid.get(id).cloned().flatten()),
            )?,
            effective_replace_existing,
            &args.import_message,
        )?;
        if !checks.check(
            &payload["dashboard"],
            &uid,
            resolved_import.metadata_dir(),
            |method, path, params, body| dashboard_client.request_json(method, path, params, body),
        )? {
            continue;
        }
        let action = determine_dashboard_import_action_with_client(
            &dashboard_client,
            &mut lookup_cache,
            &payload,
            args.replace_existing,
            args.update_existing_only,
        )?;
        let destination_folder_path = if args.require_matching_folder_path {
            resolve_existing_dashboard_folder_path_with_client(
                &dashboard_client,
                &mut lookup_cache,
                &uid,
            )?
        } else {
            None
        };
        if args.require_matching_folder_path {
            review.add(&(&source_folder_path, &destination_folder_path))?;
        }
        let (
            folder_paths_match,
            folder_match_reason,
            normalized_source_folder_path,
            normalized_destination_folder_path,
        ) = if args.require_matching_folder_path {
            build_folder_path_match_result(
                source_folder_path.as_deref(),
                destination_folder_path.as_deref(),
                matches!(action, "would-update" | "would-fail-existing"),
                true,
            )
        } else {
            (
                true,
                "",
                source_folder_path.unwrap_or_default(),
                None::<String>,
            )
        };
        let action = apply_folder_path_guard_to_action(action, folder_paths_match);
        let existing_dashboard = if action == "would-create" {
            None
        } else {
            super::lookup::fetch_dashboard_if_exists_cached_with_client(
                &dashboard_client,
                &mut lookup_cache,
                &uid,
            )?
        };
        review.dashboard(&document, existing_dashboard.as_ref())?;
        let (action, target_reason) = super::compare::reviewed_import_action(
            action,
            &payload,
            existing_dashboard.as_ref(),
            &uid,
        )?;
        let mut reason = folder_match_reason.to_string();
        append_raw_folder_advisory(
            &mut reason,
            args,
            &document,
            &payload,
            &uid,
            action,
            &advisory_index,
        );
        if !target_reason.is_empty() {
            if !reason.is_empty() {
                reason.push_str("; ");
            }
            reason.push_str(&target_reason);
        }
        let needs_dry_run_folder_path = args.table || args.json || args.verbose || args.progress;
        let folder_path = if needs_dry_run_folder_path {
            let prefer_live_folder_path = folder_uid_override.is_some()
                && args.import_folder_uid.is_none()
                && !uid.is_empty();
            resolve_dashboard_import_folder_path_with_client(
                &dashboard_client,
                &mut lookup_cache,
                &payload,
                &folders_by_uid,
                prefer_live_folder_path,
            )?
        } else {
            String::new()
        };
        dashboard_records.push(build_import_dry_run_record(
            dashboard_file,
            &uid,
            action,
            &folder_path,
            &normalized_source_folder_path,
            normalized_destination_folder_path.as_deref(),
            &reason,
        ));
    }
    checks.finish()?;
    let token = review.finish(args)?;
    Ok((
        ImportDryRunReport {
            mode: describe_dashboard_import_mode(
                args.replace_existing,
                args.update_existing_only,
                args.missing_only,
            )
            .to_string(),
            input_dir: args.input_dir.clone(),
            folder_statuses,
            skipped_missing_count: if args.update_existing_only {
                dashboard_records
                    .iter()
                    .filter(|record| record[2] == "skip-missing")
                    .count()
            } else {
                0
            },
            skipped_folder_mismatch_count: dashboard_records
                .iter()
                .filter(|record| record[2] == "skip-folder-mismatch")
                .count(),
            dashboard_records,
        },
        token,
    ))
}

pub(crate) fn folder_inventory_status_output_lines(
    folder_statuses: &[FolderInventoryStatus],
    no_header: bool,
    json_output: bool,
    table_output: bool,
) {
    if json_output || folder_statuses.is_empty() {
        return;
    }
    if table_output {
        let records: Vec<[String; 6]> = folder_statuses
            .iter()
            .map(build_folder_inventory_dry_run_record)
            .collect();
        for line in render_folder_inventory_dry_run_table(&records, !no_header) {
            println!("{line}");
        }
    } else {
        for status in folder_statuses {
            println!("{}", format_folder_inventory_status_line(status));
        }
    }
}
