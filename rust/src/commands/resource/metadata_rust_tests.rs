use super::tests::{build_test_api, http_response, spawn_sequence_server};
use super::*;
use serde_json::json;

#[test]
fn repository_sync_only_exposes_safe_status() {
    use clap::ValueEnum;
    let kind = ResourceKind::from_str("repositories", false).unwrap();
    let mut item = json!({
        "apiVersion":"provisioning.grafana.app/v1beta1","kind":"Repository",
        "metadata":{"name":"lab","namespace":"default","annotations":{"key":"SENSITIVE"}},
        "spec":{"github":{"url":"SENSITIVE"}},"status":{"sync":{
            "state":"error","finished":123,"message":["SENSITIVE","Permission denied"],"lastRef":"SENSITIVE"}}
    });
    let output = resource_output(kind, item.clone()).unwrap();
    assert_eq!(output["status"]["sync"]["state"], "error");
    assert_eq!(output["status"]["sync"]["reason"], "access-denied");
    assert_eq!(output["status"]["sync"]["finished"], 123);
    assert!(!output.to_string().contains("SENSITIVE"));
    item["status"]["sync"] = Value::Null;
    assert_eq!(
        resource_output(kind, item.clone()).unwrap()["status"]["sync"]["state"],
        "unknown"
    );
    item["status"]["sync"] = json!({"state":"SENSITIVE"});
    assert!(resource_output(kind, item).is_err());
    assert!(super::super::snapshot::parse_kind("repositories").is_err());
}

#[test]
fn journey_preferences_only_show_identity_and_do_not_enable_export() {
    use clap::ValueEnum;
    let kind = ResourceKind::from_str("preferences", false).unwrap();
    let item = json!({
        "apiVersion":"preferences.grafana.app/v1","kind":"Preferences",
        "metadata":{"name":"user-test","namespace":"default","resourceVersion":"8",
            "uid":"SENSITIVE","annotations":{"grafana.app/folder":"SENSITIVE"}},
        "spec":{"homeDashboardUID":"SENSITIVE"},"status":{"message":"SENSITIVE"}
    });
    let page =
        json!({"apiVersion":"preferences.grafana.app/v1","kind":"PreferencesList","items":[item]});
    let Some((url, requests, handle)) = spawn_sequence_server(vec![
        http_response("200 OK", &page.to_string()),
        http_response("200 OK", &item.to_string()),
    ]) else {
        return;
    };
    let api = build_test_api(url);
    let rows = list_resource_items(&api, kind, ResourceApiMode::Auto, "default").unwrap();
    let selector = ResourceSelector {
        kind,
        identity: "user-test".into(),
    };
    let result = get_resource_item(&api, &selector, ResourceApiMode::V1, "default").unwrap();
    handle.join().unwrap();
    assert_eq!(rows, vec![result.as_object().unwrap().clone()]);
    assert_eq!(
        result["metadata"],
        json!({"name":"user-test","namespace":"default","resourceVersion":"8"})
    );
    assert!(!result.to_string().contains("SENSITIVE"));
    let calls = requests.lock().unwrap();
    let path = "GET /apis/preferences.grafana.app/v1/namespaces/default/preferences";
    assert!(calls[0].starts_with(&format!("{path}?limit=500 ")));
    assert!(calls[1].starts_with(&format!("{path}/user-test ")));
    assert!(super::super::snapshot::parse_kind("preferences").is_err());
}

#[test]
fn resource_export_discards_first_page_when_continuation_fails() {
    use clap::Parser;
    let dir = tempfile::tempdir().unwrap();
    let page = json!({
        "kind":"VariableList","apiVersion":"dashboard.grafana.app/v2","metadata":{"continue":"next"},
        "items":[{"kind":"Variable","apiVersion":"dashboard.grafana.app/v2",
            "metadata":{"namespace":"default","name":"first","resourceVersion":"27"},
            "spec":{"kind":"CustomVariable","spec":{"query":"SENTINEL"}}}]
    });
    let last = |remaining: Value| {
        json!({
            "kind":"VariableList","apiVersion":"dashboard.grafana.app/v2",
            "metadata":{"remainingItemCount":remaining},"items":[]
        })
        .to_string()
    };
    for (i, (status, expected, body)) in [
        ("401 Unauthorized", "unauthorized", "SENTINEL".into()),
        ("403 Forbidden", "unauthorized", "SENTINEL".into()),
        ("404 Not Found", "unknown", "SENTINEL".into()),
        ("500 Internal Server Error", "unknown", "SENTINEL".into()),
        ("200 OK", "unknown", "SENTINEL".into()),
        ("206 Partial Content", "unknown", last(json!(0))),
        ("200 OK", "unknown", last(json!(1))),
        ("200 OK", "unknown", last(json!(-1))),
        ("200 OK", "unknown", last(json!("1"))),
    ]
    .into_iter()
    .enumerate()
    {
        let Some((url, requests, handle)) = spawn_sequence_server(vec![
            http_response("200 OK", &page.to_string()),
            http_response(status, &body),
        ]) else {
            return;
        };
        let path = dir.path().join(i.to_string());
        let args = ResourceCliArgs::try_parse_from([
            "resource",
            "export",
            "variables",
            "--url",
            &url,
            "--token",
            "test",
            "--source-id",
            "lab",
            "--output-file",
            path.to_str().unwrap(),
        ])
        .unwrap();
        let error = run_resource_cli(args).unwrap_err();
        assert!(!error.to_string().contains("SENTINEL"));
        handle.join().unwrap();
        let requests = requests.lock().unwrap();
        assert_eq!(requests.len(), 2);
        assert!(requests.iter().all(|r| r.starts_with("GET ")));
        let data = std::fs::read_to_string(path).unwrap();
        assert!(!data.contains("SENTINEL") && !data.contains("first"));
        let record: Value = serde_json::from_str(&data).unwrap();
        assert_eq!(record["status"], expected);
        assert_eq!(record["items"], json!([]));
        assert_eq!(record["importable"], false);
    }
}

