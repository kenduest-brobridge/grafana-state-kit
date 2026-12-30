use crate::common::{load_json_object_file, message, value_as_object, Result};
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use super::super::{
    CONTACT_POINT_KIND, MUTE_TIMING_KIND, POLICIES_KIND, RAW_EXPORT_SUBDIR, RULE_KIND,
    TEMPLATE_KIND,
};

pub(crate) struct AlertInputFile {
    pub path: PathBuf,
    manifest: Option<Value>,
}

impl AlertInputFile {
    pub fn load(&self) -> Result<(Value, String, Map<String, Value>)> {
        let document = load_alert_resource_file(&self.path, "Alerting resource")?;
        if document.get("redacted").is_some() || document.get("importable").is_some() {
            return Err(message(
                "Alert inventory snapshots are read-only. Supply a Classic alert export.",
            ));
        }
        for (key, version) in [
            ("apiVersion", super::super::TOOL_API_VERSION),
            ("schemaVersion", super::super::TOOL_SCHEMA_VERSION),
        ] {
            if document
                .get(key)
                .is_some_and(|value| value.as_i64() != Some(version))
            {
                return Err(message("Expected a Classic alert export. For supported complete native rules use workspace import-resource."));
            }
        }
        let (kind, payload) = super::build_import_operation(&document)?;
        if let Some(entry) = &self.manifest {
            let matches_identity = |field: &str| {
                entry[field].as_str().is_some_and(|id| {
                    !id.trim().is_empty() && payload.get(field).and_then(Value::as_str) == Some(id)
                })
            };
            let matches = match kind.as_str() {
                CONTACT_POINT_KIND
                    if entry["uid"] == ""
                        && payload.get("uid").and_then(Value::as_str) == Some("") =>
                {
                    matches_identity("name") && matches_identity("type")
                }
                RULE_KIND | CONTACT_POINT_KIND => matches_identity("uid"),
                MUTE_TIMING_KIND | TEMPLATE_KIND => matches_identity("name"),
                POLICIES_KIND => true,
                _ => false,
            };
            if entry["kind"] != kind || !matches {
                return Err(message(format!(
                    "Alert resource {} does not match the kind or identity in index.json.",
                    self.path.display()
                )));
            }
        }
        Ok((document, kind, payload))
    }
}

// Only diff/import accept a complete export. Desired-state commands still require
// a resource directory. Never open a file named by the index.
pub(crate) fn discover_alert_export_files(root: &Path) -> Result<Vec<AlertInputFile>> {
    use super::super::{ROOT_INDEX_KIND, TOOL_SCHEMA_VERSION};
    let raw = root.join(RAW_EXPORT_SUBDIR);
    if !raw.is_dir() {
        return Ok(discover_alert_resource_files(root)?
            .into_iter()
            .map(|path| AlertInputFile {
                path,
                manifest: None,
            })
            .collect());
    }
    let invalid = || {
        message(format!(
        "Ambiguous or incomplete alert export {}. Check index.json and raw/ or select the intended resource directory explicitly.",
        root.display()
    ))
    };
    let index_path = root.join("index.json");
    if root.is_symlink() || raw.is_symlink() || index_path.is_symlink() || !index_path.is_file() {
        return Err(invalid());
    }
    for entry in fs::read_dir(root)? {
        let path = entry?.path();
        if path != raw && path != index_path {
            return Err(invalid());
        }
    }
    let index = load_json_object_file(&index_path, "Alert export index")?;
    if index.get("kind").and_then(Value::as_str) != Some(ROOT_INDEX_KIND)
        || index.get("schemaVersion").and_then(Value::as_i64) != Some(TOOL_SCHEMA_VERSION)
    {
        return Err(invalid());
    }
    let root = std::path::absolute(root)?;
    let mut expected = BTreeMap::new();
    for (kind, dir) in super::resource_subdir_by_kind() {
        let directory = root.join(RAW_EXPORT_SUBDIR).join(dir);
        for entry in index
            .get(dir)
            .and_then(Value::as_array)
            .ok_or_else(invalid)?
        {
            let recorded = Path::new(entry["path"].as_str().ok_or_else(invalid)?);
            let mut path = std::path::absolute(recorded)?;
            if !path.starts_with(&directory) && recorded.is_relative() {
                // A relative export path includes the original --output-dir.
                // Match its entire prefix against the selected root, never the old cwd.
                let mut matches = recorded.ancestors().skip(1).filter_map(|prefix| {
                    if prefix.as_os_str().is_empty() || !root.ends_with(prefix) {
                        return None;
                    }
                    let candidate = root.join(recorded.strip_prefix(prefix).ok()?);
                    candidate.starts_with(&directory).then_some(candidate)
                });
                path = matches.next().ok_or_else(invalid)?;
                if matches.next().is_some() {
                    return Err(invalid());
                }
            }
            if entry["kind"] != kind
                || !path.starts_with(&directory)
                || expected.insert(path, entry).is_some()
            {
                return Err(invalid());
            }
        }
    }
    let mut files = Vec::new();
    for path in resource_files(&raw, true)? {
        let entry = expected
            .remove(&std::path::absolute(&path)?)
            .ok_or_else(invalid)?;
        files.push(AlertInputFile {
            path,
            manifest: Some(entry.clone()),
        });
    }
    if !expected.is_empty() {
        return Err(invalid());
    }
    Ok(files)
}

