//! File-system contract for dashboard exports/imports.
//! Owns dashboard file discovery, index construction/parsing, and structured JSON write/read paths.
mod source;

use serde::Serialize;
use serde_json::{Map, Value};
use std::fs;
use std::path::{Path, PathBuf};

use crate::common::{message, string_field, tool_version, value_as_object, Result};
use crate::export_metadata::{build_export_metadata_common, EXPORT_BUNDLE_KIND_ROOT};

pub(crate) use source::{
    resolve_dashboard_import_source, DashboardRepoLayoutKind, DashboardSourceKind,
    ResolvedDashboardImportSource,
};

use super::{
    DashboardExportRootManifest, DashboardExportRootScopeKind, DashboardIndexItem,
    DatasourceInventoryItem, ExportMetadata, ExportOrgSummary, FolderInventoryItem,
    RootExportIndex, RootExportVariants, VariantIndexEntry, DASHBOARD_PERMISSION_BUNDLE_FILENAME,
    DATASOURCE_INVENTORY_FILENAME, DEFAULT_DASHBOARD_TITLE, DEFAULT_FOLDER_TITLE,
    DEFAULT_FOLDER_UID, DEFAULT_ORG_ID, DEFAULT_ORG_NAME, EXPORT_METADATA_FILENAME,
    FOLDER_INVENTORY_FILENAME, PROMPT_EXPORT_SUBDIR, RAW_EXPORT_SUBDIR, ROOT_INDEX_KIND,
    TOOL_SCHEMA_VERSION,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ResolvedDashboardExportRoot {
    pub(crate) manifest: DashboardExportRootManifest,
    pub(crate) metadata_dir: PathBuf,
}

/// discover dashboard files.
pub(crate) fn discover_dashboard_files(input_dir: &Path) -> Result<Vec<PathBuf>> {
    if !input_dir.exists() {
        return Err(message(format!(
            "Import directory does not exist: {}",
            input_dir.display()
        )));
    }
    if !input_dir.is_dir() {
        return Err(message(format!(
            "Import path is not a directory: {}",
            input_dir.display()
        )));
    }
    if input_dir.join(RAW_EXPORT_SUBDIR).is_dir() && input_dir.join(PROMPT_EXPORT_SUBDIR).is_dir() {
        return Err(message(format!(
            "Import path {} looks like the combined export root. Point --input-dir at {}.",
            input_dir.display(),
            input_dir.join(RAW_EXPORT_SUBDIR).display()
        )));
    }

    let mut files = Vec::new();
    collect_dashboard_json_files(input_dir, &mut files)?;
    files.sort();

    if files.is_empty() {
        let metadata_dir =
            if input_dir.file_name().and_then(|name| name.to_str()) == Some("dashboards") {
                input_dir.parent().unwrap_or(input_dir)
            } else {
                input_dir
            };
        let metadata_path = metadata_dir.join(EXPORT_METADATA_FILENAME);
        let index_path = metadata_dir.join("index.json");
        if !metadata_path.is_symlink()
            && !index_path.is_symlink()
            && metadata_path.is_file()
            && index_path.is_file()
        {
            let metadata = load_export_metadata(metadata_dir, None)?;
            let index: Value = serde_json::from_str(&fs::read_to_string(index_path)?)?;
            if metadata.as_ref().is_some_and(|m| {
                m.dashboard_count == 0
                    && m.index_file == "index.json"
                    && matches!(m.variant.as_str(), "raw" | "provisioning")
            }) && index.as_array().is_some_and(Vec::is_empty)
            {
                return Ok(files);
            }
        }
        return Err(message(format!(
            "No dashboard JSON files found in {}",
            input_dir.display()
        )));
    }

    Ok(files)
}

/// Purpose: implementation note.
#[allow(clippy::too_many_arguments)]
pub(crate) fn build_export_metadata(
    variant: &str,
    dashboard_count: usize,
    format_name: Option<&str>,
    folders_file: Option<&str>,
    datasources_file: Option<&str>,
    permissions_file: Option<&str>,
    org_name: Option<&str>,
    org_id: Option<&str>,
    orgs: Option<Vec<ExportOrgSummary>>,
    source_kind: &str,
    source_url: Option<&str>,
    source_path: Option<&Path>,
    source_profile: Option<&str>,
    artifact_path: &Path,
    metadata_path: &Path,
) -> ExportMetadata {
    let org_count = orgs.as_ref().map(|items| items.len() as u64);
    let scope_kind = if variant == "root" {
        Some(if orgs.is_some() {
            "all-orgs-root".to_string()
        } else {
            "org-root".to_string()
        })
    } else {
        None
    };
    let org_scope = if variant == "root" {
        if orgs.is_some() {
            Some("all-orgs")
        } else {
            Some("org")
        }
    } else {
        Some("org")
    };
    let common = build_export_metadata_common(
        "dashboard",
        "dashboards",
        EXPORT_BUNDLE_KIND_ROOT,
        source_kind,
        source_url,
        source_path,
        source_profile,
        org_scope,
        org_id,
        org_name,
        artifact_path,
        metadata_path,
        dashboard_count,
    );
    ExportMetadata {
        schema_version: TOOL_SCHEMA_VERSION,
        tool_version: Some(tool_version().to_string()),
        kind: ROOT_INDEX_KIND.to_string(),
        variant: variant.to_string(),
        scope_kind,
        dashboard_count: dashboard_count as u64,
        index_file: "index.json".to_string(),
        format: format_name.map(str::to_owned),
        resource_api_version: None,
        serialization: None,
        ui_import_compatible: None,
        folders_file: folders_file.map(str::to_owned),
        datasources_file: datasources_file.map(str::to_owned),
        permissions_file: permissions_file.map(str::to_owned),
        org: org_name.map(str::to_owned),
        org_id: org_id.map(str::to_owned),
        org_count,
        orgs,
        metadata_version: Some(common.metadata_version),
        domain: Some(common.domain),
        resource_kind: Some(common.resource_kind),
        bundle_kind: Some(common.bundle_kind),
        source: Some(common.source),
        capture: Some(common.capture),
        paths: Some(common.paths),
    }
}

fn validate_export_metadata_contract(
    metadata: &ExportMetadata,
    metadata_path: &Path,
) -> Result<()> {
    if metadata.kind != ROOT_INDEX_KIND {
        return Err(message(format!(
            "Unexpected dashboard export manifest kind in {}: {:?}",
            metadata_path.display(),
            metadata.kind
        )));
    }
    if metadata.schema_version != TOOL_SCHEMA_VERSION {
        return Err(message(format!(
            "Unsupported dashboard export schemaVersion {:?} in {}. Expected {}.",
            metadata.schema_version,
            metadata_path.display(),
            TOOL_SCHEMA_VERSION
        )));
    }
    Ok(())
}

fn validate_export_metadata(
    metadata: &ExportMetadata,
    metadata_path: &Path,
    expected_variant: Option<&str>,
) -> Result<()> {
    validate_export_metadata_contract(metadata, metadata_path)?;
    if let Some(expected_variant) = expected_variant {
        if metadata.variant != expected_variant {
            return Err(message(format!(
                "Dashboard export manifest {} describes variant {:?}. Point this command at the {expected_variant}/ directory.",
                metadata_path.display(),
                metadata.variant
            )));
        }
    }
    Ok(())
}

pub(crate) fn load_dashboard_export_root_manifest(
    metadata_path: &Path,
) -> Result<DashboardExportRootManifest> {
    let value = load_json_file(metadata_path)?;
    value_as_object(&value, "Dashboard export metadata must be a JSON object.")?;
    let metadata: ExportMetadata = serde_json::from_value(value).map_err(|error| {
        message(format!(
            "Invalid dashboard export metadata in {}: {error}",
            metadata_path.display()
        ))
    })?;
    validate_export_metadata_contract(&metadata, metadata_path)?;
    Ok(DashboardExportRootManifest::from_metadata(metadata))
}

pub(crate) fn resolve_dashboard_export_root(
    input_dir: &Path,
) -> Result<Option<ResolvedDashboardExportRoot>> {
    let metadata_path = input_dir.join(EXPORT_METADATA_FILENAME);
    if metadata_path.is_file() {
        return Ok(Some(ResolvedDashboardExportRoot {
            manifest: load_dashboard_export_root_manifest(&metadata_path)?,
            metadata_dir: input_dir.to_path_buf(),
        }));
    }

    let dashboard_dir = input_dir.join("dashboards");
    let dashboard_metadata_path = dashboard_dir.join(EXPORT_METADATA_FILENAME);
    if dashboard_metadata_path.is_file() {
        let manifest = load_dashboard_export_root_manifest(&dashboard_metadata_path)?;
        let manifest =
            if input_dir.join("datasources").is_dir() && manifest.scope_kind.is_aggregate() {
                manifest.with_scope_kind(DashboardExportRootScopeKind::WorkspaceRoot)
            } else {
                manifest
            };
        return Ok(Some(ResolvedDashboardExportRoot {
            manifest,
            metadata_dir: dashboard_dir,
        }));
    }

    Ok(None)
}

/// load export metadata.
pub(crate) fn load_export_metadata(
    input_dir: &Path,
    expected_variant: Option<&str>,
) -> Result<Option<ExportMetadata>> {
    let metadata_path = input_dir.join(EXPORT_METADATA_FILENAME);
    if !metadata_path.is_file() {
        return Ok(None);
    }
    let value = load_json_file(&metadata_path)?;
    value_as_object(&value, "Dashboard export metadata must be a JSON object.")?;
    let metadata: ExportMetadata = serde_json::from_value(value).map_err(|error| {
        message(format!(
            "Invalid dashboard export metadata in {}: {error}",
            metadata_path.display()
        ))
    })?;
    validate_export_metadata(&metadata, &metadata_path, expected_variant)?;
    Ok(Some(metadata))
}

// Older exports can use an inventory filename for a dashboard with the same UID.
fn is_dashboard_sidecar(path: &Path) -> Result<bool> {
    let name = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or_default();
    if !matches!(
        name,
        "index.json"
            | "_folder.json"
            | EXPORT_METADATA_FILENAME
            | FOLDER_INVENTORY_FILENAME
            | DATASOURCE_INVENTORY_FILENAME
            | DASHBOARD_PERMISSION_BUNDLE_FILENAME
    ) && !name.ends_with(".history.json")
    {
        return Ok(false);
    }
    let value: Value = serde_json::from_slice(&fs::read(path)?)
        .map_err(|err| message(format!("Invalid JSON in {}: {err}", path.display())))?;
    if name.ends_with(".history.json") {
        return Ok(value["kind"] == "grafana-util-dashboard-history-export");
    }
    if value["kind"] == "Dashboard" || value["dashboard"].is_object() {
        return Ok(false);
    }
    Ok(!(value["uid"].is_string() && value["title"].is_string() && value.get("kind").is_none()))
}

pub(super) fn collect_dashboard_json_files(root: &Path, files: &mut Vec<PathBuf>) -> Result<()> {
    // Inside a dashboard lane, history can be a Grafana folder.
    let canonical = fs::canonicalize(root)?;
    let lane = matches!(
        canonical.file_name().and_then(|n| n.to_str()),
        Some("objects" | "raw" | "dashboards")
    );
    collect_json_files(root, files, !lane)
}

fn collect_json_files(root: &Path, files: &mut Vec<PathBuf>, skip_history: bool) -> Result<()> {
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        let path = entry.path();
        let kind = entry.file_type()?;
        if kind.is_symlink() {
            return Err(message(format!(
                "Dashboard discovery does not follow symbolic links: {}",
                path.display()
            )));
        }
        if kind.is_dir() {
            if !skip_history || entry.file_name() != "history" {
                collect_json_files(&path, files, false)?;
            }
        } else if kind.is_file()
            && path.extension().and_then(|value| value.to_str()) == Some("json")
            && !is_dashboard_sidecar(&path)?
        {
            files.push(path);
        }
    }
    Ok(())
}

