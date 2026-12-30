use reqwest::Method;
use serde_json::{Map, Value};

use super::catalog::ResourceSelector;
use super::cli_defs::{ResourceApiMode, ResourceCliArgs, ResourceCommand, ResourceKind};
use super::render::{render_describe, render_get, render_kind_catalog, render_list};
use crate::common::{message, set_json_color_choice, Result};
pub(crate) use crate::connection::build_api_client as build_client;
use crate::grafana_api::{
    expect_object, AppPlatformApiVersion, AppPlatformResource, GrafanaApiClient,
};

#[cfg(test)]
#[path = "playlist_rust_tests.rs"]
mod playlist_tests;

#[cfg(test)]
#[path = "metadata_rust_tests.rs"]
mod metadata_tests;

pub(crate) fn list_resource_items(
    client: &GrafanaApiClient,
    kind: ResourceKind,
    api_mode: ResourceApiMode,
    namespace: &str,
) -> Result<Vec<Map<String, Value>>> {
    let legacy_dashboards = || client.dashboard().list_dashboard_summaries(500);
    let legacy_folders = || client.dashboard().list_folders();
    match kind {
        ResourceKind::Dashboards => match api_mode {
            ResourceApiMode::Auto => fallback_on_404(
                &|| list_app_resource(client, kind, AppPlatformApiVersion::V2, namespace),
                &|| {
                    fallback_on_404(
                        &|| list_app_resource(client, kind, AppPlatformApiVersion::V1, namespace),
                        &legacy_dashboards,
                    )
                },
            ),
            ResourceApiMode::Legacy => legacy_dashboards(),
            ResourceApiMode::V1 => {
                list_app_resource(client, kind, AppPlatformApiVersion::V1, namespace)
            }
            ResourceApiMode::V2 => {
                list_app_resource(client, kind, AppPlatformApiVersion::V2, namespace)
            }
            ResourceApiMode::V1Beta1 => unsupported_mode(kind, api_mode),
        },
        ResourceKind::Folders => match api_mode {
            ResourceApiMode::Auto => fallback_on_404(
                &|| list_app_resource(client, kind, AppPlatformApiVersion::V1, namespace),
                &legacy_folders,
            ),
            ResourceApiMode::Legacy => legacy_folders(),
            ResourceApiMode::V1 => {
                list_app_resource(client, kind, AppPlatformApiVersion::V1, namespace)
            }
            ResourceApiMode::V2 | ResourceApiMode::V1Beta1 => unsupported_mode(kind, api_mode),
        },
        ResourceKind::Datasources => {
            ensure_legacy_only_mode(kind, api_mode)?;
            client.datasource().list_datasources()
        }
        ResourceKind::AlertRules => {
            ensure_legacy_only_mode(kind, api_mode)?;
            client.alerting().list_alert_rules()
        }
        ResourceKind::Orgs => {
            ensure_legacy_only_mode(kind, api_mode)?;
            client.access().list_orgs()
        }
        _ => list_app_resource(client, kind, fixed_version(kind, api_mode)?, namespace),
    }
}

