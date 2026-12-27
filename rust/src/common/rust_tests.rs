//! Common utility unit tests.
//! Verifies path sanitization, shared error helpers, and authentication-header
//! resolution logic for all Rust domains.
use super::auth::{resolve_auth_headers_with_prompt, resolve_auth_headers_with_sources};
use super::{
    editor, emit_plain_output, encode_resource_path_segment, invalid_header_name,
    invalid_header_value, invalid_url, parse_error, resolve_auth_headers, sanitize_path_component,
    should_print_stdout, strip_ansi_codes, tui, tui_feature_required, validation,
    write_plain_output_file, GrafanaCliError,
};
use std::fs;
use std::path::Path;
use tempfile::tempdir;

#[test]
fn review_guard_http_error_hides_echoed_auth_schemes() {
    for body in [
        r#"{"message":"Rejected Basic SENTINEL"}"#,
        "Bearer\tSENTINEL",
        "invalid key glsa_SENTINEL",
    ] {
        let error = super::api_response(403, "https://host/api/search", body);
        assert!(!error.to_string().contains("SENTINEL"));
    }
    let error = super::api_response(401, "https://u:SENTINEL@host:bad/api", "denied");
    assert!(!error.to_string().contains("SENTINEL"));
}

#[test]
fn upstream_guard_http_error_keeps_context_without_echoing_credentials() {
    let error = super::api_response(
        403,
        "https://u:SENTINEL@host/api/search?token=SENTINEL",
        r#"{"message":"Access denied","token":"SENTINEL","request":{"password":"SENTINEL"}}"#,
    );
    assert_eq!(error.status_code(), Some(403));
    let diagnostic = error.to_string();
    assert!(diagnostic.contains("Access denied"));
    assert!(!diagnostic.contains("SENTINEL"));
}

#[test]
fn sanitize_path_component_normalizes_symbols_and_spaces() {
    assert_eq!(sanitize_path_component(" Ops / CPU % "), "Ops_CPU");
    assert_eq!(sanitize_path_component("..."), "untitled");
}

#[cfg(unix)]
#[test]
fn write_json_file_without_overwrite_refuses_dangling_symlink() {
    use std::os::unix::fs::symlink;
    let dir = tempdir().unwrap();
    let target = dir.path().join("target.json");
    let link = dir.path().join("output.json");
    symlink(&target, &link).unwrap();
    let error = super::write_json_file(&link, &serde_json::json!({"value": 1}), false).unwrap_err();
    assert!(error
        .to_string()
        .contains("Refusing to overwrite existing file"));
    assert!(!target.exists());
}

#[test]
fn write_json_file_preserves_overwrite_gate_and_nested_output() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("nested/output.json");
    let original = serde_json::json!({"value": 1});
    let replacement = serde_json::json!({"value": 2});
    super::write_json_file(&path, &original, false).unwrap();
    assert!(super::write_json_file(&path, &replacement, false).is_err());
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&fs::read_to_string(&path).unwrap()).unwrap(),
        original
    );
    super::write_json_file(&path, &replacement, true).unwrap();
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&fs::read_to_string(&path).unwrap()).unwrap(),
        replacement
    );
}

#[test]
fn encode_resource_path_segment_preserves_unreserved_bytes_only() {
    assert_eq!(
        encode_resource_path_segment("team/ops?filter#name space%"),
        "team%2Fops%3Ffilter%23name%20space%25"
    );
    assert_eq!(encode_resource_path_segment("cpu-main.~_"), "cpu-main.~_");
}

#[test]
fn typed_error_helpers_keep_expected_categories_and_messages() {
    let validation_error = validation("invalid input");
    assert!(matches!(validation_error, GrafanaCliError::Validation(_)));
    assert_eq!(validation_error.kind(), "validation");
    assert_eq!(validation_error.to_string(), "invalid input");

    let tui_error = tui("Interactive review cancelled.");
    assert!(matches!(tui_error, GrafanaCliError::Tui(_)));
    assert_eq!(tui_error.kind(), "tui");

    let feature_error = tui_feature_required("Datasource browse");
    assert!(matches!(feature_error, GrafanaCliError::Tui(_)));
    assert_eq!(
        feature_error.to_string(),
        "Datasource browse requires the `tui` feature."
    );

    let editor_error = editor("External editor exited.");
    assert!(matches!(editor_error, GrafanaCliError::Editor(_)));
    assert_eq!(editor_error.kind(), "editor");
}

