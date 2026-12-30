//! Sync live-oriented test suite.
//! Covers live flag parsing and request-backed fetch/apply helpers.
use super::live::{
    execute_live_apply_with_request, fetch_live_availability_with_request,
    fetch_live_resource_specs_with_request, load_apply_intent_operations, merge_availability,
};
use super::{build_sync_apply_intent_document, SyncAdvancedCommand, SyncCliArgs, SyncGroupCommand};
use clap::Parser;
use reqwest::Method;
use serde_json::json;
use std::path::Path;

fn load_apply_operations(items: Vec<serde_json::Value>) -> Vec<super::live::SyncApplyOperation> {
    load_apply_intent_operations(&json!({ "operations": items })).unwrap()
}

#[test]
fn workspace_guard_checks_entire_batch_before_requests() {
    for invalid in [
        json!({"kind":"folder","identity":"f","action":"would-delete"}),
        json!({"kind":"alert-policy","identity":"root","action":"would-delete"}),
        json!({"kind":"dashboard","identity":"b","action":"would-update","ownership":"git-sync-managed"}),
        json!({"kind":"alert","identity":"x","action":"would-update","desired":{"condition":"A"}}),
        json!({"kind":"alert","identity":"x","action":"would-update","desired":{
            "uid":"y","title":"T","folderUID":"f","ruleGroup":"G","condition":"A","data":[]}}),
        json!({"kind":"alert-template","identity":"x","action":"would-update","desired":{"name":"y","template":"hi"}}),
        json!({"kind":"alert-mute-timing","identity":"x","action":"would-update","desired":{"name":"y","time_intervals":[]}}),
        json!({"kind":"alert-contact-point","identity":"x","action":"would-update","desired":{"uid":"y","type":"email","name":"t","settings":{}}}),
    ] {
        let operations = load_apply_operations(vec![
            json!({"kind":"dashboard","identity":"a","action":"would-create","desired":{"title":"A"}}),
            invalid.clone(),
        ]);
        let mut calls = 0;
        let result = execute_live_apply_with_request(
            |_, _, _, _| {
                calls += 1;
                Ok(None)
            },
            &operations,
            false,
            false,
        );
        assert_eq!(calls, 0, "{invalid}");
        assert!(result.is_err(), "{invalid}");
    }
}

#[test]
fn load_apply_intent_operations_requires_operations_array() {
    let error = load_apply_intent_operations(&json!({
        "kind": "grafana-utils-sync-apply-intent"
    }))
    .unwrap_err()
    .to_string();

    assert!(error.contains("missing operations"));
}

#[test]
fn load_apply_intent_operations_rejects_wrong_kind() {
    let error = load_apply_intent_operations(&json!({
        "kind": "wrong-kind",
        "operations": []
    }))
    .unwrap_err()
    .to_string();

    assert!(error.contains("kind is not supported"));
}

#[test]
fn parse_sync_cli_supports_plan_fetch_live_mode() {
    let args = SyncCliArgs::parse_from([
        "grafana-util",
        "ci",
        "plan",
        "--desired-file",
        "./desired.json",
        "--fetch-live",
        "--org-id",
        "7",
        "--page-size",
        "250",
        "--token",
        "test-token",
    ]);

    match args.command {
        SyncGroupCommand::Advanced(inner) => match inner.command {
            SyncAdvancedCommand::Plan(inner) => {
                assert_eq!(inner.desired_file, Path::new("./desired.json"));
                assert_eq!(inner.live_file, None);
                assert!(inner.fetch_live);
                assert_eq!(inner.org_id, Some(7));
                assert_eq!(inner.page_size, 250);
            }
            _ => panic!("expected plan"),
        },
        _ => panic!("expected plan"),
    }
}

#[test]
fn parse_sync_cli_supports_apply_execute_live_flags() {
    let args = SyncCliArgs::parse_from([
        "grafana-util",
        "apply",
        "--plan-file",
        "./plan.json",
        "--approve",
        "--execute-live",
        "--allow-folder-delete",
        "--allow-policy-reset",
        "--org-id",
        "9",
        "--token",
        "test-token",
    ]);

    match args.command {
        SyncGroupCommand::Apply(inner) => {
            assert!(inner.execute_live);
            assert!(inner.allow_folder_delete);
            assert!(inner.allow_policy_reset);
            assert_eq!(inner.org_id, Some(9));
        }
        _ => panic!("expected apply"),
    }
}