/// load json file.
pub(crate) fn load_json_file(path: &Path) -> Result<Value> {
    let raw = fs::read_to_string(path)?;
    let value: Value = serde_json::from_str(&raw)?;
    if !value.is_object() {
        return Err(message(format!(
            "Dashboard file must contain a JSON object: {}",
            path.display()
        )));
    }
    Ok(value)
}

pub(crate) fn is_dashboard_v2_resource(document: &Value) -> bool {
    let Some(object) = document.as_object() else {
        return false;
    };
    let api_version = object
        .get("apiVersion")
        .and_then(Value::as_str)
        .unwrap_or_default();
    if api_version.starts_with("dashboard.grafana.app/") {
        return true;
    }
    let kind = object
        .get("kind")
        .and_then(Value::as_str)
        .unwrap_or_default();
    if kind != "Dashboard" {
        return false;
    }
    object
        .get("spec")
        .and_then(Value::as_object)
        .is_some_and(|spec| {
            object.contains_key("apiVersion")
                || object.contains_key("metadata")
                || spec.contains_key("elements")
                || spec.contains_key("variables")
        })
}

fn has_export_query(value: &Value) -> bool {
    match value {
        Value::Array(items) => items.iter().any(has_export_query),
        Value::Object(fields) => {
            fields
                .get("query")
                .and_then(|query| query.get("labels"))
                .and_then(Value::as_object)
                .is_some_and(|labels| {
                    labels.contains_key("grafana.app/export-label")
                        || labels.contains_key("grafana.app/export-datasource-name")
                })
                || fields.values().any(has_export_query)
        }
        _ => false,
    }
}

