use crate::alert::AlertGroupCommand;
use crate::cli::completion::CompletionShell;
use crate::cli::{
    parse_cli_from, CliArgs, ConfigCommand, DashboardConvertCommand, DashboardRootCommand,
    ExportAccessCommand, ExportCommand, StatusCommand, UnifiedCommand,
};
use crate::dashboard::{
    parse_cli_from as parse_dashboard_cli_from, DashboardCliArgs, DashboardCommand,
    DashboardResourceFormat, SimpleOutputFormat,
};
use crate::profile_cli::ProfileCommand;
use crate::resource::{ResourceApiMode, ResourceCommand, ResourceKind, ResourceOutputFormat};
use crate::sync::SyncGroupCommand;
use clap::Parser;
use std::path::Path;

#[test]
fn access_import_can_select_an_artifact_run_without_an_input_directory() {
    for resource in ["user", "org", "team", "service-account"] {
        let args = ["grafana-util", "access", resource, "import", "--dry-run"];
        for selector in [&["--local"][..], &["--run", "latest"], &["--run-id", "lab"]] {
            CliArgs::try_parse_from(args.into_iter().chain(selector.iter().copied())).unwrap();
        }
        assert!(
            CliArgs::try_parse_from(args.into_iter().chain(["--local", "--input-dir", "dir"]))
                .is_err()
        );
    }
}

#[test]
fn unified_dashboard_clone_folder_accepts_the_documented_preview() {
    let parsed = CliArgs::try_parse_from([
        "grafana-util",
        "dashboard",
        "clone-folder",
        "--source-folder-uid",
        "infra",
        "--target-folder-uid",
        "stage",
        "--dry-run",
        "--table",
    ])
    .unwrap();
    let UnifiedCommand::Dashboard {
        command: DashboardRootCommand::CloneFolder(args),
    } = parsed.command
    else {
        panic!("expected clone-folder");
    };
    assert!(args.dry_run && args.table && !args.yes);
}

#[test]
fn status_capabilities_accepts_namespace_and_json_format() {
    let args = parse_cli_from([
        "grafana-util",
        "status",
        "capabilities",
        "--namespace",
        "team-a",
        "--output-format",
        "json",
        "--profile",
        "prod",
    ]);
    match args.command {
        UnifiedCommand::Status {
            command: StatusCommand::Capabilities(inner),
        } => {
            assert_eq!(inner.namespace, "team-a");
            assert_eq!(inner.common.profile.as_deref(), Some("prod"));
        }
        _ => panic!("expected status capabilities"),
    }
}

#[test]
fn dashboard_share_export_selects_one_uid_and_model() {
    let parse = |args: &[&str]| {
        CliArgs::try_parse_from(
            ["grafana-util", "dashboard", "export"]
                .into_iter()
                .chain(args.iter().copied()),
        )
    };
    for model in ["classic", "v2"] {
        assert!(parse(&[
            "--dashboard-uid",
            "cpu",
            "--model",
            model,
            "--share-externally"
        ])
        .is_ok());
    }
    assert!(parse(&["--model", "v2"]).is_err());
    assert!(parse(&["--share-externally"]).is_err());
    assert!(parse(&["--dashboard-uid", "cpu", "--native"]).is_err());
    assert!(parse(&["--dashboard-uid", "cpu", "--all-orgs"]).is_err());
}

#[test]
fn resource_metadata_cli_kinds_match_their_selectors() {
    for (kind, mode) in [
        ("app-alert-rules", "v1beta1"),
        ("recording-rules", "v1beta1"),
        ("rule-sequences", "v1beta1"),
        ("variables", "v2"),
    ] {
        let args = CliArgs::try_parse_from([
            "grafana-util",
            "status",
            "resource",
            "list",
            kind,
            "--api-mode",
            mode,
        ])
        .unwrap();
        assert!(matches!(args.command, UnifiedCommand::Status {
            command: StatusCommand::Resource {command: ResourceCommand::List(inner)}
        } if inner.kind.as_str() == kind));
    }
}

