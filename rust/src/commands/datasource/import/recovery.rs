use std::path::{Path, PathBuf};

use serde_json::{json, Map, Value};

use super::datasource_import_dry_run::Review;
use super::{
    build_all_orgs_export_index, build_all_orgs_export_metadata, build_datasource_export_metadata,
    build_export_index, datasource_export_support::build_export_record_from_datasource,
    DatasourceImportArgs, DATASOURCE_EXPORT_FILENAME, EXPORT_METADATA_FILENAME,
};
use crate::common::{message, write_recovery_bundle, Result};

fn unsafe_value(value: &Value) -> bool {
    match value {
        Value::Array(items) => items.iter().any(unsafe_value),
        Value::Object(fields) => fields.iter().any(|(name, value)| {
            let key = name.to_ascii_lowercase().replace(['_', '-'], "");
            (!value.is_boolean()
                && !value.is_null()
                && [
                    "password",
                    "secret",
                    "token",
                    "apikey",
                    "privatekey",
                    "securejson",
                    "httpheadervalue",
                    "authorization",
                    "accesskey",
                    "tlsclientkey",
                ]
                .iter()
                .any(|word| key.contains(word)))
                || unsafe_value(value)
        }),
        Value::String(text) => {
            text.contains("-----BEGIN ")
                || text.starts_with("Bearer ")
                || reqwest::Url::parse(text).is_ok_and(|url| {
                    !url.username().is_empty()
                        || url.password().is_some()
                        || url.query().is_some()
                        || url.fragment().is_some()
                })
        }
        _ => false,
    }
}

pub(super) fn snapshot(
    full: &Map<String, Value>,
    org: &str,
    id: &str,
) -> Result<Map<String, Value>> {
    let record = build_export_record_from_datasource(full, org, id);
    if record.uid.is_empty()
        || record.name.is_empty()
        || record.datasource_type.is_empty()
        || !matches!(full.get("id").and_then(Value::as_i64), Some(1..))
        || !matches!(record.version, Some(1..))
        || full.get("readOnly").is_some_and(|v| !v.is_boolean())
        || full
            .get("jsonData")
            .is_some_and(|v| !v.is_object() && !v.is_null())
        || full.contains_key("secureJsonDataPlaceholders")
    {
        return Err(message(
            "Incomplete or invalid datasource response. Cannot prepare a recovery inventory.",
        ));
    }
    let mut visible = record.to_inventory_record();
    let placeholders = visible.remove("secureJsonDataPlaceholders");
    if visible.values().any(unsafe_value) {
        return Err(message("Datasource configuration may contain inline credentials. Move them to secure fields before overwriting."));
    }
    if let Some(fields) = placeholders {
        visible.insert("secureJsonDataPlaceholders".into(), fields);
    }
    Ok(visible)
}

pub(super) fn routed_digest(
    args: &DatasourceImportArgs,
    tokens: &[String],
    scope_count: usize,
) -> Result<Option<String>> {
    if args.create_missing_orgs || tokens.len() != scope_count {
        if args.if_match.is_some() {
            return Err(message(
                "Datasource destination changed since preview. Cannot verify all organizations.",
            ));
        }
        return Ok(None);
    }
    let digest = crate::common::import_digest(&json!(["datasource-routed", tokens]))?;
    crate::common::check_import_digest(args.if_match.as_deref(), &digest)?;
    Ok(Some(digest))
}

fn inventory_only(mut document: Value) -> Value {
    if let Some(object) = document.as_object_mut() {
        object.remove("provisioningFile");
        object.remove("provisioningProjection");
        if let Some(variants) = object.get_mut("variants").and_then(Value::as_object_mut) {
            variants.remove("provisioning");
        }
    }
    document
}

