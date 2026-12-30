use super::super::runtime::tests::{http_response, spawn_sequence_server};
use super::*;
use clap::Parser;

fn doc() -> Value {
    json!({"apiVersion":"dashboard.grafana.app/v2","kind":"Variable","metadata":{"name":"region","namespace":"default"},"spec":{"kind":"CustomVariable","spec":{"name":"region","query":"SENTINEL"}}})
}

#[test]
fn recovery_backup_is_exclusive_and_actionable() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("previous.json");
    let mut live = doc();
    live["metadata"]["uid"] = json!("original");
    live["metadata"]["resourceVersion"] = json!("12");
    live["spec"]["spec"]["query"] = json!("previous");
    save_backup(&path, &doc(), &live).unwrap();
    let previous = std::fs::read(&path).unwrap();
    let saved: Value = serde_json::from_slice(&previous).unwrap();
    assert_eq!(saved["spec"], live["spec"]);
    assert_eq!(saved["metadata"]["uid"], "original");
    assert!(saved["metadata"].get("resourceVersion").is_none());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(path.metadata().unwrap().permissions().mode() & 0o077, 0);
    }
    for (target, hint) in [
        (path.clone(), "unused"),
        (dir.path().join("missing/backup.json"), "parent directory"),
    ] {
        let err = save_backup(&target, &doc(), &doc())
            .unwrap_err()
            .to_string();
        assert!(
            err.contains("--backup-file") && err.contains(hint) && err.contains("No update"),
            "{err}"
        );
        assert!(!err.contains("SENTINEL"));
    }
    assert_eq!(previous, std::fs::read(path).unwrap());
}

#[test]
fn import_rejects_mismatched_identity_and_unsupported_metadata() {
    let mut input = doc();
    assert!(validate(&input, ResourceKind::Variables).is_ok());
    input["metadata"]["annotations"] = json!({"grafana.app/folder":"team"});
    assert!(validate(&input, ResourceKind::Variables).is_err());
    input["metadata"]["name"] = json!("region--team");
    validate(&input, ResourceKind::Variables).unwrap();
    input["metadata"]["annotations"]["extra"] = json!("hidden");
    assert!(validate(&input, ResourceKind::Variables).is_err());
}

#[test]
fn import_normalizes_only_grafana_rule_defaults() {
    let mut rule = json!({"spec":{"expressions":{"A":{"model":{"intervalMs":2000}}}}});
    normalize_rule(&mut rule, ResourceKind::RecordingRules).unwrap();
    assert_eq!(
        rule["spec"]["expressions"]["A"]["model"],
        json!({"refId":"A","intervalMs":2000,"maxDataPoints":43200})
    );
    rule["spec"]["expressions"]["A"]["model"]["refId"] = json!("B");
    assert!(normalize_rule(&mut rule, ResourceKind::AppAlertRules).is_err());
}

#[derive(Parser)]
struct Command {
    #[command(flatten)]
    args: ResourceImportArgs,
}

#[test]
fn native_import_requires_yes_to_write() {
    let args = Command::try_parse_from(["import", "input.json"])
        .unwrap()
        .args;
    assert!(!args.yes);
    for flags in [
        &["--apply"][..],
        &["--dry-run", "--yes"][..],
        &["--backup-file", "backup.json"][..],
        &["--if-match", "fingerprint"][..],
    ] {
        assert!(Command::try_parse_from(
            ["import", "input.json"]
                .into_iter()
                .chain(flags.iter().copied())
        )
        .is_err());
    }
}

#[test]
fn import_preflight_distinguishes_denial_and_invalid_responses() {
    for (code, hint) in [
        (401, "credentials"),
        (403, "permission"),
        (404, "not found"),
        (429, "rate limit"),
        (503, "service"),
    ] {
        let err = diagnostic(crate::common::api_response(code, "private", "SENTINEL")).to_string();
        assert!(err.contains(hint) && err.contains("No write"), "{err}");
        assert!(!err.contains("SENTINEL"));
    }
    let bad = serde_json::from_str::<Value>("SENTINEL").unwrap_err();
    assert!(diagnostic(bad.into()).to_string().contains("invalid JSON"));
}

