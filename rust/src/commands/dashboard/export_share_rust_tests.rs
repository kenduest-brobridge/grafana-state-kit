use super::*;

#[derive(clap::Parser)]
struct Parsed {
    #[command(flatten)]
    args: ExportArgs,
}

#[test]
fn sharing_classic_uses_unique_inputs_and_resets_saved_values_without_reading_org() {
    use clap::Parser;
    for names in [
        ["Prod-East", "Prod East", "Prod East 2"],
        ["Prod East 2", "Prod East", "Prod-East"],
    ] {
        let dir = tempfile::tempdir().unwrap();
        let mut args =
            Parsed::try_parse_from(["export", "--dashboard-uid", "__cpu", "--share-externally"])
                .unwrap()
                .args;
        args.output_dir = dir.path().to_path_buf();
        let mut panels = Vec::new();
        let mut variables = vec![
            json!({"type":"query","current":{"value":"private"},"refresh":0,"options":["private"]}),
            json!({"name":"unused","type":"datasource","current":{"value":"private"}}),
            json!({"name":"ds","type":"datasource","query":"prometheus","current":{"value":"uid0"}}),
        ];
        let mut sources = Vec::new();
        for (i, name) in names.iter().enumerate() {
            let uid = format!("uid{i}");
            panels.push(json!({"type":"timeseries","datasource":{"type":"prometheus","uid":uid}}));
            sources.push(json!({"name":name,"type":"prometheus","uid":uid}));
            variables.push(json!({"type":"constant","name":name,"query":i}));
        }
        panels.push(json!({"type":"timeseries","datasource":"$ds"}));
        let dashboard =
            json!({"uid":"__cpu","title":"CPU","panels":panels,"templating":{"list":variables}});
        let mut request = |method, path: &str, _: &[(String, String)], _: Option<&Value>| {
            assert_eq!(method, Method::GET);
            Ok(Some(match path {
                "/api/dashboards/uid/__cpu" => json!({"dashboard":dashboard}),
                "/api/datasources" => json!(sources),
                _ => panic!("unexpected request to {path}"),
            }))
        };
        super::super::export_dashboards_with_request(&mut request, &args).unwrap();
        let text =
            std::fs::read_to_string(dir.path().join("share/__cpu.classic.external.json")).unwrap();
        assert!(!text.contains("private"));
        let out: Value = serde_json::from_str(&text).unwrap();
        let list = &out["templating"]["list"];
        assert_eq!(list[0]["refresh"], 1);
        assert_eq!(list[1]["current"], json!({}));
        assert_eq!(
            list[2]["current"]["value"],
            out["panels"][0]["datasource"]["uid"]
        );
        let names = out["__inputs"]
            .as_array()
            .unwrap()
            .iter()
            .map(|i| i["name"].as_str().unwrap())
            .collect::<std::collections::BTreeSet<_>>();
        assert_eq!(names.len(), 6);
    }
}

fn resource() -> Value {
    json!({"apiVersion":"dashboard.grafana.app/v2","kind":"Dashboard",
        "metadata":{"name":"cpu","namespace":"default","resourceVersion":"7","uid":"internal",
            "managedFields":[{}],"annotations":{"grafana.app/folder":"team","custom":"keep","grafana.app/createdBy":"me"},
            "labels":{"team":"ops","grafana.app/test":"internal"}},
        "spec":{"elements":{},"variables":[],"annotations":[]},"status":{"phase":"ready"}})
}

#[test]
fn sharing_v2_preserves_resource_identity_locally_and_blocks_external_library_panels() {
    let mut doc = resource();
    doc["spec"]["elements"]["shared"] = json!({"kind":"LibraryPanel"});
    let local = share_v2(doc.clone(), None).unwrap();
    assert_eq!(local["spec"], doc["spec"]);
    assert_eq!(local["metadata"]["uid"], "internal");
    assert_eq!(local["metadata"]["namespace"], "default");
    assert!(local["metadata"].get("managedFields").is_none());
    assert!(local["metadata"]["annotations"]
        .get("grafana.app/folder")
        .is_none());
    assert!(local.get("status").is_none());
    assert!(share_v2(doc, Some(&build_datasource_catalog(&[])))
        .unwrap_err()
        .to_string()
        .contains("inline library panel"));
}

