//! Single JSON downloads follow Grafana 13.4 ShareExportTab and makeExportableV2.
//! These files are separate from the API backup and portable-v2 lanes.
use super::super::export_prompt::{
    build_external_export_document_with_library_panels, extract_placeholder_name, DatasourceCatalog,
};
use super::super::list::{fetch_current_org_with_request, org_id_value};
use super::{
    collect_library_panel_exports_with_request, export_resource::dashboard_resource_namespace,
    ScopeExportResult,
};
use crate::common::{message, Result};
use crate::dashboard::{
    build_datasource_catalog, fetch_dashboard_with_request, list_datasources_with_request,
    DashboardExportModel, ExportArgs,
};
use crate::grafana_api::{
    dashboard_resource_item_path, validate_dashboard_resource_v2_response,
    DashboardResourceApiVersion,
};
use reqwest::Method;
use serde_json::{json, Value};
use std::collections::BTreeMap;

pub(super) fn export_single<F>(
    request: &mut F,
    args: &ExportArgs,
    uid: &str,
) -> Result<ScopeExportResult>
where
    F: FnMut(Method, &str, &[(String, String)], Option<&Value>) -> Result<Option<Value>>,
{
    if uid.is_empty()
        || matches!(uid, "." | "..")
        || !uid
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
    {
        return Err(message(
            "Expected a dashboard UID that is safe as a filename.",
        ));
    }
    let external = args.single.share_externally;
    let (model, document) = match args.single.model {
        DashboardExportModel::Classic => {
            if args.resource_namespace.is_some() {
                return Err(message(
                    "--resource-namespace requires --model v2 for a single dashboard.",
                ));
            }
            let mut response = fetch_dashboard_with_request(&mut *request, uid)?;
            if response["dashboard"]["uid"].as_str() != Some(uid) {
                return Err(message(
                    "Classic dashboard UID does not match the requested dashboard.",
                ));
            }
            let doc = if external {
                let catalog =
                    build_datasource_catalog(&list_datasources_with_request(&mut *request)?);
                let (panels, warnings) =
                    collect_library_panel_exports_with_request(&mut *request, &response)?;
                if !warnings.is_empty() {
                    return Err(message(warnings.join("\n")));
                }
                let mut document = build_external_export_document_with_library_panels(
                    &response,
                    &catalog,
                    Some(&panels),
                )?;
                reset_classic_variables(&mut document)?;
                document
            } else {
                response["dashboard"].take()
            };
            ("classic", doc)
        }
        DashboardExportModel::V2 => {
            let derived;
            let namespace = match args.resource_namespace.as_deref() {
                Some(namespace) if !external => namespace,
                requested => {
                    let org = fetch_current_org_with_request(&mut *request)?;
                    derived = dashboard_resource_namespace(&org_id_value(&org)?.to_string());
                    if requested.is_some_and(|ns| ns != derived) {
                        return Err(message("External v2 export requires the current org namespace to resolve datasource names."));
                    }
                    &derived
                }
            };
            if namespace.trim().is_empty() {
                return Err(message("Expected a non-empty dashboard namespace."));
            }
            let path =
                dashboard_resource_item_path(DashboardResourceApiVersion::V2, namespace, uid)?;
            let resource = validate_dashboard_resource_v2_response(
                request(Method::GET, &path, &[], None)?,
                namespace,
                uid,
            )?;
            let catalog = if external {
                Some(build_datasource_catalog(&list_datasources_with_request(
                    &mut *request,
                )?))
            } else {
                None
            };
            ("v2", share_v2(resource, catalog.as_ref())?)
        }
    };
    let suffix = if external { ".external" } else { "" };
    let output = args
        .output_dir
        .join("share")
        .join(format!("{uid}.{model}{suffix}.json"));
    let mut batch = super::ExportBatch::new(&args.output_dir, args.dry_run);
    batch.json(&document, &output, args.overwrite)?;
    batch.publish()?;
    println!(
        "{} {}",
        if args.dry_run {
            "Would export"
        } else {
            "Exported"
        },
        output.display()
    );
    Ok(ScopeExportResult {
        batch: super::ExportBatch::new(&args.output_dir, args.dry_run),
        exported_count: 1,
        root_index: None,
        org_summary: None,
    })
}

