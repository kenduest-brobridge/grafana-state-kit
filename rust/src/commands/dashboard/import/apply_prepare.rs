use std::collections::BTreeMap;
use std::path::PathBuf;

use crate::common::{message, Result};
use crate::dashboard::{
    load_export_metadata, load_folder_inventory, ExportMetadata, FolderInventoryItem, ImportArgs,
};

pub(super) struct PreparedImportRun {
    pub(super) mapped: super::datasource_mapping::MappedDashboards,
    pub(super) resolved_import: super::super::LoadedImportSource,
    pub(super) metadata: Option<ExportMetadata>,
    pub(super) folders_by_uid: BTreeMap<String, FolderInventoryItem>,
    pub(super) dashboard_files: Vec<PathBuf>,
    pub(super) skipped_existing: usize,
}

pub(super) fn validate_import_args(args: &ImportArgs) -> Result<()> {
    validate_import_common_args(args)?;
    validate_import_output_columns(args)?;
    validate_resource_v2_import_args(args)?;
    Ok(())
}

pub(in crate::dashboard) fn validate_import_common_args(args: &ImportArgs) -> Result<()> {
    if args.replace_existing && args.update_existing_only {
        return Err(message(
            "--overwrite conflicts with --update-existing-only.",
        ));
    }
    if !args.dry_run && args.replace_existing {
        if args.create_missing_orgs && !args.yes {
            return Err(message(
                "Creating organizations with --overwrite requires --yes. Use --dry-run to preview.",
            ));
        }
        if args.list_columns || args.no_header || !args.output_columns.is_empty() {
            return Err(message(
                "Preview output options with --overwrite require --dry-run.",
            ));
        }
    }
    if args.missing_only
        && (args.replace_existing
            || args.update_existing_only
            || args.interactive
            || args.if_match.is_some()
            || args.backup_dir.is_some()
            || args.require_matching_folder_path
            || args.create_missing_orgs)
    {
        return Err(message("--missing-only requires non-interactive creation without overwrite options, folder matching or organization creation."));
    }
    if args.backup_dir.is_some() {
        if !(args.replace_existing || args.update_existing_only) {
            return Err(message(
                "--backup-dir requires --overwrite or --update-existing-only.",
            ));
        }
        if args.use_export_org && (args.interactive || args.create_missing_orgs) {
            return Err(message("With --backup-dir and --use-export-org, use existing organizations without --interactive or --create-missing-orgs. Preview each organization separately for interactive updates."));
        }
    }
    if let Some(token) = &args.if_match {
        if !super::super::fingerprint::supported(args)
            || token.len() != 64
            || !token.bytes().all(|c| c.is_ascii_hexdigit())
        {
            return Err(message("--if-match requires a non-interactive --overwrite or --update-existing-only import without --create-missing-orgs and a SHA-256 preview fingerprint."));
        }
    }
    super::datasource_mapping::validate_options(args)?;
    if args.table && !args.dry_run {
        return Err(message(
            "--table is only supported with --dry-run for import-dashboard.",
        ));
    }
    if args.json && !args.dry_run {
        return Err(message(
            "--json is only supported with --dry-run for import-dashboard.",
        ));
    }
    if args.output_format.is_some() && !args.dry_run {
        return Err(message(
            "--output-format is only supported with --dry-run for import-dashboard.",
        ));
    }
    if args.table && args.json {
        return Err(message(
            "--table and --json are mutually exclusive for import-dashboard.",
        ));
    }
    if args.no_header && !args.table {
        return Err(message(
            "--no-header is only supported with --dry-run --table for import-dashboard.",
        ));
    }
    if !args.output_columns.is_empty() && !args.table {
        return Err(message(
            "--output-columns is only supported with --dry-run --table or table-like --output-format for import-dashboard.",
        ));
    }
    if args.require_matching_folder_path && args.import_folder_uid.is_some() {
        return Err(message(
            "--require-matching-folder-path cannot be combined with --import-folder-uid.",
        ));
    }
    if args.ensure_folders && args.import_folder_uid.is_some() {
        return Err(message(
            "--ensure-folders cannot be combined with --import-folder-uid.",
        ));
    }
    Ok(())
}

pub(crate) fn validate_import_output_columns(args: &ImportArgs) -> Result<()> {
    if args.output_columns.is_empty() {
        return Ok(());
    }
    let (lane, supported): (&str, &[&str]) =
        if args.input_format == crate::dashboard::DashboardImportInputFormat::ResourceV2 {
            (
                "resource-v2",
                &[
                    "all",
                    "api_version",
                    "namespace",
                    "name",
                    "source_path",
                    "action",
                    "folder",
                    "ownership",
                    "blocker",
                    "changed_fields",
                    "file",
                    "reason",
                ],
            )
        } else {
            (
                "classic",
                &[
                    "all",
                    "uid",
                    "destination",
                    "action",
                    "folder_path",
                    "source_folder_path",
                    "destination_folder_path",
                    "reason",
                    "file",
                ],
            )
        };
    if let Some(column) = args
        .output_columns
        .iter()
        .find(|column| !supported.contains(&column.as_str()))
    {
        return Err(message(format!(
            "--output-columns value {column:?} is not supported for {lane} dashboard import."
        )));
    }
    Ok(())
}

