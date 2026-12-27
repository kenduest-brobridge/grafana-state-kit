//! Single-object import. A status snapshot is never a write document.
use super::runtime::resolve_connection;
use super::snapshot::valid_id;
use super::ResourceKind;
use crate::common::{message, GrafanaCliError, Result};
use crate::dashboard::CommonCliArgs;
use crate::grafana_api::{AppPlatformResource, AppPlatformResourceClient, DashboardResourceClient};
use crate::http::JsonHttpClient;
use clap::{Args, ValueEnum};
use reqwest::Method;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs::OpenOptions,
    io::Write,
    path::{Path, PathBuf},
};

#[derive(Debug, Clone, Args)]
pub struct ResourceImportArgs {
    #[command(flatten)]
    common: CommonCliArgs,
    #[arg(
        value_name = "FILE",
        help = "One native variable or rule JSON with complete spec. Redacted status exports are rejected."
    )]
    input_file: PathBuf,
    #[arg(
        long,
        conflicts_with = "apply",
        help = "Show the planned change without writing (default)."
    )]
    dry_run: bool,
    #[arg(
        long,
        help = "Write once and verify. Updates also require --backup-file."
    )]
    apply: bool,
    #[arg(
        long,
        requires = "apply",
        help = "Optional preview fingerprint. Stop if the input or target changed."
    )]
    if_match: Option<String>,
    #[arg(
        long,
        requires = "apply",
        help = "New private recovery file for updates. May contain sensitive data."
    )]
    backup_file: Option<PathBuf>,
}

fn invalid() -> GrafanaCliError {
    message("Invalid native resource. Check API version, kind, metadata, folder and complete spec. Redacted inventories cannot be imported.")
}
fn folder(doc: &Value) -> Result<&str> {
    let Some(a) = doc["metadata"].get("annotations") else {
        return Ok("");
    };
    match a.as_object().ok_or_else(invalid)?.get("grafana.app/folder") {
        None => Ok(""),
        Some(v) => v.as_str().filter(|s| valid_id(s)).ok_or_else(invalid),
    }
}

fn validate(doc: &Value, kind: ResourceKind) -> Result<()> {
    let meta = &doc["metadata"];
    let name = meta["name"]
        .as_str()
        .filter(|s| valid_id(s))
        .ok_or_else(|| message("Provide a valid metadata.name."))?;
    let scope = folder(doc)?;
    if !meta["namespace"].as_str().is_some_and(valid_id)
        || doc
            .as_object()
            .ok_or_else(invalid)?
            .keys()
            .any(|k| !matches!(k.as_str(), "apiVersion" | "kind" | "metadata" | "spec"))
        || meta.as_object().ok_or_else(invalid)?.keys().any(|k| {
            !matches!(
                k.as_str(),
                "name" | "namespace" | "annotations" | "uid" | "resourceVersion"
            )
        })
        || meta
            .get("annotations")
            .and_then(Value::as_object)
            .is_some_and(|a| a.keys().any(|k| k != "grafana.app/folder"))
    {
        return Err(message("Expected apiVersion, kind, metadata and spec. Keep only name, namespace, optional uid, resourceVersion and grafana.app/folder annotation in metadata."));
    }
    let spec = &doc["spec"];
    let text = |v: &Value| v.as_str().is_some_and(|s| !s.trim().is_empty());
    let valid = match kind {
        ResourceKind::Variables => {
            let key = spec["spec"]["name"]
                .as_str()
                .filter(|s| valid_id(s))
                .ok_or_else(invalid)?;
            let expected = if scope.is_empty() {
                key.to_string()
            } else {
                format!("{key}--{scope}")
            };
            if expected != name {
                return Err(message("metadata.name must match spec.spec.name, with --<folder UID> for a folder variable."));
            }
            spec["kind"]
                .as_str()
                .is_some_and(super::snapshot::variable_model)
        }
        ResourceKind::AppAlertRules | ResourceKind::RecordingRules => {
            let queries = spec["expressions"].as_object().ok_or_else(invalid)?;
            !scope.is_empty()
                && text(&spec["title"])
                && text(&spec["trigger"]["interval"])
                && queries.values().filter(|q| q["source"] == true).count() == 1
                && queries.values().all(|q| q["model"].is_object())
                && if kind == ResourceKind::RecordingRules {
                    text(&spec["metric"]) && text(&spec["targetDatasourceUID"])
                } else {
                    text(&spec["noDataState"]) && text(&spec["execErrState"])
                }
        }
        ResourceKind::RuleSequences => {
            !scope.is_empty()
                && text(&spec["trigger"]["interval"])
                && spec["recordingRules"]
                    .as_array()
                    .is_some_and(|a| !a.is_empty())
        }
        _ => false,
    };
    if !valid {
        return Err(message(match kind{
 ResourceKind::Variables=>"Expected a supported spec.kind and spec.spec.name.",
 ResourceKind::RuleSequences=>"Provide a folder, spec.trigger.interval and nonempty spec.recordingRules.",
 _=>"Check the folder, title, trigger, rule settings and expressions. Exactly one expression must have source=true."
 }));
    }
    Ok(())
}

