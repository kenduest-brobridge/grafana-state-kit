use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Component, Path, PathBuf};

use reqwest::Method;
use serde_json::Value;

use crate::common::{message, Result};
use crate::dashboard::files::collect_dashboard_json_files as collect_json_files;
use crate::dashboard::{DashboardImportInputFormat, ImportArgs};
use crate::grafana_api::{
    dashboard_resource_path, validate_dashboard_resource_v2_list_response,
    DashboardResourceApiVersion,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct DashboardAutoRoutingDecision {
    selected: &'static str,
    namespace: Option<String>,
    api: String,
    fallback: &'static str,
    reason: String,
}

impl DashboardAutoRoutingDecision {
    fn stderr_line(&self, operation: &str) -> String {
        let (namespace, api) = match self.namespace.as_deref() {
            Some(value) if super::render::display_namespace(value) != value => {
                (" namespace=<redacted>".to_owned(), "<redacted>")
            }
            Some(value) => (format!(" namespace={value}"), self.api.as_str()),
            None => (String::new(), self.api.as_str()),
        };
        format!(
            "Dashboard {operation} routing: input=auto selected={}{} api={} fallback={} reason={}",
            self.selected, namespace, api, self.fallback, self.reason
        )
    }
}

pub(super) fn selection_stderr_line(resolved: &ResolvedAutoImport, operation: &str) -> String {
    if let Some(decision) = &resolved.decision {
        let mut line = decision.stderr_line(operation);
        if resolved.mixed {
            line.push_str(match (operation, resolved.args.input_format) {
                ("import", DashboardImportInputFormat::Raw) => ". Mixed backup: compare with dashboard diff --input-format raw.",
                ("import", DashboardImportInputFormat::ResourceV2) => ". Mixed backup: compare with dashboard diff on the same target and namespace.",
                ("diff", DashboardImportInputFormat::Raw) => ". Mixed backup: use dashboard import --input-format raw to keep this selection.",
                ("diff", DashboardImportInputFormat::ResourceV2) => ". Mixed backup: for import with --ensure-folders, use --input-format raw on both commands.",
                _ => "",
            });
        }
        return line;
    }
    let selected = match resolved.args.input_format {
        DashboardImportInputFormat::Raw => "raw",
        DashboardImportInputFormat::Provisioning => "provisioning",
        DashboardImportInputFormat::ResourceV2 => "resource-v2",
        DashboardImportInputFormat::Auto => unreachable!("auto input must be resolved"),
    };
    format!("Dashboard input format: selected={selected}")
}

#[derive(Debug, Clone)]
pub(super) struct ResolvedAutoImport {
    mixed: bool,
    pub(super) args: ImportArgs,
    pub(super) resource_v2_preflight_complete: bool,
    pub(super) decision: Option<DashboardAutoRoutingDecision>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct DashboardImportInventory {
    pub(super) raw: bool,
    unindexed_raw_dir: Option<PathBuf>,
    unindexed_v2_dir: Option<PathBuf>,
    pub(super) provisioning: bool,
    pub(super) resource_v1: bool,
    pub(super) resource_v2: bool,
    resource_v2_namespaces: BTreeSet<String>,
}

impl DashboardImportInventory {
    pub(super) fn resource_v2_namespace(&self, explicit: Option<&str>) -> Result<String> {
        if let Some(explicit) = explicit {
            let explicit = explicit.trim();
            if explicit.is_empty() {
                return Err(message("--resource-namespace must be non-empty."));
            }
            return Ok(explicit.to_string());
        }
        match self.resource_v2_namespaces.len() {
            0 => Ok("default".to_string()),
            1 => Ok(self.resource_v2_namespaces.iter().next().unwrap().clone()),
            _ => Err(message(format!(
                "Dashboard resource-v2 input contains multiple namespaces ({}); pass --resource-namespace to select the destination explicitly.",
                self.resource_v2_namespaces
                    .iter()
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(", ")
            ))),
        }
    }

    fn has_any_lane(&self) -> bool {
        self.raw || self.provisioning || self.resource_v1 || self.resource_v2
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum IndexedLane {
    Raw,
    Provisioning,
    ResourceV1,
    ResourceV2,
}

impl IndexedLane {
    fn field_name(self) -> &'static str {
        match self {
            Self::Raw => "raw_path",
            Self::Provisioning => "provisioning_path",
            Self::ResourceV1 => "resource_v1_path",
            Self::ResourceV2 => "resource_v2_path",
        }
    }
}

fn read_json(path: &Path) -> Result<Value> {
    let text = fs::read_to_string(path).map_err(|error| {
        message(format!(
            "Unable to read dashboard input {}: {error}",
            path.display()
        ))
    })?;
    serde_json::from_str(&text).map_err(|error| {
        message(format!(
            "Invalid dashboard JSON in {}: {error}",
            path.display()
        ))
    })
}

fn resource_api_version(document: &Value) -> Option<&str> {
    let object = document.as_object()?;
    if object.get("kind").and_then(Value::as_str) != Some("Dashboard") {
        return None;
    }
    object
        .get("apiVersion")
        .and_then(Value::as_str)
        .filter(|version| version.starts_with("dashboard.grafana.app/"))
}

fn classify_document(
    inventory: &mut DashboardImportInventory,
    path: &Path,
    expected_lane: Option<IndexedLane>,
    expected_uid: Option<&str>,
) -> Result<()> {
    let document = read_json(path)?;
    crate::dashboard::files::check_restore_input(&document)?;
    if document
        .as_object()
        .is_some_and(|object| object.contains_key("__inputs") || object.contains_key("__requires"))
    {
        return Err(message(format!(
            "Dashboard input {} is a Grafana UI prompt document; use the UI import flow or convert it to a Classic raw export before dashboard import.",
            path.display()
        )));
    }
    let version = resource_api_version(&document);
    if let Some(uid) = expected_uid {
        let actual = if version.is_some() {
            document.pointer("/metadata/name")
        } else {
            document.get("dashboard").unwrap_or(&document).get("uid")
        };
        if actual.and_then(Value::as_str) != Some(uid) {
            return Err(message(format!(
                "Dashboard export index UID does not match {}.",
                path.display()
            )));
        }
    }
    if matches!(
        (expected_lane, version),
        (
            Some(IndexedLane::ResourceV1),
            Some("dashboard.grafana.app/v2")
        ) | (
            Some(IndexedLane::ResourceV2),
            Some("dashboard.grafana.app/v1")
        )
    ) {
        return Err(message(format!(
            "Dashboard resource version does not match the indexed format: {}",
            path.display()
        )));
    }
    match version {
        Some("dashboard.grafana.app/v1") => {
            if matches!(
                expected_lane,
                Some(IndexedLane::Raw | IndexedLane::Provisioning)
            ) {
                return Err(message(format!(
                    "Dashboard input {} is a resource-v1 object but its export index classifies it as Classic.",
                    path.display()
                )));
            }
            inventory.resource_v1 = true;
        }
        Some("dashboard.grafana.app/v2") => {
            if matches!(
                expected_lane,
                Some(IndexedLane::Raw | IndexedLane::Provisioning)
            ) {
                return Err(message(format!(
                    "Dashboard input {} is a resource-v2 object but its export index classifies it as Classic.",
                    path.display()
                )));
            }
            let has_name = document
                .pointer("/metadata/name")
                .and_then(Value::as_str)
                .is_some_and(|name| !name.trim().is_empty());
            let has_spec = document.get("spec").and_then(Value::as_object).is_some();
            if !has_name || !has_spec {
                return Err(message(format!(
                    "Dashboard resource-v2 input {} requires a non-empty metadata.name and object-valued spec.",
                    path.display()
                )));
            }
            inventory.resource_v2 = true;
            let namespace = document
                .pointer("/metadata/namespace")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|namespace| !namespace.is_empty())
                .unwrap_or("default");
            inventory
                .resource_v2_namespaces
                .insert(namespace.to_string());
        }
        Some(other) if other.starts_with("dashboard.grafana.app/") => {
            return Err(message(format!(
                "Dashboard input {} uses unsupported resource API version {other:?}.",
                path.display()
            )));
        }
        _ => match expected_lane {
            Some(IndexedLane::ResourceV1 | IndexedLane::ResourceV2) => {
                return Err(message(format!(
                    "Dashboard input {} does not match the resource lane recorded by its export index.",
                    path.display()
                )));
            }
            Some(IndexedLane::Provisioning) => inventory.provisioning = true,
            Some(IndexedLane::Raw) | None => inventory.raw = true,
        },
    }
    Ok(())
}

// Older indexes may include the relative --output-dir before the variant.
pub(super) fn indexed_path<'a>(root: &Path, path: &'a Path) -> Result<&'a Path> {
    if path.is_absolute() || path.components().any(|part| part == Component::ParentDir) {
        return Ok(path);
    }
    let starts_with_lane = path.starts_with("raw")
        || path.starts_with("classic")
        || path.starts_with("resource-v1")
        || path.starts_with("resource-v2")
        || path.starts_with("provisioning");
    for prefix in path
        .ancestors()
        .skip(1)
        .take_while(|p| !p.as_os_str().is_empty())
    {
        if !root.ends_with(prefix) {
            continue;
        }
        let Ok(relative) = path.strip_prefix(prefix) else {
            continue;
        };
        let mut components = relative.components();
        let lane_path = if matches!(components.next(), Some(Component::Normal(name)) if name.to_string_lossy().starts_with("org_"))
        {
            components.as_path()
        } else {
            relative
        };
        if ![
            "raw",
            "provisioning",
            "classic",
            "resource-v1",
            "resource-v2",
        ]
        .iter()
        .any(|lane| lane_path.starts_with(lane))
        {
            continue;
        }
        if root.join(path).try_exists()? {
            if starts_with_lane && !root.join(relative).try_exists()? {
                return Ok(path);
            }
            return Err(message(
                "Ambiguous dashboard index path. Select the intended export directory explicitly.",
            ));
        }
        return Ok(relative);
    }
    Ok(path)
}

