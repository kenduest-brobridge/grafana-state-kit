use crate::common::{backup_parent, message, safe_shell_quote, Result};
use crate::dashboard::{validate, DashboardImportInputFormat, ImportArgs};
use serde_json::Value;
use std::fs;
use std::io::Write;
use std::path::Path;

fn append_profile(command: &mut String, args: &ImportArgs) -> Option<()> {
    if let Some(profile) = &args.common.profile {
        command.push_str(&format!(" --profile={}", safe_shell_quote(profile)?));
    }
    Some(())
}

pub(super) fn routed_recovery_preview(args: &ImportArgs, dir: &Path) -> Option<String> {
    let path = dir.join("orgs").canonicalize().ok()?;
    let mut command = format!(
        "grafana-util dashboard restore {} --use-export-org",
        safe_shell_quote(path.to_str()?)?
    );
    append_profile(&mut command, args)?;
    Some(command)
}

fn recovery_preview(
    args: &ImportArgs,
    dir: &Path,
    v2: bool,
    requested_org_id: Option<i64>,
) -> Option<String> {
    let path = dir.canonicalize().ok()?;
    let mut command = format!(
        "grafana-util dashboard restore {}",
        safe_shell_quote(path.to_str()?)?
    );
    append_profile(&mut command, args)?;
    if v2 {
        let namespace = args
            .resource_namespace
            .as_deref()
            .unwrap_or("default")
            .trim();
        command.push_str(&format!(
            " --resource-namespace={}",
            safe_shell_quote(namespace)?
        ));
    } else if let Some(org_id) = requested_org_id {
        command.push_str(&format!(" --org-id {org_id}"));
    }
    Some(command)
}

pub(in crate::dashboard) fn select_destination(args: &mut ImportArgs) -> Result<()> {
    if !args.dry_run
        && (args.replace_existing || args.update_existing_only)
        && args.backup_dir.is_none()
        && !(args.use_export_org && (args.interactive || args.create_missing_orgs))
    {
        args.backup_dir = Some(crate::common::automatic_backup_dir(&args.input_dir)?);
    }
    Ok(())
}

pub(super) fn check_destination(args: &ImportArgs) -> Result<()> {
    if !args.use_export_org
        && (args.input_dir.join("orgs").join(ORG_MARKER).is_file()
            || args.input_dir.join(ORG_MARKER).is_file())
    {
        return Err(message("This recovery copy contains multiple organization scopes. Preview the orgs/ directory with --use-export-org --update-existing-only --dry-run."));
    }
    let Some(dir) = &args.backup_dir else {
        return Ok(());
    };
    crate::common::check_backup_destination(&args.input_dir, dir)
}

#[cfg(unix)]
pub(super) fn sync_dir(path: &Path) -> std::io::Result<()> {
    fs::File::open(path)?.sync_all()
}

fn write_json(path: &Path, document: &Value) -> Result<()> {
    let bytes = serde_json::to_vec_pretty(document)?;
    write_private(path, &bytes)?;
    verify_backup(path, &bytes)
}

fn verify_backup(path: &Path, expected: &[u8]) -> Result<()> {
    if fs::read(path)? != expected {
        return Err(message(format!(
            "Dashboard backup failed readback verification: {}",
            path.display()
        )));
    }
    Ok(())
}

pub(super) fn write_private(path: &Path, bytes: &[u8]) -> Result<()> {
    let mut options = fs::OpenOptions::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.create_new(true).write(true).open(path)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    Ok(())
}

pub(super) fn staging(dir: &Path) -> Result<tempfile::TempDir> {
    let mut staging = tempfile::Builder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        staging.permissions(fs::Permissions::from_mode(0o700));
    }
    Ok(staging
        .prefix(".dashboard-backup-")
        .tempdir_in(backup_parent(dir))?)
}

pub(super) fn publish(staged: tempfile::TempDir, dir: &Path, lane: &str) -> Result<()> {
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
        sync_dir(staged.path())?;
    }
    builder.create(dir)?;
    let destination = dir.join(lane);
    if let Some(outer) = destination.parent().filter(|p| *p != dir) {
        builder.create(outer)?;
    }
    fs::rename(staged.path(), &destination)?;
    let _ = staged.keep();
    #[cfg(unix)]
    {
        if let Some(outer) = destination.parent().filter(|p| *p != dir) {
            sync_dir(outer)?;
        }
        sync_dir(dir)?;
        sync_dir(backup_parent(dir))?;
    }
    Ok(())
}

