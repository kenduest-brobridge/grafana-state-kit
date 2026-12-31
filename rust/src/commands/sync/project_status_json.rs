//! Small JSON accessors shared by sync-owned project-status producers.

use crate::project_status::{status_finding, ProjectStatusFinding};
use serde_json::Value;

pub(super) mod section_name {
    pub(in crate::sync) const SUMMARY: &str = "summary";
    pub(in crate::sync) const PROVIDER_ASSESSMENT: &str = "providerAssessment";
    pub(in crate::sync) const SECRET_PLACEHOLDER_ASSESSMENT: &str = "secretPlaceholderAssessment";
    pub(in crate::sync) const ALERT_ARTIFACT_ASSESSMENT: &str = "alertArtifactAssessment";
}

pub(super) fn summary_number(document: &Value, key: &str) -> usize {
    document
        .get(section_name::SUMMARY)
        .and_then(|value| value.get(key))
        .and_then(Value::as_u64)
        .unwrap_or(0) as usize
}

// Older documents may carry the provider count in the nested assessment.
pub(super) fn bundle_counts_valid(document: &Value) -> bool {
    let provider = document.pointer("/summary/providerBlockingCount");
    let nested_provider = document.pointer("/providerAssessment/summary/blockingCount");
    let required = [
        document.pointer("/summary/resourceCount"),
        document.pointer("/summary/syncBlockingCount"),
        provider.or(nested_provider),
    ];
    let optional = [
        nested_provider,
        document.pointer("/summary/secretPlaceholderBlockingCount"),
        document.pointer("/summary/alertArtifactBlockedCount"),
        document.pointer("/summary/blockedCount"),
        document.pointer("/secretPlaceholderAssessment/summary/blockingCount"),
        document.pointer("/alertArtifactAssessment/summary/blockedCount"),
    ];
    required.into_iter().all(|v| v.is_some_and(Value::is_u64))
        && optional.into_iter().flatten().all(Value::is_u64)
}

pub(super) fn section_object<'a>(document: Option<&'a Value>, key: &str) -> Option<&'a Value> {
    document
        .and_then(Value::as_object)
        .and_then(|object| object.get(key))
}

pub(super) fn section_bool(document: Option<&Value>, section: &str, key: &str) -> bool {
    section_object(document, section)
        .and_then(|value| value.get(key))
        .and_then(Value::as_bool)
        .unwrap_or(false)
}

pub(super) fn section_text(document: Option<&Value>, section: &str, key: &str) -> Option<String> {
    section_object(document, section)
        .and_then(|value| value.get(key))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

pub(super) fn section_number(document: Option<&Value>, section: &str, key: &str) -> usize {
    section_object(document, section)
        .and_then(|value| value.get(key))
        .and_then(Value::as_u64)
        .unwrap_or(0) as usize
}

pub(super) fn section_summary_number(document: &Value, section: &str, key: &str) -> usize {
    section_object(Some(document), section)
        .and_then(Value::as_object)
        .and_then(|object| object.get(section_name::SUMMARY))
        .and_then(Value::as_object)
        .and_then(|object| object.get(key))
        .and_then(Value::as_u64)
        .unwrap_or(0) as usize
}

pub(super) fn provider_blocking_evidence(document: &Value) -> (usize, &'static str) {
    let summary = summary_number(document, "providerBlockingCount");
    let nested =
        section_summary_number(document, section_name::PROVIDER_ASSESSMENT, "blockingCount");
    if nested > summary {
        (nested, "providerAssessment.summary.blockingCount")
    } else {
        (summary, "summary.providerBlockingCount")
    }
}

pub(super) fn secret_blocking_evidence(document: &Value) -> (usize, &'static str) {
    let summary = summary_number(document, "secretPlaceholderBlockingCount");
    let nested = section_summary_number(
        document,
        section_name::SECRET_PLACEHOLDER_ASSESSMENT,
        "blockingCount",
    );
    if nested > summary {
        (nested, "secretPlaceholderAssessment.summary.blockingCount")
    } else {
        (summary, "summary.secretPlaceholderBlockingCount")
    }
}

pub(super) fn alert_blocking_evidence(document: &Value) -> (usize, &'static str) {
    let summary = summary_number(document, "alertArtifactBlockedCount");
    let nested = section_summary_number(
        document,
        section_name::ALERT_ARTIFACT_ASSESSMENT,
        "blockedCount",
    );
    if nested > summary {
        (nested, "alertArtifactAssessment.summary.blockedCount")
    } else {
        (summary, "summary.alertArtifactBlockedCount")
    }
}

pub(super) fn plan_only_warning(document: &Value) -> Option<ProjectStatusFinding> {
    let summary = summary_number(document, "alertArtifactPlanOnlyCount");
    let nested = section_summary_number(
        document,
        section_name::ALERT_ARTIFACT_ASSESSMENT,
        "planOnlyCount",
    );
    if nested.max(summary) > 0 {
        let source = if nested > summary {
            "alertArtifactAssessment.summary.planOnlyCount"
        } else {
            "summary.alertArtifactPlanOnlyCount"
        };
        return Some(status_finding(
            "alert-artifact-plan-only",
            nested.max(summary),
            source,
        ));
    }
    let count = summary_number(document, "planOnlyCount");
    (count > 0).then(|| status_finding("bundle-plan-only", count, "summary.planOnlyCount"))
}

pub(super) fn section_array_count(document: &Value, section: &str, key: &str) -> usize {
    section_object(Some(document), section)
        .and_then(Value::as_object)
        .and_then(|object| object.get(key))
        .and_then(Value::as_array)
        .map(Vec::len)
        .unwrap_or(0)
}

pub(super) fn value_array_count(document: Option<&Value>) -> usize {
    document
        .and_then(Value::as_array)
        .map(Vec::len)
        .unwrap_or(0)
}

pub(super) fn push_unique(next_actions: &mut Vec<String>, action: &str) {
    if !next_actions.iter().any(|item| item == action) {
        next_actions.push(action.to_string());
    }
}
