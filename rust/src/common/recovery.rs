use super::{message, GrafanaCliError, Result};
use serde::Deserialize;
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};

pub(crate) fn shell_quote(value: &str, powershell: bool) -> Option<String> {
    if value
        .chars()
        .any(|c| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}'))
    {
        return None;
    }
    // PowerShell also treats smart single quotes as string delimiters.
    if powershell && value.contains(['‘', '’', '‚', '‛']) {
        return None;
    }
    let apostrophe = if powershell { "''" } else { "'\\''" };
    Some(format!("'{}'", value.replace('\'', apostrophe)))
}

pub(crate) fn safe_shell_quote(value: &str) -> Option<String> {
    shell_quote(value, cfg!(windows))
}

#[derive(Deserialize)]
struct Preview {
    #[serde(rename = "ifMatch")]
    fingerprint: String,
}

// Stream past the report rows. Only the digest can affect the write command.
pub(crate) fn parse_preview_fingerprint(value: &str) -> std::result::Result<String, String> {
    let digest = if let Some(path) = value.strip_prefix('@') {
        if !Path::new(path).is_file() {
            return Err("Expected @PATH to a regular preview JSON file.".into());
        }
        let file = File::open(path).map_err(|e| format!("Cannot read preview JSON: {e}"))?;
        let mut reader = BufReader::new(file);
        // Serde can also decode a struct from a positional array.
        loop {
            let bytes = reader.fill_buf().map_err(|e| e.to_string())?;
            match bytes.first() {
                Some(b'{') => break,
                Some(b' ' | b'\n' | b'\r' | b'\t') => reader.consume(1),
                _ => return Err("Expected a preview JSON object.".into()),
            }
        }
        serde_json::from_reader::<_, Preview>(reader)
            .map_err(|_| "Expected preview JSON with one top-level ifMatch string.")?
            .fingerprint
    } else {
        value.to_owned()
    };
    if digest.len() != 64 || !digest.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err("Expected a SHA-256 fingerprint or @preview.json with a valid ifMatch.".into());
    }
    Ok(digest.to_ascii_lowercase())
}

const BACKUP_RETRY: &str = "Retry with a new directory under a writable parent outside the input, for example --backup-dir ../before-retry";

pub(crate) fn backup_failure(dir: &Path, error: GrafanaCliError) -> GrafanaCliError {
    error.with_context(format!(
        "Cannot back up to {dir:?}. No Grafana writes attempted for this batch. {BACKUP_RETRY}. Cause"
    ))
}

pub(crate) fn backup_parent(dir: &Path) -> &Path {
    dir.parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
}

fn canonical_source(source: &Path) -> Result<PathBuf> {
    source.canonicalize().map_err(|err| {
        GrafanaCliError::from(err).with_context(format!("Cannot access import source {source:?}"))
    })
}

pub(crate) fn check_backup_destination(source: &Path, dir: &Path) -> Result<()> {
    let source = canonical_source(source)?;
    let base = backup_parent(dir)
        .canonicalize()
        .map_err(|err| backup_failure(dir, err.into()))?;
    if !base.is_dir() || base.starts_with(source) {
        return Err(backup_failure(
            dir,
            message("The parent is not a directory or is inside the import source."),
        ));
    }
    if dir.file_name().is_none()
        || dir
            .try_exists()
            .map_err(|err| backup_failure(dir, err.into()))?
        || dir.is_symlink()
    {
        return Err(backup_failure(
            dir,
            message("The backup path is already in use or invalid."),
        ));
    }
    Ok(())
}

