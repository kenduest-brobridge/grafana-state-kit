//! Alert compare helpers for deterministic diff and export-index documents.
//!
//! Responsibilities:
//! - Normalize compare payloads into stable object ordering.
//! - Build and serialize compare payload envelopes consumed by import snapshots.
//! - Maintain ordered index and summary rendering for predictable diff output.

use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::Path;

use crate::common::Result;

pub(crate) fn build_compare_document(kind: &str, payload: &Map<String, Value>) -> Value {
    Value::Object(Map::from_iter([
        ("kind".to_string(), Value::String(kind.to_string())),
        ("spec".to_string(), Value::Object(payload.clone())),
    ]))
}

pub(crate) fn canonicalize_value(value: &Value) -> Value {
    match value {
        Value::Array(items) => Value::Array(items.iter().map(canonicalize_value).collect()),
        Value::Object(object) => {
            let sorted = object
                .iter()
                .map(|(key, item)| (key.clone(), canonicalize_value(item)))
                .collect::<BTreeMap<_, _>>();
            Value::Object(Map::from_iter(sorted))
        }
        _ => value.clone(),
    }
}

pub(crate) fn serialize_compare_document(document: &Value) -> Result<String> {
    Ok(serde_json::to_string(&canonicalize_value(document))?)
}

fn changed_keys<'a>(before: &'a Value, after: &'a Value) -> BTreeSet<&'a str> {
    [before, after]
        .into_iter()
        .filter_map(Value::as_object)
        .flat_map(|object| object.keys().map(String::as_str))
        .filter(|key| before.get(*key) != after.get(*key))
        .collect()
}

pub(super) fn contact_changes(remote: &Value, local: &Value) -> (Vec<String>, usize) {
    const SAFE_SETTINGS: &[&str] = &[
        "addresses",
        "apiKey",
        "authorization_credentials",
        "authorization_scheme",
        "headers",
        "httpHeaders",
        "httpMethod",
        "maxAlerts",
        "message",
        "password",
        "recipient",
        "subject",
        "text",
        "title",
        "token",
        "url",
        "username",
    ];
    let (before, after) = (&remote["spec"], &local["spec"]);
    let mut fields = Vec::new();
    let mut unknown = 0;
    for key in changed_keys(before, after) {
        match key {
            "uid" | "name" | "type" | "disableResolveMessage" => fields.push(key.to_owned()),
            "settings" | "secureSettings" => {
                let keys = changed_keys(&before[key], &after[key]);
                if keys.is_empty() {
                    fields.push(key.to_owned());
                }
                // Nested maps can have user-defined keys, including custom header names.
                for setting in keys {
                    if SAFE_SETTINGS.contains(&setting) {
                        fields.push(format!("{key}.{setting}"));
                    } else {
                        unknown += 1;
                    }
                }
            }
            _ => unknown += 1,
        }
    }
    (fields, unknown)
}

pub(crate) fn build_compare_diff_text(
    remote_compare: &Value,
    local_compare: &Value,
    identity: &str,
    resource_file: &Path,
) -> Result<String> {
    if local_compare["kind"] == super::CONTACT_POINT_KIND {
        let (fields, unknown) = contact_changes(remote_compare, local_compare);
        return Ok(format!(
            "Changed fields: [{}], unknownChangedFieldCount={unknown}\n",
            fields.join(", ")
        ));
    }
    let remote_pretty = serde_json::to_string_pretty(&canonicalize_value(remote_compare))?;
    let local_pretty = serde_json::to_string_pretty(&canonicalize_value(local_compare))?;
    let mut text = String::new();
    let _ = writeln!(&mut text, "--- remote:{identity}");
    let _ = writeln!(&mut text, "+++ {}", resource_file.display());
    for line in remote_pretty.lines() {
        let _ = writeln!(&mut text, "-{line}");
    }
    for line in local_pretty.lines() {
        let _ = writeln!(&mut text, "+{line}");
    }
    Ok(text)
}

pub(crate) fn build_resource_identity(kind: &str, payload: &Map<String, Value>) -> String {
    match kind {
        super::RULE_KIND => super::string_field(payload, "uid", "unknown"),
        super::CONTACT_POINT_KIND => {
            let uid = super::string_field(payload, "uid", "");
            if uid.is_empty() {
                super::string_field(payload, "name", "unknown")
            } else {
                uid
            }
        }
        super::MUTE_TIMING_KIND | super::TEMPLATE_KIND => {
            super::string_field(payload, "name", "unknown")
        }
        super::POLICIES_KIND => super::string_field(payload, "receiver", "root"),
        _ => "unknown".to_string(),
    }
}

