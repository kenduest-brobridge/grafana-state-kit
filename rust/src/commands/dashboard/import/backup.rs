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

pub(super) fn check_destination(args: &ImportArgs) -> Result<()> {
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
fn sync_dir(path: &Path) -> std::io::Result<()> {
    fs::File::open(path)?.sync_all()
}

pub(super) fn save<'a>(
    args: &ImportArgs,
    documents: impl Iterator<Item = &'a Value>,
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
        let mut builder = fs::DirBuilder::new();
        let mut staging = tempfile::Builder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
            builder.mode(0o700);
            staging.permissions(fs::Permissions::from_mode(0o700));
        }
        let staged = staging
            .prefix(".dashboard-backup-")
            .tempdir_in(parent(dir))?;
        let mut count = 0;
        for document in documents {
            count += 1;
            let path = staged.path().join(format!("{count:06}.json"));
            if !v2 {
                validate::validate_dashboard_import_document(document, &path, false, None)?;
            }
            let mut options = fs::OpenOptions::new();
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                options.mode(0o600);
            }
            let mut file = options.create_new(true).write(true).open(path)?;
            file.write_all(&serde_json::to_vec_pretty(document)?)?;
            file.sync_all()?;
        }
        if v2 && super::resource_v2::discover_dashboard_v2_resources(staged.path())?.len() != count
        {
            return Err(message(
                "Some v2 dashboards cannot be read back for recovery.",
            ));
        }
        #[cfg(unix)]
        sync_dir(staged.path())?;
        // Reserve the root exclusively and publish the complete lane in one rename.
        builder.create(dir)?;
        let lane = if v2 {
            builder.create(dir.join("resource-v2"))?;
            dir.join("resource-v2/objects")
        } else {
            dir.join("raw")
        };
        fs::rename(staged.path(), &lane)?;
        let _ = staged.keep();
        #[cfg(unix)]
        {
            if v2 {
                sync_dir(&dir.join("resource-v2"))?;
            }
            sync_dir(dir)?;
            sync_dir(parent(dir))?;
        }
        Ok(count)
    };
    let count = write().map_err(|err| {
        err.with_context(format!(
            "Cannot complete dashboard backup in {}. No dashboard writes attempted",
            dir.display()
        ))
    })?;
    eprintln!("Saved {count} existing dashboards to {}", dir.display());
    Ok(())
}