#[test]
fn parse_sync_cli_supports_input_test_fetch_live_mode() {
    let args = SyncCliArgs::parse_from([
        "grafana-util",
        "ci",
        "input-test",
        "--desired-file",
        "./desired.json",
        "--fetch-live",
        "--org-id",
        "3",
        "--token",
        "test-token",
    ]);

    match args.command {
        SyncGroupCommand::Advanced(inner) => match inner.command {
            SyncAdvancedCommand::Preflight(inner) => {
                assert!(inner.fetch_live);
                assert_eq!(inner.org_id, Some(3));
            }
            _ => panic!("expected input-test"),
        },
        _ => panic!("expected workspace ci"),
    }
}

#[test]
fn parse_sync_cli_supports_package_test_fetch_live_mode() {
    let args = SyncCliArgs::parse_from([
        "grafana-util",
        "ci",
        "package-test",
        "--source-bundle",
        "./bundle.json",
        "--target-inventory",
        "./target.json",
        "--fetch-live",
        "--org-id",
        "5",
        "--token",
        "test-token",
    ]);

    match args.command {
        SyncGroupCommand::Advanced(inner) => match inner.command {
            SyncAdvancedCommand::BundlePreflight(inner) => {
                assert!(inner.fetch_live);
                assert_eq!(inner.org_id, Some(5));
            }
            _ => panic!("expected package-test"),
        },
        _ => panic!("expected workspace ci"),
    }
}

#[test]
fn fetch_live_resource_specs_with_request_collects_alerts_and_alerting_resources() {
    let mut calls = Vec::new();
    let specs = fetch_live_resource_specs_with_request(
        |method, path, params, payload| {
            calls.push((
                method.clone(),
                path.to_string(),
                params.to_vec(),
                payload.cloned(),
            ));
            match (method.clone(), path) {
                (Method::GET, "/api/folders") => Ok(Some(json!([
                    {"uid": "ops", "title": "Operations"}
                ]))),
                (Method::GET, "/api/search") => {
                    let page = params
                        .iter()
                        .find(|(key, _)| key == "page")
                        .map(|(_, value)| value.as_str())
                        .unwrap_or("1");
                    if page == "1" {
                        Ok(Some(json!([
                            {"uid": "cpu-main", "title": "CPU Main"}
                        ])))
                    } else {
                        Ok(Some(json!([])))
                    }
                }
                (Method::GET, "/api/dashboards/uid/cpu-main") => Ok(Some(json!({
                    "dashboard": {"uid": "cpu-main", "title": "CPU Main", "panels": []}
                }))),
                (Method::GET, "/api/datasources") => Ok(Some(json!([
                    {"uid": "prom-main", "name": "Prometheus Main", "type": "prometheus", "access": "proxy", "url": "http://prometheus:9090"}
                ]))),
                (Method::GET, "/api/v1/provisioning/alert-rules") => Ok(Some(json!([
                    {
                        "uid": "cpu-high",
                        "title": "CPU High",
                        "folderUID": "general",
                        "ruleGroup": "CPU Alerts",
                        "condition": "A",
                        "data": [{"refId": "A"}]
                    }
                ]))),
                (Method::GET, "/api/v1/provisioning/contact-points") => Ok(Some(json!([
                    {
                        "uid": "cp-main",
                        "name": "PagerDuty Primary",
                        "type": "webhook",
                        "settings": {"url": "http://127.0.0.1/notify"}
                    }
                ]))),
                (Method::GET, "/api/v1/provisioning/mute-timings") => Ok(Some(json!([
                    {
                        "name": "Off Hours",
                        "time_intervals": [{"times": [{"start_time": "00:00", "end_time": "06:00"}]}]
                    }
                ]))),
                (Method::GET, "/api/v1/provisioning/policies") => Ok(Some(json!({
                    "receiver": "grafana-default-email"
                }))),
                (Method::GET, "/api/v1/provisioning/templates") => Ok(Some(json!([
                    {"name": "slack.default"}
                ]))),
                (Method::GET, "/api/v1/provisioning/templates/slack.default") => Ok(Some(json!({
                    "name": "slack.default",
                    "template": "{{ define \"slack.default\" }}ok{{ end }}"
                }))),
                _ => Err(crate::common::message(format!("unexpected {method} {path}"))),
            }
        },
        500,
    )
    .unwrap();

    assert!(specs.iter().any(|item| item["kind"] == "folder"));
    assert!(specs.iter().any(|item| item["kind"] == "dashboard"));
    assert!(specs.iter().any(|item| item["kind"] == "datasource"));
    assert!(specs.iter().any(|item| item["kind"] == "alert"));
    assert!(specs.iter().any(|item| {
        item["kind"] == "alert"
            && item["uid"] == "cpu-high"
            && item["managedFields"].as_array().is_some_and(|fields| {
                [
                    "condition",
                    "data",
                    "folderUID",
                    "ruleGroup",
                    "title",
                    "uid",
                ]
                .iter()
                .all(|field| fields.iter().any(|value| value == field))
            })
    }));
    assert!(specs
        .iter()
        .any(|item| item["kind"] == "alert-contact-point" && item["uid"] == "cp-main"));
    assert!(specs
        .iter()
        .any(|item| item["kind"] == "alert-mute-timing" && item["name"] == "Off Hours"));
    assert!(specs
        .iter()
        .any(|item| item["kind"] == "alert-policy" && item["title"] == "grafana-default-email"));
    assert!(specs
        .iter()
        .any(|item| item["kind"] == "alert-template" && item["name"] == "slack.default"));
    assert!(calls
        .iter()
        .any(|(_, path, _, _)| path == "/api/v1/provisioning/alert-rules"));
    assert!(calls
        .iter()
        .any(|(_, path, _, _)| path == "/api/v1/provisioning/contact-points"));
    assert!(calls
        .iter()
        .any(|(_, path, _, _)| path == "/api/v1/provisioning/templates/slack.default"));
}

