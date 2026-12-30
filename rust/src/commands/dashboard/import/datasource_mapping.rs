use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};

use serde_json::Value;

use super::super::resource_v2::ResourceV2ImportDocument;
use crate::common::{validation, Result};
use crate::dashboard::{
    is_builtin_datasource_ref, load_datasource_inventory, load_json_file, ExportMetadata,
    ImportArgs, DATASOURCE_INVENTORY_FILENAME,
};

pub(in crate::dashboard) fn validate_options(args: &ImportArgs) -> Result<()> {
    if args.map_datasource.is_empty() {
        return Ok(());
    }
    if args.use_export_org {
        return Err(validation(
            "--map-datasource requires a single-organization import.",
        ));
    }
    Mappings::parse(&args.map_datasource)?;
    Ok(())
}

#[derive(Default)]
struct Mappings<'a> {
    targets: BTreeMap<&'a str, &'a str>,
    used: BTreeSet<String>,
}

impl<'a> Mappings<'a> {
    fn parse(pairs: &'a [String]) -> Result<Self> {
        let mut mappings = Self::default();
        let invalid = || {
            validation("--map-datasource expects OLD=NEW with two distinct fixed datasource UIDs.")
        };
        for pair in pairs {
            let (old, new) = pair.split_once('=').ok_or_else(invalid)?;
            for uid in [old, new] {
                if uid.is_empty()
                    || uid == "."
                    || uid == ".."
                    || uid.contains(['=', '/', '\\', '$', '[', ']'])
                    || uid.chars().any(|c| c.is_whitespace() || c.is_control())
                    || is_builtin_datasource_ref(&Value::from(uid))
                {
                    return Err(invalid());
                }
            }
            if old == new {
                return Err(invalid());
            }
            if mappings.targets.insert(old, new).is_some() {
                return Err(validation(format!(
                    "Duplicate --map-datasource source UID {old:?}."
                )));
            }
        }
        Ok(mappings)
    }

    fn finish(self) -> Result<()> {
        for old in self.targets.keys() {
            if !self.used.contains(*old) {
                return Err(validation(format!("--map-datasource source UID {old:?} was not found in fixed dashboard datasource references.")));
            }
        }
        Ok(())
    }

