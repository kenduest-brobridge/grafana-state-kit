use std::io::{ErrorKind, Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use crate::grafana_api::{
    AccessResourceClient, AlertingResourceClient, AppPlatformApiVersion, AppPlatformResource,
    DashboardResourceApiVersion, DatasourceResourceClient, GrafanaApiClient, GrafanaConnection,
};
use crate::sync::live::SyncApplyOperation;
use crate::sync::transport::{
    execute_live_apply_with_client as execute_sync_live_apply_with_client,
    fetch_live_availability_with_client as fetch_sync_live_availability_with_client,
    SyncLiveClient,
};
use serde_json::json;

type SequenceServer = (String, Arc<Mutex<Vec<String>>>, thread::JoinHandle<()>);

#[test]
fn created_org_id_requires_consistent_positive_integer() {
    for value in [
        json!({"orgId": 9}),
        json!({"id": " 9 "}),
        json!({"orgId": 9, "id": "9"}),
    ] {
        assert_eq!(
            super::created_org_id(value.as_object().unwrap()).unwrap(),
            9
        );
    }
    for value in [
        json!({}),
        json!({"orgId": 0}),
        json!({"id": -1}),
        json!({"id": 1.5}),
        json!({"id": "9223372036854775808"}),
        json!({"orgId": 9, "id": 10}),
        json!({"orgId": 9, "id": null}),
    ] {
        assert!(
            super::created_org_id(value.as_object().unwrap()).is_err(),
            "{value}"
        );
    }
}

#[test]
fn legacy_folder_reads_preserve_forbidden_without_retry() {
    for permissions in [false, true] {
        let Some((base_url, requests, handle)) = spawn_sequence_server(vec![http_response(
            "403 Forbidden",
            r#"{"message":"Access denied"}"#,
        )]) else {
            return;
        };
        let api = build_test_api(base_url);
        let error = if permissions {
            api.dashboard()
                .fetch_folder_permissions("private")
                .unwrap_err()
        } else {
            api.dashboard()
                .fetch_folder_if_exists("private")
                .unwrap_err()
        };
        assert_eq!(error.status_code(), Some(403));
        assert!(error.to_string().contains("Access denied"));
        handle.join().unwrap();
        let requests = requests.lock().unwrap();
        assert_eq!(requests.len(), 1);
        let path = if permissions {
            "/api/folders/private/permissions"
        } else {
            "/api/folders/private"
        };
        assert!(requests[0].starts_with(&format!("GET {path} ")));
    }
}

#[test]
fn contact_point_update_preserves_provenance_forbidden_without_bypass() {
    let Some((base_url, requests, handle)) = spawn_sequence_server(vec![http_response(
        "403 Forbidden",
        r#"{"message":"cannot change provenance"}"#,
    )]) else {
        return;
    };
    let api = build_test_api(base_url);
    let payload = json!({"uid":"cp-main","name":"Main","type":"email","settings":{"addresses":"ops@example.com"}});
    let error = api
        .alerting()
        .update_contact_point("cp-main", payload.as_object().unwrap())
        .unwrap_err();
    assert_eq!(error.status_code(), Some(403));
    assert!(error.to_string().contains("cannot change provenance"));
    handle.join().unwrap();
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 1);
    assert!(requests[0].starts_with("PUT /api/v1/provisioning/contact-points/cp-main "));
    assert!(!requests[0]
        .to_ascii_lowercase()
        .contains("x-disable-provenance"));
}

fn http_response(status: &str, body: &str) -> String {
    format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

fn spawn_sequence_server(responses: Vec<String>) -> Option<SequenceServer> {
    let listener = match TcpListener::bind("127.0.0.1:0") {
        Ok(listener) => listener,
        Err(error) if error.kind() == ErrorKind::PermissionDenied => return None,
        Err(error) => panic!("failed to bind test listener: {error}"),
    };
    listener.set_nonblocking(false).unwrap();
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
            let mut request_text = request_line;
            request_text.push('\n');
            request_text.push_str(&String::from_utf8_lossy(&request));
            requests_thread.lock().unwrap().push(request_text);

            stream.write_all(response.as_bytes()).unwrap();
            let _ = stream.flush();
        }
    });
    Some((format!("http://{address}"), requests, handle))
}

macro_rules! sequence_server_or_skip {
    ($responses:expr) => {
        match spawn_sequence_server($responses) {
            Some(server) => server,
            None => return,
        }
    };
}

