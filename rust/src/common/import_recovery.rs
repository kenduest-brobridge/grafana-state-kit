use super::{
    automatic_backup_dir, backup_failure, backup_parent, check_backup_destination, message, Result,
};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::fs;
use std::io::Write;
use std::path::{Component, Path, PathBuf};

pub(crate) fn import_digest(evidence: &Value) -> Result<String> {
    Ok(format!(
        "{:x}",
        Sha256::digest(serde_json::to_vec(evidence)?)
    ))
}

pub(crate) fn check_import_digest(expected: Option<&str>, actual: &str) -> Result<()> {
    if expected.is_some_and(|digest| digest != actual) {
        return Err(message("Import input or destination changed since preview. Run --dry-run again before writing."));
    }
    Ok(())
}

pub(crate) fn safe_origin(url: &str) -> String {
    reqwest::Url::parse(url)
        .ok()
        .filter(|u| matches!(u.scheme(), "http" | "https") && u.has_host())
        .map(|u| {
            let mut origin = u.origin().ascii_serialization();
            if u.path() != "/" {
                let digest = Sha256::digest(format!("{origin}{}", u.path().trim_end_matches('/')));
                let route = format!("{digest:x}");
                origin.push_str(" (path omitted) route=");
                origin.push_str(&route[..12]);
            }
            origin
        })
        .unwrap_or_else(|| "<unavailable>".into())
}

fn target_line(domain: &str, url: &str, org: &str, counts: &str) -> String {
    let origin = safe_origin(url);
    let scope = org.escape_debug();
    format!("Write target: {domain} server={origin} org={scope} {counts}")
}

pub(crate) fn report_import_target(domain: &str, url: &str, org: &str, counts: &str) {
    super::import_receipts::set_origin(&safe_origin(url));
    eprintln!("{}", target_line(domain, url, org, counts));
}

// Paths are relative to a newly created, private root. Never reuse a prior backup.
pub(crate) fn write_recovery_bundle(
    source: &Path,
    custom: Option<&Path>,
    files: &[(PathBuf, Value)],
) -> Result<PathBuf> {
    if files.is_empty()
        || files.iter().any(|(path, _)| {
            path.file_name().is_none()
                || !path.components().all(|c| matches!(c, Component::Normal(_)))
        })
    {
        return Err(message(
            "Expected recovery files with relative paths beneath the backup directory.",
        ));
    }
    let dir = match custom {
        Some(path) => path.to_path_buf(),
        None => automatic_backup_dir(source)?,
    };
    check_backup_destination(source, &dir)?;
    save_bundle(&dir, files).map_err(|err| backup_failure(&dir, err))?;
    Ok(dir)
}

fn save_bundle(dir: &Path, files: &[(PathBuf, Value)]) -> Result<()> {
    let mut builder = fs::DirBuilder::new();
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
        builder.mode(0o700);
        options.mode(0o600);
    }
    builder.create(dir)?;
    builder.recursive(true);
    for (relative, value) in files {
        let path = dir.join(relative);
        let parent = backup_parent(&path);
        builder.create(parent)?;
        let mut bytes = serde_json::to_vec_pretty(value)?;
        bytes.push(b'\n');
        let mut file = options.open(&path)?;
        file.write_all(&bytes)?;
        file.sync_all()?;
        if fs::read(&path)? != bytes {
            return Err(message(
                "Recovery file readback did not match the original data.",
            ));
        }
        #[cfg(unix)]
        for folder in parent.ancestors().take_while(|p| *p != dir) {
            fs::File::open(folder)?.sync_all()?;
        }
    }
    #[cfg(unix)]
    {
        fs::File::open(dir)?.sync_all()?;
        fs::File::open(backup_parent(dir))?.sync_all()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn target_omits_credentials_and_subpaths() {
        let line = target_line(
            "team",
            "https://a:b@example.invalid:8134/key?secret=1#part",
            "2\n",
            "update=1",
        );
        assert!(line.starts_with(
            "Write target: team server=https://example.invalid:8134 (path omitted) route="
        ));
        assert!(line.ends_with(" org=2\\n update=1"));
        assert_eq!(
            line,
            target_line(
                "team",
                "https://example.invalid:8134/key/",
                "2\n",
                "update=1"
            )
        );
        assert_ne!(
            line,
            target_line(
                "team",
                "https://example.invalid:8134/other",
                "2\n",
                "update=1"
            )
        );
        assert!(!line.contains("key") && !line.contains("secret"));
        assert_eq!(
            target_line("team", "https://example.invalid/", "2", "update=1"),
            "Write target: team server=https://example.invalid org=2 update=1"
        );
        assert!(!target_line("team", "secret", "1", "update=1").contains("secret"));
    }

    #[test]
    fn private_bundle_preserves_existing_backups_and_rejects_escape() {
        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join("source");
        fs::create_dir(&source).unwrap();
        let files = [(PathBuf::from("org_1/teams.json"), json!({"records":[]}))];
        let dir = write_recovery_bundle(&source, None, &files).unwrap();
        assert!(dir.starts_with(temp.path().canonicalize().unwrap()));
        let path = dir.join(&files[0].0);
        assert!(write_recovery_bundle(&source, Some(&dir), &files).is_err());
        assert!(write_recovery_bundle(&source, Some(&source.join("bad")), &files).is_err());
        assert!(write_recovery_bundle(&source, None, &[("../bad".into(), Value::Null)]).is_err());
        assert_eq!(
            serde_json::from_slice::<Value>(&fs::read(&path).unwrap()).unwrap(),
            files[0].1
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            for entry in [&dir, path.parent().unwrap(), &path] {
                assert_eq!(fs::metadata(entry).unwrap().permissions().mode() & 0o077, 0);
            }
        }
    }
}
