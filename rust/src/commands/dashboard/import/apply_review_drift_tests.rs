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
            None,
        );
        assert_eq!(writes, usize::from(scenario == "stable"), "{scenario}");
        assert_eq!(
            result.is_ok(),
            scenario == "stable",
            "{scenario}: {result:?}"
        );
    }
}

#[test]
fn interactive_classic_backup_contains_only_selected_reviewed_targets_before_write() {
    let temp = tempfile::tempdir().unwrap();
    let input = temp.path().join("input");
    std::fs::create_dir(&input).unwrap();
    for uid in ["selected", "other"] {
        std::fs::write(
            input.join(format!("{uid}.json")),
            json!({"uid":uid,"title":"Desired","schemaVersion":39,"panels":[]}).to_string(),
        )
        .unwrap();
    }
    let mut args = make_import_args(input);
    args.interactive = true;
    args.replace_existing = true;
    args.dry_run = false;
    let backup = temp.path().join("before");
    args.backup_dir = Some(backup.clone());
    let prepared = prepare_import_run(
        &mut |_, files| {
            Ok(Some(
                files
                    .into_iter()
                    .filter(|path| path.file_name().unwrap() == "selected.json")
                    .collect(),
            ))
        },
        &args,
    )
    .unwrap();
    let live = |uid: &str| json!({"dashboard":{"id":17,"uid":uid,"title":"Live","schemaVersion":39,"panels":[],"version":1},"meta":{"canSave":true}});
    let mut cache = ImportLookupCache::default();
    cache.reviewed_sources.insert(
        prepared.dashboard_files[0].clone(),
        json!({"uid":"selected","title":"Desired","schemaVersion":39,"panels":[]}),
    );
    for uid in ["selected", "other"] {
        cache.dashboards_by_uid.insert(uid.into(), Some(live(uid)));
    }
    std::fs::write(
        &prepared.dashboard_files[0],
        json!({"uid":"selected","title":"Changed later","schemaVersion":39,"panels":[]})
            .to_string(),
    )
    .unwrap();
    let mut writes = 0;
    let mut request =
        |method: Method, path: &str, _: &[(String, String)], body: Option<&Value>| match (
            method.as_str(),
            path,
        ) {
            ("GET", "/api/dashboards/uid/selected") => Ok(Some(live("selected"))),
            ("POST", "/api/dashboards/db") => {
                assert_eq!(body.unwrap()["dashboard"]["title"], "Desired");
                let files = std::fs::read_dir(backup.join("raw"))
                    .unwrap()
                    .collect::<Vec<_>>();
                assert_eq!(files.len(), 1);
                let snapshot: Value = serde_json::from_slice(
                    &std::fs::read(files[0].as_ref().unwrap().path()).unwrap(),
                )
                .unwrap();
                assert_eq!(snapshot["dashboard"]["uid"], "selected");
                writes += 1;
                Ok(Some(json!({"status":"success","uid":"selected"})))
            }
            _ => panic!("Unexpected request {method} {path}"),
        };
    run_live_import(
        &mut RequestImportBackend::new(&mut request),
        &args,
        &prepared,
        &mut cache,
        None,
    )
    .unwrap();
    assert_eq!(writes, 1);
}

#[test]
fn interactive_classic_cancel_does_not_create_backup_or_write() {
    let temp = tempfile::tempdir().unwrap();
    let input = temp.path().join("input");
    std::fs::create_dir(&input).unwrap();
    std::fs::write(
        input.join("demo.json"),
        json!({"uid":"demo","title":"Demo","schemaVersion":39,"panels":[]}).to_string(),
    )
    .unwrap();
    let mut args = make_import_args(input);
    args.interactive = true;
    args.replace_existing = true;
    args.dry_run = false;
    let backup = temp.path().join("before");
    args.backup_dir = Some(backup.clone());
    let prepared = prepare_import_run(&mut |_, _| Ok(None), &args).unwrap();
    let mut request = |method: Method,
                       path: &str,
                       _: &[(String, String)],
                       _: Option<&Value>|
     -> crate::common::Result<Option<Value>> {
        panic!("Unexpected request {method} {path}")
    };
    let mut cache = ImportLookupCache::default();
    assert_eq!(
        run_live_import(
            &mut RequestImportBackend::new(&mut request),
            &args,
            &prepared,
            &mut cache,
            None
        )
        .unwrap(),
        0
    );
    assert!(!backup.exists());
}

#[test]
fn interactive_backup_rejects_changed_source_before_backup_and_write() {
    let temp = tempfile::tempdir().unwrap();
    let input = temp.path().join("input");
    std::fs::create_dir(&input).unwrap();
    let file = input.join("demo.json");
    let reviewed = json!({"uid":"demo","title":"Reviewed","schemaVersion":39,"panels":[]});
    std::fs::write(&file, reviewed.to_string()).unwrap();
    let mut args = make_import_args(input);
    args.interactive = true;
    args.replace_existing = true;
    args.dry_run = false;
    let backup = temp.path().join("before");
    args.backup_dir = Some(backup.clone());
    let mut cache = ImportLookupCache::default();
    cache.reviewed_sources.insert(file.clone(), reviewed);
    std::fs::write(
        &file,
        json!({"uid":"demo","title":"Changed","schemaVersion":39,"panels":[]}).to_string(),
    )
    .unwrap();
    let prepared = prepare_import_run(&mut |_, files| Ok(Some(files)), &args).unwrap();
    let mut request = |method: Method,
                       path: &str,
                       _: &[(String, String)],
                       _: Option<&Value>|
     -> crate::common::Result<Option<Value>> {
        panic!("Unexpected request {method} {path}")
    };
    let error = run_live_import(
        &mut RequestImportBackend::new(&mut request),
        &args,
        &prepared,
        &mut cache,
        None,
    )
    .unwrap_err();
    assert!(
        error.to_string().contains("changed after review"),
        "{error}"
    );
    assert!(!backup.exists());
}