const ORG_MARKER: &str = ".grafana-util-org-recovery";

pub(super) fn publish_orgs(
    staged: tempfile::TempDir,
    dir: &Path,
    orgs: Vec<Value>,
    count: usize,
) -> Result<()> {
    // Keep the recovery root out of the single-organization recursive loader.
    write_json(&staged.path().join(ORG_MARKER), &Value::Array(orgs.clone()))?;
    write_json(
        &staged
            .path()
            .join(crate::dashboard::EXPORT_METADATA_FILENAME),
        &serde_json::json!({
            "kind":crate::dashboard::ROOT_INDEX_KIND, "schemaVersion":crate::dashboard::TOOL_SCHEMA_VERSION,
            "variant":"root","scopeKind":"all-orgs-root","indexFile":ORG_MARKER,
            "dashboardCount":count,"orgCount":orgs.len(),"orgs":orgs
        }),
    )?;
    publish(staged, dir, "orgs")
}

pub(super) fn stage_org(root: &Path, id: i64, name: &str, documents: &[Value]) -> Result<()> {
    let org = root.join(format!("org_{id}"));
    let raw = org.join("raw");
    fs::create_dir(&org)?;
    fs::create_dir(&raw)?;
    let mut index = Vec::new();
    for (i, doc) in documents.iter().enumerate() {
        let file = format!("{:06}.json", i + 1);
        let path = raw.join(&file);
        validate::validate_dashboard_import_document(doc, &path, false, None)?;
        write_json(&path, doc)?;
        index.push(serde_json::json!({
            "uid":doc["dashboard"]["uid"],"title":doc["dashboard"]["title"],
            "path":file,"format":"grafana-web-import-preserve-uid","org":name,"orgId":id.to_string()
        }));
    }
    write_json(&raw.join("index.json"), &Value::Array(index))?;
    #[cfg(unix)]
    {
        sync_dir(&raw)?;
        sync_dir(&org)?;
    }
    Ok(())
}

