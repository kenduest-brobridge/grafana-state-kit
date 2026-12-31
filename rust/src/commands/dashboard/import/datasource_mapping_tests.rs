use super::import_dashboards_with_request;
use crate::dashboard::{DashboardCliArgs, DashboardCommand, ImportArgs};
use clap::Parser;
use serde_json::json;
use std::fs;
use tempfile::tempdir;

#[test]
fn rejects_invalid_duplicate_or_unused_mappings_without_writes() {
    let dir = tempdir().unwrap();
    fs::write(dir.path().join("cpu.json"),json!({"uid":"cpu","title":"CPU","schemaVersion":39,
        "panels":[{"datasource":"old"},{"datasource":{"uid":"[[old]]"}},{"datasource":{"uid":"$old"}}]
    }).to_string()).unwrap();
    for pair in [
        "old=next",
        "old=",
        "=new",
        "old=old",
        "$old=new",
        "old=[[new]]",
        "old=__expr__",
        "old=other=more",
    ] {
        let mut a = args(&["--map-datasource", pair]);
        a.input_dir = dir.path().into();
        let err = import_dashboards_with_request(|_, path, _, _| panic!("unexpected {path}"), &a)
            .unwrap_err()
            .to_string();
        assert!(err.contains("--map-datasource"), "{err}");
    }
    let a = args(&["--map-datasource", "old=a", "--map-datasource", "old=b"]);
    assert!(
        import_dashboards_with_request(|_, _, _, _| unreachable!(), &a)
            .unwrap_err()
            .to_string()
            .contains("Duplicate")
    );
    assert!(DashboardCliArgs::try_parse_from([
        "grafana-util",
        "import",
        "--map-datasource",
        "old=new",
        "--use-export-org"
    ])
    .is_err());
}

#[test]
fn interactive_mapping_validates_pairs_and_preserves_single_org_scope() {
    let mut args = args(&["--interactive", "--map-datasource", "old=new"]);
    super::datasource_mapping::validate_options(&args).unwrap();
    args.use_export_org = true;
    assert!(super::datasource_mapping::validate_options(&args).is_err());
    args.use_export_org = false;
    args.map_datasource.push("old=another".into());
    assert!(super::datasource_mapping::validate_options(&args).is_err());
}

#[cfg(feature = "tui")]
#[test]
fn interactive_mapping_checks_selected_documents_against_the_review() {
    use super::datasource_mapping::MappedDashboards;
    let dir = tempdir().unwrap();
    let file = dir.path().join("cpu.json");
    let mut args = args(&["--interactive", "--map-datasource", "old=new"]);
    let files = std::slice::from_ref(&file);
    let mut doc = json!({"uid":"cpu","title":"CPU","schemaVersion":39,
        "panels":[{"datasource":{"uid":"old","type":"prometheus"}}]});
    fs::write(&file, doc.to_string()).unwrap();
    let mut cache = super::ImportLookupCache::default();
    args.map_datasource.push("other=another".into());
    let reviewed = MappedDashboards::review_document(&args, &file, dir.path(), None).unwrap();
    assert_eq!(reviewed["panels"][0]["datasource"]["uid"], "new");
    assert!(MappedDashboards::prepare(&args, files, dir.path(), None).is_err());
    args.map_datasource.pop();
    let prepared = MappedDashboards::prepare(&args, files, dir.path(), None).unwrap();
    assert!(prepared.verify_review(&args, &cache).is_err());
    cache.reviewed_sources.insert(file.clone(), reviewed);
    prepared.verify_review(&args, &cache).unwrap();
    doc["title"] = json!("Changed");
    fs::write(&file, doc.to_string()).unwrap();
    let changed = MappedDashboards::prepare(&args, files, dir.path(), None).unwrap();
    assert!(changed.verify_review(&args, &cache).is_err());
    assert_eq!(prepared.load(&file).unwrap()["title"], "CPU");
}

#[test]
fn inventory_type_must_be_fixed_and_match_target_before_writes() {
    let dir = tempdir().unwrap();
    let raw = dir.path().join("raw");
    fs::create_dir(&raw).unwrap();
    fs::write(
        raw.join("cpu.json"),
        json!({"uid":"cpu","title":"CPU","schemaVersion":39,
            "panels":[{"datasource":{"uid":"old"}}]
        })
        .to_string(),
    )
    .unwrap();
    let mut a = args(&["--map-datasource", "old=next"]);
    a.input_dir = dir.path().into();
    for kind in ["$ds", "[[ds]]", "prometheus"] {
        fs::write(raw.join("datasources.json"),json!([{"uid":"old","name":"Metrics","type":kind,"orgId":"1","org":"Dev","url":"","access":"proxy","isDefault":"false"}]).to_string()).unwrap();
        for dry in [true, false] {
            a.dry_run = dry;
            a.yes = !dry;
            let err = import_dashboards_with_request(
                |_, path, _, _| {
                    assert_eq!(kind, "prometheus");
                    assert_eq!(path, "/api/datasources");
                    Ok(Some(json!([{"uid":"next","name":"Metrics","type":"loki"}])))
                },
                &a,
            )
            .unwrap_err()
            .to_string();
            assert!(
                err.contains(if kind == "prometheus" {
                    "type mismatch"
                } else {
                    "Cannot verify"
                }),
                "{err}"
            );
        }
    }
}