pub(super) fn check_restore_input(document: &Value) -> Result<()> {
    if document
        .get("schema")
        .and_then(Value::as_str)
        .is_some_and(|schema| schema.starts_with("grafana-util.resource-review/"))
    {
        return Err(message("A status resource summary cannot restore dashboards. Use the dashboard export instead."));
    }
    if document.pointer("/dashboard/__inputs").is_some() {
        return Err(message("Dashboard contains Grafana web-import placeholders (__inputs). Choose datasources in Grafana before exporting a backup."));
    }
    if document["apiVersion"] == "dashboard.grafana.app/v2" && has_export_query(&document["spec"]) {
        return Err(message("This v2 dashboard has external datasource labels. Resolve them in Grafana or use the original resource-v2 backup."));
    }
    Ok(())
}

pub(super) fn dashboard_folder_uid(document: &Value) -> Result<Option<&str>> {
    let meta = document
        .get("meta")
        .map(|value| value_as_object(value, "Expected dashboard meta to be an object."))
        .transpose()?;
    match meta.and_then(|meta| meta.get("folderUid")) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(uid)) => Ok(Some(uid)),
        Some(_) => Err(message(
            "Expected dashboard meta.folderUid to be a string or null.",
        )),
    }
}

pub(crate) fn build_import_payload(
    document: &Value,
    folder_uid_override: Option<&str>,
    replace_existing: bool,
    message_text: &str,
) -> Result<Value> {
    check_restore_input(document)?;
    if is_dashboard_v2_resource(document) {
        return Err(message(
            "Dashboard import does not support Grafana dashboard v2 resources yet; export classic dashboard JSON before importing.",
        ));
    }
    let document_object = value_as_object(document, "Dashboard payload must be a JSON object.")?;
    if document_object.contains_key("__inputs") {
        return Err(message(
            "Dashboard file contains Grafana web-import placeholders (__inputs). Import it through the Grafana web UI after choosing datasources.",
        ));
    }

    let dashboard = extract_dashboard_object(document_object)?;
    let mut dashboard = dashboard.clone();
    dashboard.insert("id".to_string(), Value::Null);

    let folder_uid = folder_uid_override
        .or(dashboard_folder_uid(document)?)
        .map(str::to_owned);

    let mut payload = Map::new();
    payload.insert("dashboard".to_string(), Value::Object(dashboard));
    payload.insert("overwrite".to_string(), Value::Bool(replace_existing));
    payload.insert(
        "message".to_string(),
        Value::String(message_text.to_string()),
    );
    if let Some(folder_uid) = folder_uid
        .filter(|value| !value.is_empty())
        .filter(|value| value != DEFAULT_FOLDER_UID)
    {
        payload.insert("folderUid".to_string(), Value::String(folder_uid));
    }
    Ok(Value::Object(payload))
}

