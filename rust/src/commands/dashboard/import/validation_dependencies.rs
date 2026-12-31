use reqwest::Method;
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use super::super::apply::datasource_mapping::MappedDashboards;
use crate::common::{message, string_field, value_as_object, Result};
use crate::dashboard::export_prompt::{is_placeholder_string, DatasourceCatalog};
use crate::dashboard::list::collect_dashboard_source_metadata;
use crate::dashboard::{
    build_datasource_catalog, collect_datasource_refs, extract_dashboard_object,
    is_builtin_datasource_ref, DEFAULT_DASHBOARD_TITLE,
};
use crate::grafana_api::DashboardResourceClient;
use crate::sync::preflight::{build_sync_preflight_document, require_sync_preflight_summary};

#[cfg(test)]
#[path = "validation_datasource_scope_tests.rs"]
mod datasource_scope_tests;

mod dependency_schema {
    pub(super) mod availability {
        pub(crate) const DATASOURCE_UIDS: &str = "datasourceUids";
        pub(crate) const DATASOURCE_NAMES: &str = "datasourceNames";
    }

    pub(super) mod spec {
        pub(crate) const KIND: &str = "kind";
        pub(crate) const UID: &str = "uid";
        pub(crate) const TITLE: &str = "title";
        pub(crate) const BODY: &str = "body";
        pub(crate) const SOURCE_PATH: &str = "sourcePath";
    }
}

fn collect_dashboard_panel_types(panels: &[Value], panel_types: &mut BTreeSet<String>) {
    for panel in panels {
        let Some(panel_object) = panel.as_object() else {
            continue;
        };
        let panel_type = string_field(panel_object, "type", "");
        if !panel_type.is_empty() && panel_type != "row" {
            panel_types.insert(panel_type);
        }
        if let Some(nested) = panel_object.get("panels").and_then(Value::as_array) {
            collect_dashboard_panel_types(nested, panel_types);
        }
    }
}

pub(crate) fn check_library_panels(
    uids: BTreeSet<String>,
    checked: &mut BTreeSet<String>,
    mut get: impl FnMut(&str) -> Result<Option<Value>>,
) -> Result<()> {
    for uid in uids {
        if checked.contains(&uid) {
            continue;
        }
        let path = format!(
            "/api/library-elements/{}",
            crate::common::encode_resource_path_segment(&uid)
        );
        let value = match get(&path) {
            Err(e) if e.status_code() == Some(404) => {
                return Err(crate::common::validation(format!(
                    "Library panel {uid:?} not found. Restore it on the target before importing the dashboard."
                )));
            }
            other => other?,
        };
        let result = value.as_ref().and_then(|v| v.get("result"));
        if result.and_then(|v| v["uid"].as_str()) != Some(uid.as_str())
            || result.and_then(|v| v["kind"].as_i64()) != Some(1)
        {
            return Err(message(format!(
                "Could not verify library panel {uid:?}: unexpected library element response."
            )));
        }
        checked.insert(uid);
    }
    Ok(())
}

fn dashboard_import_dependency_availability_requirements(
    input_dir: &Path,
    mapped: &MappedDashboards,
) -> Result<(bool, BTreeSet<String>)> {
    let mut needs_datasource_availability = false;
    let mut libraries = BTreeSet::new();
    for dashboard_file in mapped.preflight_files(input_dir)? {
        let document = mapped.load(&dashboard_file)?;
        let document_object =
            value_as_object(&document, "Dashboard payload must be a JSON object.")?;
        extract_dashboard_object(document_object)?;
        let body = document.get("dashboard").unwrap_or(&document);
        libraries.extend(crate::dashboard::export_prompt::collect_library_panel_uids(
            body,
        ));
        let mut refs = Vec::new();
        collect_datasource_refs(body, &mut refs);
        if refs
            .iter()
            .any(|reference| !is_builtin_datasource_ref(reference))
        {
            needs_datasource_availability = true;
        }
    }
    Ok((needs_datasource_availability, libraries))
}

