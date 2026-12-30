use crate::common::safe_shell_quote;
use crate::dashboard::{
    DashboardImportInputFormat, ImportArgs, DEFAULT_IMPORT_MESSAGE, DEFAULT_TIMEOUT,
};
use std::path::Path;

#[derive(Clone, Copy)]
enum NextStep<'a> {
    Write(&'a str),
    MissingPreview,
    Diff,
    OrgPreview,
}

pub(super) fn suggest(args: &ImportArgs, token: Option<String>) {
    if let Some(command) = token.and_then(|token| command(args, NextStep::Write(&token))) {
        eprintln!("After review, run in the same directory with the same profile or environment (credentials and URL omitted):\n  {command}");
    }
}

pub(super) fn suggest_missing(original: &ImportArgs, resolved: &ImportArgs, count: usize) {
    if count == 0 || !original.update_existing_only {
        return;
    }
    if let Some(command) = missing_command(original, resolved) {
        eprintln!("Missing dashboards ({count}) are skipped. Preview creation from the same directory with the same connection settings (credentials and URL omitted):\n  {command}");
    } else {
        eprintln!("Missing dashboards ({count}) are skipped. Use dashboard import --missing-only --dry-run with the same input and target to preview creation.");
    }
}

fn missing_command(original: &ImportArgs, resolved: &ImportArgs) -> Option<String> {
    // Removing a Classic-only guard must not switch a mixed export to resource-v2.
    let mut preview = selected_input(original, resolved)?;
    preview.require_matching_folder_path = false;
    command(&preview, NextStep::MissingPreview)
}

pub(super) fn suggest_after_stop(
    original: &ImportArgs,
    resolved: &ImportArgs,
    source: Option<&Path>,
) {
    eprintln!("Verify the interrupted write against Grafana before retrying or restoring. Compare the original input and any backup separately.");
    if let Some(command) = recovery_command(original, resolved, source) {
        eprintln!("Review the input in the same directory and organization with the same connection settings (URL and credentials omitted):\n  {command}");
    }
}

fn selected_input(original: &ImportArgs, resolved: &ImportArgs) -> Option<ImportArgs> {
    // Pin the selected lane. A fresh auto probe might choose the other representation.
    let mut args = original.clone();
    // Only reuse a lane inside the export, never a single file's staging directory.
    if resolved.input_dir.starts_with(&original.input_dir) {
        args.input_dir.clone_from(&resolved.input_dir);
    }
    args.input_format = resolved.input_format;
    args.resource_namespace = match args.input_format {
        DashboardImportInputFormat::ResourceV2 => Some(
            resolved
                .resource_namespace
                .as_deref()
                .unwrap_or("default")
                .trim()
                .to_owned(),
        ),
        DashboardImportInputFormat::Auto => return None,
        _ => None,
    };
    Some(args)
}

fn recovery_command(
    original: &ImportArgs,
    resolved: &ImportArgs,
    source: Option<&Path>,
) -> Option<String> {
    let mut args = selected_input(original, resolved)?;
    if let Some(path) = source {
        args.input_dir = path.to_owned();
    }
    // Dashboard diff has no --org-id. Never suggest comparing a different organization.
    let next = if args.org_id.is_some() {
        NextStep::OrgPreview
    } else {
        NextStep::Diff
    };
    command(&args, next)
}

