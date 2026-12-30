use crate::common::Result;
use crate::dashboard::ImportArgs;

use super::super::dry_run::folder_inventory_status_output_lines;
use super::super::render::{
    render_import_dry_run_json, render_import_dry_run_table, target_review_counts,
    ImportDryRunReport,
};

pub(super) fn routing(resolved: &super::super::auto::ResolvedAutoImport) {
    eprintln!(
        "{}",
        super::super::auto::selection_stderr_line(resolved, "import")
    );
}

pub(in crate::dashboard::import) fn render_dry_run_report(
    mut report: ImportDryRunReport,
    context: super::ImportContext<'_>,
    token: Option<String>,
) -> Result<usize> {
    let super::ImportContext {
        args,
        source,
        original,
        ..
    } = context;
    if let Some(path) = source {
        report.input_dir = path.to_path_buf();
        for row in &mut report.dashboard_records {
            row[7] = path.display().to_string();
        }
    }
    let report = &report;
    for record in &report.dashboard_records {
        for reason in record[6].split(';').map(str::trim) {
            if let Some(advisory) = reason.strip_prefix("source-folder: ") {
                eprintln!("Dashboard {}: {}", record[0], advisory);
            }
        }
    }
    let (target_warning_count, target_blocked_count) =
        target_review_counts(&report.dashboard_records);
    if args.json {
        print!("{}", render_import_dry_run_json(report, token.as_deref())?);
    } else {
        folder_inventory_status_output_lines(
            &report.folder_statuses,
            args.no_header,
            args.json,
            args.table,
        );
        if args.table {
            for line in render_import_dry_run_table(
                &report.dashboard_records,
                !args.no_header,
                if args.output_columns.is_empty() {
                    None
                } else {
                    Some(args.output_columns.as_slice())
                },
            ) {
                println!("{line}");
            }
        } else if args.verbose {
            render_verbose_lines(report);
        } else if args.progress {
            render_progress_lines(report);
        }
        render_summary_line(report, args, target_warning_count, target_blocked_count);
    }
    if target_blocked_count == 0
        && !report
            .folder_statuses
            .iter()
            .any(|status| status.kind == crate::dashboard::FolderInventoryStatusKind::Mismatch)
        && report
            .dashboard_records
            .iter()
            .any(|row| matches!(row[2].as_str(), "update" | "create"))
    {
        super::super::replay::suggest(original, token);
    }
    super::super::replay::suggest_missing(original, args, report.skipped_missing_count);
    Ok(report.dashboard_records.len())
}

fn render_verbose_lines(report: &ImportDryRunReport) {
    for record in &report.dashboard_records {
        if record[6].is_empty() {
            if record[3].is_empty() {
                println!(
                    "Dry-run import uid={} dest={} action={} file={}",
                    record[0], record[1], record[2], record[7]
                );
            } else {
                println!(
                    "Dry-run import uid={} dest={} action={} folderPath={} file={}",
                    record[0], record[1], record[2], record[3], record[7]
                );
            }
        } else if record[3].is_empty() {
            println!(
                "Dry-run import uid={} dest={} action={} reason={} file={}",
                record[0], record[1], record[2], record[6], record[7]
            );
        } else {
            println!(
                "Dry-run import uid={} dest={} action={} folderPath={} reason={} file={}",
                record[0], record[1], record[2], record[3], record[6], record[7]
            );
        }
    }
}

fn render_progress_lines(report: &ImportDryRunReport) {
    for (index, record) in report.dashboard_records.iter().enumerate() {
        if record[3].is_empty() {
            println!(
                "Dry-run dashboard {}/{}: {} dest={} action={}",
                index + 1,
                report.dashboard_records.len(),
                record[0],
                record[1],
                record[2]
            );
        } else {
            println!(
                "Dry-run dashboard {}/{}: {} dest={} action={} folderPath={}",
                index + 1,
                report.dashboard_records.len(),
                record[0],
                record[1],
                record[2],
                record[3]
            );
        }
    }
}

fn render_summary_line(
    report: &ImportDryRunReport,
    args: &ImportArgs,
    target_warning_count: usize,
    target_blocked_count: usize,
) {
    println!(
        "{}",
        super::super::render::preview_counts(
            report.dashboard_records.iter().map(|row| row[2].as_str())
        )
    );
    if args.update_existing_only
        && report.skipped_missing_count > 0
        && report.skipped_folder_mismatch_count > 0
    {
        println!(
            "Dry-run checked {} dashboard(s) from {}; would skip {} missing dashboards and {} folder-mismatched dashboards",
            report.dashboard_records.len(),
            report.input_dir.display(),
            report.skipped_missing_count,
            report.skipped_folder_mismatch_count
        );
    } else if args.update_existing_only && report.skipped_missing_count > 0 {
        println!(
            "Dry-run checked {} dashboard(s) from {}; would skip {} missing dashboards",
            report.dashboard_records.len(),
            report.input_dir.display(),
            report.skipped_missing_count
        );
    } else if report.skipped_folder_mismatch_count > 0 {
        println!(
            "Dry-run checked {} dashboard(s) from {}; would skip {} folder-mismatched dashboards",
            report.dashboard_records.len(),
            report.input_dir.display(),
            report.skipped_folder_mismatch_count
        );
    } else {
        println!(
            "Dry-run checked {} dashboard(s) from {}{}{}",
            report.dashboard_records.len(),
            report.input_dir.display(),
            if target_warning_count > 0 {
                format!("; target warnings={target_warning_count}")
            } else {
                String::new()
            },
            if target_blocked_count > 0 {
                format!("; target blocked={target_blocked_count}")
            } else {
                String::new()
            }
        );
    }
}