// Grafana ngalert/models/alert_query.go fills omitted query defaults on save.
fn normalize_rule(input: &mut Value, kind: ResourceKind) -> Result<()> {
    if !matches!(
        kind,
        ResourceKind::AppAlertRules | ResourceKind::RecordingRules
    ) {
        return Ok(());
    }
    let queries = input["spec"]["expressions"]
        .as_object_mut()
        .ok_or_else(invalid)?;
    for (id, expr) in queries {
        let model = expr["model"].as_object_mut().ok_or_else(invalid)?;
        if model.get("refId").is_some_and(|v| v != id.as_str()) {
            return Err(message("Expression key and model.refId differ."));
        }
        model.entry("refId").or_insert_with(|| json!(id));
        for (key, default) in [("intervalMs", 1000), ("maxDataPoints", 43200)] {
            let number = model.entry(key).or_insert_with(|| json!(default));
            if number.as_f64() == Some(0.0) {
                *number = json!(default)
            }
            if !number.is_number() {
                return Err(message("Expected numeric intervalMs and maxDataPoints."));
            }
        }
    }
    Ok(())
}

fn changed_fields(before: &Value, after: &Value) -> Vec<&'static str> {
    let fields = [
        "kind",
        "spec",
        "title",
        "trigger",
        "paused",
        "expressions",
        "labels",
        "annotations",
        "metric",
        "targetDatasourceUID",
        "alertRules",
        "recordingRules",
        "noDataState",
        "execErrState",
        "notificationSettings",
        "for",
        "keepFiringFor",
        "panelRef",
        "missingSeriesEvalsToResolve",
    ];
    let mut changes: Vec<_> = fields
        .into_iter()
        .filter(|k| before.get(*k) != after.get(*k))
        .collect();
    if [before, after]
        .iter()
        .filter_map(|v| v.as_object())
        .flat_map(|m| m.keys())
        .any(|k| !fields.contains(&k.as_str()) && before.get(k) != after.get(k))
    {
        changes.push("other")
    }
    changes
}

fn http_hint(code: u16) -> &'static str {
    match code {
        401 => "Check the profile credentials.",
        403 => "Check resource permissions in the target organization.",
        404 => "Route or resource not found. Check the namespace and resource name.",
        408 => "Request timed out.",
        409 | 412 => "Check the current resource version.",
        429 => "Wait for the rate limit to reset.",
        500..=599 => "Check Grafana service health.",
        _ => "Check the target and request.",
    }
}

fn failure_reason(error: &GrafanaCliError) -> String {
    if let Some(code) = error.status_code() {
        return format!("HTTP {code}. {}", http_hint(code));
    }
    match error {
        GrafanaCliError::Json(_) => "response contained invalid JSON.".into(),
        GrafanaCliError::Http(e) if e.is_timeout() => "request timed out.".into(),
        GrafanaCliError::Http(_) => "connection failed. Check the URL and network.".into(),
        _ => "unexpected response. Check the resource API and schema.".into(),
    }
}

fn diagnostic(e: GrafanaCliError) -> GrafanaCliError {
    message(format!(
        "Resource preflight failed: {} No write sent.",
        failure_reason(&e)
    ))
}

fn identity(doc: &Value) -> Result<Value> {
    let m = &doc["metadata"];
    if !m["uid"].as_str().is_some_and(valid_id)
        || !m["resourceVersion"].as_str().is_some_and(valid_id)
        || !m["deletionTimestamp"].is_null()
    {
        return Err(message("Missing live UID/version or deletion in progress."));
    }
    Ok(json!({"name":m["name"],"uid":m["uid"],"resourceVersion":m["resourceVersion"]}))
}