// Build from the original typed options, never argv, resolved credentials or staging paths.
fn command(args: &ImportArgs, next: NextStep<'_>) -> Option<String> {
    let diff = matches!(next, NextStep::Diff);
    let mut words = vec![if diff {
        "grafana-util dashboard diff".to_owned()
    } else {
        "grafana-util dashboard import".to_owned()
    }];
    let mut option = |flag: &str, value: &str| -> Option<()> {
        words.push(format!("--{flag}={}", safe_shell_quote(value)?));
        Some(())
    };
    option("input-dir", args.input_dir.to_str()?)?;
    if let Some(profile) = &args.common.profile {
        option("profile", profile)?;
    }
    if let Some(id) = args.org_id {
        option("org-id", &id.to_string())?;
    }
    if args.common.timeout != DEFAULT_TIMEOUT {
        option("timeout", &args.common.timeout.to_string())?;
    }
    match args.input_format {
        DashboardImportInputFormat::Auto => (),
        DashboardImportInputFormat::Raw => option("input-format", "raw")?,
        DashboardImportInputFormat::ResourceV2 => option("input-format", "resource-v2")?,
        DashboardImportInputFormat::Provisioning => option("input-format", "provisioning")?,
    }
    if let Some(namespace) = &args.resource_namespace {
        option("resource-namespace", namespace)?;
    }
    if let Some(uid) = &args.import_folder_uid {
        option("import-folder-uid", uid)?;
    }
    if let Some(version) = args.target_schema_version.filter(|_| !diff) {
        option("target-schema-version", &version.to_string())?;
    }
    for mapping in &args.map_datasource {
        option("map-datasource", mapping)?;
    }
    if matches!(next, NextStep::Write(_)) {
        if args.import_message != DEFAULT_IMPORT_MESSAGE {
            option("import-message", &args.import_message)?;
        }
        if let Some(backup) = &args.backup_dir {
            option("backup-dir", backup.to_str()?)?;
        }
    }
    if matches!(next, NextStep::Write(_) | NextStep::OrgPreview) {
        if args.replace_existing {
            words.push("--overwrite".into());
        }
        if args.update_existing_only {
            words.push("--update-existing-only".into());
        }
        if args.missing_only {
            words.push("--missing-only".into());
        }
    }
    for (enabled, flag) in [
        (!diff && args.ensure_folders, "--ensure-folders"),
        (
            !diff && args.require_matching_folder_path,
            "--require-matching-folder-path",
        ),
        (
            !diff && args.require_matching_export_org,
            "--require-matching-export-org",
        ),
        (!diff && args.strict_schema, "--strict-schema"),
        (args.common.verify_ssl, "--verify-ssl"),
        (args.common.prompt_password, "--prompt-password"),
        (args.common.prompt_token, "--prompt-token"),
    ] {
        if enabled {
            words.push(flag.to_owned());
        }
    }
    match next {
        NextStep::Write(token) => {
            if !args.replace_existing {
                words.push("--yes".into());
            }
            words.push(format!("--if-match {token}"));
        }
        NextStep::MissingPreview => words.push("--missing-only --dry-run".into()),
        NextStep::OrgPreview => words.push("--dry-run".into()),
        NextStep::Diff if args.input_format != DashboardImportInputFormat::ResourceV2 => {
            words.push("--ignore-version".into());
        }
        NextStep::Diff => (),
    }
    let line = words.join(" ");
    (!line.chars().any(char::is_control)).then_some(line)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dashboard::{DashboardCliArgs, DashboardCommand};
    use clap::Parser;

    #[test]
    fn classic_recovery_uses_original_file_and_missing_preview_pins_selected_lane() {
        let mut original =
            crate::dashboard::dashboard_rust_tests::make_import_args("one.json".into());
        original.input_format = DashboardImportInputFormat::Auto;
        original.update_existing_only = true;
        let mut resolved = original.clone();
        resolved.input_format = DashboardImportInputFormat::Raw;
        resolved.input_dir = "temporary-staging".into();
        let command = recovery_command(&original, &resolved, None).unwrap();
        assert!(command.contains("--input-dir='one.json'"), "{command}");
        assert!(!command.contains("temporary-staging"));

        original.input_dir = "mixed".into();
        original.require_matching_folder_path = true;
        resolved.input_dir = "mixed/raw".into();
        let command = missing_command(&original, &resolved).unwrap();
        assert!(command.contains("--input-dir='mixed/raw'"), "{command}");
        assert!(command.contains("--input-format='raw'"), "{command}");
        assert!(!command.contains("--require-matching-folder-path"));
    }

    #[test]
    fn interrupted_review_pins_format_and_omits_secrets_and_write_options() {
        let mut original =
            crate::dashboard::dashboard_rust_tests::make_import_args("export".into());
        original.input_format = DashboardImportInputFormat::Auto;
        original.common.profile = Some("dev".into());
        original.common.url = "https://secret.invalid".into();
        original.common.api_token = Some("secret".into());
        original.common.password = Some("secret".into());
        original.backup_dir = Some("secret".into());
        original.if_match = Some("secret".into());
        original.yes = true;
        original.replace_existing = true;
        original.map_datasource = vec!["old=new".into()];
        original.import_folder_uid = Some("folder".into());
        let mut resolved = original.clone();
        resolved.input_format = DashboardImportInputFormat::Raw;
        resolved.input_dir = "export/raw".into();
        resolved.org_id = Some(7);
        let line = recovery_command(&original, &resolved, None).unwrap();
        for expected in [
            "grafana-util dashboard diff --input-dir='export/raw'",
            "--profile='dev'",
            "--input-format='raw'",
            "--ignore-version",
            "--map-datasource='old=new'",
            "--import-folder-uid='folder'",
        ] {
            assert!(line.contains(expected), "{line}");
        }
        for forbidden in [
            "secret",
            "--yes",
            "--overwrite",
            "--org-id",
            "--backup-dir",
            "--if-match",
        ] {
            assert!(!line.contains(forbidden), "{line}");
        }
        resolved.input_format = DashboardImportInputFormat::ResourceV2;
        resolved.resource_namespace = Some("org-3".into());
        let line =
            recovery_command(&original, &resolved, Some(Path::new("user's file.json"))).unwrap();
        assert!(
            line.contains("--input-dir='user'\\''s file.json'"),
            "{line}"
        );
        assert!(line.contains("--input-format='resource-v2' --resource-namespace='org-3'"));
        assert!(!line.contains("--ignore-version"));
        assert!(recovery_command(&original, &resolved, Some(Path::new("unsafe\nfile"))).is_none());
        original.org_id = Some(3);
        resolved.input_format = DashboardImportInputFormat::Provisioning;
        let line = recovery_command(&original, &resolved, None).unwrap();
        assert!(line.starts_with("grafana-util dashboard import "));
        assert!(line.contains("--org-id='3'"));
        assert!(line.contains("--input-format='provisioning'"));
        assert!(!line.contains("--resource-namespace"));
        assert!(line.ends_with("--dry-run"));
        assert!(!line.contains("--yes"));
        assert!(!line.contains("secret"));
    }

    #[test]
    fn missing_preview_keeps_target_and_user_input_without_write_options() {
        let mut args =
            crate::dashboard::dashboard_rust_tests::make_import_args("one '$(date).json".into());
        args.common.profile = Some("stage".into());
        args.common.api_token = Some("token-secret".into());
        args.common.password = Some("password-secret".into());
        args.common.url = "https://secret.invalid".into();
        args.org_id = Some(7);
        args.update_existing_only = true;
        args.yes = true;
        args.dry_run = false;
        args.if_match = Some("a".repeat(64));
        args.import_message = "secret".into();
        args.backup_dir = Some("secret".into());
        let line = missing_command(&args, &args).unwrap();
        assert!(line.starts_with(&format!(
            "grafana-util dashboard import --input-dir={}",
            safe_shell_quote("one '$(date).json").unwrap()
        )));
        assert!(line.contains("--profile='stage' --org-id='7'"));
        assert!(line.ends_with("--missing-only --dry-run"));
        for forbidden in [
            "secret",
            "--yes",
            "--if-match",
            "--backup-dir",
            "--overwrite",
            "--update-existing-only",
        ] {
            assert!(!line.contains(forbidden), "{line}");
        }
        args.org_id = None;
        args.input_format = DashboardImportInputFormat::Auto;
        let mut resolved = args.clone();
        resolved.input_format = DashboardImportInputFormat::ResourceV2;
        resolved.resource_namespace = Some("org-7".into());
        resolved.input_dir = "temporary-staging".into();
        let line = missing_command(&args, &resolved).unwrap();
        assert!(line.contains("--resource-namespace='org-7'"));
        assert!(!line.contains("temporary-staging"));
        resolved.resource_namespace = Some("unsafe\nnamespace".into());
        assert!(missing_command(&args, &resolved).is_none());
    }

    #[test]
    fn replay_quotes_options_and_excludes_connection_secrets_and_review_flags() {
        let DashboardCommand::Import(mut args) = DashboardCliArgs::try_parse_from([
            "grafana-util",
            "import",
            "--dry-run",
            "--json",
            "--update-existing-only",
            "--input-dir",
            "one '$(date).json",
            "--profile",
            "dev",
            "--org-id",
            "7",
            "--map-datasource",
            "a=b",
            "--map-datasource",
            "c=d",
            "--strict-schema",
            "--target-schema-version",
            "39",
            "--require-matching-export-org",
        ])
        .unwrap()
        .command
        else {
            unreachable!()
        };
        args.common.url = "https://secret.invalid".into();
        args.common.api_token = Some("token-secret".into());
        args.common.password = Some("password-secret".into());
        let token = "a".repeat(64);
        let line = command(&args, NextStep::Write(&token)).unwrap();
        let input = format!(
            "--input-dir={}",
            safe_shell_quote("one '$(date).json").unwrap()
        );
        for expected in [
            input.as_str(),
            "--profile='dev'",
            "--org-id='7'",
            "--map-datasource='a=b' --map-datasource='c=d'",
            "--strict-schema",
            "--target-schema-version='39'",
            "--require-matching-export-org",
            "--update-existing-only",
            "--yes",
        ] {
            assert!(line.contains(expected), "{line}");
        }
        assert!(line.ends_with(&format!("--if-match {token}")));
        for forbidden in [
            "secret",
            "--dry-run",
            "--json",
            "--overwrite",
            "--backup-dir",
        ] {
            assert!(!line.contains(forbidden));
        }
        args.backup_dir = Some("./my backup".into());
        assert!(command(&args, NextStep::Write(&token))
            .unwrap()
            .contains("--backup-dir='./my backup'"));
        args.update_existing_only = false;
        args.replace_existing = true;
        let overwrite = command(&args, NextStep::Write(&token)).unwrap();
        assert!(overwrite.contains("--overwrite"));
        assert!(!overwrite.contains("--yes"));
        assert!(overwrite.ends_with(&format!("--if-match {token}")));
        args.input_dir = "unsafe\npath".into();
        assert!(command(&args, NextStep::Write(&token)).is_none());
    }
}