#[test]
fn fetch_live_resource_specs_with_request_ignores_null_template_list() {
    let specs = fetch_live_resource_specs_with_request(
        |method, path, params, _| match (method.clone(), path) {
            (Method::GET, "/api/folders") => Ok(Some(json!([]))),
            (Method::GET, "/api/search") => {
                let page = params
                    .iter()
                    .find(|(key, _)| key == "page")
                    .map(|(_, value)| value.as_str())
                    .unwrap_or("1");
                let _ = page;
                Ok(Some(json!([])))
            }
            (Method::GET, "/api/datasources") => Ok(Some(json!([]))),
            (Method::GET, "/api/v1/provisioning/alert-rules") => Ok(Some(json!([]))),
            (Method::GET, "/api/v1/provisioning/contact-points") => Ok(Some(json!([]))),
            (Method::GET, "/api/v1/provisioning/mute-timings") => Ok(Some(json!([]))),
            (Method::GET, "/api/v1/provisioning/policies") => Ok(Some(json!({}))),
            (Method::GET, "/api/v1/provisioning/templates") => Ok(Some(serde_json::Value::Null)),
            _ => Err(crate::common::message(format!(
                "unexpected {method} {path}"
            ))),
        },
        500,
    )
    .unwrap();

    assert!(!specs.iter().any(|item| item["kind"] == "alert-template"));
}

#[test]
fn fetch_live_availability_with_request_collects_contact_points_and_plugins() {
    let availability =
        fetch_live_availability_with_request(|method, path, _, _| match (method, path) {
            (Method::GET, "/api/datasources") => Ok(Some(json!([
                {"uid": "prom-main", "name": "Prometheus Main"}
            ]))),
            (Method::GET, "/api/plugins") => Ok(Some(json!([
                {"id": "prometheus"}
            ]))),
            (Method::GET, "/api/v1/provisioning/contact-points") => Ok(Some(json!([
                {"uid": "cp-1", "name": "pagerduty-primary"}
            ]))),
            _ => Err(crate::common::message("unexpected request")),
        })
        .unwrap();

    assert_eq!(availability["datasourceUids"], json!(["prom-main"]));
    assert_eq!(availability["pluginIds"], json!(["prometheus"]));
    assert_eq!(
        availability["contactPoints"],
        json!(["pagerduty-primary", "cp-1"])
    );
}

