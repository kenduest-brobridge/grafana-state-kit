//! Redacted inventory snapshots. Never serialize the original Grafana object.
use super::cli_defs::{ResourceDiffArgs, ResourceExportArgs, ResourceKind};
use super::runtime::{build_client, fixed_version};
use crate::common::{message, write_json_file, Result};
use clap::ValueEnum;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{collections::BTreeMap, path::Path};

const SCHEMA: &str = "grafana-util.resource-review/v1";

pub(super) fn parse_kind(raw: &str) -> std::result::Result<ResourceKind, String> {
    ResourceKind::value_variants()
        .iter()
        .copied()
        .find(|k| k.supports_snapshot() && k.as_str() == raw)
        .ok_or_else(|| {
            "Expected variables, app-alert-rules, recording-rules or rule-sequences.".into()
        })
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum State {
    Complete,
    Unauthorized,
    Unknown,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Snapshot {
    schema: String,
    kind: String,
    api_version: String,
    namespace: String,
    source_id: String,
    redacted: bool,
    importable: bool,
    status: State,
    count: usize,
    items: Vec<Entry>,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Entry {
    name: String,
    uid: String,
    resource_version: String,
    folder: String,
    summary: Summary,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
enum Summary {
    Variable {
        model: String,
    },
    Rule {
        paused: bool,
        expressions: usize,
    },
    Sequence {
        recording_rules: usize,
        alert_rules: usize,
    },
}

pub(super) fn valid_id(s: &str) -> bool {
    !s.is_empty()
        && s != "."
        && s != ".."
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}

fn invalid() -> crate::common::GrafanaCliError {
    message("Invalid or incomplete resource review data.")
}

fn project(kind: ResourceKind, objects: Vec<Value>) -> Result<Vec<Entry>> {
    let mut entries = Vec::with_capacity(objects.len());
    for object in objects {
        let metadata = &object["metadata"];
        let spec = &object["spec"];
        let summary = match kind {
            ResourceKind::Variables => {
                if !spec["spec"].is_object() {
                    return Err(invalid());
                }
                Summary::Variable {
                    model: spec["kind"].as_str().ok_or_else(invalid)?.into(),
                }
            }
            ResourceKind::AppAlertRules | ResourceKind::RecordingRules => Summary::Rule {
                paused: spec
                    .get("paused")
                    .map_or(Some(false), Value::as_bool)
                    .ok_or_else(invalid)?,
                expressions: spec["expressions"].as_object().ok_or_else(invalid)?.len(),
            },
            ResourceKind::RuleSequences => Summary::Sequence {
                recording_rules: spec["recordingRules"].as_array().ok_or_else(invalid)?.len(),
                alert_rules: match spec.get("alertRules") {
                    None => 0,
                    Some(list) => list.as_array().ok_or_else(invalid)?.len(),
                },
            },
            _ => return Err(invalid()),
        };
        let optional = |field: Option<&Value>| -> Result<String> {
            field
                .map_or(Some(""), Value::as_str)
                .map(str::to_owned)
                .ok_or_else(invalid)
        };
        let folder = match metadata.get("annotations") {
            None => String::new(),
            Some(a) => optional(a.as_object().ok_or_else(invalid)?.get("grafana.app/folder"))?,
        };
        entries.push(Entry {
            name: metadata["name"].as_str().ok_or_else(invalid)?.into(),
            uid: optional(metadata.get("uid"))?,
            resource_version: metadata["resourceVersion"]
                .as_str()
                .ok_or_else(invalid)?
                .into(),
            folder,
            summary,
        });
    }
    entries.sort_by(|a, b| a.name.cmp(&b.name));
    validate_entries(kind, &entries)?;
    Ok(entries)
}

pub(super) fn variable_model(model: &str) -> bool {
    matches!(
        model,
        "QueryVariable"
            | "CustomVariable"
            | "TextVariable"
            | "ConstantVariable"
            | "DatasourceVariable"
            | "IntervalVariable"
            | "AdhocVariable"
            | "GroupByVariable"
            | "SwitchVariable"
    )
}

fn validate_entries(kind: ResourceKind, entries: &[Entry]) -> Result<()> {
    if entries.windows(2).any(|pair| pair[0].name >= pair[1].name) {
        return Err(invalid());
    }
    for e in entries {
        let compatible = match (&e.summary, kind) {
            (Summary::Variable { model }, ResourceKind::Variables) => variable_model(model),
            (Summary::Rule { .. }, ResourceKind::AppAlertRules | ResourceKind::RecordingRules)
            | (Summary::Sequence { .. }, ResourceKind::RuleSequences) => true,
            _ => false,
        };
        if !compatible
            || !valid_id(&e.name)
            || !valid_id(&e.resource_version)
            || (!e.uid.is_empty() && !valid_id(&e.uid))
            || (!e.folder.is_empty() && !valid_id(&e.folder))
        {
            return Err(invalid());
        }
    }
    Ok(())
}

pub(super) fn export(args: &ResourceExportArgs) -> Result<()> {
    if !valid_id(&args.source_id) || !valid_id(&args.namespace) {
        return Err(message(
            "Use letters, digits, dots, underscores and hyphens for source-id and namespace.",
        ));
    }
    let version = fixed_version(args.kind, args.api_mode)?;
    let resource = args.kind.fixed_api().ok_or_else(invalid)?;
    let client = build_client(&args.common)?;
    let read = client
        .app_platform()
        .list_all(resource, &args.namespace, Some(500))
        .and_then(|items| project(args.kind, items));
    let (status, items, error) = match read {
        Ok(items) => (State::Complete, items, None),
        Err(error) => {
            let code = error.status_code();
            let status = if matches!(code, Some(401 | 403)) {
                State::Unauthorized
            } else {
                State::Unknown
            };
            let reason = code.map_or_else(
                || "incomplete or invalid response".into(),
                |c| format!("HTTP {c}"),
            );
            (
                status,
                vec![],
                Some(message(format!(
                    "Resource export failed ({reason}). Only the failure status was saved."
                ))),
            )
        }
    };
    let snapshot = Snapshot {
        schema: SCHEMA.into(),
        kind: args.kind.as_str().into(),
        api_version: version.path_segment().into(),
        namespace: args.namespace.clone(),
        source_id: args.source_id.clone(),
        redacted: true,
        importable: false,
        status,
        count: items.len(),
        items,
    };
    write_json_file(&args.output_file, &serde_json::to_value(snapshot)?, false)?;
    if let Some(error) = error {
        return Err(error);
    }
    Ok(())
}

fn load(path: &Path) -> Result<Snapshot> {
    let snap: Snapshot =
        serde_json::from_reader(std::fs::File::open(path)?).map_err(|_| invalid())?;
    let kind = parse_kind(&snap.kind).map_err(|_| invalid())?;
    if snap.schema != SCHEMA
        || !snap.redacted
        || snap.importable
        || !valid_id(&snap.source_id)
        || !valid_id(&snap.namespace)
        || snap.api_version
            != kind
                .fixed_api()
                .ok_or_else(invalid)?
                .version()
                .path_segment()
        || snap.count != snap.items.len()
        || (snap.status != State::Complete && snap.count != 0)
    {
        return Err(invalid());
    }
    validate_entries(kind, &snap.items)?;
    Ok(snap)
}

fn compare(before: &[Entry], after: &[Entry], full: bool) -> Value {
    let mut prior: BTreeMap<_, _> = before.iter().map(|e| (&e.name, e)).collect();
    let mut added = vec![];
    let mut changed = vec![];
    for item in after {
        match prior.remove(&item.name) {
            None => added.push(&item.name),
            Some(old) if old != item => changed.push(&item.name),
            _ => {}
        }
    }
    let missing: Vec<_> = prior.into_keys().collect();
    let status = if !full && !missing.is_empty() {
        "unknown"
    } else if added.is_empty() && changed.is_empty() && missing.is_empty() {
        "unchanged"
    } else {
        "changed"
    };
    let (deleted, unknown) = if full {
        (missing, vec![])
    } else {
        (vec![], missing)
    };
    json!({"status":status,"added":added,"changed":changed,"deleted":deleted,"unknown":unknown})
}

pub(super) fn diff(args: &ResourceDiffArgs) -> Result<()> {
    let before = load(&args.before)?;
    let after = load(&args.after)?;
    if before.source_id != after.source_id
        || before.namespace != after.namespace
        || before.kind != after.kind
    {
        return Err(message(
            "Resource snapshots must have the same source-id, namespace and kind.",
        ));
    }
    let report = match (&before.status, &after.status) {
        (State::Complete, State::Complete) => {
            compare(&before.items, &after.items, args.full_visibility)
        }
        (State::Unauthorized, _) | (_, State::Unauthorized) => json!({"status":"unauthorized"}),
        _ => json!({"status":"unknown"}),
    };
    println!("{}", serde_json::to_string_pretty(&report)?);
    if report["status"] == "unknown" || report["status"] == "unauthorized" {
        return Err(message("Cannot establish a complete resource comparison."));
    }
    Ok(())
}

#[cfg(test)]
#[path = "snapshot_rust_tests.rs"]
mod tests;
