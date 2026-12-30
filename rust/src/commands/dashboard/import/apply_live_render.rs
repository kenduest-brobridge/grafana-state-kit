use std::path::Path;

use crate::dashboard::ImportArgs;

use super::super::render::{format_import_progress_line, format_import_verbose_line};

pub(super) fn cancelled(dry_run: bool) {
    let operation = if dry_run {
        "Interactive dry-run"
    } else {
        "Import"
    };
    println!("{operation} cancelled.");
}

pub(super) fn import_mode(args: &ImportArgs, mode: &str) {
    if !args.json {
        println!("Import mode: {mode}");
    }
}

pub(super) fn skipped_existing(uid: &str) {
    println!("Skipped import uid={uid} dest=exists action=skip-existing");
}

pub(in crate::dashboard::import) fn skipped_existing_count(skipped: usize) {
    if skipped > 0 {
        println!("Skipped existing dashboards={skipped}");
    }
}

pub(super) fn managed_overwrite(uid: &str, reason: &str) {
    eprintln!("Warning: overwriting managed dashboard uid={uid}: {reason}");
}

pub(super) struct FileOutput<'a> {
    pub(super) args: &'a ImportArgs,
    pub(super) file: &'a Path,
    pub(super) current: usize,
    pub(super) total: usize,
}

impl FileOutput<'_> {
    pub(super) fn skipped_missing(&self, uid: &str) {
        if self.args.verbose {
            println!(
                "Skipped import uid={uid} dest=missing action=skip-missing file={}",
                self.file.display()
            );
        } else if self.args.progress {
            println!(
                "Skipping dashboard {}/{}: {uid} dest=missing action=skip-missing",
                self.current, self.total
            );
        }
    }

    pub(super) fn skipped_folder_mismatch(
        &self,
        uid: &str,
        source: &str,
        destination: Option<&str>,
    ) {
        if self.args.verbose {
            println!(
                "Skipped import uid={uid} dest=exists action=skip-folder-mismatch sourceFolderPath={source} destinationFolderPath={} file={}",
                destination.unwrap_or("-"),
                self.file.display()
            );
        } else if self.args.progress {
            println!(
                "Skipping dashboard {}/{}: {uid} dest=exists action=skip-folder-mismatch",
                self.current, self.total
            );
        }
    }

    pub(super) fn unchanged(&self, uid: &str) {
        if self.args.verbose || self.args.progress {
            println!(
                "Skipped import uid={uid} dest=exists action=no_change file={}",
                self.file.display()
            );
        }
    }

    pub(super) fn imported(&self) {
        if self.args.verbose {
            println!(
                "{}",
                format_import_verbose_line(self.file, false, None, None, None)
            );
        } else if self.args.progress {
            println!(
                "{}",
                format_import_progress_line(
                    self.current,
                    self.total,
                    &self.file.display().to_string(),
                    false,
                    None,
                    None,
                )
            );
        }
    }
}

pub(super) fn summary(
    context: super::ImportContext<'_>,
    imported: usize,
    unchanged: usize,
    missing: usize,
    mismatched: usize,
) {
    if unchanged > 0 {
        println!("Skipped no_change={unchanged}");
    }
    let skipped = match (
        context.policy == crate::dashboard::ImportPolicy::UpdateExistingOnly && missing > 0,
        mismatched > 0,
    ) {
        (true, true) => format!(
            "; skipped {missing} missing dashboards and {mismatched} folder-mismatched dashboards"
        ),
        (true, false) => format!("; skipped {missing} missing dashboards"),
        (false, true) => format!("; skipped {mismatched} folder-mismatched dashboards"),
        (false, false) => String::new(),
    };
    println!(
        "Imported {imported} dashboard files from {}{skipped}",
        context.display_path(&context.args.input_dir).display()
    );
}
