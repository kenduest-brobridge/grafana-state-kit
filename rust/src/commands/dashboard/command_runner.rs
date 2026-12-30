//! Dashboard CLI execution and orchestration.
mod auth;

use crate::common::{message, print_supported_columns, set_json_color_choice, Result};
use crate::http::JsonHttpClient;
use serde_json::Value;

use super::browse;
use super::command_artifacts;
use super::delete;
use super::edit_live::run_dashboard_edit_live;
use super::export;
use super::history::{
    export_dashboard_history_with_request, run_dashboard_history_diff, run_dashboard_history_list,
    run_dashboard_history_restore,
};
use super::import;
use super::inspect;
use super::inspect_live;
use super::inspect_report::SUPPORTED_REPORT_COLUMN_IDS;
use super::list;
use super::plan::dashboard_plan_column_ids;
pub use super::run_inspect::{
    execute_dashboard_inspect_export, execute_dashboard_inspect_live,
    execute_dashboard_inspect_vars,
};
pub use super::run_list::execute_dashboard_list;
use super::serve::run_dashboard_serve;
use super::topology::{run_dashboard_impact, run_dashboard_topology};
use super::validate::run_dashboard_validate_export;
use super::vars::inspect_dashboard_variables;
#[allow(unused_imports)]
use super::{
    build_dashboard_review, build_http_client, render_summary_export_help_full,
    render_summary_live_help_full, DashboardCliArgs, DashboardCommand, DashboardHistorySubcommand,
    DashboardResourceFormat, ExportArgs, InspectExportArgs, InspectLiveArgs, ReviewArgs,
    SimpleOutputFormat, SummaryArgs,
};
use auth::materialize_dashboard_command_auth;

const DASHBOARD_LIST_OUTPUT_COLUMNS: &[&str] = &[
    "uid",
    "name",
    "folder",
    "folder_uid",
    "path",
    "org",
    "org_id",
    "sources",
    "source_uids",
    "ownership",
];

const DASHBOARD_IMPORT_OUTPUT_COLUMNS: &[&str] = &[
    "uid",
    "destination",
    "action",
    "folder_path",
    "source_folder_path",
    "destination_folder_path",
    "reason",
    "file",
    "api_version",
    "namespace",
    "name",
    "source_path",
    "folder",
    "ownership",
    "blocker",
    "changed_fields",
];

fn print_supported_dashboard_report_columns() {
    print_supported_columns(SUPPORTED_REPORT_COLUMN_IDS);
}

fn validate_dashboard_export_variants(args: &ExportArgs) -> Result<()> {
    let no_classic_variants = args.without_dashboard_raw
        && args.without_dashboard_prompt
        && args.without_dashboard_provisioning;
    if no_classic_variants && args.resource_format == DashboardResourceFormat::None {
        return Err(message(
            "At least one export variant must stay enabled. Remove --without-raw, --without-prompt, or --without-provisioning, or set --resource-format.",
        ));
    }
    if no_classic_variants && args.resource_namespace.is_none() {
        return Err(message(
            "Resource-only export requires --resource-namespace so it can use App Platform APIs without resolving the current Grafana org.",
        ));
    }
    if no_classic_variants && args.all_orgs {
        return Err(message(
            "Resource-only export does not support --all-orgs because each App Platform namespace must be selected explicitly.",
        ));
    }
    Ok(())
}

fn summary_args_to_export_args(args: SummaryArgs) -> Result<InspectExportArgs> {
    let input_dir = args
        .input_dir
        .ok_or_else(|| message("dashboard summary local mode requires --input-dir."))?;
    Ok(InspectExportArgs {
        input_dir,
        input_type: args.input_type,
        input_format: args.input_format,
        text: args.text,
        table: args.table,
        csv: args.csv,
        json: args.json,
        yaml: args.yaml,
        output_format: args.output_format,
        report_columns: args.report_columns,
        list_columns: args.list_columns,
        report_filter_datasource: args.report_filter_datasource,
        report_filter_panel_id: args.report_filter_panel_id,
        help_full: args.help_full,
        no_header: args.no_header,
        output_file: args.output_file,
        also_stdout: args.also_stdout,
        interactive: args.interactive,
    })
}