fn sorted_strings_value(values: BTreeSet<String>) -> Value {
    Value::Array(values.into_iter().map(Value::String).collect::<Vec<_>>())
}

pub(crate) fn check_panel_plugins(
    dashboard: &Value,
    uid: &str,
    cache: &mut Option<BTreeSet<String>>,
    load: impl FnOnce() -> Result<Option<Value>>,
) -> Result<()> {
    let mut required = BTreeSet::new();
    if let Some(panels) = dashboard.get("panels").and_then(Value::as_array) {
        collect_dashboard_panel_types(panels, &mut required);
    }
    if required.is_empty() {
        return Ok(());
    }
    let available = match cache {
        Some(ids) => ids,
        None => {
            let invalid = || message("Unexpected plugin list response from Grafana.");
            let response = load()?;
            let plugins = response
                .as_ref()
                .and_then(Value::as_array)
                .ok_or_else(invalid)?;
            let mut ids = BTreeSet::new();
            for plugin in plugins {
                let id = plugin
                    .get("id")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|id| !id.is_empty())
                    .ok_or_else(invalid)?;
                ids.insert(id.to_owned());
            }
            cache.insert(ids)
        }
    };
    let missing: Vec<_> = required.difference(available).collect();
    if !missing.is_empty() {
        return Err(crate::common::validation(format!(
            "Refusing dashboard import because preflight reports missing panel plugins {missing:?} for dashboard {uid:?}. Install them on the target before importing."
        )));
    }
    Ok(())
}

fn build_dashboard_import_availability_from_datasources(
    datasources: &[Map<String, Value>],
) -> Map<String, Value> {
    let mut availability = Map::new();
    let mut datasource_uids = BTreeSet::new();
    let mut datasource_names = BTreeSet::new();
    for datasource in datasources {
        if let Some(uid) = datasource
            .get("uid")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
        {
            datasource_uids.insert(uid.to_string());
        }
        if let Some(name) = datasource
            .get("name")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
        {
            datasource_names.insert(name.to_string());
        }
    }
    availability.insert(
        dependency_schema::availability::DATASOURCE_UIDS.to_string(),
        sorted_strings_value(datasource_uids),
    );
    availability.insert(
        dependency_schema::availability::DATASOURCE_NAMES.to_string(),
        sorted_strings_value(datasource_names),
    );
    availability
}

type TargetDatasources = (DatasourceCatalog, Vec<Map<String, Value>>);

#[derive(Default)]
pub(crate) struct PreviewDatasources {
    cached: Option<TargetDatasources>,
}

impl PreviewDatasources {
    pub(crate) fn check(
        &mut self,
        dashboard: &Value,
        uid: &str,
        root: &Path,
        load: impl FnOnce() -> Result<Vec<Map<String, Value>>>,
    ) -> Result<()> {
        let mut refs = Vec::new();
        collect_datasource_refs(dashboard, &mut refs);
        if !refs.iter().any(fixed_datasource_name) {
            return self.check_refs(refs, uid, root, load);
        }
        let (catalog, rows) = self.load_targets(load)?;
        check_datasource_uids(refs, uid, root, catalog, rows)?;
        checked_source_metadata(dashboard, uid, catalog)?;
        Ok(())
    }

    pub(crate) fn check_refs(
        &mut self,
        mut refs: Vec<Value>,
        uid: &str,
        root: &Path,
        load: impl FnOnce() -> Result<Vec<Map<String, Value>>>,
    ) -> Result<()> {
        refs.retain(|r| explicit_uid(r).is_some());
        if refs.is_empty() {
            return Ok(());
        }
        let (catalog, rows) = self.load_targets(load)?;
        check_datasource_uids(refs, uid, root, catalog, rows)
    }

    fn load_targets(
        &mut self,
        load: impl FnOnce() -> Result<Vec<Map<String, Value>>>,
    ) -> Result<&TargetDatasources> {
        if self.cached.is_none() {
            let rows = load()?;
            self.cached = Some((target_datasource_catalog(&rows)?, rows));
        }
        Ok(self.cached.as_ref().unwrap())
    }
}