fn reset_classic_variables(document: &mut Value) -> Result<()> {
    let inputs = document["__inputs"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|input| input["type"] == "datasource")
        .filter_map(|input| input["name"].as_str())
        .map(|name| format!("${{{name}}}"))
        .collect::<std::collections::BTreeSet<_>>();
    let Some(list) = document.pointer_mut("/templating/list") else {
        return Ok(());
    };
    for variable in list
        .as_array_mut()
        .ok_or_else(|| message("Invalid Classic variable list."))?
    {
        match variable["type"].as_str() {
            Some("query") => {
                variable["options"] = json!([]);
                variable["current"] = json!({});
                if variable["refresh"] == 0 {
                    variable["refresh"] = json!(1);
                }
            }
            Some("datasource") => {
                let mapped = variable["current"]["value"]
                    .as_str()
                    .is_some_and(|v| inputs.contains(v));
                if !mapped {
                    variable["current"] = json!({});
                }
                variable["options"] = json!([]);
            }
            _ => {}
        }
    }
    Ok(())
}

fn share_v2(mut resource: Value, catalog: Option<&DatasourceCatalog>) -> Result<Value> {
    let mut spec = resource["spec"].take();
    if !spec.is_object() {
        return Err(message("Missing dashboard v2 spec."));
    }
    let mut metadata = resource["metadata"].take();
    let meta = metadata
        .as_object_mut()
        .ok_or_else(|| message("Missing dashboard v2 metadata."))?;
    meta.remove("managedFields");
    if let Some(annotations) = meta.get_mut("annotations").and_then(Value::as_object_mut) {
        for key in [
            "grafana.app/folder",
            "grafana.app/folderTitle",
            "grafana.app/folderUrl",
        ] {
            annotations.remove(key);
        }
    }
    if let Some(catalog) = catalog {
        for key in ["uid", "resourceVersion", "namespace"] {
            meta.remove(key);
        }
        for key in ["labels", "annotations"] {
            if let Some(map) = meta.get_mut(key).and_then(Value::as_object_mut) {
                map.retain(|key, _| !key.starts_with("grafana.app/"));
            }
        }
        remap_queries(&mut spec, catalog)?;
    }
    Ok(
        json!({"kind":"Dashboard","apiVersion":resource["apiVersion"],"spec":spec,"metadata":metadata}),
    )
}

fn visit_variables(
    spec: &mut Value,
    visit: &mut impl FnMut(&mut Value) -> Result<()>,
) -> Result<()> {
    if let Some(variables) = spec.get_mut("variables") {
        for variable in variables
            .as_array_mut()
            .ok_or_else(|| message("Invalid dashboard variables."))?
        {
            visit(variable)?;
        }
    }
    let Some(layout) = spec.get_mut("layout") else {
        return Ok(());
    };
    let key = match layout["kind"].as_str() {
        Some("RowsLayout") => "rows",
        Some("TabsLayout") => "tabs",
        _ => return Ok(()),
    };
    let children = layout["spec"]
        .get_mut(key)
        .and_then(Value::as_array_mut)
        .ok_or_else(|| message("Invalid dashboard layout sections."))?;
    for section in children {
        let child = section
            .get_mut("spec")
            .ok_or_else(|| message("Missing layout section spec."))?;
        visit_variables(child, visit)?;
    }
    Ok(())
}