/// Purpose: implementation note.
pub(crate) fn build_preserved_web_import_document(payload: &Value) -> Result<Value> {
    let object = value_as_object(payload, "Unexpected dashboard payload from Grafana.")?;
    let mut dashboard = extract_dashboard_object(object)?.clone();
    dashboard.insert("id".to_string(), Value::Null);
    Ok(Value::Object(dashboard))
}

fn is_dashboard_permission_artifact(document: &Map<String, Value>) -> bool {
    matches!(
        document.get("kind").and_then(Value::as_str),
        Some("grafana-utils-dashboard-permission-bundle")
            | Some("grafana-utils-dashboard-permission-export")
    )
}

/// extract dashboard object.
pub(crate) fn extract_dashboard_object(
    document: &Map<String, Value>,
) -> Result<&Map<String, Value>> {
    let dashboard = match document.get("dashboard") {
        Some(value) => value_as_object(value, "Dashboard payload must be a JSON object.")?,
        None => document,
    };
    if is_dashboard_permission_artifact(dashboard) {
        return Err(message(
            "Dashboard payload points at a dashboard permissions artifact, not a dashboard JSON document.",
        ));
    }
    Ok(dashboard)
}

/// write dashboard.
pub(crate) fn write_dashboard(payload: &Value, output_path: &Path, overwrite: bool) -> Result<()> {
    let rendered = serde_json::to_string_pretty(payload)? + "\n";
    write_dashboard_artifact(output_path, overwrite, |file| {
        std::io::Write::write_all(file, rendered.as_bytes())?;
        Ok(())
    })
}

