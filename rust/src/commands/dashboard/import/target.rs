//! Dashboard import target review helpers.

use serde_json::{Map, Value};

use crate::common::{object_field, value_as_object, Result};

pub(super) fn target_version(target: &Value, uid: &str) -> Result<u64> {
    let version = target["version"]
        .as_u64()
        .filter(|n| *n > 0)
        .ok_or_else(|| {
            crate::common::message(format!(
                "Cannot verify the current version of dashboard uid={uid}."
            ))
        })?;
    if target["uid"].as_str() != Some(uid) || target["id"].as_i64().is_none_or(|id| id <= 0) {
        return Err(crate::common::message(format!(
            "Cannot verify the current dashboard ID for uid={uid}."
        )));
    }
    Ok(version)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DashboardTargetReviewKind {
    Ready,
    Warning,
    Blocked,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DashboardTargetReview {
    pub(crate) kind: DashboardTargetReviewKind,
    ownership: DashboardTargetOwnership,
    pub(crate) evidence: Vec<String>,
}

impl DashboardTargetReview {
    fn kind_label(&self) -> &'static str {
        match self.kind {
            DashboardTargetReviewKind::Ready => "ready",
            DashboardTargetReviewKind::Warning => "warn",
            DashboardTargetReviewKind::Blocked => "blocked",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DashboardTargetOwnership {
    ApiManaged,
    FileProvisioned,
    GitSyncManaged,
    ManagedUnknown,
}

impl DashboardTargetOwnership {
    pub(crate) fn edit_hint(self) -> &'static str {
        match self {
            Self::GitSyncManaged => "Edit the source repository.",
            Self::FileProvisioned => "Edit the provisioning file.",
            _ => "",
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            DashboardTargetOwnership::ApiManaged => "api-managed",
            DashboardTargetOwnership::FileProvisioned => "file-provisioned",
            DashboardTargetOwnership::GitSyncManaged => "git-sync-managed",
            DashboardTargetOwnership::ManagedUnknown => "managed-unknown",
        }
    }

    pub(crate) fn from_label(label: &str) -> Option<Self> {
        match label.trim() {
            "api-managed" => Some(DashboardTargetOwnership::ApiManaged),
            "file-provisioned" => Some(DashboardTargetOwnership::FileProvisioned),
            "git-sync-managed" => Some(DashboardTargetOwnership::GitSyncManaged),
            "managed-unknown" => Some(DashboardTargetOwnership::ManagedUnknown),
            _ => None,
        }
    }

    pub(crate) fn evidence_note(self) -> String {
        format!("ownership={}", self.label())
    }

    fn blocks_direct_write(self) -> bool {
        matches!(
            self,
            DashboardTargetOwnership::FileProvisioned | DashboardTargetOwnership::GitSyncManaged
        )
    }

    fn warns_direct_write(self) -> bool {
        matches!(self, DashboardTargetOwnership::ManagedUnknown)
    }
}

pub(crate) fn dashboard_target_review_status_label(review: &DashboardTargetReview) -> &'static str {
    review.kind_label()
}

pub(crate) fn dashboard_target_review_ownership_label(
    review: &DashboardTargetReview,
) -> &'static str {
    review.ownership.label()
}

pub(crate) fn dashboard_target_review_is_warning(review: &DashboardTargetReview) -> bool {
    dashboard_target_review_warns_direct_write(review)
}

pub(crate) fn dashboard_target_review_is_blocked(review: &DashboardTargetReview) -> bool {
    dashboard_target_review_blocks_direct_write(review)
}

pub(crate) fn dashboard_target_review_blocks_direct_write(review: &DashboardTargetReview) -> bool {
    review.ownership.blocks_direct_write()
}

pub(crate) fn dashboard_target_review_warns_direct_write(review: &DashboardTargetReview) -> bool {
    review.ownership.warns_direct_write()
}

pub(crate) fn dashboard_target_evidence_blocks_direct_write(evidence: &[String]) -> bool {
    evidence_has_ownership(evidence, DashboardTargetOwnership::FileProvisioned)
        || evidence_has_ownership(evidence, DashboardTargetOwnership::GitSyncManaged)
}

pub(crate) fn dashboard_target_evidence_warns_direct_write(evidence: &[String]) -> bool {
    evidence_has_ownership(evidence, DashboardTargetOwnership::ManagedUnknown)
}

pub(crate) fn dashboard_target_ownership_from_evidence(
    evidence: &[String],
) -> Option<DashboardTargetOwnership> {
    evidence
        .iter()
        .filter_map(|value| value.strip_prefix("ownership="))
        .find_map(DashboardTargetOwnership::from_label)
}

pub(crate) fn dashboard_target_ownership_evidence(
    ownership_label: &str,
    provenance: &[String],
) -> Vec<String> {
    let mut evidence = provenance.to_vec();
    if let Some(ownership) = DashboardTargetOwnership::from_label(ownership_label) {
        let ownership_note = ownership.evidence_note();
        if !evidence.iter().any(|value| value == &ownership_note) {
            evidence.insert(0, ownership_note);
        }
    }
    evidence
}

fn evidence_has_ownership(evidence: &[String], ownership: DashboardTargetOwnership) -> bool {
    evidence.iter().any(|value| {
        dashboard_target_ownership_from_evidence(std::slice::from_ref(value)) == Some(ownership)
    })
}

fn is_non_empty_managed_value(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null) => false,
        Some(Value::String(text)) => !text.trim().is_empty(),
        Some(Value::Array(items)) => items
            .iter()
            .any(|item| is_non_empty_managed_value(Some(item))),
        Some(_) => true,
    }
}

