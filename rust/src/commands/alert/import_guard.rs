use super::*;
use sha2::{Digest, Sha256};
use std::fs;
use std::path::Path;

type Payload = Map<String, Value>;

pub(super) struct ImportRow<'a> {
    pub path: &'a Path,
    pub kind: String,
    pub payload: Payload,
    pub live: Option<Payload>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum AlertImportPolicy {
    Create,
    Replace,
    Restore,
    MissingOnly,
}

impl AlertImportPolicy {
    pub(super) fn from_args(args: &AlertCliArgs) -> Self {
        if args.command_kind == Some(crate::alert::AlertCommandKind::Restore) {
            Self::Restore
        } else if args.missing_only {
            Self::MissingOnly
        } else if args.replace_existing {
            Self::Replace
        } else {
            Self::Create
        }
    }

    pub(super) fn skip(self, exists: bool) -> bool {
        matches!(
            (self, exists),
            (Self::Restore, false) | (Self::MissingOnly, true)
        )
    }

    pub(super) fn action(self, exists: bool) -> &'static str {
        match (self, exists) {
            (Self::Restore, false) => "would-skip-missing",
            (Self::MissingOnly, true) => "would-skip-existing",
            (Self::Create, true) => "would-fail-existing",
            (_, true) => "would-update",
            (_, false) => "would-create",
        }
    }
}

pub(super) fn require_create_only_route(kind: &str, key: &str) -> Result<()> {
    match kind {
        RULE_KIND | CONTACT_POINT_KIND if key.is_empty() => Err(message(
            "--missing-only requires a stable UID for each rule and contact point.",
        )),
        RULE_KIND | CONTACT_POINT_KIND | MUTE_TIMING_KIND => Ok(()),
        _ => Err(message(format!(
            "Cannot create {kind} safely with --missing-only. Select a resource directory such as raw/rules."
        ))),
    }
}

pub(super) fn validate_options(args: &AlertCliArgs, source: &Path) -> Result<()> {
    // Restore sets replace_existing even for a preview.
    let authorized = match args.command_kind {
        Some(crate::alert::AlertCommandKind::Import) => args.yes || args.replace_existing,
        Some(crate::alert::AlertCommandKind::Restore) => args.yes && args.replace_existing,
        _ => false,
    };
    crate::common::ImportMode::require_intent(args.dry_run, authorized)?;
    if !args.dry_run && (args.json || args.command_output.is_some()) {
        return Err(message(
            "Preview output requires --dry-run with --overwrite. Omit --json and --output-format to write.",
        ));
    }
    if args.missing_only
        && (args.replace_existing || args.if_match.is_some() || args.backup_dir.is_some())
    {
        return Err(message(
            "--missing-only cannot be combined with replacement options.",
        ));
    }
    if !args.dry_run && args.replace_existing && args.if_match.is_none() {
        return Err(message("Preview with --overwrite --dry-run --json first. Writing requires --if-match SHA256 or --if-match @preview.json."));
    }
    if let Some(token) = &args.if_match {
        if token.len() != 64 || !token.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(message(
                "Use the 64-character --if-match value from the replacement preview.",
            ));
        }
    }
    if let Some(dir) = &args.backup_dir {
        crate::common::check_backup_destination(source, dir)?;
    }
    Ok(())
}

fn required<'a>(body: &'a Payload, field: &str) -> Result<&'a str> {
    body.get(field)
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| message(format!("Missing or invalid alert resource field {field}.")))
}

pub(super) fn validate_payload<'a>(kind: &str, body: &'a Payload) -> Result<&'a str> {
    let fields: &[&str] = match kind {
        RULE_KIND => &["title", "folderUID", "ruleGroup", "condition"],
        CONTACT_POINT_KIND => &["name", "type"],
        TEMPLATE_KIND => &["name", "template"],
        POLICIES_KIND => &["receiver"],
        MUTE_TIMING_KIND => &["name"],
        _ => return Err(message("Unknown alert import kind.")),
    };
    for field in fields {
        required(body, field)?;
    }
    let key = match kind {
        RULE_KIND | CONTACT_POINT_KIND if !body.contains_key("uid") || body["uid"] == "" => "",
        RULE_KIND | CONTACT_POINT_KIND => required(body, "uid")?,
        POLICIES_KIND => "policy-tree",
        _ => required(body, "name")?,
    };
    // The HTTP client rejects dot segments. Collection reads alone do not catch them.
    if matches!(key, "." | "..") {
        return Err(message(format!(
            "Cannot address {kind} with a dot segment as its identity."
        )));
    }
    Ok(key)
}