#[test]
fn merge_availability_deduplicates_arrays_and_overwrites_scalar_fields() {
    let merged = merge_availability(
        Some(json!({
            "datasourceUids": ["prom-main"],
            "pluginIds": ["prometheus"],
            "source": "staged"
        })),
        &json!({
            "datasourceUids": ["prom-main", "loki-main"],
            "pluginIds": ["loki"],
            "source": "live"
        }),
    )
    .unwrap();

    assert_eq!(merged["datasourceUids"], json!(["prom-main", "loki-main"]));
    assert_eq!(merged["pluginIds"], json!(["prometheus", "loki"]));
    assert_eq!(merged["source"], json!("live"));
}

#[test]
fn execute_live_apply_with_request_supports_alert_create() {
    let mut calls = Vec::new();
    let operations = load_apply_operations(vec![json!({
        "kind": "alert",
        "identity": "cpu-high",
        "action": "would-create",
        "desired": {
            "uid": "cpu-high",
            "title": "CPU High",
            "folderUID": "general",
            "ruleGroup": "CPU Alerts",
            "condition": "A",
            "data": [{"refId": "A"}]
        }
    })]);
    let result = execute_live_apply_with_request(
        |method, path, _, payload| {
            calls.push((method.clone(), path.to_string(), payload.cloned()));
            match (method, path) {
                (Method::POST, "/api/v1/provisioning/alert-rules") => {
                    Ok(Some(json!({"uid": "cpu-high", "status": "created"})))
                }
                _ => Err(crate::common::message("unexpected request")),
            }
        },
        &operations,
        false,
        false,
    )
    .unwrap();

    assert_eq!(result["mode"], json!("live-apply"));
    assert_eq!(result["appliedCount"], json!(1));
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].0, Method::POST);
    assert_eq!(calls[0].1, "/api/v1/provisioning/alert-rules");
}

#[test]
fn execute_live_apply_with_request_supports_folder_create_update_delete_guards() {
    let operations = load_apply_operations(vec![json!({
        "kind": "folder",
        "identity": "platform",
        "action": "would-delete"
    })]);
    let blocked = execute_live_apply_with_request(
        |_, _, _, _| {
            Err(crate::common::message(
                "request handler should not be called",
            ))
        },
        &operations,
        false,
        false,
    )
    .unwrap_err()
    .to_string();
    assert!(blocked.contains("--allow-folder-delete"));

    let mut calls = Vec::new();
    let operations = load_apply_operations(vec![
        json!({
            "kind": "folder",
            "identity": "platform",
            "action": "would-create",
            "desired": {"title": "Platform", "parentUid": "root"}
        }),
        json!({
            "kind": "folder",
            "identity": "platform",
            "action": "would-update",
            "desired": {"title": "Platform Renamed"}
        }),
        json!({
            "kind": "folder",
            "identity": "platform",
            "action": "would-delete"
        }),
    ]);

    let result = execute_live_apply_with_request(
        |method, path, params, payload| {
            calls.push((
                method.clone(),
                path.to_string(),
                params.to_vec(),
                payload.cloned(),
            ));
            match (method, path) {
                (Method::POST, "/api/folders") => Ok(Some(json!({"uid": "platform"}))),
                (Method::PUT, "/api/folders/platform") => Ok(Some(json!({"uid": "platform"}))),
                (Method::DELETE, "/api/folders/platform") => Ok(None),
                _ => Err(crate::common::message("unexpected request")),
            }
        },
        &operations,
        true,
        false,
    )
    .unwrap();

    assert_eq!(result["appliedCount"], json!(3));
    assert_eq!(calls[0].0, Method::POST);
    assert_eq!(calls[0].1, "/api/folders");
    assert_eq!(
        calls[0].3.as_ref().and_then(|value| value.get("title")),
        Some(&json!("Platform"))
    );
    assert_eq!(
        calls[0].3.as_ref().and_then(|value| value.get("parentUid")),
        Some(&json!("root"))
    );
    assert_eq!(calls[1].0, Method::PUT);
    assert_eq!(calls[1].1, "/api/folders/platform");
    assert_eq!(calls[2].0, Method::DELETE);
    assert_eq!(calls[2].1, "/api/folders/platform");
    assert!(calls[2]
        .2
        .iter()
        .any(|(key, value)| key == "forceDeleteRules" && value == "false"));
}