#[test]
fn resource_playlist_parser_preserves_uid_and_explicit_api_mode() {
    let args = parse_cli_from([
        "grafana-util",
        "status",
        "resource",
        "get",
        "playlists/ops-rotation",
        "--api-mode",
        "v1",
        "--namespace",
        "team-a",
    ]);
    match args.command {
        UnifiedCommand::Status {
            command:
                StatusCommand::Resource {
                    command: ResourceCommand::Get(inner),
                },
        } => {
            assert_eq!(inner.selector, "playlists/ops-rotation");
            assert_eq!(inner.api_mode, ResourceApiMode::V1);
            assert_eq!(inner.namespace, "team-a");
        }
        _ => panic!("expected resource get"),
    }
    let args = parse_cli_from(["grafana-util", "status", "resource", "list", "playlists"]);
    assert!(matches!(args.command, UnifiedCommand::Status {
        command: StatusCommand::Resource {command: ResourceCommand::List(inner)}
    } if inner.kind == ResourceKind::Playlists));
}

#[test]
fn ambiguous_root_subcommand_prefix_stays_on_clap_error_path() {
    let args = ["grafana-util", "da", "--help"];
    assert!(super::maybe_render_unified_help_from_os_args(args, false).is_none());
    assert!(
        crate::dashboard::maybe_render_dashboard_subcommand_help_from_os_args(args, false)
            .is_none()
    );

    let error = CliArgs::try_parse_from(args).expect_err("da should be ambiguous");
    let rendered = error.to_string();
    assert!(rendered.contains("da"));
    assert!(rendered.contains("dashboard"));
    assert!(rendered.contains("datasource"));
}

#[test]
fn inferred_root_subcommand_dispatches_through_clap_parser() {
    let args = parse_cli_from(["grafana-util", "dashb", "list"]);
    match args.command {
        UnifiedCommand::Dashboard {
            command: DashboardRootCommand::List(_),
        } => {}
        other => panic!("expected dashboard list command, got {other:?}"),
    }
}

#[test]
fn inferred_unique_long_option_dispatches_through_unified_parser() {
    let args = parse_cli_from(["grafana-util", "access", "user", "list", "--all-o", "--tab"]);
    match args.command {
        UnifiedCommand::Access(access_args) => match access_args.command {
            crate::access::AccessCommand::User {
                command: crate::access::UserCommand::List(list_args),
            } => {
                assert!(list_args.all_orgs);
                assert!(list_args.table);
            }
            other => panic!("expected access user list command, got {other:?}"),
        },
        other => panic!("expected access command, got {other:?}"),
    }
}

#[test]
fn ambiguous_long_option_prefix_stays_on_clap_error_path() {
    let error =
        CliArgs::try_parse_from(["grafana-util", "access", "user", "list", "--output", "json"])
            .expect_err("--output should be ambiguous for access user list");
    let rendered = error.to_string();
    assert!(rendered.contains("--output"));
    assert!(
        rendered.contains("--output-format")
            || rendered.contains("--output-columns")
            || rendered.contains("possible values")
    );
}

#[test]
fn parse_cli_supports_completion_surface() {
    let bash_args: CliArgs = parse_cli_from(["grafana-util", "completion", "bash"]);
    let zsh_args: CliArgs = parse_cli_from(["grafana-util", "completion", "zsh"]);

    match bash_args.command {
        UnifiedCommand::Completion(args) => assert_eq!(args.shell, CompletionShell::Bash),
        other => panic!("expected completion bash command, got {other:?}"),
    }
    match zsh_args.command {
        UnifiedCommand::Completion(args) => assert_eq!(args.shell, CompletionShell::Zsh),
        other => panic!("expected completion zsh command, got {other:?}"),
    }
}

#[test]
fn parse_cli_rejects_unsupported_completion_shells() {
    let error = CliArgs::try_parse_from(["grafana-util", "completion", "fish"])
        .expect_err("fish completion should not be supported");

    assert!(error.to_string().contains("invalid value"));
}

