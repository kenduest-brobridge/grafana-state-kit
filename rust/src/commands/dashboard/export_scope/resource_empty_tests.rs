use super::*;
use crate::dashboard::dashboard_rust_tests::make_common_args;
use crate::dashboard::DashboardResourceFormat;
use serde_json::json;

fn args(output_dir: PathBuf, format: DashboardResourceFormat) -> ExportArgs {
    ExportArgs {
        common: make_common_args("http://localhost".into()),
        output_dir,
        run: None,
        run_id: None,
        page_size: 500,
        org_id: None,
        all_orgs: false,
        flat: false,
        overwrite: true,
        without_dashboard_raw: true,
        without_dashboard_prompt: true,
        without_dashboard_provisioning: true,
        include_history: false,
        native: false,
        portable_v2: false,
        single: Default::default(),
        resource_format: format,
        resource_namespace: Some("default".into()),
        provisioning_provider_name: "dashboard".into(),
        provisioning_provider_org_id: None,
        provisioning_provider_path: None,
        provisioning_provider_disable_deletion: false,
        provisioning_provider_allow_ui_updates: false,
        provisioning_provider_update_interval_seconds: 30,
        dry_run: false,
        progress: false,
        verbose: false,
    }
}

#[cfg(unix)]
#[test]
fn native_export_refuses_linked_lane_before_publishing() {
    let root = tempfile::tempdir().unwrap();
    let other = tempfile::tempdir().unwrap();
    std::os::unix::fs::symlink(other.path(), root.path().join("resource-v1")).unwrap();
    let mut args = args(root.path().to_owned(), DashboardResourceFormat::V1);
    for dry_run in [false, true] {
        args.dry_run = dry_run;
        let result = export_dashboards_in_scope_with_request(
            &mut |_, _, _, _| {
                Ok(Some(json!({
                    "apiVersion":"dashboard.grafana.app/v1","kind":"DashboardList","items":[]
                })))
            },
            &args,
            None,
            None,
        );
        let error = result.err().expect("accepted linked lane");
        assert!(error.to_string().contains("symbolic link"), "{error}");
        assert_eq!(fs::read_dir(other.path()).unwrap().count(), 0);
    }
}

#[test]
fn preview_checks_each_export_destination_without_writing() {
    for relative in [
        "raw/cpu.json",
        "prompt/cpu.json",
        "provisioning/provisioning/dashboards.yaml",
        "history/cpu/v1.history.json",
        "share/cpu.classic.json",
        "resource-v1/objects/cpu.json",
    ] {
        let temp = tempfile::tempdir().unwrap();
        let native = relative.starts_with("resource-");
        let mut args = args(
            temp.path().to_owned(),
            if native {
                DashboardResourceFormat::V1
            } else {
                DashboardResourceFormat::None
            },
        );
        if !native {
            args.resource_namespace = None;
            args.without_dashboard_prompt = false;
            args.without_dashboard_raw = false;
            args.without_dashboard_provisioning = false;
            args.include_history = relative.starts_with("history/");
            args.flat = true;
            if relative.starts_with("share/") {
                args.single.dashboard_uid = Some("cpu".into());
            }
        }
        args.dry_run = true;
        args.overwrite = false;
        let mut request = |_: Method, path: &str, _: &[(String, String)], _: Option<&Value>| {
            Ok(Some(match path {
                "/api/org" => json!({"id":1,"name":"Main"}),
                "/api/search" => json!([{"uid":"cpu","title":"CPU"}]),
                "/api/datasources" => json!([]),
                "/api/dashboards/uid/cpu" => {
                    json!({"dashboard":{"uid":"cpu","title":"CPU","version":1}})
                }
                "/api/dashboards/uid/cpu/versions" => json!([{"version":1}]),
                "/api/dashboards/uid/cpu/versions/1" => {
                    json!({"data":{"uid":"cpu","title":"CPU","version":1}})
                }
                p if p.ends_with("/dashboards") => json!({
                    "apiVersion":"dashboard.grafana.app/v1","kind":"DashboardList",
                    "items":[{"metadata":{"name":"cpu"},"spec":{}}]
                }),
                _ => panic!("unexpected {path}"),
            }))
        };
        let path = temp.path().join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "original").unwrap();
        let result = export_dashboards_in_scope_with_request(&mut request, &args, None, None);
        assert!(
            result
                .err()
                .is_some_and(|e| e.to_string().contains("Use --overwrite")),
            "{relative}"
        );
        args.overwrite = true;
        export_dashboards_in_scope_with_request(&mut request, &args, None, None).unwrap();
        if args.include_history {
            let stale = path.with_file_name("v2.history.json");
            fs::write(&stale, "stale").unwrap();
            export_dashboards_in_scope_with_request(&mut request, &args, None, None).unwrap();
            assert_eq!(fs::read_to_string(&stale).unwrap(), "stale");
            #[cfg(unix)]
            {
                fs::hard_link(&stale, temp.path().join("linked")).unwrap();
                for dry_run in [true, false] {
                    args.dry_run = dry_run;
                    // The write path would otherwise fetch additional permissions.
                    args.without_dashboard_raw = true;
                    let error =
                        export_dashboards_in_scope_with_request(&mut request, &args, None, None)
                            .err()
                            .unwrap();
                    assert!(error.to_string().contains("hard-linked"), "{error}");
                }
            }
        }
        assert_eq!(fs::read_to_string(&path).unwrap(), "original");
        assert!(!temp.path().join("index.json").exists());
    }
}