#[test]
fn execute_live_apply_with_request_supports_dashboard_upsert_and_delete() {
    let mut calls = Vec::new();
    let operations = load_apply_operations(vec![
        json!({
            "kind": "dashboard",
            "identity": "cpu-main",
            "action": "would-create",
            "desired": {
                "id": 42,
                "title": "CPU Main",
                "folderUid": "platform",
                "panels": []
            }
        }),
        json!({
            "kind": "dashboard",
            "identity": "cpu-main",
            "action": "would-update",
            "desired": {
                "title": "CPU Main Updated",
                "folderUID": "platform",
                "panels": []
            }
        }),
        json!({
            "kind": "dashboard",
            "identity": "cpu-main",
            "action": "would-delete"
        }),
    ]);

    let result = execute_live_apply_with_request(
        |method, path, _, payload| {
            calls.push((method.clone(), path.to_string(), payload.cloned()));
            match (method, path) {
                (Method::POST, "/api/dashboards/db") => Ok(Some(json!({"status": "success"}))),
                (Method::DELETE, "/api/dashboards/uid/cpu-main") => Ok(None),
                _ => Err(crate::common::message("unexpected request")),
            }
        },
        &operations,
        false,
        false,
    )
    .unwrap();

    assert_eq!(result["appliedCount"], json!(3));
    assert_eq!(calls[0].0, Method::POST);
    assert_eq!(calls[0].1, "/api/dashboards/db");
    let create_payload = calls[0].2.as_ref().unwrap();
    assert_eq!(create_payload["overwrite"], json!(false));
    assert_eq!(create_payload["folderUid"], json!("platform"));
    assert_eq!(create_payload["dashboard"]["uid"], json!("cpu-main"));
    assert!(create_payload["dashboard"].get("id").is_none());

    let update_payload = calls[1].2.as_ref().unwrap();
    assert_eq!(update_payload["overwrite"], json!(true));
    assert_eq!(update_payload["folderUid"], json!("platform"));
    assert_eq!(update_payload["dashboard"]["uid"], json!("cpu-main"));
    assert_eq!(calls[2].0, Method::DELETE);
    assert_eq!(calls[2].1, "/api/dashboards/uid/cpu-main");
}

#[test]
fn execute_live_apply_with_request_rejects_owned_dashboard_before_transport() {
    let blocked_operations = vec![
        json!({
            "kind": "dashboard",
            "identity": "file-create",
            "action": "would-create",
            "ownership": "file-provisioned",
            "desired": {"title": "File Provisioned"}
        }),
        json!({
            "kind": "dashboard",
            "identity": "git-update",
            "action": "would-update",
            "provenance": ["ownership=git-sync-managed"],
            "desired": {"title": "Git Sync Managed"}
        }),
        json!({
            "kind": "dashboard",
            "identity": "file-delete",
            "action": "would-delete",
            "provenance": ["ownership=file-provisioned"]
        }),
    ];

    for raw_operation in blocked_operations {
        let operations = load_apply_operations(vec![raw_operation]);
        let mut calls = Vec::new();
        let error = execute_live_apply_with_request(
            |method, path, _, payload| {
                calls.push((method.clone(), path.to_string(), payload.cloned()));
                Err(crate::common::message(
                    "request handler should not be called",
                ))
            },
            &operations,
            false,
            false,
        )
        .expect_err("owned dashboard should be rejected before transport")
        .to_string();

        assert!(error.contains("Refusing live dashboard write"));
        assert!(calls.is_empty());
    }
}