pub(crate) fn check_dashboard_artifact(
    output_path: &Path,
    overwrite: bool,
) -> Result<Option<fs::Metadata>> {
    match fs::symlink_metadata(output_path) {
        Ok(_) if !overwrite => Err(message(format!(
            "Refusing to overwrite existing file: {}. Use --overwrite.",
            output_path.display()
        ))),
        Ok(metadata) => {
            if !metadata.file_type().is_file() || metadata.permissions().readonly() {
                return Err(message(format!(
                    "Refusing to replace non-regular or read-only file: {}",
                    output_path.display()
                )));
            }
            #[cfg(unix)]
            {
                use std::os::unix::fs::MetadataExt;
                if metadata.nlink() > 1 {
                    return Err(message(format!(
                        "Refusing to replace hard-linked file: {}",
                        output_path.display()
                    )));
                }
            }
            Ok(Some(metadata))
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.into()),
    }
}

pub(super) fn stage_dashboard_artifact(
    parent: &Path,
    existing: Option<&fs::Metadata>,
    write: impl FnOnce(&mut fs::File) -> Result<()>,
) -> Result<tempfile::TempPath> {
    let mut builder = tempfile::Builder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        builder.permissions(fs::Permissions::from_mode(0o666));
    }
    let mut file = builder.tempfile_in(parent)?;
    if let Some(metadata) = existing {
        file.as_file().set_permissions(metadata.permissions())?;
    }
    write(file.as_file_mut())?;
    file.as_file().sync_all()?;
    Ok(file.into_temp_path())
}

