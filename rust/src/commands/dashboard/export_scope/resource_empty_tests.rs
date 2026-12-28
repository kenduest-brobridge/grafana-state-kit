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
