//! Alert live domain-status producer.
//!
//! Maintainer note:
//! - This module derives one alert-owned domain-status row from live alert
//!   list/read surfaces.
//! - Keep the producer conservative and document-driven; it should only rely on
//!   stable counts from the live API responses that the alert domain already
//!   knows how to read.
//! - Dashboard links, templates and mute timings are optional. Inventory
//!   readiness says nothing about successful notification delivery.
//! - Support-only live surfaces do not make the alert domain ready on their own.

use serde_json::Value;

use crate::project_status::{
    status_finding, ProjectDomainStatus, PROJECT_STATUS_PARTIAL, PROJECT_STATUS_READY,
};
use crate::project_status_model::{StatusProducer, StatusReading, StatusRecordCount};

const ALERT_DOMAIN_ID: &str = "alert";
const ALERT_SCOPE: &str = "live";
const ALERT_MODE: &str = "live-alert-surfaces";
const ALERT_REASON_READY: &str = PROJECT_STATUS_READY;
const ALERT_REASON_PARTIAL_NO_DATA: &str = "partial-no-data";
const ALERT_REASON_LIVE_READ_FAILED: &str = "live-read-failed";

const ALERT_SOURCE_KINDS: &[&str] = &[
    "alert",
    "alert-contact-point",
    "alert-mute-timing",
    "alert-policy",
    "alert-template",
];
const ALERT_SIGNAL_KEYS: &[&str] = &[
    "live.alertRuleCount",
    "live.ruleLinkedCount",
    "live.ruleUnlinkedCount",
    "live.rulePanelMissingCount",
    "live.contactPointCount",
    "live.muteTimingCount",
    "live.policyCount",
    "live.templateCount",
];
const ALERT_PRIMARY_SIGNAL_KEY: &str = "live.alertRuleCount";

fn array_count(document: &Value) -> usize {
    document.as_array().map(Vec::len).unwrap_or(0)
}

fn object_count(document: &Value) -> usize {
    if document.is_object() {
        1
    } else {
        0
    }
}

#[derive(Debug, Clone, Default)]
pub struct AlertLiveProjectStatusInputs<'a> {
    pub rules_document: Option<&'a Value>,
    pub contact_points_document: Option<&'a Value>,
    pub mute_timings_document: Option<&'a Value>,
    pub policies_document: Option<&'a Value>,
    pub templates_document: Option<&'a Value>,
}

pub fn build_alert_live_project_status_domain(
    inputs: AlertLiveProjectStatusInputs<'_>,
) -> Option<ProjectDomainStatus> {
    inputs.project_domain_status()
}

impl<'a> StatusProducer for AlertLiveProjectStatusInputs<'a> {
    fn status_reading(self) -> Option<StatusReading> {
        let rules = self.rules_document.map(array_count).unwrap_or(0);
        let contact_points = self.contact_points_document.map(array_count).unwrap_or(0);
        let mute_timings = self.mute_timings_document.map(array_count).unwrap_or(0);
        let policies = self.policies_document.map(object_count).unwrap_or(0);
        let templates = self.templates_document.map(array_count).unwrap_or(0);

        let source_kinds = [
            self.rules_document.map(|_| ALERT_SOURCE_KINDS[0]),
            self.contact_points_document.map(|_| ALERT_SOURCE_KINDS[1]),
            self.mute_timings_document.map(|_| ALERT_SOURCE_KINDS[2]),
            self.policies_document.map(|_| ALERT_SOURCE_KINDS[3]),
            self.templates_document.map(|_| ALERT_SOURCE_KINDS[4]),
        ]
        .into_iter()
        .flatten()
        .map(|item| item.to_string())
        .collect::<Vec<String>>();

        if source_kinds.is_empty() {
            return None;
        }

        let primary_count = rules + contact_points + mute_timings + policies + templates;
        let mut warnings = Vec::new();
        let mut next_actions = Vec::new();
        let (status, reason_code) = if rules == 0 {
            next_actions.push("capture at least one live alert resource".to_string());
            (PROJECT_STATUS_PARTIAL, ALERT_REASON_PARTIAL_NO_DATA)
        } else {
            if policies == 0 {
                warnings.push(status_finding(
                    "missing-alert-policy",
                    1,
                    "live.policyCount",
                ));
                next_actions
                    .push("notification policy unavailable, verify routing separately".into());
            }
            if self.contact_points_document.is_some() && contact_points == 0 {
                warnings.push(status_finding(
                    "missing-contact-points",
                    1,
                    "live.contactPointCount",
                ));
                next_actions.push(
                    "no contact points visible, check notification delivery if expected".into(),
                );
            }
            if next_actions.is_empty() {
                next_actions
                    .push("re-run the live alert snapshot after provisioning changes".to_string());
            }
            (PROJECT_STATUS_READY, ALERT_REASON_READY)
        };

        Some(StatusReading {
            id: ALERT_DOMAIN_ID.to_string(),
            scope: ALERT_SCOPE.to_string(),
            mode: ALERT_MODE.to_string(),
            status: status.to_string(),
            reason_code: reason_code.to_string(),
            primary_count,
            source_kinds,
            signal_keys: ALERT_SIGNAL_KEYS
                .iter()
                .map(|item| (*item).to_string())
                .collect(),
            blockers: Vec::new(),
            warnings: warnings.into_iter().map(Into::into).collect(),
            next_actions,
            freshness: Default::default(),
        })
    }
}

