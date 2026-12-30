use crate::dashboard::dashboard_rust_tests::{make_import_args, write_basic_raw_export};
use crate::dashboard::import::import_dashboards_with_request;
use crate::dashboard::DATASOURCE_INVENTORY_FILENAME;
use reqwest::Method;
use serde_json::{json, Value};
use std::fs;

#[test]
fn cross_org_datasource_preflight_blocks_mismatch_denial_and_ambiguous_source() {
    let temp = tempfile::tempdir().unwrap();
    let raw = temp.path().join("raw");
    write_basic_raw_export(
        &raw,
        "1",
        "Source",
        "cpu",
        "CPU",
        "metrics",
        "prometheus",
        "timeseries",
        "ops",
        "Ops",
        "expr",
        "up",
    );
    fs::write(
        raw.join("dash.json"),
        json!({"dashboard":{"uid":"cpu","title":"CPU","schemaVersion":38,
            "panels":[{"datasource":{"uid":"metrics"}}]}})
        .to_string(),
    )
    .unwrap();
    let inventory = raw.join(DATASOURCE_INVENTORY_FILENAME);
    let rows: Value = serde_json::from_slice(&fs::read(&inventory).unwrap()).unwrap();
    let mut other = rows[0].clone();
    other["orgId"] = json!("2");
    other["org"] = json!("Destination");
    other["type"] = json!("loki");

    for ambiguous in [false, true] {
        if ambiguous {
            fs::write(&inventory, json!([rows[0], other]).to_string()).unwrap();
        }
        for dry_run in [true, false] {
            let mut args = make_import_args(raw.clone());
            args.org_id = Some(2);
            args.dry_run = dry_run;
            for status in [401, 403, 200] {
                let error = import_dashboards_with_request(
                    |method, path, _, _| {
                        assert_eq!(method, Method::GET);
                        assert_eq!(path, "/api/datasources");
                        if status != 200 {
                            return Err(crate::common::api_response(status, path, "denied"));
                        }
                        Ok(Some(
                            json!([{"orgId":2,"uid":"metrics","name":"metrics","type":"loki"}]),
                        ))
                    },
                    &args,
                )
                .unwrap_err();
                if status != 200 {
                    assert_eq!(error.status_code(), Some(status), "{error}");
                } else {
                    let expected = if ambiguous {
                        "conflicting types"
                    } else {
                        "type mismatch"
                    };
                    assert!(error.to_string().contains(expected), "{error}");
                }
            }
        }
    }
}
