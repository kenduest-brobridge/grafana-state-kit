//! Read-only status queries and a separate reviewed workspace import.
//!
//! This surface intentionally stays narrower than the higher-level workflow
//! namespaces. It exists so operators can inspect a few live Grafana resource
//! kinds before richer domain-specific flows exist.

mod catalog;
mod cli_defs;
mod import;
mod render;
mod runtime;
mod snapshot;

#[path = "help.rs"]
mod resource_help;

pub use cli_defs::{
    ResourceApiMode, ResourceCliArgs, ResourceCommand, ResourceDescribeArgs, ResourceGetArgs,
    ResourceKind, ResourceKindsArgs, ResourceListArgs, ResourceOutputFormat,
};
pub(crate) use import::run_import;
pub use import::ResourceImportArgs;
pub use runtime::run_resource_cli;