pub fn build_alert_live_read_failed_domain_status(
    source_kind: &str,
    action: &str,
) -> ProjectDomainStatus {
    StatusReading {
        id: ALERT_DOMAIN_ID.to_string(),
        scope: ALERT_SCOPE.to_string(),
        mode: ALERT_MODE.to_string(),
        status: PROJECT_STATUS_PARTIAL.to_string(),
        reason_code: ALERT_REASON_LIVE_READ_FAILED.to_string(),
        primary_count: 0,
        source_kinds: vec![source_kind.to_string()],
        signal_keys: vec![ALERT_PRIMARY_SIGNAL_KEY.to_string()],
        blockers: vec![StatusRecordCount::new(
            ALERT_REASON_LIVE_READ_FAILED,
            1,
            ALERT_PRIMARY_SIGNAL_KEY,
        )],
        warnings: Vec::new(),
        next_actions: vec![action.to_string()],
        freshness: Default::default(),
    }
    .into_project_domain_status()
}

#[cfg(test)]
mod alert_live_project_status_rust_tests {
    use super::{
        build_alert_live_project_status_domain, build_alert_live_read_failed_domain_status,
        AlertLiveProjectStatusInputs,
    };
    use crate::project_status::{status_finding, PROJECT_STATUS_PARTIAL, PROJECT_STATUS_READY};
    use serde_json::json;

    #[test]
    fn build_alert_live_project_status_domain_returns_none_without_any_surfaces() {
        assert!(
            build_alert_live_project_status_domain(AlertLiveProjectStatusInputs::default())
                .is_none()
        );
    }

    #[test]
    fn build_alert_live_read_failed_domain_status_preserves_alert_contract() {
        let domain = build_alert_live_read_failed_domain_status(
            "alert",
            "restore alert read access, then re-run live status",
        );

        assert_eq!(domain.id, "alert");
        assert_eq!(domain.scope, "live");
        assert_eq!(domain.mode, "live-alert-surfaces");
        assert_eq!(domain.status, PROJECT_STATUS_PARTIAL);
        assert_eq!(domain.reason_code, "live-read-failed");
        assert_eq!(domain.primary_count, 0);
        assert_eq!(domain.blocker_count, 1);
        assert_eq!(domain.warning_count, 0);
        assert_eq!(domain.source_kinds, vec!["alert"]);
        assert_eq!(domain.signal_keys, vec!["live.alertRuleCount"]);
        assert_eq!(
            domain.blockers,
            vec![status_finding("live-read-failed", 1, "live.alertRuleCount")]
        );
        assert_eq!(
            domain.next_actions,
            vec!["restore alert read access, then re-run live status".to_string()]
        );
    }