#[test]
fn preview_checks_empty_native_directories_and_sidecars_in_org_scope() {
    let temp = tempfile::tempdir().unwrap();
    let mut args = args(temp.path().to_owned(), DashboardResourceFormat::V1);
    args.dry_run = true;
    args.all_orgs = true;
    let org = json!({"id":2,"name":"Ops"});
    let org = org.as_object().unwrap();
    let scope = build_all_orgs_output_dir(temp.path(), org);
    let preview = || {
        export_dashboards_in_scope_with_request(
            &mut |_, _, _, _| {
                Ok(Some(json!({
                    "apiVersion":"dashboard.grafana.app/v1","kind":"DashboardList","items":[]
                })))
            },
            &args,
            Some(org),
            Some(2),
        )
    };
    preview().unwrap();
    assert!(!scope.exists());
    let objects = scope.join("resource-v1/objects");
    fs::create_dir_all(objects.parent().unwrap()).unwrap();
    fs::write(&objects, "blocked").unwrap();
    assert!(preview().is_err());
    fs::remove_file(&objects).unwrap();
    fs::create_dir(&objects).unwrap();
    let stale = objects.join("stale.json");
    fs::write(&stale, "{}").unwrap();
    assert!(preview().is_err());
    fs::remove_file(stale).unwrap();
    fs::create_dir(scope.join("index.json")).unwrap();
    assert!(preview().is_err());
    assert!(!scope.join("resource-v1/index.json").exists());
}

#[test]
fn mixed_export_resolves_ambiguous_native_paths_before_writing() {
    for same_folder in [true, false] {
        let temp = tempfile::tempdir().unwrap();
        let mut args = args(temp.path().join("export"), DashboardResourceFormat::All);
        args.without_dashboard_raw = false;
        let mut reads = 0;
        let mut request = |_: Method, path: &str, _: &[(String, String)], _: Option<&Value>| {
            let uid = path.rsplit('/').next().unwrap();
            let version = if path.contains("/v1/") { "v1" } else { "v2" };
            Ok(Some(match path {
                "/api/org" => json!({"id":1,"name":"Main"}),
                "/api/datasources" => json!([]),
                "/api/search" => json!([
                    {"uid":"first","title":"First"},
                    {"uid":"cpu_main","title":"CPU","folderUid":"a","folderTitle":"A"},
                    {"uid":"cpu__main","title":"Other","folderUid":"b","folderTitle":"B"}
                ]),
                p if p.ends_with("/permissions") => json!([]),
                p if p.starts_with("/api/folders/") => {
                    json!({"uid":uid,"title":uid.to_uppercase()})
                }
                p if p.starts_with("/api/dashboards/uid/") => {
                    json!({"dashboard":{"uid":uid,"title":"CPU"}})
                }
                p if p.ends_with("/dashboards") => json!({
                    "apiVersion":format!("dashboard.grafana.app/{version}"),
                    "kind":"DashboardList","items":[]
                }),
                p if p.starts_with("/apis/") => {
                    reads += 1;
                    let folder = if uid == "cpu__main" && !(same_folder && version == "v2") {
                        "b"
                    } else {
                        "a"
                    };
                    json!({"metadata":{"name":uid,"annotations":{"grafana.app/folder":folder}},"spec":{}})
                }
                _ => panic!("unexpected {path}"),
            }))
        };
        let result = export_dashboards_in_scope_with_request(&mut request, &args, None, None);
        if same_folder {
            assert!(result
                .err()
                .unwrap()
                .to_string()
                .contains("same export path"));
            assert!(!args.output_dir.exists());
        } else {
            assert_eq!(result.unwrap().exported_count, 3);
            assert_eq!(reads, 6);
            for lane in ["resource-v1", "resource-v2"] {
                let dir = args.output_dir.join(lane);
                assert!(dir.join("objects/A/cpu_main.json").exists());
                assert!(dir.join("objects/B/cpu_main.json").exists());
                let index: Value =
                    serde_json::from_slice(&fs::read(dir.join("index.json")).unwrap()).unwrap();
                assert_eq!(index.as_array().unwrap().len(), 3);
            }
        }
    }
}