#[test]
fn parse_cli_supports_status_surface() {
    let live_args: CliArgs = parse_cli_from(["grafana-util", "status", "live", "--all-orgs"]);
    let overview_args: CliArgs = parse_cli_from([
        "grafana-util",
        "status",
        "overview",
        "--dashboard-export-dir",
        "./dashboards/raw",
    ]);
    let resource_args: CliArgs = parse_cli_from([
        "grafana-util",
        "status",
        "resource",
        "describe",
        "dashboards",
        "--output-format",
        "json",
    ]);

    match live_args.command {
        UnifiedCommand::Status { command } => match command {
            StatusCommand::Live(inner) => assert!(inner.all_orgs),
            _ => panic!("expected status live"),
        },
        _ => panic!("expected status command"),
    }

    match overview_args.command {
        UnifiedCommand::Status { command } => match command {
            StatusCommand::Overview { staged, command } => {
                assert!(command.is_none());
                assert_eq!(
                    staged.dashboard_export_dir.as_deref(),
                    Some(Path::new("./dashboards/raw"))
                );
            }
            _ => panic!("expected status overview"),
        },
        _ => panic!("expected status command"),
    }

    match resource_args.command {
        UnifiedCommand::Status { command } => match command {
            StatusCommand::Resource { command } => match command {
                ResourceCommand::Describe(inner) => {
                    assert_eq!(inner.kind, Some(ResourceKind::Dashboards));
                    assert_eq!(inner.output_format, ResourceOutputFormat::Json);
                }
                _ => panic!("expected status resource describe"),
            },
            _ => panic!("expected status resource"),
        },
        _ => panic!("expected status command"),
    }
}

#[test]
fn parse_status_resource_list_defaults_api_mode_auto() {
    let args: CliArgs = parse_cli_from([
        "grafana-util",
        "status",
        "resource",
        "list",
        "datasources",
        "--url",
        "http://localhost:3000",
    ]);

    match args.command {
        UnifiedCommand::Status { command } => match command {
            StatusCommand::Resource { command } => match command {
                ResourceCommand::List(inner) => {
                    assert_eq!(inner.api_mode, ResourceApiMode::Auto);
                }
                _ => panic!("expected status resource list"),
            },
            _ => panic!("expected status resource"),
        },
        _ => panic!("expected status command"),
    }
}

#[test]
fn parse_status_resource_get_accepts_legacy_api_mode() {
    let args: CliArgs = parse_cli_from([
        "grafana-util",
        "status",
        "resource",
        "get",
        "datasources/prom-main",
        "--api-mode",
        "legacy",
    ]);

    match args.command {
        UnifiedCommand::Status { command } => match command {
            StatusCommand::Resource { command } => match command {
                ResourceCommand::Get(inner) => {
                    assert_eq!(inner.api_mode, ResourceApiMode::Legacy);
                }
                _ => panic!("expected status resource get"),
            },
            _ => panic!("expected status resource"),
        },
        _ => panic!("expected status command"),
    }
}

#[test]
fn parse_status_resource_accepts_v1beta1_notification_kind_and_namespace() {
    let args: CliArgs = parse_cli_from([
        "grafana-util",
        "status",
        "resource",
        "list",
        "receivers",
        "--api-mode",
        "v1-beta1",
        "--namespace",
        "org-2",
    ]);

    match args.command {
        UnifiedCommand::Status { command } => match command {
            StatusCommand::Resource { command } => match command {
                ResourceCommand::List(inner) => {
                    assert_eq!(inner.kind, ResourceKind::Receivers);
                    assert_eq!(inner.api_mode, ResourceApiMode::V1Beta1);
                    assert_eq!(inner.namespace, "org-2");
                }
                _ => panic!("expected status resource list"),
            },
            _ => panic!("expected status resource"),
        },
        _ => panic!("expected status command"),
    }
}

#[test]
fn parse_cli_rejects_removed_legacy_roots_without_compatibility() {
    for args in [
        vec!["grafana-util", "observe", "live"],
        vec!["grafana-util", "change", "inspect"],
        vec!["grafana-util", "overview", "live"],
        vec!["grafana-util", "advanced", "dashboard", "browse"],
        vec!["grafana-util", "dashboard", "live", "list"],
        vec!["grafana-util", "alert", "live", "list-rules"],
        vec!["grafana-util", "alert", "migrate", "export"],
        vec!["grafana-util", "alert", "author", "rule", "add"],
        vec!["grafana-util", "alert", "scaffold", "template"],
        vec!["grafana-util", "alert", "change", "apply"],
    ] {
        let error = CliArgs::try_parse_from(args.clone()).unwrap_err();
        assert!(
            error.to_string().contains("unrecognized subcommand"),
            "expected a normal Clap rejection for {}",
            args.join(" ")
        );
    }
}

#[test]
fn parse_cli_supports_workspace_surface() {
    let args: CliArgs =
        parse_cli_from(["grafana-util", "workspace", "preview", "./grafana-oac-repo"]);

    match args.command {
        UnifiedCommand::Workspace { command } => match command {
            SyncGroupCommand::Preview(inner) => {
                assert_eq!(inner.inputs.workspace, Path::new("./grafana-oac-repo"));
            }
            _ => panic!("expected workspace preview"),
        },
        _ => panic!("expected workspace command"),
    }
}