pub(super) fn save<'a>(
    args: &DatasourceImportArgs,
    reviews: impl Iterator<Item = &'a Review>,
) -> Result<()> {
    let mut files = Vec::new();
    let mut index = Vec::new();
    let mut count = 0;
    for review in reviews.filter(|review| !review.targets.is_empty()) {
        let id = &review.report.target_org_id;
        let root = if args.use_export_org {
            PathBuf::from(format!("org_{id}"))
        } else {
            PathBuf::new()
        };
        let records = review.targets.values().cloned().collect::<Vec<_>>();
        let mut metadata = build_datasource_export_metadata(
            "",
            None,
            Some("org"),
            Some(id),
            Some(&review.org_name),
            &root,
            records.len(),
        );
        metadata["beforeUpdate"] = json!(review.recovery_target);
        let scope_index = build_export_index(&records);
        if args.use_export_org {
            for entry in scope_index["items"].as_array().into_iter().flatten() {
                if let Some(mut item) = entry.as_object().cloned() {
                    item.insert("exportDir".into(), json!(root));
                    index.push(item);
                }
            }
        }
        files.push((
            root.join(EXPORT_METADATA_FILENAME),
            inventory_only(metadata),
        ));
        files.push((root.join("index.json"), inventory_only(scope_index)));
        files.push((root.join(DATASOURCE_EXPORT_FILENAME), json!(records)));
        count += 1;
    }
    if files.is_empty() {
        return Ok(());
    }
    if args.use_export_org {
        files.push((
            EXPORT_METADATA_FILENAME.into(),
            inventory_only(build_all_orgs_export_metadata(
                "",
                None,
                Path::new("."),
                count,
                index.len(),
            )),
        ));
        files.push((
            "index.json".into(),
            inventory_only(build_all_orgs_export_index(&index)),
        ));
    }
    let source = args
        .input_dir
        .as_deref()
        .ok_or_else(|| message("Missing datasource import directory."))?;
    let path = write_recovery_bundle(source, args.backup_dir.as_deref(), &files)?;
    eprintln!("Datasource backup: {}", path.display());
    eprintln!("Secret values are excluded. Restoring updates keeps current secrets unless replacements are supplied.");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::datasource::{
        discover_export_org_import_scopes, load_import_records, DatasourceCliArgs,
        DatasourceGroupCommand, DatasourceImportDryRunReport, DatasourceImportInputFormat,
    };

    fn sample(id: &str) -> Review {
        let full = json!({
            "id":42, "uid":"same-uid", "name":"Metrics", "type":"prometheus",
            "url":"https://metrics.example", "access":"proxy", "version":7,
            "jsonData":{"timeout":10}, "secureJsonFields":{"basicAuthPassword":true},
            "secureJsonData":{"basicAuthPassword":"forbidden-secret"}, "password":"forbidden-secret"
        });
        let visible = snapshot(full.as_object().unwrap(), "Ops", id).unwrap();
        Review {
            report: DatasourceImportDryRunReport {
                if_match: None,
                mode: "create-or-update".into(),
                input_dir: PathBuf::new(),
                input_format: DatasourceImportInputFormat::Inventory,
                target_org_id: id.into(),
                source_org_id: id.into(),
                rows: vec![],
                datasource_count: 2,
                would_create: 1,
                would_update: 1,
                would_skip: 0,
                would_block: 0,
            },
            records: vec![],
            live: vec![],
            targets: [("same-uid".into(), visible)].into(),
            identities: [("same-uid".into(), Some(json!(42)))].into(),
            org_name: "Ops".into(),
            recovery_target: format!("target-{id}"),
        }
    }

    #[test]
    fn datasource_recheck_rejects_changed_identity_scope_or_snapshot() {
        let review = sample("7");
        let current = json!({
            "id":42, "orgId":7, "uid":"same-uid", "name":"Metrics", "type":"prometheus",
            "url":"https://metrics.example", "access":"proxy", "version":7,
            "jsonData":{"timeout":10}, "secureJsonFields":{"basicAuthPassword":true}
        });
        review
            .check_target("same-uid", current.as_object().unwrap())
            .unwrap();
        for (key, value) in [
            ("id", json!(43)),
            ("orgId", json!(9)),
            ("version", json!(8)),
            ("readOnly", json!(true)),
            ("jsonData", json!({"timeout":12})),
            ("secureJsonFields", json!({})),
        ] {
            let mut changed = current.clone();
            changed[key] = value;
            assert!(
                review
                    .check_target("same-uid", changed.as_object().unwrap())
                    .is_err(),
                "{key}"
            );
        }
    }

    #[test]
    fn datasource_recovery_saves_existing_targets_only_and_round_trips_orgs() {
        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join("source");
        std::fs::create_dir(&source).unwrap();
        let DatasourceGroupCommand::Import(mut args) = DatasourceCliArgs::parse_normalized_from([
            "datasource",
            "import",
            "--input-dir",
            source.to_str().unwrap(),
            "--overwrite",
        ])
        .command
        else {
            panic!("expected import")
        };
        for routed in [false, true] {
            args.use_export_org = routed;
            args.input_dir = Some(source.clone());
            let backup = temp.path().join(if routed { "routed" } else { "single" });
            args.backup_dir = Some(backup.clone());
            let mut reviews = vec![sample("7")];
            if routed {
                reviews.push(sample("9"));
            }
            save(&args, reviews.iter()).unwrap();
            assert!(save(&args, reviews.iter()).is_err());
            args.input_dir = Some(backup.clone());
            let roots = if routed {
                discover_export_org_import_scopes(&args)
                    .unwrap()
                    .into_iter()
                    .map(|scope| scope.input_dir)
                    .collect::<Vec<_>>()
            } else {
                vec![backup]
            };
            assert_eq!(roots.len(), reviews.len());
            for (root, review) in roots.iter().zip(&reviews) {
                let (metadata, records) = load_import_records(root, args.input_format).unwrap();
                assert_eq!(metadata.recovery.as_ref(), Some(&review.recovery_target));
                assert_eq!(records.len(), 1);
                assert_eq!(records[0].uid, "same-uid");
                assert_eq!(records[0].org_id, review.report.target_org_id);
                assert_eq!(records[0].version, Some(7));
                assert!(records[0].secure_json_data_placeholders.is_some());
                let text = std::fs::read_to_string(root.join(DATASOURCE_EXPORT_FILENAME)).unwrap();
                assert!(!text.contains("forbidden-secret"));
            }
        }
    }

    #[test]
    fn datasource_recovery_requires_stable_identity_and_valid_write_guards() {
        let full = json!({
            "id":42, "uid":"a", "name":"A", "type":"loki", "version":7, "readOnly":false
        });
        let valid = full.as_object().unwrap();
        snapshot(valid, "Ops", "1").unwrap();
        for field in ["id", "version"] {
            let mut missing = valid.clone();
            missing.remove(field);
            assert!(snapshot(&missing, "Ops", "1").is_err(), "{field}");
        }
        for (field, value) in [
            ("id", json!(0)),
            ("version", json!("7")),
            ("readOnly", json!("true")),
        ] {
            let mut invalid = valid.clone();
            invalid.insert(field.into(), value);
            assert!(snapshot(&invalid, "Ops", "1").is_err(), "{field}");
        }
    }

    #[test]
    fn datasource_recovery_rejects_inline_credentials() {
        for value in [
            json!({"nested":[{"api_key":"private"}]}),
            json!({"headers":{"Authorization":"private"}}),
            json!({"url":"https://user:private@example.org"}),
        ] {
            let full =
                json!({"id":42,"version":7,"uid":"a","name":"A","type":"loki","jsonData":value});
            assert!(snapshot(full.as_object().unwrap(), "Ops", "1").is_err());
        }
    }
}
