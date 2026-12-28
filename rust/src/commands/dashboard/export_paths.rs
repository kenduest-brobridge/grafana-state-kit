use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

use crate::common::{sanitize_path_component, string_field};

use super::super::{
    FolderInventoryItem, DEFAULT_FOLDER_TITLE, DEFAULT_ORG_ID, DEFAULT_UNKNOWN_UID,
    PROMPT_EXPORT_SUBDIR, PROVISIONING_EXPORT_SUBDIR, RAW_EXPORT_SUBDIR,
};

pub(crate) fn dashboard_file_name(uid: &str) -> String {
    let sanitized = sanitize_path_component(uid);
    let reserved = [
        "index",
        "export-metadata",
        "folders",
        "datasources",
        "permissions",
    ];
    if uid.eq_ignore_ascii_case("_folder")
        || reserved
            .iter()
            .any(|name| sanitized.eq_ignore_ascii_case(name))
    {
        format!("dashboard~{sanitized}.json")
    } else {
        format!("{sanitized}.json")
    }
}

pub fn build_output_path(output_dir: &Path, summary: &Map<String, Value>, flat: bool) -> PathBuf {
    let folder_title = string_field(summary, "folderTitle", DEFAULT_FOLDER_TITLE);
    let uid = string_field(summary, "uid", DEFAULT_UNKNOWN_UID);
    let file_name = dashboard_file_name(&uid);

    if flat {
        output_dir.join(file_name)
    } else {
        output_dir
            .join(sanitize_path_component(&folder_title))
            .join(file_name)
    }
}

pub(crate) fn build_output_path_with_folder_path(
    output_dir: &Path,
    summary: &Map<String, Value>,
    folder_path: Option<&str>,
    flat: bool,
) -> PathBuf {
    if flat {
        return build_output_path(output_dir, summary, true);
    }

    let uid = string_field(summary, "uid", DEFAULT_UNKNOWN_UID);
    let file_name = dashboard_file_name(&uid);
    let Some(folder_path) = folder_path.filter(|path| !path.trim().is_empty()) else {
        return build_output_path(output_dir, summary, false);
    };

    folder_path
        .split(" / ")
        .filter(|segment| !segment.trim().is_empty())
        .fold(output_dir.to_path_buf(), |path, segment| {
            path.join(sanitize_path_component(segment.trim()))
        })
        .join(file_name)
}

pub(crate) fn export_folder_inventory_key(summary: &Map<String, Value>) -> Option<String> {
    let folder_uid = string_field(summary, "folderUid", "");
    if folder_uid.is_empty() {
        return None;
    }
    let org_id = summary
        .get("orgId")
        .map(|value| match value {
            Value::String(text) => text.clone(),
            _ => value.to_string(),
        })
        .unwrap_or_else(|| DEFAULT_ORG_ID.to_string());
    Some(format!("{org_id}:{folder_uid}"))
}

pub(crate) fn build_folder_paths_by_inventory_key(
    folder_inventory: &[FolderInventoryItem],
) -> BTreeMap<String, String> {
    folder_inventory
        .iter()
        .map(|folder| {
            (
                format!("{}:{}", folder.org_id, folder.uid),
                folder.path.clone(),
            )
        })
        .collect()
}

pub fn build_export_variant_dirs(output_dir: &Path) -> (PathBuf, PathBuf, PathBuf) {
    (
        output_dir.join(RAW_EXPORT_SUBDIR),
        output_dir.join(PROMPT_EXPORT_SUBDIR),
        output_dir.join(PROVISIONING_EXPORT_SUBDIR),
    )
}

pub(crate) fn build_history_version_output_path(
    history_dir: &Path,
    uid: &str,
    version: i64,
) -> PathBuf {
    history_dir
        .join(sanitize_path_component(uid))
        .join(format!("v{version}.history.json"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dashboard_file_names_avoid_reserved_artifacts() {
        for uid in [
            "index",
            "INDEX",
            "export-metadata",
            "folders",
            "datasources",
            "permissions",
            "_folder",
        ] {
            assert!(dashboard_file_name(uid).starts_with("dashboard~"), "{uid}");
        }
        assert_eq!(dashboard_file_name("_folder"), "dashboard~folder.json");
        assert_eq!(dashboard_file_name("folder"), "folder.json");
        assert_eq!(dashboard_file_name("cpu-main"), "cpu-main.json");
    }

    #[test]
    fn nested_dashboard_paths_avoid_reserved_artifacts() {
        let summary = serde_json::json!({"uid": "index", "folderTitle": "General"});
        let summary = summary.as_object().unwrap();
        assert_eq!(
            build_output_path(Path::new("out"), summary, false),
            Path::new("out/General/dashboard~index.json")
        );
        assert_eq!(
            build_output_path_with_folder_path(Path::new("out"), summary, Some("A / B"), false),
            Path::new("out/A/B/dashboard~index.json")
        );
    }
}
