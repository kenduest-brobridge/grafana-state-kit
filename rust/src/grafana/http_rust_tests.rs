//! HTTP transport unit tests.
//! Checks client construction behavior and can be extended for request/URL building
//! contract coverage.
use super::{JsonHttpClient, JsonHttpClientConfig};
use crate::common::GrafanaCliError;
use reqwest::Method;
use serde_json::json;
use std::io::ErrorKind;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::thread;
use std::time::Duration;

fn rate_limit_requests(
    method: Method,
    statuses: &[u16],
    retry_after: &str,
    single: bool,
) -> (usize, Option<u16>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    listener.set_nonblocking(true).unwrap();
    let statuses = statuses.to_vec();
    let retry_after = retry_after.to_string();
    let (done, finished) = std::sync::mpsc::channel();
    let server = thread::spawn(move || {
        let mut count = 0;
        loop {
            match listener.accept() {
                Ok((mut stream, _)) => {
                    // On macOS the accepted socket can inherit nonblocking mode.
                    stream.set_nonblocking(false).unwrap();
                    stream
                        .set_read_timeout(Some(Duration::from_secs(3)))
                        .unwrap();
                    let mut request = std::io::BufReader::new(&stream);
                    let mut line = String::new();
                    loop {
                        line.clear();
                        if std::io::BufRead::read_line(&mut request, &mut line).unwrap() == 0
                            || line == "\r\n"
                        {
                            break;
                        }
                    }
                    let status = statuses[count.min(statuses.len() - 1)];
                    count += 1;
                    write!(stream, "HTTP/1.1 {status} response\r\nRetry-After: {retry_after}\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{{}}").unwrap();
                }
                Err(error) if error.kind() == ErrorKind::WouldBlock => {
                    if !matches!(
                        finished.recv_timeout(Duration::from_millis(5)),
                        Err(std::sync::mpsc::RecvTimeoutError::Timeout)
                    ) {
                        break;
                    }
                }
                Err(error) => panic!("accept: {error}"),
            }
        }
        count
    });
    let config = JsonHttpClientConfig {
        base_url: format!("http://{address}"),
        headers: vec![],
        timeout_secs: 3,
        verify_ssl: false,
    };
    let client = if single {
        JsonHttpClient::single_attempt(config, None)
    } else {
        JsonHttpClient::new(config)
    }
    .unwrap();
    let result = client.request_json(method, "/api/search", &[], None);
    done.send(()).unwrap();
    let status = match result {
        Ok(body) => {
            assert_eq!(body, Some(json!({})));
            None
        }
        Err(error) => Some(error.status_code().expect("expected HTTP error")),
    };
    (server.join().unwrap(), status)
}

#[test]
fn rate_limit_get_retries_are_bounded_and_writes_are_not_retried() {
    match TcpListener::bind("127.0.0.1:0") {
        Ok(listener) => drop(listener),
        Err(error) if error.kind() == ErrorKind::PermissionDenied => return,
        Err(error) => panic!("failed to bind test listener: {error}"),
    }
    assert_eq!(
        rate_limit_requests(Method::GET, &[429, 200], "0", false),
        (2, None)
    );
    assert_eq!(
        rate_limit_requests(Method::GET, &[429], "0", false),
        (3, Some(429))
    );
    assert_eq!(
        rate_limit_requests(Method::GET, &[429], "30", false),
        (1, Some(429))
    );
    assert_eq!(
        rate_limit_requests(Method::GET, &[429], "Wed, 21 Oct 2037 07:28:00 GMT", false),
        (1, Some(429))
    );
    assert_eq!(
        rate_limit_requests(Method::GET, &[429, 200], "0", true),
        (1, Some(429))
    );
    for method in [Method::POST, Method::PUT, Method::DELETE] {
        assert_eq!(
            rate_limit_requests(method, &[429, 200], "0", false),
            (1, Some(429))
        );
    }
    for status in [401, 403, 500, 503] {
        assert_eq!(
            rate_limit_requests(Method::GET, &[status, 200], "0", false),
            (1, Some(status))
        );
    }
}