    fn rewrite(
        &mut self,
        node: &mut Value,
        v2: bool,
        source_type: &mut impl FnMut(&str) -> Result<String>,
    ) -> Result<()> {
        match node {
            Value::Array(items) => {
                for item in items {
                    self.rewrite(item, v2, source_type)?;
                }
            }
            Value::Object(object) => {
                if v2 && object.get("kind").and_then(Value::as_str) == Some("DataQuery") {
                    let group = object
                        .get("group")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_owned();
                    if let Some(reference) = object.get_mut("datasource") {
                        self.map_reference(reference, Some(&group), source_type)?;
                    }
                    return Ok(());
                }
                for (key, child) in object {
                    if !v2 && key == "datasource" {
                        self.map_reference(child, None, source_type)?;
                    } else {
                        self.rewrite(child, v2, source_type)?;
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn map_reference(
        &mut self,
        reference: &mut Value,
        group: Option<&str>,
        source_type: &mut impl FnMut(&str) -> Result<String>,
    ) -> Result<()> {
        let key = if group.is_some() { "name" } else { "uid" };
        let Some(uid) = reference.get(key).and_then(Value::as_str) else {
            return Ok(());
        };
        let Some((&old, &new)) = self.targets.get_key_value(uid) else {
            return Ok(());
        };
        if is_builtin_datasource_ref(reference)
            || group.is_some_and(|g| crate::dashboard::BUILTIN_DATASOURCE_TYPES.contains(&g))
        {
            return Ok(());
        }
        if group.is_none() && reference["type"].as_str().unwrap_or_default().is_empty() {
            reference["type"] = Value::String(source_type(old)?);
        }
        let kind = group
            .or_else(|| reference["type"].as_str())
            .unwrap_or_default();
        if kind.trim().is_empty()
            || kind.contains('$')
            || kind.contains("[[")
            || crate::dashboard::BUILTIN_DATASOURCE_TYPES.contains(&kind)
        {
            return Err(validation(format!(
                "Cannot verify the datasource type for UID {old:?}."
            )));
        }
        reference[key] = Value::from(new);
        self.used.insert(old.to_string());
        Ok(())
    }
}

// Pin the mapped documents so live import writes exactly what preflight checked.
#[derive(Default)]
pub(crate) struct MappedDashboards {
    selected: Option<BTreeSet<PathBuf>>,
    documents: Option<BTreeMap<PathBuf, Value>>,
}

impl MappedDashboards {
    pub(super) fn pin_selected(documents: BTreeMap<PathBuf, Value>) -> Self {
        Self {
            selected: None,
            documents: Some(documents),
        }
    }

    pub(crate) fn prepare(
        args: &ImportArgs,
        files: &[PathBuf],
        root: &Path,
        metadata: Option<&ExportMetadata>,
    ) -> Result<Self> {
        if args.map_datasource.is_empty() {
            if args.if_match.is_some() || args.backup_dir.is_some() {
                let documents = files
                    .iter()
                    .map(|file| Ok((file.clone(), load_json_file(file)?)))
                    .collect::<Result<_>>()?;
                return Ok(Self::pin_selected(documents));
            }
            return Ok(Self {
                selected: args.interactive.then(|| files.iter().cloned().collect()),
                documents: None,
            });
        }
        Self::prepare_classic(&args.map_datasource, files, root, metadata)
    }

    pub(crate) fn prepare_classic(
        pairs: &[String],
        files: &[PathBuf],
        root: &Path,
        metadata: Option<&ExportMetadata>,
    ) -> Result<Self> {
        if pairs.is_empty() {
            return Ok(Self::default());
        }
        let mut mappings = Mappings::parse(pairs)?;
        let mapped = Self::map_files(&mut mappings, files, root, metadata)?;
        mappings.finish()?;
        Ok(mapped)
    }

    #[cfg(feature = "tui")]
    pub(in crate::dashboard) fn review_document(
        args: &ImportArgs,
        file: &Path,
        root: &Path,
        metadata: Option<&ExportMetadata>,
    ) -> Result<Value> {
        if args.map_datasource.is_empty() {
            return load_json_file(file);
        }
        // Other pairs may belong to other rows. Check usage across the final selection.
        let mut mappings = Mappings::parse(&args.map_datasource)?;
        Self::map_files(&mut mappings, &[file.to_path_buf()], root, metadata)?.load(file)
    }

    pub(crate) fn verify_review(
        &self,
        args: &ImportArgs,
        cache: &super::ImportLookupCache,
    ) -> Result<()> {
        if args.interactive && (!args.map_datasource.is_empty() || args.backup_dir.is_some()) {
            for (file, document) in self.documents.iter().flatten() {
                if cache.reviewed_sources.get(file) != Some(document) {
                    return Err(validation(format!(
                        "Dashboard source changed after review: {}. Review it again before importing.",
                        file.display()
                    )));
                }
            }
        }
        Ok(())
    }

    fn map_files(
        mappings: &mut Mappings<'_>,
        files: &[PathBuf],
        root: &Path,
        metadata: Option<&ExportMetadata>,
    ) -> Result<Self> {
        let mut documents = BTreeMap::new();
        let mut inventory = None;
        let mut source_type = |uid: &str| {
            let rows = match &inventory {
                Some(rows) => rows,
                None => {
                    let filename = metadata
                        .and_then(|m| m.datasources_file.as_deref())
                        .unwrap_or(DATASOURCE_INVENTORY_FILENAME);
                    check_path(root, &root.join(filename))?;
                    inventory.insert(load_datasource_inventory(root, metadata)?)
                }
            };
            let mut matches = rows.iter().filter(|item| item.uid == uid);
            let row = matches.next().filter(|row| matches.next().is_none() && !row.datasource_type.trim().is_empty())
                .ok_or_else(|| validation(format!("Cannot verify --map-datasource source UID {uid:?}. Supply its type in the dashboard or a unique datasource inventory entry.")))?;
            Ok(row.datasource_type.clone())
        };
        for path in files {
            check_path(root, path)?;
            let mut document = load_json_file(path)?;
            let body = if document.get("dashboard").is_some() {
                &mut document["dashboard"]
            } else {
                &mut document
            };
            mappings.rewrite(body, false, &mut source_type)?;
            documents.insert(path.clone(), document);
        }
        Ok(Self {
            selected: None,
            documents: Some(documents),
        })
    }

    pub(crate) fn preflight_files(&self, root: &Path) -> Result<Vec<PathBuf>> {
        if let Some(documents) = &self.documents {
            return Ok(documents.keys().cloned().collect());
        }
        let mut files = super::super::dashboard_files_for_import(root)?;
        if let Some(selected) = &self.selected {
            files.retain(|path| selected.contains(path));
            if files.len() != selected.len() {
                return Err(validation(
                    "Selected dashboard files changed. Retry the import.",
                ));
            }
        }
        Ok(files)
    }

    pub(crate) fn load(&self, path: &Path) -> Result<Value> {
        match &self.documents {
            None => load_json_file(path),
            Some(documents) => documents.get(path).cloned().ok_or_else(|| {
                validation("Dashboard inputs changed after datasource mapping. Retry the import.")
            }),
        }
    }
}

fn check_path(root: &Path, path: &Path) -> Result<()> {
    let invalid = || {
        validation(format!(
            "--map-datasource requires local files inside the export without symbolic links: {}",
            path.display()
        ))
    };
    let mut current = root.to_path_buf();
    if current.is_symlink() {
        return Err(invalid());
    }
    for part in path.strip_prefix(root).map_err(|_| invalid())?.components() {
        if !matches!(part, Component::Normal(_)) {
            return Err(invalid());
        }
        current.push(part);
        if current.is_symlink() {
            return Err(invalid());
        }
    }
    Ok(())
}

#[derive(Default)]
pub(crate) struct V2MappingUsage(BTreeMap<String, BTreeSet<String>>);

impl V2MappingUsage {
    pub(crate) fn verify_selection<'a>(
        &self,
        args: &ImportArgs,
        selected_names: impl Iterator<Item = &'a str>,
    ) -> Result<()> {
        if !args.interactive || args.map_datasource.is_empty() {
            return Ok(());
        }
        let mut mappings = Mappings::parse(&args.map_datasource)?;
        for name in selected_names {
            if let Some(used) = self.0.get(name) {
                mappings.used.extend(used.iter().cloned());
            }
        }
        mappings.finish()
    }
}

pub(crate) fn map_v2(
    args: &ImportArgs,
    resources: &mut [ResourceV2ImportDocument],
) -> Result<V2MappingUsage> {
    let mut usage = V2MappingUsage::default();
    if args.map_datasource.is_empty() {
        return Ok(usage);
    }
    let mut mappings = Mappings::parse(&args.map_datasource)?;
    for resource in resources {
        if resource.path.starts_with(&args.input_dir) {
            check_path(&args.input_dir, &resource.path)?;
        } else {
            // Indexed resource paths are canonical, including for relative input roots.
            check_path(&args.input_dir.canonicalize()?, &resource.path)?;
        }
        mappings.rewrite(&mut resource.document["spec"], true, &mut |uid| {
            Err(validation(format!(
                "Cannot map datasource UID {uid:?} without a DataQuery group."
            )))
        })?;
        if args.interactive {
            usage
                .0
                .insert(resource.name.clone(), std::mem::take(&mut mappings.used));
        }
    }
    if !args.interactive {
        mappings.finish()?;
    }
    Ok(usage)
}
