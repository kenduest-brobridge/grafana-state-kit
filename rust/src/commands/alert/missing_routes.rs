use super::{
    guard::ImportRow, message, missing_import_preview, AlertCliArgs, Result, TEMPLATE_KIND,
};
use crate::alert::RAW_EXPORT_SUBDIR;
use crate::common::GrafanaCliError;
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Default)]
struct Counts {
    eligible: usize,
    blocked: usize,
    existing: usize,
}

pub(super) fn check(
    args: &AlertCliArgs,
    root: &Path,
    rows: &[ImportRow<'_>],
    blocked: BTreeMap<&Path, GrafanaCliError>,
) -> Result<()> {
    if blocked.is_empty() {
        return Ok(());
    }
    let raw = root.join(RAW_EXPORT_SUBDIR);
    let base = if raw.is_dir() { &raw } else { root };
    let mut counts = BTreeMap::<&str, Counts>::new();
    let mut directories = BTreeMap::new();
    for row in rows {
        let count = counts.entry(&row.kind).or_default();
        if row.live.is_some() {
            count.existing += 1;
            continue;
        }
        let denied = blocked.contains_key(row.path);
        if denied {
            count.blocked += 1;
        } else {
            count.eligible += 1;
        }
        // A preview reads the entire subtree, including any other kinds in it.
        if let Ok(relative) = row.path.strip_prefix(base) {
            let mut parts = relative.iter();
            if let (Some(dir), Some(_)) = (parts.next(), parts.next()) {
                *directories.entry(base.join(dir)).or_insert(false) |= denied;
            }
        }
    }
    if counts.len() == 1 {
        if let Some(error) = blocked.into_values().next() {
            return Err(error);
        }
    }
    let mut lines = vec!["Cannot complete --missing-only. No resources were written.".into()];
    for (kind, count) in counts {
        let reason = match (count.blocked, kind) {
            (0, _) => "",
            (_, TEMPLATE_KIND) => " (template PUT can overwrite an existing template)",
            _ => " (a stable UID is required)",
        };
        lines.push(format!(
            "{kind} eligible={} blocked={} existing={}{reason}",
            count.eligible, count.blocked, count.existing
        ));
    }
    let mut first = true;
    for (dir, denied) in directories {
        if denied || dir.is_symlink() || dir.join(RAW_EXPORT_SUBDIR).is_dir() {
            continue;
        }
        if let Some(command) = missing_import_preview(args, &dir) {
            if first {
                lines.push("Preview separately with the same target and credentials:".into());
                first = false;
            }
            lines.push(format!("  {command}"));
        }
    }
    Err(message(lines.join("\n")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::alert::{parse_cli_from, CONTACT_POINT_KIND, MUTE_TIMING_KIND, RULE_KIND};

    fn row<'a>(path: &'a Path, kind: &str, exists: bool) -> ImportRow<'a> {
        ImportRow {
            path,
            kind: kind.into(),
            payload: Default::default(),
            live: exists.then(Default::default),
        }
    }

    #[test]
    fn relative_indexed_backup_offers_a_canonical_rule_preview() {
        use crate::alert::alert_support::build_empty_root_index;
        use serde_json::json;

        let temp = tempfile::tempdir_in(".").unwrap();
        let root = Path::new(".").join(temp.path().file_name().unwrap());
        let mut index = build_empty_root_index();
        for (dir, kind) in [("rules", RULE_KIND), ("templates", TEMPLATE_KIND)] {
            let folder = root.join("raw").join(dir);
            std::fs::create_dir_all(&folder).unwrap();
            let path = folder.join("item.json");
            std::fs::write(&path, "{}").unwrap();
            index.insert(dir.into(), json!([{"kind": kind, "path": path}]));
        }
        std::fs::write(root.join("index.json"), json!(index).to_string()).unwrap();
        let files = super::super::discover_alert_export_files(&root).unwrap();
        let rows = [
            row(&files[0].path, RULE_KIND, false),
            row(&files[1].path, TEMPLATE_KIND, false),
        ];
        let args = parse_cli_from(["alert", "import", "./backup", "--missing-only"]);
        let blocked = BTreeMap::from([(rows[1].path, message("blocked"))]);
        let error = check(&args, &root, &rows, blocked).unwrap_err().to_string();
        let command = missing_import_preview(&args, &root.join("raw/rules")).unwrap();
        assert!(error.contains(&command));
    }

    #[test]
    fn blocked_templates_offer_only_safe_subtrees_in_the_selected_backup() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let raw = root.join("raw");
        let rule = raw.join("rules/folder/new.json");
        let existing = raw.join("rules/old.json");
        let contact = raw.join("team's contacts/new.json");
        let timing = raw.join("mixed/timing.json");
        let template = raw.join("mixed/template.json");
        let other = raw.join("templates/other.json");
        let rows = [
            row(&rule, RULE_KIND, false),
            row(&existing, RULE_KIND, true),
            row(&contact, CONTACT_POINT_KIND, false),
            row(&timing, MUTE_TIMING_KIND, false),
            row(&template, TEMPLATE_KIND, false),
            row(&other, TEMPLATE_KIND, false),
        ];
        for resource in &rows {
            std::fs::create_dir_all(resource.path.parent().unwrap()).unwrap();
            std::fs::write(resource.path, "{}").unwrap();
        }
        let args = parse_cli_from([
            "alert",
            "import",
            "./backup",
            "--missing-only",
            "--yes",
            "--profile",
            "dev",
            "--token",
            "secret",
            "--dashboard-uid-map",
            "rule map",
        ]);
        for input in [root, raw.as_path()] {
            let blocked = BTreeMap::from([
                (template.as_path(), message("blocked")),
                (other.as_path(), message("blocked")),
            ]);
            let error = check(&args, input, &rows, blocked).unwrap_err().to_string();
            assert!(error.contains("No resources were written"));
            assert!(error.contains("grafana-alert-rule eligible=1 blocked=0 existing=1"));
            assert!(error.contains("grafana-notification-template eligible=0 blocked=2"));
            assert_eq!(error.matches("grafana-util alert import").count(), 2);
            for dir in ["rules", "team's contacts"] {
                let command = missing_import_preview(&args, &raw.join(dir)).unwrap();
                assert!(error.contains(&command));
            }
            assert!(!error.contains("--yes") && !error.contains("secret"));
        }
    }

    #[test]
    fn single_kind_retains_the_route_error_and_no_blocker_succeeds() {
        let args = parse_cli_from(["alert", "import", "backup", "--missing-only"]);
        let root = Path::new("backup");
        let template = Path::new("backup/template.json");
        let rows = [row(template, TEMPLATE_KIND, false)];
        let blocked = BTreeMap::from([(template, message("original route failure"))]);
        let error = check(&args, root, &rows, blocked).unwrap_err().to_string();
        assert!(error.contains("original route failure"));
        assert!(!error.contains("grafana-util alert import"));
        check(&args, root, &[], BTreeMap::new()).unwrap();
    }
}