#[test]
fn transport_failure_does_not_display_query_parameters() {
    let listener = match TcpListener::bind("127.0.0.1:0") {
        Ok(listener) => listener,
        Err(error) if error.kind() == ErrorKind::PermissionDenied => return,
        Err(error) => panic!("failed to bind test listener: {error}"),
    };
    let address = listener.local_addr().unwrap();
    let server = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut request = [0; 4096];
        stream.read_exact(&mut request[..1]).unwrap();
    });
    let client = JsonHttpClient::new(JsonHttpClientConfig {
        base_url: format!("http://{address}"),
        headers: vec![],
        timeout_secs: 3,
        verify_ssl: true,
    })
    .unwrap();
    let error = client
        .request_json(
            Method::GET,
            "/api/search",
            &[("query".into(), "TEST_SENTINEL".into())],
            None,
        )
        .unwrap_err();
    server.join().unwrap();
    assert!(matches!(error, GrafanaCliError::Http(_)));
    assert!(!error.to_string().contains("TEST_SENTINEL"));
    assert!(error.to_string().contains("/api/search"));
}

#[test]
fn client_builder_accepts_basic_config() {
    let client = JsonHttpClient::new(JsonHttpClientConfig {
        base_url: "http://127.0.0.1:3000".to_string(),
        headers: vec![("Authorization".to_string(), "Bearer token".to_string())],
        timeout_secs: 30,
        verify_ssl: false,
    });
    assert!(client.is_ok());
}

#[test]
fn build_url_reports_ipv4_like_dns_host_as_unknown_host() {
    let client = JsonHttpClient::new(JsonHttpClientConfig {
        base_url: "https://hostx.0.2.120:3000".to_string(),
        headers: Vec::new(),
        timeout_secs: 30,
        verify_ssl: false,
    })
    .unwrap();

    let url = client.build_url(
        "/api/org",
        &[("query".to_string(), "alerting rules".to_string())],
    );

    assert_eq!(
        url.unwrap_err().to_string(),
        "Unknown host hostx.0.2.120 for request path /api/org"
    );
}

#[test]
fn build_url_reports_numeric_suffix_dns_host_as_unknown_host() {
    let client = JsonHttpClient::new(JsonHttpClientConfig {
        base_url: "https://grafana.prod.1:3000".to_string(),
        headers: Vec::new(),
        timeout_secs: 30,
        verify_ssl: false,
    })
    .unwrap();

    let url = client.build_url("/api/org", &[]);

    assert_eq!(
        url.unwrap_err().to_string(),
        "Unknown host grafana.prod.1 for request path /api/org"
    );
}

#[test]
fn build_url_accepts_real_ipv4_host() {
    let client = JsonHttpClient::new(JsonHttpClientConfig {
        base_url: "https://192.0.2.10:3000".to_string(),
        headers: Vec::new(),
        timeout_secs: 30,
        verify_ssl: false,
    })
    .unwrap();

    let url = client.build_url("/api/org", &[]);

    assert_eq!(url.unwrap().as_str(), "https://192.0.2.10:3000/api/org");
}

#[test]
fn build_url_rejects_dot_segments_in_resource_routes() {
    let client = JsonHttpClient::new(JsonHttpClientConfig {
        base_url: "https://grafana.example.com/grafana".to_string(),
        headers: Vec::new(),
        timeout_secs: 5,
        verify_ssl: true,
    })
    .unwrap();
    for identity in [".", "..", "%2E", "%2e%2E", ".%2e", "%2E."] {
        let error = client
            .build_url(&format!("/api/dashboards/uid/{identity}"), &[])
            .unwrap_err();
        assert!(error.to_string().contains("dot segments"));
    }
    assert!(client
        .build_url("/api/dashboards/uid/normal.name", &[])
        .is_ok());
    assert!(client.build_url("/api/dashboards/uid/%252E", &[]).is_ok());
}

#[test]
fn client_builder_rejects_invalid_header_name_with_typed_error() {
    let result = JsonHttpClient::new(JsonHttpClientConfig {
        base_url: "http://127.0.0.1:3000".to_string(),
        headers: vec![("Bad Header".to_string(), "Bearer token".to_string())],
        timeout_secs: 30,
        verify_ssl: false,
    });

    let error = match result {
        Ok(_) => panic!("expected invalid header name error"),
        Err(error) => error,
    };

    assert!(matches!(error, GrafanaCliError::HeaderName { .. }));
    assert_eq!(error.to_string(), "Invalid header name: Bad Header");
}

#[test]
fn client_builder_rejects_invalid_header_value_with_typed_error() {
    let result = JsonHttpClient::new(JsonHttpClientConfig {
        base_url: "http://127.0.0.1:3000".to_string(),
        headers: vec![("Authorization".to_string(), "token\nnewline".to_string())],
        timeout_secs: 30,
        verify_ssl: false,
    });

    let error = match result {
        Ok(_) => panic!("expected invalid header value error"),
        Err(error) => error,
    };

    assert!(matches!(error, GrafanaCliError::HeaderValue { .. }));
    assert!(error
        .to_string()
        .starts_with("Invalid header value for Authorization:"));
}