pub(super) struct PlanningIndex {
    rules: Option<crate::alert::live::RulePreviewIndex>,
    contacts: Option<Vec<Payload>>,
}

impl PlanningIndex {
    pub(super) fn new(dry_run: bool) -> Self {
        Self {
            rules: dry_run.then(crate::alert::live::RulePreviewIndex::default),
            contacts: None,
        }
    }

    pub(super) fn contact_inventory(
        &mut self,
        load: impl FnOnce() -> Result<Vec<Payload>>,
    ) -> Result<&[Payload]> {
        Ok(match &mut self.contacts {
            Some(rows) => rows,
            slot @ None => slot.insert(load()?),
        })
    }
}

fn matching(rows: &[Payload], field: &str, key: &str) -> Result<Option<Payload>> {
    let mut found = None;
    for row in rows {
        // Grafana 12.0 can include the built-in email receiver without a UID.
        if field == "uid" && row.get(field).and_then(Value::as_str) == Some("") {
            required(row, "name")?;
            required(row, "type")?;
            continue;
        }
        if required(row, field)? == key && found.replace(row).is_some() {
            return Err(message("Ambiguous live alert identity."));
        }
    }
    Ok(found.cloned())
}

pub(super) fn check_unaddressable_contact<'a>(
    rows: &'a [Payload],
    payload: &Payload,
) -> Result<&'a Payload> {
    let mut candidates = rows.iter().filter(|row| {
        row.get("uid").and_then(Value::as_str) == Some("")
            && row.get("name") == payload.get("name")
            && row.get("type") == payload.get("type")
    });
    if let Some(row) = candidates.next() {
        if candidates.next().is_none()
            && normalize_compare_payload(CONTACT_POINT_KIND, row)
                == normalize_compare_payload(CONTACT_POINT_KIND, payload)
        {
            return Ok(row);
        }
    }
    Err(message("Cannot safely restore a contact point with an empty UID. Select a resource directory such as raw/rules or configure the receiver separately."))
}

pub(super) fn read_live(
    client: &GrafanaAlertClient,
    kind: &str,
    key: &str,
    planning: Option<&mut PlanningIndex>,
) -> Result<Option<Payload>> {
    if key.is_empty() {
        return Ok(None);
    }
    let live = match kind {
        RULE_KIND => client.find_rule(key, planning.and_then(|index| index.rules.as_mut()))?,
        CONTACT_POINT_KIND => match planning {
            Some(index) => matching(
                index.contact_inventory(|| client.list_contact_points())?,
                "uid",
                key,
            )?,
            None => matching(&client.list_contact_points()?, "uid", key)?,
        },
        MUTE_TIMING_KIND => matching(&client.list_mute_timings()?, "name", key)?,
        POLICIES_KIND => Some(client.get_notification_policies()?),
        TEMPLATE_KIND => matching(&client.list_templates()?, "name", key)?
            .map(|_| client.get_template(key))
            .transpose()?,
        _ => unreachable!(),
    };
    if let Some(body) = &live {
        if validate_payload(kind, body)? != key {
            return Err(message(
                "Live alert identity does not match the requested resource.",
            ));
        }
        if kind == TEMPLATE_KIND {
            required(body, "version")?;
        }
        crate::alert::build_import_operation(&backup_document(kind, body))?;
    }
    Ok(live)
}

pub(super) fn recheck_before_put(
    row: &ImportRow<'_>,
    read: impl FnOnce(&str) -> Result<Option<Payload>>,
) -> Result<()> {
    let key = validate_payload(&row.kind, &row.payload)?;
    if read(key)? != row.live {
        return Err(message(format!(
            "{} changed since preflight. Stopped before writing it. Compare the target and preview again.",
            row.kind
        )));
    }
    Ok(())
}

