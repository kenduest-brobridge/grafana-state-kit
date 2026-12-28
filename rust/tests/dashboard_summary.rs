use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::process::Command;
use std::sync::mpsc;
use std::time::Duration;

fn summary(org_status: u16, replies: &[u16]) -> (std::process::Output, usize) {
    let dir = tempfile::tempdir().unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    listener.set_nonblocking(true).unwrap();
    let (done, finished) = mpsc::channel::<()>();
    let replies = replies.to_vec();
    let server = std::thread::spawn(move || {
        let mut calls = 0;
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
            // On macOS the accepted socket can inherit the listener's nonblocking mode.
            stream.set_nonblocking(false).unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let mut lines = BufReader::new(&stream).lines();
            let request = lines.next().unwrap().unwrap();
            for line in lines {
                if line.unwrap().is_empty() {
                    break;
                }
            }
            let route = request
                .split_whitespace()
                .nth(1)
                .unwrap()
                .split('?')
                .next()
                .unwrap();
            let (code, body) = match route {
                "/api/search" => (200, r#"[{"uid":"cpu","title":"CPU","type":"dash-db"}]"#),
                "/api/datasources" => (200, "[]"),
                "/api/org" => (org_status, r#"{"id":7,"name":"ops"}"#),
                "/api/dashboards/uid/cpu" => {
                    let code = replies.get(calls).copied().unwrap_or(500);
                    calls += 1;
                    (
                        code,
                        r#"{"dashboard":{"uid":"cpu","title":"CPU","panels":[]},"meta":{}}"#,
                    )
                }
                _ => panic!("unexpected {request}"),
            };
            write!(stream, "HTTP/1.1 {code} response\r\nRetry-After: 0\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
        }
    });
    let out = Command::new(env!("CARGO_BIN_EXE_grafana-util"))
        .current_dir(dir.path())
        .args([
            "dashboard",
            "summary",
            "--url",
            &url,
            "--token",
            "test-token",
            "--concurrency",
            "2",
        ])
        .output()
        .unwrap();
    drop(done);
    (out, server.join().unwrap())
}

#[test]
fn summary_fetch_shares_one_retry_budget() {
    let (out, calls) = summary(200, &[429, 429, 503, 200]);
    assert_eq!(calls, 3);
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("503"));
    let (out, calls) = summary(200, &[503, 429, 200]);
    assert_eq!(calls, 3);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn summary_does_not_invent_an_org_after_forbidden() {
    let (out, calls) = summary(403, &[200]);
    assert_eq!(calls, 0);
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("403"));
}
