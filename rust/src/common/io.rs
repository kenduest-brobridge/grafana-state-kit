use serde_json::Value;
use std::fs;
use std::io::{ErrorKind, Write};
use std::path::Path;

use super::{strip_ansi_codes, validation, Result};

/// Write user-facing rendered output to disk without ANSI color codes.
pub fn write_plain_output_file(path: &Path, output: &str) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let normalized = strip_ansi_codes(output).trim_end_matches('\n').to_string();
    fs::write(path, format!("{normalized}\n"))?;
    Ok(())
}

pub fn should_print_stdout(output_file: Option<&Path>, also_stdout: bool) -> bool {
    output_file.is_none() || also_stdout
}

/// Persist plain-text artifacts and optionally mirror them to stdout.
pub fn emit_plain_output(
    output: &str,
    output_file: Option<&Path>,
    also_stdout: bool,
) -> Result<()> {
    let normalized = output.trim_end_matches('\n');
    if normalized.is_empty() {
        return Ok(());
    }
    if let Some(path) = output_file {
        write_plain_output_file(path, normalized)?;
    }
    if should_print_stdout(output_file, also_stdout) {
        println!("{normalized}");
    }
    Ok(())
}

/// Load a JSON file and require the top-level value to be an object.
pub fn load_json_object_file(path: &Path, object_label: &str) -> Result<Value> {
    let raw = fs::read_to_string(path)?;
    let value: Value = serde_json::from_str(&raw)?;
    if !value.is_object() {
        return Err(validation(format!(
            "{object_label} file must contain a JSON object: {}",
            path.display()
        )));
    }
    Ok(value)
}

pub(crate) fn save_new_plan(path: &Path, document: &Value) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(path).map_err(|error| match error.kind() {
        ErrorKind::AlreadyExists => validation(format!(
            "Refusing to overwrite {}. Choose a new --save-plan path.",
            path.display()
        )),
        _ => error.into(),
    })?;
    serde_json::to_writer_pretty(&mut file, document)?;
    file.write_all(b"\n")?;
    Ok(())
}

pub(crate) fn write_artifact_bytes(
    path: &Path,
    bytes: &[u8],
    overwrite: bool,
    exists: impl FnOnce() -> super::GrafanaCliError,
) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    if overwrite {
        fs::write(path, bytes)?;
    } else {
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .map_err(|error| match error.kind() {
                ErrorKind::AlreadyExists => exists(),
                _ => error.into(),
            })?;
        file.write_all(bytes)?;
    }
    Ok(())
}

/// Write JSON to disk with an explicit overwrite gate.
pub fn write_json_file(path: &Path, payload: &Value, overwrite: bool) -> Result<()> {
    let rendered = format!("{}\n", serde_json::to_string_pretty(payload)?);
    write_artifact_bytes(path, rendered.as_bytes(), overwrite, || {
        validation(format!(
            "Refusing to overwrite existing file: {}. Use --overwrite.",
            path.display()
        ))
    })
}
