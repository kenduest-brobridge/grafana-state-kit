use std::io::{ErrorKind, Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use super::super::catalog::ResourceSelector;
use super::super::cli_defs::ResourceApiMode;
use super::super::cli_defs::ResourceKind;
use crate::common::{api_response, message, Result};
use crate::grafana_api::{GrafanaApiClient, GrafanaConnection};
use serde_json::Value;

type SequenceServer = (String, Arc<Mutex<Vec<String>>>, thread::JoinHandle<()>);

#[test]
fn resource_url_precedence_and_required_target() {
    use crate::resource::{ResourceCliArgs, ResourceCommand};
    use clap::Parser;

    // Isolate the environment and profile from concurrent tests. Never send a request.
    const CHILD: &str = "RESOURCE_URL_TEST_CHILD";
    if std::env::var_os(CHILD).is_none() {
        let dir = tempfile::tempdir().unwrap();
        for env_url in [Some("https://env.example.test"), None] {
            let mut command = std::process::Command::new(std::env::current_exe().unwrap());
            command
                .arg("--exact")
                .arg(std::thread::current().name().unwrap())
                .current_dir(dir.path())
                .env_clear()
                .env(CHILD, "1");
            if let Some(url) = env_url {
                command.env("GRAFANA_URL", url);
            }
            let output = command.output().unwrap();
            assert!(
                output.status.success(),
                "{}{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
        }
        return;
    }

    let resolve = |options: &[&str]| {
        let args = ResourceCliArgs::parse_from(
            ["resource", "list", "folders", "--token", "fixture"]
                .into_iter()
                .chain(options.iter().copied()),
        );
        let ResourceCommand::List(list) = args.command else {
            unreachable!()
        };
        super::build_client(&list.common).map(|client| client.connection().base_url.clone())
    };
    let local = "http://localhost:3000";
    assert_eq!(resolve(&["--url", local]).unwrap(), local);
    if let Ok(env_url) = std::env::var("GRAFANA_URL") {
        assert_eq!(resolve(&[]).unwrap(), env_url);
    } else {
        assert!(resolve(&[])
            .unwrap_err()
            .to_string()
            .contains("Grafana base URL is required"));
    }
}

pub(in crate::resource) fn http_response(status: &str, body: &str) -> String {
    format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

pub(in crate::resource) fn spawn_sequence_server(responses: Vec<String>) -> Option<SequenceServer> {
    let listener = match TcpListener::bind("127.0.0.1:0") {
        Ok(listener) => listener,
        Err(error) if error.kind() == ErrorKind::PermissionDenied => return None,
        Err(error) => panic!("failed to bind test listener: {error}"),
    };
    let address = listener.local_addr().unwrap();
    let requests = Arc::new(Mutex::new(Vec::new()));
    let requests_thread = Arc::clone(&requests);
    let handle = thread::spawn(move || {
        for response in responses {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();

            let mut request = Vec::new();
            let mut buffer = [0_u8; 1024];
            loop {
                let bytes_read = stream.read(&mut buffer).unwrap();
                if bytes_read == 0 {
                    break;
                }
                request.extend_from_slice(&buffer[..bytes_read]);
                if request.windows(4).any(|window| window == b"\r\n\r\n") {
                    break;
                }
            }
            let request_line = String::from_utf8_lossy(&request)
                .lines()
                .next()
                .unwrap_or_default()
                .to_string();
            requests_thread.lock().unwrap().push(request_line);

            stream.write_all(response.as_bytes()).unwrap();
            let _ = stream.flush();
        }
    });
    Some((format!("http://{address}"), requests, handle))
}

pub(super) fn build_test_api(base_url: String) -> GrafanaApiClient {
    GrafanaApiClient::from_connection(GrafanaConnection::new(
        base_url,
        vec![("Authorization".to_string(), "Bearer token".to_string())],
        5,
        false,
        None,
        "token".to_string(),
    ))
    .unwrap()
}

fn datasource_selector(identity: &str) -> ResourceSelector {
    ResourceSelector {
        kind: ResourceKind::Datasources,
        identity: identity.to_string(),
    }
}

fn selector(kind: ResourceKind, identity: &str) -> ResourceSelector {
    ResourceSelector {
        kind,
        identity: identity.to_string(),
    }
}

#[test]
fn auto_lookup_preserves_item_404_when_collection_exists() {
    let Some((url, requests, handle)) = spawn_sequence_server(vec![
        http_response("404 Not Found", r#"{"message":"missing item"}"#),
        http_response(
            "200 OK",
            r#"{"apiVersion":"dashboard.grafana.app/v2","kind":"DashboardList","items":[],"metadata":{}}"#,
        ),
    ]) else {
        return;
    };
    let error = super::get_resource_item(
        &build_test_api(url),
        &selector(ResourceKind::Dashboards, "missing"),
        ResourceApiMode::Auto,
        "default",
    )
    .unwrap_err();
    handle.join().unwrap();
    assert_eq!(error.status_code(), Some(404));
    assert!(requests.lock().unwrap()[1].contains("/v2/namespaces/default/dashboards?limit=1"));
}

#[test]
fn auto_lookup_preserves_continuation_404() {
    let Some((url, requests, handle)) = spawn_sequence_server(vec![
        http_response(
            "200 OK",
            r#"{"apiVersion":"dashboard.grafana.app/v2","kind":"DashboardList","items":[],"metadata":{"continue":"next"}}"#,
        ),
        http_response("404 Not Found", r#"{"message":"missing page"}"#),
    ]) else {
        return;
    };
    let error = super::list_resource_items(
        &build_test_api(url),
        ResourceKind::Dashboards,
        ResourceApiMode::Auto,
        "default",
    )
    .unwrap_err();
    handle.join().unwrap();
    assert!(
        error.to_string().contains("Incomplete collection"),
        "{error}"
    );
    assert!(requests.lock().unwrap()[1].contains("continue=next"));
}

#[test]
fn dashboard_auto_mode_falls_back_from_v2_to_v1_before_legacy() {
    let responses = vec![
        http_response("404 Not Found", r#"{"message":"not found"}"#),
        http_response(
            "200 OK",
            r#"{"apiVersion":"dashboard.grafana.app/v1","kind":"DashboardList","items":[{"apiVersion":"dashboard.grafana.app/v1","kind":"Dashboard","metadata":{"name":"cpu-main","namespace":"default"},"spec":{"title":"CPU Main"}}],"metadata":{}}"#,
        ),
    ];
    let Some((base_url, requests, handle)) = spawn_sequence_server(responses) else {
        return;
    };
    let api = build_test_api(base_url);

    let items = super::list_resource_items(
        &api,
        ResourceKind::Dashboards,
        ResourceApiMode::Auto,
        "default",
    )
    .unwrap();

    handle.join().unwrap();
    assert_eq!(items[0]["metadata"]["name"], "cpu-main");
    let requests = requests.lock().unwrap().clone();
    assert!(
        requests[0].starts_with("GET /apis/dashboard.grafana.app/v2/namespaces/default/dashboards")
    );
    assert!(
        requests[1].starts_with("GET /apis/dashboard.grafana.app/v1/namespaces/default/dashboards")
    );
}

#[test]
fn receiver_get_uses_explicit_notification_v1beta1_path() {
    let responses = vec![http_response(
        "200 OK",
        r#"{"apiVersion":"notifications.alerting.grafana.app/v1beta1","kind":"Receiver","metadata":{"name":"oncall","namespace":"default"},"spec":{"integrations":[]}}"#,
    )];
    let Some((base_url, requests, handle)) = spawn_sequence_server(responses) else {
        return;
    };
    let api = build_test_api(base_url);

    let value = super::get_resource_item(
        &api,
        &selector(ResourceKind::Receivers, "oncall"),
        ResourceApiMode::V1Beta1,
        "default",
    )
    .unwrap();

    handle.join().unwrap();
    assert_eq!(value["metadata"]["name"], "oncall");
    let requests = requests.lock().unwrap().clone();
    assert!(requests[0].starts_with(
        "GET /apis/notifications.alerting.grafana.app/v1beta1/namespaces/default/receivers/oncall"
    ));
}

#[test]
fn preview_resource_kind_requires_explicit_v1beta1_mode() {
    let api = build_test_api("http://127.0.0.1:9".to_string());

    let error = super::list_resource_items(
        &api,
        ResourceKind::RoutingTrees,
        ResourceApiMode::Auto,
        "default",
    )
    .expect_err("preview resources must not be auto-probed");

    assert!(error.to_string().contains("requires --api-mode v1beta1"));
}

#[test]
fn alert_rule_get_rejects_unsupported_explicit_api_modes_before_transport() {
    let api = build_test_api("http://127.0.0.1:9".to_string());
    for mode in [
        ResourceApiMode::V1,
        ResourceApiMode::V2,
        ResourceApiMode::V1Beta1,
    ] {
        let error = super::get_resource_item(
            &api,
            &selector(ResourceKind::AlertRules, "rule-1"),
            mode,
            "default",
        )
        .expect_err("unsupported alert-rule API mode must fail before transport");
        assert!(error
            .to_string()
            .contains("Resource kind alert-rules does not support API mode"));
    }
}

#[test]
fn secure_value_get_never_exposes_spec_value() {
    let hostile = include_str!("../../../../tests/fixtures/grafana13/secure-value-hostile.json");
    let responses = vec![http_response("200 OK", hostile)];
    let Some((base_url, _requests, handle)) = spawn_sequence_server(responses) else {
        return;
    };
    let api = build_test_api(base_url);

    let value = super::get_resource_item(
        &api,
        &selector(ResourceKind::SecureValues, "pagerduty-token"),
        ResourceApiMode::V1Beta1,
        "default",
    )
    .unwrap();

    handle.join().unwrap();
    assert!(value["spec"].get("value").is_none());
    assert!(!value.to_string().contains("TOP-SECRET-MUST-NOT-RENDER"));
    assert_eq!(value["spec"]["description"], "PagerDuty integration token");
}

#[test]
fn legacy_folder_inventory_handles_flat_and_shared_views() {
    let roots = r#"[{"id":1,"uid":"a","title":"A"},{"id":2,"uid":"b","title":"B"}]"#;
    let shared = r#"[{"id":-1,"uid":"sharedwithme","title":"Shared with me"}]"#;
    for (pages, expected) in [
        (vec![roots, roots], Some(2)),
        (vec![roots, r#"[{"id":1,"uid":"a","title":"A"}]"#], None),
        (
            vec![shared, r#"[{"uid":"b","parentUid":"private"}]"#, "[]"],
            Some(1),
        ),
    ] {
        let responses = pages
            .iter()
            .map(|body| http_response("200 OK", body))
            .collect();
        let Some((base_url, _, handle)) = spawn_sequence_server(responses) else {
            return;
        };
        let result = build_test_api(base_url).dashboard().list_folders();
        assert_eq!(result.as_ref().ok().map(Vec::len), expected, "{result:?}");
        handle.join().unwrap();
        if expected == Some(1) {
            assert_eq!(result.unwrap()[0]["parentUid"], "private");
        }
    }
}

#[test]
fn upstream_guard_legacy_folders_include_children() {
    let responses = vec![
        http_response("200 OK", r#"[{"uid":"a","title":"A"}]"#),
        http_response("200 OK", r#"[{"uid":"b","title":"B","parentUid":"a"}]"#),
        http_response("200 OK", "[]"),
    ];
    let Some((base_url, requests, handle)) = spawn_sequence_server(responses) else {
        return;
    };
    let api = build_test_api(base_url);
    let rows = super::list_resource_items(
        &api,
        ResourceKind::Folders,
        ResourceApiMode::Legacy,
        "default",
    )
    .unwrap();
    assert_eq!(rows.len(), 2);
    handle.join().unwrap();
    assert!(requests.lock().unwrap()[1].contains("parentUid=a"));
    assert_eq!(rows[1]["parentUid"], "a");
}

#[test]
fn folder_auto_mode_prefers_v1_then_falls_back_to_legacy() {
    let responses = vec![
        http_response("404 Not Found", r#"{"message":"not found"}"#),
        http_response("200 OK", r#"[{"uid":"infra","title":"Infra"}]"#),
        http_response("200 OK", "[]"),
    ];
    let Some((base_url, requests, handle)) = spawn_sequence_server(responses) else {
        return;
    };
    let api = build_test_api(base_url);

    let items = super::list_resource_items(
        &api,
        ResourceKind::Folders,
        ResourceApiMode::Auto,
        "default",
    )
    .unwrap();

    handle.join().unwrap();
    assert_eq!(items[0]["uid"], "infra");
    let requests = requests.lock().unwrap().clone();
    assert!(requests[0].starts_with("GET /apis/folder.grafana.app/v1/namespaces/default/folders"));
    assert!(requests[1].starts_with("GET /api/folders"));
}

#[test]
fn notification_preview_kinds_use_documented_plural_paths() {
    let kinds = [
        (ResourceKind::Receivers, "receivers"),
        (ResourceKind::RoutingTrees, "routingtrees"),
        (ResourceKind::TemplateGroups, "templategroups"),
        (ResourceKind::TimeIntervals, "timeintervals"),
        (ResourceKind::InhibitionRules, "inhibitionrules"),
    ];
    let responses = kinds
        .iter()
        .map(|(kind, _)| {
            let list_kind = match kind {
                ResourceKind::Receivers => "ReceiverList",
                ResourceKind::RoutingTrees => "RoutingTreeList",
                ResourceKind::TemplateGroups => "TemplateGroupList",
                ResourceKind::TimeIntervals => "TimeIntervalList",
                ResourceKind::InhibitionRules => "InhibitionRuleList",
                _ => unreachable!("notification preview test only covers App Platform kinds"),
            };
            let body = format!(
                r#"{{"apiVersion":"notifications.alerting.grafana.app/v1beta1","kind":"{list_kind}","items":[],"metadata":{{}}}}"#
            );
            http_response("200 OK", &body)
        })
        .collect();
    let Some((base_url, requests, handle)) = spawn_sequence_server(responses) else {
        return;
    };
    let api = build_test_api(base_url);

    for (kind, _) in kinds {
        let items =
            super::list_resource_items(&api, kind, ResourceApiMode::V1Beta1, "default").unwrap();
        assert!(items.is_empty());
    }

    handle.join().unwrap();
    let requests = requests.lock().unwrap().clone();
    for (request, (_, plural)) in requests.iter().zip(kinds) {
        assert!(request.starts_with(&format!(
            "GET /apis/notifications.alerting.grafana.app/v1beta1/namespaces/default/{plural}"
        )));
    }
}

#[test]
fn receiver_fixture_round_trips_without_shape_changes() {
    let receiver = include_str!("../../../../tests/fixtures/grafana13/notification-receiver.json");
    let responses = vec![http_response("200 OK", receiver)];
    let Some((base_url, _requests, handle)) = spawn_sequence_server(responses) else {
        return;
    };
    let api = build_test_api(base_url);

    let value = super::get_resource_item(
        &api,
        &selector(ResourceKind::Receivers, "oncall"),
        ResourceApiMode::V1Beta1,
        "default",
    )
    .unwrap();

    handle.join().unwrap();
    assert_eq!(
        value,
        serde_json::from_str::<Value>(receiver).expect("fixture should be valid JSON")
    );
}

#[test]
fn legacy_datasource_mode_rejects_nonnumeric_identity_before_transport() {
    let error = super::ensure_legacy_datasource_identity("prom-main").unwrap_err();
    assert_eq!(
        error.to_string(),
        "Legacy datasource API mode requires a numeric datasource ID, got 'prom-main'."
    );
}

#[test]
fn resolve_with_api_mode_auto_uses_legacy_when_modern_404s() {
    let value: Result<i32> = super::resolve_with_api_mode(
        ResourceApiMode::Auto,
        &|| {
            Err(api_response(
                404,
                "http://grafana.local/api/datasources/uid/1",
                "not found",
            ))
        },
        Some(&|| Ok(42)),
    );
    assert_eq!(value.unwrap(), 42);
}

#[test]
fn resolve_with_api_mode_auto_preserves_non_404_legacy_error() {
    let value: Result<i32> = super::resolve_with_api_mode(
        ResourceApiMode::Auto,
        &|| {
            Err(api_response(
                403,
                "http://grafana.local/api/datasources/uid/1",
                "forbidden",
            ))
        },
        Some(&|| unreachable!("legacy path should not be called when modern returns non-404")),
    );
    let error = value.unwrap_err();
    assert_eq!(error.status_code(), Some(403));
}

#[test]
fn resolve_with_api_mode_legacy_does_not_use_modern_path() {
    let value: Result<i32> = super::resolve_with_api_mode(
        ResourceApiMode::Legacy,
        &|| unreachable!("modern path should not be called in legacy mode"),
        Some(&|| Ok(7)),
    );
    assert_eq!(value.unwrap(), 7);
}

#[test]
fn resolve_with_api_mode_legacy_falls_back_to_modern_when_legacy_not_available() {
    let value: Result<i32> =
        super::resolve_with_api_mode(ResourceApiMode::Legacy, &|| Ok(99), None);
    assert_eq!(value.unwrap(), 99);
}

#[test]
fn resolve_with_api_mode_legacy_returns_error_when_legacy_missing() {
    let value: Result<i32> = super::resolve_with_api_mode(
        ResourceApiMode::Legacy,
        &|| Err(message("modern-only")),
        None,
    );
    assert_eq!(
        value.err().map(|error| error.to_string()),
        Some("modern-only".to_string())
    );
}

#[test]
fn get_datasource_auto_falls_back_from_uid_path_to_legacy_path_on_404() {
    let Some((base_url, requests, handle)) = spawn_sequence_server(vec![
        http_response("404 Not Found", r#"{"message":"not found"}"#),
        http_response(
            "200 OK",
            r#"{"id":10,"uid":"prom-main","name":"Prometheus"}"#,
        ),
    ]) else {
        return;
    };
    let client = build_test_api(base_url);
    let value = super::get_resource_item(
        &client,
        &datasource_selector("10"),
        ResourceApiMode::Auto,
        "default",
    )
    .unwrap();

    assert_eq!(value["name"], "Prometheus");
    handle.join().unwrap();
    let requests = requests.lock().unwrap();
    assert_eq!(requests[0], "GET /api/datasources/uid/10 HTTP/1.1");
    assert_eq!(requests[1], "GET /api/datasources/10 HTTP/1.1");
}

#[test]
fn get_datasource_auto_preserves_nonnumeric_uid_404_without_legacy_request() {
    let Some((base_url, requests, handle)) = spawn_sequence_server(vec![http_response(
        "404 Not Found",
        r#"{"message":"not found"}"#,
    )]) else {
        return;
    };
    let client = build_test_api(base_url);

    let error = super::get_resource_item(
        &client,
        &datasource_selector("prom-main"),
        ResourceApiMode::Auto,
        "default",
    )
    .unwrap_err();

    assert_eq!(error.status_code(), Some(404));
    handle.join().unwrap();
    let requests = requests.lock().unwrap();
    assert_eq!(
        requests.as_slice(),
        ["GET /api/datasources/uid/prom-main HTTP/1.1"]
    );
}

#[test]
fn get_datasource_legacy_uses_legacy_path_without_uid_probe() {
    let Some((base_url, requests, handle)) = spawn_sequence_server(vec![http_response(
        "200 OK",
        r#"{"id":10,"uid":"prom-main","name":"Prometheus"}"#,
    )]) else {
        return;
    };
    let client = build_test_api(base_url);
    let value = super::get_resource_item(
        &client,
        &datasource_selector("10"),
        ResourceApiMode::Legacy,
        "default",
    )
    .unwrap();

    assert_eq!(value["uid"], "prom-main");
    handle.join().unwrap();
    let requests = requests.lock().unwrap();
    assert_eq!(requests.as_slice(), ["GET /api/datasources/10 HTTP/1.1"]);
}
