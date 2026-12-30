use super::{
    parse_cli_from, render_alert_help, render_alert_subcommand_help, root_command, AlertCliArgs,
    AlertListKind,
};
use crate::common::DiffOutputFormat;
use std::path::Path;

#[test]
fn parse_cli_supports_diff_dir_and_dry_run() {
    let args: AlertCliArgs = parse_cli_from([
        "grafana-alert-utils",
        "diff",
        "--url",
        "https://grafana.example.com",
        "--diff-dir",
        "./alerts/raw",
    ]);
    assert_eq!(args.url, "https://grafana.example.com");
    assert_eq!(args.diff_dir.as_deref(), Some(Path::new("./alerts/raw")));
    assert!(args.input_dir.is_none());
    assert!(!args.dry_run);
}

#[test]
fn parse_cli_supports_diff_json() {
    let args: AlertCliArgs = parse_cli_from([
        "grafana-alert-utils",
        "diff",
        "--diff-dir",
        "./alerts/raw",
        "--json",
    ]);
    assert_eq!(args.diff_dir.as_deref(), Some(Path::new("./alerts/raw")));
    assert!(args.json);
    assert_eq!(args.diff_output, Some(DiffOutputFormat::Json));
}

#[test]
fn parse_cli_supports_diff_output_format_json() {
    let args: AlertCliArgs = parse_cli_from([
        "grafana-util alert",
        "diff",
        "--diff-dir",
        "./alerts/raw",
        "--output-format",
        "json",
    ]);
    assert_eq!(args.diff_dir.as_deref(), Some(Path::new("./alerts/raw")));
    assert!(args.json);
    assert_eq!(args.diff_output, Some(DiffOutputFormat::Json));
}

#[test]
fn parse_cli_supports_preferred_auth_aliases() {
    let args: AlertCliArgs = parse_cli_from([
        "grafana-alert-utils",
        "--token",
        "abc123",
        "--basic-user",
        "user",
        "--basic-password",
        "pass",
    ]);
    assert_eq!(args.api_token.as_deref(), Some("abc123"));
    assert_eq!(args.username.as_deref(), Some("user"));
    assert_eq!(args.password.as_deref(), Some("pass"));
    assert!(!args.prompt_password);
}

#[test]
fn parse_cli_supports_prompt_password() {
    let args: AlertCliArgs = parse_cli_from([
        "grafana-alert-utils",
        "--basic-user",
        "user",
        "--prompt-password",
    ]);
    assert_eq!(args.username.as_deref(), Some("user"));
    assert_eq!(args.password.as_deref(), None);
    assert!(args.prompt_password);
}

#[test]
fn parse_cli_supports_prompt_token() {
    let args: AlertCliArgs = parse_cli_from(["grafana-alert-utils", "--prompt-token"]);
    assert_eq!(args.api_token.as_deref(), None);
    assert!(args.prompt_token);
    assert!(!args.prompt_password);
}

#[test]
fn help_explains_flat_layout() {
    let help = render_alert_help();
    assert!(help.contains("export"));
    assert!(help.contains("import"));
    assert!(help.contains("diff"));
    assert!(help.contains("Write rule, contact-point, mute-timing, and template files directly"));
    assert!(help.contains("instead of nested subdirectories"));
    assert!(!help.contains("--username"));
    assert!(!help.contains("--password "));
}

#[test]
fn alert_overwrite_help_distinguishes_local_export_from_remote_import() {
    let export = render_alert_subcommand_help(&["export"]);
    let import = render_alert_subcommand_help(&["import"]);
    assert!(export.contains("Overwrite local export files"));
    assert!(import.contains("Write to Grafana"));
}

