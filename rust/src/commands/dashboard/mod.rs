//! Dashboard domain orchestrator for the unified dashboard CLI.
//!
//! This file is the boundary between unified command parsing and the lower-level
//! dashboard modules that implement export/import/live/inspect logic.
use crate::common::Result;
use crate::http::JsonHttpClient;
use serde::Serialize;
use serde_json::Value;

// Keep the dashboard surface area split by concern. This file should stay focused
// on re-exports, shared constants, and top-level command dispatch.
mod authoring;
mod browse;
mod cli_defs;
mod clone_folder;
mod command_artifacts;
mod command_runner;
mod delete;
mod delete_interactive;
mod delete_render;
mod delete_support;
#[path = "inspection/dependency_contract.rs"]
mod dependency_contract;
mod edit;
mod edit_external;
mod edit_live;
mod export;
mod export_layout;
mod export_prompt;
mod facade_exports;
mod facade_support;
mod files;
mod governance_gate;
mod governance_gate_rules;
mod import_policy;
#[path = "inspection/query_features.rs"]
mod query_features;
pub(crate) use import_policy::ImportPolicy;
mod governance_policy;
mod help;
mod history;
mod impact_tui;
mod import;
mod import_interactive;
mod import_interactive_context;
mod import_interactive_loader;
mod import_interactive_render;
mod import_interactive_resource_v2;
mod import_interactive_review;
mod import_interactive_state;
mod inspect;
#[path = "inspect/analyzer/flux.rs"]
mod inspect_analyzer_flux;
#[path = "inspect/analyzer/loki.rs"]
mod inspect_analyzer_loki;
#[path = "inspect/analyzer/prometheus.rs"]
mod inspect_analyzer_prometheus;
#[path = "inspect/analyzer/search.rs"]
mod inspect_analyzer_search;
#[path = "inspect/analyzer/sql.rs"]
mod inspect_analyzer_sql;
mod inspect_dependency_render;
mod inspect_family;
mod inspect_governance;
mod inspect_live;
mod inspect_live_tui;
mod inspect_query;
mod inspect_render;
#[path = "inspect_report_model.rs"]
mod inspect_report;
mod inspect_summary;
mod inspect_workbench;
#[cfg(feature = "tui")]
#[allow(unused_imports)]
pub(crate) use inspect_workbench::state as inspect_workbench_state;
#[cfg(feature = "tui")]
pub(crate) use inspect_workbench::support as inspect_workbench_support;
mod list;
mod live;
mod live_project_status;
mod models;
mod plan;
mod plan_types;
mod project_status;
mod raw_to_prompt;
mod review_source;
mod run_inspect;
mod run_list;
mod serve;
mod source_loader;
mod topology;
mod topology_tui;
mod validate;
mod vars;

#[cfg(test)]
#[allow(unused_imports)]
#[cfg(feature = "tui")]
pub(crate) use browse::{browse_edit_dialog, browse_history_dialog, browse_state};
#[cfg(feature = "tui")]
pub(crate) use browse::{browse_support, browse_terminal};
pub(crate) use facade_exports::crate_exports::*;
pub use facade_exports::pub_exports::*;
#[allow(unused_imports)]
pub(crate) use import::{
    compare as import_compare, lookup as import_lookup, render as import_render,
    target as import_target, validation as import_validation,
};

#[cfg(any(test, not(feature = "tui")))]
pub(crate) fn tui_not_built<T>(action: &str) -> Result<T> {
    Err(crate::common::tui_feature_required(&format!(
        "Dashboard {action}"
    )))
}

#[cfg(test)]
mod tui_feature_fallback_tests {
    use crate::common::GrafanaCliError;

    #[test]
    fn tui_not_built_returns_shared_tui_feature_error() {
        let error = super::tui_not_built::<()>("browse").unwrap_err();

        assert!(matches!(error, GrafanaCliError::Tui(_)));
        assert_eq!(
            error.to_string(),
            "Dashboard browse requires the `tui` feature."
        );
    }
}