#[test]
fn native_only_collision_in_second_lane_leaves_no_first_lane_files() {
    let temp = tempfile::tempdir().unwrap();
    let args = args(temp.path().join("export"), DashboardResourceFormat::All);
    let mut request = |_: Method, path: &str, _: &[(String, String)], _: Option<&Value>| {
        let (version, names) = if path.contains("/v1/") {
            ("v1", vec!["first"])
        } else {
            ("v2", vec!["cpu_main", "cpu__main"])
        };
        let items = names
            .into_iter()
            .map(|name| json!({"metadata":{"name":name},"spec":{}}))
            .collect::<Vec<_>>();
        Ok(Some(json!({
            "apiVersion":format!("dashboard.grafana.app/{version}"),
            "kind":"DashboardList","items":items
        })))
    };
    let result = export_dashboards_in_scope_with_request(&mut request, &args, None, None);
    assert!(result
        .err()
        .unwrap()
        .to_string()
        .contains("same export path"));
    assert!(!args.output_dir.exists());
}

#[test]
fn empty_native_exports_write_lanes_and_reject_stale_objects() {
    for format in [
        DashboardResourceFormat::V1,
        DashboardResourceFormat::V2,
        DashboardResourceFormat::All,
    ] {
        let temp = tempfile::tempdir().unwrap();
        let args = args(temp.path().join("export"), format);
        let mut request = |_: Method, path: &str, _: &[(String, String)], _: Option<&Value>| {
            let version = if path.contains("/v1/") { "v1" } else { "v2" };
            Ok(Some(
                json!({"apiVersion":format!("dashboard.grafana.app/{version}"),"kind":"DashboardList","metadata":{},"items":[]}),
            ))
        };
        let result =
            export_dashboards_in_scope_with_request(&mut request, &args, None, None).unwrap();
        assert_eq!(result.exported_count, 0);
        let root: Value =
            serde_json::from_slice(&fs::read(args.output_dir.join("index.json")).unwrap()).unwrap();
        assert_eq!(root["items"], json!([]));
        for lane in selected_resource_lanes(format).unwrap() {
            let dir = args.output_dir.join(lane.dir_name);
            assert!(dir.join("objects").is_dir());
            assert_eq!(
                serde_json::from_slice::<Value>(&fs::read(dir.join("index.json")).unwrap())
                    .unwrap(),
                json!([])
            );
            let metadata: Value =
                serde_json::from_slice(&fs::read(dir.join(EXPORT_METADATA_FILENAME)).unwrap())
                    .unwrap();
            assert_eq!(metadata["dashboardCount"], 0);
        }
        let lane = selected_resource_lanes(format).unwrap()[0];
        let stale = args
            .output_dir
            .join(lane.dir_name)
            .join("objects/stale.json");
        fs::write(&stale, r#"{"kind":"Dashboard"}"#).unwrap();
        assert!(export_dashboards_in_scope_with_request(&mut request, &args, None, None).is_err());
        assert!(stale.exists());
        let mut populated = |_: Method, path: &str, _: &[(String, String)], _: Option<&Value>| {
            let version = if path.contains("/v1/") { "v1" } else { "v2" };
            Ok(Some(
                json!({"apiVersion":format!("dashboard.grafana.app/{version}"),"kind":"DashboardList","metadata":{},"items":[{"metadata":{"name":"new"},"spec":{}}]}),
            ))
        };
        assert!(
            export_dashboards_in_scope_with_request(&mut populated, &args, None, None).is_err()
        );
        assert!(!args
            .output_dir
            .join(lane.dir_name)
            .join("objects/new.json")
            .exists());
    }
}
