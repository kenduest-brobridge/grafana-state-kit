use std::collections::BTreeSet;
use std::path::Path;

use reqwest::Method;
use serde_json::{json, Map, Value};

use crate::common::{
    check_backup_destination, check_import_digest, import_digest, message, report_import_target,
    write_recovery_bundle, Result,
};

#[path = "recovery_members.rs"]
pub(super) mod members;

type Row = Map<String, Value>;
type Query = [(String, String)];
type Response = Result<Option<Value>>;

pub(super) fn ensure_unchanged<T: PartialEq>(before: T, current: T) -> Result<()> {
    if before != current {
        return Err(message(
            "Access target changed after preflight. Review the live state and retry the import.",
        ));
    }
    Ok(())
}

pub(super) fn created(kind: &str, org: &str, id: &str) -> Result<()> {
    let id = id.parse::<i64>().ok().filter(|id| *id > 0).ok_or_else(|| {
        message("Grafana create succeeded without a valid ID. Check live state before retrying.")
    })?;
    crate::common::record_created(kind, org, &id.to_string())
}

fn target_id(row: &Row) -> String {
    super::render::scalar_text(
        row.get("userId")
            .or_else(|| row.get("teamId"))
            .or_else(|| row.get("id")),
    )
}

pub(super) fn strict_read<F>(
    request: &mut F,
) -> impl FnMut(Method, &str, &Query, Option<&Value>) -> Response + '_
where
    F: FnMut(Method, &str, &Query, Option<&Value>) -> Response,
{
    |method, path, params, body| {
        if method != Method::GET {
            return Err(message("Unexpected write during access import preview."));
        }
        let result = request(method, path, params, body)?;
        if result.as_ref().is_none_or(Value::is_null) {
            return Err(message(
                "Missing Grafana response during access import preview.",
            ));
        }
        Ok(result)
    }
}

pub(super) fn current_org<F>(request: &mut F, common: &super::CommonCliArgs) -> Result<String>
where
    F: FnMut(Method, &str, &[(String, String)], Option<&Value>) -> Result<Option<Value>>,
{
    let id = request(Method::GET, "/api/org", &[], None)?
        .and_then(|org| org["id"].as_i64())
        .filter(|id| *id > 0)
        .ok_or_else(|| message("Cannot verify the current Grafana organization for import."))?;
    if common.org_id.is_some_and(|expected| expected != id) {
        return Err(message(
            "Grafana returned a different organization than --org-id.",
        ));
    }
    Ok(id.to_string())
}

pub(super) struct Recovery<'a> {
    pub kind: &'static str,
    pub filename: &'static str,
    pub scope: &'static str,
    pub url: &'a str,
    pub org: &'a str,
    pub source: &'a Path,
    pub destination: Option<&'a Path>,
    pub expected: Option<&'a str>,
    pub preview: bool,
    pub json: bool,
}

impl Recovery<'_> {
    pub fn prepare(
        &self,
        records: &[Row],
        targets: &[Option<Row>],
        resolved: &Value,
    ) -> Result<String> {
        let destination = import_digest(&json!([self.kind, self.scope, self.url, self.org]))?;
        let mut ids = BTreeSet::new();
        let mut names = BTreeSet::new();
        for (record, target) in records.iter().zip(targets) {
            let key = ["login", "email", "name"]
                .into_iter()
                .filter(|field| self.kind == super::ACCESS_EXPORT_KIND_USERS || *field == "name")
                .filter_map(|field| record.get(field)?.as_str())
                .find(|s| !s.trim().is_empty())
                .ok_or_else(|| message("Missing access import identity."))?;
            if !names.insert(key.to_lowercase()) {
                return Err(message("Duplicate access import identity."));
            }
            if let Some(marker) = record.get("recoveryTarget") {
                if marker.as_str() != Some(destination.as_str())
                    || target
                        .as_ref()
                        .is_none_or(|row| target_id(row) != target_id(record))
                {
                    return Err(message("Access backup target changed or is missing. Check server, organization, scope and identity."));
                }
            }
            if let Some(row) = target {
                let id = target_id(row);
                if id.is_empty() || !ids.insert(id) {
                    return Err(message("Missing or duplicate access import target ID."));
                }
            }
        }
        let digest = import_digest(&json!([
            "access-import-v1",
            self.kind,
            self.scope,
            self.url,
            self.org,
            records,
            targets,
            resolved
        ]))?;
        check_import_digest(self.expected, &digest)?;
        if self.preview {
            if let Some(dir) = self.destination.filter(|_| !ids.is_empty()) {
                check_backup_destination(self.source, dir)?;
            }
            if !self.json {
                eprintln!("ifMatch: {digest}");
            }
            return Ok(digest);
        }
        if !ids.is_empty() {
            let existing: Vec<_> = targets
                .iter()
                .flatten()
                .cloned()
                .map(|mut row| {
                    row.insert("recoveryTarget".into(), Value::String(destination.clone()));
                    row
                })
                .collect();
            let document = json!({
                "kind": self.kind, "version": super::ACCESS_EXPORT_VERSION, "records": existing
            });
            let dir = write_recovery_bundle(
                self.source,
                self.destination,
                &[(self.filename.into(), document)],
            )?;
            eprintln!("Access backup: {} (existing targets only)", dir.display());
        }
        report_import_target(
            self.scope,
            self.url,
            self.org,
            &format!(
                "matched={} missing={}",
                ids.len(),
                records.len() - ids.len()
            ),
        );
        Ok(digest)
    }
}

