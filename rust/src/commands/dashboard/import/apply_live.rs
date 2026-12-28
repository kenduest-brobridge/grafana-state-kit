use serde_json::Value;

use crate::common::{message, Result};
use crate::dashboard::{
    build_import_payload, extract_dashboard_object, validate, ImportArgs, DEFAULT_UNKNOWN_UID,
};

use super::super::lookup::{
    apply_folder_path_guard_to_action, build_folder_path_match_result, ImportLookupCache,
};
use super::super::render::{format_import_progress_line, format_import_verbose_line};
use super::super::target::{
    build_dashboard_target_review, build_dashboard_target_review_reason,
    dashboard_target_review_is_blocked, dashboard_target_review_is_warning,
    dashboard_target_review_ownership_label,
};
use super::apply_backend::LiveImportBackend;
use super::apply_prepare::PreparedImportRun;

fn review_overwrite(
    live: &Value,
    uid: &str,
) -> Result<super::super::target::DashboardTargetReview> {
    let review = build_dashboard_target_review(live)?;
    if dashboard_target_review_is_blocked(&review) {
        return Err(message(format!(
            "Refusing to overwrite {} dashboard uid={uid}: {}",
            dashboard_target_review_ownership_label(&review),
            build_dashboard_target_review_reason(&review)
        )));
    }
    Ok(review)
}

pub(super) fn review_targets<B: LiveImportBackend>(
    backend: &mut B,
    args: &ImportArgs,
    prepared: &PreparedImportRun,
    lookup_cache: &mut ImportLookupCache,
    indexed: &std::collections::BTreeMap<String, String>,
) -> Result<(super::super::fingerprint::Fingerprint, Vec<Value>)> {
    let mut backup_documents = Vec::new();
    let mut review =
        super::super::fingerprint::Fingerprint::classic(args, indexed, &prepared.folders_by_uid)?;
    for file in &prepared.dashboard_files {
        let document = prepared.mapped.load(file)?;
        // Backup imports pin these documents through the write loop.
        if args.interactive
            && args.backup_dir.is_some()
            && lookup_cache.reviewed_sources.get(file) != Some(&document)
        {
            return Err(message(format!(
                "Dashboard source changed after review: {}. Review it again before importing.",
                file.display()
            )));
        }
        let obj = crate::common::value_as_object(&document, "Expected dashboard object.")?;
        let uid = crate::common::string_field(extract_dashboard_object(obj)?, "uid", "");
        let current = backend.fetch_existing_dashboard(lookup_cache, &uid)?;
        let matches_folder = if args.require_matching_folder_path {
            let source = super::super::lookup::resolve_indexed_source_folder_path(
                indexed.get(&uid),
                &document,
                file,
                prepared.resolved_import.dashboard_dir(),
                &prepared.folders_by_uid,
            )?;
            let destination = backend.resolve_existing_dashboard_folder_path(lookup_cache, &uid)?;
            review.add(&(&source, &destination))?;
            build_folder_path_match_result(
                Some(&source),
                destination.as_deref(),
                current.is_some(),
                true,
            )
            .0
        } else {
            true
        };
        if let Some(live) = current.as_ref().filter(|_| matches_folder) {
            review_overwrite(live, &uid)?;
            super::super::target::target_version(&live["dashboard"], &uid)?;
            if args.backup_dir.is_some() {
                backup_documents.push(live.clone());
            }
        }
        review.dashboard(&document, current.as_ref())?;
    }
    Ok((review, backup_documents))
}

pub(super) fn run_live_import<B: LiveImportBackend>(
    backend: &mut B,
    args: &ImportArgs,
    prepared: &PreparedImportRun,
    lookup_cache: &mut ImportLookupCache,
    requested_org_id: Option<i64>,
) -> Result<usize> {
    let mut progress = crate::common::ImportProgress::new(prepared.dashboard_files.len());
    import_batch(
        backend,
        args,
        prepared,
        lookup_cache,
        &mut progress,
        requested_org_id,
    )
    .inspect_err(|_| progress.report("Dashboard"))
}

