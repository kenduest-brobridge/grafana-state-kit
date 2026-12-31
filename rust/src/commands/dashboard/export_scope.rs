use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use reqwest::Method;
use serde_json::{Map, Value};

use crate::common::{message, string_field, Result};
use crate::dashboard::files::check_dashboard_artifact;
use crate::dashboard::{DashboardIndexItem, DatasourceInventoryItem, FolderInventoryItem};

use super::super::export_prompt::build_external_export_document_with_library_panels;
use super::super::history::{
    build_dashboard_history_export_document_from_current_with_request,
    build_dashboard_history_export_document_from_current_with_version_fetcher,
    DashboardHistoryExportDocument, DashboardHistoryExportVersion,
};
use super::super::list::{
    attach_dashboard_org_metadata, collect_dashboard_ownership_provenance,
    collect_dashboard_source_metadata, fetch_current_org_with_request,
};
use super::super::{
    build_dashboard_index_item, build_datasource_catalog, build_datasource_inventory_record,
    build_export_metadata, build_preserved_web_import_document,
    build_root_export_index_with_resources, build_variant_index,
    collect_folder_inventory_with_request, fetch_dashboard_with_request,
    list_dashboard_summaries_with_request, list_datasources_with_request, ExportArgs,
    ExportOrgSummary, RootExportIndex, CLASSIC_EXPORT_SUBDIR, DASHBOARD_PERMISSION_BUNDLE_FILENAME,
    DATASOURCE_INVENTORY_FILENAME, DEFAULT_UNKNOWN_UID, EXPORT_METADATA_FILENAME,
    FOLDER_INVENTORY_FILENAME, PROMPT_EXPORT_SUBDIR, PROVISIONING_EXPORT_SUBDIR, RAW_EXPORT_SUBDIR,
    RESOURCE_OBJECTS_SUBDIR, RESOURCE_V1_EXPORT_SUBDIR, RESOURCE_V2_EXPORT_SUBDIR,
};
use super::export_paths::{
    build_export_variant_dirs, build_folder_paths_by_inventory_key,
    build_history_version_output_path, build_output_path, build_output_path_with_folder_path,
    export_folder_inventory_key,
};
use super::export_render::{format_export_progress_line, format_export_verbose_line};
use super::{
    build_all_orgs_output_dir, build_permission_bundle_document, build_provisioning_config,
    build_used_datasource_summaries, collect_library_panel_exports_with_request,
    collect_permission_export_documents, collect_permission_export_documents_with_fetcher,
    write_yaml_document, PermissionExportTarget,
};

use super::ExportBatch;
#[path = "export_scope/native.rs"]
mod native;
use native::{NativeExport, NativeLane};
#[cfg(test)]
#[path = "export_scope/resource_empty_tests.rs"]
mod resource_empty_tests;

use super::export_resource::{
    build_resource_export_metadata, build_resource_index_entry, build_resource_output_path,
    dashboard_resource_export_document, dashboard_resource_namespace,
    discover_resource_lanes_with_request, fetch_dashboard_resource_with_request,
    list_dashboard_resources_with_request, selected_resource_lanes,
    validate_portable_v2_export_args, validate_portable_v2_served_lanes, ResourceExportLane,
};

pub(crate) struct ScopeExportResult {
    pub(super) batch: ExportBatch,
    pub(crate) exported_count: usize,
    pub(crate) root_index: Option<RootExportIndex>,
    pub(crate) org_summary: Option<ExportOrgSummary>,
}

fn single_version_history_document(
    source: &DashboardHistoryExportDocument,
    version: &DashboardHistoryExportVersion,
) -> DashboardHistoryExportDocument {
    DashboardHistoryExportDocument {
        kind: source.kind.clone(),
        schema_version: source.schema_version,
        tool_version: source.tool_version.clone(),
        dashboard_uid: source.dashboard_uid.clone(),
        current_version: source.current_version,
        current_title: source.current_title.clone(),
        version_count: 1,
        versions: vec![version.clone()],
    }
}