fn fixed_datasource_name(reference: &Value) -> bool {
    !is_builtin_datasource_ref(reference)
        && !reference
            .get("uid")
            .and_then(Value::as_str)
            .is_some_and(is_placeholder_string)
        && reference
            .as_str()
            .or_else(|| reference.get("name")?.as_str())
            .is_some_and(|name| !name.trim().is_empty() && !is_placeholder_string(name))
}

fn checked_source_metadata(
    dashboard: &Value,
    uid: &str,
    catalog: &DatasourceCatalog,
) -> Result<(Vec<String>, Vec<String>)> {
    let (names, uids) = collect_dashboard_source_metadata(dashboard, catalog)?;
    let mut missing = Vec::new();
    for name in &names {
        if !name.trim().is_empty()
            && !catalog.by_name.contains_key(name)
            && !catalog.by_name.keys().any(|key| key.trim() == name.trim())
        {
            missing.push(name);
        }
    }
    if !missing.is_empty() {
        return Err(crate::common::validation(format!(
            "Refusing dashboard import because preflight reports missing datasource names {missing:?} for dashboard {uid:?}. Check the target or update the references."
        )));
    }
    Ok((names, uids))
}

fn target_datasource_catalog(rows: &[Map<String, Value>]) -> Result<DatasourceCatalog> {
    let mut seen = BTreeSet::new();
    for uid in rows.iter().filter_map(|row| row.get("uid")?.as_str()) {
        if !uid.is_empty() && !seen.insert(uid) {
            return Err(message(format!(
                "Cannot verify duplicate datasource UID {uid:?} in the target organization."
            )));
        }
    }
    Ok(build_datasource_catalog(rows))
}

fn explicit_uid(reference: &Value) -> Option<&str> {
    if is_builtin_datasource_ref(reference) {
        return None;
    }
    reference
        .get("uid")?
        .as_str()
        .filter(|uid| !uid.is_empty() && !is_placeholder_string(uid))
}

fn check_datasource_uids(
    refs: Vec<Value>,
    dashboard_uid: &str,
    input_dir: &Path,
    catalog: &DatasourceCatalog,
    targets: &[Map<String, Value>],
) -> Result<()> {
    let mut inventory = None;
    let mut failures = BTreeSet::new();
    for reference in refs {
        let Some(uid) = explicit_uid(&reference) else {
            continue;
        };
        let kind = reference
            .get("type")
            .and_then(Value::as_str)
            .filter(|kind| !kind.is_empty() && !is_placeholder_string(kind));
        let target = catalog.by_uid.get(uid);
        if inventory.is_none() && (target.is_none() || kind.is_none()) {
            inventory = Some(crate::dashboard::load_datasource_inventory(
                input_dir, None,
            )?);
        }
        let mut sources = inventory
            .as_deref()
            .unwrap_or_default()
            .iter()
            .filter(|item| item.uid == uid);
        if let Some(target) = target {
            let mut source_types = sources
                .map(|source| source.datasource_type.as_str())
                .filter(|value| !value.trim().is_empty());
            let expected = kind.or_else(|| source_types.next());
            if let Some(expected) = expected {
                if kind.is_none() && source_types.any(|other| other != expected) {
                    failures.insert(format!("Dashboard {dashboard_uid:?}: datasource UID {uid:?} has conflicting types in the source inventory. Select a single organization export or specify the datasource type in the dashboard."));
                    continue;
                }
                match target
                    .get("type")
                    .and_then(Value::as_str)
                    .filter(|s| !s.trim().is_empty())
                {
                    None => {
                        failures.insert(format!("Dashboard {dashboard_uid:?}: target datasource UID {uid:?} is missing type. Expected {expected:?}."));
                    }
                    Some(actual) if expected != actual => {
                        failures.insert(format!("Dashboard {dashboard_uid:?}: datasource UID {uid:?} type mismatch. Expected {expected:?}, found {actual:?}. Check the target datasource."));
                    }
                    Some(_) => {}
                }
            }
            continue;
        }
        let mut hint = String::new();
        let source = sources.next().filter(|_| sources.next().is_none());
        if let Some(source) = source.filter(|s| {
            !s.name.is_empty()
                && !s.datasource_type.is_empty()
                && kind.is_none_or(|k| k == s.datasource_type)
        }) {
            let mut candidates = targets.iter().filter(|row| {
                row.get("name").and_then(Value::as_str) == Some(source.name.as_str())
                    && row.get("type").and_then(Value::as_str)
                        == Some(source.datasource_type.as_str())
            });
            if let Some(candidate) = candidates.next() {
                if candidates.next().is_some() {
                    hint = " Name and type are ambiguous.".into();
                } else if let Some(other) = candidate
                    .get("uid")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                {
                    hint = format!(" Same name and type found, candidate UID {other:?}. Verify the data source before changing references.");
                }
            }
        }
        failures.insert(format!("Refusing dashboard import because preflight reports a missing datasource UID {uid:?} for dashboard {dashboard_uid:?}.{hint} Supply the datasource or update the reference and retry."));
    }
    if !failures.is_empty() {
        return Err(crate::common::validation(
            failures.into_iter().collect::<Vec<_>>().join("\n"),
        ));
    }
    Ok(())
}