pub(super) fn save<'a>(
    args: &ImportArgs,
    documents: impl Iterator<Item = &'a Value>,
    requested_org_id: Option<i64>,
) -> Result<()> {
    let Some(dir) = &args.backup_dir else {
        return Ok(());
    };
    let mut documents = documents.peekable();
    if documents.peek().is_none() {
        eprintln!("No dashboard overwrites to back up.");
        return Ok(());
    }
    let v2 = args.input_format == DashboardImportInputFormat::ResourceV2;
    let write = || -> Result<usize> {
        let staged = staging(dir)?;
        let mut count = 0;
        for document in documents {
            count += 1;
            let path = staged.path().join(format!("{count:06}.json"));
            if !v2 {
                validate::validate_dashboard_import_document(document, &path, false, None)?;
            }
            write_json(&path, document)?;
        }
        if v2 && super::resource_v2::discover_dashboard_v2_resources(staged.path())?.len() != count
        {
            return Err(message(
                "Some v2 dashboards cannot be read back for recovery.",
            ));
        }
        publish(staged, dir, if v2 { "resource-v2/objects" } else { "raw" })?;
        Ok(count)
    };
    let count = write().map_err(|err| crate::common::backup_failure(dir, err))?;
    if dir
        .to_str()
        .is_some_and(|path| !path.chars().any(char::is_control))
    {
        eprintln!("Saved {count} existing dashboards to {}", dir.display());
    } else {
        eprintln!("Saved {count} existing dashboards to the backup directory.");
    }
    if let Some(command) = recovery_preview(args, dir, v2, requested_org_id) {
        eprintln!("To preview recovery, use the same Grafana connection and current organization (unless --org-id is shown):\n  {command}\nReview later changes before restoring; recovery does not delete newly created dashboards or restore permissions.");
    } else {
        eprintln!("To preview recovery, use dashboard import --update-existing-only --dry-run with the backup directory and the same Grafana connection and organization; specify the original resource namespace for v2.");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backup_failure_never_redirects_to_another_directory() {
        let temp = tempfile::tempdir().unwrap();
        let mut args =
            crate::dashboard::dashboard_rust_tests::make_import_args(temp.path().to_path_buf());
        args.backup_dir = Some(temp.path().join("missing/before"));
        let error = save(&args, std::iter::once(&Value::Null), None)
            .unwrap_err()
            .to_string();
        assert!(error.contains("--backup-dir ../before-retry"));
        assert!(error.contains("No Grafana writes attempted"));
        assert_eq!(temp.path().read_dir().unwrap().count(), 0);
    }

    #[test]
    fn backup_readback_rejects_changed_or_missing_files() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("backup.json");
        write_json(&path, &serde_json::json!({})).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o077, 0);
        }
        fs::write(&path, b"[]").unwrap();
        assert!(verify_backup(&path, b"{}").is_err());
        fs::remove_file(&path).unwrap();
        assert!(verify_backup(&path, b"{}").is_err());
    }

    #[test]
    fn recovery_preview_quotes_path_and_preserves_target_without_credentials() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("備份 ' $(touch nope)");
        fs::create_dir_all(dir.join("raw")).unwrap();
        fs::create_dir_all(dir.join("resource-v2/objects")).unwrap();
        let mut args =
            crate::dashboard::dashboard_rust_tests::make_import_args(temp.path().to_path_buf());
        args.org_id = Some(42);
        args.common.profile = Some("stage ' $(touch nope)".into());
        args.common.api_token = Some("secret-token".into());
        args.common.url = "https://user:secret@example.test".into();
        let classic = recovery_preview(&args, &dir, false, Some(42)).unwrap();
        let profile = format!(
            "--profile={}",
            safe_shell_quote("stage ' $(touch nope)").unwrap()
        );
        assert!(classic.contains(&profile));
        let path = dir.canonicalize().unwrap();
        assert!(classic.contains(&safe_shell_quote(path.to_str().unwrap()).unwrap()));
        assert!(classic.starts_with("grafana-util dashboard restore "));
        assert!(classic.contains("--org-id 42"));
        assert!(!classic.contains("secret"));
        let implicit_org = recovery_preview(&args, &dir, false, None).unwrap();
        assert!(!implicit_org.contains("--org-id"));
        let default_namespace = recovery_preview(&args, &dir, true, None).unwrap();
        assert!(default_namespace.contains("--resource-namespace='default'"));
        args.resource_namespace = Some("ns ' one".into());
        let v2 = recovery_preview(&args, &dir, true, None).unwrap();
        assert!(v2.contains(&profile));
        assert!(v2.contains(&format!(
            "--resource-namespace={}",
            safe_shell_quote("ns ' one").unwrap()
        )));
        assert!(!v2.contains("--org-id"));
        assert!(!v2.contains("secret"));
        args.resource_namespace = Some("ns\nother".into());
        assert!(recovery_preview(&args, &dir, true, None).is_none());
        args.common.profile = Some("stage\nother".into());
        assert!(recovery_preview(&args, &dir, false, None).is_none());
        args.common.profile = None;
        let unsafe_dir = temp.path().join("backup\u{2028}other");
        fs::create_dir_all(unsafe_dir.join("raw")).unwrap();
        assert!(recovery_preview(&args, &unsafe_dir, false, None).is_none());
    }

    #[test]
    fn routed_recovery_preserves_profile_and_rejects_control_characters() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("backup ' $(touch nope)");
        fs::create_dir_all(dir.join("orgs")).unwrap();
        let mut args =
            crate::dashboard::dashboard_rust_tests::make_import_args(temp.path().to_path_buf());
        args.common.profile = Some("stage ' one".into());
        args.common.api_token = Some("secret-token".into());
        let command = routed_recovery_preview(&args, &dir).unwrap();
        assert!(command.contains("--use-export-org"));
        assert!(command.contains(&format!(
            "--profile={}",
            safe_shell_quote("stage ' one").unwrap()
        )));
        assert!(!command.contains("secret"));
        args.common.profile = Some("stage\x1b[2J".into());
        assert!(routed_recovery_preview(&args, &dir).is_none());
    }
}