fn summary_args_to_live_args(args: SummaryArgs) -> InspectLiveArgs {
    InspectLiveArgs {
        common: args.common,
        page_size: args.page_size,
        concurrency: args.concurrency,
        org_id: args.org_id,
        all_orgs: args.all_orgs,
        text: args.text,
        table: args.table,
        csv: args.csv,
        json: args.json,
        yaml: args.yaml,
        output_format: args.output_format,
        report_columns: args.report_columns,
        list_columns: args.list_columns,
        report_filter_datasource: args.report_filter_datasource,
        report_filter_panel_id: args.report_filter_panel_id,
        progress: args.progress,
        help_full: args.help_full,
        no_header: args.no_header,
        output_file: args.output_file,
        also_stdout: args.also_stdout,
        interactive: args.interactive,
    }
}

fn request_json_with_client(
    client: &JsonHttpClient,
    method: reqwest::Method,
    path: &str,
    params: &[(String, String)],
    payload: Option<&Value>,
) -> Result<Option<Value>> {
    client.request_json(method, path, params, payload)
}

fn run_dashboard_inspect_export_dispatch(
    inspect_args: InspectExportArgs,
    run: impl FnOnce(InspectExportArgs) -> Result<usize>,
) -> Result<()> {
    if inspect_args.list_columns {
        print_supported_dashboard_report_columns();
        return Ok(());
    }
    if inspect_args.help_full {
        print!("{}", render_summary_export_help_full());
        return Ok(());
    }
    run(inspect_args).map(|_| ())
}

fn run_dashboard_inspect_live_dispatch(
    inspect_args: InspectLiveArgs,
    run: impl FnOnce(InspectLiveArgs) -> Result<usize>,
) -> Result<()> {
    if inspect_args.list_columns {
        print_supported_dashboard_report_columns();
        return Ok(());
    }
    if inspect_args.help_full {
        print!("{}", render_summary_live_help_full());
        return Ok(());
    }
    run(inspect_args).map(|_| ())
}

fn run_dashboard_summary_dispatch(
    summary_args: SummaryArgs,
    run_export: impl FnOnce(InspectExportArgs) -> Result<usize>,
    run_live: impl FnOnce(InspectLiveArgs) -> Result<usize>,
) -> Result<()> {
    if summary_args.input_dir.is_some() {
        let inspect_args = summary_args_to_export_args(summary_args)?;
        run_dashboard_inspect_export_dispatch(inspect_args, run_export)
    } else {
        let inspect_args = summary_args_to_live_args(summary_args);
        run_dashboard_inspect_live_dispatch(inspect_args, run_live)
    }
}

pub(crate) fn review_dashboard_file(args: &ReviewArgs) -> Result<()> {
    let review = build_dashboard_review(&args.input)?;
    let output_format = args.output_format.unwrap_or({
        if args.json {
            SimpleOutputFormat::Json
        } else if args.table {
            SimpleOutputFormat::Table
        } else if args.csv {
            SimpleOutputFormat::Csv
        } else if args.yaml {
            SimpleOutputFormat::Yaml
        } else {
            SimpleOutputFormat::Text
        }
    });
    match output_format {
        SimpleOutputFormat::Text => {
            println!(
                "{}",
                super::render_dashboard_review_text(&review).join("\n")
            );
        }
        SimpleOutputFormat::Table => {
            for line in super::render_dashboard_review_table(&review) {
                println!("{line}");
            }
        }
        SimpleOutputFormat::Csv => {
            for line in super::render_dashboard_review_csv(&review) {
                println!("{line}");
            }
        }
        SimpleOutputFormat::Json => {
            print!("{}", super::render_dashboard_review_json(&review)?);
        }
        SimpleOutputFormat::Yaml => {
            print!("{}", super::render_dashboard_review_yaml(&review)?);
        }
    }
    Ok(())
}