pub(crate) fn get_resource_item(
    client: &GrafanaApiClient,
    selector: &ResourceSelector,
    api_mode: ResourceApiMode,
    namespace: &str,
) -> Result<Value> {
    match selector.kind {
        ResourceKind::Dashboards => {
            let legacy = || client.dashboard().fetch_dashboard(&selector.identity);
            match api_mode {
                ResourceApiMode::Auto => get_auto_resource(
                    client,
                    selector,
                    namespace,
                    &[AppPlatformApiVersion::V2, AppPlatformApiVersion::V1],
                    legacy,
                ),
                ResourceApiMode::Legacy => legacy(),
                ResourceApiMode::V1 => get_app_resource(
                    client,
                    selector.kind,
                    AppPlatformApiVersion::V1,
                    namespace,
                    &selector.identity,
                ),
                ResourceApiMode::V2 => get_app_resource(
                    client,
                    selector.kind,
                    AppPlatformApiVersion::V2,
                    namespace,
                    &selector.identity,
                ),
                ResourceApiMode::V1Beta1 => unsupported_mode(selector.kind, api_mode),
            }
        }
        ResourceKind::Folders => {
            let legacy = || {
                let object = client.dashboard().request_json(
                    Method::GET,
                    &format!("/api/folders/{}", selector.identity),
                    &[],
                    None,
                )?;
                Ok(Value::Object(expect_object(
                    object,
                    "Unexpected folder payload from Grafana.",
                )?))
            };
            match api_mode {
                ResourceApiMode::Auto => get_auto_resource(
                    client,
                    selector,
                    namespace,
                    &[AppPlatformApiVersion::V1],
                    legacy,
                ),
                ResourceApiMode::Legacy => legacy(),
                ResourceApiMode::V1 => get_app_resource(
                    client,
                    selector.kind,
                    AppPlatformApiVersion::V1,
                    namespace,
                    &selector.identity,
                ),
                ResourceApiMode::V2 | ResourceApiMode::V1Beta1 => {
                    unsupported_mode(selector.kind, api_mode)
                }
            }
        }
        ResourceKind::Datasources => {
            ensure_legacy_only_mode(selector.kind, api_mode)?;
            let legacy_identity_is_numeric = selector.identity.parse::<u64>().is_ok();
            if api_mode == ResourceApiMode::Legacy {
                ensure_legacy_datasource_identity(&selector.identity)?;
            }
            let legacy_request = || {
                client.datasource().request_json(
                    Method::GET,
                    &format!("/api/datasources/{}", selector.identity),
                    &[],
                    None,
                )
            };
            let legacy_request = legacy_identity_is_numeric
                .then_some(&legacy_request as &dyn Fn() -> Result<Option<Value>>);
            let object = resolve_with_api_mode(
                api_mode,
                &|| {
                    client.datasource().request_json(
                        Method::GET,
                        &format!("/api/datasources/uid/{}", selector.identity),
                        &[],
                        None,
                    )
                },
                legacy_request,
            )?;
            Ok(Value::Object(expect_object(
                object,
                "Unexpected datasource payload from Grafana.",
            )?))
        }
        ResourceKind::AlertRules => {
            ensure_legacy_only_mode(selector.kind, api_mode)?;
            Ok(Value::Object(resolve_with_api_mode(
                api_mode,
                &|| client.alerting().get_alert_rule(&selector.identity),
                None,
            )?))
        }
        ResourceKind::Orgs => {
            ensure_legacy_only_mode(selector.kind, api_mode)?;
            let object = resolve_with_api_mode(
                api_mode,
                &|| {
                    client.access().request_json(
                        Method::GET,
                        &format!("/api/orgs/{}", selector.identity),
                        &[],
                        None,
                    )
                },
                None,
            )?;
            Ok(Value::Object(expect_object(
                object,
                "Unexpected org payload from Grafana.",
            )?))
        }
        kind => get_app_resource(
            client,
            kind,
            fixed_version(kind, api_mode)?,
            namespace,
            &selector.identity,
        ),
    }
}

fn get_auto_resource(
    client: &GrafanaApiClient,
    selector: &ResourceSelector,
    namespace: &str,
    versions: &[AppPlatformApiVersion],
    legacy: impl FnOnce() -> Result<Value>,
) -> Result<Value> {
    for &version in versions {
        match get_app_resource(
            client,
            selector.kind,
            version,
            namespace,
            &selector.identity,
        ) {
            Err(error) if error.status_code() == Some(404) => {
                // Only a missing collection permits switching APIs.
                if client
                    .app_platform()
                    .is_served(app_platform_resource(selector.kind, version)?, namespace)?
                {
                    return Err(error);
                }
            }
            result => return result,
        }
    }
    legacy()
}

pub(super) fn fixed_version(
    kind: ResourceKind,
    mode: ResourceApiMode,
) -> Result<AppPlatformApiVersion> {
    let version = kind
        .fixed_api()
        .ok_or_else(|| message("Missing resource route."))?
        .version();
    match (version, mode) {
        (AppPlatformApiVersion::V1, ResourceApiMode::Auto | ResourceApiMode::V1)
        | (AppPlatformApiVersion::V2, ResourceApiMode::Auto | ResourceApiMode::V2)
        | (AppPlatformApiVersion::V1Beta1, ResourceApiMode::V1Beta1) => Ok(version),
        (AppPlatformApiVersion::V1Beta1, _) => Err(message(format!(
            "Resource kind {} is public preview and requires --api-mode v1beta1.",
            kind.as_str()
        ))),
        _ => unsupported_mode(kind, mode),
    }
}

