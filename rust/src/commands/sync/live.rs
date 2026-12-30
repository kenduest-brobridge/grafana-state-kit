//! Request-backed sync transport wiring.
//!
//! This layer chooses the Grafana client once and then forwards work into the
//! shared sync transport helpers. Apply-intent parsing lives in apply_contract.rs.

use crate::common::Result;
use crate::connection::{build_api_client, CommonCliArgs};
use crate::grafana_api::GrafanaApiClient;
use serde_json::Value;

pub(crate) use super::apply_contract::{load_apply_intent_operations, SyncApplyOperation};
use super::transport::{
    execute_live_apply_with_client as execute_sync_live_apply_with_client,
    fetch_live_availability_with_client as fetch_sync_live_availability_with_client,
    fetch_live_resource_specs_with_client as fetch_sync_live_resource_specs_with_client,
    merge_availability as merge_sync_live_availability, SyncLiveClient,
};
#[cfg(test)]
pub(crate) use super::transport::{
    execute_live_apply_with_request, fetch_live_availability_with_request,
    fetch_live_resource_specs_with_request,
};

fn build_sync_scoped_api_client(
    common: &CommonCliArgs,
    org_id: Option<i64>,
) -> Result<GrafanaApiClient> {
    let api = build_api_client(common)?;
    match org_id {
        Some(org_id) => api.scoped_to_org(org_id),
        None => Ok(api),
    }
}

pub(crate) fn fetch_live_resource_specs(
    common: &CommonCliArgs,
    org_id: Option<i64>,
    page_size: usize,
) -> Result<Vec<Value>> {
    let api = build_sync_scoped_api_client(common, org_id)?;
    let client = SyncLiveClient::new(&api);
    fetch_sync_live_resource_specs_with_client(&client, page_size)
}

pub(crate) fn fetch_live_availability(
    common: &CommonCliArgs,
    org_id: Option<i64>,
) -> Result<Value> {
    let api = build_sync_scoped_api_client(common, org_id)?;
    let client = SyncLiveClient::new(&api);
    fetch_sync_live_availability_with_client(&client)
}

pub(crate) fn execute_live_apply(
    common: &CommonCliArgs,
    org_id: Option<i64>,
    operations: &[SyncApplyOperation],
    allow_folder_delete: bool,
    allow_policy_reset: bool,
) -> Result<Value> {
    let api = build_sync_scoped_api_client(common, org_id)?;
    let client = SyncLiveClient::new(&api);
    execute_sync_live_apply_with_client(
        &client,
        operations,
        allow_folder_delete,
        allow_policy_reset,
    )
}

pub(crate) fn merge_availability(base: Option<Value>, extra: &Value) -> Result<Value> {
    merge_sync_live_availability(base, extra)
}