pub(crate) fn record_dashboard_uid(
    seen: &mut BTreeMap<String, PathBuf>,
    uid: &str,
    path: &Path,
) -> Result<()> {
    if !uid.is_empty() {
        if let Some(first) = seen.insert(uid.to_owned(), path.to_owned()) {
            return Err(crate::common::validation(format!(
                "Duplicate dashboard UID {uid:?} in {} and {}. Select one file per UID.",
                first.display(),
                path.display()
            )));
        }
    }
    Ok(())
}

fn build_dashboard_import_dependency_specs(
    input_dir: &Path,
    mapped: &MappedDashboards,
    datasource_catalog: &DatasourceCatalog,
    targets: &[Map<String, Value>],
    strict_schema: bool,
    target_schema_version: Option<i64>,
    mut load_plugins: impl FnMut() -> Result<Option<Value>>,
) -> Result<Vec<Value>> {
    let mut plugins = None;
    let mut seen = BTreeMap::new();
    let mut desired_specs = Vec::new();
    for dashboard_file in mapped.preflight_files(input_dir)? {
        let document = mapped.load(&dashboard_file)?;
        crate::dashboard::validate::validate_dashboard_import_document(
            &document,
            &dashboard_file,
            strict_schema,
            target_schema_version,
        )?;
        let document_object =
            value_as_object(&document, "Dashboard payload must be a JSON object.")?;
        let dashboard = extract_dashboard_object(document_object)?;
        let uid = string_field(dashboard, "uid", "");
        record_dashboard_uid(&mut seen, &uid, &dashboard_file)?;
        let title = string_field(dashboard, "title", DEFAULT_DASHBOARD_TITLE);
        let mut refs = Vec::new();
        collect_datasource_refs(document.get("dashboard").unwrap_or(&document), &mut refs);
        check_datasource_uids(refs, &uid, input_dir, datasource_catalog, targets)?;
        let (datasource_names, datasource_uids) =
            checked_source_metadata(&document, &uid, datasource_catalog)?;
        check_panel_plugins(
            document.get("dashboard").unwrap_or(&document),
            &uid,
            &mut plugins,
            &mut load_plugins,
        )?;
        let mut body = Map::new();
        body.insert(
            dependency_schema::availability::DATASOURCE_NAMES.to_string(),
            serde_json::json!(datasource_names),
        );
        body.insert(
            dependency_schema::availability::DATASOURCE_UIDS.to_string(),
            serde_json::json!(datasource_uids),
        );
        let mut spec = Map::new();
        spec.insert(
            dependency_schema::spec::KIND.to_string(),
            Value::String("dashboard".to_string()),
        );
        spec.insert(
            dependency_schema::spec::UID.to_string(),
            Value::String(uid.to_string()),
        );
        spec.insert(
            dependency_schema::spec::TITLE.to_string(),
            Value::String(title.to_string()),
        );
        spec.insert(
            dependency_schema::spec::BODY.to_string(),
            Value::Object(body),
        );
        spec.insert(
            dependency_schema::spec::SOURCE_PATH.to_string(),
            Value::String(dashboard_file.display().to_string()),
        );
        desired_specs.push(Value::Object(spec));
    }
    Ok(desired_specs)
}