fn remap_queries(spec: &mut Value, catalog: &DatasourceCatalog) -> Result<()> {
    let mut variables = BTreeMap::new();
    visit_variables(spec, &mut |var| {
        if var["kind"] == "DatasourceVariable" {
            let name = var["spec"]["name"]
                .as_str()
                .ok_or_else(|| message("Missing datasource variable name."))?;
            let uid = var
                .pointer("/spec/current/value")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty() && !s.starts_with('$'));
            variables.insert(name.to_string(), uid.map(str::to_string));
        }
        Ok(())
    })?;
    let mut groups: BTreeMap<String, BTreeMap<String, usize>> = BTreeMap::new();
    let mut remap = |query: &mut Value| -> Result<()> {
        let Some(reference) = query.get("datasource") else {
            return Ok(());
        };
        let uid = reference["name"]
            .as_str()
            .ok_or_else(|| message("Invalid v2 datasource reference."))?;
        if uid.is_empty() || uid == "-- Dashboard --" {
            return Ok(());
        }
        let group = query["group"]
            .as_str()
            .filter(|s| !s.is_empty())
            .ok_or_else(|| message("Missing v2 datasource group."))?
            .to_string();
        let variable = uid
            .starts_with('$')
            .then(|| variables.get(&extract_placeholder_name(uid)))
            .flatten();
        let resolved = variable.and_then(|v| v.as_deref()).unwrap_or(uid);
        let ids = groups.entry(group.clone()).or_default();
        let next = ids.len() + 1;
        let number = ids.entry(resolved.to_string()).or_insert(next);
        let display = catalog
            .by_uid
            .get(resolved)
            .filter(|ds| ds.get("builtIn") != Some(&Value::Bool(true)))
            .and_then(|ds| ds.get("name")?.as_str())
            .filter(|s| !s.is_empty());
        let object = query
            .as_object_mut()
            .ok_or_else(|| message("Invalid v2 query."))?;
        let labels = object
            .entry("labels")
            .or_insert_with(|| json!({}))
            .as_object_mut()
            .ok_or_else(|| message("Invalid v2 query labels."))?;
        labels.insert(
            "grafana.app/export-label".into(),
            Value::String(format!("{group}-{number}")),
        );
        if let Some(name) = display {
            labels.insert(
                "grafana.app/export-datasource-name".into(),
                Value::String(name.to_string()),
            );
        }
        if variable.is_none() {
            object.remove("datasource");
        }
        Ok(())
    };
    let elements = spec
        .get_mut("elements")
        .and_then(Value::as_object_mut)
        .ok_or_else(|| message("Missing dashboard v2 elements."))?;
    for element in elements.values_mut() {
        if element["kind"] == "LibraryPanel" {
            return Err(message("External v2 export needs an inline library panel. Use Grafana's external export or export Classic instead."));
        }
        if element["kind"] != "Panel" {
            continue;
        }
        if let Some(queries) = element.pointer_mut("/spec/data/spec/queries") {
            for entry in queries
                .as_array_mut()
                .ok_or_else(|| message("Invalid dashboard queries."))?
            {
                remap(
                    entry
                        .pointer_mut("/spec/query")
                        .ok_or_else(|| message("Missing v2 panel query."))?,
                )?;
            }
        }
    }
    visit_variables(spec, &mut |var| {
        match var["kind"].as_str() {
            Some("DatasourceVariable" | "QueryVariable") => {
                if var["kind"] == "QueryVariable" {
                    remap(
                        var.pointer_mut("/spec/query")
                            .ok_or_else(|| message("Missing variable query."))?,
                    )?;
                    var["spec"]["options"] = json!([]);
                }
                var["spec"]["current"] = json!({"text":"","value":""});
            }
            Some("AdhocVariable" | "GroupByVariable") => remap(var)?,
            _ => {}
        }
        Ok(())
    })?;
    if let Some(annotations) = spec.get_mut("annotations") {
        for annotation in annotations
            .as_array_mut()
            .ok_or_else(|| message("Invalid dashboard annotations."))?
        {
            remap(
                annotation
                    .pointer_mut("/spec/query")
                    .ok_or_else(|| message("Missing annotation query."))?,
            )?;
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "export_share_rust_tests.rs"]
mod tests;
