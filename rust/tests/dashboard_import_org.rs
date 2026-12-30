use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::process::{Command, Output};
use std::sync::mpsc;
use std::time::Duration;

fn run_dashboard(
    command: &str,
    routed: bool,
    flags: &[&str],
    selected_org: i64,
) -> (Output, Vec<String>) {
    let tmp = tempfile::tempdir().unwrap();
    let raw = tmp.path().join("orgs/org_2/raw");
    std::fs::create_dir_all(&raw).unwrap();
    std::fs::write(
        raw.join("cpu.json"),
        r#"{"dashboard":{"uid":"cpu","title":"Saved","schemaVersion":39,"panels":[]},"meta":{}}"#,
    )
    .unwrap();
    std::fs::write(
        raw.join("index.json"),
        r#"[{"uid":"cpu","title":"Saved","path":"cpu.json","format":"grafana-web-import-preserve-uid","org":"ops","orgId":"2"}]"#,
    )
    .unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    listener.set_nonblocking(true).unwrap();
    let (done, finished) = mpsc::channel::<()>();
    let server = std::thread::spawn(move || {
        let mut calls = Vec::new();
        loop {
            let mut stream = match listener.accept() {
                Ok((stream, _)) => stream,
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    match finished.recv_timeout(Duration::from_millis(5)) {
                        Err(mpsc::RecvTimeoutError::Timeout) => continue,
                        _ => return calls,
                    }
                }
                Err(e) => panic!("{e}"),
            };
            stream.set_nonblocking(false).unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let mut reader = BufReader::new(&stream);
            let mut lines = reader.by_ref().lines();
            let request = lines.next().unwrap().unwrap();
            let headers = lines
                .map(Result::unwrap)
                .take_while(|s| !s.is_empty())
                .map(|s| s.to_ascii_lowercase())
                .collect::<Vec<_>>();
            if let Some(len) = headers
                .iter()
                .find_map(|s| s.strip_prefix("content-length: "))
            {
                reader
                    .read_exact(&mut vec![0; len.parse().unwrap()])
                    .unwrap();
            }
            let mut parts = request.split_whitespace();
            let method = parts.next().unwrap();
            let path = parts.next().unwrap().split('?').next().unwrap();
            calls.push(format!("{method} {path}"));
            if path != "/api/orgs" {
                assert!(
                    headers.iter().any(|s| s == "x-grafana-org-id: 2"),
                    "{request}"
                );
            }
            let org = format!(r#"{{"id":{selected_org},"name":"ops"}}"#);
            let body = match path {
                "/api/orgs" => r#"[{"id":2,"name":"ops"}]"#,
                "/api/org" => &org,
                "/api/search" | "/api/datasources" | "/api/plugins" => "[]",
                "/api/dashboards/uid/cpu" => {
                    r#"{"dashboard":{"uid":"cpu","id":4,"title":"Current","version":3,"schemaVersion":39,"panels":[]},"meta":{}}"#
                }
                "/api/dashboards/db" => r#"{"id":4,"uid":"cpu","status":"success","version":4}"#,
                _ => panic!("unexpected {request}"),
            };
            write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
        }
    });
    let mut cli = Command::new(env!("CARGO_BIN_EXE_grafana-util"));
    cli.current_dir(tmp.path())
        .env_clear()
        .env("HOME", tmp.path())
        .args([
            "dashboard",
            command,
            if routed { "orgs" } else { "orgs/org_2/raw" },
        ])
        .args([
            "--url",
            &url,
            "--basic-user",
            "test",
            "--basic-password",
            "test",
        ]);
    if routed {
        cli.arg("--use-export-org");
    } else {
        cli.args(["--org-id", "2"]);
    }
    let output = cli.args(flags).output().unwrap();
    drop(done);
    (output, server.join().unwrap())
}

#[test]
fn restore_rejects_wrong_org_before_reading_or_writing_dashboards() {
    for routed in [false, true] {
        for flags in [&["--json"][..], &["--yes"]] {
            let (out, calls) = run_dashboard("restore", routed, flags, 1);
            let error = String::from_utf8_lossy(&out.stderr);
            assert!(
                !out.status.success() && error.contains("requested organization 2"),
                "{routed} {flags:?} {calls:?}: {out:?}"
            );
            assert!(calls
                .iter()
                .all(|s| matches!(s.as_str(), "GET /api/orgs" | "GET /api/org")));
        }
    }
}

#[test]
fn routed_restore_returns_one_fingerprint_and_rejects_stale_apply() {
    for flags in [&["--json"][..], &[], &["--output-format", "text"]] {
        let (out, calls) = run_dashboard("restore", true, flags, 2);
        assert!(out.status.success(), "{calls:?}: {out:?}");
        assert!(calls.iter().all(|s| s.starts_with("GET ")));
        assert!(calls.iter().any(|s| s == "GET /api/dashboards/uid/cpu"));
        let stderr = String::from_utf8_lossy(&out.stderr);
        let tokens: Vec<_> = stderr
            .lines()
            .filter_map(|line| line.strip_prefix("Preview fingerprint: "))
            .collect();
        assert_eq!(tokens.len(), 1, "{stderr}");
        assert_eq!(tokens[0].len(), 64);
        if flags == ["--json"] {
            let preview: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
            assert_eq!(preview["ifMatch"], tokens[0]);
        }
    }
    let (out, calls) = run_dashboard(
        "restore",
        true,
        &["--yes", "--if-match", &"0".repeat(64)],
        2,
    );
    assert!(!out.status.success());
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("changed after preview"),
        "{out:?}"
    );
    assert!(calls.iter().all(|s| s.starts_with("GET ")));
}

#[test]
fn restore_writes_only_after_verifying_selected_org() {
    for routed in [false, true] {
        let (out, calls) = run_dashboard("restore", routed, &["--yes"], 2);
        assert!(out.status.success(), "{calls:?}: {out:?}");
        assert!(calls.iter().any(|s| s == "GET /api/org"), "{calls:?}");
        assert_eq!(calls.last().unwrap(), "POST /api/dashboards/db");
    }
}

#[test]
fn import_overwrite_writes_unless_explicitly_previewed() {
    for routed in [false, true] {
        let (out, calls) =
            run_dashboard("import", routed, &["--overwrite", "--dry-run", "--json"], 2);
        assert!(out.status.success(), "{calls:?}: {out:?}");
        let preview: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        assert!(preview["ifMatch"].is_string());
        assert!(
            calls.iter().any(|s| s == "GET /api/dashboards/uid/cpu"),
            "{calls:?}"
        );
        assert!(calls.iter().all(|s| s.starts_with("GET ")), "{calls:?}");

        for flags in [&["--overwrite"][..], &["--overwrite", "--yes"]] {
            let (out, calls) = run_dashboard("import", routed, flags, 2);
            assert!(out.status.success(), "{calls:?}: {out:?}");
            assert_eq!(calls.last().unwrap(), "POST /api/dashboards/db");
        }
        for flags in [
            &["--overwrite", "--json"][..],
            &["--overwrite", "--table"],
            &["--overwrite", "--output-format", "text"],
            &["--overwrite", "--list-columns"],
            &["--overwrite", "--update-existing-only"],
            &["--replace-existing"],
        ] {
            let (out, calls) = run_dashboard("import", routed, flags, 2);
            assert!(!out.status.success(), "{flags:?}: {out:?}");
            assert!(calls.is_empty(), "{flags:?}: {calls:?}");
        }
    }
    let (out, calls) = run_dashboard("import", true, &["--overwrite", "--create-missing-orgs"], 2);
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("--yes"));
    assert!(calls.is_empty());
}