fn value_has_git_sync_signal(value: &Value) -> bool {
    match value {
        Value::String(text) => text_contains_git_sync_signal(text),
        Value::Array(items) => items.iter().any(value_has_git_sync_signal),
        Value::Object(object) => object.iter().any(|(key, value)| {
            text_contains_git_sync_signal(key) || value_has_git_sync_signal(value)
        }),
        _ => false,
    }
}

fn text_contains_git_sync_signal(text: &str) -> bool {
    let normalized = text.trim().to_ascii_lowercase();
    !normalized.is_empty()
        && (normalized.contains("git")
            || normalized.contains("repo")
            || normalized.contains("repository"))
}

fn classify_dashboard_target_ownership(meta: &Map<String, Value>) -> DashboardTargetOwnership {
    let provisioned = meta
        .get("provisioned")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let provisioned_external_id = meta
        .get("provisionedExternalId")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .is_some();
    let has_managed_repository = is_non_empty_managed_value(meta.get("managedRepository"));
    let has_repository = is_non_empty_managed_value(meta.get("repository"));
    let managed_by = meta.get("managedBy");
    let managed_by_is_git_sync = managed_by.map(value_has_git_sync_signal).unwrap_or(false);
    let has_managed_by = is_non_empty_managed_value(managed_by);

    if has_managed_repository || has_repository || managed_by_is_git_sync {
        DashboardTargetOwnership::GitSyncManaged
    } else if provisioned || provisioned_external_id {
        DashboardTargetOwnership::FileProvisioned
    } else if has_managed_by {
        DashboardTargetOwnership::ManagedUnknown
    } else {
        DashboardTargetOwnership::ApiManaged
    }
}

pub(crate) fn build_dashboard_target_review(
    existing_payload: &Value,
) -> Result<DashboardTargetReview> {
    let object = value_as_object(
        existing_payload,
        "Unexpected dashboard payload from Grafana.",
    )?;
    let Some(meta): Option<&Map<String, Value>> = object_field(object, "meta") else {
        return Ok(DashboardTargetReview {
            kind: DashboardTargetReviewKind::Ready,
            ownership: DashboardTargetOwnership::ApiManaged,
            evidence: Vec::new(),
        });
    };

    let mut evidence = Vec::new();
    let ownership = classify_dashboard_target_ownership(meta);
    if ownership != DashboardTargetOwnership::ApiManaged {
        evidence.push(ownership.evidence_note());
    }
    let provisioned = meta
        .get("provisioned")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    if provisioned {
        evidence.push("provisioned=true".to_string());
    }
    if let Some(value) = meta.get("provisionedExternalId").and_then(Value::as_str) {
        let value = value.trim();
        if !value.is_empty() {
            evidence.push("provisionedExternalId=present".to_string());
        }
    }
    for key in ["managedBy", "managedRepository", "repository"] {
        if is_non_empty_managed_value(meta.get(key)) {
            evidence.push(format!("{key}=present"));
        }
    }

    let kind = if ownership.blocks_direct_write() {
        DashboardTargetReviewKind::Blocked
    } else if evidence.is_empty() {
        DashboardTargetReviewKind::Ready
    } else {
        DashboardTargetReviewKind::Warning
    };
    Ok(DashboardTargetReview {
        kind,
        ownership,
        evidence,
    })
}

