//! Crate-private CLI dispatch spine.
//!
//! This module owns the decision-complete route from parsed unified CLI args
//! to final domain runner invocations.

use crate::access::{
    AccessCliArgs, AccessCommand, OrgCommand, ServiceAccountCommand, TeamCommand, UserCommand,
};
use crate::alert::{normalize_alert_group_command, AlertCliArgs, AlertGroupCommand};
use crate::cli::{
    CliArgs, CompletionArgs, ConfigCommand, DashboardConvertCommand, DashboardRootCommand,
    ExportAccessCommand, ExportCommand, StatusCommand, UnifiedCommand,
};
use crate::common::{set_json_color_choice, CliColorChoice, Result};
use crate::dashboard::{
    run_export_layout_repair, run_raw_to_prompt, DashboardCliArgs, DashboardCommand,
    ExportLayoutArgs, RawToPromptArgs,
};
use crate::overview::OverviewCliArgs;
use crate::profile_cli::ProfileCliArgs;
use crate::project_status_command::{ProjectStatusCliArgs, ProjectStatusSubcommand};
use crate::resource::ResourceCliArgs;
use crate::snapshot::SnapshotCommand;
use crate::sync::SyncGroupCommand;

// Routing target after CLI parse. Every normalized command is reduced to exactly
// one of these domain-specific invocations before handlers are executed.
#[derive(Debug)]
pub(crate) enum DomainInvocation {
    Version {
        json: bool,
        color: CliColorChoice,
    },
    Completion(CompletionArgs),
    Dashboard(DashboardCliArgs),
    Datasource {
        default_color: CliColorChoice,
        color: Option<CliColorChoice>,
        command: crate::datasource::DatasourceGroupCommand,
    },
    Alert {
        default_color: CliColorChoice,
        color: Option<CliColorChoice>,
        command: AlertCliArgs,
    },
    Access(AccessCliArgs),
    Workspace(SyncGroupCommand),
    Profile(ProfileCliArgs),
    Snapshot(SnapshotCommand),
    Overview(OverviewCliArgs),
    ProjectStatus(ProjectStatusCliArgs),
    Resource(ResourceCliArgs),
    RawToPrompt(RawToPromptArgs),
    ExportLayout(ExportLayoutArgs),
}

fn wrap_dashboard_root(command: DashboardRootCommand) -> DashboardCommand {
    // Dashboard has a legacy-shape entrypoint split.
    // Keep this adapter as the single place that normalizes root commands into the
    // internal dashboard command variants the domain runner expects.
    match command {
        DashboardRootCommand::Browse(inner) => DashboardCommand::Browse(inner),
        DashboardRootCommand::List(inner) => DashboardCommand::List(inner),
        DashboardRootCommand::Variables(inner) => DashboardCommand::InspectVars(inner),
        DashboardRootCommand::Get(inner) => DashboardCommand::Get(inner),
        DashboardRootCommand::History(inner) => DashboardCommand::History(inner),
        DashboardRootCommand::Clone(inner) => DashboardCommand::CloneLive(inner),
        DashboardRootCommand::CloneFolder(inner) => DashboardCommand::CloneFolder(inner),
        DashboardRootCommand::EditLive(inner) => DashboardCommand::EditLive(inner),
        DashboardRootCommand::Delete(inner) => DashboardCommand::Delete(inner),
        DashboardRootCommand::Export(inner) => DashboardCommand::Export(inner),
        DashboardRootCommand::Import { path, mut args } => {
            if let Some(path) = path {
                args.input_dir = path;
            }
            DashboardCommand::Import(args)
        }
        DashboardRootCommand::Restore(restore) => {
            let mut args = crate::dashboard::ImportArgs::for_source(restore.common, restore.path);
            args.update_existing_only = true;
            args.yes = restore.yes;
            args.dry_run = !restore.yes;
            args.table = args.dry_run
                && !restore.json
                && matches!(restore.output_format.as_deref(), None | Some("table"));
            args.json = restore.json || restore.output_format.as_deref() == Some("json");
            args.org_id = restore.org_id;
            args.use_export_org = restore.use_export_org;
            if restore.resource_namespace.is_some() {
                args.input_format = crate::dashboard::DashboardImportInputFormat::ResourceV2;
            }
            args.resource_namespace = restore.resource_namespace;
            args.if_match = restore.if_match;
            args.backup_dir = restore.backup_dir;
            DashboardCommand::Import(args)
        }
        DashboardRootCommand::Diff { path, mut args } => {
            if let Some(path) = path {
                args.input_dir = path;
            }
            DashboardCommand::Diff(args)
        }
        DashboardRootCommand::Plan(inner) => DashboardCommand::Plan(inner),
        DashboardRootCommand::Convert { .. } => {
            unreachable!("convert is handled before dashboard dispatch")
        }
        DashboardRootCommand::Review(inner) => DashboardCommand::Review(inner),
        DashboardRootCommand::Patch(inner) => DashboardCommand::PatchFile(inner),
        DashboardRootCommand::Serve(inner) => DashboardCommand::Serve(inner),
        DashboardRootCommand::Publish(inner) => DashboardCommand::Publish(inner),
        DashboardRootCommand::Summary(inner) => DashboardCommand::Summary(inner),
        DashboardRootCommand::Dependencies(inner) => DashboardCommand::Topology(inner),
        DashboardRootCommand::Impact(inner) => DashboardCommand::Impact(inner),
        DashboardRootCommand::Policy(inner) => DashboardCommand::GovernanceGate(inner),
    }
}

