use clap::CommandFactory;

use super::contextual::{
    configure_help_command, ensure_trailing_blank_line, normalized_help_args,
    render_contextual_help_from_args,
};
use super::flat::render_unified_help_flat_text;
use super::grouped::render_short_help_text;
use super::grouped_specs::{find_grouped_help_entrypoint, UNIFIED_ROOT_HELP_SPEC};
use super::schema::{
    render_dashboard_history_schema_help, render_diff_schema_help, render_status_schema_help,
    render_workspace_schema_help,
};
use crate::cli::help_examples::{
    colorize_dashboard_subcommand_help, colorize_help_examples, ACCESS_HELP_FULL_TEXT,
    ALERT_HELP_FULL_TEXT, DATASOURCE_HELP_FULL_TEXT, SYNC_HELP_FULL_TEXT, UNIFIED_HELP_FULL_TEXT,
};
use crate::cli::CliArgs;
use crate::dashboard::{
    maybe_render_dashboard_help_full_from_os_args,
    maybe_render_dashboard_subcommand_help_from_os_args,
};

pub(crate) const UNIFIED_DATASOURCE_HELP_TEXT: &str = "Examples:\n\n  grafana-util datasource browse --url http://localhost:3000 --token \"$GRAFANA_API_TOKEN\"\n  grafana-util datasource list --input-dir ./datasources --json\n  grafana-util datasource list --url http://localhost:3000 --basic-user admin --prompt-password --all-orgs --json\n  grafana-util datasource plan --url http://localhost:3000 --token \"$GRAFANA_API_TOKEN\" --input-dir ./datasources --output-format table\n  grafana-util datasource import --url http://localhost:3000 --token \"$GRAFANA_API_TOKEN\" --input-dir ./datasources --dry-run --json";
pub(crate) const UNIFIED_SYNC_HELP_TEXT: &str = "Examples:\n\n  grafana-util workspace import-resource region.json --profile lab\n  grafana-util workspace preview ./grafana-oac-repo --fetch-live --profile lab --save-plan plan.json\n  grafana-util workspace apply --live plan.json --profile lab";
pub(crate) const UNIFIED_ALERT_HELP_TEXT: &str = "Examples:

  grafana-util alert export --url http://localhost:3000 --token \"$GRAFANA_API_TOKEN\" --output-dir ./alerts --overwrite
  grafana-util alert import ./alerts/raw --profile dev --overwrite --dry-run --output-format json
  grafana-util alert list-rules --url http://localhost:3000 --token \"$GRAFANA_API_TOKEN\" --json

Preview recovery on the original target:
  grafana-util alert restore ./before --profile dev";
pub(crate) const UNIFIED_ACCESS_HELP_TEXT: &str = "Examples:\n\n  grafana-util access user list --url http://localhost:3000 --token \"$GRAFANA_API_TOKEN\" --json\n  grafana-util access user list --input-dir ./access-users --json\n  grafana-util access team import --url http://localhost:3000 --basic-user admin --prompt-password --input-dir ./access-teams --overwrite\n  grafana-util access service-account token add --url http://localhost:3000 --token \"$GRAFANA_API_TOKEN\" --name deploy-bot --token-name nightly";

fn render_long_help_with_color_choice(command: &mut clap::Command, colorize: bool) -> String {
    configure_help_command(command, colorize);
    let rendered = command.render_long_help();
    if colorize {
        rendered.ansi().to_string()
    } else {
        rendered.to_string()
    }
}

fn render_domain_help_full_text(
    domain: &str,
    extended_examples: &str,
    colorize: bool,
) -> Option<String> {
    let args = ["grafana-util", domain, "--help"].map(String::from);
    let mut help = render_contextual_help_from_args(&args, colorize)?;
    if colorize {
        help.push_str(&colorize_help_examples(extended_examples));
    } else {
        help.push_str(extended_examples);
    }
    Some(ensure_trailing_blank_line(help))
}

fn render_grouped_entrypoint(path: &[String], colorize: bool) -> Option<String> {
    find_grouped_help_entrypoint(path).map(|entrypoint| {
        ensure_trailing_blank_line(render_short_help_text(entrypoint.spec, colorize))
    })
}

fn render_unified_subcommand_help(path: &[String], colorize: bool) -> Option<String> {
    let mut command = CliArgs::command();
    let mut current = &mut command;
    for segment in path {
        current = current.find_subcommand_mut(segment)?;
    }
    let help = render_long_help_with_color_choice(current, colorize);
    let usage_prefix = format!("Usage: {}", path.last()?);
    let help = help.replacen(
        &usage_prefix,
        &format!("Usage: grafana-util {}", path.join(" ")),
        1,
    );
    if !colorize {
        return Some(ensure_trailing_blank_line(help));
    }
    let help = if path.iter().any(|segment| segment == "dashboard") {
        colorize_dashboard_subcommand_help(&help)
    } else {
        colorize_help_examples(&help)
    };
    Some(ensure_trailing_blank_line(help))
}

pub fn render_unified_help_text(colorize: bool) -> String {
    ensure_trailing_blank_line(render_short_help_text(&UNIFIED_ROOT_HELP_SPEC, colorize))
}