pub(crate) fn build_dashboard_target_review_reason(review: &DashboardTargetReview) -> String {
    if review.evidence.is_empty() {
        return dashboard_target_review_status_label(review).to_string();
    }
    let mut reason = format!(
        "target={} {}",
        dashboard_target_review_status_label(review),
        review.evidence.join(" ")
    );
    let hint = review.ownership.edit_hint();
    if !hint.is_empty() {
        reason.push_str(". ");
        reason.push_str(hint);
    }
    reason
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn ownership_evidence_excludes_private_metadata() {
        let review = build_dashboard_target_review(&json!({"meta":{
            "provisionedExternalId":"/private/SENSITIVE.json",
            "managedRepository":{"url":"https://SENSITIVE@example.invalid"},
            "managedBy":{"token":"SENSITIVE"},
            "repository":["SENSITIVE"]
        }}))
        .unwrap();
        assert_eq!(review.kind, DashboardTargetReviewKind::Blocked);
        assert!(!build_dashboard_target_review_reason(&review).contains("SENSITIVE"));
    }

    #[test]
    fn target_review_classifies_api_managed_as_ready() {
        let review = build_dashboard_target_review(&json!({
            "dashboard": {"uid": "api"},
            "meta": {"folderUid": "general"}
        }))
        .unwrap();

        assert_eq!(review.kind, DashboardTargetReviewKind::Ready);
        assert_eq!(review.ownership, DashboardTargetOwnership::ApiManaged);
        assert!(review.evidence.is_empty());
    }

    #[test]
    fn target_review_classifies_file_provisioned_as_blocked() {
        let review = build_dashboard_target_review(&json!({
            "dashboard": {"uid": "file"},
            "meta": {
                "provisioned": true,
                "provisionedExternalId": "dashboards/file.json"
            }
        }))
        .unwrap();

        assert_eq!(review.kind, DashboardTargetReviewKind::Blocked);
        assert_eq!(review.ownership, DashboardTargetOwnership::FileProvisioned);
        assert!(dashboard_target_review_blocks_direct_write(&review));
        assert!(review
            .evidence
            .contains(&"ownership=file-provisioned".to_string()));
    }

    #[test]
    fn target_review_classifies_git_sync_repository_as_blocked() {
        let review = build_dashboard_target_review(&json!({
            "dashboard": {"uid": "git"},
            "meta": {
                "managedBy": {"kind": "repo", "id": "grafana-dashboard-repo"},
                "managedRepository": {"name": "platform-dashboards"},
                "repository": "platform-dashboards"
            }
        }))
        .unwrap();

        assert_eq!(review.kind, DashboardTargetReviewKind::Blocked);
        assert_eq!(review.ownership, DashboardTargetOwnership::GitSyncManaged);
        assert!(dashboard_target_review_blocks_direct_write(&review));
        assert!(review
            .evidence
            .contains(&"ownership=git-sync-managed".to_string()));
    }

    #[test]
    fn target_review_classifies_unknown_managed_metadata_as_warning() {
        let review = build_dashboard_target_review(&json!({
            "dashboard": {"uid": "managed"},
            "meta": {"managedBy": {"kind": "plugin", "id": "unknown"}}
        }))
        .unwrap();

        assert_eq!(review.kind, DashboardTargetReviewKind::Warning);
        assert_eq!(review.ownership, DashboardTargetOwnership::ManagedUnknown);
        assert!(dashboard_target_review_warns_direct_write(&review));
        assert!(!dashboard_target_review_blocks_direct_write(&review));
        assert!(review
            .evidence
            .contains(&"ownership=managed-unknown".to_string()));
    }

    #[test]
    fn target_ownership_evidence_uses_typed_labels_and_preserves_provenance() {
        let evidence = dashboard_target_ownership_evidence(
            "git-sync-managed",
            &[
                "managedRepository{name=platform-dashboards}".to_string(),
                "ownership=git-sync-managed".to_string(),
            ],
        );

        assert_eq!(
            dashboard_target_ownership_from_evidence(&evidence),
            Some(DashboardTargetOwnership::GitSyncManaged)
        );
        assert_eq!(
            evidence,
            vec![
                "managedRepository{name=platform-dashboards}".to_string(),
                "ownership=git-sync-managed".to_string()
            ]
        );
        assert!(dashboard_target_evidence_blocks_direct_write(&evidence));
    }

    #[test]
    fn target_ownership_evidence_inserts_known_ownership_once() {
        let evidence = dashboard_target_ownership_evidence(
            "file-provisioned",
            &["provisioned=true".to_string()],
        );

        assert_eq!(
            evidence,
            vec![
                DashboardTargetOwnership::FileProvisioned.evidence_note(),
                "provisioned=true".to_string()
            ]
        );
        assert!(dashboard_target_evidence_blocks_direct_write(&evidence));
    }

    #[test]
    fn target_ownership_evidence_ignores_unknown_labels() {
        let evidence = dashboard_target_ownership_evidence(
            "plugin-owned",
            &["managedBy{kind=plugin}".to_string()],
        );

        assert_eq!(evidence, vec!["managedBy{kind=plugin}".to_string()]);
        assert_eq!(dashboard_target_ownership_from_evidence(&evidence), None);
        assert!(!dashboard_target_evidence_blocks_direct_write(&evidence));
    }

    #[test]
    fn target_ownership_evidence_blocks_on_any_managed_source() {
        for ownership in ["file-provisioned", "git-sync-managed"] {
            let evidence = vec![
                "ownership=api-managed".to_string(),
                format!("ownership={ownership}"),
            ];
            assert!(dashboard_target_evidence_blocks_direct_write(&evidence));
        }
        assert!(dashboard_target_evidence_warns_direct_write(&[
            "ownership=api-managed".to_string(),
            "ownership=managed-unknown".to_string(),
        ]));
    }
}
