use grafana_utils_rust::alert::{
    build_alert_live_project_status_domain, AlertLiveProjectStatusInputs,
};
use serde_json::json;

#[test]
fn build_alert_live_project_status_domain_is_ready_from_live_counts() {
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

    assert_eq!(value["scope"], json!("live"));
    assert_eq!(value["mode"], json!("live-alert-surfaces"));
    assert_eq!(value["primaryCount"], json!(5));
    assert_eq!(value["status"], json!("ready"));
    assert_eq!(value["reasonCode"], json!("ready"));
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
    assert_eq!(value["warnings"], json!([]));
    assert_eq!(
        value["nextActions"],
        json!(["re-run the live alert snapshot after provisioning changes"])
    );
}

#[test]
fn linked_rules_do_not_require_panel_ids() {
    let rules = json!([
        {
            "uid": "cpu-high",
            "annotations": {
                "__dashboardUid__": "dash-uid"
            }
        },
        {
            "uid": "mem-high",
            "annotations": {
                "__dashboardUid__": "dash-uid-2",
                "__panelId__": "8"
            }
        }
    ]);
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

    assert_eq!(value["status"], json!("ready"));
    assert_eq!(value["reasonCode"], json!("ready"));
    assert_eq!(value["warningCount"], json!(0));
    assert_eq!(value["warnings"], json!([]));
    assert_eq!(
        value["nextActions"],
        json!(["re-run the live alert snapshot after provisioning changes"])
    );
}

#[test]
fn standalone_rules_do_not_require_links_even_without_policy_visibility() {
    let rules = json!([
        {"uid": "cpu-high"},
        {"uid": "mem-high"}
    ]);

    let domain = build_alert_live_project_status_domain(AlertLiveProjectStatusInputs {
        rules_document: Some(&rules),
        contact_points_document: None,
        mute_timings_document: None,
        policies_document: None,
        templates_document: None,
    })
    .unwrap();
    let value = serde_json::to_value(domain).unwrap();

    assert_eq!(value["status"], json!("ready"));
    assert_eq!(value["reasonCode"], json!("ready"));
    assert_eq!(value["primaryCount"], json!(2));
    assert_eq!(value["blockers"], json!([]));
    assert_eq!(value["warningCount"], json!(1));
    assert_eq!(value["warnings"][0]["kind"], "missing-alert-policy");
}

#[test]
fn mixed_rules_do_not_require_links_or_optional_features() {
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
    let contact_points = json!([{"uid": "cp-main"}]);
    let policies = json!({"receiver": "grafana-default-email"});

    let domain = build_alert_live_project_status_domain(AlertLiveProjectStatusInputs {
        rules_document: Some(&rules),
        contact_points_document: Some(&contact_points),
        mute_timings_document: None,
        policies_document: Some(&policies),
        templates_document: None,
    })
    .unwrap();
    let value = serde_json::to_value(domain).unwrap();

    assert_eq!(value["status"], json!("ready"));
    assert_eq!(value["reasonCode"], json!("ready"));
    assert_eq!(value["primaryCount"], json!(4));
    assert_eq!(value["warningCount"], json!(0));
    assert_eq!(value["warnings"], json!([]));
    assert_eq!(
        value["nextActions"],
        json!(["re-run the live alert snapshot after provisioning changes"])
    );
}

#[test]
fn unavailable_policy_warns_for_linked_rules() {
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

    assert_eq!(value["status"], json!("ready"));
    assert_eq!(value["reasonCode"], json!("ready"));
    assert_eq!(value["blockerCount"], json!(0));
    assert_eq!(
        value["warnings"],
        json!([
            {
                "kind": "missing-alert-policy",
                "count": 1,
                "source": "live.policyCount",
            }
        ])
    );
    assert_eq!(
        value["nextActions"],
        json!(["notification policy unavailable, verify routing separately"])
    );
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
    let policies = json!({"receiver": "grafana-default-email"});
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

    assert_eq!(value["status"], json!("ready"));
    assert_eq!(value["reasonCode"], json!("ready"));
    assert_eq!(value["warningCount"], json!(1));
    assert_eq!(value["warnings"][0]["kind"], "missing-contact-points");
    assert_eq!(value["warnings"][0]["source"], "live.contactPointCount");
    assert_eq!(value["nextActions"].as_array().unwrap().len(), 1);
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

    assert_eq!(value["status"], json!("partial"));
    assert_eq!(value["reasonCode"], json!("partial-no-data"));
    assert_eq!(value["primaryCount"], json!(0));
    assert_eq!(value["warningCount"], json!(0));
    assert_eq!(
        value["nextActions"],
        json!(["capture at least one live alert resource"])
    );
}