pub fn render_unified_help_full_text(colorize: bool) -> String {
    let mut help = render_unified_help_text(colorize);
    if colorize {
        help.push_str(&colorize_help_examples(UNIFIED_HELP_FULL_TEXT));
    } else {
        help.push_str(UNIFIED_HELP_FULL_TEXT);
    }
    ensure_trailing_blank_line(help)
}

pub fn render_unified_version_text() -> String {
    crate::common::TOOL_VERSION_TEXT.to_string()
}

fn should_render_path_help_before_root_match(path: &[String]) -> bool {
    if path
        .iter()
        .map(String::as_str)
        .eq(["dashboard", "history", "restore"])
    {
        return false;
    }
    if find_grouped_help_entrypoint(path).is_some() {
        return false;
    }
    match path.first().map(String::as_str) {
        None => false,
        Some("dashboard" | "db") if path.len() <= 2 => {
            matches!(
                path.get(1).map(String::as_str),
                Some("convert" | "history" | "restore")
            )
        }
        Some(_) => true,
    }
}

fn command_path_before_help_args(args: &[String]) -> Option<Vec<String>> {
    let help_index = args
        .iter()
        .position(|value| value == "--help" || value == "-h")?;
    Some(
        args.get(1..help_index)
            .unwrap_or(&[])
            .iter()
            .take_while(|value| !value.starts_with('-'))
            .cloned()
            .collect(),
    )
}

fn schema_for_path(path: &[String]) -> Option<String> {
    let segment = |index: usize| {
        path.get(index)
            .map(String::as_str)
            .filter(|s| !s.starts_with('-'))
    };
    match (segment(0)?, segment(1)) {
        ("workspace", Some("ci")) => render_workspace_schema_help(segment(2)),
        ("workspace", target) => render_workspace_schema_help(target),
        ("dashboard", Some("history")) => render_dashboard_history_schema_help(segment(2)),
        (domain, Some("diff")) => render_diff_schema_help(domain),
        ("status", target) => render_status_schema_help(target),
        _ => None,
    }
}

fn with_schema_hint(mut help: String, path: &[String]) -> String {
    if !help.contains("--help-schema") && schema_for_path(path).is_some() {
        help.push_str(&format!(
            "Schema guide:\n  grafana-util {} --help-schema\n\n",
            path.join(" ")
        ));
    }
    help
}

pub fn maybe_render_unified_help_from_os_args<I, T>(iter: I, colorize: bool) -> Option<String>
where
    I: IntoIterator<Item = T>,
    T: Into<std::ffi::OsString> + Clone,
{
    let (args, colorize) = normalized_help_args(iter, colorize);
    if args.iter().any(|value| value == "--help-schema") {
        return schema_for_path(args.get(1..)?);
    }
    if let Some(path) = command_path_before_help_args(&args) {
        if should_render_path_help_before_root_match(&path) {
            if let Some(help) = render_contextual_help_from_args(&args, colorize)
                .or_else(|| render_unified_subcommand_help(&path, colorize))
            {
                return Some(with_schema_hint(help, &path));
            }
        }
        if let Some(help) =
            maybe_render_dashboard_subcommand_help_from_os_args(args.clone(), colorize)
        {
            return Some(with_schema_hint(help, &path));
        }
    }
    if args.iter().any(|value| value == "--help-full") {
        if let [_, domain, action, flag] = args.as_slice() {
            if flag == "--help-full" && super::contextual::has_daily_help(domain, action) {
                return render_contextual_help_from_args(&args, colorize)
                    .map(|help| with_schema_hint(help, &args[1..3]));
            }
        }
        if let Some(help) = maybe_render_dashboard_help_full_from_os_args(args.clone()) {
            return Some(help);
        }
    }
    match args.as_slice() {
        [_binary] => Some(render_unified_help_text(colorize)),
        [_binary, flag] if flag == "--help" || flag == "-h" => {
            Some(render_unified_help_text(colorize))
        }
        [_binary, flag] if flag == "--help-flat" => Some(render_unified_help_flat_text(colorize)),
        [_binary, flag] if flag == "--help-full" => Some(render_unified_help_full_text(colorize)),
        [_binary, command, flag] if command == "dashboard" && flag == "--help-full" => {
            maybe_render_dashboard_help_full_from_os_args(args.clone())
        }
        [_binary, command, flag] if flag == "--help-full" => {
            let examples = match command.as_str() {
                "alert" => ALERT_HELP_FULL_TEXT,
                "datasource" => DATASOURCE_HELP_FULL_TEXT,
                "access" => ACCESS_HELP_FULL_TEXT,
                "workspace" => SYNC_HELP_FULL_TEXT,
                _ => return None,
            };
            render_domain_help_full_text(command, examples, colorize)
        }
        [_binary, ..] => {
            let path = args[1..]
                .iter()
                .take_while(|value| !value.starts_with('-'))
                .cloned()
                .collect::<Vec<_>>();
            if path.is_empty() {
                return None;
            }
            render_grouped_entrypoint(&path, colorize)
        }
        _ => None,
    }
}