fn validate_dashboard_import_preflight(document: &Value) -> Result<()> {
    let blocking = require_sync_preflight_summary(document)?.blocking_count;
    if blocking > 0 {
        return Err(message(format!(
            "Refusing dashboard import because preflight reports {blocking} blocking checks."
        )));
    }
    Ok(())
}

pub(crate) fn validate_dashboard_import_dependencies_with_request<F>(
    mut request_json: F,
    input_dir: &Path,
    mapped: &MappedDashboards,
    strict_schema: bool,
    target_schema_version: Option<i64>,
) -> Result<()>
where
    F: FnMut(Method, &str, &[(String, String)], Option<&Value>) -> Result<Option<Value>>,
{
    let (needs_datasource_availability, libraries) =
        dashboard_import_dependency_availability_requirements(input_dir, mapped)?;
    check_library_panels(libraries, &mut BTreeSet::new(), |path| {
        request_json(Method::GET, path, &[], None)
    })?;
    let datasources = if needs_datasource_availability {
        crate::dashboard::list_datasources_with_request(&mut request_json)?
    } else {
        Vec::new()
    };
    let datasource_catalog = target_datasource_catalog(&datasources)?;
    let desired_specs = build_dashboard_import_dependency_specs(
        input_dir,
        mapped,
        &datasource_catalog,
        &datasources,
        strict_schema,
        target_schema_version,
        || request_json(Method::GET, "/api/plugins", &[], None),
    )?;
    let availability = build_dashboard_import_availability_from_datasources(&datasources);
    let document =
        build_sync_preflight_document(&desired_specs, Some(&Value::Object(availability)))?;
    validate_dashboard_import_preflight(&document)
}

pub(crate) fn validate_dashboard_import_dependencies_with_client(
    client: &DashboardResourceClient<'_>,
    input_dir: &Path,
    mapped: &MappedDashboards,
    strict_schema: bool,
    target_schema_version: Option<i64>,
) -> Result<()> {
    let (needs_datasource_availability, libraries) =
        dashboard_import_dependency_availability_requirements(input_dir, mapped)?;
    check_library_panels(libraries, &mut BTreeSet::new(), |path| {
        client.request_json(Method::GET, path, &[], None)
    })?;
    let datasources = if needs_datasource_availability {
        client.list_datasources()?
    } else {
        Vec::new()
    };
    let datasource_catalog = target_datasource_catalog(&datasources)?;
    let desired_specs = build_dashboard_import_dependency_specs(
        input_dir,
        mapped,
        &datasource_catalog,
        &datasources,
        strict_schema,
        target_schema_version,
        || client.request_json(Method::GET, "/api/plugins", &[], None),
    )?;
    let availability = build_dashboard_import_availability_from_datasources(&datasources);
    let document =
        build_sync_preflight_document(&desired_specs, Some(&Value::Object(availability)))?;
    validate_dashboard_import_preflight(&document)
}

#[cfg(test)]
mod preflight_summary_tests {
    use super::validate_dashboard_import_preflight;
    use serde_json::json;

    #[test]
    fn rejects_malformed_preflight_summary() {
        for document in [
            json!({}),
            json!({"summary": {"checkCount": 1, "okCount": 1}}),
            json!({"summary": {"checkCount": 1, "okCount": 1, "blockingCount": "0"}}),
        ] {
            assert!(validate_dashboard_import_preflight(&document).is_err());
        }
        assert!(validate_dashboard_import_preflight(
            &json!({"summary": {"checkCount": 1, "okCount": 1, "blockingCount": 0}})
        )
        .is_ok());
        assert!(validate_dashboard_import_preflight(
            &json!({"summary": {"checkCount": 1, "okCount": 0, "blockingCount": 1}})
        )
        .is_err());
    }
}