fn export_path_key(path: &Path) -> PathBuf {
    if cfg!(any(target_os = "macos", windows)) {
        PathBuf::from(path.to_string_lossy().to_ascii_lowercase())
    } else {
        path.to_owned()
    }
}

fn reserve_export_path(
    paths: &mut BTreeMap<PathBuf, String>,
    path: &Path,
    uid: &str,
) -> Result<()> {
    let key = export_path_key(path);
    if let Some(previous) = paths.insert(key, uid.to_owned()) {
        return Err(message(format!(
            "Dashboards {previous:?} and {uid:?} use the same export path: {}. Export them separately.",
            path.display()
        )));
    }
    Ok(())
}

fn clean_stale_history_version_files(
    batch: &mut ExportBatch,
    version_dir: &std::path::Path,
    retained: &[DashboardHistoryExportVersion],
) -> Result<()> {
    if !version_dir.is_dir() {
        return Ok(());
    }
    for entry in fs::read_dir(version_dir)? {
        let entry = entry?;
        if !entry.file_type()?.is_file() {
            continue;
        }
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|value| value.to_str()) else {
            continue;
        };
        let Some(version) = name
            .strip_prefix('v')
            .and_then(|s| s.strip_suffix(".history.json"))
            .and_then(|s| s.parse::<i64>().ok())
        else {
            continue;
        };
        if version > 0
            && name == format!("v{version}.history.json")
            && !retained.iter().any(|v| v.version == version)
        {
            batch.remove_history(path)?;
        }
    }
    Ok(())
}

pub(crate) fn export_dashboards_in_scope_with_request<F>(
    request_json: &mut F,
    args: &ExportArgs,
    org: Option<&Map<String, Value>>,
    org_id_override: Option<i64>,
) -> Result<ScopeExportResult>
where
    F: FnMut(Method, &str, &[(String, String)], Option<&Value>) -> Result<Option<Value>>,
{
    export_dashboards_in_scope_with_optional_fetchers(
        request_json,
        args,
        org,
        org_id_override,
        Option::<&fn(&PermissionExportTarget) -> Result<Vec<Map<String, Value>>>>::None,
        Option::<&fn(&str, i64) -> Result<Map<String, Value>>>::None,
        1,
    )
}

pub(crate) fn export_dashboards_in_scope_with_fetchers<F, P, H>(
    request_json: &mut F,
    args: &ExportArgs,
    org: Option<&Map<String, Value>>,
    org_id_override: Option<i64>,
    permission_fetcher: &P,
    history_version_fetcher: &H,
    history_concurrency: usize,
) -> Result<ScopeExportResult>
where
    F: FnMut(Method, &str, &[(String, String)], Option<&Value>) -> Result<Option<Value>>,
    P: Fn(&PermissionExportTarget) -> Result<Vec<Map<String, Value>>> + Sync,
    H: Fn(&str, i64) -> Result<Map<String, Value>> + Sync,
{
    export_dashboards_in_scope_with_optional_fetchers(
        request_json,
        args,
        org,
        org_id_override,
        Some(permission_fetcher),
        Some(history_version_fetcher),
        history_concurrency,
    )
}