#[test]
fn v2_maps_only_dataquery_references_and_checks_group() {
    let dir = tempdir().unwrap();
    let file = dir.path().join("cpu.json");
    let original=json!({"apiVersion":"dashboard.grafana.app/v2","kind":"Dashboard","metadata":{"name":"cpu"},
        "spec":{"title":"CPU","elements":{},"variables":[{"kind":"QueryVariable","spec":{
            "query":{"kind":"DataQuery","group":"prometheus","datasource":{"name":"old"},"spec":{"expr":"old","datasource":{"name":"old"}}}
        }}]}}).to_string();
    fs::write(&file, &original).unwrap();
    let mut a = args(&[
        "--input-format",
        "resource-v2",
        "--map-datasource",
        "old=next",
    ]);
    a.input_dir = dir.path().into();
    for dry in [true, false] {
        a.dry_run = dry;
        a.yes = !dry;
        for kind in ["loki", "prometheus"] {
            let mut writes = 0;
            let result = import_dashboards_with_request(
                |method, path, _, body| {
                    if method == reqwest::Method::POST {
                        writes += 1;
                        let query = &body.unwrap()["spec"]["variables"][0]["spec"]["query"];
                        assert_eq!(query["datasource"]["name"], "next");
                        assert_eq!(query["spec"]["expr"], "old");
                        assert_eq!(query["spec"]["datasource"]["name"], "old");
                        return Ok(body.cloned());
                    }
                    match path {
                        "/api/org" => Ok(Some(json!({"id":1}))),
                        "/api/datasources" => Ok(Some(json!([{"uid":"next","type":kind}]))),
                        _ if path.ends_with("/dashboards") => Ok(Some(
                            json!({"kind":"DashboardList","apiVersion":"dashboard.grafana.app/v2","metadata":{},"items":[]}),
                        )),
                        _ => Err(crate::common::api_response(404, path, "not found")),
                    }
                },
                &a,
            );
            if kind == "loki" {
                assert!(result.unwrap_err().to_string().contains("type mismatch"));
            } else {
                assert_eq!(result.unwrap(), 1);
            }
            assert_eq!(writes, usize::from(!dry && kind == "prometheus"));
            assert_eq!(fs::read_to_string(&file).unwrap(), original);
        }
    }
}

fn args(extra: &[&str]) -> ImportArgs {
    let mut argv = vec!["grafana-util", "import", "--input-dir", "./raw"];
    argv.extend_from_slice(extra);
    match DashboardCliArgs::try_parse_from(argv).unwrap().command {
        DashboardCommand::Import(args) => args,
        _ => unreachable!(),
    }
}

#[test]
fn maps_classic_references_once_without_changing_query_or_source() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("cpu.json");
    let original = json!({"uid":"cpu","title":"CPU","schemaVersion":39,"panels":[{
        "datasource":{"uid":"old","type":"prometheus"},
        "targets":[{"datasource":{"uid":"next","type":"prometheus"},"expr":"old"},
                   {"datasource":{"uid":"${old}","type":"prometheus"}}]
    }]})
    .to_string();
    fs::write(&path, &original).unwrap();
    let mut a = args(&[
        "--map-datasource",
        "old=next",
        "--map-datasource",
        "next=last",
    ]);
    a.input_dir = dir.path().into();
    for dry in [true, false] {
        a.dry_run = dry;
        a.yes = !dry;
        let mut writes = 0;
        import_dashboards_with_request(|_,path,_,body| match path {
            "/api/datasources" => Ok(Some(json!([{"uid":"next","name":"A","type":"prometheus"},{"uid":"last","name":"B","type":"prometheus"}]))),
            "/api/search" => Ok(Some(json!([]))),
            "/api/dashboards/db" => {
                writes+=1;
                let panel=&body.unwrap()["dashboard"]["panels"][0];
                assert_eq!(panel["datasource"]["uid"],"next");
                assert_eq!(panel["targets"][0]["datasource"]["uid"],"last");
                assert_eq!(panel["targets"][0]["expr"],"old");
                assert_eq!(panel["targets"][1]["datasource"]["uid"],"${old}");
                Ok(Some(json!({"status":"success","uid":"cpu"})))
            }
            _=>panic!("unexpected {path}"),
        },&a).unwrap();
        assert_eq!(writes, usize::from(!dry));
        assert_eq!(fs::read_to_string(&path).unwrap(), original);
    }
}