// Shared dashboard defaults and export filenames used across export/import/live flows.
pub use crate::connection::DEFAULT_TIMEOUT;
pub use crate::connection::DEFAULT_URL;
pub const DEFAULT_PAGE_SIZE: usize = 500;
pub const DEFAULT_EXPORT_DIR: &str = "dashboards";
pub const RAW_EXPORT_SUBDIR: &str = "raw";
pub const PROMPT_EXPORT_SUBDIR: &str = "prompt";
pub const PROVISIONING_EXPORT_SUBDIR: &str = "provisioning";
pub const CLASSIC_EXPORT_SUBDIR: &str = "classic";
pub const RESOURCE_V1_EXPORT_SUBDIR: &str = "resource-v1";
pub const RESOURCE_V2_EXPORT_SUBDIR: &str = "resource-v2";
pub const RESOURCE_OBJECTS_SUBDIR: &str = "objects";
pub const DEFAULT_IMPORT_MESSAGE: &str = "Imported by grafana-utils";
pub const DEFAULT_DASHBOARD_TITLE: &str = "dashboard";
pub const DEFAULT_FOLDER_TITLE: &str = "General";
pub const DEFAULT_FOLDER_UID: &str = "general";
pub use crate::connection::DEFAULT_ORG_ID;
pub const DEFAULT_ORG_NAME: &str = "Main Org.";
pub const DEFAULT_UNKNOWN_UID: &str = "unknown";
pub const EXPORT_METADATA_FILENAME: &str = "export-metadata.json";
pub const TOOL_SCHEMA_VERSION: i64 = 1;
pub const ROOT_INDEX_KIND: &str = "grafana-utils-dashboard-export-index";
pub const FOLDER_INVENTORY_FILENAME: &str = "folders.json";
pub const DATASOURCE_INVENTORY_FILENAME: &str = "datasources.json";
pub const DASHBOARD_PERMISSION_BUNDLE_FILENAME: &str = "permissions.json";
const BUILTIN_DATASOURCE_TYPES: &[&str] = &["__expr__", "grafana"];
const BUILTIN_DATASOURCE_NAMES: &[&str] = &[
    "-- Dashboard --",
    "-- Grafana --",
    "-- Mixed --",
    "grafana",
    "expr",
    "__expr__",
];

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) enum FolderInventoryStatusKind {
    Missing,
    Matches,
    Mismatch,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct FolderInventoryStatus {
    pub uid: String,
    pub expected_title: String,
    pub expected_parent_uid: Option<String>,
    pub expected_path: String,
    pub actual_title: Option<String>,
    pub actual_parent_uid: Option<String>,
    pub actual_path: Option<String>,
    pub kind: FolderInventoryStatusKind,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DashboardWebRunOutput {
    pub document: Value,
    pub text_lines: Vec<String>,
}

/// Run the dashboard CLI with an already configured client.
/// Thin wrapper that keeps the public module surface stable while the runtime lives in `command_runner`.
pub fn run_dashboard_cli_with_client(
    client: &JsonHttpClient,
    args: DashboardCliArgs,
) -> Result<()> {
    command_runner::run_dashboard_cli_with_client(client, args)
}

/// Run the dashboard CLI after normalizing args and creating clients as needed.
/// Thin wrapper that exposes the dashboard runtime boundary from the module root.
pub fn run_dashboard_cli(args: DashboardCliArgs) -> Result<()> {
    command_runner::run_dashboard_cli(args)
}

#[cfg(test)]
#[path = "authoring/rust_tests.rs"]
mod authoring_rust_tests;
#[cfg(test)]
#[path = "dashboard_artifact_workflow_rust_tests.rs"]
mod dashboard_artifact_workflow_rust_tests;
#[cfg(test)]
#[path = "dashboard_cli_rust_tests.rs"]
mod dashboard_cli_rust_tests;
#[cfg(test)]
#[path = "dashboard_resource_v2_import_rust_tests.rs"]
mod dashboard_resource_v2_import_rust_tests;
#[cfg(test)]
#[path = "rust_tests.rs"]
mod dashboard_rust_tests;
#[cfg(test)]
#[path = "history_cli_rust_tests.rs"]
mod history_cli_rust_tests;
#[cfg(test)]
#[path = "import_interactive_resource_v2_rust_tests.rs"]
mod import_interactive_resource_v2_rust_tests;
#[cfg(test)]
#[path = "import_rust_tests.rs"]
mod import_rust_tests;
#[cfg(test)]
#[path = "inspect_export_rust_tests.rs"]
mod inspect_export_rust_tests;
#[cfg(test)]
#[path = "inspect_governance_document_rust_tests.rs"]
mod inspect_governance_document_rust_tests;
#[cfg(test)]
#[path = "inspect_governance_rust_tests.rs"]
mod inspect_governance_rust_tests;
#[cfg(test)]
#[path = "inspect_live_rust_tests.rs"]
mod inspect_live_rust_tests;
#[cfg(test)]
#[path = "inspect_vars_rust_tests.rs"]
mod inspect_vars_rust_tests;
#[cfg(test)]
#[path = "raw_to_prompt/rust_tests.rs"]
mod raw_to_prompt_rust_tests;
#[cfg(test)]
mod test_support;
#[cfg(test)]
#[path = "topology_impact_document_rust_tests.rs"]
mod topology_impact_document_rust_tests;
#[cfg(all(test, feature = "tui"))]
#[path = "topology_impact_rust_tests.rs"]
mod topology_impact_rust_tests;