fn dependencies(
    app: &AppPlatformResourceClient<'_>,
    resource_kind: ResourceKind,
    namespace: &str,
    input: &Value,
) -> Result<Vec<Value>> {
    let mut refs = vec![];
    let scope = folder(input)?;
    if !scope.is_empty() {
        let folder_api = AppPlatformResource::new(
            "folder.grafana.app",
            crate::grafana_api::AppPlatformApiVersion::V1,
            "folders",
            "Folder",
        );
        refs.push(identity(
            &app.get(folder_api, namespace, scope).map_err(diagnostic)?,
        )?);
    }
    if resource_kind == ResourceKind::RuleSequences {
        for (key, kind) in [
            ("recordingRules", ResourceKind::RecordingRules),
            ("alertRules", ResourceKind::AppAlertRules),
        ] {
            let Some(list) = input["spec"].get(key) else {
                continue;
            };
            for r in list.as_array().ok_or_else(invalid)? {
                let name = r["name"]
                    .as_str()
                    .filter(|n| valid_id(n))
                    .ok_or_else(invalid)?;
                let rule = app
                    .get(kind.fixed_api().ok_or_else(invalid)?, namespace, name)
                    .map_err(diagnostic)?;
                if folder(&rule)? != scope {
                    return Err(message("Sequence member is in a different folder."));
                }
                refs.push(identity(&rule)?);
            }
        }
    }
    Ok(refs)
}

fn save_backup(path: &Path, input: &Value, live: &Value) -> Result<()> {
    let mut backup = input.clone();
    backup["spec"] = live["spec"].clone();
    backup["metadata"]["uid"] = live["metadata"]["uid"].clone();
    backup["metadata"]
        .as_object_mut()
        .ok_or_else(invalid)?
        .remove("resourceVersion");
    let mut opts = OpenOptions::new();
    opts.create_new(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let bytes = serde_json::to_vec_pretty(&backup)?;
    let mut file = opts.open(path).map_err(|error| {
        let hint = match error.kind() {
            std::io::ErrorKind::AlreadyExists => "Choose an unused path.",
            std::io::ErrorKind::NotFound => "Create the parent directory first.",
            std::io::ErrorKind::PermissionDenied => "Choose a writable directory.",
            _ => "Check the path and permissions.",
        };
        message(format!(
            "Cannot create --backup-file ({error}). {hint} No update sent."
        ))
    })?;
    file.write_all(&bytes).and_then(|_| file.sync_all()).map_err(|error| {
        message(format!("Cannot finish --backup-file ({error}). No update sent. Do not restore this incomplete file. Check storage and retry with an unused path."))
    })?;
    Ok(())
}

pub(crate) fn run_import(args: &ResourceImportArgs) -> Result<()> {
    let mut input: Value = serde_json::from_reader(std::fs::File::open(&args.input_file)?)
        .map_err(|_| message("Expected one valid JSON file."))?;
    if input.get("redacted").is_some() || input.get("importable").is_some() {
        return Err(message("Status inventories cannot be imported. Supply one native resource with a complete spec."));
    }
    let (kind, api) = ResourceKind::value_variants()
        .iter()
        .copied()
        .filter(|kind| kind.supports_snapshot())
        .find_map(|kind| {
            kind.fixed_api()
                .filter(|api| api.matches_document(&input))
                .map(|api| (kind, api))
        })
        .ok_or_else(invalid)?;
    validate(&input, kind)?;
    normalize_rule(&mut input, kind)?;
    let connection = resolve_connection(&args.common, true)?;
    let url = reqwest::Url::parse(&connection.base_url).map_err(|_| invalid())?;
    if !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(message(
            "Use a Grafana base URL without embedded credentials, query or fragment.",
        ));
    }
    let http = connection.single_attempt_client()?;
    let org = DashboardResourceClient::new(&http)
        .fetch_current_org()
        .map_err(diagnostic)?;
    let org_id = org
        .get("id")
        .and_then(Value::as_i64)
        .filter(|id| *id > 0)
        .ok_or_else(invalid)?;
    let namespace = if org_id == 1 {
        "default".into()
    } else {
        format!("org-{org_id}")
    };
    if input["metadata"]["namespace"] != namespace
        || connection
            .headers
            .iter()
            .any(|(k, v)| k.eq_ignore_ascii_case("X-Grafana-Org-Id") && *v != org_id.to_string())
    {
        return Err(message(
            "Resource namespace does not match the target organization. Check your profile.",
        ));
    }
    let app = AppPlatformResourceClient::new(&http);
    let name = input["metadata"]["name"].as_str().ok_or_else(invalid)?;
    let scope = folder(&input)?;
    let current = app
        .get_if_exists(api, &namespace, name)
        .map_err(diagnostic)?;
    let refs = dependencies(&app, kind, &namespace, &input)?;
    let (action, prior) = if let Some(live) = &current {
        let prior = identity(live)?;
        if !live["spec"].is_object()
            || folder(live)? != scope
            || input["metadata"]
                .get("uid")
                .is_some_and(|v| v != &live["metadata"]["uid"])
        {
            return Err(message("Target UID, folder or live spec mismatch."));
        }
        if live["spec"] == input["spec"] {
            ("unchanged", prior)
        } else {
            if input["metadata"]
                .get("resourceVersion")
                .is_some_and(|v| v != &live["metadata"]["resourceVersion"])
            {
                return Err(message("Stale input resourceVersion."));
            }
            if live
                .pointer("/metadata/annotations/grafana.com~1provenance")
                .is_some_and(|v| v != "")
            {
                return Err(message("Refusing to update a provisioned resource."));
            }
            validate(
                &json!({"metadata":input["metadata"],"spec":live["spec"]}),
                kind,
            )
            .map_err(|_| message("The current spec cannot be safely restored. Nothing written."))?;
            ("update", prior)
        }
    } else {
        if input["metadata"].get("uid").is_some()
            || input["metadata"].get("resourceVersion").is_some()
        {
            return Err(message("Expected target does not exist."));
        }
        if !app.is_served(api, &namespace).map_err(diagnostic)? {
            return Err(message("Resource API unavailable (HTTP 404). Check the API version and namespace. No write sent."));
        }
        ("create", Value::Null)
    };
    let mut report = json!({"action":action,"target":url.as_str(),"orgId":org_id,"namespace":namespace,"kind":kind.as_str(),"name":name,"folder":scope,"prior":prior,"dependencies":refs,"backupRequired":action=="update"});
    report["changedFields"] = json!(changed_fields(
        current.as_ref().map_or(&Value::Null, |v| &v["spec"]),
        &input["spec"]
    ));
    let binding = serde_json::to_vec(&(&report, &input, connection.verify_ssl))?;
    let token = format!("{:x}", Sha256::digest(binding));
    if !args.apply {
        report["fingerprint"] = json!(token);
        report["dryRun"] = json!(true);
    } else {
        if args.if_match.as_ref().is_some_and(|value| value != &token) {
            return Err(message("The input or target changed. Preview again."));
        }
        if action != "unchanged" {
            if dependencies(&app, kind, &namespace, &input)? != refs {
                return Err(message("Folder or rule dependency changed. Preview again."));
            }
            let (method, path, payload) = if let Some(mut live) = current {
                let backup = args
                    .backup_file
                    .as_deref()
                    .ok_or_else(|| message("Update requires --backup-file with a new path."))?;
                save_backup(backup, &input, &live)?;
                live["spec"] = input["spec"].clone();
                (Method::PUT, api.item_path(&namespace, name), live)
            } else {
                (Method::POST, api.collection_path(&namespace), input.clone())
            };
            write_once(&http, api, &path, method, &payload)?;
        }
        report["verified"] = json!(true);
    }
    println!("{}", serde_json::to_string_pretty(&report)?);
    Ok(())
}