    #[test]
    fn build_alert_live_project_status_domain_tracks_live_surface_counts() {
        let rules = json!([
            {
                "uid": "cpu-high",
                "annotations": {
                    "__dashboardUid__": "dash-uid",
                    "__panelId__": "7"
                }
            },
            {
                "uid": "mem-high",
                "annotations": {
                    "__dashboardUid__": "dash-uid-2",
                    "__panelId__": "11"
                }
            }
        ]);
        let contact_points = json!([
            {"uid": "cp-main"}
        ]);
        let mute_timings = json!([
            {"name": "off-hours"}
        ]);
        let policies = json!({
            "receiver": "grafana-default-email"
        });
        let templates = json!([
            {"name": "slack.default"},
            {"name": "email.default"},
            {"name": "pagerduty.default"}
        ]);

        let domain = build_alert_live_project_status_domain(AlertLiveProjectStatusInputs {
            rules_document: Some(&rules),
            contact_points_document: Some(&contact_points),
            mute_timings_document: Some(&mute_timings),
            policies_document: Some(&policies),
            templates_document: Some(&templates),
        })
        .unwrap();
        let value = serde_json::to_value(domain).unwrap();

        assert_eq!(value["id"], json!("alert"));
        assert_eq!(value["scope"], json!("live"));
        assert_eq!(value["mode"], json!("live-alert-surfaces"));
        assert_eq!(value["status"], json!(PROJECT_STATUS_READY));
        assert_eq!(value["reasonCode"], json!(PROJECT_STATUS_READY));
        assert_eq!(value["primaryCount"], json!(8));
        assert_eq!(value["blockerCount"], json!(0));
        assert_eq!(value["warningCount"], json!(0));
        assert_eq!(
            value["sourceKinds"],
            json!([
                "alert",
                "alert-contact-point",
                "alert-mute-timing",
                "alert-policy",
                "alert-template"
            ])
        );
        assert_eq!(
            value["signalKeys"],
            json!([
                "live.alertRuleCount",
                "live.ruleLinkedCount",
                "live.ruleUnlinkedCount",
                "live.rulePanelMissingCount",
                "live.contactPointCount",
                "live.muteTimingCount",
                "live.policyCount",
                "live.templateCount",
            ])
        );
        assert_eq!(value["blockers"], json!([]));
        assert_eq!(value["warnings"], json!([]));
        assert_eq!(
            value["nextActions"],
            json!(["re-run the live alert snapshot after provisioning changes"])
        );
    }

    #[test]
    fn standalone_rules_need_no_dashboard_or_panel() {
        let rules = json!([
            {"uid": "cpu-high"},
            {"uid": "mem-high"}
        ]);

        let domain = build_alert_live_project_status_domain(AlertLiveProjectStatusInputs {
            rules_document: Some(&rules),
            contact_points_document: None,
            mute_timings_document: None,
            policies_document: Some(&json!({"receiver":"default"})),
            templates_document: None,
        })
        .unwrap();
        let value = serde_json::to_value(domain).unwrap();

        assert_eq!(value["status"], json!(PROJECT_STATUS_READY));
        assert_eq!(value["primaryCount"], json!(3));
        assert_eq!(value["blockers"], json!([]));
        assert_eq!(value["warnings"], json!([]));
    }

    #[test]
    fn mixed_rule_links_and_optional_features_are_neutral() {
        let rules = json!([
            {
                "uid": "cpu-high",
                "annotations": {
                    "__dashboardUid__": "dash-uid",
                    "__panelId__": "7"
                }
            },
            {"uid": "mem-high"}
        ]);
        let contact_points = json!([
            {"uid": "cp-main"}
        ]);
        let policies = json!({
            "receiver": "grafana-default-email"
        });

        let domain = build_alert_live_project_status_domain(AlertLiveProjectStatusInputs {
            rules_document: Some(&rules),
            contact_points_document: Some(&contact_points),
            mute_timings_document: None,
            policies_document: Some(&policies),
            templates_document: None,
        })
        .unwrap();
        let value = serde_json::to_value(domain).unwrap();

        assert_eq!(value["status"], json!(PROJECT_STATUS_READY));
        assert_eq!(value["reasonCode"], json!(PROJECT_STATUS_READY));
        assert_eq!(value["primaryCount"], json!(4));
        assert_eq!(value["warnings"], json!([]));
        assert_eq!(
            value["nextActions"],
            json!(["re-run the live alert snapshot after provisioning changes"])
        );
    }