pub(crate) fn validate_resource_v2_import_args(args: &ImportArgs) -> Result<()> {
    if args.input_format != crate::dashboard::DashboardImportInputFormat::ResourceV2 {
        return Ok(());
    }
    let incompatible = [
        (args.org_id.is_some(), "--org-id"),
        (!args.only_org_id.is_empty(), "--only-org-id"),
        (args.create_missing_orgs, "--create-missing-orgs"),
        (args.use_export_org, "--use-export-org"),
        (
            args.require_matching_export_org,
            "--require-matching-export-org",
        ),
        (
            args.require_matching_folder_path,
            "--require-matching-folder-path",
        ),
        (args.ensure_folders, "--ensure-folders"),
        (
            args.target_schema_version.is_some(),
            "--target-schema-version",
        ),
        (args.strict_schema, "--strict-schema"),
    ];
    if let Some((_, flag)) = incompatible.into_iter().find(|(enabled, _)| *enabled) {
        return Err(message(format!(
            "{flag} is not supported with --input-format resource-v2; resource-v2 import is single-namespace and uses native schema validation."
        )));
    }
    Ok(())
}

pub(super) fn prepare_import_run<F>(
    select_dashboard_files: &mut F,
    args: &ImportArgs,
) -> Result<PreparedImportRun>
where
    F: FnMut(&super::super::LoadedImportSource, Vec<PathBuf>) -> Result<Option<Vec<PathBuf>>>,
{
    let resolved_import = super::super::resolve_import_source(args)?;
    let metadata = load_export_metadata(
        resolved_import.metadata_dir(),
        Some(super::super::import_metadata_variant(args)),
    )?;
    let folder_inventory = if args.ensure_folders {
        super::super::load_required_folder_inventory(
            resolved_import.metadata_dir(),
            metadata.as_ref(),
        )?
    } else if args.require_matching_folder_path || args.dry_run {
        load_folder_inventory(resolved_import.metadata_dir(), metadata.as_ref())?
    } else {
        Vec::new()
    };
    let folders_by_uid = folder_inventory
        .into_iter()
        .map(|item| (item.uid.clone(), item))
        .collect::<BTreeMap<String, FolderInventoryItem>>();
    let discovered_dashboard_files = resolved_import.dashboard_files(metadata.as_ref())?;
    let dashboard_files =
        match select_dashboard_files(&resolved_import, discovered_dashboard_files.clone())? {
            Some(selected) => selected,
            None if args.interactive => {
                println!(
                    "{} cancelled.",
                    if args.dry_run {
                        "Interactive dry-run"
                    } else {
                        "Import"
                    }
                );
                return Ok(PreparedImportRun {
                    mapped: Default::default(),
                    resolved_import,
                    metadata,
                    folders_by_uid,
                    dashboard_files: Vec::new(),
                    skipped_existing: 0,
                });
            }
            None => discovered_dashboard_files,
        };
    Ok(PreparedImportRun {
        mapped: super::datasource_mapping::MappedDashboards::prepare(
            args,
            &dashboard_files,
            resolved_import.metadata_dir(),
            metadata.as_ref(),
        )?,
        resolved_import,
        metadata,
        folders_by_uid,
        dashboard_files,
        skipped_existing: 0,
    })
}

#[cfg(test)]
mod backup_args_tests {
    use super::validate_import_common_args;
    use crate::dashboard::dashboard_rust_tests::make_import_args;

    #[test]
    fn routed_if_match_requires_existing_organizations_without_interaction() {
        let mut args = make_import_args("input".into());
        args.use_export_org = true;
        args.if_match = Some("a".repeat(64));
        assert!(validate_import_common_args(&args).is_err());
        args.update_existing_only = true;
        assert!(validate_import_common_args(&args).is_ok());
        args.create_missing_orgs = true;
        assert!(validate_import_common_args(&args).is_err());
        args.create_missing_orgs = false;
        args.interactive = true;
        assert!(validate_import_common_args(&args).is_err());
    }

    #[test]
    fn backup_requires_update_mode_and_existing_orgs_for_routed_imports() {
        let temp = tempfile::tempdir().unwrap();
        let mut args = make_import_args(temp.path().into());
        args.backup_dir = Some(temp.path().join("backup"));
        for dry_run in [false, true] {
            args.dry_run = dry_run;
            assert!(validate_import_common_args(&args).is_err());
            args.replace_existing = true;
            assert!(validate_import_common_args(&args).is_ok());
            args.interactive = true;
            assert!(validate_import_common_args(&args).is_ok());
            args.use_export_org = true;
            assert!(validate_import_common_args(&args).is_err());
            args.interactive = false;
            assert!(validate_import_common_args(&args).is_ok());
            args.create_missing_orgs = true;
            assert!(validate_import_common_args(&args).is_err());
            args.create_missing_orgs = false;
            args.use_export_org = false;
            args.replace_existing = false;
            args.update_existing_only = true;
            assert!(validate_import_common_args(&args).is_ok());
            args.update_existing_only = false;
        }
        assert!(!temp.path().join("backup").exists());
    }
}
