use super::backup::shell_quote;
use crate::dashboard::{
    DashboardImportInputFormat, ImportArgs, DEFAULT_IMPORT_MESSAGE, DEFAULT_TIMEOUT,
};

pub(super) fn suggest(args: &ImportArgs, token: Option<String>) {
    if let Some(command) = token.and_then(|token| command(args, &token)) {
        eprintln!("After review, run in the same directory with the same profile or environment (credentials and URL omitted):\n  {command}");
    }
}

// Build from the original typed options, never argv, resolved credentials or staging paths.
fn command(args: &ImportArgs, token: &str) -> Option<String> {
    let mut words = vec!["grafana-util dashboard import".to_owned()];
    let mut option = |flag: &str, value: &str| {
        words.push(format!("--{flag}={}", shell_quote(value)));
    };
    option("input-dir", args.input_dir.to_str()?);
    if let Some(profile) = &args.common.profile {
        option("profile", profile);
    }
    if let Some(id) = args.org_id {
        option("org-id", &id.to_string());
    }
    if args.common.timeout != DEFAULT_TIMEOUT {
        option("timeout", &args.common.timeout.to_string());
    }
    match args.input_format {
        DashboardImportInputFormat::Auto => (),
        DashboardImportInputFormat::Raw => option("input-format", "raw"),
        DashboardImportInputFormat::ResourceV2 => option("input-format", "resource-v2"),
        DashboardImportInputFormat::Provisioning => option("input-format", "provisioning"),
    }
    if let Some(namespace) = &args.resource_namespace {
        option("resource-namespace", namespace);
    }
    if let Some(uid) = &args.import_folder_uid {
        option("import-folder-uid", uid);
    }
    if let Some(version) = args.target_schema_version {
        option("target-schema-version", &version.to_string());
    }
    if args.import_message != DEFAULT_IMPORT_MESSAGE {
        option("import-message", &args.import_message);
    }
    for mapping in &args.map_datasource {
        option("map-datasource", mapping);
    }
    let mut fallback = std::path::PathBuf::from(format!("./before-{}", &token[..12]));
    if args.backup_dir.is_none() {
        if let Ok(source) = args.input_dir.canonicalize() {
            if std::env::current_dir().ok()?.starts_with(&source) {
                fallback = source.parent()?.join(fallback.file_name()?);
            }
        }
        if fallback.try_exists().ok()? || fallback.is_symlink() {
            return None;
        }
    }
    let backup = args.backup_dir.as_deref().unwrap_or(&fallback);
    option("backup-dir", backup.to_str()?);
    for (enabled, flag) in [
        (args.replace_existing, "--replace-existing"),
        (args.update_existing_only, "--update-existing-only"),
        (args.ensure_folders, "--ensure-folders"),
        (
            args.require_matching_folder_path,
            "--require-matching-folder-path",
        ),
        (
            args.require_matching_export_org,
            "--require-matching-export-org",
        ),
        (args.strict_schema, "--strict-schema"),
        (args.common.verify_ssl, "--verify-ssl"),
        (args.common.prompt_password, "--prompt-password"),
        (args.common.prompt_token, "--prompt-token"),
    ] {
        if enabled {
            words.push(flag.to_owned());
        }
    }
    words.push(format!("--if-match {token}"));
    let line = words.join(" ");
    (!line.chars().any(char::is_control)).then_some(line)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dashboard::{DashboardCliArgs, DashboardCommand};
    use clap::Parser;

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
        let line = command(&args, &token).unwrap();
        for expected in [
            "--input-dir='one '\\''$(date).json'",
            "--profile='dev'",
            "--org-id='7'",
            "--map-datasource='a=b' --map-datasource='c=d'",
            "--strict-schema",
            "--target-schema-version='39'",
            "--require-matching-export-org",
            "--update-existing-only",
            "--backup-dir='./before-aaaaaaaaaaaa'",
        ] {
            assert!(line.contains(expected), "{line}");
        }
        assert!(line.ends_with(&format!("--if-match {token}")));
        for forbidden in ["secret", "--dry-run", "--json", "--replace-existing"] {
            assert!(!line.contains(forbidden));
        }
        args.input_dir = "unsafe\npath".into();
        assert!(command(&args, &token).is_none());
    }
}