#[test]
fn import_previews_by_default_and_requires_an_explicit_write() {
    let args = parse_cli_from(["alert", "import", "./rules"]);
    assert!(args.dry_run);
    assert!(parse_cli_from(["alert", "--input-dir", "./rules"]).dry_run);
    assert!(!parse_cli_from(["alert", "import", "./rules", "--yes"]).dry_run);
    assert!(parse_cli_from(["alert", "import", "./rules", "--output-format", "json"]).json);
    for flag in ["--dry-run", "--json"] {
        assert!(root_command()
            .try_get_matches_from(["alert", "import", "./rules", "--yes", flag])
            .is_err());
    }
}

#[test]
fn alert_overwrite_writes_without_yes_and_dry_run_is_explicit() {
    let digest = "ab".repeat(32);
    let write = [
        "alert",
        "import",
        "backup",
        "--overwrite",
        "--if-match",
        &digest,
    ];
    for args in [
        parse_cli_from(write),
        parse_cli_from(write.into_iter().chain(["--yes"])),
    ] {
        assert!(args.replace_existing && !args.dry_run);
        assert_eq!(args.if_match.as_ref(), Some(&digest));
    }
    let legacy = parse_cli_from(["alert", "--input-dir", "backup", "--overwrite"]);
    assert!(legacy.replace_existing && legacy.dry_run);
    assert!(parse_cli_from(["alert", "export", "--overwrite"]).overwrite);
    for args in [
        ["alert", "import", "backup", "--replace-existing"],
        ["alert", "--input-dir", "backup", "--replace-existing"],
    ] {
        assert!(root_command().try_get_matches_from(args).is_err());
    }
}

#[test]
fn alert_output_selectors_are_exclusive_and_preview_only_for_writes() {
    for command in ["import", "restore", "diff"] {
        let args = ["alert", command, "./alerts", "--output-format", "json"];
        assert!(parse_cli_from(args).json);
        let conflict = root_command()
            .try_get_matches_from(args.into_iter().chain(["--json"]))
            .unwrap_err();
        assert_eq!(conflict.kind(), clap::error::ErrorKind::ArgumentConflict);
    }

    let digest = "ab".repeat(32);
    for command in ["import", "restore"] {
        for format in ["text", "json"] {
            let mut args = vec!["alert", command, "./alerts", "--yes", "--if-match", &digest];
            if command == "import" {
                args.push("--overwrite");
            }
            args.extend(["--output-format", format]);
            let conflict = root_command().try_get_matches_from(args).unwrap_err();
            assert_eq!(conflict.kind(), clap::error::ErrorKind::ArgumentConflict);
        }
    }
}

#[test]
fn alert_missing_only_is_an_explicit_non_replacing_import() {
    let preview = parse_cli_from(["alert", "import", "backup", "--missing-only", "--json"]);
    assert!(preview.dry_run && preview.missing_only && !preview.replace_existing);
    let write = parse_cli_from(["alert", "import", "backup", "--missing-only", "--yes"]);
    assert!(!write.dry_run && write.missing_only && !write.replace_existing);
    for flag in [
        "--overwrite",
        "--backup-dir=before",
        &format!("--if-match={}", "ab".repeat(32)),
    ] {
        assert!(root_command()
            .try_get_matches_from(["alert", "import", "backup", "--missing-only", flag])
            .is_err());
    }
    assert!(root_command()
        .try_get_matches_from(["alert", "restore", "backup", "--missing-only"])
        .is_err());
}