#[test]
fn execute_live_apply_with_request_blocks_git_sync_dashboard_from_apply_intent_handoff() {
    let plan = json!({
        "kind": "grafana-utils-sync-plan",
        "reviewRequired": true,
        "reviewed": true,
        "allowPrune": false,
        "summary": {
            "would_create": 0,
            "would_update": 1,
            "would_delete": 0,
            "noop": 0,
            "unmanaged": 0,
            "alert_candidate": 0,
            "alert_plan_only": 0,
            "alert_blocked": 0
        },
        "alertAssessment": {
            "summary": {
                "candidateCount": 0,
                "planOnlyCount": 0,
                "blockedCount": 0
            }
        },
        "operations": [
            {
                "kind": "dashboard",
                "identity": "git-main",
                "action": "would-update",
                "ownership": "git-sync-managed",
                "provenance": [
                    "ownership=git-sync-managed",
                    "source=dashboard-export(git-sync)"
                ],
                "desired": {"title": "Git Sync Managed"}
            }
        ]
    });
    let intent = build_sync_apply_intent_document(&plan, true).unwrap();
    let operations = load_apply_intent_operations(&intent).unwrap();
    let mut calls = Vec::new();

    let error = execute_live_apply_with_request(
        |method, path, _, payload| {
            calls.push((method.clone(), path.to_string(), payload.cloned()));
            Err(crate::common::message(
                "request handler should not be called",
            ))
        },
        &operations,
        false,
        false,
    )
    .expect_err("git-sync dashboard should stay blocked in live apply")
    .to_string();

    assert!(error.contains("Refusing live dashboard write"));
    assert!(error.contains("git-sync-managed"));
    assert!(calls.is_empty());
}

#[test]
fn execute_live_apply_with_request_allows_api_managed_and_managed_unknown_dashboard_ownership() {
    let operations = load_apply_operations(vec![
        json!({
            "kind": "dashboard",
            "identity": "api-main",
            "action": "would-create",
            "ownership": "api-managed",
            "provenance": ["ownership=api-managed"],
            "desired": {"title": "API Managed"}
        }),
        json!({
            "kind": "dashboard",
            "identity": "unknown-main",
            "action": "would-update",
            "ownership": "managed-unknown",
            "provenance": ["ownership=managed-unknown"],
            "desired": {"title": "Managed Unknown"}
        }),
    ]);
    let mut calls = Vec::new();

    let result = execute_live_apply_with_request(
        |method, path, _, payload| {
            calls.push((method.clone(), path.to_string(), payload.cloned()));
            match (method, path) {
                (Method::POST, "/api/dashboards/db") => Ok(Some(json!({"status": "success"}))),
                _ => Err(crate::common::message("unexpected request")),
            }
        },
        &operations,
        false,
        false,
    )
    .unwrap();

    assert_eq!(result["appliedCount"], json!(2));
    assert_eq!(calls.len(), 2);
    assert_eq!(calls[0].0, Method::POST);
    assert_eq!(calls[0].1, "/api/dashboards/db");
    assert_eq!(calls[1].0, Method::POST);
    assert_eq!(calls[1].1, "/api/dashboards/db");
}

#[test]
fn execute_live_apply_with_request_propagates_datasource_uid_update_error_without_id_fallback() {
    let mut calls = Vec::new();
    let operations = load_apply_operations(vec![json!({
        "kind": "datasource",
        "identity": "prom-main",
        "action": "would-update",
        "desired": {
            "type": "prometheus",
            "url": "http://prometheus:9090"
        }
    })]);

    let result = execute_live_apply_with_request(
        |method, path, _, payload| {
            calls.push((method.clone(), path.to_string(), payload.cloned()));
            match (method, path) {
                (Method::GET, "/api/datasources") => Ok(Some(json!([
                    {"id": 7, "uid": "prom-main", "name": "Prometheus Main"}
                ]))),
                (Method::PUT, "/api/datasources/uid/prom-main") => {
                    Err(crate::common::api_response(
                        404,
                        "http://grafana.local/api/datasources/uid/prom-main",
                        "not found",
                    ))
                }
                _ => Err(crate::common::message("unexpected request")),
            }
        },
        &operations,
        false,
        false,
    )
    .expect_err("UID update failure must propagate");

    assert_eq!(result.status_code(), Some(404));
    assert!(calls.iter().any(|(method, path, payload)| {
        *method == Method::PUT
            && path == "/api/datasources/uid/prom-main"
            && payload
                .as_ref()
                .and_then(|value| value.get("uid"))
                .is_some_and(|value| value == "prom-main")
            && payload
                .as_ref()
                .and_then(|value| value.get("name"))
                .is_some_and(|value| value == "prom-main")
    }));
    assert_eq!(calls.len(), 2);
    assert!(!calls
        .iter()
        .any(|(_, path, _)| path == "/api/datasources/7"));
}