#[test]
fn request_json_rejects_invalid_url_with_typed_error() {
    let client = JsonHttpClient::new(JsonHttpClientConfig {
        base_url: "http://[::1".to_string(),
        headers: Vec::new(),
        timeout_secs: 30,
        verify_ssl: false,
    })
    .unwrap();

    let error = client
        .request_json(Method::GET, "/api/search", &[], None)
        .unwrap_err();

    assert!(matches!(error, GrafanaCliError::Url { .. }));
    assert!(error
        .to_string()
        .starts_with("Invalid URL for request path /api/search: "));
}

#[test]
fn request_json_preserves_api_response_context() {
    let listener = match TcpListener::bind("127.0.0.1:0") {
        Ok(listener) => listener,
        Err(error) if error.kind() == ErrorKind::PermissionDenied => return,
        Err(error) => panic!("failed to bind test listener: {error}"),
    };
    let address = listener.local_addr().unwrap();
    let server = thread::spawn(move || {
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

        let response = b"HTTP/1.1 404 Not Found\r\nContent-Type: text/plain\r\nContent-Length: 9\r\nConnection: close\r\n\r\nnot found";
        stream.write_all(response).unwrap();
        let _ = stream.flush();
    });

    let client = JsonHttpClient::new(JsonHttpClientConfig {
        base_url: format!("http://{address}"),
        headers: vec![],
        timeout_secs: 30,
        verify_ssl: false,
    })
    .unwrap();

    let error = client
        .request_json(
            Method::GET,
            "/api/search",
            &[
                ("query".to_string(), "alerting rules".to_string()),
                ("folder".to_string(), "Ops/Prod".to_string()),
            ],
            None,
        )
        .unwrap_err();

    server.join().unwrap();

    match error {
        GrafanaCliError::ApiResponse {
            status_code,
            url,
            body,
        } => {
            assert_eq!(status_code, 404);
            assert_eq!(
                url,
                format!("http://{address}/api/search?query=alerting+rules&folder=Ops%2FProd")
            );
            assert_eq!(body, "not found");
        }
        other => panic!("expected ApiResponse error, got {other:?}"),
    }
}

#[test]
fn request_json_uses_reqwest_managed_accept_encoding_and_parses_success_json() {
    let listener = match TcpListener::bind("127.0.0.1:0") {
        Ok(listener) => listener,
        Err(error) if error.kind() == ErrorKind::PermissionDenied => return,
        Err(error) => panic!("failed to bind test listener: {error}"),
    };
    let address = listener.local_addr().unwrap();
    let server = thread::spawn(move || {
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

        let response = b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 11\r\nConnection: close\r\n\r\n{\"ok\":true}";
        stream.write_all(response).unwrap();
        let _ = stream.flush();

        String::from_utf8_lossy(&request).to_string()
    });

    let client = JsonHttpClient::new(JsonHttpClientConfig {
        base_url: format!("http://{address}"),
        headers: vec![],
        timeout_secs: 30,
        verify_ssl: false,
    })
    .unwrap();

    let body = client
        .request_json(Method::GET, "/api/search", &[], None)
        .unwrap()
        .unwrap();
    let request = server.join().unwrap();
    let normalized_request = request.to_ascii_lowercase();

    assert_eq!(body, json!({"ok": true}));
    assert!(normalized_request.contains("accept: application/json"));
    assert!(normalized_request.contains("accept-encoding:"));
    assert!(!normalized_request.contains("accept-encoding: identity"));
}

#[test]
fn request_json_treats_whitespace_success_body_as_empty() {
    let listener = match TcpListener::bind("127.0.0.1:0") {
        Ok(listener) => listener,
        Err(error) if error.kind() == ErrorKind::PermissionDenied => return,
        Err(error) => panic!("failed to bind test listener: {error}"),
    };
    let address = listener.local_addr().unwrap();
    let server = thread::spawn(move || {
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

        let response = b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 4\r\nConnection: close\r\n\r\n \n\t ";
        stream.write_all(response).unwrap();
        let _ = stream.flush();
    });

    let client = JsonHttpClient::new(JsonHttpClientConfig {
        base_url: format!("http://{address}"),
        headers: vec![],
        timeout_secs: 30,
        verify_ssl: false,
    })
    .unwrap();

    let body = client
        .request_json(Method::GET, "/api/search", &[], None)
        .unwrap();

    server.join().unwrap();
    assert_eq!(body, None);
}

#[test]
fn request_json_rejects_unresolved_redirects_and_not_modified() {
    for status in ["302 Found", "304 Not Modified", "307 Temporary Redirect"] {
        let listener = match TcpListener::bind("127.0.0.1:0") {
            Ok(listener) => listener,
            Err(error) if error.kind() == ErrorKind::PermissionDenied => return,
            Err(error) => panic!("failed to bind test listener: {error}"),
        };
        let address = listener.local_addr().unwrap();
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let mut request = [0_u8; 4096];
            assert!(stream.read(&mut request).unwrap() > 0);
            write!(
                stream,
                "HTTP/1.1 {status}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            )
            .unwrap();
        });
        let client = JsonHttpClient::new(JsonHttpClientConfig {
            base_url: format!("http://{address}"),
            headers: vec![],
            timeout_secs: 5,
            verify_ssl: false,
        })
        .unwrap();
        let result = client.request_json(Method::GET, "/api/search", &[], None);
        server.join().unwrap();
        let error = result.unwrap_err();
        assert_eq!(error.status_code().unwrap().to_string(), &status[..3]);
    }
}

