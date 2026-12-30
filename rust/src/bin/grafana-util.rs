//! Unified Rust CLI binary entrypoint.
//!
//! Flow:
//! - Parse raw argv for the special `--help-full` pre-check path.
//! - Fall back to normal unified CLI parse and dispatch.
//! - Distinguish completed comparisons with differences from failed comparisons.
use grafana_utils_rust::alert::AlertGroupCommand;
use grafana_utils_rust::cli::{
    maybe_render_unified_help_from_os_args, parse_cli_from, run_cli, DashboardRootCommand,
    UnifiedCommand,
};
use grafana_utils_rust::common::GrafanaCliError;
use grafana_utils_rust::datasource::DatasourceGroupCommand;
use std::io::IsTerminal;

/// Binary entrypoint for the Rust unified CLI.
///
/// Resolution order:
/// 1) unified pre-flight help hooks (including dashboard extensions)
/// 2) normal parse + dispatch via `run_cli`
fn main() {
    let args = std::env::args_os().collect::<Vec<_>>();

    // Fast path: render expanded unified help without entering the heavy dispatch path
    // when users request docs-oriented flags like `--help-full`.
    if let Some(help_text) =
        maybe_render_unified_help_from_os_args(args.clone(), std::io::stdout().is_terminal())
    {
        print!("{help_text}");
        return;
    }

    // Normal execution: parse once, then dispatch through the shared runner.
    let cli = parse_cli_from(args);
    let resource_diff = matches!(
        &cli.command,
        UnifiedCommand::Dashboard {
            command: DashboardRootCommand::Diff { .. }
        } | UnifiedCommand::Alert {
            command: AlertGroupCommand::Diff(_),
            ..
        } | UnifiedCommand::Datasource {
            command: DatasourceGroupCommand::Diff(_),
            ..
        }
    );
    if let Err(error) = run_cli(cli) {
        eprintln!("{error}");
        let code = match error {
            GrafanaCliError::DashboardDifferences(_)
            | GrafanaCliError::AlertDifferences { .. }
            | GrafanaCliError::DatasourceDifferences { .. } => 1,
            _ if resource_diff => 2,
            _ => 1,
        };
        std::process::exit(code);
    }
}