fn app_platform_resource(
    kind: ResourceKind,
    version: AppPlatformApiVersion,
) -> Result<AppPlatformResource> {
    match kind {
        ResourceKind::Dashboards => Ok(AppPlatformResource::new(
            "dashboard.grafana.app",
            version,
            "dashboards",
            "Dashboard",
        )),
        ResourceKind::Folders => Ok(AppPlatformResource::new(
            "folder.grafana.app",
            version,
            "folders",
            "Folder",
        )),
        _ => kind
            .fixed_api()
            .filter(|api| api.version() == version)
            .ok_or_else(|| {
                message(format!(
                    "{} has no matching App Platform API.",
                    kind.as_str()
                ))
            }),
    }
}

fn list_app_resource(
    client: &GrafanaApiClient,
    kind: ResourceKind,
    version: AppPlatformApiVersion,
    namespace: &str,
) -> Result<Vec<Map<String, Value>>> {
    client
        .app_platform()
        .list_all(app_platform_resource(kind, version)?, namespace, Some(500))
        .map_err(|err| resource_read_error(kind, err))?
        .into_iter()
        .map(|value| match resource_output(kind, value)? {
            Value::Object(item) => Ok(item),
            _ => Err(message("App Platform resource list item is not an object.")),
        })
        .collect()
}

fn get_app_resource(
    client: &GrafanaApiClient,
    kind: ResourceKind,
    version: AppPlatformApiVersion,
    namespace: &str,
    name: &str,
) -> Result<Value> {
    let value = client
        .app_platform()
        .get(app_platform_resource(kind, version)?, namespace, name)
        .map_err(|err| resource_read_error(kind, err))?;
    resource_output(kind, value)
}

fn resource_read_error(
    kind: ResourceKind,
    err: crate::common::GrafanaCliError,
) -> crate::common::GrafanaCliError {
    if kind != ResourceKind::Repositories {
        return err;
    }
    match err.status_code() {
        Some(code) => crate::common::api_response(
            code,
            "repositories",
            match code {
                401 | 403 => "Repository access denied",
                404 => "Repository or provisioning API not found",
                _ => "Repository request failed",
            },
        ),
        None => {
            message("Could not read repository status. Check the connection and response format.")
        }
    }
}

// Repository status is tied to this object. Job history can be missing or refer
// to a previous repository with the same name. Never expose free-form messages.
fn repository_status(value: &Value) -> Result<Value> {
    let name = identity_string(&value["metadata"]["name"])?;
    if !name.as_str().is_some_and(|s| {
        !s.is_empty()
            && s.bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
    }) {
        return Err(message("Invalid repository name."));
    }
    let status = &value["status"];
    let sync = &status["sync"];
    if !(status.is_null() || status.is_object()) || !(sync.is_null() || sync.is_object()) {
        return Err(message("Invalid repository sync status."));
    }
    let state = match &sync["state"] {
        Value::Null => "unknown",
        Value::String(s) => match s.as_str() {
            "" => "unknown",
            "pending" | "working" | "success" | "warning" | "error" => s.as_str(),
            _ => return Err(message("Invalid repository sync state.")),
        },
        _ => return Err(message("Invalid repository sync state.")),
    };
    let mut summary = serde_json::json!({"state":state});
    if matches!(state, "warning" | "error") {
        let messages = sync["message"].as_array().into_iter().flatten();
        let reason = messages.filter_map(Value::as_str).find_map(|text| {
            match text.trim().to_ascii_lowercase().as_str() {
                "permission denied" | "forbidden" => Some("access-denied"),
                "authentication failed" | "unauthorized" => Some("authentication-failed"),
                "context deadline exceeded" | "timeout" => Some("timeout"),
                _ => None,
            }
        });
        summary["reason"] = reason.unwrap_or("unknown").into();
    }
    for field in ["started", "finished"] {
        if !sync[field].is_null() {
            let time = sync[field]
                .as_u64()
                .ok_or_else(|| message("Invalid repository sync time."))?;
            if time > 0 {
                summary[field] = time.into();
            }
        }
    }
    Ok(serde_json::json!({
        "apiVersion":value["apiVersion"], "kind":value["kind"],
        "metadata":{"name":name}, "status":{"sync":summary}
    }))
}