#[test]
fn write_redirects_are_not_followed() {
    let listener = match TcpListener::bind("127.0.0.1:0") {
        Ok(listener) => listener,
        Err(error) if error.kind() == ErrorKind::PermissionDenied => return,
        Err(error) => panic!("failed to bind test listener: {error}"),
    };
    drop(listener);
    for status in [301, 302, 303, 307, 308] {
        for method in [Method::POST, Method::PUT, Method::PATCH, Method::DELETE] {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let address = listener.local_addr().unwrap();
            listener.set_nonblocking(true).unwrap();
            let (done, finished) = std::sync::mpsc::channel();
            let server = thread::spawn(move || {
                let mut count = 0;
                loop {
                    match listener.accept() {
                        Ok((mut stream, _)) => {
                            stream.set_nonblocking(false).unwrap();
                            stream
                                .set_read_timeout(Some(Duration::from_secs(3)))
                                .unwrap();
                            let mut request = [0; 4096];
                            assert!(stream.read(&mut request).unwrap() > 0);
                            count += 1;
                            write!(stream, "HTTP/1.1 {status} redirect\r\nLocation: /redirected\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").unwrap();
                        }
                        Err(error) if error.kind() == ErrorKind::WouldBlock => {
                            if !matches!(
                                finished.recv_timeout(Duration::from_millis(5)),
                                Err(std::sync::mpsc::RecvTimeoutError::Timeout)
                            ) {
                                break;
                            }
                        }
                        Err(error) => panic!("accept: {error}"),
                    }
                }
                count
            });
            let client = JsonHttpClient::new(JsonHttpClientConfig {
                base_url: format!("http://{address}"),
                headers: vec![],
                timeout_secs: 3,
                verify_ssl: false,
            })
            .unwrap();
            let result = client.request_json(method.clone(), "/api/write", &[], None);
            done.send(()).unwrap();
            assert_eq!(server.join().unwrap(), 1, "{method} {status}");
            assert_eq!(
                result.unwrap_err().status_code(),
                Some(status),
                "{method} {status}"
            );
        }
    }
}

#[test]
fn read_redirects_are_still_followed() {
    let listener = match TcpListener::bind("127.0.0.1:0") {
        Ok(listener) => listener,
        Err(error) if error.kind() == ErrorKind::PermissionDenied => return,
        Err(error) => panic!("failed to bind test listener: {error}"),
    };
    let address = listener.local_addr().unwrap();
    let server = thread::spawn(move || {
        for response in [
            "HTTP/1.1 302 Found\r\nLocation: /redirected\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
            "HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}",
        ] {
            let (mut stream, _) = listener.accept().unwrap();
            stream.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
            let mut request = [0; 4096];
            assert!(stream.read(&mut request).unwrap() > 0);
            stream.write_all(response.as_bytes()).unwrap();
        }
    });
    let client = JsonHttpClient::new(JsonHttpClientConfig {
        base_url: format!("http://{address}"),
        headers: vec![],
        timeout_secs: 3,
        verify_ssl: false,
    })
    .unwrap();
    assert_eq!(
        client
            .request_json(Method::GET, "/api/read", &[], None)
            .unwrap(),
        Some(json!({}))
    );
    server.join().unwrap();
}
