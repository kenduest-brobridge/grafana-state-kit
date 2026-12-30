use reqwest::Method;
use serde_json::{Map, Value};

use crate::common::{message, Result};
use crate::grafana_api::GrafanaApiClient;
use crate::sync::{append_unique_strings, require_json_object};

#[path = "sync_live_apply.rs"]
mod sync_live_apply;
#[path = "sync_live_apply_alert.rs"]
mod sync_live_apply_alert;
#[path = "sync_live_apply_client.rs"]
mod sync_live_apply_client;
#[path = "sync_live_apply_dashboard.rs"]
mod sync_live_apply_dashboard;
#[path = "sync_live_apply_datasource.rs"]
mod sync_live_apply_datasource;
#[path = "sync_live_apply_error.rs"]
mod sync_live_apply_error;
#[path = "sync_live_apply_execution.rs"]
mod sync_live_apply_execution;
#[path = "sync_live_apply_folder.rs"]
mod sync_live_apply_folder;
#[path = "sync_live_apply_phase.rs"]
mod sync_live_apply_phase;
#[path = "sync_live_apply_result.rs"]
mod sync_live_apply_result;
#[path = "sync_live_read.rs"]
mod sync_live_read;

pub(crate) use sync_live_apply::execute_live_apply_with_client;
#[cfg(test)]
pub(crate) use sync_live_apply::execute_live_apply_with_request;
pub(crate) use sync_live_read::{
    fetch_live_availability_with_client, fetch_live_resource_specs_with_client,
};
#[cfg(test)]
pub(crate) use sync_live_read::{
    fetch_live_availability_with_request, fetch_live_resource_specs_with_request,
};

mod availability_key {
    pub(super) const DATASOURCE_UIDS: &str = "datasourceUids";
    pub(super) const DATASOURCE_NAMES: &str = "datasourceNames";
    pub(super) const PLUGIN_IDS: &str = "pluginIds";
    pub(super) const CONTACT_POINTS: &str = "contactPoints";

    pub(super) const MERGE_ARRAY_KEYS: &[&str] = &[
        DATASOURCE_UIDS,
        DATASOURCE_NAMES,
        PLUGIN_IDS,
        CONTACT_POINTS,
    ];
}

pub(crate) fn merge_availability(base: Option<Value>, extra: &Value) -> Result<Value> {
    let mut merged = match base {
        Some(Value::Object(object)) => object,
        Some(_) => {
            return Err(message(
                "Sync availability input file must contain a JSON object.",
            ))
        }
        None => Map::new(),
    };
    let extra_object = require_json_object(extra, "Live availability document")?;
    for (key, value) in extra_object {
        if availability_key::MERGE_ARRAY_KEYS.contains(&key.as_str()) {
            let existing = merged
                .remove(key)
                .and_then(|item| match item {
                    Value::Array(items) => Some(items),
                    _ => None,
                })
                .unwrap_or_default();
            let mut combined = existing;
            let extra_items = value
                .as_array()
                .ok_or_else(|| message(format!("Live availability field {key} must be a list.")))?;
            let strings = extra_items
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect::<Vec<_>>();
            append_unique_strings(&mut combined, &strings);
            merged.insert(key.clone(), Value::Array(combined));
        } else {
            merged.insert(key.clone(), value.clone());
        }
    }
    Ok(Value::Object(merged))
}

pub(crate) struct SyncLiveClient<'a> {
    api: &'a GrafanaApiClient,
}

impl<'a> SyncLiveClient<'a> {
    pub(crate) fn new(api: &'a GrafanaApiClient) -> Self {
        Self { api }
    }

    fn request_json(
        &self,
        method: Method,
        path: &str,
        params: &[(String, String)],
        payload: Option<&Value>,
    ) -> Result<Option<Value>> {
        self.api
            .http_client()
            .request_json(method, path, params, payload)
    }
}
