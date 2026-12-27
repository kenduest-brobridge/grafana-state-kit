use super::super::{prepare_import_run, RequestImportBackend};
use super::{run_live_import, ImportLookupCache};
use crate::common::api_response;
use crate::dashboard::dashboard_rust_tests::make_import_args;
use reqwest::Method;
use serde_json::{json, Value};

#[test]
fn interactive_classic_rechecks_preview_before_overwrite() {
    let temp = tempfile::tempdir().unwrap();
    let source = json!({"uid":"demo","title":"Desired","schemaVersion":39,"panels":[]});
    std::fs::write(temp.path().join("demo.json"), source.to_string()).unwrap();
    let mut args = make_import_args(temp.path().into());
    args.interactive = true;
    args.replace_existing = true;
    args.dry_run = false;
    let prepared = prepare_import_run(&mut |_, files| Ok(Some(files)), &args).unwrap();
    let reviewed = json!({"dashboard":{"id":17,"uid":"demo","version":1},"meta":{"canSave":true}});
    for scenario in [
        "stable", "denied", "managed", "version", "missing", "appeared", "readonly",
    ] {
        let mut cache = ImportLookupCache::default();
        cache.dashboards_by_uid.insert(
            "demo".into(),
            (scenario != "appeared").then(|| reviewed.clone()),
        );
        let mut writes = 0;
        let mut request =
            |method: Method, path: &str, _: &[(String, String)], body: Option<&Value>| match (
                method.as_str(),
                path,
            ) {
                ("GET", "/api/dashboards/uid/demo") => {
                    let mut live = reviewed.clone();
                    match scenario {
                        "denied" => return Err(api_response(403, path, "denied")),
                        "missing" => return Err(api_response(404, path, "missing")),
                        "managed" => live["meta"]["provisioned"] = json!(true),
                        "version" => live["dashboard"]["version"] = json!(2),
                        "readonly" => live["meta"]["canSave"] = json!(false),
                        _ => {}
                    }
                    Ok(Some(live))
                }
                ("POST", "/api/dashboards/db") => {
                    let payload = body.unwrap();
                    assert_eq!(payload["overwrite"], false);
                    assert_eq!(payload["dashboard"]["id"], 17);
                    assert_eq!(payload["dashboard"]["version"], 1);
                    writes += 1;
                    Ok(Some(json!({"status":"success","uid":"demo"})))
                }
                _ => panic!("Unexpected request {method} {path}"),
            };
        let result = run_live_import(
            &mut RequestImportBackend::new(&mut request),
            &args,
            &prepared,
            &mut cache,
        );
        assert_eq!(writes, usize::from(scenario == "stable"), "{scenario}");
        assert_eq!(
            result.is_ok(),
            scenario == "stable",
            "{scenario}: {result:?}"
        );
    }
}