#[test]
fn import_requires_a_valid_write_receipt_even_when_readback_matches() {
    for receipt in ["{}", "[]", "", r#"{"metadata":{"uid":"uid1"}}"#] {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("input.json");
        let backup = dir.path().join("backup.json");
        std::fs::write(&file, doc().to_string()).unwrap();
        let mut live = doc();
        live["metadata"]["uid"] = json!("uid1");
        live["metadata"]["resourceVersion"] = json!("42");
        let mut prior = live.clone();
        prior["spec"]["spec"]["query"] = json!("old");
        prior["metadata"]["resourceVersion"] = json!("41");
        let Some((url, calls, handle)) = spawn_sequence_server(vec![
            http_response("200 OK", r#"{"id":1}"#),
            http_response("200 OK", &prior.to_string()),
            http_response("200 OK", receipt),
            http_response("200 OK", &live.to_string()),
        ]) else {
            return;
        };
        let args = Command::try_parse_from([
            "import-resource",
            file.to_str().unwrap(),
            "--yes",
            "--backup-file",
            backup.to_str().unwrap(),
            "--url",
            &url,
            "--token",
            "fake",
        ])
        .unwrap()
        .args;
        let result = run_import(&args);
        handle.join().unwrap();
        assert_eq!(calls.lock().unwrap().len(), 4);
        assert!(result
            .unwrap_err()
            .to_string()
            .contains("writer unconfirmed"));
    }
}

#[test]
fn import_conflicts_do_not_retry_and_uncertain_writes_only_read_back() {
    for (code, readback) in [
        ("409 Conflict", false),
        ("412 Precondition Failed", false),
        ("500 Internal Server Error", true),
        ("408 Request Timeout", true),
        ("200 OK", true),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("input.json");
        let backup = dir.path().join("backup.json");
        let mut live = doc();
        std::fs::write(&file, live.to_string()).unwrap();
        live["metadata"]["uid"] = json!("uid1");
        live["metadata"]["resourceVersion"] = json!("42");
        live["spec"]["spec"]["query"] = json!("old");
        let mut responses = vec![
            http_response("200 OK", r#"{"id":1}"#),
            http_response("200 OK", &live.to_string()),
            http_response(code, "SENTINEL"),
        ];
        if readback {
            responses.push(http_response("200 OK", &live.to_string()))
        }
        let Some((url, calls, handle)) = spawn_sequence_server(responses) else {
            return;
        };
        let args = Command::try_parse_from([
            "import-resource",
            file.to_str().unwrap(),
            "--yes",
            "--backup-file",
            backup.to_str().unwrap(),
            "--url",
            &url,
            "--token",
            "fake",
        ])
        .unwrap()
        .args;
        let error = run_import(&args).unwrap_err().to_string();
        assert!(!error.contains("SENTINEL"));
        if code == "200 OK" {
            assert!(
                error.contains("Write failed verification") && error.contains("invalid JSON"),
                "{error}"
            );
        } else {
            assert!(error.contains(&format!("HTTP {}", &code[..3])), "{error}");
        }
        assert_eq!(error.contains("uncertain"), readback);
        handle.join().unwrap();
        let calls = calls.lock().unwrap();
        assert_eq!(calls.iter().filter(|p| p.starts_with("PUT ")).count(), 1);
        assert_eq!(calls.len(), if readback { 4 } else { 3 });
        if readback {
            assert!(calls[3].starts_with("GET "))
        }
        let recovery: Value =
            serde_json::from_reader(std::fs::File::open(backup).unwrap()).unwrap();
        assert_eq!(recovery["spec"], live["spec"]);
        assert!(recovery["metadata"].get("resourceVersion").is_none());
    }
}