/// Run the dashboard CLI with an already configured client.
/// This is the narrow execution path for callers that already resolved auth/client setup.
pub fn run_dashboard_cli_with_client(
    client: &JsonHttpClient,
    args: DashboardCliArgs,
) -> Result<()> {
    match super::normalize_dashboard_cli_args(args).command {
        DashboardCommand::Browse(browse_args) => {
            let _ = browse::browse_dashboards_with_client(client, &browse_args)?;
            Ok(())
        }
        DashboardCommand::List(list_args) => {
            if list_args.list_columns {
                print_supported_columns(DASHBOARD_LIST_OUTPUT_COLUMNS);
                return Ok(());
            }
            let _ = list::list_dashboards_with_client(client, &list_args)?;
            Ok(())
        }
        DashboardCommand::Export(export_args) => {
            let mut export_args = export_args;
            let artifact_run =
                command_artifacts::prepare_dashboard_export_artifact_run(&mut export_args)?;
            let _ = export::export_dashboards_with_client(client, &export_args)?;
            if let Some(resolved) = artifact_run {
                command_artifacts::record_dashboard_latest_run(&resolved)?;
            }
            Ok(())
        }
        DashboardCommand::Get(get_args) => {
            super::get_live_dashboard_to_file_with_client(client, &get_args)
        }
        DashboardCommand::CloneLive(clone_args) => {
            super::clone_live_dashboard_to_file_with_client(client, &clone_args)
        }
        DashboardCommand::CloneFolder(clone_folder_args) => {
            let report = super::run_clone_folder_with_client(client, &clone_folder_args)?;
            for line in super::render_clone_folder_report(&report, &clone_folder_args)? {
                println!("{line}");
            }
            Ok(())
        }
        DashboardCommand::Serve(serve_args) => run_dashboard_serve(&serve_args),
        DashboardCommand::EditLive(edit_live_args) => {
            run_dashboard_edit_live(Some(client), &edit_live_args)
        }
        DashboardCommand::Import(mut import_args) => {
            import::validate_import_common_args(&import_args)?;
            if import_args.list_columns {
                print_supported_columns(DASHBOARD_IMPORT_OUTPUT_COLUMNS);
                return Ok(());
            }
            import::select_destination(&mut import_args)?;
            let _ = import::import_dashboards_with_client(client, &import_args)?;
            Ok(())
        }
        DashboardCommand::Plan(plan_args) => {
            if plan_args.list_columns {
                print_supported_columns(dashboard_plan_column_ids());
                return Ok(());
            }
            super::run_dashboard_plan(&plan_args).map(|_| ())
        }
        DashboardCommand::PatchFile(patch_args) => super::patch_dashboard_file(&patch_args),
        DashboardCommand::Review(review_args) => review_dashboard_file(&review_args),
        DashboardCommand::Publish(publish_args) => {
            super::publish_dashboard_with_client(client, &publish_args)
        }
        DashboardCommand::Summary(summary_args) => run_dashboard_summary_dispatch(
            summary_args,
            |inspect_args| inspect::analyze_export_dir(&inspect_args),
            |inspect_args| inspect_live::inspect_live_dashboards_with_client(client, &inspect_args),
        ),
        DashboardCommand::Delete(delete_args) => {
            let _ = delete::delete_dashboards_with_client(client, &delete_args)?;
            Ok(())
        }
        DashboardCommand::Diff(diff_args) => {
            let differences = super::diff_dashboards_with_client(client, &diff_args)?;
            if differences > 0 {
                return Err(crate::common::GrafanaCliError::DashboardDifferences(
                    differences,
                ));
            }
            Ok(())
        }
        DashboardCommand::InspectExport(inspect_args) => {
            run_dashboard_inspect_export_dispatch(inspect_args, |inspect_args| {
                inspect::analyze_export_dir(&inspect_args)
            })
        }
        DashboardCommand::InspectLive(inspect_args) => {
            run_dashboard_inspect_live_dispatch(inspect_args, |inspect_args| {
                inspect_live::inspect_live_dashboards_with_client(client, &inspect_args)
            })
        }
        DashboardCommand::InspectVars(inspect_vars_args) => {
            inspect_dashboard_variables(&inspect_vars_args)
        }
        DashboardCommand::GovernanceGate(governance_gate_args) => {
            super::governance_gate::run_dashboard_governance_gate(&governance_gate_args)
        }
        DashboardCommand::Topology(topology_args) => run_dashboard_topology(&topology_args),
        DashboardCommand::Impact(impact_args) => run_dashboard_impact(&impact_args),
        DashboardCommand::History(history_args) => match history_args.command {
            DashboardHistorySubcommand::List(list_args) => run_dashboard_history_list(
                |method, path, params, payload| {
                    request_json_with_client(client, method, path, params, payload)
                },
                &list_args,
            ),
            DashboardHistorySubcommand::Diff(diff_args) => run_dashboard_history_diff(
                |method, path, params, payload| {
                    request_json_with_client(client, method, path, params, payload)
                },
                &diff_args,
            )
            .map(|_| ()),
            DashboardHistorySubcommand::Restore(restore_args) => run_dashboard_history_restore(
                |method, path, params, payload| {
                    request_json_with_client(client, method, path, params, payload)
                },
                &restore_args,
            ),
            DashboardHistorySubcommand::Export(export_args) => {
                export_dashboard_history_with_request(
                    |method, path, params, payload| {
                        request_json_with_client(client, method, path, params, payload)
                    },
                    &export_args,
                )
            }
        },
        DashboardCommand::ValidateExport(validate_args) => {
            run_dashboard_validate_export(&validate_args)
        }
    }
}

