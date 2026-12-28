use crate::common::{message, Result};
use crate::dashboard::{validate, DashboardImportInputFormat, ImportArgs};
use serde_json::Value;
use std::fs;
use std::io::Write;
use std::path::Path;

fn parent(dir: &Path) -> &Path {
    dir.parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
}

pub(super) fn shell_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

fn safe_shell_quote(value: &str) -> Option<String> {
    if value.chars().any(char::is_control) {
        return None;
    }
    Some(shell_quote(value))
}

fn append_profile(command: &mut String, args: &ImportArgs) -> Option<()> {
    if let Some(profile) = &args.common.profile {
        command.push_str(&format!(" --profile={}", safe_shell_quote(profile)?));
    }
    Some(())
}

pub(super) fn routed_recovery_preview(args: &ImportArgs, dir: &Path) -> Option<String> {
    let path = dir.join("orgs").canonicalize().ok()?;
    let mut command = format!(
        "grafana-util dashboard import --input-dir {} --input-format raw --use-export-org --update-existing-only --dry-run",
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
    let path = dir
        .join(if v2 { "resource-v2/objects" } else { "raw" })
        .canonicalize()
        .ok()?;
    let mut command = format!(
        "grafana-util dashboard import --input-dir {} --update-existing-only --dry-run",
        safe_shell_quote(path.to_str()?)?
    );
    append_profile(&mut command, args)?;
    if let Some(org_id) = requested_org_id {
        command.push_str(&format!(" --org-id {org_id}"));
    }
    if v2 {
        let namespace = args
            .resource_namespace
            .as_deref()
            .unwrap_or("default")
            .trim();
        command.push_str(&format!(
            " --input-format resource-v2 --resource-namespace={}",
            safe_shell_quote(namespace)?
        ));
    } else {
        command.push_str(" --input-format raw");
    }
    Some(command)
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
    if dir.file_name().is_none() || dir.try_exists()? || dir.is_symlink() {
        return Err(message(format!(
            "--backup-dir requires a new directory: {}",
            dir.display()
        )));
    }
    let base = parent(dir).canonicalize().map_err(|err| {
        message(format!(
            "Cannot access --backup-dir parent for {}: {err}",
            dir.display()
        ))
    })?;
    if !base.is_dir() || base.starts_with(args.input_dir.canonicalize()?) {
        return Err(message(
            "--backup-dir needs an existing parent outside the import source.",
        ));
    }
    Ok(())
}

#[cfg(unix)]
pub(super) fn sync_dir(path: &Path) -> std::io::Result<()> {
    fs::File::open(path)?.sync_all()
}

fn write_json(path: &Path, document: &Value) -> Result<()> {
    write_private(path, &serde_json::to_vec_pretty(document)?)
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
        .tempdir_in(parent(dir))?)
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
        sync_dir(parent(dir))?;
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
        eprintln!("No existing dashboards to back up.");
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
    let count = write().map_err(|err| {
        err.with_context(format!(
            "Cannot complete dashboard backup in {}. No dashboard writes attempted. Inspect any remaining backup directory and retry with a new --backup-dir",
            dir.display()
        ))
    })?;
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
    fn recovery_preview_quotes_path_and_preserves_target_without_credentials() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("backup ' $(touch nope)");
        fs::create_dir_all(dir.join("raw")).unwrap();
        fs::create_dir_all(dir.join("resource-v2/objects")).unwrap();
        let mut args =
            crate::dashboard::dashboard_rust_tests::make_import_args(temp.path().to_path_buf());
        args.org_id = Some(42);
        args.common.profile = Some("stage ' $(touch nope)".into());
        args.common.api_token = Some("secret-token".into());
        args.common.url = "https://user:secret@example.test".into();
        let classic = recovery_preview(&args, &dir, false, Some(42)).unwrap();
        assert!(classic.contains("--profile='stage '\\'' $(touch nope)'"));
        assert!(classic.contains("'\\''"));
        assert!(classic.contains("--org-id 42 --input-format raw"));
        assert!(!classic.contains("secret"));
        let implicit_org = recovery_preview(&args, &dir, false, None).unwrap();
        assert!(!implicit_org.contains("--org-id"));
        let default_namespace = recovery_preview(&args, &dir, true, None).unwrap();
        assert!(default_namespace.contains("--resource-namespace='default'"));
        args.resource_namespace = Some("ns ' one".into());
        let v2 = recovery_preview(&args, &dir, true, None).unwrap();
        assert!(v2.contains("--profile='stage '\\'' $(touch nope)'"));
        assert!(v2.contains("--input-format resource-v2 --resource-namespace='ns '\\'' one'"));
        assert!(!v2.contains("secret"));
        args.resource_namespace = Some("ns\nother".into());
        assert!(recovery_preview(&args, &dir, true, None).is_none());
        args.common.profile = Some("stage\nother".into());
        assert!(recovery_preview(&args, &dir, false, None).is_none());
        args.common.profile = None;
        let unsafe_dir = temp.path().join("backup\nother");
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
        assert!(command.contains("--profile='stage '\\'' one'"));
        assert!(!command.contains("secret"));
        args.common.profile = Some("stage\x1b[2J".into());
        assert!(routed_recovery_preview(&args, &dir).is_none());
    }
}