fn export_dashboards_in_scope_with_optional_fetchers<F, P, H>(
    request_json: &mut F,
    args: &ExportArgs,
    org: Option<&Map<String, Value>>,
    org_id_override: Option<i64>,
    permission_fetcher: Option<&P>,
    history_version_fetcher: Option<&H>,
    history_concurrency: usize,
) -> Result<ScopeExportResult>
where
    F: FnMut(Method, &str, &[(String, String)], Option<&Value>) -> Result<Option<Value>>,
    P: Fn(&PermissionExportTarget) -> Result<Vec<Map<String, Value>>> + Sync,
    H: Fn(&str, i64) -> Result<Map<String, Value>> + Sync,
{
    validate_portable_v2_export_args(args)?;
    let requested_resource_lanes = selected_resource_lanes(args.resource_format)?;
    let has_classic_export = !(args.without_dashboard_raw
        && args.without_dashboard_prompt
        && args.without_dashboard_provisioning);
    if !has_classic_export && requested_resource_lanes.is_empty() {
        return Err(message(
            "Nothing to export. Remove one of --without-raw, --without-prompt, or --without-provisioning, or set --resource-format.",
        ));
    }
    if !has_classic_export && args.resource_namespace.is_none() {
        return Err(message(
            "Resource-only export requires --resource-namespace so it can use App Platform APIs without resolving the current Grafana org.",
        ));
    }
    let mut scoped_request = |method: Method,
                              path: &str,
                              params: &[(String, String)],
                              payload: Option<&Value>|
     -> Result<Option<Value>> {
        let mut scoped_params = params.to_vec();
        if let Some(org_id) = org_id_override {
            scoped_params.push(("orgId".to_string(), org_id.to_string()));
        }
        request_json(method, path, &scoped_params, payload)
    };
    if let Some(uid) = args.single.dashboard_uid.as_deref() {
        return super::export_share::export_single(&mut scoped_request, args, uid);
    }
    let resource_only_explicit_namespace =
        !has_classic_export && args.resource_namespace.as_deref().is_some();
    let current_org = if resource_only_explicit_namespace {
        org.cloned().unwrap_or_else(|| {
            let mut fallback = Map::new();
            fallback.insert(
                "id".to_string(),
                Value::String(
                    org_id_override
                        .map(|value| value.to_string())
                        .unwrap_or_else(|| DEFAULT_UNKNOWN_UID.to_string()),
                ),
            );
            fallback.insert(
                "name".to_string(),
                Value::String(args.resource_namespace.clone().unwrap_or_default()),
            );
            fallback
        })
    } else {
        match org {
            Some(org) => org.clone(),
            None => fetch_current_org_with_request(&mut scoped_request)?,
        }
    };
    let current_org_name = string_field(&current_org, "name", "org");
    let current_org_id = current_org
        .get("id")
        .map(|value| match value {
            Value::String(text) => text.clone(),
            _ => value.to_string(),
        })
        .unwrap_or_else(|| DEFAULT_UNKNOWN_UID.to_string());
    let scope_output_dir = if args.all_orgs {
        build_all_orgs_output_dir(&args.output_dir, &current_org)
    } else {
        args.output_dir.clone()
    };
    let family_layout = !requested_resource_lanes.is_empty();
    let classic_output_dir = if family_layout {
        scope_output_dir.join(CLASSIC_EXPORT_SUBDIR)
    } else {
        scope_output_dir.clone()
    };
    let (raw_dir, prompt_dir, provisioning_dir) = build_export_variant_dirs(&classic_output_dir);
    let history_dir = classic_output_dir.join("history");
    let resource_v1_dir = scope_output_dir.join(RESOURCE_V1_EXPORT_SUBDIR);
    let resource_v1_objects_dir = resource_v1_dir.join(RESOURCE_OBJECTS_SUBDIR);
    let resource_v2_dir = scope_output_dir.join(RESOURCE_V2_EXPORT_SUBDIR);
    let resource_v2_objects_dir = resource_v2_dir.join(RESOURCE_OBJECTS_SUBDIR);
    let provisioning_dashboards_dir = provisioning_dir.join("dashboards");
    let provisioning_config_dir = provisioning_dir.join("provisioning");
    let namespace = args
        .resource_namespace
        .clone()
        .unwrap_or_else(|| dashboard_resource_namespace(&current_org_id));
    if !has_classic_export {
        let resource_exports = list_dashboard_resources_with_request(
            &mut scoped_request,
            args.resource_format,
            &namespace,
            args.page_size,
        )?;
        validate_portable_v2_served_lanes(
            args.portable_v2,
            &resource_exports
                .iter()
                .map(|(lane, _)| *lane)
                .collect::<Vec<_>>(),
        )?;
        if resource_exports.is_empty() {
            return Err(message(
                "None of the requested dashboard resource API versions are served by this Grafana instance.",
            ));
        }
        return export_resource_only_dashboards_in_scope(
            args,
            &current_org_name,
            &current_org_id,
            &scope_output_dir,
            resource_exports,
        );
    }
    let resource_lanes = discover_resource_lanes_with_request(
        &mut scoped_request,
        args.resource_format,
        &namespace,
    )?;
    validate_portable_v2_served_lanes(args.portable_v2, &resource_lanes)?;
    let mut lanes: Vec<_> = resource_lanes.into_iter().map(NativeLane::new).collect();
    let datasource_list = list_datasources_with_request(&mut scoped_request)?;
    let datasource_inventory = datasource_list
        .iter()
        .map(|datasource| build_datasource_inventory_record(datasource, &current_org))
        .collect::<Vec<_>>();
    let datasource_catalog = build_datasource_catalog(&datasource_list);

    let summaries = list_dashboard_summaries_with_request(&mut scoped_request, args.page_size)?;
    if summaries.is_empty() {
        for directory in [
            &raw_dir,
            &prompt_dir,
            &provisioning_dashboards_dir,
            &resource_v1_objects_dir,
            &resource_v2_objects_dir,
        ] {
            if directory.is_dir() {
                let mut existing = Vec::new();
                super::super::files::collect_dashboard_json_files(directory, &mut existing)?;
                if !existing.is_empty() {
                    return Err(message(format!(
                        "Cannot export an empty dashboard set over existing dashboard files in {}. Use an empty output directory.",
                        directory.display()
                    )));
                }
            }
        }
    }
    let summaries = attach_dashboard_org_metadata(&summaries, &current_org);
    let folder_inventory = collect_folder_inventory_with_request(&mut scoped_request, &summaries)?;
    let folder_paths_by_key = build_folder_paths_by_inventory_key(&folder_inventory);
    preflight_classic(args, &classic_output_dir, &summaries, &folder_paths_by_key)?;
    let mut batch = ExportBatch::new(&args.output_dir, args.dry_run);
    let native = NativeExport {
        args,
        output: &scope_output_dir,
        org: &current_org_name,
        org_id: &current_org_id,
        namespace: &namespace,
        folders: &folder_paths_by_key,
    };
    native.preflight_mixed(&mut scoped_request, &summaries, &mut lanes)?;
    if !args.without_dashboard_raw {
        batch.directory(&raw_dir)?;
    }
    if !args.without_dashboard_prompt {
        batch.directory(&prompt_dir)?;
    }
    if !args.without_dashboard_provisioning {
        batch.directory(&provisioning_dashboards_dir)?;
        batch.directory(&provisioning_config_dir)?;
    }
    if args.include_history {
        batch.directory(&history_dir)?;
    }
    let permission_documents = if args.without_dashboard_raw || args.dry_run {
        Vec::new()
    } else if let Some(permission_fetcher) = permission_fetcher {
        collect_permission_export_documents_with_fetcher(
            &summaries,
            &folder_inventory,
            permission_fetcher,
        )?
    } else {
        collect_permission_export_documents(&mut scoped_request, &summaries, &folder_inventory)?
    };

    let mut exported_count = 0;
    let mut index_items = Vec::new();
    let mut used_source_names = BTreeSet::new();
    let mut used_source_uids = BTreeSet::new();
    let total = summaries.len();
    for (index, summary) in summaries.into_iter().enumerate() {
        let uid = string_field(&summary, "uid", "");
        if uid.is_empty() {
            continue;
        }
        if !args.verbose && args.progress {
            println!(
                "{}",
                format_export_progress_line(index + 1, total, &uid, args.dry_run)
            );
        }
        let payload = fetch_dashboard_with_request(&mut scoped_request, &uid)?;
        if payload["dashboard"]["uid"].as_str() != Some(uid.as_str()) {
            return Err(message(format!(
                "Classic dashboard UID does not match requested UID `{uid}`."
            )));
        }
        let ownership = collect_dashboard_ownership_provenance(&payload)?;
        let (source_names, source_uids) =
            collect_dashboard_source_metadata(&payload, &datasource_catalog)?;
        used_source_names.extend(source_names);
        used_source_uids.extend(source_uids);
        if args.include_history {
            let history_document = match history_version_fetcher {
                Some(fetcher) => {
                    build_dashboard_history_export_document_from_current_with_version_fetcher(
                        &mut scoped_request,
                        &uid,
                        20,
                        &payload,
                        |version| fetcher(&uid, version),
                        history_concurrency,
                    )?
                }
                None => build_dashboard_history_export_document_from_current_with_request(
                    &mut scoped_request,
                    &uid,
                    20,
                    &payload,
                )?,
            };
            let version_dir = history_dir.join(crate::common::sanitize_path_component(&uid));
            if history_dir.is_symlink() || version_dir.is_symlink() {
                return Err(message(format!(
                    "Refusing symbolic link in dashboard history path for {uid:?}."
                )));
            }
            for version in &history_document.versions {
                let history_path =
                    build_history_version_output_path(&history_dir, &uid, version.version);
                batch.json(
                    &single_version_history_document(&history_document, version),
                    &history_path,
                    args.overwrite,
                )?;
                if args.verbose {
                    batch.confirm_on_success(format_export_verbose_line(
                        "history",
                        &uid,
                        &history_path,
                        args.dry_run,
                    ));
                }
            }
            if args.overwrite && !history_document.versions.is_empty() {
                clean_stale_history_version_files(
                    &mut batch,
                    &version_dir,
                    &history_document.versions,
                )?;
            }
        }
        let mut item = build_dashboard_index_item(&summary, &uid);
        let folder_path = export_folder_inventory_key(&summary)
            .and_then(|key| folder_paths_by_key.get(&key))
            .map(String::as_str);
        item.folder_path = folder_path.unwrap_or("").to_string();
        item.ownership = ownership.ownership;
        item.provenance = ownership.provenance;
        if !args.without_dashboard_raw {
            let raw_document = build_preserved_web_import_document(&payload)?;
            let raw_path =
                build_output_path_with_folder_path(&raw_dir, &summary, folder_path, args.flat);
            batch.json(&raw_document, &raw_path, args.overwrite)?;
            if args.verbose {
                batch.confirm_on_success(format_export_verbose_line(
                    "raw",
                    &uid,
                    &raw_path,
                    args.dry_run,
                ));
            }
            item.raw_path = Some(raw_path.display().to_string());
        }
        if !args.without_dashboard_prompt {
            let (library_panel_exports, library_panel_warnings) =
                collect_library_panel_exports_with_request(&mut scoped_request, &payload)?;
            for warning in library_panel_warnings {
                eprintln!("Dashboard export prompt warning: {warning}");
            }
            let prompt_document = build_external_export_document_with_library_panels(
                &payload,
                &datasource_catalog,
                Some(&library_panel_exports),
            )?;
            let prompt_path =
                build_output_path_with_folder_path(&prompt_dir, &summary, folder_path, args.flat);
            batch.json(&prompt_document, &prompt_path, args.overwrite)?;
            if args.verbose {
                batch.confirm_on_success(format_export_verbose_line(
                    "prompt",
                    &uid,
                    &prompt_path,
                    args.dry_run,
                ));
            }
            item.prompt_path = Some(prompt_path.display().to_string());
        }
        if !args.without_dashboard_provisioning {
            let provisioning_document = build_preserved_web_import_document(&payload)?;
            let provisioning_path =
                build_output_path(&provisioning_dashboards_dir, &summary, false);
            batch.json(&provisioning_document, &provisioning_path, args.overwrite)?;
            if args.verbose {
                batch.confirm_on_success(format_export_verbose_line(
                    "provisioning",
                    &uid,
                    &provisioning_path,
                    args.dry_run,
                ));
            }
            item.provisioning_path = Some(provisioning_path.display().to_string());
        }
        for lane in &mut lanes {
            let document = lane.fetch(&native, &mut scoped_request, &uid)?;
            lane.write(&mut batch, args, document, &mut item)?;
        }
        exported_count += 1;
        index_items.push(item);
    }

    let classic = write_classic_indexes(
        &mut batch,
        args,
        &classic_output_dir,
        (&current_org_name, &current_org_id),
        &index_items,
        &folder_inventory,
        &datasource_inventory,
        &permission_documents,
    )?;
    let (resource_v1_index_path, resource_v2_index_path) =
        native.write_indexes(&mut batch, &lanes)?;
    let root_index = build_root_export_index_with_resources(
        &index_items,
        classic.raw.as_deref(),
        classic.prompt.as_deref(),
        classic.provisioning.as_deref(),
        resource_v1_index_path.as_deref(),
        resource_v2_index_path.as_deref(),
        &folder_inventory,
    );
    let used_datasources = build_used_datasource_summaries(
        &datasource_inventory,
        &used_source_names,
        &used_source_uids,
    );
    let org_summary = ExportOrgSummary {
        org: current_org_name.clone(),
        org_id: current_org_id.clone(),
        dashboard_count: index_items.len() as u64,
        datasource_count: Some(datasource_inventory.len() as u64),
        used_datasource_count: Some(used_datasources.len() as u64),
        used_datasources: Some(used_datasources),
        output_dir: if args.all_orgs {
            Some(scope_output_dir.display().to_string())
        } else {
            None
        },
    };
    write_root_index(
        &mut batch,
        args,
        &scope_output_dir,
        &current_org_name,
        &current_org_id,
        &root_index,
    )?;
    if !args.all_orgs {
        std::mem::take(&mut batch).publish()?;
    }
    Ok(ScopeExportResult {
        batch,
        exported_count,
        root_index: Some(root_index),
        org_summary: Some(org_summary),
    })
}

