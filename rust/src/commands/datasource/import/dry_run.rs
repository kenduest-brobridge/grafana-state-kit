//! Datasource import dry-run report collection helpers.

use crate::common::{message, Result};
use crate::datasource::resolve_match;
use crate::grafana_api::DatasourceResourceClient;
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;

use super::datasource_import_export_support::DatasourceImportDryRunReport;
use super::datasource_import_plan::{fetch_update_target, target_evidence_from_datasource};
use super::{
    describe_datasource_import_mode, fetch_current_org, load_import_records,
    validate_matching_export_org, DatasourceImportArgs, DatasourceImportRecord,
};

pub(super) struct Review {
    pub report: DatasourceImportDryRunReport,
    pub records: Vec<DatasourceImportRecord>,
    pub live: Vec<Map<String, Value>>,
    pub targets: BTreeMap<String, Map<String, Value>>,
    pub identities: BTreeMap<String, Option<Value>>,
    pub org_name: String,
    pub recovery_target: String,
}

impl Review {
    pub(super) fn check_target(&self, uid: &str, full: &Map<String, Value>) -> Result<()> {
        let org = &self.report.target_org_id;
        let current = super::recovery::snapshot(full, &self.org_name, org)?;
        if full
            .get("orgId")
            .is_some_and(|id| id.as_i64() != org.parse::<i64>().ok())
            || self.identities.get(uid).map(Option::as_ref) != Some(full.get("id"))
            || self.targets.get(uid) != Some(&current)
        {
            return Err(message(format!(
                "Datasource {uid:?} changed after import review. Preview again before retrying."
            )));
        }
        Ok(())
    }
}

pub(crate) fn collect_datasource_import_dry_run_report(
    client: &crate::http::JsonHttpClient,
    args: &DatasourceImportArgs,
) -> Result<DatasourceImportDryRunReport> {
    Ok(review(client, args)?.report)
}

pub(super) fn review(
    client: &crate::http::JsonHttpClient,
    args: &DatasourceImportArgs,
) -> Result<Review> {
    let input_dir = args
        .input_dir
        .as_ref()
        .ok_or_else(|| message("Datasource import requires --input-dir or --local."))?;
    let (metadata, records) = load_import_records(input_dir, args.input_format)?;
    review_records(client, args, metadata, records)
}

