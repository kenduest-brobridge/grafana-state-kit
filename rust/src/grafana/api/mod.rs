//! Shared internal Grafana connection and client layer.
//!
//! Domain runtimes share one client built from resolved connection settings.

mod access;
pub(crate) mod alerting;
mod app_platform;
mod client;
mod connection;
mod dashboard;
mod datasource;

fn fetch_current_org(
    http: &crate::http::JsonHttpClient,
) -> crate::common::Result<serde_json::Map<String, serde_json::Value>> {
    match http.request_json(reqwest::Method::GET, "/api/org", &[], None)? {
        Some(serde_json::Value::Object(object)) => Ok(object),
        Some(_) => Err(crate::common::message(
            "Unexpected current-org payload from Grafana.",
        )),
        None => Err(crate::common::message(
            "Grafana did not return current-org metadata.",
        )),
    }
}

pub(crate) use access::{collect_access_pages, list_org_pages, AccessResourceClient};
#[cfg(test)]
pub(crate) use alerting::expect_object_list;
pub(crate) use alerting::{expect_object, parse_template_list_response, AlertingResourceClient};
pub(crate) use app_platform::{
    collection_continue, collection_page, AppPlatformApiVersion, AppPlatformResource,
    AppPlatformResourceClient,
};
pub(crate) use client::GrafanaApiClient;
pub(crate) use connection::GrafanaConnection;
pub(crate) use dashboard::{
    dashboard_resource_item_path, dashboard_resource_path,
    validate_dashboard_resource_v2_list_response, validate_dashboard_resource_v2_response,
    DashboardResourceApiVersion, DashboardResourceClient,
};
pub(crate) use datasource::{created_datasource_id, datasource_uid, DatasourceResourceClient};

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