pub fn discover_alert_resource_files(input_dir: &Path) -> Result<Vec<PathBuf>> {
    if !input_dir.exists() {
        return Err(message(format!(
            "Alert directory does not exist: {}",
            input_dir.display()
        )));
    }
    if !input_dir.is_dir() {
        return Err(message(format!(
            "Import path is not a directory: {}",
            input_dir.display()
        )));
    }
    if input_dir.join(RAW_EXPORT_SUBDIR).is_dir() {
        return Err(message(format!(
            "Import path {} looks like the export root. Point --input-dir at {}.",
            input_dir.display(),
            input_dir.join(RAW_EXPORT_SUBDIR).display()
        )));
    }

    resource_files(input_dir, false)
}

fn resource_files(input_dir: &Path, indexed: bool) -> Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    collect_resource_files(input_dir, &mut files, indexed)?;
    files.retain(|path| {
        !matches!(
            path.file_name().and_then(|value| value.to_str()),
            Some("index.json" | "index.yaml" | "index.yml")
        )
    });
    files.sort();
    if files.is_empty() {
        return Err(message(format!(
            "No alerting resource JSON or YAML files found in {}",
            input_dir.display()
        )));
    }
    Ok(files)
}

fn collect_resource_files(root: &Path, files: &mut Vec<PathBuf>, indexed: bool) -> Result<()> {
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        let path = entry.path();
        if indexed && entry.file_type()?.is_symlink() {
            return Err(message(
                "Alert export contains a symbolic link. Use a complete export directory.",
            ));
        }
        if path.is_dir() {
            collect_resource_files(&path, files, indexed)?;
            continue;
        }
        if matches!(
            path.extension().and_then(|value| value.to_str()),
            Some("json" | "yaml" | "yml")
        ) {
            files.push(path);
        }
    }
    Ok(())
}

pub fn load_alert_resource_file(path: &Path, object_label: &str) -> Result<Value> {
    let raw = fs::read_to_string(path)?;
    let extension = path
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or_default();
    let value = match extension {
        "yaml" | "yml" => serde_yaml::from_str::<Value>(&raw).map_err(|error| {
            message(format!("Failed to parse YAML {}: {error}", path.display()))
        })?,
        _ => serde_json::from_str::<Value>(&raw)?,
    };
    if !value.is_object() {
        return Err(message(format!(
            "{object_label} file must contain a top-level object: {}",
            path.display()
        )));
    }
    Ok(value)
}