pub(super) fn check_index_paths(dir: &Path) -> Result<()> {
    check_dashboard_artifact(&dir.join("index.json"), true)?;
    check_dashboard_artifact(&dir.join(EXPORT_METADATA_FILENAME), true)?;
    Ok(())
}

struct ClassicIndexes {
    raw: Option<PathBuf>,
    prompt: Option<PathBuf>,
    provisioning: Option<PathBuf>,
}

#[allow(clippy::too_many_arguments)]
fn write_classic_indexes(
    batch: &mut ExportBatch,
    args: &ExportArgs,
    output: &Path,
    (org, org_id): (&str, &str),
    items: &[DashboardIndexItem],
    folders: &[FolderInventoryItem],
    datasources: &[DatasourceInventoryItem],
    permissions: &[Value],
) -> Result<ClassicIndexes> {
    let (raw_dir, prompt_dir, provisioning_dir) = build_export_variant_dirs(output);
    let write_variant = |batch: &mut ExportBatch,
                         disabled: bool,
                         dir: &Path,
                         variant: &str,
                         format: &str,
                         select: fn(&DashboardIndexItem) -> Option<&str>|
     -> Result<Option<PathBuf>> {
        if disabled {
            return Ok(None);
        }
        let index_path = dir.join("index.json");
        let entries = build_variant_index(items, select, format);
        let metadata_path = dir.join(EXPORT_METADATA_FILENAME);
        let raw = variant == RAW_EXPORT_SUBDIR;
        batch.index(&entries, &index_path)?;
        batch.index(
            &build_export_metadata(
                variant,
                entries.len(),
                Some(format),
                raw.then_some(FOLDER_INVENTORY_FILENAME),
                raw.then_some(DATASOURCE_INVENTORY_FILENAME),
                raw.then_some(DASHBOARD_PERMISSION_BUNDLE_FILENAME),
                Some(org),
                Some(org_id),
                None,
                "live",
                Some(&args.common.url),
                None,
                args.common.profile.as_deref(),
                dir,
                &metadata_path,
            ),
            &metadata_path,
        )?;
        Ok(Some(index_path))
    };
    let raw = write_variant(
        batch,
        args.without_dashboard_raw,
        &raw_dir,
        RAW_EXPORT_SUBDIR,
        "grafana-web-import-preserve-uid",
        |item| item.raw_path.as_deref(),
    )?;
    if raw.is_some() {
        batch.index(&folders, &raw_dir.join(FOLDER_INVENTORY_FILENAME))?;
        batch.index(&datasources, &raw_dir.join(DATASOURCE_INVENTORY_FILENAME))?;
        batch.index(
            &build_permission_bundle_document(permissions),
            &raw_dir.join(DASHBOARD_PERMISSION_BUNDLE_FILENAME),
        )?;
    }
    let prompt = write_variant(
        batch,
        args.without_dashboard_prompt,
        &prompt_dir,
        PROMPT_EXPORT_SUBDIR,
        "grafana-web-import-with-datasource-inputs",
        |item| item.prompt_path.as_deref(),
    )?;
    let provisioning = write_variant(
        batch,
        args.without_dashboard_provisioning,
        &provisioning_dir,
        PROVISIONING_EXPORT_SUBDIR,
        "grafana-file-provisioning-dashboard",
        |item| item.provisioning_path.as_deref(),
    )?;
    if provisioning.is_some() {
        let config_path = provisioning_dir.join("provisioning/dashboards.yaml");
        // The default provider path must be absolute even before publication.
        let dashboards = match &args.provisioning_provider_path {
            Some(path) => path.clone(),
            None => {
                let path = std::path::absolute(provisioning_dir.join("dashboards"))?;
                let parent = path
                    .ancestors()
                    .find(|ancestor| ancestor.exists())
                    .ok_or_else(|| message("Cannot resolve dashboard provisioning path."))?;
                parent
                    .canonicalize()?
                    .join(path.strip_prefix(parent).unwrap())
            }
        };
        write_yaml_document(
            batch,
            &build_provisioning_config(
                args.provisioning_provider_org_id
                    .unwrap_or_else(|| org_id.parse::<i64>().unwrap_or(1)),
                &args.provisioning_provider_name,
                &dashboards,
                args.provisioning_provider_disable_deletion,
                args.provisioning_provider_allow_ui_updates,
                args.provisioning_provider_update_interval_seconds,
            ),
            &config_path,
            args.overwrite,
        )?;
    }
    Ok(ClassicIndexes {
        raw,
        prompt,
        provisioning,
    })
}