#[test]
fn parse_cli_supports_config_profile_surface() {
    let args: CliArgs = parse_cli_from([
        "grafana-util",
        "config",
        "profile",
        "show",
        "--profile",
        "prod",
        "--output-format",
        "yaml",
    ]);

    match args.command {
        UnifiedCommand::Config { command } => match command {
            ConfigCommand::Profile(profile_args) => match profile_args.command {
                ProfileCommand::Show(show_args) => {
                    assert_eq!(show_args.profile.as_deref(), Some("prod"));
                    assert_eq!(show_args.output_format, SimpleOutputFormat::Yaml);
                }
                _ => panic!("expected config profile show"),
            },
        },
        _ => panic!("expected config command"),
    }
}

#[test]
fn parse_cli_supports_task_first_export_surface() {
    let dashboard_args: CliArgs = parse_cli_from([
        "grafana-util",
        "export",
        "dashboard",
        "--output-dir",
        "./dashboards",
        "--overwrite",
    ]);
    let access_args: CliArgs = parse_cli_from([
        "grafana-util",
        "export",
        "access",
        "service-account",
        "--output-dir",
        "./access-service-accounts",
        "--overwrite",
    ]);

    match dashboard_args.command {
        UnifiedCommand::Export { command } => match command {
            ExportCommand::Dashboard(inner) => {
                assert_eq!(inner.output_dir, Path::new("./dashboards"));
                assert!(inner.overwrite);
            }
            _ => panic!("expected export dashboard"),
        },
        _ => panic!("expected export command"),
    }

    match access_args.command {
        UnifiedCommand::Export { command } => match command {
            ExportCommand::Access { command } => match command {
                ExportAccessCommand::ServiceAccount(inner) => {
                    assert_eq!(inner.output_dir, Path::new("./access-service-accounts"));
                    assert!(inner.overwrite);
                }
                _ => panic!("expected export access service-account"),
            },
            _ => panic!("expected export access"),
        },
        _ => panic!("expected export command"),
    }
}

#[test]
fn parse_dashboard_export_defaults_resource_format_to_none() {
    let args: CliArgs = parse_cli_from([
        "grafana-util",
        "dashboard",
        "export",
        "--output-dir",
        "./dashboards",
    ]);

    match args.command {
        UnifiedCommand::Dashboard { command } => match command {
            DashboardRootCommand::Export(inner) => {
                assert_eq!(inner.resource_format, DashboardResourceFormat::None);
                assert!(!inner.without_dashboard_raw);
                assert!(!inner.without_dashboard_prompt);
                assert!(!inner.without_dashboard_provisioning);
            }
            _ => panic!("expected dashboard export"),
        },
        _ => panic!("expected dashboard command"),
    }
}

#[test]
fn parse_dashboard_export_accepts_resource_format_v2() {
    let args: CliArgs = parse_cli_from([
        "grafana-util",
        "dashboard",
        "export",
        "--output-dir",
        "./dashboards",
        "--resource-format",
        "v2",
    ]);

    match args.command {
        UnifiedCommand::Dashboard { command } => match command {
            DashboardRootCommand::Export(inner) => {
                assert_eq!(inner.resource_format, DashboardResourceFormat::V2);
            }
            _ => panic!("expected dashboard export"),
        },
        _ => panic!("expected dashboard command"),
    }
}

#[test]
fn parse_dashboard_export_accepts_resource_namespace_override() {
    let args: CliArgs = parse_cli_from([
        "grafana-util",
        "dashboard",
        "export",
        "--output-dir",
        "./dashboards",
        "--resource-format",
        "v2",
        "--resource-namespace",
        "stacks-123",
    ]);

    match args.command {
        UnifiedCommand::Dashboard { command } => match command {
            DashboardRootCommand::Export(inner) => {
                assert_eq!(inner.resource_namespace.as_deref(), Some("stacks-123"));
            }
            _ => panic!("expected dashboard export"),
        },
        _ => panic!("expected dashboard command"),
    }
}