#[test]
fn workspace_contact_secret_guard_precedes_all_writes() {
    for (action, settings) in [
        ("would-create", json!({"password":"[REDACTED]"})),
        ("would-update", json!({"url":"https://example.invalid"})),
    ] {
        let ops = load_apply_operations(vec![
            json!({"kind":"dashboard","identity":"a","action":"would-create","desired":{"title":"A"}}),
            json!({"kind":"alert-contact-point","identity":"cp","action":action,
                "desired":{"name":"test","type":"webhook","settings":settings}}),
        ]);
        let err = execute_live_apply_with_request(
            |method, _, _, _| {
                assert_eq!(method, Method::GET);
                Ok(Some(
                    json!([{"uid":"cp","type":"webhook","settings":{"password":"[REDACTED]"}}]),
                ))
            },
            &ops,
            false,
            false,
        )
        .unwrap_err();
        assert!(err.to_string().contains("secret"));
    }
}

#[test]
fn execute_live_apply_with_request_supports_non_rule_alert_resources() {
    let mut calls = Vec::new();
    let operations = load_apply_operations(vec![
        json!({
            "kind": "alert-contact-point",
            "identity": "cp-main",
            "action": "would-update",
            "desired": {
                "uid": "cp-main",
                "name": "PagerDuty Primary",
                "type": "webhook",
                "settings": {"url": "http://127.0.0.1/notify"}
            }
        }),
        json!({
            "kind": "alert-mute-timing",
            "identity": "Off Hours",
            "action": "would-update",
            "desired": {
                "name": "Off Hours",
                "time_intervals": [{"times": [{"start_time": "00:00", "end_time": "06:00"}]}]
            }
        }),
        json!({
            "kind": "alert-policy",
            "identity": "grafana-default-email",
            "action": "would-update",
            "desired": {
                "receiver": "grafana-default-email"
            }
        }),
        json!({
            "kind": "alert-template",
            "identity": "slack.default",
            "action": "would-update",
            "desired": {
                "name": "slack.default",
                "template": "{{ define \"slack.default\" }}ok{{ end }}"
            }
        }),
    ]);
    let result = execute_live_apply_with_request(
        |method, path, _, payload| {
            calls.push((method.clone(), path.to_string(), payload.cloned()));
            match (method, path) {
                (Method::GET, "/api/v1/provisioning/contact-points") => Ok(Some(
                    json!([{"uid":"cp-main","type":"webhook","settings":{}}]),
                )),
                (Method::PUT, "/api/v1/provisioning/contact-points/cp-main") => {
                    Ok(Some(json!({"uid": "cp-main", "status": "updated"})))
                }
                (Method::PUT, "/api/v1/provisioning/mute-timings/Off%20Hours") => {
                    Ok(Some(json!({"name": "Off Hours", "status": "updated"})))
                }
                (Method::PUT, "/api/v1/provisioning/policies") => Ok(Some(
                    json!({"receiver": "grafana-default-email", "status": "updated"}),
                )),
                (Method::PUT, "/api/v1/provisioning/templates/slack.default") => {
                    Ok(Some(json!({"name": "slack.default", "status": "updated"})))
                }
                _ => Err(crate::common::message("unexpected request")),
            }
        },
        &operations,
        false,
        false,
    )
    .unwrap();

    assert_eq!(result["mode"], json!("live-apply"));
    assert_eq!(result["appliedCount"], json!(4));
    assert!(calls.iter().any(|(method, path, _)| *method == Method::PUT
        && path == "/api/v1/provisioning/contact-points/cp-main"));
    assert!(calls.iter().any(|(method, path, _)| *method == Method::PUT
        && path == "/api/v1/provisioning/mute-timings/Off%20Hours"));
    assert!(
        calls
            .iter()
            .any(|(method, path, _)| *method == Method::PUT
                && path == "/api/v1/provisioning/policies")
    );
    assert!(calls
        .iter()
        .any(|(method, path, payload)| *method == Method::PUT
            && path == "/api/v1/provisioning/templates/slack.default"
            && payload
                .as_ref()
                .and_then(|value| value.get("name"))
                .is_none()));
}