fn write_once(
    http: &JsonHttpClient,
    api: AppPlatformResource,
    path: &str,
    method: Method,
    payload: &Value,
) -> Result<()> {
    let result = http.request_json(method, path, &[], Some(payload));
    if let Err(e) = &result {
        if let Some(code) = e
            .status_code()
            .filter(|c| (300..500).contains(c) && *c != 408)
        {
            return Err(message(format!(
                "Write rejected (HTTP {code}). {} No retry. Preview again.",
                http_hint(code)
            )));
        }
    }
    let namespace = payload["metadata"]["namespace"]
        .as_str()
        .ok_or_else(invalid)?;
    let name = payload["metadata"]["name"].as_str().ok_or_else(invalid)?;
    let actual = AppPlatformResourceClient::new(http).get(api, namespace, name);
    let matches = actual.as_ref().is_ok_and(|v| {
        identity(v).is_ok()
            && folder(v).is_ok_and(|s| Some(s) == folder(payload).ok())
            && v["spec"] == payload["spec"]
            && payload["metadata"]
                .get("uid")
                .is_none_or(|uid| uid == &v["metadata"]["uid"])
    });
    // A concurrent writer may have produced the requested state independently.
    let confirmed = match (&result, &actual) {
        (Ok(Some(receipt)), Ok(live)) => {
            identity(receipt).is_ok()
                && api.matches_document(receipt)
                && receipt["metadata"]["namespace"] == namespace
                && receipt["metadata"]["name"] == name
                && receipt["metadata"]["uid"] == live["metadata"]["uid"]
        }
        _ => false,
    };
    if !confirmed || !matches {
        let state = if matches {
            "desired state observed, writer unconfirmed"
        } else {
            "desired state not verified"
        };
        let mut detail = String::new();
        if let Err(error) = result {
            detail.push_str(&format!(
                " Write failed verification: {}",
                failure_reason(&error)
            ));
        }
        if let Err(error) = actual {
            detail.push_str(&format!(" Readback failed: {}", failure_reason(&error)));
        }
        return Err(message(format!(
            "Write outcome uncertain ({state}).{detail} No retry. Inspect the target and preview again."
        )));
    }
    Ok(())
}

#[cfg(test)]
#[path = "import_rust_tests.rs"]
mod tests;
