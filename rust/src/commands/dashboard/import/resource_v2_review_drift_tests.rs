use super::*;
use serde_json::json;

#[test]
fn v2_panel_plugin_warning_distinguishes_missing_from_unverified() {
    let required = BTreeSet::from(["qa-special-panel".to_string()]);
    let check = |inventory| v2_panel_plugin_warning(&required, inventory);
    assert!(check(Ok(Some(json!([{"id":"qa-special-panel"}])))).is_none());
    let missing = check(Ok(Some(json!([])))).unwrap();
    assert!(missing.contains("qa-special-panel"));
    assert!(missing.contains("may not render"));
    for result in [Ok(None), Ok(Some(json!([{"id":null}])))] {
        let warning = check(result).unwrap();
        assert!(warning.contains("Could not verify"));
        assert!(warning.contains("unexpected response"));
    }
    let denied = check(Err(api_response(403, "/api/plugins", "private response"))).unwrap();
    assert!(denied.contains("HTTP 403"));
    assert!(!denied.contains("private response"));
}

#[test]
fn interactive_v2_rechecks_preview_before_write() {
    let reviewed = json!({
        "kind":"Dashboard","apiVersion":API_VERSION,
        "metadata":{"name":"demo","namespace":"default","resourceVersion":"1"},
        "spec":{"title":"Live"}
    });
    for scenario in [
        "stable", "denied", "managed", "version", "missing", "appeared", "create",
    ] {
        let before = (!matches!(scenario, "appeared" | "create")).then_some(&reviewed);
        let result = recheck_v2_target(
            &mut |method, path, _, _| {
                assert_eq!(method, Method::GET);
                assert!(path.ends_with("/dashboards/demo"));
                let mut live = reviewed.clone();
                match scenario {
                    "denied" => return Err(api_response(403, path, "denied")),
                    "missing" | "create" => return Err(api_response(404, path, "absent")),
                    "managed" => {
                        live["metadata"]["annotations"] = json!({"grafana.app/managedBy":"repo"})
                    }
                    "version" => live["metadata"]["resourceVersion"] = json!("2"),
                    _ => {}
                }
                Ok(Some(live))
            },
            "default",
            "demo",
            before,
        );
        if scenario == "denied" {
            assert_eq!(result.unwrap_err().status_code(), Some(403));
        } else {
            assert_eq!(
                result.is_ok(),
                matches!(scenario, "stable" | "create"),
                "{scenario}"
            );
        }
    }
}
