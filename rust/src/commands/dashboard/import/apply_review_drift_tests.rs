use super::super::{prepare_import_run, RequestImportBackend};
use super::{run_live_import, ImportLookupCache, OverwriteWarning};
use crate::common::api_response;
use crate::dashboard::dashboard_rust_tests::make_import_args;
use reqwest::Method;
use serde_json::{json, Value};

fn live_context(args: &crate::dashboard::ImportArgs) -> super::super::LiveImport<'_> {
    super::super::ImportContext::validated(args, args, None)
        .unwrap()
        .into_live()
        .unwrap()
}

#[test]
fn dashboard_review_binds_the_resolved_client_url_when_cli_url_is_empty() {
    use crate::dashboard::import::fingerprint::Fingerprint;
    use crate::http::{JsonHttpClient, JsonHttpClientConfig};

    let mut args = make_import_args("input".into());
    args.common.url.clear();
    args.common.profile = Some("stage".into());
    args.update_existing_only = true;
    let bound = |url: &str| {
        let client = JsonHttpClient::new(JsonHttpClientConfig {
            base_url: url.into(),
            headers: Vec::new(),
            timeout_secs: 5,
            verify_ssl: true,
        })
        .unwrap();
        super::super::args_for_client(&client, &args)
    };
    let preview = bound("https://example.invalid/first/");
    assert_eq!(preview.common.url, "https://example.invalid/first");
    assert_eq!(preview.common.profile.as_deref(), Some("stage"));
    assert!(args.common.url.is_empty());
    let token = Fingerprint::new(&preview).unwrap().token().unwrap();
    for (url, accepted) in [
        ("https://example.invalid/first", true),
        ("https://example.invalid/second", false),
        ("https://other.invalid/first", false),
    ] {
        let mut write = bound(url);
        write.dry_run = false;
        write.if_match = Some(token.clone());
        assert_eq!(
            Fingerprint::new(&write).unwrap().verify(&write).is_ok(),
            accepted
        );
    }
}

#[test]
fn classic_target_counts_follow_selected_files_and_update_policy() {
    let temp = tempfile::tempdir().unwrap();
    for uid in ["changed", "same", "missing", "unselected"] {
        let dashboard = json!({"uid":uid,"title":uid,"schemaVersion":39,"panels":[]});
        std::fs::write(
            temp.path().join(format!("{uid}.json")),
            dashboard.to_string(),
        )
        .unwrap();
    }
    for update_only in [true, false] {
        let mut args = make_import_args(temp.path().into());
        args.replace_existing = !update_only;
        args.update_existing_only = update_only;
        args.dry_run = false;
        args.backup_dir = Some(temp.path().join("before"));
        let prepared = prepare_import_run(
            &mut |_, mut files| {
                files.retain(|path| !path.ends_with("unselected.json"));
                Ok(Some(files))
            },
            &args,
        )
        .unwrap();
        let mut reads = 0;
        let mut request = |method: Method,
                           path: &str,
                           _: &[(String, String)],
                           _: Option<&Value>| {
            assert_eq!(method, Method::GET);
            reads += 1;
            let uid = path.strip_prefix("/api/dashboards/uid/").unwrap();
            if uid == "missing" {
                return Err(api_response(404, path, "missing"));
            }
            let title = if uid == "same" { uid } else { "old" };
            Ok(Some(
                json!({"dashboard":{"uid":uid,"title":title,"id":7,"version":9,"schemaVersion":39,"panels":[]},"meta":{}}),
            ))
        };
        let (_, backups, counts) = super::review_targets(
            &mut RequestImportBackend::new(&mut request),
            &args,
            &prepared,
            &mut ImportLookupCache::default(),
            &Default::default(),
        )
        .unwrap();
        assert_eq!(reads, 3);
        assert_eq!(backups.len(), 1);
        assert_eq!(backups[0]["dashboard"]["uid"], "changed");
        assert_eq!(
            counts.summary(),
            if update_only {
                "create=0 update=1 no_change=1 skip=1 blocked=0"
            } else {
                "create=1 update=1 no_change=1 skip=0 blocked=0"
            }
        );
    }
}

#[test]
fn direct_classic_overwrite_rejects_drift_without_a_preview_token() {
    let temp = tempfile::tempdir().unwrap();
    std::fs::write(
        temp.path().join("demo.json"),
        r#"{"uid":"demo","title":"Desired","schemaVersion":39,"panels":[]}"#,
    )
    .unwrap();
    let mut args = make_import_args(temp.path().into());
    args.replace_existing = true;
    args.dry_run = false;
    let prepared = prepare_import_run(&mut |_, files| Ok(Some(files)), &args).unwrap();
    let mut reads = 0;
    let mut request = |method: Method, path: &str, _: &[(String, String)], _: Option<&Value>| {
        assert_eq!(method, Method::GET);
        assert_eq!(path, "/api/dashboards/uid/demo");
        reads += 1;
        Ok(Some(
            json!({"dashboard":{"id":17,"uid":"demo","title":"Old","version":reads}}),
        ))
    };
    let error = run_live_import(
        &mut RequestImportBackend::new(&mut request),
        live_context(&args),
        &prepared,
        &mut ImportLookupCache::default(),
        &mut OverwriteWarning::new(&args),
    )
    .unwrap_err();
    assert_eq!(reads, 2);
    assert!(
        error.to_string().contains("changed after review"),
        "{error}"
    );
}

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
            live_context(&args),
            &prepared,
            &mut cache,
            &mut OverwriteWarning::new(&args),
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
    crate::dashboard::import::select_destination(&mut args).unwrap();
    let backup = args.backup_dir.clone().unwrap();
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
        live_context(&args),
        &prepared,
        &mut cache,
        &mut OverwriteWarning::new(&args),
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
            live_context(&args),
            &prepared,
            &mut cache,
            &mut OverwriteWarning::new(&args),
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
        live_context(&args),
        &prepared,
        &mut cache,
        &mut OverwriteWarning::new(&args),
    )
    .unwrap_err();
    assert!(
        error.to_string().contains("changed after review"),
        "{error}"
    );
    assert!(!backup.exists());
}