#[test]
fn sharing_v2_deduplicates_datasources_across_panels_sections_variables_and_annotations() {
    let mut doc = resource();
    let query =
        |uid: &str| json!({"group":"prometheus","datasource":{"name":uid},"labels":{"keep":"ok"}});
    let queries = ["a", "b", "$ds", "${ds}", "-- Dashboard --"]
        .map(|uid| json!({"spec":{"query":query(uid)}}));
    doc["spec"]["elements"]["p"] =
        json!({"kind":"Panel","spec":{"data":{"spec":{"queries":queries}}}});
    let row = json!({"kind":"RowsLayoutRow","spec":{"variables":[
        {"kind":"DatasourceVariable","spec":{"name":"ds","current":{"value":"a"}}},
        {"kind":"AdhocVariable","group":"prometheus","datasource":{"name":"b"},"spec":{"name":"filters"}},
        {"kind":"GroupByVariable","group":"prometheus","datasource":{"name":"$ds"},"spec":{"name":"group"}}
    ]}});
    let tab = json!({"kind":"TabsLayoutTab","spec":{"layout":{"kind":"RowsLayout","spec":{"rows":[row]}}}});
    doc["spec"]["layout"] = json!({"kind":"TabsLayout","spec":{"tabs":[tab]}});
    doc["spec"]["variables"] = json!([{"kind":"QueryVariable","spec":{"query":query("a"),"options":["old"],"current":{"value":"old"}}}]);
    doc["spec"]["annotations"] = json!([{"spec":{"query":query("b")}}]);
    let ds = json!({"name":"Metrics","uid":"a"});
    let catalog = build_datasource_catalog(&[ds.as_object().unwrap().clone()]);
    let out = share_v2(doc, Some(&catalog)).unwrap();
    assert_eq!(
        out["metadata"],
        json!({"name":"cpu","annotations":{"custom":"keep"},"labels":{"team":"ops"}})
    );
    let spec = &out["spec"];
    let q = &spec["elements"]["p"]["spec"]["data"]["spec"]["queries"];
    let label = "grafana.app/export-label";
    assert!(q[0]["spec"]["query"].get("datasource").is_none());
    assert_eq!(q[0]["spec"]["query"]["labels"][label], "prometheus-1");
    assert_eq!(q[1]["spec"]["query"]["labels"][label], "prometheus-2");
    for (i, uid) in [(2, "$ds"), (3, "${ds}")] {
        let query = &q[i]["spec"]["query"];
        assert_eq!(query["datasource"]["name"], uid);
        assert_eq!(query["labels"][label], "prometheus-1");
        assert_eq!(
            query["labels"]["grafana.app/export-datasource-name"],
            "Metrics"
        );
        assert_eq!(query["labels"]["keep"], "ok");
    }
    assert_eq!(q[4]["spec"]["query"], query("-- Dashboard --"));
    let vars = spec
        .pointer("/layout/spec/tabs/0/spec/layout/spec/rows/0/spec/variables")
        .unwrap();
    assert_eq!(vars[0]["spec"]["current"], json!({"text":"","value":""}));
    assert_eq!(vars[1]["labels"][label], "prometheus-2");
    assert!(vars[1].get("datasource").is_none());
    assert_eq!(vars[2]["datasource"]["name"], "$ds");
    assert_eq!(vars[2]["labels"][label], "prometheus-1");
    assert_eq!(spec["variables"][0]["spec"]["options"], json!([]));
    assert_eq!(spec["variables"][0]["spec"]["current"]["value"], "");
    assert_eq!(
        spec["annotations"][0]["spec"]["query"]["labels"][label],
        "prometheus-2"
    );
}
