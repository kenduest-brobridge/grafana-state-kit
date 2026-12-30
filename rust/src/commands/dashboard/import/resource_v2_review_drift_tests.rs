use super::*;
use serde_json::json;

#[test]
fn interactive_v2_mapping_requires_matches_in_selected_resources() {
    use crate::dashboard::{DashboardCliArgs, DashboardCommand};
    use clap::Parser;
    let dir = tempfile::tempdir().unwrap();
    let DashboardCommand::Import(mut args) = DashboardCliArgs::try_parse_from([
        "grafana-util",
        "import",
        "--interactive",
        "--map-datasource",
        "old=new",
    ])
    .unwrap()
    .command
    else {
        unreachable!()
    };
    args.input_dir = dir.path().into();
    let mut resources = ["old", "new"].map(|name| ResourceV2ImportDocument {
        path: dir.path().join(format!("{name}.json")),
        name: name.to_string(),
        document: json!({"spec":{"query":{"kind":"DataQuery","group":"prometheus","datasource":{"name":name}}}}),
    });
    let usage = super::super::apply::datasource_mapping::map_v2(&args, &mut resources).unwrap();
    assert_eq!(resources[0].document, resources[1].document);
    usage
        .verify_selection(&args, std::iter::once("old"))
        .unwrap();
    assert!(usage
        .verify_selection(&args, std::iter::once("new"))
        .unwrap_err()
        .to_string()
        .contains("old"));
}

#[test]
fn v2_discovery_loads_dashboard_named_index() {
    let temp = tempfile::tempdir().unwrap();
    let objects = temp.path().join("objects");
    std::fs::create_dir(&objects).unwrap();
    std::fs::write(
        objects.join("index.json"),
        json!({"apiVersion": API_VERSION, "kind": "Dashboard", "metadata": {"name": "index"}, "spec": {}})
            .to_string(),
    )
    .unwrap();
    let history = objects.join("history");
    std::fs::create_dir(&history).unwrap();
    std::fs::write(
        history.join("dashboard.json"),
        json!({"apiVersion": API_VERSION, "kind": "Dashboard", "metadata": {"name": "history-dashboard"}, "spec": {}})
            .to_string(),
    )
    .unwrap();
    let resources = discover_dashboard_v2_resources(temp.path()).unwrap();
    let names = resources
        .iter()
        .map(|resource| resource.name.as_str())
        .collect::<BTreeSet<_>>();
    assert_eq!(names, BTreeSet::from(["history-dashboard", "index"]));
    let selected = discover_dashboard_v2_resources(&objects).unwrap();
    let names = selected
        .iter()
        .map(|resource| resource.name.as_str())
        .collect::<BTreeSet<_>>();
    assert_eq!(names, BTreeSet::from(["history-dashboard", "index"]));
}

#[test]
fn v2_normalization_rejects_malformed_metadata_maps() {
    for field in ["labels", "annotations"] {
        for invalid in [json!("invalid"), json!([])] {
            let mut source = json!({
                "apiVersion": API_VERSION, "kind": "Dashboard",
                "metadata": {"name": "demo"}, "spec": {}
            });
            source["metadata"][field] = invalid;
            let error =
                normalize_dashboard_v2_create_payload(&source, "default", None, "").unwrap_err();
            assert!(error.to_string().contains(field), "{error}");
        }
    }
}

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