#[test]
fn restore_is_update_only_and_requires_a_reviewed_write() {
    let preview = parse_cli_from(["alert", "restore", "./before", "--json"]);
    assert_eq!(
        preview.command_kind,
        Some(crate::alert::AlertCommandKind::Restore)
    );
    assert!(preview.dry_run && preview.json && preview.replace_existing);
    assert_eq!(preview.input_dir.as_deref(), Some(Path::new("./before")));
    assert!(root_command()
        .try_get_matches_from(["alert", "restore", "./before", "--yes"])
        .is_err());
    let digest = "ab".repeat(32);
    for flag in ["--dry-run", "--json", "--overwrite"] {
        assert!(root_command()
            .try_get_matches_from([
                "alert",
                "restore",
                "./before",
                "--yes",
                "--if-match",
                &digest,
                flag
            ])
            .is_err());
    }
    let temp = tempfile::tempdir().unwrap();
    let file = temp.path().join("preview.json");
    std::fs::write(&file, serde_json::json!({"ifMatch":digest}).to_string()).unwrap();
    let arg = format!("@{}", file.display());
    let restore = parse_cli_from(["alert", "restore", "./before", "--if-match", &arg, "--yes"]);
    let import = parse_cli_from([
        "alert",
        "import",
        "./alerts",
        "--overwrite",
        "--if-match",
        &arg,
    ]);
    for args in [restore, import] {
        assert!(!args.dry_run && args.replace_existing);
        assert_eq!(args.if_match.as_ref(), Some(&digest));
        assert!(args.backup_dir.is_none());
    }
    let help = render_alert_subcommand_help(&["restore"]);
    assert!(help.contains("--if-match @preview.json"));
    assert!(help.contains("Missing resources are skipped"));
}

#[test]
fn parse_cli_supports_import_subcommand() {
    let args: AlertCliArgs = parse_cli_from([
        "grafana-alert-utils",
        "import",
        "--input-dir",
        "./alerts/raw",
        "--overwrite",
        "--dry-run",
        "--json",
    ]);
    assert_eq!(args.input_dir.as_deref(), Some(Path::new("./alerts/raw")));
    assert!(args.replace_existing);
    assert!(args.dry_run);
    assert!(args.json);
    assert!(args.diff_dir.is_none());
}

#[test]
fn import_help_mentions_structured_dry_run_json() {
    let help = render_alert_subcommand_help(&["import"]);
    assert!(help.contains("--json"));
    assert!(help.contains("preview only"));
    assert!(help.contains("--yes"));
    assert!(help.contains("--backup-dir"));
    assert!(help.contains("--if-match"));
    assert!(help.contains("--overwrite --dry-run --json"));
    assert!(help.contains("--overwrite --if-match @preview.json"));
    assert!(!help.contains("--replace-existing"));
}

#[test]
fn diff_help_mentions_structured_json() {
    let help = render_alert_subcommand_help(&["diff"]);
    assert!(help.contains("--json"));
    assert!(help.contains("Shortcut for --output-format json."));
    assert!(help.contains("--output-format"));
}

#[test]
fn apply_help_mentions_controlled_live_apply_boundary() {
    let help = render_alert_subcommand_help(&["apply"]);
    assert!(help.contains("Controlled live apply"));
    assert!(help.contains("condition, data, for, noDataState, or execErrState"));
    assert!(help.contains("fail closed"));
    assert!(help.contains("before the first write"));
    assert!(help.contains("zero writes"));
    assert!(help.contains("completed/failed/not-attempted"));
    assert!(help.contains("exits nonzero"));
}

#[test]
fn parse_cli_supports_list_rules_subcommand() {
    let args: AlertCliArgs = parse_cli_from(["grafana-util alert", "list-rules", "--json"]);
    assert_eq!(args.list_kind, Some(AlertListKind::Rules));
    assert!(args.json);
    assert!(!args.text);
    assert!(!args.csv);
    assert!(!args.yaml);
    assert_eq!(args.org_id, None);
    assert!(!args.all_orgs);
}

