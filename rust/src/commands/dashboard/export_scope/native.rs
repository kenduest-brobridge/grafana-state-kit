use super::*;
use crate::dashboard::DashboardResourceIndexEntry;
use crate::grafana_api::DashboardResourceApiVersion;
use std::borrow::Cow;

pub(super) struct NativeExport<'a> {
    pub args: &'a ExportArgs,
    pub output: &'a Path,
    pub org: &'a str,
    pub org_id: &'a str,
    pub namespace: &'a str,
    pub folders: &'a BTreeMap<String, String>,
}

pub(super) struct NativeDocument {
    resource: Value,
    path: PathBuf,
    pub entry: DashboardResourceIndexEntry,
}

pub(super) struct NativeLane {
    lane: ResourceExportLane,
    entries: Vec<DashboardResourceIndexEntry>,
    prefetched: BTreeMap<String, NativeDocument>,
}

impl NativeLane {
    pub fn new(lane: ResourceExportLane) -> Self {
        Self {
            lane,
            entries: Vec::new(),
            prefetched: BTreeMap::new(),
        }
    }

    pub fn fetch<F>(
        &mut self,
        export: &NativeExport<'_>,
        request: &mut F,
        uid: &str,
    ) -> Result<NativeDocument>
    where
        F: FnMut(Method, &str, &[(String, String)], Option<&Value>) -> Result<Option<Value>>,
    {
        if let Some(document) = self.prefetched.remove(uid) {
            return Ok(document);
        }
        let resource =
            fetch_dashboard_resource_with_request(request, self.lane, export.namespace, uid)?;
        export.prepare(self.lane, resource, uid)
    }

    pub fn write(
        &mut self,
        batch: &mut ExportBatch,
        args: &ExportArgs,
        document: NativeDocument,
        item: &mut DashboardIndexItem,
    ) -> Result<()> {
        let NativeDocument {
            resource,
            path,
            entry,
        } = document;
        batch.json(&resource, &path, args.overwrite)?;
        if args.verbose {
            batch.confirm_on_success(format_export_verbose_line(
                self.lane.dir_name,
                &entry.name,
                &path,
                args.dry_run,
            ));
        }
        match self.lane.version {
            DashboardResourceApiVersion::V1 => item.resource_v1_path = Some(entry.path.clone()),
            DashboardResourceApiVersion::V2 => item.resource_v2_path = Some(entry.path.clone()),
        }
        self.entries.push(entry);
        Ok(())
    }
}

impl NativeExport<'_> {
    fn prepare(
        &self,
        lane: ResourceExportLane,
        resource: Value,
        fallback: &str,
    ) -> Result<NativeDocument> {
        let resource = match dashboard_resource_export_document(
            &resource,
            lane,
            self.namespace,
            self.args.portable_v2,
        )? {
            Cow::Borrowed(_) => resource,
            Cow::Owned(document) => document,
        };
        let dir = self
            .output
            .join(lane.dir_name)
            .join(RESOURCE_OBJECTS_SUBDIR);
        let (path, name, title, folder) =
            build_resource_output_path(&dir, &resource, fallback, self.folders, self.org_id);
        let entry =
            build_resource_index_entry(lane, name, title, &path, folder, self.org, self.org_id);
        Ok(NativeDocument {
            resource,
            path,
            entry,
        })
    }

    pub fn preflight_mixed<F>(
        &self,
        request: &mut F,
        summaries: &[Map<String, Value>],
        lanes: &mut [NativeLane],
    ) -> Result<()>
    where
        F: FnMut(Method, &str, &[(String, String)], Option<&Value>) -> Result<Option<Value>>,
    {
        if lanes.is_empty() {
            return Ok(());
        }
        // GET validates metadata.name against the requested UID. Only equal filenames
        // need the native folder annotation to disambiguate their final destinations.
        let mut groups = BTreeMap::<PathBuf, Vec<&str>>::new();
        for summary in summaries {
            if let Some(uid) = summary
                .get("uid")
                .and_then(Value::as_str)
                .filter(|uid| !uid.is_empty())
            {
                let filename = super::super::export_paths::dashboard_file_name(uid);
                groups
                    .entry(export_path_key(Path::new(&filename)))
                    .or_default()
                    .push(uid);
            }
        }
        for uids in groups.values().filter(|uids| uids.len() > 1) {
            for lane in lanes.iter_mut() {
                let mut paths = BTreeMap::new();
                for uid in uids {
                    let document = lane.fetch(self, request, uid)?;
                    reserve_export_path(&mut paths, &document.path, uid)?;
                    lane.prefetched.insert((*uid).to_owned(), document);
                }
            }
        }
        Ok(())
    }

    pub fn preflight_collection(
        &self,
        lane: ResourceExportLane,
        resources: Vec<Value>,
    ) -> Result<Vec<NativeDocument>> {
        let mut expected = BTreeMap::new();
        let mut documents = Vec::with_capacity(resources.len());
        for (index, resource) in resources.into_iter().enumerate() {
            let document = self.prepare(lane, resource, &format!("dashboard-{}", index + 1))?;
            reserve_export_path(&mut expected, &document.path, &document.entry.name)?;
            documents.push(document);
        }
        let dir = self
            .output
            .join(lane.dir_name)
            .join(RESOURCE_OBJECTS_SUBDIR);
        if dir.is_dir() {
            let mut existing = Vec::new();
            crate::dashboard::files::collect_dashboard_json_files(&dir, &mut existing)?;
            if existing
                .iter()
                .any(|path| !expected.contains_key(&export_path_key(path)))
            {
                return Err(message(format!(
                    "Cannot export over stale dashboard files in {}. Use an empty output directory.",
                    dir.display()
                )));
            }
        }
        Ok(documents)
    }

    pub fn write_indexes(
        &self,
        batch: &mut ExportBatch,
        lanes: &[NativeLane],
    ) -> Result<(Option<PathBuf>, Option<PathBuf>)> {
        let (mut v1, mut v2) = (None, None);
        for output in lanes {
            let lane = output.lane;
            let dir = self.output.join(lane.dir_name);
            let index_path = dir.join("index.json");
            let metadata_path = dir.join(EXPORT_METADATA_FILENAME);
            batch.directory(&dir.join(RESOURCE_OBJECTS_SUBDIR))?;
            batch.index(&output.entries, &index_path)?;
            batch.index(
                &build_resource_export_metadata(
                    lane,
                    output.entries.len(),
                    self.org,
                    self.org_id,
                    &self.args.common.url,
                    self.args.common.profile.as_deref(),
                    &dir,
                    &metadata_path,
                ),
                &metadata_path,
            )?;
            match lane.version {
                DashboardResourceApiVersion::V1 => v1 = Some(index_path),
                DashboardResourceApiVersion::V2 => v2 = Some(index_path),
            }
        }
        Ok((v1, v2))
    }
}