pub(super) fn resolve_indexed_path(
    root: &Path,
    canonical_root: &Path,
    value: &str,
    index: &Value,
    variant: &str,
) -> Result<PathBuf> {
    let original = Path::new(value);
    let mut indexed_path = indexed_path(root, original)?;
    let variant = match variant {
        "resource_v1" => "resource-v1",
        "resource_v2" => "resource-v2",
        other => other,
    };
    // A moved relative export can prove its old prefix via the variant index.
    if indexed_path == original
        && original.is_relative()
        && !original.components().any(|c| c == Component::ParentDir)
        && matches!(
            variant,
            "raw" | "provisioning" | "resource-v1" | "resource-v2"
        )
    {
        if let Some(recorded) = index["variants"][variant]
            .as_str()
            .map(Path::new)
            .filter(|p| p.ends_with(Path::new(variant).join("index.json")))
        {
            if let Some(mut prefix) = recorded.parent().and_then(Path::parent) {
                let mut lane = PathBuf::from(variant);
                if matches!(variant, "raw" | "provisioning")
                    && prefix.ends_with("classic")
                    && (index["variants"]["resource-v2"].is_string()
                        || index["variants"]["resource-v1"].is_string()
                        || root.join("classic").try_exists()?)
                {
                    prefix = prefix.parent().unwrap_or(prefix);
                    lane = Path::new("classic").join(variant);
                }
                if let Ok(relative) = original.strip_prefix(prefix) {
                    if relative != original && relative.starts_with(lane) {
                        reject_indexed_path_symlinks(root, original)?;
                        if root.join(original).try_exists()? {
                            return Err(message("Ambiguous dashboard index path. Select the intended export directory explicitly."));
                        }
                        indexed_path = relative;
                    }
                }
            }
        }
    }
    reject_indexed_path_symlinks(root, indexed_path)?;
    let candidate = if indexed_path.is_absolute() {
        indexed_path.to_path_buf()
    } else {
        root.join(indexed_path)
    };
    let canonical = fs::canonicalize(&candidate).map_err(|error| {
        message(format!(
            "Dashboard export index path cannot be resolved: {}: {error}",
            candidate.display()
        ))
    })?;
    if !canonical.starts_with(canonical_root) {
        return Err(message(format!(
            "Dashboard export index path resolves outside input root: {}",
            candidate.display()
        )));
    }
    if !canonical.is_file() {
        return Err(message(format!(
            "Dashboard export index path is not a file: {}",
            candidate.display()
        )));
    }
    Ok(canonical)
}

fn reject_indexed_path_symlinks(root: &Path, indexed_path: &Path) -> Result<()> {
    let relative = if indexed_path.is_absolute() {
        indexed_path.strip_prefix(root).map_err(|_| {
            message(format!(
                "Dashboard export index path is outside input root: {}",
                indexed_path.display()
            ))
        })?
    } else {
        indexed_path
    };
    let mut current = root.to_path_buf();
    for component in relative.components() {
        match component {
            Component::CurDir => continue,
            Component::Normal(value) => current.push(value),
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(message(format!(
                    "Dashboard export index path contains an unsafe component: {}",
                    indexed_path.display()
                )))
            }
        }
        match fs::symlink_metadata(&current) {
            Ok(metadata) if metadata.file_type().is_symlink() => {
                return Err(message(format!(
                    "Dashboard index does not follow symbolic links: {}",
                    current.display()
                )))
            }
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => break,
            Err(error) => return Err(error.into()),
        }
    }
    Ok(())
}

pub(in crate::dashboard) fn verify_export_variant(
    root: &Path,
    directory: &Path,
    variant: &str,
) -> Result<()> {
    let mismatch = || {
        message(format!(
        "Dashboard export index does not match {}. Check for missing or extra files, or explicitly select the intended directory.",
        directory.display()
    ))
    };
    let index_path = root.join("index.json");
    if index_path.is_symlink() || !index_path.is_file() {
        return Err(mismatch());
    }
    let index = read_json(&index_path)?;
    if index["kind"] != crate::dashboard::ROOT_INDEX_KIND
        || index["schemaVersion"] != crate::dashboard::TOOL_SCHEMA_VERSION
    {
        return Err(mismatch());
    }
    let canonical_root = fs::canonicalize(root)?;
    let key = format!("{variant}_path");
    let mut expected = BTreeSet::new();
    for item in index["items"].as_array().ok_or_else(mismatch)? {
        let path = item[&key].as_str().ok_or_else(mismatch)?;
        if !expected.insert(resolve_indexed_path(
            root,
            &canonical_root,
            path,
            &index,
            variant,
        )?) {
            return Err(mismatch());
        }
    }
    let mut files = Vec::new();
    collect_json_files(directory, &mut files)?;
    for path in files {
        if !expected.remove(&fs::canonicalize(path)?) {
            return Err(mismatch());
        }
    }
    if !expected.is_empty() {
        return Err(mismatch());
    }
    Ok(())
}

pub(super) fn indexed_lane_paths(
    root: &Path,
    index: &Value,
    field: &str,
) -> Result<BTreeMap<PathBuf, Option<String>>> {
    let items = index["items"]
        .as_array()
        .ok_or_else(|| message("Dashboard export index must contain an items array."))?;
    let mut paths = BTreeMap::new();
    if items.iter().all(|item| item[field].is_null()) {
        return Ok(paths);
    }
    let canonical_root = fs::canonicalize(root)?;
    for item in items {
        let path = item[field]
            .as_str()
            .filter(|p| !p.trim().is_empty())
            .ok_or_else(|| {
                message(format!(
                    "Incomplete dashboard export index: missing or invalid {field}."
                ))
            })?;
        let resolved = resolve_indexed_path(
            root,
            &canonical_root,
            path,
            index,
            field.trim_end_matches("_path"),
        )?;
        // Older indexes may omit the UID.
        let uid = item
            .get("uid")
            .map(|value| {
                value
                    .as_str()
                    .filter(|s| !s.trim().is_empty())
                    .map(str::to_owned)
                    .ok_or_else(|| message("Invalid dashboard UID in export index."))
            })
            .transpose()?;
        if paths.insert(resolved, uid).is_some() {
            return Err(message(format!(
                "Duplicate {field} in dashboard export index."
            )));
        }
    }
    Ok(paths)
}

pub(super) fn validate_empty_native_lane(directory: &Path, variant: &str) -> Result<()> {
    let fail = || {
        message(format!(
            "Invalid empty dashboard {variant} export: {}",
            directory.display()
        ))
    };
    if directory.is_symlink() || !directory.is_dir() {
        return Err(fail());
    }
    let index = directory.join("index.json");
    let metadata_path = directory.join("export-metadata.json");
    let objects = directory.join("objects");
    if index.is_symlink() || metadata_path.is_symlink() || objects.is_symlink() || !objects.is_dir()
    {
        return Err(fail());
    }
    let metadata = crate::dashboard::files::load_export_metadata(directory, Some(variant))?
        .ok_or_else(fail)?;
    if metadata.dashboard_count != 0
        || metadata.index_file != "index.json"
        || !read_json(&index)?.as_array().is_some_and(Vec::is_empty)
    {
        return Err(fail());
    }
    let mut files = Vec::new();
    // Direct imports scan the complete lane, including files beside objects/.
    collect_json_files(directory, &mut files)?;
    if !files.is_empty() {
        return Err(fail());
    }
    Ok(())
}

pub(super) fn validate_native_empty_marker(directory: &Path, variant: &str) -> Result<bool> {
    let metadata_path = directory.join("export-metadata.json");
    if metadata_path.is_symlink() {
        return Err(message(
            "Dashboard export metadata must not be a symbolic link.",
        ));
    }
    let Some(metadata) = crate::dashboard::files::load_export_metadata(directory, Some(variant))?
    else {
        return Ok(false);
    };
    if metadata.dashboard_count == 0 {
        validate_empty_native_lane(directory, variant)?;
        return Ok(true);
    }
    Ok(false)
}