#[cfg(test)]
#[test]
fn dashboard_import_and_history_restore_require_explicit_writes() {
    use clap::Parser;
    for prefix in [
        vec!["import", "./input"],
        vec!["import", "./input", "--interactive"],
        vec!["history", "restore", "--dashboard-uid", "cpu", "--prompt"],
    ] {
        let parse = |flags: &[&str]| {
            CliArgs::try_parse_from(
                ["grafana-util", "dashboard"]
                    .into_iter()
                    .chain(prefix.iter().chain(flags).copied()),
            )
        };
        assert!(parse(&["--dry-run", "--yes"]).is_err());
        for (flags, preview) in [
            (vec![], true),
            (vec!["--dry-run"], true),
            (vec!["--json"], true),
            (vec!["--output-format", "json"], true),
            (vec!["--yes"], false),
        ] {
            let DomainInvocation::Dashboard(invocation) = route_cli_args(parse(&flags).unwrap())
            else {
                panic!()
            };
            let normalized = crate::dashboard::normalize_dashboard_cli_args(invocation);
            let (dry_run, json) = match normalized.command {
                DashboardCommand::Import(args) => (args.dry_run, args.json),
                DashboardCommand::History(history) => {
                    let crate::dashboard::DashboardHistorySubcommand::Restore(args) =
                        history.command
                    else {
                        panic!()
                    };
                    (
                        args.dry_run,
                        args.output_format == crate::dashboard::HistoryOutputFormat::Json,
                    )
                }
                _ => panic!(),
            };
            assert_eq!(dry_run, preview);
            assert_eq!(json, flags.contains(&"--json") || flags.contains(&"json"));
        }
    }
}

#[cfg(test)]
#[test]
fn dashboard_restore_is_preview_first_and_never_enables_creation() {
    use clap::Parser;
    let parse = |args: &[&str]| {
        CliArgs::try_parse_from(
            ["grafana-util", "dashboard"]
                .into_iter()
                .chain(args.iter().copied()),
        )
    };
    for (extra, preview) in [
        (vec![], true),
        (vec!["--json", "--dry-run"], true),
        (vec!["--output-format", "json"], true),
        (vec!["--output-format", "text"], true),
        (vec!["--output-format", "table"], true),
        (vec!["--resource-namespace", "team"], true),
        (vec!["--yes", "--backup-dir", "./current"], false),
    ] {
        let mut argv = vec!["restore", "./before", "--profile", "dev"];
        argv.extend(extra);
        let DomainInvocation::Dashboard(invocation) = route_cli_args(parse(&argv).unwrap()) else {
            panic!()
        };
        let DashboardCommand::Import(args) = invocation.command else {
            panic!()
        };
        assert!(args.update_existing_only && !args.replace_existing && !args.create_missing_orgs);
        assert_eq!(args.dry_run, preview);
        assert_eq!(args.table, preview && !args.json && !argv.contains(&"text"));
        assert_eq!(
            args.json,
            argv.contains(&"--json") || argv.contains(&"json")
        );
        assert_eq!(
            args.input_format == crate::dashboard::DashboardImportInputFormat::ResourceV2,
            argv.contains(&"--resource-namespace")
        );
        assert_eq!(args.input_dir, std::path::Path::new("./before"));
        assert_eq!(args.common.profile.as_deref(), Some("dev"));
    }
    for flags in [
        vec!["--yes", "--dry-run"],
        vec!["--yes", "--json"],
        vec!["--json", "--output-format", "text"],
        vec!["--overwrite"],
        vec!["--create-missing-orgs"],
        vec!["--use-export-org", "--org-id", "1"],
    ] {
        let mut argv = vec!["restore", "./before"];
        argv.extend(flags);
        assert!(parse(&argv).is_err());
    }
    for short in ["r", "re"] {
        let DomainInvocation::Dashboard(invocation) =
            route_cli_args(parse(&[short, "--input", "draft.json"]).unwrap())
        else {
            panic!()
        };
        assert!(matches!(invocation.command, DashboardCommand::Review(_)));
    }
}

