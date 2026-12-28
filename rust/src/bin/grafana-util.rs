//! Unified Rust CLI binary entrypoint.
//!
//! Flow:
//! - Parse raw argv for the special `--help-full` pre-check path.
//! - Fall back to normal unified CLI parse and dispatch.
//! - Distinguish a completed dashboard diff from a failed comparison.
use grafana_utils_rust::cli::{
    maybe_render_unified_help_from_os_args, parse_cli_from, run_cli, DashboardRootCommand,
    UnifiedCommand,
};
use grafana_utils_rust::common::GrafanaCliError;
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
    let dashboard_diff = matches!(
        &cli.command,
        UnifiedCommand::Dashboard {
            command: DashboardRootCommand::Diff { .. }
        }
    );
    if let Err(error) = run_cli(cli) {
        eprintln!("{error}");
        let code = match error {
            GrafanaCliError::DashboardDifferences(_) => 1,
            _ if dashboard_diff => 2,
            _ => 1,
        };
        std::process::exit(code);
    }
}
