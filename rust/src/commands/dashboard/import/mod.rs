//! Import orchestration for dashboards.
//! Loads local export artifacts, computes target orgs, and applies idempotent upsert behavior
//! through the shared dashboard HTTP/auth context.

mod apply;
#[cfg(test)]
mod apply_guard_tests;
mod auto;
mod backup;
pub(super) use auto::verify_export_variant;
pub(super) use backup::select_destination;
pub(crate) mod compare;
mod dry_run;
mod fingerprint;
pub(crate) mod lookup;
mod overwrite_warning;
pub(crate) mod render;
mod replay;
mod resource_v2;
mod resource_v2_apply;
#[cfg(test)]
#[path = "resource_v2_apply_tests.rs"]
mod resource_v2_apply_tests;
mod resource_v2_render;
pub(crate) mod routed;
pub(super) mod single_file;
pub(crate) mod target;
pub(crate) mod validation;

use crate::common::{message, Result};
use std::path::{Path, PathBuf};

fn creation_identity(uid: &str, id: Option<u64>) -> Option<String> {
    if !uid.is_empty()
        && uid.len() <= 253
        && uid
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-' | b'.'))
    {
        Some(uid.to_owned())
    } else {
        id.filter(|id| *id > 0).map(|id| format!("id:{id}"))
    }
}

fn begin_creation(kind: &str, org: &str, uid: &str) -> Result<()> {
    let id = creation_identity(uid, None);
    crate::common::begin_creation(kind, org, id.as_deref().unwrap_or(""))
}

fn record_creation(kind: &str, org: &str, uid: &str, id: Option<u64>) -> Result<()> {
    if let Some(identity) = creation_identity(uid, id) {
        crate::common::record_created(kind, org, &identity)?;
    } else {
        eprintln!("Created {kind} without a usable UID or ID. Check Grafana before recovery.");
    }
    Ok(())
}

fn load_required_folder_inventory(
    input_dir: &Path,
    metadata: Option<&super::ExportMetadata>,
) -> Result<Vec<FolderInventoryItem>> {
    let filename = metadata
        .and_then(|item| item.folders_file.as_deref())
        .unwrap_or(FOLDER_INVENTORY_FILENAME);
    let path = input_dir.join(filename);
    let raw = match std::fs::read_to_string(&path) {
        Ok(raw) => raw,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Err(message(format!(
                "Folder inventory file not found for --ensure-folders: {}. Re-export dashboards with raw folder inventory or omit --ensure-folders.",
                path.display()
            )));
        }
        Err(error) => return Err(error.into()),
    };
    let inventory: Vec<FolderInventoryItem> = serde_json::from_str(&raw)?;
    if inventory.is_empty() {
        return Err(message(format!(
            "Folder inventory is empty for --ensure-folders: {}. Omit --ensure-folders to import dashboards into General.",
            path.display()
        )));
    }
    Ok(inventory)
}

#[cfg(feature = "tui")]
use reqwest::Method;
#[cfg(feature = "tui")]
use serde_json::Value;

#[allow(unused_imports)]
use super::format_folder_inventory_status_line;
#[allow(unused_imports)]
use super::{
    build_http_client_for_org, build_import_payload, discover_dashboard_files,
    extract_dashboard_object, import_dashboard_request_with_request, load_export_metadata,
    load_folder_inventory, load_json_file, validate, DiffArgs, FolderInventoryItem,
    FolderInventoryStatus, FolderInventoryStatusKind, ImportArgs, LoadedDashboardSource,
    DEFAULT_UNKNOWN_UID, FOLDER_INVENTORY_FILENAME, PROVISIONING_EXPORT_SUBDIR, RAW_EXPORT_SUBDIR,
};
#[cfg(feature = "tui")]
pub(super) use apply::datasource_mapping::MappedDashboards;
pub(super) use apply::validate_import_common_args;
pub use apply::{diff_dashboards_with_client, import_dashboards_with_client};
#[allow(unused_imports)]
pub(crate) use apply::{import_dashboards_with_org_clients, import_dashboards_with_request};
#[cfg(test)]
pub(crate) use apply::{validate_import_output_columns, validate_resource_v2_import_args};
#[allow(unused_imports)]
pub(crate) use compare::diff_dashboards_with_request;
#[allow(unused_imports)]
pub(crate) use dry_run::collect_import_dry_run_report_with_request;
#[cfg(all(test, feature = "tui"))]
pub(crate) use render::format_routed_import_target_org_label;
#[allow(unused_imports)]
pub(crate) use render::{
    describe_dashboard_import_mode, format_import_progress_line, format_import_verbose_line,
    format_routed_import_scope_summary_fields, render_folder_inventory_dry_run_table,
    render_import_dry_run_json, render_import_dry_run_table, render_routed_import_org_table,
    ImportDryRunReport,
};
#[cfg(test)]
pub(crate) use resource_v2::{
    dashboard_v2_managed_source, dashboard_v2_resources_equal, discover_dashboard_v2_resources,
    normalize_dashboard_v2_create_payload, normalize_dashboard_v2_update_payload,
};
#[cfg(test)]
pub(crate) use routed::{
    build_routed_import_dry_run_json_with_request, import_dashboards_by_export_org_with_request,
};
#[allow(unused_imports)]
pub(crate) use target::{
    build_dashboard_target_review, build_dashboard_target_review_reason,
    dashboard_target_review_is_blocked, dashboard_target_review_is_warning,
    dashboard_target_review_status_label, DashboardTargetReview,
};
pub(crate) use validation::build_import_auth_context;

