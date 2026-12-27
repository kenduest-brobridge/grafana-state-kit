use super::*;

#[test]
fn offline_diff_rejects_mismatched_or_incomplete_files() {
    let dir = tempfile::tempdir().unwrap();
    let args = ResourceDiffArgs {
        before: dir.path().join("a"),
        after: dir.path().join("b"),
        full_visibility: true,
    };
    let data = json!({"schema":SCHEMA,"kind":"variables","api_version":"v2","namespace":"default",
        "source_id":"lab","redacted":true,"importable":false,"status":"complete","count":0,"items":[]});
    write_json_file(&args.before, &data, false).unwrap();
    write_json_file(&args.after, &data, false).unwrap();
    diff(&args).unwrap();
    for (key, value) in [
        ("source_id", json!("other")),
        ("namespace", json!("other")),
        ("count", json!(1)),
        ("api_version", json!("v1")),
        ("spec", json!("SENTINEL")),
        ("importable", json!(true)),
        ("status", json!("unauthorized")),
        ("status", json!("unknown")),
    ] {
        let mut altered = data.clone();
        altered[key] = value;
        write_json_file(&args.after, &altered, true).unwrap();
        assert!(diff(&args).is_err());
    }
}

fn variable(name: &str, version: &str) -> Value {
    json!({"metadata":{"name":name,"resourceVersion":version,"annotations":{"private":"SENTINEL"}},
 "spec":{"kind":"CustomVariable","spec":{"query":"SENTINEL"}},"status":{"error":"SENTINEL"}})
}

#[test]
fn snapshots_sort_and_exclude_unreviewed_fields() {
    let a = variable("a", "1");
    let b = variable("b", "2");
    let kind = ResourceKind::Variables;
    let rows = project(kind, vec![b.clone(), a.clone()]).unwrap();
    assert_eq!(rows, project(kind, vec![a.clone(), b]).unwrap());
    assert!(!serde_json::to_string(&rows).unwrap().contains("SENTINEL"));
    assert!(project(kind, vec![a.clone(), a]).is_err());
    for kind in [
        ResourceKind::AppAlertRules,
        ResourceKind::RecordingRules,
        ResourceKind::RuleSequences,
    ] {
        let data = json!({"metadata":{"name":"rule","resourceVersion":"1"},"spec":{"expressions":{"A":{"model":"SENTINEL"}},"title":"SENTINEL","recordingRules":[{"name":"SENTINEL"}]}});
        let result = project(kind, vec![data]).unwrap();
        assert!(!serde_json::to_string(&result).unwrap().contains("SENTINEL"));
    }
}

#[test]
fn visibility_and_revision_control_snapshot_diff() {
    let kind = ResourceKind::Variables;
    let rows = project(kind, vec![variable("a", "1")]).unwrap();
    assert_eq!(compare(&rows, &rows, false)["status"], "unchanged");
    assert_eq!(compare(&rows, &[], false)["status"], "unknown");
    assert_eq!(compare(&rows, &[], true)["deleted"], json!(["a"]));
    let next = project(kind, vec![variable("a", "2"), variable("b", "1")]).unwrap();
    let out = compare(&rows, &next, false);
    assert_eq!(out["changed"], json!(["a"]));
    assert_eq!(out["added"], json!(["b"]));
}