fn import_batch<B: LiveImportBackend>(
    backend: &mut B,
    args: &ImportArgs,
    prepared: &PreparedImportRun,
    lookup_cache: &mut ImportLookupCache,
    progress: &mut crate::common::ImportProgress,
    requested_org_id: Option<i64>,
) -> Result<usize> {
    let total = prepared.dashboard_files.len();
    let effective_replace_existing = args.replace_existing || args.update_existing_only;
    let mut imported_count = 0usize;
    let mut unchanged_count = 0usize;
    let mut skipped_missing_count = 0usize;
    let mut skipped_folder_mismatch_count = 0usize;
    let mode = super::super::render::describe_dashboard_import_mode(
        args.replace_existing,
        args.update_existing_only,
    );
    if !args.json {
        println!("Import mode: {}", mode);
    }
    let indexed = super::super::lookup::indexed_folders(
        args,
        prepared.resolved_import.metadata_dir(),
        &prepared.folders_by_uid,
    )?;
    if args.if_match.is_some() || args.backup_dir.is_some() {
        let (review, backup_documents) =
            review_targets(backend, args, prepared, lookup_cache, &indexed)?;
        review.finish(args)?;
        super::super::backup::save(args, backup_documents.iter(), requested_org_id)?;
    }
    for (index, dashboard_file) in prepared.dashboard_files.iter().enumerate() {
        progress.start(index, "");
        let document = prepared.mapped.load(dashboard_file)?;
        if args.strict_schema {
            validate::validate_dashboard_import_document(
                &document,
                dashboard_file,
                true,
                args.target_schema_version,
            )?;
        }
        let document_object =
            crate::common::value_as_object(&document, "Dashboard payload must be a JSON object.")?;
        let dashboard = extract_dashboard_object(document_object)?;
        let uid = crate::common::string_field(dashboard, "uid", "");
        progress.start(index, &uid);
        if (args.interactive || args.if_match.is_some() || args.backup_dir.is_some())
            && effective_replace_existing
            && !uid.is_empty()
        {
            if let Some(reviewed) = lookup_cache.dashboards_by_uid.remove(&uid) {
                let current = backend.fetch_existing_dashboard(lookup_cache, &uid)?;
                use super::super::fingerprint::classic_snapshot;
                if reviewed.as_ref().map(classic_snapshot) != current.as_ref().map(classic_snapshot)
                {
                    return Err(message(format!(
                        "Dashboard uid={uid} changed after review. Review the target again before importing."
                    )));
                }
            }
        }
        let source_folder_path = if args.require_matching_folder_path {
            Some(super::super::lookup::resolve_indexed_source_folder_path(
                indexed.get(&uid),
                &document,
                dashboard_file,
                prepared.resolved_import.dashboard_dir(),
                &prepared.folders_by_uid,
            )?)
        } else {
            None
        };
        let folder_uid_override = backend.determine_import_folder_uid_override(
            lookup_cache,
            &uid,
            args.import_folder_uid.as_deref(),
            effective_replace_existing,
        )?;
        let mut payload = build_import_payload(
            &document,
            super::super::lookup::indexed_folder(
                folder_uid_override.as_deref(),
                args.ensure_folders,
                &indexed,
                &document,
                &uid,
                &prepared.folders_by_uid,
                |id| {
                    if lookup_cache.ensured_folder_uids.contains(id) {
                        return Ok(None);
                    }
                    backend.fetch_folder(lookup_cache, id)
                },
            )?,
            false,
            &args.import_message,
        )?;
        // Only the target revision may authorize an update, never the backup's.
        if let Some(dashboard) = payload["dashboard"].as_object_mut() {
            dashboard.remove("version");
        }
        let action = if args.update_existing_only
            || args.ensure_folders
            || args.require_matching_folder_path
        {
            Some(backend.determine_dashboard_import_action(
                lookup_cache,
                &payload,
                args.replace_existing,
                args.update_existing_only,
            )?)
        } else {
            None
        };
        let destination_folder_path = if args.require_matching_folder_path {
            backend.resolve_existing_dashboard_folder_path(lookup_cache, &uid)?
        } else {
            None
        };
        let (
            folder_paths_match,
            _folder_match_reason,
            normalized_source_folder_path,
            normalized_destination_folder_path,
        ) = if args.require_matching_folder_path {
            build_folder_path_match_result(
                source_folder_path.as_deref(),
                destination_folder_path.as_deref(),
                matches!(action, Some("would-update" | "would-fail-existing")),
                true,
            )
        } else {
            (true, "", String::new(), None::<String>)
        };
        let action =
            action.map(|value| apply_folder_path_guard_to_action(value, folder_paths_match));
        if args.update_existing_only || args.require_matching_folder_path {
            let payload_object = crate::common::value_as_object(
                &payload,
                "Dashboard import payload must be a JSON object.",
            )?;
            let dashboard = payload_object
                .get("dashboard")
                .and_then(Value::as_object)
                .ok_or_else(|| message("Dashboard import payload is missing dashboard."))?;
            let uid = crate::common::string_field(dashboard, "uid", DEFAULT_UNKNOWN_UID);
            if action == Some("would-skip-missing") {
                skipped_missing_count += 1;
                if args.verbose {
                    println!(
                        "Skipped import uid={} dest=missing action=skip-missing file={}",
                        uid,
                        dashboard_file.display()
                    );
                } else if args.progress {
                    println!(
                        "Skipping dashboard {}/{}: {} dest=missing action=skip-missing",
                        index + 1,
                        total,
                        uid
                    );
                }
                continue;
            }
            if action == Some("would-skip-folder-mismatch") {
                skipped_folder_mismatch_count += 1;
                if args.verbose {
                    println!(
                        "Skipped import uid={} dest=exists action=skip-folder-mismatch sourceFolderPath={} destinationFolderPath={} file={}",
                        uid,
                        normalized_source_folder_path,
                        normalized_destination_folder_path.as_deref().unwrap_or("-"),
                        dashboard_file.display()
                    );
                } else if args.progress {
                    println!(
                        "Skipping dashboard {}/{}: {} dest=exists action=skip-folder-mismatch",
                        index + 1,
                        total,
                        uid
                    );
                }
                continue;
            }
        }
        if effective_replace_existing && !uid.is_empty() {
            let existing_dashboard = backend.fetch_existing_dashboard(lookup_cache, &uid)?;
            if let Some(existing_dashboard) = existing_dashboard {
                let review = review_overwrite(&existing_dashboard, &uid)?;
                let target = &existing_dashboard["dashboard"];
                let version = super::super::target::target_version(target, &uid)?;
                if super::super::compare::import_matches_live(&payload, &existing_dashboard)? {
                    unchanged_count += 1;
                    if args.verbose || args.progress {
                        println!(
                            "Skipped import uid={uid} dest=exists action=no_change file={}",
                            dashboard_file.display()
                        );
                    }
                    continue;
                }
                if dashboard_target_review_is_warning(&review) {
                    eprintln!(
                        "Warning: overwriting managed dashboard uid={uid}: {}",
                        build_dashboard_target_review_reason(&review)
                    );
                }
                payload["dashboard"]["id"] = target["id"].clone();
                payload["dashboard"]["version"] = version.into();
            }
        }
        if action == Some("would-fail-existing") {
            return Err(message(format!(
                "Dashboard uid={uid} already exists. Review the target before using --replace-existing."
            )));
        }
        if args.ensure_folders {
            let payload_object = crate::common::value_as_object(
                &payload,
                "Dashboard import payload must be a JSON object.",
            )?;
            let folder_uid = payload_object
                .get("folderUid")
                .and_then(Value::as_str)
                .unwrap_or("");
            if !folder_uid.is_empty() {
                backend.ensure_folder_inventory_entry(
                    lookup_cache,
                    &prepared.folders_by_uid,
                    folder_uid,
                )?;
            }
        }
        backend.import_dashboard(&payload)?;
        progress.acknowledge();
        imported_count += 1;
        if args.verbose {
            println!(
                "{}",
                format_import_verbose_line(dashboard_file, false, None, None, None)
            );
        } else if args.progress {
            println!(
                "{}",
                format_import_progress_line(
                    index + 1,
                    total,
                    &dashboard_file.display().to_string(),
                    false,
                    None,
                    None,
                )
            );
        }
    }
    if unchanged_count > 0 {
        println!("Skipped no_change={unchanged_count}");
    }
    if args.update_existing_only && skipped_missing_count > 0 && skipped_folder_mismatch_count > 0 {
        println!(
            "Imported {} dashboard files from {}; skipped {} missing dashboards and {} folder-mismatched dashboards",
            imported_count,
            args.input_dir.display(),
            skipped_missing_count,
            skipped_folder_mismatch_count
        );
    } else if args.update_existing_only && skipped_missing_count > 0 {
        println!(
            "Imported {} dashboard files from {}; skipped {} missing dashboards",
            imported_count,
            args.input_dir.display(),
            skipped_missing_count
        );
    } else if skipped_folder_mismatch_count > 0 {
        println!(
            "Imported {} dashboard files from {}; skipped {} folder-mismatched dashboards",
            imported_count,
            args.input_dir.display(),
            skipped_folder_mismatch_count
        );
    } else {
        println!(
            "Imported {} dashboard files from {}",
            imported_count,
            args.input_dir.display()
        );
    }
    Ok(imported_count)
}

#[cfg(test)]
#[path = "apply_review_drift_tests.rs"]
mod apply_review_drift_tests;