#[test]
fn structured_local_parse_and_transport_helpers_include_context() {
    let url_error = invalid_url("dashboard URL", "relative URL without a base");
    assert!(matches!(url_error, GrafanaCliError::Url { .. }));
    assert_eq!(
        url_error.to_string(),
        "Invalid URL for dashboard URL: relative URL without a base"
    );
    assert_eq!(url_error.kind(), "url");

    let header_name_error = invalid_header_name("Bad Header");
    assert!(matches!(
        header_name_error,
        GrafanaCliError::HeaderName { .. }
    ));
    assert_eq!(
        header_name_error.to_string(),
        "Invalid header name: Bad Header"
    );
    assert_eq!(header_name_error.kind(), "header-name");

    let header_value_error = invalid_header_value("Authorization", "invalid byte");
    assert!(matches!(
        header_value_error,
        GrafanaCliError::HeaderValue { .. }
    ));
    assert_eq!(
        header_value_error.to_string(),
        "Invalid header value for Authorization: invalid byte"
    );
    assert_eq!(header_value_error.kind(), "header-value");

    let parse_failure = parse_error("org ID", "value must be >= 1");
    assert!(matches!(parse_failure, GrafanaCliError::Parse { .. }));
    assert_eq!(
        parse_failure.to_string(),
        "Failed to parse org ID: value must be >= 1"
    );
    assert_eq!(parse_failure.kind(), "parse");
}

#[test]
fn context_preserves_error_identity_and_status_code() {
    let parse_error =
        parse_error("dashboard file", "invalid JSON").with_context("Failed to load dashboard");

    assert_eq!(parse_error.kind(), "context");
    assert_eq!(
        parse_error.to_string(),
        "Failed to load dashboard: Failed to parse dashboard file: invalid JSON"
    );
    assert_eq!(parse_error.status_code(), None);

    let api_error = super::api_response(
        404,
        "http://grafana.local/api/dashboards/uid/cpu-main",
        "not found",
    )
    .with_context("Failed to fetch dashboard cpu-main");

    assert_eq!(api_error.kind(), "context");
    assert_eq!(api_error.status_code(), Some(404));
    assert_eq!(
        api_error.to_string(),
        "Failed to fetch dashboard cpu-main: HTTP error 404 for http://grafana.local/api/dashboards/uid/cpu-main: not found"
    );
}

#[test]
fn context_can_be_stacked_without_losing_status_code() {
    let error = super::api_response(502, "http://grafana.local/api/search", "bad gateway")
        .with_context("Inspect live dashboards")
        .with_context("Failed to build live inspection summary");

    assert_eq!(error.status_code(), Some(502));
    assert_eq!(
        error.to_string(),
        "Failed to build live inspection summary: Inspect live dashboards: HTTP error 502 for http://grafana.local/api/search: bad gateway"
    );
}

#[test]
fn resolve_auth_headers_prefers_bearer_token() {
    let headers = resolve_auth_headers(Some("abc123"), None, None, false, false).unwrap();
    assert_eq!(
        headers[0],
        ("Authorization".to_string(), "Bearer abc123".to_string())
    );
}

#[test]
fn resolve_auth_headers_rejects_mixed_token_and_basic_auth() {
    let error =
        resolve_auth_headers(Some("abc123"), Some("user"), Some("pass"), false, false).unwrap_err();
    assert!(error.to_string().contains("Choose either token auth"));
}

#[test]
fn resolve_auth_headers_rejects_partial_basic_auth() {
    let error = resolve_auth_headers(None, Some("user"), None, false, false).unwrap_err();
    assert!(error.to_string().contains(
        "Basic auth requires both --basic-user and --basic-password or --prompt-password."
    ));
}

#[test]
fn resolve_auth_headers_supports_prompt_password() {
    let headers = resolve_auth_headers_with_prompt(
        None,
        Some("user"),
        None,
        true,
        false,
        || Ok("secret".to_string()),
        || Ok("ignored".to_string()),
    )
    .unwrap();
    assert_eq!(
        headers[0],
        (
            "Authorization".to_string(),
            "Basic dXNlcjpzZWNyZXQ=".to_string()
        )
    );
}

#[test]
fn explicit_basic_auth_overrides_environment_token_and_credentials() {
    for prompted in [false, true] {
        let headers = resolve_auth_headers_with_sources(
            None,
            Some("user"),
            if prompted { None } else { Some("secret") },
            (prompted, false),
            (
                || Ok("secret".to_string()),
                || panic!("unexpected token prompt"),
            ),
            |_| Some("environment-credential".to_string()),
        )
        .unwrap();
        assert_eq!(
            headers,
            vec![(
                "Authorization".to_string(),
                "Basic dXNlcjpzZWNyZXQ=".to_string()
            )]
        );
    }
}