#[test]
fn execute_live_apply_with_request_supports_non_rule_alert_deletes() {
    let mut calls = Vec::new();
    let operations = load_apply_operations(vec![
        json!({
            "kind": "alert-contact-point",
            "identity": "cp-main",
            "action": "would-delete"
        }),
        json!({
            "kind": "alert-mute-timing",
            "identity": "Off Hours",
            "action": "would-delete"
        }),
        json!({
            "kind": "alert-template",
            "identity": "slack.default",
            "action": "would-delete"
        }),
    ]);
    let result = execute_live_apply_with_request(
        |method, path, params, _| {
            calls.push((method.clone(), path.to_string(), params.to_vec()));
            match (method, path) {
                (Method::DELETE, "/api/v1/provisioning/contact-points/cp-main") => Ok(None),
                (Method::DELETE, "/api/v1/provisioning/mute-timings/Off%20Hours") => Ok(None),
                (Method::DELETE, "/api/v1/provisioning/templates/slack.default") => Ok(None),
                _ => Err(crate::common::message("unexpected request")),
            }
        },
        &operations,
        false,
        false,
    )
    .unwrap();

    assert_eq!(result["appliedCount"], json!(3));
    assert!(calls
        .iter()
        .any(|(method, path, _)| *method == Method::DELETE
            && path == "/api/v1/provisioning/contact-points/cp-main"));
    assert!(calls
        .iter()
        .any(|(method, path, params)| *method == Method::DELETE
            && path == "/api/v1/provisioning/mute-timings/Off%20Hours"
            && params
                .iter()
                .any(|(key, value)| key == "version" && value.is_empty())));
    assert!(calls
        .iter()
        .any(|(method, path, params)| *method == Method::DELETE
            && path == "/api/v1/provisioning/templates/slack.default"
            && params
                .iter()
                .any(|(key, value)| key == "version" && value.is_empty())));
}

#[test]
fn execute_live_apply_with_request_rejects_alert_policy_delete_without_reset_flag() {
    let operations = load_apply_operations(vec![json!({
        "kind": "alert-policy",
        "identity": "grafana-default-email",
        "action": "would-delete"
    })]);
    let result = execute_live_apply_with_request(
        |_, _, _, _| {
            Err(crate::common::message(
                "request handler should not be called",
            ))
        },
        &operations,
        false,
        false,
    );

    assert!(result.is_err());
    assert!(result
        .err()
        .unwrap()
        .to_string()
        .contains("--allow-policy-reset"));
}

#[test]
fn execute_live_apply_with_request_supports_alert_policy_reset_when_allowed() {
    let mut calls = Vec::new();
    let operations = load_apply_operations(vec![json!({
        "kind": "alert-policy",
        "identity": "grafana-default-email",
        "action": "would-delete"
    })]);
    let result = execute_live_apply_with_request(
        |method, path, params, _| {
            calls.push((method.clone(), path.to_string(), params.to_vec()));
            match (method, path) {
                (Method::DELETE, "/api/v1/provisioning/policies") => Ok(None),
                _ => Err(crate::common::message("unexpected request")),
            }
        },
        &operations,
        false,
        true,
    )
    .unwrap();

    assert_eq!(result["appliedCount"], json!(1));
    assert!(calls
        .iter()
        .any(|(method, path, _)| *method == Method::DELETE
            && path == "/api/v1/provisioning/policies"));
}