pub(crate) fn append_root_index_item(
    root_index: &mut Map<String, Value>,
    subdir: &str,
    item: Value,
) {
    let items = root_index
        .entry(subdir.to_string())
        .or_insert_with(|| Value::Array(Vec::new()));
    if let Value::Array(entries) = items {
        entries.push(item);
    }
}

pub(crate) fn write_resource_indexes(
    resource_dirs: &BTreeMap<&'static str, std::path::PathBuf>,
    root_index: &Map<String, Value>,
) -> Result<()> {
    for (kind, subdir) in super::resource_subdir_by_kind() {
        let Some(Value::Array(items)) = root_index.get(subdir) else {
            continue;
        };
        super::write_json_file(
            &resource_dirs[kind].join("index.json"),
            &Value::Array(items.clone()),
            true,
        )?;
    }
    Ok(())
}

pub(crate) fn format_export_summary(root_index: &Map<String, Value>, index_path: &Path) -> String {
    format!(
        "Exported {} alert rules, {} contact points, {} mute timings, {} notification policy documents, {} templates. Root index: {}",
        root_index.get(super::RULES_SUBDIR).and_then(Value::as_array).map(Vec::len).unwrap_or(0),
        root_index
            .get(super::CONTACT_POINTS_SUBDIR)
            .and_then(Value::as_array)
            .map(Vec::len)
            .unwrap_or(0),
        root_index
            .get(super::MUTE_TIMINGS_SUBDIR)
            .and_then(Value::as_array)
            .map(Vec::len)
            .unwrap_or(0),
        root_index
            .get(super::POLICIES_SUBDIR)
            .and_then(Value::as_array)
            .map(Vec::len)
            .unwrap_or(0),
        root_index
            .get(super::TEMPLATES_SUBDIR)
            .and_then(Value::as_array)
            .map(Vec::len)
            .unwrap_or(0),
        index_path.display(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn contact_point_diff_hides_settings_without_masking_comparison() {
        let local = json!({
            "kind": crate::alert::CONTACT_POINT_KIND,
            "spec": {
                "name": "On-call", "type": "webhook",
                "settings": {"url": "local-secret", "headers": [{"value": "nested-secret"}]},
                "secureSettings": {"password": "other-secret"}
            }
        });
        let mut remote = local.clone();
        remote["spec"]["settings"]["url"] = json!("remote-secret");
        for baseline in [&remote, &json!({})] {
            let diff =
                build_compare_diff_text(baseline, &local, "cp", Path::new("cp.json")).unwrap();
            assert!(!diff.contains("On-call") && !diff.contains("webhook"));
            assert!(diff.contains("settings.url"));
            assert!(!diff.contains("-secret"));
        }
        assert_ne!(
            serialize_compare_document(&local).unwrap(),
            serialize_compare_document(&remote).unwrap()
        );
    }

    #[test]
    fn contact_point_diff_counts_unknown_keys_and_keeps_headers_opaque() {
        let local = json!({
            "kind": crate::alert::CONTACT_POINT_KIND,
            "spec": {
                "name": "On-call", "type": "webhook",
                "settings": {
                    "headers": {"X-Custom": "sensitive"},
                    "url": "https://example.invalid",
                    "new-private": null, "same-private": "same"
                },
                "secureSettings": {"token": "sensitive"}
            }
        });
        let remote = json!({"spec":{
            "name":"On-call", "type":"webhook", "custom-private":1,
            "settings":{"headers":{"X-Other":"sensitive"}, "old-private":true,
                        "same-private":"same", "password":"sensitive"}
        }});
        let (fields, unknown) = contact_changes(&remote, &local);
        assert_eq!(unknown, 3);
        assert_eq!(
            fields,
            [
                "secureSettings.token",
                "settings.headers",
                "settings.password",
                "settings.url"
            ]
        );
        assert_eq!(contact_changes(&local, &local), (vec![], 0));
        let text = build_compare_diff_text(&remote, &local, "cp", Path::new("cp.json")).unwrap();
        assert_eq!(
            text,
            format!(
                "Changed fields: [{}], unknownChangedFieldCount=3\n",
                fields.join(", ")
            )
        );
    }
}