#[test]
fn metadata_reads_limit_fields_for_every_new_kind_and_only_use_get() {
    for (kind, group, plural, wire_kind, mode) in [
        (
            ResourceKind::AppAlertRules,
            "rules.alerting.grafana.app/v1beta1",
            "alertrules",
            "AlertRule",
            ResourceApiMode::V1Beta1,
        ),
        (
            ResourceKind::RecordingRules,
            "rules.alerting.grafana.app/v1beta1",
            "recordingrules",
            "RecordingRule",
            ResourceApiMode::V1Beta1,
        ),
        (
            ResourceKind::RuleSequences,
            "rules.alerting.grafana.app/v1beta1",
            "rulesequences",
            "RuleSequence",
            ResourceApiMode::V1Beta1,
        ),
        (
            ResourceKind::Variables,
            "dashboard.grafana.app/v2",
            "variables",
            "Variable",
            ResourceApiMode::V2,
        ),
    ] {
        let item = json!({
            "apiVersion": group, "kind": wire_kind,
            "metadata": {"namespace":"default", "name":"region--ops", "resourceVersion":"17",
                "annotations":{"grafana.app/folder":"ops", "other":"SENSITIVE"}, "labels":{"q":"SENSITIVE"}},
            "spec":{"expressions":{"A":"SENSITIVE"}}, "status":{"detail":"SENSITIVE"}
        });
        let page = json!({"apiVersion":group, "kind":format!("{wire_kind}List"), "items":[item]});
        let Some((url, requests, handle)) = spawn_sequence_server(vec![
            http_response("200 OK", &page.to_string()),
            http_response("200 OK", &item.to_string()),
        ]) else {
            return;
        };
        let api = build_test_api(url);
        let rows = list_resource_items(&api, kind, mode, "default").unwrap();
        let selector = ResourceSelector {
            kind,
            identity: "region--ops".into(),
        };
        let result = get_resource_item(&api, &selector, mode, "default").unwrap();
        handle.join().unwrap();
        assert_eq!(rows, vec![result.as_object().unwrap().clone()]);
        assert_eq!(
            result,
            json!({"apiVersion":group, "kind":wire_kind, "metadata":{
                "name":"region--ops","namespace":"default","resourceVersion":"17",
                "annotations":{"grafana.app/folder":"ops"}
            }})
        );
        let path = format!("GET /apis/{group}/namespaces/default/{plural}");
        let calls = requests.lock().unwrap();
        assert!(calls[0].starts_with(&format!("{path}?limit=500 ")));
        assert!(calls[1].starts_with(&format!("{path}/region--ops ")));
    }
}

#[test]
fn metadata_reads_reject_invalid_modes_and_malformed_identity_fields() {
    let api = build_test_api("http://127.0.0.1:9".into());
    for kind in [
        ResourceKind::AppAlertRules,
        ResourceKind::RecordingRules,
        ResourceKind::RuleSequences,
    ] {
        let selector = ResourceSelector {
            kind,
            identity: "cpu".into(),
        };
        for mode in [
            ResourceApiMode::Auto,
            ResourceApiMode::V2,
            ResourceApiMode::Legacy,
            ResourceApiMode::V1,
        ] {
            assert!(list_resource_items(&api, kind, mode, "default")
                .unwrap_err()
                .to_string()
                .contains("v1beta1"));
            assert!(get_resource_item(&api, &selector, mode, "default")
                .unwrap_err()
                .to_string()
                .contains("v1beta1"));
        }
    }
    for metadata in [
        json!({"name":" ","namespace":"default"}),
        json!({"name":"region","namespace":"default","resourceVersion":{"secret":"bad"}}),
        json!({"name":"region","namespace":"default","annotations":{"grafana.app/folder":["bad"]}}),
    ] {
        let page = json!({"apiVersion":"dashboard.grafana.app/v2","kind":"VariableList",
            "items":[{"apiVersion":"dashboard.grafana.app/v2","kind":"Variable","metadata":metadata,"spec":{}}]});
        let Some((url, _, handle)) =
            spawn_sequence_server(vec![http_response("200 OK", &page.to_string())])
        else {
            return;
        };
        let result = list_resource_items(
            &build_test_api(url),
            ResourceKind::Variables,
            ResourceApiMode::Auto,
            "default",
        );
        assert!(result.is_err());
        handle.join().unwrap();
    }
}