pub(crate) struct LoadedImportSource {
    inner: LoadedDashboardSource,
}

impl LoadedImportSource {
    fn dashboard_files(&self, metadata: Option<&super::ExportMetadata>) -> Result<Vec<PathBuf>> {
        let files = dashboard_files_for_import(self.dashboard_dir())?;
        if !files.is_empty() && metadata.is_some_and(|m| m.dashboard_count == 0) {
            return Err(message(format!(
                "Dashboard export metadata reports zero dashboards but {} still contains files.",
                self.dashboard_dir().display()
            )));
        }
        Ok(files)
    }

    pub(crate) fn dashboard_dir(&self) -> &Path {
        &self.inner.resolved.dashboard_dir
    }

    pub(crate) fn metadata_dir(&self) -> &Path {
        &self.inner.resolved.metadata_dir
    }
}

pub(crate) fn resolve_import_source(args: &super::ImportArgs) -> Result<LoadedImportSource> {
    Ok(LoadedImportSource {
        inner: super::load_dashboard_source(&args.input_dir, args.input_format, None, false)?,
    })
}

pub(crate) fn resolve_diff_source(args: &super::DiffArgs) -> Result<LoadedImportSource> {
    if args.input_format == Some(super::DashboardImportInputFormat::ResourceV2) {
        return Err(crate::common::message(
            "Native dashboard diff uses the resource-v2 API directly.",
        ));
    }
    Ok(LoadedImportSource {
        inner: super::load_dashboard_source(
            &args.input_dir,
            args.input_format
                .unwrap_or(super::DashboardImportInputFormat::Raw),
            None,
            false,
        )?,
    })
}

pub(crate) fn import_metadata_variant(args: &super::ImportArgs) -> &'static str {
    super::DashboardSourceKind::from_import_input_format(args.input_format)
        .expected_variant()
        .expect("file-backed dashboard import source kind must map to an export variant")
}

pub(crate) fn dashboard_files_for_import(input_dir: &Path) -> Result<Vec<PathBuf>> {
    super::discover_dashboard_files(input_dir)
}

#[cfg(test)]
#[path = "../import_loaded_source_rust_tests.rs"]
mod import_loaded_source_rust_tests;

fn selected_dashboard_files(
    #[cfg(feature = "tui")] request_json: &mut impl FnMut(
        Method,
        &str,
        &[(String, String)],
        Option<&Value>,
    ) -> Result<Option<Value>>,
    #[cfg(feature = "tui")] lookup_cache: &mut lookup::ImportLookupCache,
    args: &super::ImportArgs,
    resolved_import: &LoadedImportSource,
    dashboard_root: &Path,
    dashboard_files: Vec<PathBuf>,
) -> Result<Option<Vec<PathBuf>>> {
    #[cfg(feature = "tui")]
    {
        let Some(selected_files) = super::import_interactive::select_import_dashboard_files(
            request_json,
            lookup_cache,
            args,
            resolved_import,
            dashboard_files.as_slice(),
        )?
        else {
            return Ok(None);
        };
        let known_files = dashboard_files
            .iter()
            .filter_map(|path| {
                path.strip_prefix(dashboard_root)
                    .ok()
                    .map(|relative| (relative.to_path_buf(), path.clone()))
            })
            .collect::<std::collections::BTreeMap<PathBuf, PathBuf>>();
        let filtered: Vec<PathBuf> = selected_files
            .into_iter()
            .filter_map(|path| known_files.get(&path).cloned())
            .collect();
        if filtered.is_empty() {
            return Err(message(
                "Dashboard import interactive selection did not pick any valid dashboard files.",
            ));
        }
        Ok(Some(filtered))
    }
    #[cfg(not(feature = "tui"))]
    {
        if args.interactive {
            return super::tui_not_built("import --interactive");
        }
        let _ = args;
        let _ = resolved_import;
        let _ = dashboard_root;
        let _ = dashboard_files;
        Ok(None)
    }
}