#[test]
fn parse_cli_supports_list_alert_output_formats() {
    fn assert_output_mode(args: &AlertCliArgs, mode: &str) {
        match mode {
            "text" => {
                assert!(args.text);
                assert!(!args.table);
                assert!(!args.csv);
                assert!(!args.json);
                assert!(!args.yaml);
            }
            "table" => {
                assert!(args.table);
                assert!(!args.text);
                assert!(!args.csv);
                assert!(!args.json);
                assert!(!args.yaml);
            }
            "csv" => {
                assert!(args.csv);
                assert!(!args.text);
                assert!(!args.table);
                assert!(!args.json);
                assert!(!args.yaml);
            }
            "json" => {
                assert!(args.json);
                assert!(!args.text);
                assert!(!args.table);
                assert!(!args.csv);
                assert!(!args.yaml);
            }
            "yaml" => {
                assert!(args.yaml);
                assert!(!args.text);
                assert!(!args.table);
                assert!(!args.csv);
                assert!(!args.json);
            }
            other => panic!("unexpected output mode {other}"),
        }
    }

    let cases = vec![
        (
            vec![
                "grafana-util alert",
                "list-rules",
                "--output-format",
                "text",
            ],
            AlertListKind::Rules,
            "text",
        ),
        (
            vec![
                "grafana-util alert",
                "list-contact-points",
                "--output-format",
                "yaml",
            ],
            AlertListKind::ContactPoints,
            "yaml",
        ),
        (
            vec!["grafana-util alert", "list-mute-timings", "--csv"],
            AlertListKind::MuteTimings,
            "csv",
        ),
        (
            vec!["grafana-util alert", "list-templates", "--json"],
            AlertListKind::Templates,
            "json",
        ),
    ];

    for (argv, kind, mode) in cases {
        let args: AlertCliArgs = parse_cli_from(argv);
        assert_eq!(args.list_kind, Some(kind));
        assert_output_mode(&args, mode);
    }
}

#[test]
fn parse_cli_supports_list_rules_output_format_yaml() {
    let args: AlertCliArgs = parse_cli_from([
        "grafana-util alert",
        "list-rules",
        "--output-format",
        "yaml",
    ]);
    assert_eq!(args.list_kind, Some(AlertListKind::Rules));
    assert!(args.yaml);
    assert!(!args.table);
    assert!(!args.csv);
    assert!(!args.json);
}

#[test]
fn parse_cli_supports_list_rules_output_format_csv() {
    let args: AlertCliArgs =
        parse_cli_from(["grafana-util alert", "list-rules", "--output-format", "csv"]);
    assert_eq!(args.list_kind, Some(AlertListKind::Rules));
    assert!(args.csv);
    assert!(!args.table);
    assert!(!args.json);
    assert!(!args.text);
    assert!(!args.yaml);
}

#[test]
fn parse_cli_supports_list_rules_org_routing_flags() {
    let org_args: AlertCliArgs = parse_cli_from([
        "grafana-util alert",
        "list-rules",
        "--org-id",
        "7",
        "--json",
    ]);
    assert_eq!(org_args.org_id, Some(7));
    assert!(!org_args.all_orgs);

    let all_orgs_args: AlertCliArgs =
        parse_cli_from(["grafana-util alert", "list-rules", "--all-orgs", "--json"]);
    assert_eq!(all_orgs_args.org_id, None);
    assert!(all_orgs_args.all_orgs);
}

#[test]
fn parse_cli_rejects_list_rules_org_id_with_all_orgs() {
    let error = root_command()
        .try_get_matches_from([
            "grafana-util alert",
            "list-rules",
            "--org-id",
            "7",
            "--all-orgs",
        ])
        .unwrap_err();
    assert!(error.to_string().contains("--org-id"));
    assert!(error.to_string().contains("--all-orgs"));
}

#[test]
fn help_mentions_list_org_routing_flags() {
    let help = render_alert_subcommand_help(&["list-rules"]);
    assert!(help.contains("--org-id"));
    assert!(help.contains("--all-orgs"));
    assert!(help.contains("This requires Basic auth."));
}

#[test]
fn help_mentions_list_output_formats() {
    let help = render_alert_subcommand_help(&["list-rules"]);
    assert!(help.contains("--text"));
    assert!(help.contains("--table"));
    assert!(help.contains("--csv"));
    assert!(help.contains("--json"));
    assert!(help.contains("--yaml"));
    assert!(help.contains("Use text, table, csv, json, or yaml."));
}