fn inventory_from_export_index(root: &Path) -> Result<Option<DashboardImportInventory>> {
    let index_path = root.join("index.json");
    match fs::symlink_metadata(&index_path) {
        Ok(metadata) if metadata.file_type().is_symlink() => {
            return Err(message(format!(
                "Dashboard auto-detection does not follow symbolic links: {}",
                index_path.display()
            )))
        }
        Ok(metadata) if metadata.is_file() => {}
        Ok(_) => return Ok(None),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error.into()),
    }
    let index = read_json(&index_path)?;
    if index.get("kind").and_then(Value::as_str) != Some(crate::dashboard::ROOT_INDEX_KIND) {
        return Ok(None);
    }
    let lanes = [
        IndexedLane::Raw,
        IndexedLane::Provisioning,
        IndexedLane::ResourceV1,
        IndexedLane::ResourceV2,
    ];
    let mut inventory = DashboardImportInventory::default();
    if index["items"].as_array().is_some_and(Vec::is_empty) {
        if index["schemaVersion"] != crate::dashboard::TOOL_SCHEMA_VERSION {
            return Err(message("Unsupported dashboard export index schemaVersion."));
        }
        if root.join("export-metadata.json").is_symlink() {
            return Err(message(
                "Dashboard export metadata must not be a symbolic link.",
            ));
        }
        let root_manifest = crate::dashboard::files::resolve_dashboard_export_root(root)?
            .ok_or_else(|| message("Empty dashboard export requires root metadata."))?;
        if !root_manifest.manifest.scope_kind.is_root()
            || root_manifest.manifest.metadata.dashboard_count != 0
            || root_manifest.manifest.metadata.index_file != "index.json"
        {
            return Err(message(
                "Empty dashboard export requires consistent root metadata.",
            ));
        }
        if root_manifest.manifest.scope_kind.is_aggregate() {
            inventory.raw = true;
            return Ok(Some(inventory));
        }
        let variants = index["variants"]
            .as_object()
            .ok_or_else(|| message("Empty dashboard export requires a variants object."))?;
        for variant in ["raw", "resource-v1", "resource-v2"] {
            if variants
                .get(variant)
                .is_some_and(|value| !value.is_null() && !value.is_string())
            {
                return Err(message(format!(
                    "Invalid {variant} variant path in empty dashboard export."
                )));
            }
        }
        if let Some(path) = index["variants"]["raw"].as_str() {
            // This path names the index itself, not a dashboard item with an old output prefix.
            let resolved =
                resolve_indexed_path(root, &fs::canonicalize(root)?, path, &index, "raw-index")?;
            let raw = resolved
                .parent()
                .ok_or_else(|| message("Invalid empty raw index path."))?
                .to_path_buf();
            if raw != fs::canonicalize(root.join("raw")).unwrap_or_default()
                && raw != fs::canonicalize(root.join("classic/raw")).unwrap_or_default()
            {
                return Err(message(
                    "Empty dashboard export has an invalid raw index path.",
                ));
            }
            if !raw.is_dir() || raw.is_symlink() {
                return Err(message(
                    "Empty dashboard export has an invalid raw directory.",
                ));
            }
            if resolved != fs::canonicalize(raw.join("index.json"))? {
                return Err(message(
                    "Empty dashboard export has an invalid raw index path.",
                ));
            }
            verify_export_variant(root, &raw, "raw")?;
            if !crate::dashboard::discover_dashboard_files(&raw)?.is_empty() {
                return Err(message(
                    "Empty dashboard export contains stale raw dashboard files.",
                ));
            }
            inventory.raw = true;
        }
        for (variant, lane) in [
            ("resource-v1", IndexedLane::ResourceV1),
            ("resource-v2", IndexedLane::ResourceV2),
        ] {
            if let Some(path) = index["variants"][variant].as_str() {
                let directory = root.join(variant);
                let resolved =
                    resolve_indexed_path(root, &fs::canonicalize(root)?, path, &index, variant)?;
                if resolved != fs::canonicalize(directory.join("index.json"))? {
                    return Err(message(
                        "Empty dashboard export has an invalid native index path.",
                    ));
                }
                validate_empty_native_lane(&directory, variant)?;
                match lane {
                    IndexedLane::ResourceV1 => inventory.resource_v1 = true,
                    IndexedLane::ResourceV2 => inventory.resource_v2 = true,
                    _ => unreachable!(),
                }
            }
        }
        if !inventory.has_any_lane() {
            return Err(message(
                "Empty dashboard export requires an importable lane.",
            ));
        }
        return Ok(Some(inventory));
    }
    for lane in lanes {
        for (resolved, uid) in indexed_lane_paths(root, &index, lane.field_name())? {
            classify_document(&mut inventory, &resolved, Some(lane), uid.as_deref())?;
        }
    }
    if !inventory.has_any_lane() {
        return Err(message(format!(
            "Dashboard export index contains no importable dashboard paths: {}",
            index_path.display()
        )));
    }
    Ok(Some(inventory))
}

fn inventory_known_lane_directories(root: &Path) -> Result<Option<DashboardImportInventory>> {
    let lane_dirs = [
        (IndexedLane::Raw, "classic/raw"),
        (IndexedLane::Raw, "raw"),
        (IndexedLane::Provisioning, "classic/provisioning/dashboards"),
        (IndexedLane::Provisioning, "provisioning/dashboards"),
        (IndexedLane::ResourceV1, "resource-v1/objects"),
        (IndexedLane::ResourceV2, "resource-v2/objects"),
    ];
    let mut inventory = DashboardImportInventory::default();
    let mut found = false;
    for (lane, relative) in lane_dirs {
        let relative = Path::new(relative);
        if let Some(parent) = relative.parent() {
            reject_indexed_path_symlinks(root, parent)?;
        }
        let directory = root.join(relative);
        let metadata = match fs::symlink_metadata(&directory) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error.into()),
        };
        if metadata.file_type().is_symlink() {
            return Err(message(format!(
                "Dashboard auto-detection does not follow symbolic links: {}",
                directory.display()
            )));
        }
        if !metadata.is_dir() {
            continue;
        }
        if lane == IndexedLane::Raw {
            if inventory.unindexed_raw_dir.is_some() {
                return Err(message(
                    "Dashboard input contains multiple Classic raw directories. Select the intended directory explicitly.",
                ));
            }
            inventory.unindexed_raw_dir = Some(directory.clone());
        } else if lane == IndexedLane::ResourceV2 {
            inventory.unindexed_v2_dir = Some(directory.clone());
        }
        let mut files = Vec::new();
        collect_json_files(&directory, &mut files)?;
        if files.is_empty() {
            continue;
        }
        found = true;
        for path in files {
            classify_document(&mut inventory, &path, Some(lane), None)?;
        }
    }
    // Keep manifest validation and aggregate handling in the export root loader.
    if inventory.raw && crate::dashboard::files::resolve_dashboard_export_root(root)?.is_some() {
        inventory.unindexed_raw_dir = None;
    }
    Ok(found.then_some(inventory))
}

fn is_provisioning_root(root: &Path) -> bool {
    root.join("dashboards").is_dir()
        && (root.join("provisioning/dashboards.yaml").is_file()
            || root.file_name().and_then(|name| name.to_str()) == Some("provisioning"))
}

pub(super) fn inventory_dashboard_import_source(
    input_dir: &Path,
) -> Result<DashboardImportInventory> {
    match fs::symlink_metadata(input_dir) {
        Ok(metadata) if metadata.file_type().is_symlink() => {
            return Err(message(format!(
                "Dashboard auto-detection does not follow symbolic links: {}",
                input_dir.display()
            )))
        }
        Ok(metadata) if metadata.is_dir() => {}
        Ok(_) => {
            return Err(message(format!(
                "Import path is not a directory: {}",
                input_dir.display()
            )))
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Err(message(format!(
                "Import directory does not exist: {}",
                input_dir.display()
            )))
        }
        Err(error) => return Err(error.into()),
    }
    let native_lane = if input_dir.file_name().and_then(|name| name.to_str()) == Some("objects") {
        input_dir.parent().unwrap_or(input_dir)
    } else {
        input_dir
    };
    if native_lane.file_name().and_then(|name| name.to_str()) == Some("resource-v2")
        && validate_native_empty_marker(native_lane, "resource-v2")?
    {
        return Ok(DashboardImportInventory {
            resource_v2: true,
            ..DashboardImportInventory::default()
        });
    }
    if let Some(inventory) = inventory_from_export_index(input_dir)? {
        return Ok(inventory);
    }
    if let Some(inventory) = inventory_known_lane_directories(input_dir)? {
        return Ok(inventory);
    }
    if is_provisioning_root(input_dir) {
        let mut files = Vec::new();
        collect_json_files(&input_dir.join("dashboards"), &mut files)?;
        if files.is_empty() {
            return Err(message(format!(
                "No dashboard JSON files found in {}",
                input_dir.join("dashboards").display()
            )));
        }
        let mut inventory = DashboardImportInventory::default();
        for path in files {
            classify_document(&mut inventory, &path, Some(IndexedLane::Provisioning), None)?;
        }
        return Ok(inventory);
    }

    let mut files = Vec::new();
    collect_json_files(input_dir, &mut files)?;
    if files.is_empty() {
        if input_dir.file_name().and_then(|name| name.to_str()) == Some("resource-v2") {
            validate_empty_native_lane(input_dir, "resource-v2")?;
            return Ok(DashboardImportInventory {
                resource_v2: true,
                ..DashboardImportInventory::default()
            });
        }
        if input_dir.file_name().and_then(|name| name.to_str()) == Some("raw")
            && crate::dashboard::discover_dashboard_files(input_dir).is_ok()
        {
            return Ok(DashboardImportInventory {
                raw: true,
                ..DashboardImportInventory::default()
            });
        }
        return Err(message(format!(
            "No dashboard JSON files found in {}",
            input_dir.display()
        )));
    }
    let mut inventory = DashboardImportInventory::default();
    for path in files {
        classify_document(&mut inventory, &path, None, None)?;
    }
    let resource_lanes = usize::from(inventory.resource_v1) + usize::from(inventory.resource_v2);
    if (inventory.raw && resource_lanes > 0) || resource_lanes > 1 {
        return Err(message(format!(
            "Dashboard auto-detection found mixed dashboard schemas in {}; use a generated combined export root or select one lane explicitly.",
            input_dir.display()
        )));
    }
    Ok(inventory)
}

fn first_classic_only_option(args: &ImportArgs) -> Option<&'static str> {
    [
        (args.org_id.is_some(), "--org-id"),
        (args.use_export_org, "--use-export-org"),
        (!args.only_org_id.is_empty(), "--only-org-id"),
        (args.create_missing_orgs, "--create-missing-orgs"),
        (
            args.require_matching_export_org,
            "--require-matching-export-org",
        ),
        (
            args.require_matching_folder_path,
            "--require-matching-folder-path",
        ),
        (args.ensure_folders, "--ensure-folders"),
        (args.strict_schema, "--strict-schema"),
        (
            args.target_schema_version.is_some(),
            "--target-schema-version",
        ),
    ]
    .into_iter()
    .find_map(|(enabled, flag)| enabled.then_some(flag))
}

fn classic_decision(
    selected: DashboardImportInputFormat,
    fallback: &'static str,
    reason: impl Into<String>,
) -> DashboardAutoRoutingDecision {
    DashboardAutoRoutingDecision {
        selected: match selected {
            DashboardImportInputFormat::Raw => "raw",
            DashboardImportInputFormat::Provisioning => "provisioning",
            DashboardImportInputFormat::Auto | DashboardImportInputFormat::ResourceV2 => {
                unreachable!("classic decision requires a Classic input lane")
            }
        },
        namespace: None,
        api: "/api/dashboards/db".to_string(),
        fallback,
        reason: reason.into(),
    }
}