pub(super) fn count_missing_and_existing(rows: &[ImportRow<'_>]) -> (usize, usize) {
    let existing = rows.iter().filter(|row| row.live.is_some()).count();
    (rows.len() - existing, existing)
}

pub(super) fn fingerprint(
    url: &str,
    org: i64,
    rows: &[ImportRow<'_>],
    restore: bool,
) -> Result<String> {
    let mut hash = Sha256::new();
    let domain = if restore {
        "alert-restore-v1"
    } else {
        "alert-import-v1"
    };
    hash.update(serde_json::to_vec(&(domain, url, org))?);
    for row in rows {
        hash.update(serde_json::to_vec(&(&row.kind, &row.payload, &row.live))?);
    }
    Ok(format!("{:x}", hash.finalize()))
}

fn backup_document(kind: &str, body: &Payload) -> Value {
    match kind {
        RULE_KIND => crate::alert::build_rule_export_document(body),
        CONTACT_POINT_KIND => crate::alert::build_contact_point_export_document(body),
        MUTE_TIMING_KIND => crate::alert::build_mute_timing_export_document(body),
        TEMPLATE_KIND => crate::alert::build_template_export_document(body),
        POLICIES_KIND => crate::alert::build_policies_export_document(body),
        _ => unreachable!(),
    }
}

pub(super) fn save_backup(dir: &Path, rows: &[ImportRow<'_>]) -> Result<()> {
    write_backup(dir, rows).map_err(|err| crate::common::backup_failure(dir, err))
}

fn write_backup(dir: &Path, rows: &[ImportRow<'_>]) -> Result<()> {
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(dir)?;
    let raw = dir.join("raw");
    builder.create(&raw)?;
    let subdirs = crate::alert::resource_subdir_by_kind();
    let mut index = crate::alert::build_empty_root_index();
    for (i, row) in rows.iter().enumerate() {
        if let Some(body) = &row.live {
            let subdir = subdirs[row.kind.as_str()];
            let path = raw.join(subdir).join(format!("{i:06}.json"));
            let doc = backup_document(&row.kind, body);
            save_private(&path, &doc)?;
            let mut entry = doc["metadata"].clone();
            entry["kind"] = json!(row.kind);
            entry["path"] = json!(std::path::absolute(&path)?);
            crate::alert::append_root_index_item(&mut index, subdir, entry);
        }
    }
    save_private(&dir.join("index.json"), &Value::Object(index))?;
    #[cfg(unix)]
    {
        for child in fs::read_dir(&raw)? {
            fs::File::open(child?.path())?.sync_all()?;
        }
        fs::File::open(raw)?.sync_all()?;
        fs::File::open(dir)?.sync_all()?;
        fs::File::open(crate::common::backup_parent(dir))?.sync_all()?;
    }
    for file in discover_alert_export_files(dir)? {
        file.load()?;
    }
    Ok(())
}

fn save_private(path: &Path, document: &Value) -> Result<()> {
    crate::common::save_new_plan(path, document)?;
    fs::OpenOptions::new().write(true).open(path)?.sync_all()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn policy() -> ImportRow<'static> {
        ImportRow {
            path: Path::new("policy.json"),
            kind: POLICIES_KIND.into(),
            payload: json!({"receiver":"next"}).as_object().unwrap().clone(),
            live: Some(json!({"receiver":"prior"}).as_object().unwrap().clone()),
        }
    }

    #[test]
    fn recheck_compares_the_complete_resource_and_template_absence() {
        let mut row = policy();
        recheck_before_put(&row, |key| {
            assert_eq!(key, "policy-tree");
            Ok(row.live.clone())
        })
        .unwrap();
        assert!(recheck_before_put(&row, |_| Ok(None)).is_err());
        let mut changed = row.live.clone().unwrap();
        changed.insert("routes".into(), json!([{"receiver":"private"}]));
        let error = recheck_before_put(&row, |_| Ok(Some(changed))).unwrap_err();
        assert!(!error.to_string().contains("private"));
        row.kind = TEMPLATE_KIND.into();
        row.payload = json!({"name":"ops","template":"new"})
            .as_object()
            .unwrap()
            .clone();
        row.live = None;
        recheck_before_put(&row, |key| {
            assert_eq!(key, "ops");
            Ok(None)
        })
        .unwrap();
        assert!(recheck_before_put(&row, |_| Ok(Some(row.payload.clone()))).is_err());
        assert!(recheck_before_put(&row, |_| Err(message("denied"))).is_err());
    }

    #[test]
    fn planned_alert_counts_exclude_skipped_resources() {
        for (mode, expected) in [
            (AlertImportPolicy::Restore, (0, 1)),
            (AlertImportPolicy::MissingOnly, (1, 0)),
            (AlertImportPolicy::Replace, (1, 1)),
        ] {
            let mut rows = vec![policy(), policy()];
            rows[1].live = None;
            rows.retain(|row| !mode.skip(row.live.is_some()));
            assert_eq!(count_missing_and_existing(&rows), expected);
        }
        assert_eq!(count_missing_and_existing(&[]), (0, 0));
    }

    #[test]
    fn restore_skips_missing_resources_that_import_would_create() {
        assert_eq!(AlertImportPolicy::Restore.action(true), "would-update");
        assert_eq!(
            AlertImportPolicy::Create.action(true),
            "would-fail-existing"
        );
        assert_eq!(
            AlertImportPolicy::Restore.action(false),
            "would-skip-missing"
        );
        assert_eq!(AlertImportPolicy::Replace.action(false), "would-create");
    }

    #[test]
    fn missing_only_skips_existing_and_refuses_upserts_and_unstable_identities() {
        let mode = AlertImportPolicy::MissingOnly;
        assert!(mode.skip(true));
        assert!(!mode.skip(false));
        assert_eq!(mode.action(true), "would-skip-existing");
        assert_eq!(mode.action(false), "would-create");
        for kind in [RULE_KIND, CONTACT_POINT_KIND] {
            assert!(require_create_only_route(kind, "").is_err());
            require_create_only_route(kind, "stable").unwrap();
        }
        require_create_only_route(MUTE_TIMING_KIND, "weekend").unwrap();
        for kind in [TEMPLATE_KIND, POLICIES_KIND] {
            assert!(require_create_only_route(kind, "key").is_err());
        }
    }

    #[test]
    fn replacement_fingerprint_covers_inputs_live_state_and_target() {
        let mut rows = [policy()];
        let expected = fingerprint("a", 1, &rows, false).unwrap();
        assert_ne!(expected, fingerprint("a", 1, &rows, true).unwrap());
        assert_ne!(expected, fingerprint("a", 2, &rows, false).unwrap());
        assert_ne!(expected, fingerprint("b", 1, &rows, false).unwrap());
        rows[0].payload["receiver"] = json!("other");
        assert_ne!(expected, fingerprint("a", 1, &rows, false).unwrap());
        rows[0] = policy();
        rows[0].live = None;
        assert_ne!(expected, fingerprint("a", 1, &rows, false).unwrap());
        rows[0].live = Some(json!({"receiver":"changed"}).as_object().unwrap().clone());
        assert_ne!(expected, fingerprint("a", 1, &rows, false).unwrap());
    }

    #[test]
    #[cfg(unix)]
    fn backup_read_only_source_allows_a_writable_destination() {
        use std::os::unix::fs::PermissionsExt;
        let temp = tempfile::tempdir().unwrap();
        let parent = temp.path().join("locked");
        let source = parent.join("source");
        fs::create_dir_all(&source).unwrap();
        fs::set_permissions(&source, fs::Permissions::from_mode(0o500)).unwrap();
        fs::set_permissions(&parent, fs::Permissions::from_mode(0o500)).unwrap();
        let automatic = crate::common::automatic_backup_dir(&source).unwrap();
        assert_eq!(automatic.parent().unwrap(), parent.canonicalize().unwrap());
        // Privileged runners can bypass directory mode bits.
        let probe = fs::create_dir(parent.join("probe"));
        let result = save_backup(&automatic, &[policy()]);
        fs::set_permissions(&parent, fs::Permissions::from_mode(0o700)).unwrap();
        if let Err(error) = probe {
            assert_eq!(error.kind(), std::io::ErrorKind::PermissionDenied);
            assert!(result
                .unwrap_err()
                .to_string()
                .contains("--backup-dir ../before-retry"));
            assert_eq!(parent.read_dir().unwrap().count(), 1);
            assert_eq!(temp.path().read_dir().unwrap().count(), 1);
        } else {
            result.unwrap();
        }
        let destination = temp.path().join("before");
        crate::common::check_backup_destination(&source, &destination).unwrap();
        save_backup(&destination, &[policy()]).unwrap();
        assert_eq!(source.read_dir().unwrap().count(), 0);
    }

    #[test]
    fn backup_is_private_indexed_and_contains_only_replaced_resources() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("before");
        let mut creation = policy();
        creation.live = None;
        save_backup(&dir, &[policy(), creation]).unwrap();
        let error = save_backup(&dir, &[policy()]).unwrap_err().to_string();
        assert!(error.contains("--backup-dir ../before-retry"));
        assert!(error.contains("No Grafana writes attempted"));
        assert_eq!(temp.path().read_dir().unwrap().count(), 1);
        let files = discover_alert_export_files(&dir).unwrap();
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].load().unwrap().2["receiver"], "prior");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            for path in [&dir, &dir.join("index.json"), &files[0].path] {
                assert_eq!(path.metadata().unwrap().permissions().mode() & 0o077, 0);
            }
        }
        fs::remove_file(&files[0].path).unwrap();
        assert!(discover_alert_export_files(&dir).is_err());
    }

    #[cfg(windows)]
    #[test]
    #[ignore = "requires PowerShell 7 and NTFS"]
    fn backup_inherits_restricted_windows_parent() {
        let temp = tempfile::tempdir().unwrap();
        let run = |script: &str| {
            let output = std::process::Command::new("pwsh")
                .args(["-NoProfile", "-NonInteractive", "-Command", script])
                .env("TEST_DIR", temp.path())
                .output()
                .unwrap();
            assert!(output.status.success(), "{output:?}");
        };
        run(r#"
            $ErrorActionPreference = 'Stop'
            $me = [Security.Principal.WindowsIdentity]::GetCurrent().User
            $acl = Get-Acl -LiteralPath $env:TEST_DIR
            $acl.SetAccessRuleProtection($true, $false)
            $acl.AddAccessRule([Security.AccessControl.FileSystemAccessRule]::new(
                $me, 'FullControl', 'ContainerInherit,ObjectInherit', 'None', 'Allow'))
            Set-Acl -LiteralPath $env:TEST_DIR -AclObject $acl
        "#);
        save_backup(&temp.path().join("備份 team's"), &[policy()]).unwrap();
        run(r#"
            $ErrorActionPreference = 'Stop'
            $me = [Security.Principal.WindowsIdentity]::GetCurrent().User
            $items = @(Get-ChildItem -LiteralPath $env:TEST_DIR -Recurse -Force)
            if ($items.Count -lt 4) { throw 'Missing backup files' }
            foreach ($item in $items) {
                $acl = Get-Acl -LiteralPath $item.FullName
                $rules = $acl.GetAccessRules($true, $true, [Security.Principal.SecurityIdentifier])
                if (!$rules.Count) { throw 'Empty ACL' }
                foreach ($rule in $rules) {
                    if (!$rule.IsInherited -or $rule.IdentityReference.Value -ne $me.Value) {
                        throw 'Backup does not inherit restricted parent permissions'
                    }
                }
            }
        "#);
    }

    #[test]
    fn contact_planning_shares_empty_and_regular_uids_and_retries_failed_reads() {
        let builtin = json!({"uid":"","name":"default","type":"email","settings":{}});
        let regular = json!({"uid":"ops","name":"ops","type":"email","settings":{}});
        for dry_run in [false, true] {
            let mut planning = PlanningIndex::new(dry_run);
            assert_eq!(planning.rules.is_some(), dry_run);
            let denied = planning
                .contact_inventory(|| Err(crate::common::api_response(403, "contacts", "denied")))
                .unwrap_err();
            assert_eq!(denied.status_code(), Some(403));
            let mut reads = 0;
            let mut load = || {
                reads += 1;
                Ok(vec![
                    builtin.as_object().unwrap().clone(),
                    regular.as_object().unwrap().clone(),
                ])
            };
            let contacts = planning.contact_inventory(&mut load).unwrap();
            check_unaddressable_contact(contacts, builtin.as_object().unwrap()).unwrap();
            let contacts = planning.contact_inventory(load).unwrap();
            let expected = matching(contacts, "uid", "ops").unwrap().unwrap();
            assert_eq!(reads, 1);
            let mut changed = expected.clone();
            changed.insert("settings".into(), json!({"url":"private"}));
            let error = crate::alert::recheck_contact("ops", &expected, &[changed]).unwrap_err();
            assert!(!error.to_string().contains("private"));
        }
    }

    #[test]
    fn empty_uid_contact_requires_a_unique_unchanged_match() {
        let row = json!({"uid":"","name":"email receiver","type":"email","settings":{}})
            .as_object()
            .unwrap()
            .clone();
        let mut changed = row.clone();
        changed["settings"] = json!({"addresses":"different"});
        assert!(check_unaddressable_contact(std::slice::from_ref(&row), &row).is_ok());
        assert!(check_unaddressable_contact(&[changed], &row).is_err());
        assert!(check_unaddressable_contact(&[], &row).is_err());
        assert!(check_unaddressable_contact(&[row.clone(), row.clone()], &row).is_err());
        assert!(matching(&[row], "uid", "webhook").unwrap().is_none());
    }

    #[test]
    fn preflight_rejects_unaddressable_puts_before_other_resources_are_written() {
        for key in [".", ".."] {
            for (kind, body) in [
                (TEMPLATE_KIND, json!({"name":key, "template":"abc"})),
                (MUTE_TIMING_KIND, json!({"name":key})),
                (
                    CONTACT_POINT_KIND,
                    json!({"uid":key, "name":"ops", "type":"email"}),
                ),
            ] {
                assert!(validate_payload(kind, body.as_object().unwrap()).is_err());
            }
        }
        let template = json!({"name":"ops.tmpl", "template":"abc"});
        assert_eq!(
            validate_payload(TEMPLATE_KIND, template.as_object().unwrap()).unwrap(),
            "ops.tmpl"
        );
    }

    #[test]
    fn refuses_missing_or_duplicate_live_identities() {
        let row = json!({"uid":"demo"}).as_object().unwrap().clone();
        assert!(matching(&[row.clone(), row], "uid", "demo").is_err());
        assert!(matching(&[Payload::new()], "uid", "demo").is_err());
        assert!(validate_payload(POLICIES_KIND, &Payload::new()).is_err());
    }

    #[test]
    fn programmatic_import_requires_write_intent_before_io() {
        for command in ["import", "restore"] {
            let mut args = crate::alert::parse_cli_from(["alert", command, "source"]);
            args.dry_run = false;
            let error = validate_options(&args, Path::new("source")).unwrap_err();
            assert!(error.to_string().contains("explicit write intent"));
            let confirmed = if command == "restore" {
                crate::alert::parse_cli_from([
                    "alert",
                    command,
                    "source",
                    "--yes",
                    "--if-match",
                    &"a".repeat(64),
                ])
            } else {
                crate::alert::parse_cli_from(["alert", command, "source", "--yes"])
            };
            validate_options(&confirmed, Path::new("source")).unwrap();
        }
    }

    #[test]
    fn overwrite_preview_output_requires_dry_run_even_without_yes() {
        let token = "ab".repeat(32);
        for output in ["--json", "--output-format=text", "--output-format=json"] {
            let input = [
                "alert",
                "import",
                "source",
                "--overwrite",
                "--if-match",
                &token,
                output,
            ];
            let args = crate::alert::parse_cli_from(input);
            assert!(validate_options(&args, Path::new("source"))
                .unwrap_err()
                .to_string()
                .contains("--dry-run"));
            let preview = crate::alert::parse_cli_from(input.into_iter().chain(["--dry-run"]));
            validate_options(&preview, Path::new("source")).unwrap();
        }
    }

    #[test]
    fn overwrite_requires_fingerprint_and_allows_a_separate_new_backup_path() {
        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join("source");
        fs::create_dir(&source).unwrap();
        let mut args = crate::alert::parse_cli_from(["alert", "import", "source", "--overwrite"]);
        assert!(validate_options(&args, &source).is_err());
        args.if_match = Some("a".repeat(64));
        validate_options(&args, &source).unwrap();
        args.backup_dir = Some(source.join("backup"));
        assert!(validate_options(&args, &source).is_err());
        args.backup_dir = Some(temp.path().join("before"));
        validate_options(&args, &source).unwrap();
        args.if_match = Some("invalid".into());
        assert!(validate_options(&args, &source).is_err());
        args.if_match = None;
        assert!(validate_options(&args, &source).is_err());
    }

    #[test]
    fn inventory_markers_and_invalid_versions_override_classic_shape() {
        let temp = tempfile::tempdir().unwrap();
        for doc in [
            json!({"receiver":"ops","redacted":true}),
            json!({"receiver":"ops","importable":false}),
            json!({"kind":POLICIES_KIND,"apiVersion":"v1","spec":{"receiver":"ops"}}),
        ] {
            fs::write(temp.path().join("row.json"), doc.to_string()).unwrap();
            assert!(discover_alert_export_files(temp.path()).unwrap()[0]
                .load()
                .is_err());
        }
    }
}
