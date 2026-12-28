use super::super::{apply, dry_run};
use crate::common::api_response;
use crate::dashboard::dashboard_rust_tests::make_import_args;
use reqwest::Method;
use serde_json::{json, Value};
use std::fs;

#[test]
fn invalid_folder_metadata_stops_the_whole_classic_batch() {
    for meta in [json!([]), json!({"folderUid":123})] {
        let root = tempfile::tempdir().unwrap();
        let mut args = make_import_args(root.path().to_owned());
        for uid in ["a", "b"] {
            let mut doc =
                json!({"dashboard":{"uid":uid,"title":uid,"schemaVersion":39,"panels":[]}});
            if uid == "b" {
                doc["meta"] = meta.clone();
            }
            fs::write(root.path().join(format!("{uid}.json")), doc.to_string()).unwrap();
        }
        for preview in [true, false] {
            args.dry_run = preview;
            let request =
                |method: Method, path: &str, _: &[(String, String)], _: Option<&Value>| match (
                    method.as_str(),
                    path,
                ) {
                    ("GET", "/api/search") => Ok(Some(json!([]))),
                    ("GET", _) => Err(api_response(404, path, "missing")),
                    _ => panic!("unexpected write {method} {path}"),
                };
            let result = if preview {
                dry_run::collect_import_dry_run_report_with_request(request, &args).map(|_| ())
            } else {
                apply::import_dashboards_with_request(request, &args).map(|_| ())
            };
            assert!(result.unwrap_err().to_string().contains("meta"));
        }
    }
}

#[test]
fn malformed_or_duplicate_root_membership_is_not_a_valid_folder_index() {
    let root = tempfile::tempdir().unwrap();
    for rows in [
        json!([{"uid":"cpu","folderUid":123}]),
        json!([{"uid":"cpu","folderUid":""},{"uid":"cpu","folderUid":""}]),
    ] {
        fs::write(root.path().join("index.json"), rows.to_string()).unwrap();
        assert!(super::read_indexed_folders(root.path(), &Default::default()).is_err());
    }
}

#[test]
fn indexed_folder_identity_is_checked_for_preview_and_apply() {
    let root = tempfile::tempdir().unwrap();
    let mut args = make_import_args(root.path().to_owned());
    args.ensure_folders = true;
    fs::write(
        root.path().join("index.json"),
        r#"[{"uid":"cpu","folderUid":"leaf","folderPath":"B / Same","orgId":"1"}]"#,
    )
    .unwrap();
    for (wrapped, actual_uid, parent, inventory_parent, expected) in [
        (false, "other", "B", "B", "Folder conflict"),
        (true, "leaf", "A", "B", "Folder conflict"),
        (false, "leaf", "B", "A", "Conflicting folder path"),
        (true, "leaf", "B", "B", ""),
        (false, "leaf", "B", "B", ""),
    ] {
        let dashboard = json!({"uid":"cpu","title":"CPU","schemaVersion":38});
        let source = if wrapped {
            json!({"dashboard":dashboard, "meta":{"folderUid":"leaf"}})
        } else {
            dashboard
        };
        fs::write(root.path().join("cpu.json"), source.to_string()).unwrap();
        fs::write(
            root.path().join("folders.json"),
            json!([
                {"uid":"A","title":"A","path":"A","orgId":"1","org":"Main"},
                {"uid":"B","title":"B","path":"B","orgId":"1","org":"Main"},
                {"uid":"leaf","title":"Same","path":"B / Same","parentUid":inventory_parent,"orgId":"1","org":"Main"}
            ]).to_string(),
        ).unwrap();
        for preview in [true, false] {
            args.dry_run = preview;
            args.json = preview;
            let mut posted = false;
            let request =
                |method: Method, path: &str, _: &[(String, String)], body: Option<&Value>| match (
                    method.as_str(),
                    path,
                ) {
                    ("GET", "/api/search") => Ok(Some(json!([]))),
                    ("GET", "/api/dashboards/uid/cpu") => Err(api_response(404, path, "missing")),
                    ("GET", "/api/folders/A") => Ok(Some(json!({"uid":"A","title":"A"}))),
                    ("GET", "/api/folders/B") => Ok(Some(json!({"uid":"B","title":"B"}))),
                    ("GET", "/api/folders/leaf") => Ok(Some(json!({
                        "uid":actual_uid,"title":"Same","parents":[{"uid":parent,"title":parent}]
                    }))),
                    ("POST", "/api/dashboards/db") if !preview && expected.is_empty() => {
                        assert_eq!(body.unwrap()["folderUid"], "leaf");
                        posted = true;
                        Ok(Some(json!({"status":"success","uid":"cpu"})))
                    }
                    _ => panic!("Unexpected {method} {path}"),
                };
            let result = if preview {
                dry_run::collect_import_dry_run_report_with_request(request, &args).map(|report| {
                    if expected.is_empty() {
                        assert_eq!(report.dashboard_records[0][3], "B / Same");
                        assert_eq!(report.dashboard_records[0][4], "B / Same");
                    }
                })
            } else {
                apply::import_dashboards_with_request(request, &args).map(|_| ())
            };
            if expected.is_empty() {
                result.unwrap();
                assert_eq!(posted, !preview);
            } else {
                let error = result.unwrap_err();
                assert!(error.to_string().contains(expected), "{error}");
            }
        }
    }
}
