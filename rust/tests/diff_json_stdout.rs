use serde_json::{json, Value};
use std::{
    io::{BufRead, BufReader, Write},
    net::TcpListener,
    process::Command,
};

fn check_json(domain: &str, filename: &str, local: Value, remote: Value, options: &[&str]) {
    check_json_result(domain, filename, local, remote, options, 0, "same");
}

fn check_json_result(
    domain: &str,
    filename: &str,
    local: Value,
    remote: Value,
    options: &[&str],
    expected_exit: i32,
    summary_key: &str,
) {
    let out = run_diff(
        domain,
        filename,
        &local.to_string(),
        200,
        &remote.to_string(),
        options,
    );
    assert_eq!(
        out.status.code(),
        Some(expected_exit),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let doc: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(doc["summary"][summary_key], 1);
}

fn run_diff(
    domain: &str,
    filename: &str,
    local: &str,
    status: u16,
    body: &str,
    options: &[&str],
) -> std::process::Output {
    let tmp = tempfile::tempdir().unwrap();
    if domain == "datasource" {
        std::fs::write(tmp.path().join("export-metadata.json"),json!({
            "kind":"grafana-utils-datasource-export-index","schemaVersion":1,"datasourceCount":1,
            "variant":"root","resource":"datasource","scopeKind":"org-root","datasourcesFile":filename
        }).to_string()).unwrap();
    }
    let file = tmp.path().join(filename);
    std::fs::write(&file, local).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let url = format!("http://{addr}");
    let body = body.to_owned();
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut reader = BufReader::new(&stream);
        let mut line = String::new();
        loop {
            line.clear();
            if reader.read_line(&mut line).unwrap() == 0 {
                return false;
            }
            if line == "\r\n" {
                break;
            }
        }
        write!(stream,"HTTP/1.1 {status} Fixture\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",body.len()).unwrap();
        true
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
    if domain == "dashboard" {
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(stderr.contains("selected=raw"), "{stderr}");
        if options.contains(&"auto") || !options.contains(&"--input-format") {
            assert!(stderr.contains("input=auto"), "{stderr}");
            assert!(stderr.contains("Dashboard diff routing:"), "{stderr}");
        } else {
            assert!(!stderr.contains("input=auto"), "{stderr}");
        }
    }
    // Local validation can fail before the CLI makes a request.
    if !server.is_finished() {
        drop(std::net::TcpStream::connect(addr));
    }
    let requested = server.join().unwrap();
    if serde_json::from_str::<Value>(local).is_ok() {
        assert!(requested, "{}", String::from_utf8_lossy(&out.stderr));
    }
    assert_eq!(std::fs::read_to_string(file).unwrap(), local);
    out
}

#[test]
fn dashboard_difference_exits_one_with_json_report() {
    check_json_result(
        "dashboard",
        "cpu.json",
        json!({"uid":"cpu","title":"Local"}),
        json!({"dashboard":{"uid":"cpu","title":"Remote"},"meta":{}}),
        &["--input-format", "raw"],
        1,
        "different",
    );
}

#[test]
fn dashboard_diff_input_errors_exit_two_without_json_report() {
    let tmp = tempfile::tempdir().unwrap();
    std::fs::write(tmp.path().join("invalid.json"), "{ invalid json").unwrap();
    for path in ["missing", "invalid.json"] {
        let out = Command::new(env!("CARGO_BIN_EXE_grafana-util"))
            .current_dir(tmp.path())
            .args([
                "dashboard",
                "diff",
                path,
                "--url",
                "http://127.0.0.1:1",
                "--token",
                "test-token",
                "--output-format",
                "json",
                "--input-format",
                "raw",
            ])
            .output()
            .unwrap();
        assert_eq!(
            out.status.code(),
            Some(2),
            "{path}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(
            out.stdout.is_empty(),
            "{path}: {}",
            String::from_utf8_lossy(&out.stdout)
        );
        assert!(!out.stderr.is_empty(), "{path}: missing diagnostic");
    }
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
        local.clone(),
        json!({"dashboard":live.clone(),"meta":{}}),
        &["--map-datasource", "old=new", "--ignore-version"],
    );
    for format in ["raw", "auto"] {
        check_json(
            "dashboard",
            "cpu.json",
            local.clone(),
            json!({"dashboard":live,"meta":{}}),
            &[
                "--map-datasource",
                "old=new",
                "--ignore-version",
                "--input-format",
                format,
            ],
        );
    }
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

#[test]
fn alert_and_datasource_differences_exit_one_with_json_report() {
    for (domain, file, local, changed) in diff_cases() {
        for (remote, key) in [(changed, "different"), (json!([]), "missingRemote")] {
            check_json_result(domain, file, local.clone(), remote, &[], 1, key);
        }
    }
}

fn diff_cases() -> [(&'static str, &'static str, Value, Value); 2] {
    [
        (
            "alert",
            "mute.json",
            json!({"kind":"grafana-mute-timing","apiVersion":1,
                "spec":{"name":"weekend","time_intervals":[]}}),
            json!([{"name":"weekend","time_intervals":[{"weekdays":["sunday"]}]}]),
        ),
        (
            "datasource",
            "datasources.json",
            json!([{"uid":"metrics","name":"Metrics","type":"prometheus","url":"http://local.invalid"}]),
            json!([{"uid":"metrics","name":"Metrics","type":"prometheus","url":"http://remote.invalid"}]),
        ),
    ]
}

#[test]
fn alert_and_datasource_diff_errors_exit_two_without_json_report() {
    for (domain, file, local, _) in diff_cases() {
        let corrupt = run_diff(domain, file, "{", 200, "[]", &[]);
        assert_eq!(corrupt.status.code(), Some(2));
        assert!(corrupt.stdout.is_empty());
        assert!(!corrupt.stderr.is_empty());
        for (status, body) in [
            (403, "{}"),
            (500, "{}"),
            (200, "{}"),
            (200, "[{}]"),
            (200, "[false]"),
            (200, "{"),
            (200, ""),
        ] {
            let out = run_diff(domain, file, &local.to_string(), status, body, &[]);
            assert_eq!(
                out.status.code(),
                Some(2),
                "{domain} {status} {body:?}: {}",
                String::from_utf8_lossy(&out.stderr)
            );
            assert!(out.stdout.is_empty());
            assert!(!out.stderr.is_empty());
        }
    }
}