// Choose a fresh sibling without touching disk. Publication still uses exclusive creation.
pub(crate) fn automatic_backup_dir(source: &Path) -> Result<PathBuf> {
    let source = canonical_source(source)?;
    let mut root = source.as_path();
    for dir in source.ancestors().skip(1) {
        if dir.join("export-metadata.json").is_file() || dir.join("index.json").is_file() {
            root = dir;
        }
    }
    let parent = root.parent().ok_or_else(|| {
        message(format!(
            "Cannot choose a backup outside the input. {BACKUP_RETRY}."
        ))
    })?;
    Ok(parent.join(format!(
        "before-{}-{:08x}",
        chrono::Utc::now().format("%Y%m%dT%H%M%SZ"),
        rand::random::<u32>()
    )))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recovery_quotes_literal_arguments_for_both_shells() {
        let value = r"C:\備份 資料\team's $(date); & `test`";
        let posix = r"'C:\備份 資料\team'\''s $(date); & `test`'";
        let powershell = r"'C:\備份 資料\team''s $(date); & `test`'";
        assert_eq!(shell_quote(value, false).as_deref(), Some(posix));
        assert_eq!(shell_quote(value, true).as_deref(), Some(powershell));
        let expected = if cfg!(windows) { powershell } else { posix };
        assert_eq!(safe_shell_quote(value).as_deref(), Some(expected));
        for smart in ['‘', '’', '‚', '‛'] {
            let arg = format!("team{smart}; echo changed #");
            assert!(shell_quote(&arg, true).is_none());
            assert_eq!(shell_quote(&arg, false), Some(format!("'{arg}'")));
        }
        for control in [
            '\0', '\r', '\n', '\t', '\x1b', '\u{85}', '\u{2028}', '\u{2029}',
        ] {
            let arg = format!("team{control}next");
            assert!(shell_quote(&arg, false).is_none());
            assert!(shell_quote(&arg, true).is_none());
        }
    }

    #[cfg(windows)]
    #[test]
    #[ignore = "requires PowerShell 7"]
    fn recovery_powershell_preserves_a_single_literal_argument() {
        let path = r"C:\備份 資料\team's $(1+1); & `test`";
        let quoted = safe_shell_quote(path).unwrap();
        let output = std::process::Command::new("pwsh")
            .args(["-NoProfile", "-NonInteractive", "-Command"])
            .arg(format!(
                "[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false); \
                 function Show-Args {{ [Console]::Write(($args -join '|')) }}; \
                 Show-Args {quoted} --profile={quoted}"
            ))
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        assert_eq!(
            String::from_utf8(output.stdout).unwrap(),
            format!("{path}|--profile={path}")
        );
    }

    #[test]
    fn preview_file_requires_one_top_level_digest() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("review.json");
        let arg = format!("@{}", path.display());
        let digest = "ab".repeat(32);
        assert!(parse_preview_fingerprint(&arg).is_err());
        for document in [
            format!(r#"{{"nested":{{"ifMatch":"{digest}"}}}}"#),
            format!(r#"{{"ifMatch":"{digest}","ifMatch":"{digest}"}}"#),
            format!(r#"{{"ifMatch":"{digest}"}} trailing"#),
            r#"{"ifMatch":"invalid"}"#.into(),
            format!(r#"["{digest}"]"#),
        ] {
            std::fs::write(&path, document).unwrap();
            assert!(parse_preview_fingerprint(&arg).is_err());
        }
        std::fs::write(&path, format!(r#"{{"rows":[],"ifMatch":"{digest}"}}"#)).unwrap();
        assert_eq!(parse_preview_fingerprint(&arg).unwrap(), digest);
        assert_eq!(parse_preview_fingerprint(&digest).unwrap(), digest);
    }

    #[test]
    fn backup_destination_errors_distinguish_source_from_storage() {
        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join("source");
        let dir = temp.path().join("missing/before");
        let error = check_backup_destination(&source, &dir)
            .unwrap_err()
            .to_string();
        assert!(error.contains("Cannot access import source"));
        assert!(!error.contains("--backup-dir"));
        std::fs::create_dir(&source).unwrap();
        for invalid in [dir, source.join("nested"), source.clone()] {
            let error = check_backup_destination(&source, &invalid)
                .unwrap_err()
                .to_string();
            assert!(error.contains("--backup-dir ../before-retry"));
            assert_eq!(error.matches("--backup-dir").count(), 1);
        }
        assert_eq!(temp.path().read_dir().unwrap().count(), 1);
        assert_eq!(source.read_dir().unwrap().count(), 0);
    }

    #[test]
    fn automatic_backup_stays_outside_indexed_export() {
        let dir = tempfile::tempdir().unwrap();
        let raw = dir.path().join("export/raw/rules");
        std::fs::create_dir_all(&raw).unwrap();
        std::fs::write(dir.path().join("export/index.json"), "[]").unwrap();
        let backup = automatic_backup_dir(&raw).unwrap();
        assert_eq!(backup.parent().unwrap(), dir.path().canonicalize().unwrap());
        assert!(!backup.exists());
    }
}
