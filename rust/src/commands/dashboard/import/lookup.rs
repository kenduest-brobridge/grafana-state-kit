//! Import orchestration for Dashboard resources, including input normalization and apply contract handling.

use crate::common::{message, Result};
use crate::dashboard::{FolderInventoryItem, ImportArgs, DEFAULT_FOLDER_UID};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

pub(super) fn missing_only_uid(uid: &str) -> Result<()> {
    if uid.trim().is_empty() {
        return Err(crate::common::validation(
            "--missing-only requires a non-empty UID on every Classic dashboard.",
        ));
    }
    Ok(())
}

// Raw exports keep folder membership in the index, outside dashboard JSON.
pub(super) fn indexed_folders(
    args: &ImportArgs,
    root: &Path,
    folders: &BTreeMap<String, FolderInventoryItem>,
) -> Result<BTreeMap<String, String>> {
    if !(args.ensure_folders || args.require_matching_folder_path)
        || args.import_folder_uid.is_some()
    {
        return Ok(BTreeMap::new());
    }
    read_indexed_folders(root, folders)
}

pub(super) fn read_indexed_folders(
    root: &Path,
    folders: &BTreeMap<String, FolderInventoryItem>,
) -> Result<BTreeMap<String, String>> {
    let mut result = BTreeMap::new();
    let path = root.join("index.json");
    if path.is_symlink() {
        return Err(message(
            "Refusing a symbolic link for the dashboard folder index.",
        ));
    }
    if !path.try_exists()? {
        return Ok(result);
    }
    let index: Value = serde_json::from_slice(&std::fs::read(path)?)?;
    let rows = index
        .as_array()
        .ok_or_else(|| message("Expected a dashboard array in index.json."))?;
    let mut seen_uids = BTreeSet::new();
    for row in rows {
        let Some(uid) = row["uid"].as_str().filter(|s| !s.is_empty()) else {
            continue;
        };
        if !seen_uids.insert(uid) {
            return Err(message(format!(
                "Duplicate dashboard UID {uid:?} in index.json."
            )));
        }
        if row
            .get("folderUid")
            .is_some_and(|v| !v.is_null() && !v.is_string())
        {
            return Err(message(format!(
                "Invalid folderUid for dashboard {uid:?} in index.json."
            )));
        }
        let Some(folder_uid) = row["folderUid"]
            .as_str()
            .filter(|s| !s.is_empty() && *s != DEFAULT_FOLDER_UID)
        else {
            continue;
        };
        let folder = folders.get(folder_uid).ok_or_else(|| {
            message(format!(
                "Missing exported folder inventory for folderUid {folder_uid:?}."
            ))
        })?;
        if row["orgId"]
            .as_str()
            .is_some_and(|org| org != folder.org_id)
            || row["folderPath"].as_str().is_some_and(|p| p != folder.path)
        {
            return Err(message(format!(
                "Conflicting folder metadata for dashboard {uid:?} in index.json."
            )));
        }
        result.insert(uid.to_owned(), folder_uid.to_owned());
        let mut seen = BTreeSet::new();
        let mut current = folder;
        while let Some(parent) = current.parent_uid.as_deref().filter(|p| !p.is_empty()) {
            if !seen.insert(parent) {
                return Err(message(format!("Folder parent cycle at {parent:?}.")));
            }
            let ancestor = folders
                .get(parent)
                .ok_or_else(|| message(format!("Missing parent folder {parent:?}.")))?;
            if current.path != format!("{} / {}", ancestor.path, current.title) {
                return Err(message(format!(
                    "Conflicting folder path for UID {:?} under parent {parent:?}.",
                    current.uid
                )));
            }
            current = ancestor;
            if current.org_id != folder.org_id {
                return Err(message(format!(
                    "Conflicting organization for parent folder {parent:?}."
                )));
            }
        }
        if current.path != current.title {
            return Err(message(format!(
                "Conflicting folder path for root UID {:?}.",
                current.uid
            )));
        }
    }
    Ok(result)
}

pub(super) fn indexed_folder<'a>(
    override_uid: Option<&'a str>,
    ensure_folders: bool,
    index: &'a BTreeMap<String, String>,
    document: &Value,
    uid: &str,
    folders: &BTreeMap<String, FolderInventoryItem>,
    mut fetch: impl FnMut(&str) -> Result<Option<serde_json::Map<String, Value>>>,
) -> Result<Option<&'a str>> {
    let selected = index.get(uid).map(String::as_str);
    if let (Some(indexed), Some(embedded)) = (selected, document.pointer("/meta/folderUid")) {
        if embedded.as_str() != Some(indexed) {
            return Err(message(format!(
                "Conflicting folder metadata for dashboard {uid:?} in index.json and meta.folderUid."
            )));
        }
    }
    // The path guard uses source membership without changing the destination.
    if override_uid.is_some() || !ensure_folders {
        return Ok(override_uid);
    }
    let mut current = selected;
    while let Some(folder) = current.and_then(|key| folders.get(key)) {
        if let Some(target) = fetch(&folder.uid)? {
            if target.get("uid").and_then(Value::as_str) != Some(folder.uid.as_str()) {
                return Err(message(format!(
                    "Folder conflict for UID {:?}. The returned folder UID is missing or different.",
                    folder.uid
                )));
            }
            let status =
                import_lookup_folder::build_cached_folder_inventory_status(folder, Some(&target));
            if status.kind == crate::dashboard::FolderInventoryStatusKind::Mismatch {
                return Err(message(format!("Folder conflict for UID {:?}. Expected {:?}, found {:?}. Check the parent or select --import-folder-uid.", folder.uid, folder.path, status.actual_path.unwrap_or_default())));
            }
        }
        current = folder.parent_uid.as_deref();
    }
    Ok(selected)
}

#[path = "lookup_cache.rs"]
mod import_lookup_cache;
#[path = "lookup_folder.rs"]
mod import_lookup_folder;
#[path = "lookup_org.rs"]
mod import_lookup_org;
#[cfg(test)]
#[path = "lookup_folder_tests.rs"]
mod lookup_folder_tests;

#[allow(unused_imports)]
pub(crate) use import_lookup_cache::{
    determine_dashboard_import_action_with_client, determine_dashboard_import_action_with_request,
    fetch_dashboard_if_exists_cached, fetch_dashboard_if_exists_cached_with_client,
    fetch_folder_if_exists_cached, fetch_folder_if_exists_cached_with_client,
    validate_dashboard_target, ImportLookupCache,
};
#[allow(unused_imports)]
pub(crate) use import_lookup_folder::{
    apply_folder_path_guard_to_action, build_folder_path_match_result,
    collect_folder_inventory_statuses_cached, collect_folder_inventory_statuses_with_client,
    determine_import_folder_uid_override_with_client,
    determine_import_folder_uid_override_with_request, ensure_folder_inventory_entry_cached,
    ensure_folder_inventory_entry_with_client, normalize_folder_path,
    resolve_dashboard_import_folder_path_with_client,
    resolve_dashboard_import_folder_path_with_request,
    resolve_existing_dashboard_folder_path_with_client,
    resolve_existing_dashboard_folder_path_with_request, resolve_indexed_source_folder_path,
    resolve_source_dashboard_folder_path,
};
#[allow(unused_imports)]
pub(crate) use import_lookup_org::{
    list_orgs_cached, list_orgs_cached_with_client, resolve_import_target_org_id_with_client,
    resolve_import_target_org_id_with_request,
};