fn resource_output(kind: ResourceKind, mut value: Value) -> Result<Value> {
    if kind == ResourceKind::Repositories {
        return repository_status(&value);
    }
    if kind.metadata_only() {
        let mut metadata = Map::new();
        let fields: &[&str] = if kind == ResourceKind::Preferences {
            &["namespace", "name", "resourceVersion"]
        } else {
            &["namespace", "name", "uid", "resourceVersion"]
        };
        for &key in fields {
            if let Some(field) = value["metadata"].get(key) {
                metadata.insert(key.to_string(), identity_string(field)?);
            }
        }
        if let Some(annotations) = value["metadata"]
            .get("annotations")
            .filter(|_| kind != ResourceKind::Preferences)
        {
            let annotations = annotations
                .as_object()
                .ok_or_else(|| message("Invalid metadata.annotations."))?;
            if let Some(folder) = annotations.get("grafana.app/folder") {
                metadata.insert(
                    "annotations".to_string(),
                    serde_json::json!({"grafana.app/folder":identity_string(folder)?}),
                );
            }
        }
        return Ok(serde_json::json!({
            "apiVersion": value["apiVersion"], "kind": value["kind"], "metadata": metadata
        }));
    }
    if kind == ResourceKind::SecureValues {
        if let Some(spec) = value.get_mut("spec").and_then(Value::as_object_mut) {
            spec.remove("value");
        }
    }
    Ok(value)
}

fn identity_string(field: &Value) -> Result<Value> {
    if !field
        .as_str()
        .is_some_and(|s| !s.chars().any(char::is_control))
    {
        return Err(message("Invalid App Platform identity field."));
    }
    Ok(field.clone())
}

fn fallback_on_404<T>(
    primary: &dyn Fn() -> Result<T>,
    fallback: &dyn Fn() -> Result<T>,
) -> Result<T> {
    match primary() {
        Err(error) if error.status_code() == Some(404) => fallback(),
        result => result,
    }
}

fn unsupported_mode<T>(kind: ResourceKind, mode: ResourceApiMode) -> Result<T> {
    Err(message(format!(
        "Resource kind {} does not support API mode {:?}.",
        kind.as_str(),
        mode
    )))
}

fn ensure_legacy_only_mode(kind: ResourceKind, mode: ResourceApiMode) -> Result<()> {
    match mode {
        ResourceApiMode::Auto | ResourceApiMode::Legacy => Ok(()),
        _ => unsupported_mode(kind, mode),
    }
}

fn ensure_legacy_datasource_identity(identity: &str) -> Result<()> {
    if identity.parse::<u64>().is_ok() {
        return Ok(());
    }
    Err(message(format!(
        "Legacy datasource API mode requires a numeric datasource ID, got '{identity}'."
    )))
}

fn resolve_with_api_mode<T>(
    mode: ResourceApiMode,
    modern: &dyn Fn() -> Result<T>,
    legacy: Option<&dyn Fn() -> Result<T>>,
) -> Result<T> {
    match mode {
        ResourceApiMode::Auto => match modern() {
            Ok(value) => Ok(value),
            Err(error) if error.status_code() == Some(404) => {
                if let Some(legacy_attempt) = legacy {
                    legacy_attempt()
                } else {
                    Err(error)
                }
            }
            Err(error) => Err(error),
        },
        ResourceApiMode::Legacy => {
            if let Some(legacy_attempt) = legacy {
                legacy_attempt()
            } else {
                modern()
            }
        }
        ResourceApiMode::V1 | ResourceApiMode::V2 | ResourceApiMode::V1Beta1 => modern(),
    }
}

pub fn run_resource_cli(args: ResourceCliArgs) -> Result<()> {
    set_json_color_choice(args.color);
    match args.command {
        ResourceCommand::Export(inner) => super::snapshot::export(&inner),
        ResourceCommand::Diff(inner) => super::snapshot::diff(&inner),
        ResourceCommand::Kinds(inner) => render_kind_catalog(&inner),
        ResourceCommand::Describe(inner) => render_describe(&inner),
        ResourceCommand::List(inner) => render_list(&inner),
        ResourceCommand::Get(inner) => render_get(&inner),
    }
}

#[cfg(test)]
#[path = "runtime_rust_tests.rs"]
pub(super) mod tests;