#[test]
fn parse_dashboard_export_accepts_resource_only_selection() {
    let args: CliArgs = parse_cli_from([
        "grafana-util",
        "dashboard",
        "export",
        "--output-dir",
        "./dashboards",
        "--without-raw",
        "--without-prompt",
        "--without-provisioning",
        "--resource-format",
        "v1",
    ]);

    match args.command {
        UnifiedCommand::Dashboard { command } => match command {
            DashboardRootCommand::Export(inner) => {
                assert_eq!(inner.resource_format, DashboardResourceFormat::V1);
                assert!(inner.without_dashboard_raw);
                assert!(inner.without_dashboard_prompt);
                assert!(inner.without_dashboard_provisioning);
            }
            _ => panic!("expected dashboard export"),
        },
        _ => panic!("expected dashboard command"),
    }
}

#[test]
fn parse_dashboard_export_rejects_invalid_resource_format() {
    let error = CliArgs::try_parse_from([
        "grafana-util",
        "dashboard",
        "export",
        "--resource-format",
        "yaml",
    ])
    .expect_err("unsupported resource export format should fail through clap");

    let rendered = error.to_string();
    assert!(rendered.contains("invalid value"));
    assert!(rendered.contains("resource-format"));
}

#[test]
fn parse_dashboard_cli_supports_flat_dashboard_surface() {
    let browse_args = parse_dashboard_cli_from([
        "grafana-util",
        "browse",
        "--url",
        "https://grafana.example.com",
        "--basic-user",
        "admin",
        "--basic-password",
        "admin",
    ]);
    let review_args = parse_dashboard_cli_from([
        "grafana-util",
        "review",
        "--input",
        "./drafts/cpu-main.json",
    ]);
    let analyze_args =
        parse_dashboard_cli_from(["grafana-util", "summary", "--input-dir", "./dashboards/raw"]);

    match browse_args.command {
        DashboardCommand::Browse(inner) => {
            assert_eq!(inner.common.url, "https://grafana.example.com");
        }
        _ => panic!("expected dashboard browse"),
    }

    match review_args.command {
        DashboardCommand::Review(inner) => {
            assert_eq!(inner.input, Path::new("./drafts/cpu-main.json"));
        }
        _ => panic!("expected dashboard review"),
    }

    match analyze_args.command {
        DashboardCommand::Summary(inner) => {
            assert_eq!(
                inner.input_dir.as_deref(),
                Some(Path::new("./dashboards/raw"))
            );
        }
        _ => panic!("expected dashboard summary"),
    }
}

#[test]
fn parse_dashboard_cli_rejects_legacy_grouped_and_compatibility_paths() {
    for args in [
        vec!["grafana-util", "advanced", "dashboard", "live", "browse"],
        vec!["grafana-util", "migrate", "dashboard", "raw-to-prompt"],
        vec!["grafana-util", "live", "browse"],
        vec!["grafana-util", "draft", "review"],
        vec!["grafana-util", "sync", "export"],
        vec!["grafana-util", "analyze", "summary"],
        vec!["grafana-util", "capture", "screenshot"],
        vec!["grafana-util", "screenshot"],
    ] {
        let _error = DashboardCliArgs::try_parse_from(args).unwrap_err();
    }
}

#[test]
fn parse_cli_supports_dashboard_convert_surface() {
    let args: CliArgs = parse_cli_from([
        "grafana-util",
        "dashboard",
        "convert",
        "raw-to-prompt",
        "--input-file",
        "./dashboards/raw/cpu-main.json",
    ]);

    match args.command {
        UnifiedCommand::Dashboard { command } => match command {
            DashboardRootCommand::Convert { command } => match command {
                DashboardConvertCommand::RawToPrompt(inner) => {
                    assert_eq!(
                        inner.input_file,
                        vec![Path::new("./dashboards/raw/cpu-main.json").to_path_buf()]
                    );
                }
                DashboardConvertCommand::ExportLayout(_) => panic!("expected raw-to-prompt"),
            },
            _ => panic!("expected dashboard convert"),
        },
        _ => panic!("expected dashboard command"),
    }
}

