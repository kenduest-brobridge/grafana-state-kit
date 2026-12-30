use serde_json::Value;

use crate::common::{message, Result};
use crate::dashboard::{
    build_import_payload, extract_dashboard_object, validate, ImportArgs, DEFAULT_UNKNOWN_UID,
};

use super::super::lookup::{
    apply_folder_path_guard_to_action, build_folder_path_match_result, ImportLookupCache,
};
use super::super::render::{format_import_progress_line, format_import_verbose_line, ImportCounts};
use super::super::target::{
    build_dashboard_target_review, build_dashboard_target_review_reason,
    dashboard_target_review_is_blocked, dashboard_target_review_is_warning,
    dashboard_target_review_ownership_label,
};
use super::apply_backend::LiveImportBackend;
use super::apply_prepare::PreparedImportRun;
use super::OverwriteWarning;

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
) -> Result<(
    super::super::fingerprint::Fingerprint,
    Vec<Value>,
    ImportCounts,
)> {
    let mut backup_documents = Vec::new();
    let mut counts = ImportCounts::default();
    let mut review =
        super::super::fingerprint::Fingerprint::classic(args, indexed, &prepared.folders_by_uid)?;
    for file in &prepared.dashboard_files {
        let document = prepared.mapped.load(file)?;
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
            // Reuse the cached target even when the routed backup was already saved.
            let folder = backend.determine_import_folder_uid_override(
                lookup_cache,
                &uid,
                args.import_folder_uid.as_deref(),
                true,
            )?;
            let payload =
                build_import_payload(&document, folder.as_deref(), false, &args.import_message)?;
            if super::super::compare::import_matches_live(&payload, live)? {
                counts.unchanged += 1;
            } else {
                counts.update += 1;
                if args.backup_dir.is_some() {
                    backup_documents.push(live.clone());
                }
            }
        } else if current.is_some() || args.update_existing_only {
            counts.skip += 1;
        } else {
            counts.create += 1;
        }
        review.dashboard(&document, current.as_ref())?;
    }
    Ok((review, backup_documents, counts))
}

pub(super) fn run_live_import<B: LiveImportBackend>(
    backend: &mut B,
    args: &ImportArgs,
    prepared: &PreparedImportRun,
    lookup_cache: &mut ImportLookupCache,
    original: &ImportArgs,
    warning: &mut OverwriteWarning,
) -> Result<usize> {
    prepared.mapped.verify_review(args, lookup_cache)?;
    let mut progress = crate::common::ImportProgress::new(prepared.dashboard_files.len());
    import_batch(
        backend,
        args,
        prepared,
        lookup_cache,
        &mut progress,
        original,
        warning,
    )
    .inspect_err(|_| {
        if progress.report("Dashboard") {
            super::super::replay::suggest_after_stop(original, args, None);
        }
    })
}

fn recheck_target<B: LiveImportBackend>(
    backend: &mut B,
    cache: &mut ImportLookupCache,
    uid: &str,
    reviewed: Option<&Value>,
) -> Result<()> {
    use super::super::fingerprint::classic_snapshot;
    cache.dashboards_by_uid.remove(uid);
    let current = backend.fetch_existing_dashboard(cache, uid)?;
    if reviewed.map(classic_snapshot) != current.as_ref().map(classic_snapshot) {
        return Err(message(format!(
            "Dashboard uid={uid} changed after review. Review the target again before importing."
        )));
    }
    Ok(())
}

fn import_batch<B: LiveImportBackend>(
    backend: &mut B,
    args: &ImportArgs,
    prepared: &PreparedImportRun,
    lookup_cache: &mut ImportLookupCache,
    progress: &mut crate::common::ImportProgress,
    original: &ImportArgs,
    warning: &mut OverwriteWarning,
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
        args.missing_only,
    );
    if !args.json {
        println!("Import mode: {}", mode);
    }
    let indexed = super::super::lookup::indexed_folders(
        args,
        prepared.resolved_import.metadata_dir(),
        &prepared.folders_by_uid,
    )?;
    let counts = if args.if_match.is_some() || args.backup_dir.is_some() {
        let (review, backup_documents, counts) =
            review_targets(backend, args, prepared, lookup_cache, &indexed)?;
        review.finish(args)?;
        super::super::backup::save(args, backup_documents.iter(), original.org_id)?;
        counts.summary()
    } else if args.missing_only {
        format!("create={total} update=0 skip={}", prepared.skipped_existing)
    } else {
        format!("selected={total} mode={mode}")
    };
    if let Some(id) = args.org_id {
        lookup_cache.current_org_id = Some(id.to_string());
    }
    crate::common::report_import_target(
        "Dashboard",
        &args.common.url,
        lookup_cache.current_org_id.as_deref().unwrap_or("current"),
        &counts,
    );
    for (index, dashboard_file) in prepared.dashboard_files.iter().enumerate() {
        if total > 1 {
            progress.start(index, "");
        }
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
        if total > 1 {
            progress.start(index, &uid);
        }
        if args.missing_only {
            lookup_cache.dashboards_by_uid.remove(&uid);
            if backend
                .fetch_existing_dashboard(lookup_cache, &uid)?
                .is_some()
            {
                println!("Skipped import uid={uid} dest=exists action=skip-existing");
                continue;
            }
        }
        let guarded = args.interactive || args.if_match.is_some() || args.backup_dir.is_some();
        let existing_dashboard = if effective_replace_existing && !uid.is_empty() {
            let reviewed = backend.fetch_existing_dashboard(lookup_cache, &uid)?;
            if guarded {
                recheck_target(backend, lookup_cache, &uid, reviewed.as_ref())?;
            }
            reviewed
        } else {
            None
        };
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
        if let Some(existing_dashboard) = &existing_dashboard {
            let review = review_overwrite(existing_dashboard, &uid)?;
            let target = &existing_dashboard["dashboard"];
            let version = super::super::target::target_version(target, &uid)?;
            if super::super::compare::import_matches_live(&payload, existing_dashboard)? {
                unchanged_count += 1;
                if args.verbose || args.progress {
                    println!(
                        "Skipped import uid={uid} dest=exists action=no_change file={}",
                        dashboard_file.display()
                    );
                }
                continue;
            }
            if !guarded {
                recheck_target(backend, lookup_cache, &uid, Some(existing_dashboard))?;
            }
            if dashboard_target_review_is_warning(&review) {
                eprintln!(
                    "Warning: overwriting managed dashboard uid={uid}: {}",
                    build_dashboard_target_review_reason(&review)
                );
            }
            payload["dashboard"]["id"] = target["id"].clone();
            payload["dashboard"]["version"] = version.into();
            warning.warn_once();
        }
        if action == Some("would-fail-existing") {
            return Err(message(format!(
                "Dashboard uid={uid} already exists. Preview updates with --overwrite --dry-run."
            )));
        }
        if total == 1 {
            progress.start(index, &uid);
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
        let org = lookup_cache.current_org_id.as_deref().unwrap_or("current");
        if existing_dashboard.is_none() {
            super::super::begin_creation("dashboard", org, &uid)?;
        }
        let response = backend.import_dashboard(&payload)?;
        progress.acknowledge();
        if existing_dashboard.is_none() {
            let created_uid = response["uid"]
                .as_str()
                .filter(|s| !s.is_empty())
                .unwrap_or(&uid);
            super::super::record_creation("dashboard", org, created_uid, response["id"].as_u64())?;
        }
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
    super::super::replay::suggest_missing(original, args, skipped_missing_count);
    Ok(imported_count)
}

#[cfg(test)]
#[path = "apply_review_drift_tests.rs"]
mod apply_review_drift_tests;
