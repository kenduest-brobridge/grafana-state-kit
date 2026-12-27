//! Build an executable sync apply intent from a reviewed plan document.
//! This module checks plan kind, enforces review and approval gates, and extracts the
//! runnable operations that are safe to hand to the apply executor. It rejects plans
//! that are unreviewed, unsupported, or missing explicit approval.

use super::apply_contract::{
    load_apply_intent_document, SyncApplyIntentDocument, SyncApplyOperation,
};
use super::json::{require_json_array_field, require_json_object};
use super::workbench::{SYNC_APPLY_INTENT_KIND, SYNC_APPLY_INTENT_SCHEMA_VERSION, SYNC_PLAN_KIND};
use crate::common::{message, tool_version, GrafanaCliError, Result};
use crate::review_contract::{is_review_apply_action, REVIEW_ACTION_WOULD_DELETE};
use serde_json::Value;

pub(super) fn validate_live_alert_assessments(plan: &Value) -> Result<()> {
    // Managed fields are present on the plan, before conversion to transport operations.
    for operation in require_json_array_field(
        require_json_object(plan, "Sync plan document")?,
        "operations",
        "Sync plan document",
    )? {
        let action = operation
            .get("action")
            .and_then(Value::as_str)
            .unwrap_or_default();
        if operation["kind"] != "alert"
            || !is_review_apply_action(action)
            || action == REVIEW_ACTION_WOULD_DELETE
        {
            continue;
        }
        let assessment = super::plan_builder::build_sync_alert_assessment_document(
            std::slice::from_ref(operation),
        );
        let rule = &assessment["alerts"][0];
        if rule["liveApplyAllowed"] != true {
            return Err(message(format!(
                "Refusing live alert write for {}: {}",
                operation["identity"].as_str().unwrap_or_default(),
                rule["detail"]
                    .as_str()
                    .unwrap_or("missing live-apply assessment")
            )));
        }
    }
    Ok(())
}

pub fn build_sync_apply_intent_document(plan_document: &Value, approve: bool) -> Result<Value> {
    let plan = require_json_object(plan_document, "Sync plan document")?;
    if plan.get("kind").and_then(Value::as_str) != Some(SYNC_PLAN_KIND) {
        return Err(message("Sync plan document kind is not supported."));
    }
    let review_required = plan
        .get("reviewRequired")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let reviewed = plan
        .get("reviewed")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    if review_required && !reviewed {
        return Err(message(
            "Refusing local sync apply intent before the reviewable plan is marked reviewed.",
        ));
    }
    if !approve {
        return Err(message(
            "Refusing local sync apply intent without explicit approval.",
        ));
    }
    let operations = require_json_array_field(plan, "operations", "Sync plan document")?.clone();
    let allow_prune = plan
        .get("allowPrune")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    if !allow_prune
        && operations
            .iter()
            .any(|op| op["action"] == REVIEW_ACTION_WOULD_DELETE)
    {
        return Err(message(
            "Refusing sync delete without allowPrune enabled in the reviewed plan.",
        ));
    }
    let executable_operations = operations
        .into_iter()
        .filter(|item| {
            item.get("action")
                .and_then(Value::as_str)
                .map(is_review_apply_action)
                .unwrap_or(false)
        })
        .map(|mut item| {
            // Prune plans have no desired resource, while the executor expects an empty body.
            if item.get("action").and_then(Value::as_str) == Some(REVIEW_ACTION_WOULD_DELETE)
                && item.get("desired") == Some(&Value::Null)
            {
                if let Some(object) = item.as_object_mut() {
                    object.remove("desired");
                }
            }
            item
        })
        .map(serde_json::from_value::<SyncApplyOperation>)
        .collect::<serde_json::Result<Vec<_>>>()?;

    let document = serde_json::to_value(SyncApplyIntentDocument {
        kind: SYNC_APPLY_INTENT_KIND.to_string(),
        schema_version: SYNC_APPLY_INTENT_SCHEMA_VERSION,
        tool_version: tool_version().to_string(),
        mode: "apply".to_string(),
        reviewed,
        review_required,
        allow_prune,
        approved: true,
        summary: plan.get("summary").cloned().unwrap_or(Value::Null),
        alert_assessment: plan.get("alertAssessment").cloned().unwrap_or(Value::Null),
        operations: executable_operations,
    })
    .map_err(GrafanaCliError::from)?;
    load_apply_intent_document(&document)?;
    Ok(document)
}