pub fn write_alert_resource_file(path: &Path, payload: &Value, overwrite: bool) -> Result<()> {
    let serialized = match path.extension().and_then(|value| value.to_str()) {
        Some("yaml" | "yml") => serde_yaml::to_string(payload).map_err(|error| {
            message(format!("Failed to write YAML {}: {error}", path.display()))
        })?,
        _ => serde_json::to_string_pretty(payload)?,
    };
    crate::common::write_artifact_bytes(
        path,
        format!("{serialized}\n").as_bytes(),
        overwrite,
        || {
            message(format!(
                "Refusing to overwrite existing file: {}. Use --overwrite.",
                path.display()
            ))
        },
    )
}

pub fn derive_dashboard_slug(value: &Value) -> String {
    let mut text = value.as_str().unwrap_or_default().trim().to_string();
    if text.is_empty() {
        return String::new();
    }
    if let Some(index) = text.find("/d/") {
        let tail = &text[index + 3..];
        let mut segments = tail.split('/');
        let _uid = segments.next();
        if let Some(slug) = segments.next() {
            return slug
                .split(['?', '#'])
                .next()
                .unwrap_or_default()
                .to_string();
        }
    }
    if text.starts_with('/') {
        text = text
            .trim_end_matches('/')
            .rsplit('/')
            .next()
            .unwrap_or_default()
            .to_string();
    }
    text
}

pub fn load_string_map(path: Option<&Path>, label: &str) -> Result<BTreeMap<String, String>> {
    let Some(path) = path else {
        return Ok(BTreeMap::new());
    };
    let payload = load_json_object_file(path, label)?;
    let object = value_as_object(&payload, &format!("{label} must be a JSON object."))?;
    Ok(object
        .iter()
        .map(|(key, value)| (key.clone(), value_to_string(value)))
        .collect())
}

pub fn load_panel_id_map(
    path: Option<&Path>,
) -> Result<BTreeMap<String, BTreeMap<String, String>>> {
    let Some(path) = path else {
        return Ok(BTreeMap::new());
    };
    let payload = load_json_object_file(path, "Panel ID map")?;
    let object = value_as_object(&payload, "Panel ID map must be a JSON object.")?;
    let mut normalized = BTreeMap::new();
    for (dashboard_uid, mapping_value) in object {
        let mapping_object = value_as_object(
            mapping_value,
            "Panel ID map values must be JSON objects keyed by source panel ID.",
        )?;
        normalized.insert(
            dashboard_uid.clone(),
            mapping_object
                .iter()
                .map(|(panel_id, target_panel_id)| {
                    (panel_id.clone(), value_to_string(target_panel_id))
                })
                .collect(),
        );
    }
    Ok(normalized)
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct AlertLinkageMappings {
    dashboard_uid_map: BTreeMap<String, String>,
    panel_id_map: BTreeMap<String, BTreeMap<String, String>>,
}

impl AlertLinkageMappings {
    pub(crate) fn load(
        dashboard_uid_path: Option<&Path>,
        panel_id_path: Option<&Path>,
    ) -> Result<AlertLinkageMappings> {
        Ok(AlertLinkageMappings {
            dashboard_uid_map: load_string_map(dashboard_uid_path, "Dashboard UID map")?,
            panel_id_map: load_panel_id_map(panel_id_path)?,
        })
    }

    pub(crate) fn resolve_dashboard_uid(&self, source_dashboard_uid: &str) -> String {
        self.dashboard_uid_map
            .get(source_dashboard_uid)
            .cloned()
            .unwrap_or_else(|| source_dashboard_uid.to_string())
    }

    pub(crate) fn resolve_panel_id(
        &self,
        source_dashboard_uid: &str,
        source_panel_id: &str,
    ) -> Option<String> {
        self.panel_id_map
            .get(source_dashboard_uid)
            .and_then(|mapping| mapping.get(source_panel_id))
            .cloned()
    }
}

pub(crate) fn value_to_string(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::String(text) => text.clone(),
        _ => value.to_string(),
    }
}