#[test]
fn parse_cli_supports_dashboard_convert_export_layout_surface() {
    let args: CliArgs = parse_cli_from([
        "grafana-util",
        "dashboard",
        "convert",
        "export-layout",
        "--input-dir",
        "./dashboards",
        "--output-dir",
        "./dashboards.fixed",
        "--variant",
        "raw",
        "--dry-run",
        "--show-operations",
        "--output-format",
        "csv",
    ]);

    match args.command {
        UnifiedCommand::Dashboard { command } => match command {
            DashboardRootCommand::Convert { command } => match command {
                DashboardConvertCommand::ExportLayout(inner) => {
                    assert_eq!(inner.input_dir, Path::new("./dashboards"));
                    assert_eq!(
                        inner.output_dir.as_deref(),
                        Some(Path::new("./dashboards.fixed"))
                    );
                    assert_eq!(inner.variant.len(), 1);
                    assert!(inner.dry_run);
                    assert!(inner.show_operations);
                    assert_eq!(
                        inner.output_format,
                        crate::dashboard::ExportLayoutOutputFormat::Csv
                    );
                }
                DashboardConvertCommand::RawToPrompt(_) => panic!("expected export-layout"),
            },
            _ => panic!("expected dashboard convert"),
        },
        _ => panic!("expected dashboard command"),
    }
}

#[test]
fn parse_cli_enforces_dashboard_convert_export_layout_write_mode() {
    let missing_output = CliArgs::try_parse_from([
        "grafana-util",
        "dashboard",
        "convert",
        "export-layout",
        "--input-dir",
        "./dashboards",
    ])
    .expect_err("copy mode should require --output-dir");
    assert!(missing_output.to_string().contains("--output-dir"));

    let missing_backup = CliArgs::try_parse_from([
        "grafana-util",
        "dashboard",
        "convert",
        "export-layout",
        "--input-dir",
        "./dashboards",
        "--in-place",
    ])
    .expect_err("in-place mode should require --backup-dir");
    assert!(missing_backup.to_string().contains("--backup-dir"));
}

#[test]
fn parse_cli_supports_flat_alert_surface() {
    let export_args: CliArgs = parse_cli_from([
        "grafana-util",
        "alert",
        "export",
        "--output-dir",
        "./alerts",
        "--overwrite",
    ]);
    let author_rule_args: CliArgs = parse_cli_from([
        "grafana-util",
        "alert",
        "add-rule",
        "--desired-dir",
        "./alerts/desired",
        "--name",
        "cpu-high",
        "--folder",
        "platform-alerts",
        "--rule-group",
        "cpu",
        "--receiver",
        "pagerduty-primary",
        "--expr",
        "A",
        "--threshold",
        "80",
        "--above",
    ]);
    let scaffold_args: CliArgs = parse_cli_from([
        "grafana-util",
        "alert",
        "new-rule",
        "--desired-dir",
        "./alerts/desired",
        "--name",
        "cpu-main",
    ]);
    let change_args: CliArgs = parse_cli_from([
        "grafana-util",
        "alert",
        "plan",
        "--desired-dir",
        "./alerts/desired",
        "--output-format",
        "json",
    ]);

    match export_args.command {
        UnifiedCommand::Alert { command, .. } => match command {
            AlertGroupCommand::Export(inner) => {
                assert_eq!(inner.output_dir, Path::new("./alerts"));
                assert!(inner.overwrite);
            }
            _ => panic!("expected alert export"),
        },
        _ => panic!("expected alert command"),
    }

    match author_rule_args.command {
        UnifiedCommand::Alert { command, .. } => match command {
            AlertGroupCommand::AddRule(inner) => {
                assert_eq!(inner.base.desired_dir, Path::new("./alerts/desired"));
                assert_eq!(inner.name, "cpu-high");
                assert_eq!(inner.folder, "platform-alerts");
            }
            _ => panic!("expected alert add-rule"),
        },
        _ => panic!("expected alert command"),
    }

    match scaffold_args.command {
        UnifiedCommand::Alert { command, .. } => match command {
            AlertGroupCommand::NewRule(inner) => {
                assert_eq!(inner.desired_dir, Path::new("./alerts/desired"));
                assert_eq!(inner.name, "cpu-main");
            }
            _ => panic!("expected alert new-rule"),
        },
        _ => panic!("expected alert command"),
    }

    match change_args.command {
        UnifiedCommand::Alert { command, .. } => match command {
            AlertGroupCommand::Plan(inner) => {
                assert_eq!(
                    inner.desired_dir.as_deref(),
                    Some(Path::new("./alerts/desired"))
                );
                assert_eq!(format!("{:?}", inner.output_format), "Json");
            }
            _ => panic!("expected alert plan"),
        },
        _ => panic!("expected alert command"),
    }
}