/// Run the dashboard CLI after normalizing args and creating clients as needed.
/// This is the top-level dashboard runtime boundary for the Rust CLI surface.
pub fn run_dashboard_cli(args: DashboardCliArgs) -> Result<()> {
    set_json_color_choice(args.color);
    let mut args = super::normalize_dashboard_cli_args(args);
    if let DashboardCommand::Import(import_args) = &args.command {
        import::validate_import_common_args(import_args)?;
    }
    command_artifacts::materialize_dashboard_artifact_args(&mut args)?;
    match &args.command {
        DashboardCommand::List(list_args) if list_args.list_columns => {
            print_supported_columns(DASHBOARD_LIST_OUTPUT_COLUMNS);
            return Ok(());
        }
        DashboardCommand::Import(import_args) if import_args.list_columns => {
            print_supported_columns(DASHBOARD_IMPORT_OUTPUT_COLUMNS);
            return Ok(());
        }
        DashboardCommand::Plan(plan_args) if plan_args.list_columns => {
            print_supported_columns(dashboard_plan_column_ids());
            return Ok(());
        }
        _ => {}
    }
    materialize_dashboard_command_auth(&mut args)?;
    match args.command {
        DashboardCommand::Browse(browse_args) => {
            let _ = browse::browse_dashboards_with_org_client(&browse_args)?;
            Ok(())
        }
        DashboardCommand::List(list_args) => {
            let _ = list::list_dashboards_with_org_clients(&list_args)?;
            Ok(())
        }
        DashboardCommand::Export(export_args) => {
            let mut export_args = export_args;
            validate_dashboard_export_variants(&export_args)?;
            let artifact_run =
                command_artifacts::prepare_dashboard_export_artifact_run(&mut export_args)?;
            let _ = export::export_dashboards_with_org_clients(&export_args)?;
            if let Some(resolved) = artifact_run {
                command_artifacts::record_dashboard_latest_run(&resolved)?;
            }
            Ok(())
        }
        DashboardCommand::Get(get_args) => {
            let client = build_http_client(&get_args.common)?;
            super::get_live_dashboard_to_file_with_client(&client, &get_args)
        }
        DashboardCommand::CloneLive(clone_args) => {
            let client = build_http_client(&clone_args.common)?;
            super::clone_live_dashboard_to_file_with_client(&client, &clone_args)
        }
        DashboardCommand::CloneFolder(clone_folder_args) => {
            let client = build_http_client(&clone_folder_args.common)?;
            let report = super::run_clone_folder_with_client(&client, &clone_folder_args)?;
            for line in super::render_clone_folder_report(&report, &clone_folder_args)? {
                println!("{line}");
            }
            Ok(())
        }
        DashboardCommand::Serve(serve_args) => run_dashboard_serve(&serve_args),
        DashboardCommand::EditLive(edit_live_args) => {
            let client = build_http_client(&edit_live_args.common)?;
            run_dashboard_edit_live(Some(&client), &edit_live_args)
        }
        DashboardCommand::Import(mut import_args) => {
            import::select_destination(&mut import_args)?;
            let _ = import::import_dashboards_with_org_clients(&import_args)?;
            Ok(())
        }
        DashboardCommand::Plan(plan_args) => super::run_dashboard_plan(&plan_args).map(|_| ()),
        DashboardCommand::PatchFile(patch_args) => super::patch_dashboard_file(&patch_args),
        DashboardCommand::Review(review_args) => review_dashboard_file(&review_args),
        DashboardCommand::Publish(publish_args) => {
            let client = build_http_client(&publish_args.common)?;
            super::publish_dashboard_with_client(&client, &publish_args)
        }
        DashboardCommand::Summary(summary_args) => run_dashboard_summary_dispatch(
            summary_args,
            |inspect_args| inspect::analyze_export_dir(&inspect_args),
            |inspect_args| {
                let client = build_http_client(&inspect_args.common)?;
                inspect_live::inspect_live_dashboards_with_client(&client, &inspect_args)
            },
        ),
        DashboardCommand::Delete(delete_args) => {
            let _ = delete::delete_dashboards_with_org_clients(&delete_args)?;
            Ok(())
        }
        DashboardCommand::Diff(diff_args) => {
            let client = build_http_client(&diff_args.common)?;
            let differences = super::diff_dashboards_with_client(&client, &diff_args)?;
            if differences > 0 {
                return Err(crate::common::GrafanaCliError::DashboardDifferences(
                    differences,
                ));
            }
            Ok(())
        }
        DashboardCommand::InspectExport(inspect_args) => {
            run_dashboard_inspect_export_dispatch(inspect_args, |inspect_args| {
                inspect::analyze_export_dir(&inspect_args)
            })
        }
        DashboardCommand::InspectLive(inspect_args) => {
            run_dashboard_inspect_live_dispatch(inspect_args, |inspect_args| {
                let client = build_http_client(&inspect_args.common)?;
                inspect_live::inspect_live_dashboards_with_client(&client, &inspect_args)
            })
        }
        DashboardCommand::InspectVars(inspect_vars_args) => {
            inspect_dashboard_variables(&inspect_vars_args)
        }
        DashboardCommand::GovernanceGate(governance_gate_args) => {
            super::governance_gate::run_dashboard_governance_gate(&governance_gate_args)
        }
        DashboardCommand::Topology(topology_args) => run_dashboard_topology(&topology_args),
        DashboardCommand::Impact(impact_args) => run_dashboard_impact(&impact_args),
        DashboardCommand::History(history_args) => match history_args.command {
            DashboardHistorySubcommand::List(list_args) => {
                if list_args.input.is_some() || list_args.input_dir.is_some() {
                    run_dashboard_history_list(
                        |_method, _path, _params, _payload| {
                            Err(message(
                                "dashboard history list local mode should not call Grafana",
                            ))
                        },
                        &list_args,
                    )
                } else {
                    let client = build_http_client(&list_args.common)?;
                    run_dashboard_history_list(
                        |method, path, params, payload| {
                            request_json_with_client(&client, method, path, params, payload)
                        },
                        &list_args,
                    )
                }
            }
            DashboardHistorySubcommand::Diff(diff_args) => {
                if diff_args.base_input.is_none() && diff_args.base_input_dir.is_none()
                    || diff_args.new_input.is_none() && diff_args.new_input_dir.is_none()
                {
                    let client = build_http_client(&diff_args.common)?;
                    run_dashboard_history_diff(
                        |method, path, params, payload| {
                            request_json_with_client(&client, method, path, params, payload)
                        },
                        &diff_args,
                    )
                    .map(|_| ())
                } else {
                    run_dashboard_history_diff(
                        |_method, _path, _params, _payload| {
                            Err(message(
                                "dashboard history diff local mode should not call Grafana",
                            ))
                        },
                        &diff_args,
                    )
                    .map(|_| ())
                }
            }
            DashboardHistorySubcommand::Restore(restore_args) => {
                let client = build_http_client(&restore_args.common)?;
                run_dashboard_history_restore(
                    |method, path, params, payload| {
                        request_json_with_client(&client, method, path, params, payload)
                    },
                    &restore_args,
                )
            }
            DashboardHistorySubcommand::Export(export_args) => {
                let client = build_http_client(&export_args.common)?;
                export_dashboard_history_with_request(
                    |method, path, params, payload| {
                        request_json_with_client(&client, method, path, params, payload)
                    },
                    &export_args,
                )
            }
        },
        DashboardCommand::ValidateExport(validate_args) => {
            run_dashboard_validate_export(&validate_args)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dashboard::{parse_cli_from, DashboardResourceFormat};

    #[test]
    fn resource_only_dashboard_export_is_valid_at_command_runner_boundary() {
        let args = parse_cli_from([
            "grafana-util",
            "export",
            "--without-raw",
            "--without-prompt",
            "--without-provisioning",
            "--resource-format",
            "v2",
            "--resource-namespace",
            "stacks-123",
        ]);
        let DashboardCommand::Export(export_args) = args.command else {
            panic!("expected dashboard export command");
        };

        assert_eq!(export_args.resource_format, DashboardResourceFormat::V2);
        validate_dashboard_export_variants(&export_args).unwrap();
    }

    #[test]
    fn resource_only_dashboard_export_requires_resource_namespace_at_command_runner_boundary() {
        let args = parse_cli_from([
            "grafana-util",
            "export",
            "--without-raw",
            "--without-prompt",
            "--without-provisioning",
            "--resource-format",
            "v2",
        ]);
        let DashboardCommand::Export(export_args) = args.command else {
            panic!("expected dashboard export command");
        };

        let error = validate_dashboard_export_variants(&export_args)
            .expect_err("resource-only export must require an explicit resource namespace");
        assert!(error.to_string().contains("--resource-namespace"));
    }

    #[test]
    fn resource_only_dashboard_export_rejects_all_orgs_at_command_runner_boundary() {
        let args = parse_cli_from([
            "grafana-util",
            "export",
            "--all-orgs",
            "--without-raw",
            "--without-prompt",
            "--without-provisioning",
            "--resource-format",
            "v2",
            "--resource-namespace",
            "stacks-123",
        ]);
        let DashboardCommand::Export(export_args) = args.command else {
            panic!("expected dashboard export command");
        };

        let error = validate_dashboard_export_variants(&export_args)
            .expect_err("resource-only export must not enumerate all orgs");
        assert!(error.to_string().contains("--all-orgs"));
    }
}