#[test]
fn environment_auth_fallback_preserves_token_priority_and_basic_pair() {
    for token_present in [false, true] {
        let headers = resolve_auth_headers_with_sources(
            None,
            None,
            None,
            (false, false),
            (
                || panic!("unexpected password prompt"),
                || panic!("unexpected token prompt"),
            ),
            |name| match name {
                "GRAFANA_API_TOKEN" if token_present => Some("env-token".to_string()),
                "GRAFANA_USERNAME" => Some("user".to_string()),
                "GRAFANA_PASSWORD" => Some("secret".to_string()),
                _ => None,
            },
        )
        .unwrap();
        assert_eq!(
            headers[0].1,
            if token_present {
                "Bearer env-token"
            } else {
                "Basic dXNlcjpzZWNyZXQ="
            }
        );
    }
}

#[test]
fn should_print_stdout_only_when_no_output_file_or_also_stdout() {
    let path = Path::new("/tmp/output.json");
    assert!(should_print_stdout(None, false));
    assert!(!should_print_stdout(Some(path), false));
    assert!(should_print_stdout(Some(path), true));
}

#[test]
fn resolve_auth_headers_rejects_prompt_without_username() {
    let error = resolve_auth_headers_with_prompt(
        None,
        None,
        None,
        true,
        false,
        || Ok("secret".to_string()),
        || Ok("ignored".to_string()),
    )
    .unwrap_err();
    assert!(error
        .to_string()
        .contains("--prompt-password requires --basic-user."));
}

#[test]
fn resolve_auth_headers_rejects_prompt_with_explicit_password() {
    let error = resolve_auth_headers_with_prompt(
        None,
        Some("user"),
        Some("pass"),
        true,
        false,
        || Ok("secret".to_string()),
        || Ok("ignored".to_string()),
    )
    .unwrap_err();
    assert!(error
        .to_string()
        .contains("Choose either --basic-password or --prompt-password, not both."));
}

#[test]
fn resolve_auth_headers_supports_prompt_token() {
    let headers = resolve_auth_headers_with_prompt(
        None,
        None,
        None,
        false,
        true,
        || Ok("ignored".to_string()),
        || Ok("prompt-token".to_string()),
    )
    .unwrap();
    assert_eq!(
        headers[0],
        (
            "Authorization".to_string(),
            "Bearer prompt-token".to_string()
        )
    );
}

#[test]
fn resolve_auth_headers_rejects_prompt_token_with_explicit_token() {
    let error = resolve_auth_headers_with_prompt(
        Some("abc123"),
        None,
        None,
        false,
        true,
        || Ok("ignored".to_string()),
        || Ok("prompt-token".to_string()),
    )
    .unwrap_err();
    assert!(error
        .to_string()
        .contains("Choose either --token / --api-token or --prompt-token, not both."));
}

#[test]
fn strip_ansi_codes_removes_terminal_color_sequences() {
    let rendered = "{\n  \u{1b}[1;36m\"summary\"\u{1b}[0m: \u{1b}[33m1\u{1b}[0m\n}";
    assert_eq!(strip_ansi_codes(rendered), "{\n  \"summary\": 1\n}");
}

#[test]
fn write_plain_output_file_persists_plain_text_without_ansi() {
    let temp = tempdir().unwrap();
    let output_path = temp.path().join("rendered.json");

    write_plain_output_file(
        &output_path,
        "{\n  \u{1b}[1;36m\"summary\"\u{1b}[0m: \u{1b}[33m1\u{1b}[0m\n}\n",
    )
    .unwrap();

    let raw = fs::read_to_string(output_path).unwrap();
    assert_eq!(raw, "{\n  \"summary\": 1\n}\n");
}

#[test]
fn emit_plain_output_writes_clean_file_when_output_file_is_set() {
    let temp = tempdir().unwrap();
    let output_path = temp.path().join("rendered.txt");

    emit_plain_output(
        "Summary\n\u{1b}[1;36mCount: 1\u{1b}[0m\n\n",
        Some(output_path.as_path()),
        false,
    )
    .unwrap();

    let raw = fs::read_to_string(output_path).unwrap();
    assert_eq!(raw, "Summary\nCount: 1\n");
}
