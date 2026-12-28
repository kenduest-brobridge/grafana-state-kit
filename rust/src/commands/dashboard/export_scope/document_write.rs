use std::path::Path;

use serde::Serialize;

use crate::common::Result;

pub(super) fn write_history_document<T: Serialize>(
    payload: &T,
    output_path: &Path,
    overwrite: bool,
) -> Result<()> {
    let bytes = serde_json::to_string_pretty(payload)? + "\n";
    super::super::super::files::write_dashboard_artifact(output_path, overwrite, |file| {
        std::io::Write::write_all(file, bytes.as_bytes())?;
        Ok(())
    })
}
