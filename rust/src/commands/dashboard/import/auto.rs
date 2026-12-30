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

pub(super) fn first_classic_only_option(args: &ImportArgs) -> Option<&'static str> {
    [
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
    let classic_only = first_classic_only_option(args);
    if let (true, Some(flag)) = (inventory.raw, classic_only) {
        return Ok(resolved_classic(
            args,
            &inventory,
            DashboardImportInputFormat::Raw,
            "not-needed",
            format!("{flag} requires Classic; using the independent classic raw artifact"),
        ));
    }

    if inventory.resource_v2 {
        if let Some(flag) = classic_only {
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
#[path = "auto_tests.rs"]
mod tests;