    #[test]
    fn unavailable_policy_is_a_warning_without_blocking_inventory() {
        let rules = json!([
            {
                "uid": "cpu-high",
                "annotations": {
                    "__dashboardUid__": "dash-uid",
                    "__panelId__": "7"
                }
            }
        ]);
        let contact_points = json!([{"uid": "cp-main"}]);
        let mute_timings = json!([{"name": "off-hours"}]);
        let templates = json!([{"name": "slack.default"}]);

        let domain = build_alert_live_project_status_domain(AlertLiveProjectStatusInputs {
            rules_document: Some(&rules),
            contact_points_document: Some(&contact_points),
            mute_timings_document: Some(&mute_timings),
            policies_document: None,
            templates_document: Some(&templates),
        })
        .unwrap();
        let value = serde_json::to_value(domain).unwrap();

        assert_eq!(value["status"], json!(PROJECT_STATUS_READY));
        assert_eq!(value["blockerCount"], json!(0));
        assert_eq!(
            value["warnings"],
            json!([status_finding(
                "missing-alert-policy",
                1,
                "live.policyCount"
            )])
        );
        assert!(value["nextActions"][0]
            .as_str()
            .unwrap()
            .contains("routing"));
    }

    #[test]
    fn build_alert_live_project_status_domain_adds_support_surface_warnings_for_linked_rules() {
        let rules = json!([
            {
                "uid": "cpu-high",
                "annotations": {
                    "__dashboardUid__": "dash-uid",
                    "__panelId__": "7"
                }
            }
        ]);
        let contact_points = json!([]);
        let mute_timings = json!([]);
        let policies = json!({
            "receiver": "grafana-default-email"
        });
        let templates = json!([]);

        let domain = build_alert_live_project_status_domain(AlertLiveProjectStatusInputs {
            rules_document: Some(&rules),
            contact_points_document: Some(&contact_points),
            mute_timings_document: Some(&mute_timings),
            policies_document: Some(&policies),
            templates_document: Some(&templates),
        })
        .unwrap();
        let value = serde_json::to_value(domain).unwrap();

        assert_eq!(value["status"], json!(PROJECT_STATUS_READY));
        assert_eq!(
            value["warnings"],
            json!([status_finding(
                "missing-contact-points",
                1,
                "live.contactPointCount"
            )])
        );
    }

    #[test]
    fn build_alert_live_project_status_domain_is_partial_without_live_data() {
        let rules = json!([]);
        let contact_points = json!([]);
        let mute_timings = json!([]);
        let templates = json!([]);

        let domain = build_alert_live_project_status_domain(AlertLiveProjectStatusInputs {
            rules_document: Some(&rules),
            contact_points_document: Some(&contact_points),
            mute_timings_document: Some(&mute_timings),
            policies_document: None,
            templates_document: Some(&templates),
        })
        .unwrap();
        let value = serde_json::to_value(domain).unwrap();

        assert_eq!(value["status"], json!(PROJECT_STATUS_PARTIAL));
        assert_eq!(value["reasonCode"], json!("partial-no-data"));
        assert_eq!(value["primaryCount"], json!(0));
        assert_eq!(
            value["nextActions"],
            json!(["capture at least one live alert resource"])
        );
    }

    #[test]
    fn build_alert_live_project_status_domain_is_partial_when_only_support_surfaces_exist() {
        let rules = json!([]);
        let contact_points = json!([{"uid": "cp-main"}]);
        let mute_timings = json!([{"name": "off-hours"}]);
        let policies = json!({"receiver": "grafana-default-email"});
        let templates = json!([{"name": "slack.default"}]);

        let domain = build_alert_live_project_status_domain(AlertLiveProjectStatusInputs {
            rules_document: Some(&rules),
            contact_points_document: Some(&contact_points),
            mute_timings_document: Some(&mute_timings),
            policies_document: Some(&policies),
            templates_document: Some(&templates),
        })
        .unwrap();
        let value = serde_json::to_value(domain).unwrap();

        assert_eq!(value["status"], json!(PROJECT_STATUS_PARTIAL));
        assert_eq!(value["reasonCode"], json!("partial-no-data"));
        assert_eq!(value["primaryCount"], json!(4));
        assert_eq!(
            value["nextActions"],
            json!(["capture at least one live alert resource"])
        );
    }
}