pub(super) fn review_records(
    client: &crate::http::JsonHttpClient,
    args: &DatasourceImportArgs,
    metadata: super::datasource_import_export_support::DatasourceExportMetadata,
    mut records: Vec<DatasourceImportRecord>,
) -> Result<Review> {
    let replace_existing = args.replace_existing || args.update_existing_only;
    let input_dir = args
        .input_dir
        .as_ref()
        .ok_or_else(|| message("Datasource import requires --input-dir or --local."))?;
    let secret_visibility =
        super::datasource_import_secret_visibility::build_import_secret_visibility_entries(
            &records,
        );
    let live = DatasourceResourceClient::new(client).list_datasources()?;
    let target_org = fetch_current_org(client)?;
    let id = target_org
        .get("id")
        .and_then(Value::as_i64)
        .filter(|id| *id > 0)
        .ok_or_else(|| message("Expected a numeric datasource destination org ID."))?;
    if args.org_id.is_some_and(|requested| requested != id) {
        return Err(message(
            "Datasource destination organization does not match the selected org.",
        ));
    }
    let target_org_id = id.to_string();
    validate_matching_export_org(&target_org_id, args, &records)?;
    let org_name = crate::common::string_field(&target_org, "name", "");
    let mut targets = BTreeMap::new();
    let mut identities = BTreeMap::new();
    let mut evidence = Vec::new();
    let mode = describe_datasource_import_mode(args.replace_existing, args.update_existing_only);
    let mut rows = Vec::new();
    let mut created = 0usize;
    let mut updated = 0usize;
    let mut skipped = 0usize;
    let mut blocked = 0usize;
    for (index, record) in records.iter_mut().enumerate() {
        let matching = resolve_match(record, &live, replace_existing, args.update_existing_only);
        if metadata.recovery.is_some()
            && (record.org_id != target_org_id
                || record.uid.is_empty()
                || matching.target_uid != record.uid
                || matching.match_basis != "uid")
        {
            return Err(message("Datasource recovery requires the original organization and an existing matching UID."));
        }
        let file_ref = format!("{}#{}", metadata.datasources_file, index);
        let mut action = matching.action.to_string();
        let mut target_uid = matching.target_uid.clone();
        let mut target_version = String::new();
        let mut target_read_only = String::new();
        let mut blocked_reason = String::new();
        let mut before = Value::Null;
        if matching.action == "would-update" {
            let identity = if record.uid.is_empty() {
                record.name.as_str()
            } else {
                record.uid.as_str()
            };
            let full = fetch_update_target(client, &matching.target_uid, identity)?;
            if full
                .get("orgId")
                .is_some_and(|value| value.as_i64() != Some(id))
            {
                return Err(message(
                    "Datasource target belongs to a different organization.",
                ));
            }
            let target = target_evidence_from_datasource(&full);
            target_uid = target.uid;
            if let Some(version) = target.version {
                target_version = version.to_string();
            }
            target_read_only = target.read_only.to_string();
            if target.read_only {
                action = "blocked-read-only".to_string();
                blocked_reason = action.clone();
            }
            let visible = super::recovery::snapshot(&full, &org_name, &target_org_id)?;
            identities.insert(target_uid.clone(), full.get("id").cloned());
            before = json!([full.get("id"), visible]);
            if targets.insert(target_uid.clone(), visible).is_some() {
                return Err(message(format!(
                    "Duplicate datasource update target {target_uid:?}."
                )));
            }
        }
        evidence.push(json!([record.to_inventory_record(), action, before]));
        if metadata.recovery.is_some()
            && action == "would-update"
            && args.secret_values.is_none()
            && args.secret_values_file.is_none()
        {
            record.secure_json_data_placeholders = None;
        }
        rows.push(vec![
            record.uid.clone(),
            record.name.clone(),
            record.datasource_type.clone(),
            matching.match_basis.to_string(),
            matching.destination.to_string(),
            action.clone(),
            target_org_id.clone(),
            file_ref,
            target_uid,
            target_version,
            target_read_only,
            blocked_reason,
        ]);
        match action.as_str() {
            "would-create" => created += 1,
            "would-update" => updated += 1,
            "would-skip-missing" => skipped += 1,
            _ => blocked += 1,
        }
    }
    let recovery_target =
        crate::common::import_digest(&json!([client.base_url(), id, identities]))?;
    if metadata
        .recovery
        .as_ref()
        .is_some_and(|expected| *expected != recovery_target)
    {
        return Err(message("Datasource recovery requires --overwrite or --update-existing-only with the original server, organization and existing datasources."));
    }
    let digest = crate::common::import_digest(&json!({
        "domain": "datasource", "url": client.base_url(), "org": id, "mode": mode,
        "recovery": metadata.recovery, "entries": evidence,
    }))?;
    crate::common::check_import_digest(args.if_match.as_deref(), &digest)?;
    if metadata.recovery.is_some()
        && updated > 0
        && args.secret_values.is_none()
        && args.secret_values_file.is_none()
    {
        eprintln!("Datasource recovery preserves current secret values. The backup cannot restore previous secrets.");
    }
    let report = DatasourceImportDryRunReport {
        if_match: Some(digest),
        mode: mode.to_string(),
        input_dir: input_dir.clone(),
        source_org_id: records
            .iter()
            .find(|item| !item.org_id.is_empty())
            .map(|item| item.org_id.clone())
            .unwrap_or_default(),
        target_org_id,
        rows,
        datasource_count: records.len(),
        would_create: created,
        would_update: updated,
        would_skip: skipped,
        would_block: blocked,
        secret_visibility,
    };
    Ok(Review {
        report,
        records,
        live,
        targets,
        identities,
        org_name,
        recovery_target,
    })
}