fn wrap_export_access(command: ExportAccessCommand) -> AccessCliArgs {
    let command = match command {
        ExportAccessCommand::User(inner) => AccessCommand::User {
            command: UserCommand::Export(inner),
        },
        ExportAccessCommand::Org(inner) => AccessCommand::Org {
            command: OrgCommand::Export(inner),
        },
        ExportAccessCommand::Team(inner) => AccessCommand::Team {
            command: TeamCommand::Export(inner),
        },
        ExportAccessCommand::ServiceAccount(inner) => AccessCommand::ServiceAccount {
            command: ServiceAccountCommand::Export(inner),
        },
    };
    AccessCliArgs { command }
}

fn wrap_project_status(
    color: CliColorChoice,
    command: StatusCommand,
) -> Option<ProjectStatusCliArgs> {
    match command {
        StatusCommand::Capabilities(mut inner) => {
            if inner.common.color == CliColorChoice::Auto {
                inner.common.color = color;
            }
            Some(ProjectStatusCliArgs {
                color,
                command: ProjectStatusSubcommand::Capabilities(inner),
            })
        }
        StatusCommand::Live(inner) => Some(ProjectStatusCliArgs {
            color,
            command: ProjectStatusSubcommand::Live(inner),
        }),
        StatusCommand::Staged(inner) => Some(ProjectStatusCliArgs {
            color,
            command: ProjectStatusSubcommand::Staged(inner),
        }),
        _ => None,
    }
}