pub(super) fn preview(mut document: Value, digest: Option<String>) -> Value {
    if let Some(digest) = digest {
        document["ifMatch"] = Value::String(digest);
    }
    document
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::access::{ACCESS_EXPORT_KIND_USERS, ACCESS_USER_EXPORT_FILENAME};

    fn row(value: Value) -> Row {
        value.as_object().unwrap().clone()
    }

    #[test]
    fn access_recovery_binds_inputs_membership_target_scope_and_destination() {
        let root = tempfile::tempdir().unwrap();
        let source = root.path().join("source");
        let backup = root.path().join("backup");
        std::fs::create_dir(&source).unwrap();
        let mut guard = Recovery {
            kind: ACCESS_EXPORT_KIND_USERS,
            filename: ACCESS_USER_EXPORT_FILENAME,
            scope: "access user org",
            url: "https://grafana.invalid/a",
            org: "7",
            source: &source,
            destination: Some(&backup),
            expected: None,
            preview: true,
            json: true,
        };
        let records = [row(
            json!({"login":"alice","teams":["ops"],"password":"private"}),
        )];
        let targets = [Some(row(
            json!({"userId":10,"login":"alice","teams":[],"restoreTeamMemberships":true}),
        ))];
        let bindings = json!({"ops":5});
        let digest = guard.prepare(&records, &targets, &bindings).unwrap();
        assert_eq!(preview(json!({}), Some(digest.clone()))["ifMatch"], digest);
        assert!(!backup.exists());
        guard.preview = false;
        guard.expected = Some(&digest);
        assert!(guard
            .prepare(&records, &targets, &json!({"ops":6}))
            .is_err());
        assert!(guard.prepare(&records, &[None], &bindings).is_err());
        assert!(guard
            .prepare(&[row(json!({"login":"alice"}))], &targets, &bindings)
            .is_err());
        guard.org = "8";
        assert!(guard.prepare(&records, &targets, &bindings).is_err());
        assert!(!backup.exists());
        guard.org = "7";
        guard.prepare(&records, &targets, &bindings).unwrap();
        let raw = std::fs::read_to_string(backup.join(guard.filename)).unwrap();
        assert!(!raw.contains("private") && !raw.contains("grafana.invalid"));
        let restored =
            crate::access::user::load_access_import_records(&backup, guard.kind).unwrap();
        assert_eq!(restored[0]["restoreTeamMemberships"], true);
        guard.expected = None;
        guard.preview = true;
        assert!(guard.prepare(&restored, &targets, &bindings).is_err());
        guard.destination = None;
        guard.prepare(&restored, &targets, &bindings).unwrap();
        assert!(guard.prepare(&restored, &[None], &bindings).is_err());
        guard.scope = "access user global";
        assert!(guard.prepare(&restored, &targets, &bindings).is_err());
        guard.scope = "access user org";
        guard.url = "https://grafana.invalid/b";
        assert!(guard.prepare(&restored, &targets, &bindings).is_err());
    }
}