pub(crate) fn write_dashboard_artifact(
    output_path: &Path,
    overwrite: bool,
    write: impl FnOnce(&mut fs::File) -> Result<()>,
) -> Result<()> {
    let existing = check_dashboard_artifact(output_path, overwrite)?;
    let parent = output_path
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(parent)?;
    let file = stage_dashboard_artifact(parent, existing.as_ref(), write)?;
    let result = if overwrite {
        file.persist(output_path)
    } else {
        file.persist_noclobber(output_path)
    };
    result.map_err(|error| {
        if !overwrite && error.error.kind() == std::io::ErrorKind::AlreadyExists {
            message(format!(
                "Refusing to overwrite existing file: {}. Use --overwrite.",
                output_path.display()
            ))
        } else {
            error.error.into()
        }
    })?;
    Ok(())
}

/// write json document.
pub(crate) fn write_json_document<T: Serialize>(payload: &T, output_path: &Path) -> Result<()> {
    write_dashboard_artifact(output_path, true, |file| {
        let mut writer = std::io::BufWriter::new(file);
        serde_json::to_writer_pretty(&mut writer, payload)?;
        std::io::Write::write_all(&mut writer, b"\n")?;
        std::io::Write::flush(&mut writer)?;
        Ok(())
    })
}

/// Purpose: implementation note.
pub(crate) fn build_dashboard_index_item(
    summary: &Map<String, Value>,
    uid: &str,
) -> DashboardIndexItem {
    DashboardIndexItem {
        uid: uid.to_string(),
        title: string_field(summary, "title", DEFAULT_DASHBOARD_TITLE),
        folder_title: string_field(summary, "folderTitle", DEFAULT_FOLDER_TITLE),
        folder_uid: string_field(summary, "folderUid", ""),
        folder_path: String::new(),
        org: string_field(summary, "orgName", DEFAULT_ORG_NAME),
        org_id: summary
            .get("orgId")
            .map(|value| match value {
                Value::String(text) => text.clone(),
                _ => value.to_string(),
            })
            .unwrap_or_else(|| DEFAULT_ORG_ID.to_string()),
        ownership: String::new(),
        provenance: Vec::new(),
        raw_path: None,
        prompt_path: None,
        provisioning_path: None,
        resource_v1_path: None,
        resource_v2_path: None,
    }
}

/// Purpose: implementation note.
pub(crate) fn build_variant_index(
    items: &[DashboardIndexItem],
    path_selector: impl Fn(&DashboardIndexItem) -> Option<&str>,
    export_format: &str,
) -> Vec<VariantIndexEntry> {
    items
        .iter()
        .filter_map(|item| {
            path_selector(item).map(|path| VariantIndexEntry {
                uid: item.uid.clone(),
                title: item.title.clone(),
                path: path.to_string(),
                format: export_format.to_string(),
                folder_title: item.folder_title.clone(),
                folder_uid: item.folder_uid.clone(),
                folder_path: item.folder_path.clone(),
                org: item.org.clone(),
                org_id: item.org_id.clone(),
                ownership: item.ownership.clone(),
                provenance: item.provenance.clone(),
            })
        })
        .collect()
}

