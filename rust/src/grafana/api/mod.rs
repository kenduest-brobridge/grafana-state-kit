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
pub(crate) use datasource::DatasourceResourceClient;

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