#[test]
fn current_org_clients_preserve_payload_and_http_errors() {
    for client_kind in 0..3 {
        let responses = vec![
            http_response("200 OK", r#"{"id":7}"#),
            http_response("200 OK", "[]"),
            http_response("204 No Content", ""),
            http_response("401 Unauthorized", "denied"),
            http_response("403 Forbidden", "denied"),
            http_response("500 Internal Server Error", "failed"),
        ];
        let (base_url, requests, handle) = sequence_server_or_skip!(responses);
        let api = build_test_api(base_url);
        let read = || match client_kind {
            0 => api.access().fetch_current_org(),
            1 => api.dashboard().fetch_current_org(),
            _ => DatasourceResourceClient::new(api.http_client()).fetch_current_org(),
        };
        assert_eq!(read().unwrap()["id"], 7);
        assert!(read()
            .unwrap_err()
            .to_string()
            .contains("Unexpected current-org payload"));
        assert!(read()
            .unwrap_err()
            .to_string()
            .contains("did not return current-org metadata"));
        for status in [401, 403, 500] {
            assert_eq!(read().unwrap_err().status_code(), Some(status));
        }
        handle.join().unwrap();
        let requests = requests.lock().unwrap();
        assert_eq!(requests.len(), 6);
        assert!(requests
            .iter()
            .all(|request| request.starts_with("GET /api/org ")));
    }
}

fn build_test_api(base_url: String) -> GrafanaApiClient {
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

#[test]
fn grafana_connection_with_org_id_replaces_existing_header() {
    let connection = GrafanaConnection::new(
        "http://localhost:3000".to_string(),
        vec![
            ("Authorization".to_string(), "Bearer token".to_string()),
            ("X-Grafana-Org-Id".to_string(), "7".to_string()),
        ],
        30,
        false,
        None,
        "token".to_string(),
    );

    let scoped = connection.with_org_id(9);

    let org_headers = scoped
        .headers
        .iter()
        .filter(|(name, _)| name == "X-Grafana-Org-Id")
        .collect::<Vec<_>>();
    assert_eq!(org_headers.len(), 1);
    assert_eq!(org_headers[0].1, "9");
}

#[test]
fn grafana_api_client_scoped_to_org_reuses_existing_auth_headers() {
    let api = GrafanaApiClient::from_connection(GrafanaConnection::new(
        "http://localhost:3000".to_string(),
        vec![("Authorization".to_string(), "Basic abc".to_string())],
        30,
        false,
        None,
        "basic".to_string(),
    ))
    .unwrap();

    let scoped = api.scoped_to_org(12).unwrap();
    let headers = &scoped.connection().headers;

    assert!(headers
        .iter()
        .any(|(name, value)| name == "Authorization" && value == "Basic abc"));
    let org_headers = headers
        .iter()
        .filter(|(name, _)| name == "X-Grafana-Org-Id")
        .collect::<Vec<_>>();
    assert_eq!(org_headers.len(), 1);
    assert_eq!(org_headers[0].1, "12");
}

#[test]
fn dashboard_resource_client_lists_orgs_and_current_org() {
    let responses = vec![
        http_response("200 OK", r#"{"id":7,"name":"Main Org."}"#),
        http_response(
            "200 OK",
            r#"[{"id":1,"name":"Alpha"},{"id":2,"name":"Beta"}]"#,
        ),
    ];
    let (base_url, requests, handle) = sequence_server_or_skip!(responses);
    let api = build_test_api(base_url);
    let dashboard = api.dashboard();

    let current_org = dashboard.fetch_current_org().unwrap();
    let orgs = dashboard.list_orgs().unwrap();

    handle.join().unwrap();

    assert_eq!(current_org["id"], 7);
    assert_eq!(current_org["name"], "Main Org.");
    assert_eq!(orgs.len(), 2);
    assert_eq!(orgs[0]["name"], "Alpha");
    assert_eq!(orgs[1]["name"], "Beta");

    let requests = requests.lock().unwrap().clone();
    assert_eq!(requests.len(), 2);
    assert!(requests[0].starts_with("GET /api/org "));
    assert!(requests[1].starts_with("GET /api/orgs "));
}

#[test]
fn access_resource_client_lists_orgs_and_current_org() {
    let responses = vec![
        http_response("200 OK", r#"{"id":7,"name":"Main Org."}"#),
        http_response(
            "200 OK",
            r#"[{"id":1,"name":"Alpha"},{"id":2,"name":"Beta"}]"#,
        ),
    ];
    let (base_url, requests, handle) = sequence_server_or_skip!(responses);
    let api = build_test_api(base_url);
    let access = AccessResourceClient::new(api.http_client());

    let current_org = access.fetch_current_org().unwrap();
    let orgs = access.list_orgs().unwrap();

    handle.join().unwrap();

    assert_eq!(current_org["id"], 7);
    assert_eq!(current_org["name"], "Main Org.");
    assert_eq!(orgs.len(), 2);
    assert_eq!(orgs[0]["name"], "Alpha");
    assert_eq!(orgs[1]["name"], "Beta");

    let requests = requests.lock().unwrap().clone();
    assert_eq!(requests.len(), 2);
    assert!(requests[0].starts_with("GET /api/org "));
    assert!(requests[1].starts_with("GET /api/orgs "));
}

#[test]
fn upstream_guard_access_rejects_stalled_or_malformed_pages() {
    for bad in ["{}", r#"{"teams":null}"#] {
        let (base_url, _, handle) = sequence_server_or_skip!(vec![http_response("200 OK", bad)]);
        let api = build_test_api(base_url);
        assert!(api.access().iter_teams(None, 2).is_err());
        handle.join().unwrap();
    }
    let full = http_response("200 OK", r#"{"serviceAccounts":[{"id":1}]}"#);
    let (base_url, requests, handle) = sequence_server_or_skip!(vec![full.clone(), full]);
    let api = build_test_api(base_url);
    let error = api.access().list_service_accounts(1).unwrap_err();
    handle.join().unwrap();
    assert!(error.to_string().contains("repeated"));
    assert_eq!(requests.lock().unwrap().len(), 2);
}

#[test]
fn access_resource_client_lists_users_teams_and_service_accounts() {
    let responses = vec![
        http_response(
            "200 OK",
            r#"[{"id":1,"login":"alice","email":"alice@example.com"}]"#,
        ),
        http_response(
            "200 OK",
            r#"[{"id":1,"login":"alice","email":"alice@example.com"},{"id":2,"login":"bob","email":"bob@example.com"}]"#,
        ),
        http_response(
            "200 OK",
            r#"{"teams":[{"id":11,"name":"Ops","email":"ops@example.com","memberCount":2}]}"#,
        ),
        http_response(
            "200 OK",
            r#"{"serviceAccounts":[{"id":21,"name":"ci","role":"Viewer","isDisabled":false,"tokens":1}]}"#,
        ),
    ];
    let (base_url, requests, handle) = sequence_server_or_skip!(responses);
    let api = build_test_api(base_url);
    let access = AccessResourceClient::new(api.http_client());

    let org_users = access.list_org_users().unwrap();
    let global_users = access.iter_global_users(3).unwrap();
    let teams = access.iter_teams(None, 3).unwrap();
    let service_accounts = access.list_service_accounts(3).unwrap();

    handle.join().unwrap();

    assert_eq!(org_users.len(), 1);
    assert_eq!(global_users.len(), 2);
    assert_eq!(teams.len(), 1);
    assert_eq!(service_accounts.len(), 1);

    let requests = requests.lock().unwrap().clone();
    assert_eq!(requests.len(), 4);
    assert!(requests[0].starts_with("GET /api/org/users "));
    assert!(requests[1].starts_with("GET /api/users?page=1&perpage=3 "));
    assert!(requests[2].starts_with("GET /api/teams/search?query=&page=1&perpage=3 "));
    assert!(requests[3].starts_with("GET /api/serviceaccounts/search?query=&page=1&perpage=3 "));
}

#[test]
fn sync_live_client_fetches_availability_with_shared_transport() {
    let responses = vec![
        http_response(
            "200 OK",
            r#"[{"uid":"prom-main","name":"Prometheus Main"}]"#,
        ),
        http_response("200 OK", r#"[{"id":"prometheus"}]"#),
        http_response(
            "200 OK",
            r#"[{"uid":"cp-main","name":"PagerDuty Primary"}]"#,
        ),
    ];
    let (base_url, requests, handle) = sequence_server_or_skip!(responses);
    let api = build_test_api(base_url);
    let client = SyncLiveClient::new(&api);

    let availability = fetch_sync_live_availability_with_client(&client).unwrap();

    handle.join().unwrap();

    assert_eq!(availability["datasourceUids"], json!(["prom-main"]));
    assert_eq!(availability["pluginIds"], json!(["prometheus"]));
    assert_eq!(
        availability["contactPoints"],
        json!(["PagerDuty Primary", "cp-main"])
    );

    let requests = requests.lock().unwrap().clone();
    assert_eq!(requests.len(), 3);
    assert!(requests[0].starts_with("GET /api/datasources "));
    assert!(requests[1].starts_with("GET /api/plugins "));
    assert!(requests[2].starts_with("GET /api/v1/provisioning/contact-points "));
}

#[test]
fn sync_live_client_applies_alert_create_with_shared_transport() {
    let responses = vec![http_response(
        "200 OK",
        r#"{"uid":"cpu-high","status":"created"}"#,
    )];
    let (base_url, requests, handle) = sequence_server_or_skip!(responses);
    let api = build_test_api(base_url);
    let client = SyncLiveClient::new(&api);
    let operations = vec![SyncApplyOperation {
        kind: "alert".to_string(),
        identity: "cpu-high".to_string(),
        action: "would-create".to_string(),
        desired: serde_json::json!({
            "uid": "cpu-high",
            "title": "CPU High",
            "folderUID": "general",
            "ruleGroup": "CPU Alerts",
            "condition": "A",
            "data": [{"refId": "A"}]
        })
        .as_object()
        .expect("alert payload should be an object")
        .clone(),
        ownership: String::new(),
        provenance: Vec::new(),
    }];

    let result = execute_sync_live_apply_with_client(&client, &operations, false, false).unwrap();

    handle.join().unwrap();

    assert_eq!(result["mode"], json!("live-apply"));
    assert_eq!(result["appliedCount"], json!(1));

    let requests = requests.lock().unwrap().clone();
    assert_eq!(requests.len(), 1);
    assert!(requests[0].starts_with("POST /api/v1/provisioning/alert-rules "));
}

#[test]
fn sync_live_client_rejects_unsupported_apply_kind_before_transport() {
    let api = build_test_api("http://127.0.0.1:9".to_string());
    let client = SyncLiveClient::new(&api);
    let operations = vec![SyncApplyOperation {
        kind: "library-panel".to_string(),
        identity: "panel-a".to_string(),
        action: "would-update".to_string(),
        desired: serde_json::Map::new(),
        ownership: String::new(),
        provenance: Vec::new(),
    }];

    let error = execute_sync_live_apply_with_client(&client, &operations, false, false)
        .expect_err("unsupported kind should be rejected before transport");

    assert_eq!(
        error.to_string(),
        "Unsupported sync resource kind library-panel."
    );
}

#[test]
fn sync_live_client_rejects_owned_dashboard_before_transport() {
    for (ownership, provenance) in [
        ("file-provisioned", Vec::<String>::new()),
        ("", vec!["ownership=git-sync-managed".to_string()]),
    ] {
        let api = build_test_api("http://127.0.0.1:9".to_string());
        let client = SyncLiveClient::new(&api);
        let operations = vec![SyncApplyOperation {
            kind: "dashboard".to_string(),
            identity: "cpu-main".to_string(),
            action: "would-delete".to_string(),
            desired: serde_json::Map::new(),
            ownership: ownership.to_string(),
            provenance,
        }];

        let error = execute_sync_live_apply_with_client(&client, &operations, false, false)
            .expect_err("owned dashboard should be rejected before transport");

        assert!(error
            .to_string()
            .contains("Refusing live dashboard write for cpu-main"));
    }
}

#[test]
fn sync_live_client_allows_api_managed_dashboard_create() {
    let responses = vec![http_response("200 OK", r#"{"status":"success"}"#)];
    let (base_url, requests, handle) = sequence_server_or_skip!(responses);
    let api = build_test_api(base_url);
    let client = SyncLiveClient::new(&api);
    let operations = vec![SyncApplyOperation {
        kind: "dashboard".to_string(),
        identity: "cpu-main".to_string(),
        action: "would-create".to_string(),
        desired: serde_json::json!({
            "title": "CPU Main",
            "folderUid": "platform",
            "panels": []
        })
        .as_object()
        .expect("dashboard payload should be an object")
        .clone(),
        ownership: "api-managed".to_string(),
        provenance: vec!["ownership=api-managed".to_string()],
    }];

    let result = execute_sync_live_apply_with_client(&client, &operations, false, false).unwrap();

    handle.join().unwrap();

    assert_eq!(result["appliedCount"], json!(1));
    let requests = requests.lock().unwrap().clone();
    assert_eq!(requests.len(), 1);
    assert!(requests[0].starts_with("POST /api/dashboards/db "));
}

#[test]
fn dashboard_resource_client_builds_expected_dashboard_requests() {
    let responses = vec![
        http_response(
            "200 OK",
            r#"[{"uid":"cpu-main","title":"CPU"},{"uid":"mem-main","title":"Memory"}]"#,
        ),
        http_response("200 OK", r#"[{"uid":"disk-main","title":"Disk"}]"#),
        http_response(
            "200 OK",
            r#"[{"uid":"search-a","title":"Search A"},{"uid":"search-b","title":"Search B"}]"#,
        ),
        http_response("200 OK", r#"{"uid":"infra","title":"Infra"}"#),
        http_response("200 OK", r#"{"dashboard":{"uid":"cpu-main"}}"#),
        http_response("200 OK", r#"{"id":1,"name":"Main Org."}"#),
        http_response(
            "200 OK",
            r#"[{"id":1,"name":"Main Org."},{"id":2,"name":"Platform"}]"#,
        ),
        http_response("200 OK", r#"[{"role":"Admin"}]"#),
        http_response("200 OK", r#"[{"role":"Viewer"}]"#),
        http_response("200 OK", r#"{"status":"success"}"#),
        http_response("200 OK", r#"{"status":"success"}"#),
        http_response("200 OK", r#"{"status":"success"}"#),
        http_response("200 OK", r#"{"uid":"platform","title":"Platform"}"#),
        http_response("200 OK", r#"[{"uid":"ds-main"}]"#),
    ];
    let (base_url, requests, handle) = sequence_server_or_skip!(responses);
    let api = build_test_api(base_url);
    let dashboard = api.dashboard();

    let summaries = dashboard.list_dashboard_summaries(2).unwrap();
    let search = dashboard.search_dashboards("cpu").unwrap();
    let folder = dashboard.fetch_folder_if_exists("infra").unwrap();
    let payload = dashboard.fetch_dashboard("cpu-main").unwrap();
    let current_org = dashboard.fetch_current_org().unwrap();
    let orgs = dashboard.list_orgs().unwrap();
    let dashboard_permissions = dashboard.fetch_dashboard_permissions("cpu-main").unwrap();
    let folder_permissions = dashboard.fetch_folder_permissions("infra").unwrap();
    let import = dashboard
        .import_dashboard_request(&json!({"dashboard":{"uid":"cpu-main"}}))
        .unwrap();
    let deleted_dashboard = dashboard.delete_dashboard_request("cpu-main").unwrap();
    let deleted_folder = dashboard.delete_folder_request("infra").unwrap();
    let created_folder = dashboard
        .create_folder_entry("Platform", "platform", Some("ops"))
        .unwrap();
    let datasources = dashboard.list_datasources().unwrap();

    handle.join().unwrap();

    assert_eq!(summaries.len(), 3);
    assert_eq!(summaries[0]["uid"], "cpu-main");
    assert_eq!(summaries[1]["uid"], "mem-main");
    assert_eq!(summaries[2]["uid"], "disk-main");
    assert_eq!(search.len(), 2);
    assert_eq!(folder.unwrap()["uid"], "infra");
    assert_eq!(payload["dashboard"]["uid"], "cpu-main");
    assert_eq!(current_org["name"], "Main Org.");
    assert_eq!(orgs.len(), 2);
    assert_eq!(dashboard_permissions.len(), 1);
    assert_eq!(folder_permissions.len(), 1);
    assert_eq!(import["status"], "success");
    assert_eq!(deleted_dashboard["status"], "success");
    assert_eq!(deleted_folder["status"], "success");
    assert_eq!(created_folder["uid"], "platform");
    assert_eq!(created_folder["title"], "Platform");
    assert_eq!(datasources.len(), 1);
    assert_eq!(datasources[0]["uid"], "ds-main");

    let requests = requests.lock().unwrap().clone();
    assert!(requests[0].starts_with("GET /api/search?type=dash-db&limit=2&page=1 "));
    assert!(requests[1].starts_with("GET /api/search?type=dash-db&limit=2&page=2 "));
    assert!(requests[2].starts_with("GET /api/search?type=dash-db&query=cpu&limit=500 "));
    assert!(requests[3].starts_with("GET /api/folders/infra "));
    assert!(requests[4].starts_with("GET /api/dashboards/uid/cpu-main "));
    assert!(requests[5].starts_with("GET /api/org "));
    assert!(requests[6].starts_with("GET /api/orgs "));
    assert!(requests[7].starts_with("GET /api/dashboards/uid/cpu-main/permissions "));
    assert!(requests[8].starts_with("GET /api/folders/infra/permissions "));
    assert!(requests[9].starts_with("POST /api/dashboards/db "));
    assert!(requests[10].starts_with("DELETE /api/dashboards/uid/cpu-main "));
    assert!(requests[11].starts_with("DELETE /api/folders/infra "));
    assert!(requests[12].starts_with("POST /api/folders "));
    assert!(requests[12].contains("\"uid\":\"platform\""));
    assert!(requests[12].contains("\"title\":\"Platform\""));
    assert!(requests[12].contains("\"parentUid\":\"ops\""));
    assert!(requests[13].starts_with("GET /api/datasources "));
}

#[test]
fn dashboard_resource_client_lists_and_fetches_v1_dashboard_resources() {
    let responses = vec![
        http_response(
            "200 OK",
            r#"{"apiVersion":"dashboard.grafana.app/v1alpha1","kind":"DashboardList","items":[{"kind":"Dashboard","apiVersion":"dashboard.grafana.app/v1","metadata":{"name":"cpu-main","namespace":"default"},"spec":{"title":"CPU"}}],"metadata":{"continue":"next-page"}}"#,
        ),
        http_response(
            "200 OK",
            r#"{"kind":"Dashboard","apiVersion":"dashboard.grafana.app/v1","metadata":{"name":"cpu-main","namespace":"default"},"spec":{"title":"CPU"}}"#,
        ),
    ];
    let (base_url, requests, handle) = sequence_server_or_skip!(responses);
    let api = build_test_api(base_url);
    let dashboard = api.dashboard();

    let list = dashboard
        .list_dashboard_resources(DashboardResourceApiVersion::V1, "default", Some(1), None)
        .unwrap();
    let resource = dashboard
        .fetch_dashboard_resource(DashboardResourceApiVersion::V1, "default", "cpu-main")
        .unwrap();

    handle.join().unwrap();

    assert_eq!(list["kind"], "DashboardList");
    assert_eq!(list["items"][0]["metadata"]["name"], "cpu-main");
    assert_eq!(resource["kind"], "Dashboard");
    assert_eq!(resource["metadata"]["name"], "cpu-main");

    let requests = requests.lock().unwrap().clone();
    assert_eq!(requests.len(), 2);
    assert!(requests[0]
        .starts_with("GET /apis/dashboard.grafana.app/v1/namespaces/default/dashboards?limit=1 "));
    assert!(requests[1]
        .starts_with("GET /apis/dashboard.grafana.app/v1/namespaces/default/dashboards/cpu-main "));
}

#[test]
fn dashboard_resource_client_returns_none_for_v1_resource_404() {
    let responses = vec![
        http_response("404 Not Found", r#"{"message":"not found"}"#),
        http_response("404 Not Found", r#"{"message":"not found"}"#),
    ];
    let (base_url, requests, handle) = sequence_server_or_skip!(responses);
    let api = build_test_api(base_url);
    let dashboard = api.dashboard();

    let list = dashboard
        .list_dashboard_resources_if_supported(
            DashboardResourceApiVersion::V1,
            "default",
            None,
            None,
        )
        .unwrap();
    let resource = dashboard
        .fetch_dashboard_resource_if_exists(
            DashboardResourceApiVersion::V1,
            "default",
            "missing-dashboard",
        )
        .unwrap();

    handle.join().unwrap();

    assert!(list.is_none());
    assert!(resource.is_none());
    let requests = requests.lock().unwrap().clone();
    assert_eq!(requests.len(), 2);
    assert!(requests[0]
        .starts_with("GET /apis/dashboard.grafana.app/v1/namespaces/default/dashboards "));
    assert!(requests[1].starts_with(
        "GET /apis/dashboard.grafana.app/v1/namespaces/default/dashboards/missing-dashboard "
    ));
}

#[test]
fn dashboard_resource_client_fetches_v2_resource_api() {
    let responses = vec![http_response(
        "200 OK",
        r#"{"kind":"Dashboard","apiVersion":"dashboard.grafana.app/v2","metadata":{"name":"cpu-main"},"spec":{"elements":{}}}"#,
    )];
    let (base_url, requests, handle) = sequence_server_or_skip!(responses);
    let api = build_test_api(base_url);
    let dashboard = api.dashboard();

    let resource = dashboard
        .fetch_dashboard_resource(DashboardResourceApiVersion::V2, "default", "cpu-main")
        .unwrap();

    handle.join().unwrap();

    assert_eq!(resource["apiVersion"], "dashboard.grafana.app/v2");
    assert!(resource["spec"]["elements"].is_object());
    let requests = requests.lock().unwrap().clone();
    assert!(requests[0]
        .starts_with("GET /apis/dashboard.grafana.app/v2/namespaces/default/dashboards/cpu-main "));
}

#[test]
fn app_platform_discovery_treats_only_404_as_unsupported() {
    let responses = vec![
        http_response(
            "200 OK",
            r#"{"apiVersion":"dashboard.grafana.app/v2","kind":"DashboardList","items":[],"metadata":{}}"#,
        ),
        http_response("404 Not Found", r#"{"message":"not found"}"#),
        http_response("403 Forbidden", r#"{"message":"forbidden"}"#),
    ];
    let (base_url, requests, handle) = sequence_server_or_skip!(responses);
    let api = build_test_api(base_url);
    let resource = AppPlatformResource::new(
        "dashboard.grafana.app",
        AppPlatformApiVersion::V2,
        "dashboards",
        "Dashboard",
    );

    assert!(api.app_platform().is_served(resource, "default").unwrap());
    assert!(!api.app_platform().is_served(resource, "missing").unwrap());
    let error = api
        .app_platform()
        .is_served(resource, "forbidden")
        .expect_err("403 must remain an authorization error");

    handle.join().unwrap();

    assert_eq!(error.status_code(), Some(403));
    let requests = requests.lock().unwrap().clone();
    assert_eq!(requests.len(), 3);
    assert!(requests[0]
        .starts_with("GET /apis/dashboard.grafana.app/v2/namespaces/default/dashboards?limit=1 "));
}

#[test]
fn app_platform_discovery_rejects_an_object_without_items() {
    let responses = vec![http_response(
        "200 OK",
        r#"{"apiVersion":"dashboard.grafana.app/v2","kind":"DashboardList","metadata":{}}"#,
    )];
    let (base_url, _requests, handle) = sequence_server_or_skip!(responses);
    let api = build_test_api(base_url);
    let resource = AppPlatformResource::new(
        "dashboard.grafana.app",
        AppPlatformApiVersion::V2,
        "dashboards",
        "Dashboard",
    );

    let error = api
        .app_platform()
        .is_served(resource, "default")
        .expect_err("discovery must reject a malformed collection object");

    handle.join().unwrap();
    assert!(error.to_string().contains("items array"));
}

#[test]
fn app_platform_discovery_rejects_a_collection_with_wrong_identity() {
    let responses = vec![http_response(
        "200 OK",
        r#"{"apiVersion":"folder.grafana.app/v1","kind":"FolderList","items":[]}"#,
    )];
    let (base_url, _requests, handle) = sequence_server_or_skip!(responses);
    let api = build_test_api(base_url);
    let resource = AppPlatformResource::new(
        "dashboard.grafana.app",
        AppPlatformApiVersion::V2,
        "dashboards",
        "Dashboard",
    );

    let error = api
        .app_platform()
        .is_served(resource, "default")
        .expect_err("discovery must validate the resource collection identity");
    handle.join().unwrap();

    assert!(error.to_string().contains("apiVersion"));
}

#[test]
fn app_platform_paths_encode_namespace_and_name_as_segments() {
    let responses = vec![http_response(
        "200 OK",
        r#"{"apiVersion":"dashboard.grafana.app/v2","kind":"Dashboard","metadata":{"name":"dash#1%","namespace":"team/ops?filter"}}"#,
    )];
    let (base_url, requests, handle) = sequence_server_or_skip!(responses);
    let api = build_test_api(base_url);
    let resource = AppPlatformResource::new(
        "dashboard.grafana.app",
        AppPlatformApiVersion::V2,
        "dashboards",
        "Dashboard",
    );

    api.app_platform()
        .get(resource, "team/ops?filter", "dash#1%")
        .unwrap();

    handle.join().unwrap();
    let requests = requests.lock().unwrap();
    assert!(
        requests[0].starts_with(
            "GET /apis/dashboard.grafana.app/v2/namespaces/team%2Fops%3Ffilter/dashboards/dash%231%25 HTTP/1.1"
        ),
        "unexpected request: {:?}",
        requests[0]
    );
}

#[test]
fn app_platform_list_all_follows_continue_tokens() {
    let responses = vec![
        http_response(
            "200 OK",
            r#"{"apiVersion":"dashboard.grafana.app/v2","kind":"DashboardList","items":[{"apiVersion":"dashboard.grafana.app/v2","kind":"Dashboard","metadata":{"name":"cpu","namespace":"default"}}],"metadata":{"continue":"page two"}}"#,
        ),
        http_response(
            "200 OK",
            r#"{"apiVersion":"dashboard.grafana.app/v2","kind":"DashboardList","items":[{"apiVersion":"dashboard.grafana.app/v2","kind":"Dashboard","metadata":{"name":"memory","namespace":"default"}}],"metadata":{"continue":""}}"#,
        ),
    ];
    let (base_url, requests, handle) = sequence_server_or_skip!(responses);
    let api = build_test_api(base_url);
    let resource = AppPlatformResource::new(
        "dashboard.grafana.app",
        AppPlatformApiVersion::V2,
        "dashboards",
        "Dashboard",
    );

    let items = api
        .app_platform()
        .list_all(resource, "default", Some(1))
        .unwrap();

    handle.join().unwrap();

    assert_eq!(items.len(), 2);
    assert_eq!(items[0]["metadata"]["name"], "cpu");
    assert_eq!(items[1]["metadata"]["name"], "memory");
    let requests = requests.lock().unwrap().clone();
    assert!(requests[0]
        .starts_with("GET /apis/dashboard.grafana.app/v2/namespaces/default/dashboards?limit=1 "));
    assert!(requests[1].starts_with(
        "GET /apis/dashboard.grafana.app/v2/namespaces/default/dashboards?limit=1&continue=page+two "
    ));
}

#[test]
fn app_platform_list_rejects_malformed_continuation_metadata() {
    for metadata in [r#"{"continue":42}"#, "[]", r#"{"continue":null}"#] {
        let response = format!(
            r#"{{"apiVersion":"dashboard.grafana.app/v2","kind":"DashboardList","items":[],"metadata":{metadata}}}"#
        );
        let (base_url, _, handle) =
            sequence_server_or_skip!(vec![http_response("200 OK", &response)]);
        let api = build_test_api(base_url);
        let resource = AppPlatformResource::new(
            "dashboard.grafana.app",
            AppPlatformApiVersion::V2,
            "dashboards",
            "Dashboard",
        );
        let result = api.app_platform().list_all(resource, "default", Some(1));
        handle.join().unwrap();
        assert!(result.unwrap_err().to_string().contains("metadata"));
    }
}

#[test]
fn app_platform_list_rejects_an_item_with_the_wrong_kind() {
    let responses = vec![http_response(
        "200 OK",
        r#"{"apiVersion":"dashboard.grafana.app/v2","kind":"DashboardList","items":[{"apiVersion":"dashboard.grafana.app/v2","kind":"Folder","metadata":{"name":"cpu","namespace":"default"}}],"metadata":{}}"#,
    )];
    let (base_url, _requests, handle) = sequence_server_or_skip!(responses);
    let api = build_test_api(base_url);
    let resource = AppPlatformResource::new(
        "dashboard.grafana.app",
        AppPlatformApiVersion::V2,
        "dashboards",
        "Dashboard",
    );

    let error = api
        .app_platform()
        .list_all(resource, "default", None)
        .expect_err("collection items must match the requested resource kind");
    handle.join().unwrap();

    assert!(error.to_string().contains("kind"));
    assert!(error.to_string().contains("Dashboard"));
}

#[test]
fn app_platform_list_rejects_an_item_with_the_wrong_api_version() {
    let responses = vec![http_response(
        "200 OK",
        r#"{"apiVersion":"dashboard.grafana.app/v2","kind":"DashboardList","items":[{"apiVersion":"dashboard.grafana.app/v1","kind":"Dashboard","metadata":{"name":"cpu","namespace":"default"}}],"metadata":{}}"#,
    )];
    let (base_url, _requests, handle) = sequence_server_or_skip!(responses);
    let api = build_test_api(base_url);
    let resource = AppPlatformResource::new(
        "dashboard.grafana.app",
        AppPlatformApiVersion::V2,
        "dashboards",
        "Dashboard",
    );

    let error = api
        .app_platform()
        .list_all(resource, "default", None)
        .expect_err("collection items must match the requested API version");
    handle.join().unwrap();

    assert!(error.to_string().contains("apiVersion"));
    assert!(error.to_string().contains("dashboard.grafana.app/v2"));
}

#[test]
fn app_platform_list_rejects_an_item_from_another_namespace() {
    let responses = vec![http_response(
        "200 OK",
        r#"{"apiVersion":"dashboard.grafana.app/v2","kind":"DashboardList","items":[{"apiVersion":"dashboard.grafana.app/v2","kind":"Dashboard","metadata":{"name":"cpu","namespace":"other"}}],"metadata":{}}"#,
    )];
    let (base_url, _requests, handle) = sequence_server_or_skip!(responses);
    let api = build_test_api(base_url);
    let resource = AppPlatformResource::new(
        "dashboard.grafana.app",
        AppPlatformApiVersion::V2,
        "dashboards",
        "Dashboard",
    );

    let error = api
        .app_platform()
        .list_all(resource, "default", None)
        .expect_err("collection items must stay in the requested namespace");
    handle.join().unwrap();

    assert!(error.to_string().contains("namespace"));
    assert!(error.to_string().contains("default"));
}

#[test]
fn app_platform_get_rejects_a_different_resource_name() {
    let responses = vec![http_response(
        "200 OK",
        r#"{"apiVersion":"dashboard.grafana.app/v2","kind":"Dashboard","metadata":{"name":"memory","namespace":"default"}}"#,
    )];
    let (base_url, _requests, handle) = sequence_server_or_skip!(responses);
    let api = build_test_api(base_url);
    let resource = AppPlatformResource::new(
        "dashboard.grafana.app",
        AppPlatformApiVersion::V2,
        "dashboards",
        "Dashboard",
    );

    let error = api
        .app_platform()
        .get(resource, "default", "cpu")
        .expect_err("get must validate the requested resource name");
    handle.join().unwrap();

    assert!(error.to_string().contains("metadata.name"));
    assert!(error.to_string().contains("cpu"));
}

#[test]
fn app_platform_history_rejects_a_different_resource_name() {
    let responses = vec![http_response(
        "200 OK",
        r#"{"apiVersion":"dashboard.grafana.app/v1","kind":"DashboardList","items":[{"apiVersion":"dashboard.grafana.app/v1","kind":"Dashboard","metadata":{"name":"memory","namespace":"default"}}],"metadata":{}}"#,
    )];
    let (base_url, _requests, handle) = sequence_server_or_skip!(responses);
    let api = build_test_api(base_url);
    let resource = AppPlatformResource::new(
        "dashboard.grafana.app",
        AppPlatformApiVersion::V1,
        "dashboards",
        "Dashboard",
    );

    let error = api
        .app_platform()
        .list_history(resource, "default", "cpu", None)
        .expect_err("history must validate the selected resource name");
    handle.join().unwrap();

    assert!(error.to_string().contains("metadata.name"));
    assert!(error.to_string().contains("cpu"));
}

#[test]
fn app_platform_get_and_history_use_resource_version_contract() {
    let responses = vec![
        http_response(
            "200 OK",
            r#"{"apiVersion":"dashboard.grafana.app/v1","kind":"Dashboard","metadata":{"name":"cpu-main","namespace":"default","resourceVersion":"9"}}"#,
        ),
        http_response(
            "200 OK",
            r#"{"apiVersion":"dashboard.grafana.app/v1","kind":"DashboardList","items":[{"apiVersion":"dashboard.grafana.app/v1","kind":"Dashboard","metadata":{"name":"cpu-main","namespace":"default","resourceVersion":"8"}},{"apiVersion":"dashboard.grafana.app/v1","kind":"Dashboard","metadata":{"name":"cpu-main","namespace":"default","resourceVersion":"9"}}],"metadata":{}}"#,
        ),
        http_response(
            "200 OK",
            r#"{"apiVersion":"dashboard.grafana.app/v1","kind":"Dashboard","metadata":{"name":"cpu-main","namespace":"default","resourceVersion":"8"}}"#,
        ),
    ];
    let (base_url, requests, handle) = sequence_server_or_skip!(responses);
    let api = build_test_api(base_url);
    let resource = AppPlatformResource::new(
        "dashboard.grafana.app",
        AppPlatformApiVersion::V1,
        "dashboards",
        "Dashboard",
    );
    let client = api.app_platform();

    let current = client.get(resource, "default", "cpu-main").unwrap();
    let history = client
        .list_history(resource, "default", "cpu-main", Some(100))
        .unwrap();
    let historical = client
        .get_at_resource_version(resource, "default", "cpu-main", "8")
        .unwrap();

    handle.join().unwrap();

    assert_eq!(current["metadata"]["resourceVersion"], "9");
    assert_eq!(history.len(), 2);
    assert_eq!(historical["metadata"]["resourceVersion"], "8");
    let requests = requests.lock().unwrap().clone();
    assert!(requests[0]
        .starts_with("GET /apis/dashboard.grafana.app/v1/namespaces/default/dashboards/cpu-main "));
    assert!(requests[1].starts_with(
        "GET /apis/dashboard.grafana.app/v1/namespaces/default/dashboards?fieldSelector=metadata.name%3Dcpu-main&labelSelector=grafana.app%2Fget-history%3Dtrue&limit=100 "
    ));
    assert!(requests[2].starts_with(
        "GET /apis/dashboard.grafana.app/v1/namespaces/default/dashboards/cpu-main?resourceVersion=8 "
    ));
}

#[test]
fn dashboard_resource_client_lists_and_updates_folders() {
    let responses = vec![
        http_response("200 OK", r#"[{"uid":"ops","title":"Operations"}]"#),
        http_response("200 OK", "[]"),
        http_response("200 OK", r#"{"uid":"ops","title":"Operations"}"#),
    ];
    let (base_url, requests, handle) = sequence_server_or_skip!(responses);
    let api = build_test_api(base_url);
    let dashboard = api.dashboard();

    let folders = dashboard.list_folders().unwrap();
    let updated = dashboard
        .update_folder_request(
            "ops",
            &serde_json::json!({"title":"Operations","parentUid":"root"})
                .as_object()
                .unwrap()
                .clone(),
        )
        .unwrap();

    handle.join().unwrap();

    assert_eq!(folders.len(), 1);
    assert_eq!(folders[0]["uid"], "ops");
    assert_eq!(updated["uid"], "ops");

    let requests = requests.lock().unwrap().clone();
    assert_eq!(requests.len(), 3);
    assert!(requests[0].starts_with("GET /api/folders?limit=1000&page=1 "));
    assert!(requests[1].contains("parentUid=ops"));
    assert!(requests[2].starts_with("PUT /api/folders/ops "));
}

#[test]
fn datasource_resource_client_crud_requests() {
    let responses = vec![
        http_response(
            "200 OK",
            r#"{"datasource":{"uid":"prom-main","name":"Prometheus"},"id":1,"name":"Prometheus"}"#,
        ),
        http_response(
            "200 OK",
            r#"{"uid":"prom-main","name":"Prometheus Updated"}"#,
        ),
        http_response("200 OK", r#"{"status":"deleted"}"#),
    ];
    let (base_url, requests, handle) = sequence_server_or_skip!(responses);
    let api = build_test_api(base_url);
    let datasource = DatasourceResourceClient::new(api.http_client());

    let created = datasource
        .create_datasource(
            &serde_json::json!({"uid":"prom-main","name":"Prometheus"})
                .as_object()
                .unwrap()
                .clone(),
        )
        .unwrap();
    let updated = datasource
        .update_datasource_by_uid(
            "prom-main",
            &serde_json::json!({"uid":"prom-main","name":"Prometheus Updated"})
                .as_object()
                .unwrap()
                .clone(),
        )
        .unwrap();
    let deleted = datasource.delete_datasource_by_uid("prom-main").unwrap();

    handle.join().unwrap();

    assert_eq!(created["datasource"]["uid"], "prom-main");
    assert_eq!(updated["name"], "Prometheus Updated");
    assert_eq!(deleted["status"], "deleted");

    let requests = requests.lock().unwrap().clone();
    assert_eq!(requests.len(), 3);
    assert!(requests[0].starts_with("POST /api/datasources "));
    assert!(requests[1].starts_with("PUT /api/datasources/uid/prom-main "));
    assert!(requests[2].starts_with("DELETE /api/datasources/uid/prom-main "));
}

#[test]
fn datasource_resource_client_propagates_uid_update_error_without_id_fallback() {
    let responses = vec![http_response("404 Not Found", r#"{"message":"Not found"}"#)];
    let (base_url, requests, handle) = sequence_server_or_skip!(responses);
    let api = build_test_api(base_url);
    let datasource = DatasourceResourceClient::new(api.http_client());

    let error = datasource
        .update_datasource_by_uid(
            "prom-main",
            &serde_json::json!({"uid":"prom-main","name":"Prometheus Updated"})
                .as_object()
                .unwrap()
                .clone(),
        )
        .expect_err("UID update failure must propagate");

    handle.join().unwrap();

    assert_eq!(error.status_code(), Some(404));
    let requests = requests.lock().unwrap().clone();
    assert_eq!(requests.len(), 1);
    assert!(requests[0].starts_with("PUT /api/datasources/uid/prom-main "));
}

#[test]
fn datasource_resource_client_propagates_uid_delete_error_without_id_fallback() {
    let responses = vec![http_response("404 Not Found", r#"{"message":"Not found"}"#)];
    let (base_url, requests, handle) = sequence_server_or_skip!(responses);
    let api = build_test_api(base_url);
    let datasource = DatasourceResourceClient::new(api.http_client());

    let error = datasource
        .delete_datasource_by_uid("prom-main")
        .expect_err("UID delete failure must propagate");

    handle.join().unwrap();

    assert_eq!(error.status_code(), Some(404));
    let requests = requests.lock().unwrap().clone();
    assert_eq!(requests.len(), 1);
    assert!(requests[0].starts_with("DELETE /api/datasources/uid/prom-main "));
}

#[test]
fn datasource_resource_client_lists_orgs_current_org_and_creates_org() {
    let responses = vec![
        http_response("200 OK", r#"{"id":7,"name":"Main Org."}"#),
        http_response(
            "200 OK",
            r#"[{"id":1,"name":"Alpha"},{"id":2,"name":"Beta"}]"#,
        ),
        http_response("200 OK", r#"{"orgId":9,"name":"Gamma"}"#),
    ];
    let (base_url, requests, handle) = sequence_server_or_skip!(responses);
    let api = build_test_api(base_url);
    let datasource = api.datasource();

    let current_org = datasource.fetch_current_org().unwrap();
    let orgs = datasource.list_orgs().unwrap();
    let created = datasource.create_org("Gamma").unwrap();

    handle.join().unwrap();

    assert_eq!(current_org["id"], 7);
    assert_eq!(current_org["name"], "Main Org.");
    assert_eq!(orgs.len(), 2);
    assert_eq!(orgs[0]["name"], "Alpha");
    assert_eq!(orgs[1]["name"], "Beta");
    assert_eq!(created["orgId"], 9);
    assert_eq!(created["name"], "Gamma");

    let requests = requests.lock().unwrap().clone();
    assert_eq!(requests.len(), 3);
    assert!(requests[0].starts_with("GET /api/org "));
    assert!(requests[1].starts_with("GET /api/orgs "));
    assert!(requests[2].starts_with("POST /api/orgs "));
    assert!(requests[2].contains("\"name\":\"Gamma\""));
}

#[test]
fn alerting_resource_client_deletes_policies_and_resources() {
    let responses = vec![
        http_response("200 OK", r#"{"status":"deleted"}"#),
        http_response("200 OK", r#"{"status":"deleted"}"#),
        http_response("200 OK", r#"{"status":"deleted"}"#),
        http_response("200 OK", r#"{"status":"deleted"}"#),
    ];
    let (base_url, requests, handle) = sequence_server_or_skip!(responses);
    let api = build_test_api(base_url);
    let alerting = AlertingResourceClient::new(api.http_client());

    let alert_rule = alerting.delete_alert_rule("cpu-high").unwrap();
    let contact_point = alerting.delete_contact_point("cp-main").unwrap();
    let mute_timing = alerting.delete_mute_timing("off-hours").unwrap();
    let policies = alerting.delete_notification_policies().unwrap();

    handle.join().unwrap();

    assert_eq!(alert_rule["status"], "deleted");
    assert_eq!(contact_point["status"], "deleted");
    assert_eq!(mute_timing["status"], "deleted");
    assert_eq!(policies["status"], "deleted");

    let requests = requests.lock().unwrap().clone();
    assert_eq!(requests.len(), 4);
    assert!(requests[0].starts_with("DELETE /api/v1/provisioning/alert-rules/cpu-high "));
    assert!(requests[1].starts_with("DELETE /api/v1/provisioning/contact-points/cp-main "));
    assert!(requests[2].starts_with("DELETE /api/v1/provisioning/mute-timings/off-hours"));
    assert!(requests[3].starts_with("DELETE /api/v1/provisioning/policies "));
}

#[test]
fn datasource_resource_client_lists_datasources() {
    let responses = vec![http_response(
        "200 OK",
        r#"[{"uid":"prom-main","name":"Prometheus"}]"#,
    )];
    let (base_url, requests, handle) = sequence_server_or_skip!(responses);
    let api = build_test_api(base_url);
    let datasource = api.datasource();

    let items = datasource.list_datasources().unwrap();

    handle.join().unwrap();

    assert_eq!(items.len(), 1);
    assert_eq!(items[0]["uid"], "prom-main");

    let requests = requests.lock().unwrap().clone();
    assert_eq!(requests.len(), 1);
    assert!(requests[0].starts_with("GET /api/datasources "));
}
