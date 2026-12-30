//! CLI definitions for Dashboard command surface and option compatibility behavior.

use clap::ValueEnum;

pub use crate::connection::CommonCliArgs;

pub use crate::tabular_output::SimpleOutputFormat;

/// Output selectors for dashboard raw-to-prompt migration summaries.
#[derive(Debug, Clone, Copy, ValueEnum, PartialEq, Eq)]
pub enum RawToPromptOutputFormat {
    Text,
    Table,
    Json,
    Yaml,
}

/// Output selectors for dashboard dry-run style commands.
#[derive(Debug, Clone, Copy, ValueEnum, PartialEq, Eq)]
pub enum DryRunOutputFormat {
    Text,
    Table,
    Json,
}

/// Log renderers for dashboard raw-to-prompt migration events.
#[derive(Debug, Clone, Copy, ValueEnum, PartialEq, Eq)]
pub enum RawToPromptLogFormat {
    Text,
    Json,
}

/// Datasource resolution modes for dashboard raw-to-prompt migration.
#[derive(Debug, Clone, Copy, ValueEnum, PartialEq, Eq)]
pub enum RawToPromptResolution {
    #[value(alias = "infer")]
    InferFamily,
    Exact,
    Strict,
}

/// Output selectors for dashboard policy reports.
#[derive(Debug, Clone, Copy, ValueEnum, PartialEq, Eq)]
pub enum GovernanceGateOutputFormat {
    Text,
    Json,
}

/// Sources for dashboard governance policy input.
#[derive(Debug, Clone, Copy, ValueEnum, PartialEq, Eq)]
pub enum GovernancePolicySource {
    File,
    Builtin,
}

/// Output selectors for dashboard dependency rendering.
#[derive(Debug, Clone, Copy, ValueEnum, PartialEq, Eq)]
pub enum TopologyOutputFormat {
    Text,
    Json,
    Mermaid,
    Dot,
}

/// Output selectors for dashboard impact reports.
#[derive(Debug, Clone, Copy, ValueEnum, PartialEq, Eq)]
pub enum ImpactOutputFormat {
    Text,
    Json,
}

/// Output selectors for dashboard history list/restore views.
#[derive(Debug, Clone, Copy, ValueEnum, PartialEq, Eq)]
pub enum HistoryOutputFormat {
    Text,
    Table,
    Json,
    Yaml,
}

/// Output selectors for dashboard validation reports.
#[derive(Debug, Clone, Copy, ValueEnum, PartialEq, Eq)]
pub enum ValidationOutputFormat {
    Text,
    Json,
}