/// Purpose: implementation note.
pub(crate) fn build_root_export_index(
    items: &[DashboardIndexItem],
    raw_index_path: Option<&Path>,
    prompt_index_path: Option<&Path>,
    provisioning_index_path: Option<&Path>,
    folders: &[FolderInventoryItem],
) -> RootExportIndex {
    build_root_export_index_with_resources(
        items,
        raw_index_path,
        prompt_index_path,
        provisioning_index_path,
        None,
        None,
        folders,
    )
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn build_root_export_index_with_resources(
    items: &[DashboardIndexItem],
    raw_index_path: Option<&Path>,
    prompt_index_path: Option<&Path>,
    provisioning_index_path: Option<&Path>,
    resource_v1_index_path: Option<&Path>,
    resource_v2_index_path: Option<&Path>,
    folders: &[FolderInventoryItem],
) -> RootExportIndex {
    RootExportIndex {
        schema_version: TOOL_SCHEMA_VERSION,
        tool_version: Some(tool_version().to_string()),
        kind: ROOT_INDEX_KIND.to_string(),
        items: items.to_vec(),
        variants: RootExportVariants {
            raw: raw_index_path.map(|path| path.display().to_string()),
            prompt: prompt_index_path.map(|path| path.display().to_string()),
            provisioning: provisioning_index_path.map(|path| path.display().to_string()),
            resource_v1: resource_v1_index_path.map(|path| path.display().to_string()),
            resource_v2: resource_v2_index_path.map(|path| path.display().to_string()),
        },
        folders: folders.to_vec(),
    }
}

/// load folder inventory.
pub(crate) fn load_folder_inventory(
    input_dir: &Path,
    metadata: Option<&ExportMetadata>,
) -> Result<Vec<FolderInventoryItem>> {
    let folders_file = metadata
        .and_then(|item| item.folders_file.as_deref())
        .unwrap_or(FOLDER_INVENTORY_FILENAME);
    let folder_inventory_path = input_dir.join(folders_file);
    if !folder_inventory_path.is_file() {
        return Ok(Vec::new());
    }
    let raw = fs::read_to_string(&folder_inventory_path)?;
    serde_json::from_str(&raw).map_err(Into::into)
}

/// load datasource inventory.
pub(crate) fn load_datasource_inventory(
    input_dir: &Path,
    metadata: Option<&ExportMetadata>,
) -> Result<Vec<DatasourceInventoryItem>> {
    let datasources_file = metadata
        .and_then(|item| item.datasources_file.as_deref())
        .unwrap_or(DATASOURCE_INVENTORY_FILENAME);
    let datasource_inventory_path = input_dir.join(datasources_file);
    if !datasource_inventory_path.is_file() {
        return Ok(Vec::new());
    }
    let raw = fs::read_to_string(&datasource_inventory_path)?;
    serde_json::from_str(&raw).map_err(Into::into)
}

#[cfg(test)]
mod write_artifact_tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn failed_write_preserves_existing_file_and_removes_temporary_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("dashboard.json");
        fs::write(&path, b"old contents").unwrap();
        let result = write_dashboard_artifact(&path, true, |file| {
            file.write_all(b"partial")?;
            Err(message("injected write failure"))
        });
        assert!(result.is_err());
        assert_eq!(fs::read(&path).unwrap(), b"old contents");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn no_overwrite_preserves_existing_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("dashboard.json");
        fs::write(&path, b"old contents").unwrap();
        let result = write_dashboard_artifact(&path, false, |file| {
            file.write_all(b"new contents")?;
            Ok(())
        });
        assert!(result.unwrap_err().to_string().contains("Use --overwrite"));
        assert_eq!(fs::read(&path).unwrap(), b"old contents");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[cfg(unix)]
    #[test]
    fn overwrite_rejects_symlinks_and_read_only_files() {
        use std::os::unix::fs::{symlink, PermissionsExt};

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("dashboard.json");
        let link = dir.path().join("link.json");
        fs::write(&path, b"old contents").unwrap();
        symlink(&path, &link).unwrap();
        assert!(write_dashboard_artifact(&link, true, |_| Ok(())).is_err());
        assert!(fs::symlink_metadata(&link)
            .unwrap()
            .file_type()
            .is_symlink());
        let hard_link = dir.path().join("hard-link.json");
        fs::hard_link(&path, &hard_link).unwrap();
        assert!(write_dashboard_artifact(&path, true, |_| Ok(())).is_err());
        fs::remove_file(hard_link).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o444)).unwrap();
        assert!(write_dashboard_artifact(&path, true, |_| Ok(())).is_err());
        assert_eq!(fs::read(&path).unwrap(), b"old contents");
    }
}