fn write_root_index(
    batch: &mut ExportBatch,
    args: &ExportArgs,
    scope_output_dir: &Path,
    current_org_name: &str,
    current_org_id: &str,
    root_index: &RootExportIndex,
) -> Result<()> {
    batch.index(root_index, &scope_output_dir.join("index.json"))?;
    batch.index(
        &build_export_metadata(
            "root",
            root_index.items.len(),
            None,
            None,
            None,
            None,
            Some(current_org_name),
            Some(current_org_id),
            None,
            "live",
            Some(&args.common.url),
            None,
            args.common.profile.as_deref(),
            scope_output_dir,
            &scope_output_dir.join(EXPORT_METADATA_FILENAME),
        ),
        &scope_output_dir.join(EXPORT_METADATA_FILENAME),
    )?;
    Ok(())
}

fn preflight_classic(
    args: &ExportArgs,
    output: &Path,
    summaries: &[Map<String, Value>],
    folder_paths_by_key: &BTreeMap<String, String>,
) -> Result<()> {
    let (raw_dir, prompt_dir, provisioning_dir) = build_export_variant_dirs(output);
    let provisioning_dashboards_dir = provisioning_dir.join("dashboards");
    let history_dir = output.join("history");
    // Check known destinations before --overwrite can replace an earlier dashboard.
    let mut paths = BTreeMap::new();
    for summary in summaries {
        let uid = string_field(summary, "uid", "");
        if uid.is_empty() {
            continue;
        }
        if !args.without_dashboard_raw || !args.without_dashboard_prompt {
            let folder = export_folder_inventory_key(summary)
                .and_then(|key| folder_paths_by_key.get(&key))
                .map(String::as_str);
            let base = if args.without_dashboard_raw {
                &prompt_dir
            } else {
                &raw_dir
            };
            let path = build_output_path_with_folder_path(base, summary, folder, args.flat);
            reserve_export_path(&mut paths, &path, &uid)?;
        }
        if !args.without_dashboard_provisioning {
            let path = build_output_path(&provisioning_dashboards_dir, summary, false);
            reserve_export_path(&mut paths, &path, &uid)?;
        }
        if args.include_history {
            let path = history_dir.join(crate::common::sanitize_path_component(&uid));
            ExportBatch::check_directory(&path)?;
            reserve_export_path(&mut paths, &path, &uid)?;
        }
    }
    Ok(())
}