fn route_cli_args(args: CliArgs) -> DomainInvocation {
    // Parse-to-domain translation boundary.
    // If this match grows out of sync with CLI schema changes, the explicit
    // `expect` below will catch it in tests and CI rather than silently dropping routes.
    let CliArgs { color, command, .. } = args;
    match command {
        UnifiedCommand::Completion(args) => DomainInvocation::Completion(args),
        UnifiedCommand::Version(args) => DomainInvocation::Version {
            json: args.json,
            color,
        },
        UnifiedCommand::Status { command } => match command {
            StatusCommand::Overview { staged, command } => {
                DomainInvocation::Overview(OverviewCliArgs {
                    color,
                    staged,
                    command,
                })
            }
            StatusCommand::Snapshot { command } => DomainInvocation::Snapshot(command),
            StatusCommand::Resource { command } => {
                DomainInvocation::Resource(ResourceCliArgs { color, command })
            }
            other => DomainInvocation::ProjectStatus(wrap_project_status(color, other).expect(
                "status routing should cover all non-overview, non-snapshot, non-resource paths",
            )),
        },
        UnifiedCommand::Export { command } => match command {
            ExportCommand::Dashboard(inner) => DomainInvocation::Dashboard(DashboardCliArgs {
                color,
                command: DashboardCommand::Export(inner),
            }),
            ExportCommand::Alert(inner) => DomainInvocation::Alert {
                default_color: color,
                color: None,
                command: normalize_alert_group_command(AlertGroupCommand::Export(inner)),
            },
            ExportCommand::Datasource(inner) => DomainInvocation::Datasource {
                default_color: color,
                color: None,
                command: crate::datasource::normalize_datasource_group_command(
                    crate::datasource::DatasourceGroupCommand::Export(inner),
                ),
            },
            ExportCommand::Access { command } => {
                DomainInvocation::Access(wrap_export_access(command))
            }
        },
        UnifiedCommand::Dashboard { command } => match command {
            DashboardRootCommand::Convert {
                command: DashboardConvertCommand::RawToPrompt(inner),
            } => DomainInvocation::RawToPrompt(inner),
            DashboardRootCommand::Convert {
                command: DashboardConvertCommand::ExportLayout(inner),
            } => DomainInvocation::ExportLayout(inner),
            other => DomainInvocation::Dashboard(DashboardCliArgs {
                color,
                command: wrap_dashboard_root(other),
            }),
        },
        UnifiedCommand::Datasource {
            color: namespace_color,
            command,
        } => DomainInvocation::Datasource {
            default_color: color,
            color: namespace_color,
            command: crate::datasource::normalize_datasource_group_command(command),
        },
        UnifiedCommand::Alert {
            color: namespace_color,
            command,
        } => DomainInvocation::Alert {
            default_color: color,
            color: namespace_color,
            command: normalize_alert_group_command(command),
        },
        UnifiedCommand::Access(inner) => DomainInvocation::Access(inner),
        UnifiedCommand::Workspace { command } => DomainInvocation::Workspace(command),
        UnifiedCommand::Config { command } => match command {
            ConfigCommand::Profile(inner) => DomainInvocation::Profile(inner),
        },
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn dispatch_with_handlers<FD, FS, FY, FA, FX, FP, FR, FO, FQ, FP2>(
    args: CliArgs,
    mut run_dashboard: FD,
    mut run_datasource: FS,
    mut run_sync: FY,
    mut run_alert: FA,
    mut run_access: FX,
    mut run_profile: FP,
    mut run_snapshot: FR,
    mut run_resource: FO,
    mut run_overview: FQ,
    mut run_project_status: FP2,
) -> Result<()>
where
    FD: FnMut(DashboardCliArgs) -> Result<()>,
    FS: FnMut(crate::datasource::DatasourceGroupCommand) -> Result<()>,
    FY: FnMut(SyncGroupCommand) -> Result<()>,
    FA: FnMut(AlertCliArgs) -> Result<()>,
    FX: FnMut(AccessCliArgs) -> Result<()>,
    FP: FnMut(ProfileCliArgs) -> Result<()>,
    FR: FnMut(SnapshotCommand) -> Result<()>,
    FO: FnMut(ResourceCliArgs) -> Result<()>,
    FQ: FnMut(OverviewCliArgs) -> Result<()>,
    FP2: FnMut(ProjectStatusCliArgs) -> Result<()>,
{
    // Dispatch boundary is injectable: production passes real runners, tests can
    // pass lightweight handlers to verify the routing contract.
    match route_cli_args(args) {
        DomainInvocation::Version { json, color } => {
            if json {
                let payload = serde_json::json!({
                    "schemaVersion": crate::common::TOOL_VERSION_SCHEMA_VERSION,
                    "name": "grafana-util",
                    "version": crate::common::tool_version(),
                    "commit": crate::common::tool_git_commit(),
                    "buildTime": crate::common::tool_build_time(),
                });
                print!(
                    "{}",
                    crate::common::render_json_value_with_choice(&payload, color, false)?
                );
            } else {
                print!("{}", crate::cli::help::render_unified_version_text());
            }
            Ok(())
        }
        DomainInvocation::Completion(args) => {
            print!(
                "{}",
                crate::cli::completion::render_completion_script(args.shell)
            );
            Ok(())
        }
        DomainInvocation::Dashboard(args) => run_dashboard(args),
        DomainInvocation::Datasource {
            default_color,
            color,
            command,
        } => {
            set_json_color_choice(color.unwrap_or(default_color));
            run_datasource(command)
        }
        DomainInvocation::Alert {
            default_color,
            color,
            command,
        } => {
            set_json_color_choice(color.unwrap_or(default_color));
            run_alert(command)
        }
        DomainInvocation::Access(args) => run_access(args),
        DomainInvocation::Workspace(command) => run_sync(command),
        DomainInvocation::Profile(args) => run_profile(args),
        DomainInvocation::Snapshot(command) => run_snapshot(command),
        DomainInvocation::Overview(args) => run_overview(args),
        DomainInvocation::ProjectStatus(args) => run_project_status(args),
        DomainInvocation::Resource(args) => run_resource(args),
        DomainInvocation::RawToPrompt(args) => {
            set_json_color_choice(args.color);
            run_raw_to_prompt(&args)
        }
        DomainInvocation::ExportLayout(args) => {
            set_json_color_choice(args.color);
            run_export_layout_repair(&args)
        }
    }
}
