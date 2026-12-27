use serde_json::{json, Value};
use std::{
    io::{BufRead, BufReader, Write},
    net::TcpListener,
    process::Command,
};

fn check_json(domain: &str, filename: &str, local: Value, remote: Value, options: &[&str]) {
    let tmp = tempfile::tempdir().unwrap();
    if domain == "datasource" {
        std::fs::write(tmp.path().join("export-metadata.json"),json!({
            "kind":"grafana-utils-datasource-export-index","schemaVersion":1,"datasourceCount":1,
            "variant":"root","resource":"datasource","scopeKind":"org-root","datasourcesFile":filename
        }).to_string()).unwrap();
    }
    let file = tmp.path().join(filename);
    std::fs::write(&file, local.to_string()).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut reader = BufReader::new(&stream);
        let mut line = String::new();
        loop {
            line.clear();
            if reader.read_line(&mut line).unwrap() == 0 || line == "\r\n" {
                break;
            }
        }
        let body = remote.to_string();
        write!(stream,"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",body.len()).unwrap();
    });
    let out = Command::new(env!("CARGO_BIN_EXE_grafana-util"))
        .current_dir(tmp.path())
        .args([
            domain,
            "diff",
            ".",
            "--url",
            &url,
            "--token",
            "test-token",
            "--output-format",
            "json",
        ])
        .args(options)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    server.join().unwrap();
    let doc: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(doc["summary"]["same"], 1);
    assert_eq!(std::fs::read_to_string(file).unwrap(), local.to_string());
}

#[test]
fn dashboard_match_after_datasource_mapping() {
    let local = json!({"uid":"cpu","title":"CPU","version":1,"panels":[
        {"datasource":{"uid":"old","type":"prometheus"},"targets":[{"expr":"old"}]},
        {"datasource":{"uid":"$ds","type":"prometheus"}}
    ]});
    let mut live = local.clone();
    live["panels"][0]["datasource"]["uid"] = json!("new");
    live["version"] = json!(2);
    check_json(
        "dashboard",
        "cpu.json",
        local,
        json!({"dashboard":live,"meta":{}}),
        &["--map-datasource", "old=new", "--ignore-version"],
    );
}

#[test]
fn alert_match_is_one_json_document() {
    let policy = json!({"receiver":"root"});
    check_json(
        "alert",
        "policy.json",
        json!({"kind":"grafana-notification-policies","apiVersion":1,"spec":policy}),
        policy,
        &[],
    );
}

#[test]
fn datasource_match_is_one_json_document() {
    let source = json!([{"uid":"metrics","name":"Metrics","type":"prometheus","url":"http://example.invalid","access":"proxy","isDefault":false}]);
    check_json(
        "datasource",
        "datasources.json",
        source.clone(),
        source,
        &[],
    );
}