fn export_resource_only_dashboards_in_scope(
    args: &ExportArgs,
    current_org_name: &str,
    current_org_id: &str,
    scope_output_dir: &Path,
    resource_exports: Vec<(ResourceExportLane, Vec<Value>)>,
) -> Result<ScopeExportResult> {
    let mut batch = ExportBatch::new(&args.output_dir, args.dry_run);
    let native = NativeExport {
        args,
        output: scope_output_dir,
        org: current_org_name,
        org_id: current_org_id,
        namespace: args.resource_namespace.as_deref().unwrap_or_default(),
        folders: &BTreeMap::new(),
    };
    let mut collections = Vec::new();
    for (lane, resources) in resource_exports {
        collections.push((lane, native.preflight_collection(lane, resources)?));
    }

    let mut index_items = Vec::new();
    let mut item_positions = BTreeMap::new();
    let mut lanes = Vec::new();
    for (lane, documents) in collections {
        let mut output = NativeLane::new(lane);
        for document in documents {
            let entry = &document.entry;
            let position = *item_positions.entry(entry.name.clone()).or_insert_with(|| {
                let mut summary = Map::new();
                summary.insert("uid".to_string(), Value::String(entry.name.clone()));
                summary.insert("title".to_string(), Value::String(entry.title.clone()));
                summary.insert(
                    "orgName".to_string(),
                    Value::String(current_org_name.to_string()),
                );
                summary.insert(
                    "orgId".to_string(),
                    Value::String(current_org_id.to_string()),
                );
                index_items.push(build_dashboard_index_item(&summary, &entry.name));
                index_items.len() - 1
            });
            let item = &mut index_items[position];
            item.folder_path.clone_from(&entry.folder_path);
            output.write(&mut batch, args, document, item)?;
        }
        lanes.push(output);
    }
    let (resource_v1_index_path, resource_v2_index_path) =
        native.write_indexes(&mut batch, &lanes)?;
    let root_index = build_root_export_index_with_resources(
        &index_items,
        None,
        None,
        None,
        resource_v1_index_path.as_deref(),
        resource_v2_index_path.as_deref(),
        &[],
    );
    write_root_index(
        &mut batch,
        args,
        scope_output_dir,
        current_org_name,
        current_org_id,
        &root_index,
    )?;
    if !args.all_orgs {
        std::mem::take(&mut batch).publish()?;
    }
    Ok(ScopeExportResult {
        batch,
        exported_count: index_items.len(),
        root_index: Some(root_index),
        org_summary: Some(ExportOrgSummary {
            org: current_org_name.to_string(),
            org_id: current_org_id.to_string(),
            dashboard_count: index_items.len() as u64,
            datasource_count: None,
            used_datasource_count: None,
            used_datasources: None,
            output_dir: if args.all_orgs {
                Some(scope_output_dir.display().to_string())
            } else {
                None
            },
        }),
    })
}