fn resolved_classic(
    args: &ImportArgs,
    inventory: &DashboardImportInventory,
    selected: DashboardImportInputFormat,
    fallback: &'static str,
    reason: impl Into<String>,
) -> ResolvedAutoImport {
    let mut resolved_args = args.clone();
    resolved_args.input_format = selected;
    if selected == DashboardImportInputFormat::Raw {
        if let Some(raw_dir) = &inventory.unindexed_raw_dir {
            resolved_args.input_dir.clone_from(raw_dir);
        }
    }
    ResolvedAutoImport {
        mixed: inventory.raw && inventory.resource_v2,
        args: resolved_args,
        resource_v2_preflight_complete: false,
        decision: Some(classic_decision(selected, fallback, reason)),
    }
}

pub(super) fn resolve_auto_import_with_request<F>(
    request: &mut F,
    args: &ImportArgs,
) -> Result<ResolvedAutoImport>
where
    F: FnMut(Method, &str, &[(String, String)], Option<&Value>) -> Result<Option<Value>>,
{
    if args.input_format != DashboardImportInputFormat::Auto {
        return Ok(ResolvedAutoImport {
            mixed: false,
            args: args.clone(),
            resource_v2_preflight_complete: false,
            decision: None,
        });
    }

    let inventory = inventory_dashboard_import_source(&args.input_dir)?;
    if let (true, Some(flag)) = (inventory.raw, first_classic_only_option(args)) {
        return Ok(resolved_classic(
            args,
            &inventory,
            DashboardImportInputFormat::Raw,
            "not-needed",
            format!("{flag} requires Classic; using the independent classic raw artifact"),
        ));
    }

    if inventory.resource_v2 {
        if let Some(flag) = first_classic_only_option(args) {
            return Err(message(format!(
                "{flag} is not supported with auto-selected resource-v2 input; resource-v2 import is single-namespace and uses native schema validation."
            )));
        }
        let namespace = inventory.resource_v2_namespace(args.resource_namespace.as_deref())?;
        let collection = dashboard_resource_path(DashboardResourceApiVersion::V2, &namespace)?;
        let params = [("limit".to_string(), "1".to_string())];
        match request(Method::GET, &collection, &params, None) {
            Ok(value) => {
                validate_dashboard_resource_v2_list_response(value, &namespace)?;
                let mut resolved_args = args.clone();
                resolved_args.input_format = DashboardImportInputFormat::ResourceV2;
                if let Some(directory) = &inventory.unindexed_v2_dir {
                    resolved_args.input_dir.clone_from(directory);
                }
                resolved_args.resource_namespace = Some(namespace.clone());
                return Ok(ResolvedAutoImport {
                    mixed: inventory.raw,
                    args: resolved_args,
                    resource_v2_preflight_complete: true,
                    decision: Some(DashboardAutoRoutingDecision {
                        selected: "resource-v2",
                        namespace: Some(namespace),
                        api: collection,
                        fallback: if inventory.raw {
                            "classic-raw-on-404"
                        } else {
                            "disabled"
                        },
                        reason:
                            "exact dashboard.grafana.app/v2 DashboardList endpoint is available"
                                .to_string(),
                    }),
                });
            }
            Err(error) if error.status_code() == Some(404) && inventory.raw => {
                return Ok(resolved_classic(
                    args,
                    &inventory,
                    DashboardImportInputFormat::Raw,
                    "used",
                    "resource-v2 unavailable (404); using the independent classic raw artifact",
                ));
            }
            Err(error) if error.status_code() == Some(404) => {
                return Err(message(format!(
                    "Grafana does not serve dashboard.grafana.app/v2 in namespace {namespace}, and this input contains no Classic raw artifact; no lossy fallback or schema conversion was attempted."
                )));
            }
            Err(error) => return Err(error),
        }
    }

    if inventory.raw {
        return Ok(resolved_classic(
            args,
            &inventory,
            DashboardImportInputFormat::Raw,
            "not-needed",
            "classic raw artifact detected",
        ));
    }
    if inventory.provisioning {
        return Ok(resolved_classic(
            args,
            &inventory,
            DashboardImportInputFormat::Provisioning,
            "not-needed",
            "Classic provisioning artifact detected",
        ));
    }
    if inventory.resource_v1 {
        return Err(message(
            "Dashboard auto-detection found only dashboard.grafana.app/v1 resources. Native resource-v1 import is not supported; re-export with Classic raw included or select a resource-v2 export from a compatible Grafana instance.",
        ));
    }
    Err(message(format!(
        "No supported dashboard import lane was found in {}.",
        args.input_dir.display()
    )))
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::Parser;
    use reqwest::Method;
    use serde_json::json;
    use std::fs;
    use tempfile::tempdir;

    fn write_json(path: &std::path::Path, value: &serde_json::Value) {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(
            path,
            format!("{}\n", serde_json::to_string_pretty(value).unwrap()),
        )
        .unwrap();
    }

    fn classic_dashboard(uid: &str) -> serde_json::Value {
        json!({
            "meta": {"folderUid": "general"},
            "dashboard": {"id": null, "uid": uid, "title": "CPU", "panels": []}
        })
    }

    fn resource_v2(name: &str, namespace: Option<&str>) -> serde_json::Value {
        let mut value = json!({
            "apiVersion": "dashboard.grafana.app/v2",
            "kind": "Dashboard",
            "metadata": {"name": name},
            "spec": {"title": "CPU", "elements": {}}
        });
        if let Some(namespace) = namespace {
            value["metadata"]["namespace"] = json!(namespace);
        }
        value
    }

    fn import_args(input_dir: &std::path::Path) -> crate::dashboard::ImportArgs {
        match crate::dashboard::DashboardCliArgs::try_parse_from([
            "grafana-util",
            "import",
            "--input-dir",
            input_dir.to_str().unwrap(),
            "--dry-run",
        ])
        .unwrap()
        .command
        {
            crate::dashboard::DashboardCommand::Import(args) => args,
            _ => panic!("expected dashboard import"),
        }
    }

    fn diff_args(input_dir: &Path) -> crate::dashboard::DiffArgs {
        match crate::dashboard::DashboardCliArgs::try_parse_from([
            "grafana-util",
            "diff",
            "--input-dir",
            input_dir.to_str().unwrap(),
        ])
        .unwrap()
        .command
        {
            crate::dashboard::DashboardCommand::Diff(args) => args,
            _ => panic!("expected dashboard diff"),
        }
    }

    #[test]
    fn default_directory_diff_probes_once_and_only_falls_back_on_collection_404() {
        let temp = tempdir().unwrap();
        let root = temp.path();
        write_json(
            &root.join("classic/raw/cpu.json"),
            &classic_dashboard("cpu"),
        );
        write_json(
            &root.join("resource-v2/objects/cpu.json"),
            &resource_v2("cpu", Some("team")),
        );
        let mut args = diff_args(root);
        let collection = "/apis/dashboard.grafana.app/v2/namespaces/team/dashboards";
        let raw = "/api/dashboards/uid/cpu";
        for status in [200, 401, 403, 404, 500] {
            let mut calls = Vec::new();
            let result = super::super::compare::diff_dashboards_with_request(
                |method, path, _, _| {
                    assert_eq!(method, Method::GET);
                    calls.push(path.to_string());
                    if path == collection {
                        if status != 200 {
                            return Err(crate::common::api_response(status, path, "failure"));
                        }
                        return Ok(Some(json!({
                            "apiVersion":"dashboard.grafana.app/v2","kind":"DashboardList","items":[]
                        })));
                    }
                    Err(crate::common::api_response(404, path, "missing"))
                },
                &args,
            );
            if matches!(status, 200 | 404) {
                assert_eq!(result.unwrap(), 1);
                let item = format!("{collection}/cpu");
                assert_eq!(calls, [collection, if status == 200 { &item } else { raw }]);
            } else {
                assert_eq!(result.unwrap_err().status_code(), Some(status));
                assert_eq!(calls, [collection]);
            }
        }
        args.input_format = Some(DashboardImportInputFormat::Raw);
        args.input_dir = root.join("classic/raw");
        let count = super::super::compare::diff_dashboards_with_request(
            |_, path, _, _| {
                assert_eq!(path, raw);
                Err(crate::common::api_response(404, path, "missing"))
            },
            &args,
        )
        .unwrap();
        assert_eq!(count, 1);
    }

    #[test]
    fn empty_classic_export_is_indexed_and_rejects_stale_files() {
        let temp = tempdir().unwrap();
        let mut args = match crate::dashboard::DashboardCliArgs::try_parse_from([
            "grafana-util",
            "export",
            "--output-dir",
            temp.path().to_str().unwrap(),
            "--without-prompt",
            "--without-provisioning",
        ])
        .unwrap()
        .command
        {
            crate::dashboard::DashboardCommand::Export(args) => args,
            _ => panic!("expected export"),
        };
        args.overwrite = true;
        let export = || {
            crate::dashboard::export::export_dashboards_with_request(
                |_, path, _, _| match path {
                    "/api/org" => Ok(Some(json!({"id": 1, "name": "Main"}))),
                    "/api/datasources" | "/api/search" => Ok(Some(json!([]))),
                    _ => panic!("unexpected request {path}"),
                },
                &args,
            )
        };
        assert_eq!(export().unwrap(), 0);
        assert_eq!(
            super::super::compare::diff_dashboards_with_request(
                |_, path, _, _| panic!("unexpected request {path}"),
                &diff_args(temp.path()),
            )
            .unwrap(),
            0
        );
        let inventory = inventory_dashboard_import_source(temp.path()).unwrap();
        assert!(inventory.raw);
        assert!(
            inventory_dashboard_import_source(&temp.path().join("raw"))
                .unwrap()
                .raw
        );
        assert!(
            crate::dashboard::discover_dashboard_files(&temp.path().join("raw"))
                .unwrap()
                .is_empty()
        );
        fs::write(
            temp.path().join("raw/stale.json"),
            r#"{"uid":"stale","title":"old"}"#,
        )
        .unwrap();
        assert!(inventory_dashboard_import_source(temp.path()).is_err());
        assert!(export()
            .unwrap_err()
            .to_string()
            .contains("existing dashboard files"));
    }

    #[test]
    fn empty_import_requires_a_valid_index_and_metadata() {
        let temp = tempdir().unwrap();
        fs::create_dir(temp.path().join("raw")).unwrap();
        write_json(
            &temp.path().join("index.json"),
            &json!({
                "kind": crate::dashboard::ROOT_INDEX_KIND,
                "schemaVersion": crate::dashboard::TOOL_SCHEMA_VERSION,
                "items": [], "variants": {"raw": "raw/index.json"}
            }),
        );
        assert!(inventory_dashboard_import_source(temp.path()).is_err());
        assert!(crate::dashboard::discover_dashboard_files(&temp.path().join("raw")).is_err());
        let raw = temp.path().join("raw");
        let mut metadata = json!({
            "schemaVersion": crate::dashboard::TOOL_SCHEMA_VERSION,
            "kind": crate::dashboard::ROOT_INDEX_KIND,
            "variant": "raw", "dashboardCount": 0, "indexFile": "index.json"
        });
        write_json(&raw.join("export-metadata.json"), &metadata);
        write_json(&raw.join("index.json"), &json!([]));
        assert!(crate::dashboard::discover_dashboard_files(&raw)
            .unwrap()
            .is_empty());
        write_json(&raw.join("index.json"), &json!({}));
        assert!(crate::dashboard::discover_dashboard_files(&raw).is_err());
        write_json(&raw.join("index.json"), &json!([]));
        metadata["dashboardCount"] = json!(1);
        write_json(&raw.join("export-metadata.json"), &metadata);
        assert!(crate::dashboard::discover_dashboard_files(&raw).is_err());
    }

    #[test]
    fn empty_native_export_routes_and_rejects_inconsistent_inputs() {
        let temp = tempdir().unwrap();
        let root = temp.path();
        let lane = root.join("resource-v2");
        fs::create_dir_all(lane.join("objects")).unwrap();
        let metadata = |variant| {
            json!({
                "schemaVersion": crate::dashboard::TOOL_SCHEMA_VERSION,
                "kind": crate::dashboard::ROOT_INDEX_KIND,
                "variant": variant, "dashboardCount": 0, "indexFile": "index.json"
            })
        };
        write_json(&root.join("export-metadata.json"), &metadata("root"));
        write_json(
            &root.join("index.json"),
            &json!({
                "kind": crate::dashboard::ROOT_INDEX_KIND,
                "schemaVersion": crate::dashboard::TOOL_SCHEMA_VERSION,
                "items": [], "variants": {"resource-v2": "resource-v2/index.json"}
            }),
        );
        write_json(&lane.join("export-metadata.json"), &metadata("resource-v2"));
        write_json(&lane.join("index.json"), &json!([]));

        assert!(inventory_dashboard_import_source(root).unwrap().resource_v2);
        assert!(
            inventory_dashboard_import_source(&lane)
                .unwrap()
                .resource_v2
        );
        assert!(
            super::super::resource_v2::discover_dashboard_v2_resources(root)
                .unwrap()
                .is_empty()
        );
        assert!(
            super::super::resource_v2::discover_dashboard_v2_resources(&lane)
                .unwrap()
                .is_empty()
        );
        let args = import_args(root);
        let mut probe = |_: Method, _: &str, _: &[(String, String)], _: Option<&Value>| {
            Ok(Some(json!({
                "apiVersion": "dashboard.grafana.app/v2", "kind": "DashboardList",
                "metadata": {}, "items": []
            })))
        };
        assert_eq!(
            resolve_auto_import_with_request(&mut probe, &args)
                .unwrap()
                .args
                .input_format,
            DashboardImportInputFormat::ResourceV2
        );
        assert_eq!(
            super::super::resource_v2::run_dashboard_v2_import_with_request_preflight(
                &mut probe, &args, false, None, &args
            )
            .unwrap(),
            0
        );
        let mut denied = |_: Method, _: &str, _: &[(String, String)], _: Option<&Value>| {
            Err(crate::common::api_response(403, "probe", "denied"))
        };
        assert_eq!(
            resolve_auto_import_with_request(&mut denied, &args)
                .unwrap_err()
                .status_code(),
            Some(403)
        );
        let mut missing = |_: Method, _: &str, _: &[(String, String)], _: Option<&Value>| {
            Err(crate::common::api_response(404, "probe", "missing"))
        };
        assert!(resolve_auto_import_with_request(&mut missing, &args)
            .unwrap_err()
            .to_string()
            .contains("no Classic raw artifact"));

        let raw = root.join("classic/raw");
        fs::create_dir_all(&raw).unwrap();
        write_json(&raw.join("export-metadata.json"), &metadata("raw"));
        write_json(&raw.join("index.json"), &json!([]));
        write_json(
            &root.join("index.json"),
            &json!({
                "kind": crate::dashboard::ROOT_INDEX_KIND,
                "schemaVersion": crate::dashboard::TOOL_SCHEMA_VERSION,
                "items": [], "variants": {"raw": "classic/raw/index.json", "resource-v2": "resource-v2/index.json"}
            }),
        );
        let inventory = inventory_dashboard_import_source(root).unwrap();
        assert!(inventory.raw && inventory.resource_v2);
        assert_eq!(
            resolve_auto_import_with_request(&mut missing, &args)
                .unwrap()
                .args
                .input_format,
            DashboardImportInputFormat::Raw
        );
        write_json(&raw.join("stale.json"), &classic_dashboard("stale"));
        assert!(inventory_dashboard_import_source(root).is_err());
        fs::remove_file(raw.join("stale.json")).unwrap();

        write_json(&lane.join("index.json"), &json!({}));
        assert!(inventory_dashboard_import_source(root).is_err());
        assert!(super::super::resource_v2::discover_dashboard_v2_resources(root).is_err());
        write_json(&lane.join("index.json"), &json!([]));
        write_json(&lane.join("stale.json"), &resource_v2("stale", None));
        assert!(super::super::resource_v2::discover_dashboard_v2_resources(&lane).is_err());
        assert!(inventory_dashboard_import_source(&lane).is_err());
        fs::remove_file(lane.join("stale.json")).unwrap();
        write_json(
            &lane.join("objects/stale.json"),
            &resource_v2("stale", None),
        );
        assert!(inventory_dashboard_import_source(root).is_err());
        assert!(inventory_dashboard_import_source(&lane).is_err());
        assert!(inventory_dashboard_import_source(&lane.join("objects")).is_err());
        assert!(super::super::resource_v2::discover_dashboard_v2_resources(&lane).is_err());
        assert!(
            super::super::resource_v2::discover_dashboard_v2_resources(&lane.join("objects"))
                .is_err()
        );

        let v1 = root.join("resource-v1");
        fs::create_dir_all(v1.join("objects")).unwrap();
        write_json(&v1.join("export-metadata.json"), &metadata("resource-v1"));
        write_json(&v1.join("index.json"), &json!([]));
        write_json(
            &root.join("index.json"),
            &json!({
                "kind": crate::dashboard::ROOT_INDEX_KIND,
                "schemaVersion": crate::dashboard::TOOL_SCHEMA_VERSION,
                "items": [], "variants": {"resource-v1": "resource-v1/index.json"}
            }),
        );
        assert!(inventory_dashboard_import_source(root).unwrap().resource_v1);
        assert!(resolve_auto_import_with_request(&mut probe, &args)
            .unwrap_err()
            .to_string()
            .contains("resource-v1 import is not supported"));
    }

    fn write_combined_root(root: &std::path::Path) {
        write_json(
            &root.join("classic/raw/cpu.json"),
            &classic_dashboard("cpu"),
        );
        write_json(
            &root.join("resource-v2/objects/cpu.json"),
            &resource_v2("cpu", Some("team-ops")),
        );
        write_json(
            &root.join("index.json"),
            &json!({
                "kind": crate::dashboard::ROOT_INDEX_KIND,
                "items": [{
                    "raw_path": "classic/raw/cpu.json",
                    "resource_v2_path": "resource-v2/objects/cpu.json"
                }]
            }),
        );
    }

    #[test]
    fn moved_combined_export_keeps_classic_and_native_paths() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("renamed");
        write_combined_root(&root);
        write_json(
            &root.join("index.json"),
            &json!({
                "kind": crate::dashboard::ROOT_INDEX_KIND,
                "variants": {"raw":"old/classic/raw/index.json","resource-v2":"old/resource-v2/index.json"},
                "items":[{"raw_path":"old/classic/raw/cpu.json","resource_v2_path":"old/resource-v2/objects/cpu.json"}]
            }),
        );
        let inventory = inventory_dashboard_import_source(&root).unwrap();
        assert!(inventory.raw && inventory.resource_v2);
        write_json(
            &root.join("old/classic/raw/cpu.json"),
            &classic_dashboard("cpu"),
        );
        assert!(inventory_dashboard_import_source(&root)
            .unwrap_err()
            .to_string()
            .contains("Ambiguous"));
    }

    #[test]
    fn aggregate_index_resolves_relative_output_prefix_once() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("backup");
        for lane in ["raw", "classic/raw", "resource-v2/objects"] {
            let relative = std::path::PathBuf::from("org_1_Main")
                .join(lane)
                .join("cpu.json");
            let recorded = std::path::Path::new("backup").join(&relative);
            assert_eq!(super::indexed_path(&root, &recorded).unwrap(), relative);
            let duplicate = root.join(&recorded);
            std::fs::create_dir_all(duplicate.parent().unwrap()).unwrap();
            std::fs::write(duplicate, "{}").unwrap();
            assert!(super::indexed_path(&root, &recorded).is_err());
        }
    }

    #[test]
    fn indexed_auto_rejects_partial_or_misdirected_restores() {
        let temp = tempdir().unwrap();
        write_combined_root(temp.path());
        write_json(
            &temp.path().join("classic/raw/memory.json"),
            &classic_dashboard("memory"),
        );
        for item in [
            json!({"uid":"memory","raw_path":"classic/raw/memory.json"}),
            json!({"uid":"memory","raw_path":"classic/raw/cpu.json","resource_v2_path":"resource-v2/objects/cpu.json"}),
        ] {
            write_json(
                &temp.path().join("index.json"),
                &json!({
                    "kind": crate::dashboard::ROOT_INDEX_KIND,
                    "items":[{"uid":"cpu","raw_path":"classic/raw/cpu.json","resource_v2_path":"resource-v2/objects/cpu.json"},item]
                }),
            );
            assert!(
                inventory_dashboard_import_source(temp.path()).is_err(),
                "{item}"
            );
        }
    }

    #[test]
    fn inventory_classifies_a_direct_classic_raw_tree() {
        let temp = tempdir().unwrap();
        write_json(&temp.path().join("cpu.json"), &classic_dashboard("cpu"));

        let inventory = inventory_dashboard_import_source(temp.path()).unwrap();

        assert!(inventory.raw);
        assert!(!inventory.provisioning);
        assert!(!inventory.resource_v1);
        assert!(!inventory.resource_v2);
    }

    #[test]
    fn inventory_classifies_resource_v2_and_infers_its_namespace() {
        let temp = tempdir().unwrap();
        write_json(
            &temp.path().join("objects/cpu.json"),
            &resource_v2("cpu", Some("team-ops")),
        );

        let inventory = inventory_dashboard_import_source(temp.path()).unwrap();

        assert!(inventory.resource_v2);
        assert!(!inventory.raw);
        assert_eq!(inventory.resource_v2_namespace(None).unwrap(), "team-ops");
        assert_eq!(
            inventory
                .resource_v2_namespace(Some("destination"))
                .unwrap(),
            "destination"
        );
    }

    #[test]
    fn artifact_guard_rejects_external_v2_in_auto_and_explicit_modes() {
        let temp = tempdir().unwrap();
        let mut doc = resource_v2("cpu", None);
        let path = temp.path().join("renamed.json");
        for marker in [
            "grafana.app/export-label",
            "grafana.app/export-datasource-name",
        ] {
            doc["spec"]["annotations"] =
                json!([{"spec":{"query":{"group":"prometheus","labels":{(marker):"SECRET"}}}}]);
            write_json(&path, &doc);
            for error in [
                inventory_dashboard_import_source(temp.path())
                    .unwrap_err()
                    .to_string(),
                super::super::discover_dashboard_v2_resources(temp.path())
                    .unwrap_err()
                    .to_string(),
            ] {
                assert!(error.contains("datasource") && !error.contains("SECRET"));
            }
        }
        doc["spec"]["annotations"] = json!([]);
        doc["spec"]["labels"] = json!({"grafana.app/export-label":"unrelated"});
        write_json(&path, &doc);
        assert!(
            inventory_dashboard_import_source(temp.path())
                .unwrap()
                .resource_v2
        );
    }

    #[test]
    fn artifact_guard_rejects_nested_prompt_and_summary_in_classic_inputs() {
        let temp = tempdir().unwrap();
        let mut wrapped = classic_dashboard("cpu");
        wrapped["dashboard"]["__inputs"] = json!([{"type":"datasource","name":"DS"}]);
        for doc in [
            wrapped,
            json!({"schema":"grafana-util.resource-review/v1","redacted":true,"importable":false}),
        ] {
            write_json(&temp.path().join("renamed.json"), &doc);
            assert!(inventory_dashboard_import_source(temp.path()).is_err());
            assert!(crate::dashboard::files::build_import_payload(&doc, None, false, "").is_err());
        }
    }

    #[test]
    fn inventory_rejects_malformed_resource_v2_documents_as_resource_input() {
        let temp = tempdir().unwrap();
        write_json(
            &temp.path().join("objects/cpu.json"),
            &json!({
                "apiVersion": "dashboard.grafana.app/v2",
                "kind": "Dashboard"
            }),
        );

        let error = inventory_dashboard_import_source(temp.path()).unwrap_err();

        assert!(error.to_string().contains("resource-v2"));
        assert!(error.to_string().contains("metadata.name"));
    }

    #[test]
    fn resource_v2_namespace_defaults_only_when_documents_omit_it() {
        let temp = tempdir().unwrap();
        write_json(
            &temp.path().join("objects/cpu.json"),
            &resource_v2("cpu", None),
        );

        let inventory = inventory_dashboard_import_source(temp.path()).unwrap();

        assert_eq!(inventory.resource_v2_namespace(None).unwrap(), "default");
    }

    #[test]
    fn resource_v2_namespace_treats_omitted_documents_as_default_for_conflict_checks() {
        let temp = tempdir().unwrap();
        write_json(
            &temp.path().join("objects/explicit.json"),
            &resource_v2("explicit", Some("team-a")),
        );
        write_json(
            &temp.path().join("objects/implicit.json"),
            &resource_v2("implicit", None),
        );

        let inventory = inventory_dashboard_import_source(temp.path()).unwrap();
        let error = inventory.resource_v2_namespace(None).unwrap_err();

        assert!(error.to_string().contains("multiple namespaces"));
        assert!(error.to_string().contains("default"));
        assert!(error.to_string().contains("team-a"));
    }

    #[test]
    fn resource_v2_namespace_conflict_requires_an_explicit_override() {
        let temp = tempdir().unwrap();
        write_json(
            &temp.path().join("objects/cpu.json"),
            &resource_v2("cpu", Some("team-a")),
        );
        write_json(
            &temp.path().join("objects/memory.json"),
            &resource_v2("memory", Some("team-b")),
        );

        let inventory = inventory_dashboard_import_source(temp.path()).unwrap();
        let error = inventory.resource_v2_namespace(None).unwrap_err();

        assert!(error.to_string().contains("multiple namespaces"));
        assert!(error.to_string().contains("--resource-namespace"));
    }

    #[test]
    fn inventory_uses_a_combined_export_index_for_independent_raw_and_v2_lanes() {
        let temp = tempdir().unwrap();
        write_json(
            &temp.path().join("classic/raw/cpu.json"),
            &classic_dashboard("cpu"),
        );
        write_json(
            &temp.path().join("resource-v2/objects/cpu.json"),
            &resource_v2("cpu", Some("default")),
        );
        write_json(
            &temp.path().join("index.json"),
            &json!({
                "kind": crate::dashboard::ROOT_INDEX_KIND,
                "items": [{
                    "raw_path": "classic/raw/cpu.json",
                    "resource_v2_path": "resource-v2/objects/cpu.json"
                }]
            }),
        );

        let inventory = inventory_dashboard_import_source(temp.path()).unwrap();

        assert!(inventory.raw);
        assert!(inventory.resource_v2);
        assert_eq!(inventory.resource_v2_namespace(None).unwrap(), "default");
    }

    #[test]
    fn journey_dashboard_output_dir_named_raw_is_not_a_variant() {
        let temp = tempdir().unwrap();
        let root = temp.path().join("raw");
        let raw = root.join("raw");
        write_json(&raw.join("cpu.json"), &classic_dashboard("cpu"));
        write_json(
            &root.join("index.json"),
            &json!({
                "kind":crate::dashboard::ROOT_INDEX_KIND,"schemaVersion":1,
                "items":[{"raw_path":"raw/raw/cpu.json"}]
            }),
        );
        verify_export_variant(&root, &raw, "raw").unwrap();
    }

    #[test]
    fn migration_renamed_export_uses_recorded_variant_prefix_only() {
        let temp = tempdir().unwrap();
        let root = temp.path().join("mapped");
        let raw = root.join("raw");
        write_json(&raw.join("cpu.json"), &classic_dashboard("cpu"));
        let index = root.join("index.json");
        let mut data = json!({
            "kind":crate::dashboard::ROOT_INDEX_KIND,"schemaVersion":1,
            "variants":{"raw":"./backup/raw/index.json"},
            "items":[{"raw_path":"./backup/raw/cpu.json"}]
        });
        write_json(&index, &data);
        assert!(inventory_dashboard_import_source(&root).unwrap().raw);
        verify_export_variant(&root, &raw, "raw").unwrap();
        data["items"][0]["raw_path"] = json!("./other/raw/cpu.json");
        write_json(&index, &data);
        assert!(inventory_dashboard_import_source(&root).is_err());
        data["items"][0]["raw_path"] = json!("./backup/raw/../raw/cpu.json");
        write_json(&index, &data);
        assert!(inventory_dashboard_import_source(&root).is_err());
    }

    #[test]
    fn journey_relative_export_prefix_is_not_joined_twice() {
        let temp = tempdir().unwrap();
        let root = temp.path().join("backup");
        let path = root.join("raw/cpu.json");
        write_json(&path, &classic_dashboard("cpu"));
        write_json(
            &root.join("index.json"),
            &json!({
                "kind":crate::dashboard::ROOT_INDEX_KIND,"schemaVersion":1,
                "items":[{"raw_path":"backup/raw/cpu.json"}]
            }),
        );
        assert!(inventory_dashboard_import_source(&root).unwrap().raw);
        let raw = root.join("raw");
        verify_export_variant(&root, &raw, "raw").unwrap();
        write_json(&raw.join("stale.json"), &classic_dashboard("stale"));
        assert!(verify_export_variant(&root, &raw, "raw").is_err());
        write_json(
            &root.join("backup/raw/cpu.json"),
            &classic_dashboard("other"),
        );
        assert!(inventory_dashboard_import_source(&root).is_err());
    }

    #[test]
    fn inventory_rejects_an_export_index_path_that_escapes_the_input_root() {
        let temp = tempdir().unwrap();
        let outside = tempdir().unwrap();
        write_json(&outside.path().join("cpu.json"), &classic_dashboard("cpu"));
        write_json(
            &temp.path().join("index.json"),
            &json!({
                "kind": crate::dashboard::ROOT_INDEX_KIND,
                "items": [{"raw_path": outside.path().join("cpu.json")}]
            }),
        );

        let error = inventory_dashboard_import_source(temp.path()).unwrap_err();

        assert!(error.to_string().contains("outside input root"));
    }

    #[test]
    fn inventory_rejects_mixed_classic_and_resource_documents_without_an_export_index() {
        let temp = tempdir().unwrap();
        write_json(&temp.path().join("cpu.json"), &classic_dashboard("cpu"));
        write_json(
            &temp.path().join("memory.json"),
            &resource_v2("memory", Some("default")),
        );

        let error = inventory_dashboard_import_source(temp.path()).unwrap_err();

        assert!(error.to_string().contains("mixed dashboard schemas"));
    }

    #[test]
    fn auto_routing_rejects_grafana_ui_prompt_documents() {
        let temp = tempdir().unwrap();
        write_json(
            &temp.path().join("cpu.json"),
            &json!({
                "__inputs": [],
                "__requires": [],
                "dashboard": {"uid": "cpu", "title": "CPU", "panels": []}
            }),
        );
        let args = import_args(temp.path());

        let error = resolve_auto_import_with_request(
            &mut |_method, _path, _params, _payload| Ok(None),
            &args,
        )
        .unwrap_err();

        assert!(error.to_string().contains("Grafana UI prompt"));
    }

    #[test]
    fn inventory_recognizes_a_provisioning_root() {
        let temp = tempdir().unwrap();
        fs::create_dir_all(temp.path().join("provisioning")).unwrap();
        fs::write(
            temp.path().join("provisioning/dashboards.yaml"),
            "apiVersion: 1\nproviders: []\n",
        )
        .unwrap();
        write_json(
            &temp.path().join("dashboards/cpu.json"),
            &classic_dashboard("cpu"),
        );

        let inventory = inventory_dashboard_import_source(temp.path()).unwrap();

        assert!(inventory.provisioning);
        assert!(!inventory.raw);
    }

    #[cfg(unix)]
    #[test]
    fn inventory_rejects_a_symlinked_known_lane_directory() {
        let temp = tempdir().unwrap();
        let outside = tempdir().unwrap();
        write_json(&outside.path().join("cpu.json"), &resource_v2("cpu", None));
        fs::create_dir_all(temp.path().join("resource-v2")).unwrap();
        std::os::unix::fs::symlink(outside.path(), temp.path().join("resource-v2/objects"))
            .unwrap();

        let error = inventory_dashboard_import_source(temp.path()).unwrap_err();

        assert!(error.to_string().contains("symbolic links"));
    }

    #[cfg(unix)]
    #[test]
    fn inventory_rejects_a_symlinked_export_index() {
        let temp = tempdir().unwrap();
        let outside = tempdir().unwrap();
        write_json(&temp.path().join("cpu.json"), &classic_dashboard("cpu"));
        write_json(
            &outside.path().join("index.json"),
            &json!({
                "kind": crate::dashboard::ROOT_INDEX_KIND,
                "items": [{"raw_path": "cpu.json"}]
            }),
        );
        std::os::unix::fs::symlink(
            outside.path().join("index.json"),
            temp.path().join("index.json"),
        )
        .unwrap();

        let error = inventory_dashboard_import_source(temp.path()).unwrap_err();

        assert!(error.to_string().contains("symbolic links"));
        assert!(error.to_string().contains("index.json"));
    }

    #[cfg(unix)]
    #[test]
    fn inventory_rejects_an_indexed_file_symlink_inside_the_input_root() {
        let temp = tempdir().unwrap();
        write_json(&temp.path().join("cpu.json"), &classic_dashboard("cpu"));
        std::os::unix::fs::symlink("cpu.json", temp.path().join("linked.json")).unwrap();
        write_json(
            &temp.path().join("index.json"),
            &json!({
                "kind": crate::dashboard::ROOT_INDEX_KIND,
                "items": [{"raw_path": "linked.json"}]
            }),
        );

        let error = inventory_dashboard_import_source(temp.path()).unwrap_err();

        assert!(error.to_string().contains("symbolic links"));
        assert!(error.to_string().contains("linked.json"));
    }

    #[test]
    fn auto_routing_selects_direct_classic_input_without_a_resource_probe() {
        let temp = tempdir().unwrap();
        write_json(&temp.path().join("cpu.json"), &classic_dashboard("cpu"));
        let args = import_args(temp.path());
        let mut requested = false;

        let resolved = resolve_auto_import_with_request(
            &mut |_method, _path, _params, _payload| {
                requested = true;
                Ok(None)
            },
            &args,
        )
        .unwrap();

        assert_eq!(
            resolved.args.input_format,
            crate::dashboard::DashboardImportInputFormat::Raw
        );
        assert!(!requested);
        assert!(!resolved.resource_v2_preflight_complete);
        assert!(resolved
            .decision
            .unwrap()
            .stderr_line("import")
            .contains("/api/dashboards/db"));
    }

    #[test]
    fn unsafe_namespace_is_also_redacted_from_the_api_path() {
        let decision = DashboardAutoRoutingDecision {
            selected: "resource-v2",
            namespace: Some("token=secret".into()),
            api: "/apis/dashboard.grafana.app/v2/namespaces/token%3Dsecret/dashboards".into(),
            fallback: "disabled",
            reason: "available".into(),
        };
        assert!(!decision.stderr_line("import").contains("secret"));
    }

    #[test]
    fn mixed_backup_shows_how_to_compare_the_import_format() {
        let temp = tempdir().unwrap();
        write_combined_root(temp.path());
        let mut args = import_args(temp.path());
        args.input_format = DashboardImportInputFormat::Raw;
        let raw =
            resolve_auto_import_with_request(&mut |_, _, _, _| unreachable!(), &args).unwrap();
        assert_eq!(
            selection_stderr_line(&raw, "diff"),
            "Dashboard input format: selected=raw"
        );
        args.input_format = DashboardImportInputFormat::Auto;
        args.ensure_folders = true;
        let classic =
            resolve_auto_import_with_request(&mut |_, _, _, _| unreachable!(), &args).unwrap();
        let line = selection_stderr_line(&classic, "import");
        assert!(
            line.contains("--ensure-folders") && line.contains("diff --input-format raw"),
            "{line}"
        );
    }

    #[test]
    fn auto_routing_prefers_resource_v2_when_the_exact_collection_is_served() {
        let temp = tempdir().unwrap();
        write_combined_root(temp.path());
        let args = import_args(temp.path());
        let mut captured = None;

        let resolved = resolve_auto_import_with_request(
            &mut |method, path, params, _payload| {
                captured = Some((method, path.to_string(), params.to_vec()));
                Ok(Some(json!({
                    "apiVersion": "dashboard.grafana.app/v2",
                    "kind": "DashboardList",
                    "items": [],
                    "metadata": {}
                })))
            },
            &args,
        )
        .unwrap();

        assert_eq!(
            resolved.args.input_format,
            crate::dashboard::DashboardImportInputFormat::ResourceV2
        );
        assert_eq!(
            resolved.args.resource_namespace.as_deref(),
            Some("team-ops")
        );
        assert!(resolved.resource_v2_preflight_complete);
        let line = selection_stderr_line(&resolved, "import");
        assert!(
            line.contains("dashboard diff on the same target") && line.contains("team-ops"),
            "{line}"
        );
        let (method, path, params) = captured.unwrap();
        assert_eq!(method, Method::GET);
        assert_eq!(
            path,
            "/apis/dashboard.grafana.app/v2/namespaces/team-ops/dashboards"
        );
        assert_eq!(params, vec![("limit".to_string(), "1".to_string())]);
    }

    #[test]
    fn auto_routing_uses_its_own_raw_artifact_only_after_a_v2_404() {
        let temp = tempdir().unwrap();
        write_combined_root(temp.path());
        let args = import_args(temp.path());

        let resolved = resolve_auto_import_with_request(
            &mut |_method, path, _params, _payload| {
                Err(crate::common::api_response(
                    404,
                    path.to_string(),
                    "not found".to_string(),
                ))
            },
            &args,
        )
        .unwrap();

        assert_eq!(
            resolved.args.input_format,
            crate::dashboard::DashboardImportInputFormat::Raw
        );
        assert!(!resolved.resource_v2_preflight_complete);
        let line = selection_stderr_line(&resolved, "diff");
        assert!(line.contains("import --input-format raw"), "{line}");
        assert!(line.contains("resource-v2 unavailable (404)"), "{line}");
        assert!(line.contains("classic raw"), "{line}");
    }

    #[test]
    fn unindexed_dual_export_limits_preview_and_apply_to_classic_after_404() {
        let temp = tempdir().unwrap();
        let raw = temp.path().join("classic/raw");
        write_json(
            &raw.join("General/cpu.json"),
            &json!({"uid":"cpu","title":"Classic","schemaVersion":38}),
        );
        write_json(
            &raw.join("index.json"),
            &json!([{"uid":"cpu","folderUid":"leaf","folderPath":"Ops","orgId":"1"}]),
        );
        write_json(
            &raw.join("folders.json"),
            &json!([{"uid":"leaf","title":"Ops","path":"Ops","orgId":"1","org":"Main"}]),
        );
        write_json(
            &temp.path().join("resource-v2/objects/cpu.json"),
            &resource_v2("cpu", None),
        );
        for (preview, ensure_folders) in
            [(true, false), (false, false), (true, true), (false, true)]
        {
            let mut args = import_args(temp.path());
            args.dry_run = preview;
            args.json = preview;
            args.ensure_folders = ensure_folders;
            let mut writes = 0;
            let mut probes = 0;
            let mut request =
                |method: Method, path: &str, _: &[(String, String)], body: Option<&Value>| match (
                    method.as_str(),
                    path,
                ) {
                    ("GET", "/apis/dashboard.grafana.app/v2/namespaces/default/dashboards") => {
                        probes += 1;
                        Err(crate::common::api_response(404, path, "unsupported"))
                    }
                    ("GET", "/api/search") => Ok(Some(json!([]))),
                    ("GET", "/api/dashboards/uid/cpu") => {
                        Err(crate::common::api_response(404, path, "missing"))
                    }
                    ("GET", "/api/folders/leaf") if ensure_folders => {
                        Ok(Some(json!({"uid":"leaf","title":"Ops"})))
                    }
                    ("POST", "/api/dashboards/db") if !preview => {
                        writes += 1;
                        assert_eq!(body.unwrap()["dashboard"]["title"], "Classic");
                        if ensure_folders {
                            assert_eq!(body.unwrap()["folderUid"], "leaf");
                        }
                        Ok(Some(json!({"status":"success","uid":"cpu"})))
                    }
                    _ => panic!("Unexpected {method} {path}"),
                };
            if preview {
                let resolved = resolve_auto_import_with_request(&mut request, &args).unwrap();
                let report = super::super::dry_run::collect_import_dry_run_report_with_request(
                    request,
                    &resolved.args,
                )
                .unwrap();
                assert_eq!(report.dashboard_records.len(), 1);
                if ensure_folders {
                    assert_eq!(report.dashboard_records[0][4], "Ops");
                }
            } else {
                super::super::apply::import_dashboards_with_request(request, &args).unwrap();
            }
            assert_eq!(probes, usize::from(!ensure_folders));
            assert_eq!(writes, usize::from(!preview));
        }
    }

    #[test]
    fn unindexed_dual_export_cannot_bypass_a_root_manifest_with_missing_index() {
        let temp = tempdir().unwrap();
        write_json(
            &temp.path().join("classic/raw/cpu.json"),
            &classic_dashboard("cpu"),
        );
        write_json(
            &temp.path().join("export-metadata.json"),
            &json!({
                "kind": crate::dashboard::ROOT_INDEX_KIND,
                "schemaVersion": crate::dashboard::TOOL_SCHEMA_VERSION,
                "variant": "root",
                "dashboardCount": 1,
                "indexFile": "index.json"
            }),
        );
        let error = super::super::apply::import_dashboards_with_request(
            |method, path, _, _| panic!("Unexpected {method} {path}"),
            &import_args(temp.path()),
        )
        .unwrap_err();
        assert!(
            error.to_string().contains("index does not match"),
            "{error}"
        );
    }

    #[test]
    fn unindexed_dual_export_rejects_duplicate_raw_directories() {
        let temp = tempdir().unwrap();
        for path in ["classic/raw/cpu.json", "raw/cpu.json"] {
            write_json(&temp.path().join(path), &classic_dashboard("cpu"));
        }
        let error = inventory_dashboard_import_source(temp.path()).unwrap_err();
        assert!(
            error.to_string().contains("multiple Classic raw"),
            "{error}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn unindexed_dual_export_rejects_symlinked_classic_parent() {
        let temp = tempdir().unwrap();
        let external = tempdir().unwrap();
        write_json(
            &external.path().join("raw/cpu.json"),
            &classic_dashboard("cpu"),
        );
        std::os::unix::fs::symlink(external.path(), temp.path().join("classic")).unwrap();
        let error = inventory_dashboard_import_source(temp.path()).unwrap_err();
        assert!(error.to_string().contains("symbolic links"), "{error}");
    }

    #[test]
    fn auto_routing_rejects_a_malformed_v2_success_without_classic_fallback() {
        let temp = tempdir().unwrap();
        write_combined_root(temp.path());
        let args = import_args(temp.path());

        let error = resolve_auto_import_with_request(
            &mut |_method, _path, _params, _payload| {
                Ok(Some(json!({
                    "apiVersion": "dashboard.grafana.app/v2",
                    "kind": "Dashboard",
                    "items": []
                })))
            },
            &args,
        )
        .unwrap_err();

        assert!(error.to_string().contains("items array"));
        assert!(!error.to_string().contains("classic raw"));
    }

    #[test]
    fn auto_routing_never_treats_resource_authorization_failure_as_unsupported() {
        let temp = tempdir().unwrap();
        write_combined_root(temp.path());
        let args = import_args(temp.path());

        let error = resolve_auto_import_with_request(
            &mut |_method, path, _params, _payload| {
                Err(crate::common::api_response(
                    403,
                    path.to_string(),
                    "forbidden".to_string(),
                ))
            },
            &args,
        )
        .unwrap_err();

        assert_eq!(error.status_code(), Some(403));
    }

    #[test]
    fn auto_routing_rejects_resource_v2_only_input_when_the_api_is_missing() {
        let temp = tempdir().unwrap();
        write_json(
            &temp.path().join("objects/cpu.json"),
            &resource_v2("cpu", Some("default")),
        );
        let args = import_args(temp.path());

        let error = resolve_auto_import_with_request(
            &mut |_method, path, _params, _payload| {
                Err(crate::common::api_response(
                    404,
                    path.to_string(),
                    "not found".to_string(),
                ))
            },
            &args,
        )
        .unwrap_err();

        assert!(error.to_string().contains("no Classic raw artifact"));
        assert!(error.to_string().contains("no lossy fallback"));
    }

    #[test]
    fn auto_routing_rejects_classic_only_flags_before_probing_v2_only_input() {
        let temp = tempdir().unwrap();
        write_json(
            &temp.path().join("objects/cpu.json"),
            &resource_v2("cpu", Some("default")),
        );
        let mut args = import_args(temp.path());
        args.strict_schema = true;
        let mut requests = 0;

        let error = resolve_auto_import_with_request(
            &mut |_method, _path, _params, _payload| {
                requests += 1;
                Ok(Some(json!({
                    "apiVersion": "dashboard.grafana.app/v2",
                    "kind": "DashboardList",
                    "items": [],
                    "metadata": {}
                })))
            },
            &args,
        )
        .unwrap_err();

        assert!(error.to_string().contains("--strict-schema"));
        assert_eq!(requests, 0);
    }

    #[test]
    fn explicit_input_mode_bypasses_auto_inventory_and_capability_probes() {
        let temp = tempdir().unwrap();
        let mut args = import_args(temp.path());
        args.input_format = crate::dashboard::DashboardImportInputFormat::Raw;
        let mut requested = false;

        let resolved = resolve_auto_import_with_request(
            &mut |_method, _path, _params, _payload| {
                requested = true;
                Ok(None)
            },
            &args,
        )
        .unwrap();

        assert_eq!(
            resolved.args.input_format,
            crate::dashboard::DashboardImportInputFormat::Raw
        );
        assert!(resolved.decision.is_none());
        assert!(!requested);
        assert_eq!(
            selection_stderr_line(&resolved, "import"),
            "Dashboard input format: selected=raw"
        );
        for (format, name) in [
            (DashboardImportInputFormat::Provisioning, "provisioning"),
            (DashboardImportInputFormat::ResourceV2, "resource-v2"),
        ] {
            args.input_format = format;
            let resolved =
                resolve_auto_import_with_request(&mut |_, _, _, _| unreachable!(), &args).unwrap();
            assert_eq!(
                selection_stderr_line(&resolved, "diff"),
                format!("Dashboard input format: selected={name}")
            );
        }
    }

    #[test]
    fn auto_import_reuses_the_successful_v2_preflight_for_apply() {
        let temp = tempdir().unwrap();
        write_combined_root(temp.path());
        let args = import_args(temp.path());
        let collection_path =
            dashboard_resource_path(DashboardResourceApiVersion::V2, "team-ops").unwrap();
        let mut collection_requests = 0;
        let mut classic_requests = 0;

        crate::dashboard::import::import_dashboards_with_request(
            &mut |_method: Method,
                  path: &str,
                  _params: &[(String, String)],
                  _payload: Option<&Value>| {
                if path == collection_path {
                    collection_requests += 1;
                    return Ok(Some(json!({
                        "apiVersion": "dashboard.grafana.app/v2",
                        "kind": "DashboardList",
                        "items": [],
                        "metadata": {}
                    })));
                }
                if path.starts_with("/apis/dashboard.grafana.app/v2/") {
                    return Err(crate::common::api_response(
                        404,
                        path.to_string(),
                        "not found".to_string(),
                    ));
                }
                classic_requests += 1;
                Ok(None)
            },
            &args,
        )
        .unwrap();

        assert_eq!(collection_requests, 1);
        assert_eq!(classic_requests, 0);
    }

    #[test]
    fn auto_import_rejects_invalid_runtime_output_before_capability_probe() {
        let temp = tempdir().unwrap();
        write_json(
            &temp.path().join("objects/cpu.json"),
            &resource_v2("cpu", Some("default")),
        );
        let mut args = import_args(temp.path());
        args.dry_run = false;
        args.table = true;
        let mut requests = 0;

        let error = crate::dashboard::import::import_dashboards_with_request(
            &mut |_method: Method,
                  _path: &str,
                  _params: &[(String, String)],
                  _payload: Option<&Value>| {
                requests += 1;
                Ok(Some(json!({
                    "apiVersion": "dashboard.grafana.app/v2",
                    "kind": "DashboardList",
                    "items": [],
                    "metadata": {}
                })))
            },
            &args,
        )
        .unwrap_err();

        assert!(error.to_string().contains("--table"));
        assert_eq!(requests, 0);
    }
}
