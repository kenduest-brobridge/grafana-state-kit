use super::*;
use crate::dashboard::{DashboardCliArgs, DashboardCommand};
use clap::Parser;
use serde_json::json;

#[test]
fn typed_actions_keep_review_fingerprint_and_write_selection() {
    let DashboardCommand::Import(args) =
        DashboardCliArgs::try_parse_from(["grafana-util", "import", "--overwrite", "--dry-run"])
            .unwrap()
            .command
    else {
        unreachable!()
    };
    let document = json!({
        "apiVersion": API_VERSION,
        "kind": "Dashboard",
        "metadata": {"name": "cpu", "namespace": "default"},
        "spec": {"title": "CPU"}
    });
    let resource = ResourceV2ImportDocument {
        path: "cpu.json".into(),
        name: "cpu".into(),
        document: document.clone(),
    };
    let mut live = document.clone();
    live["metadata"]["resourceVersion"] = json!("17");
    let mut changed = live.clone();
    changed["spec"]["title"] = json!("Old");
    for (target, label, writes) in [
        (None, "create", true),
        (Some(live), "no_change", false),
        (Some(changed), "update", true),
    ] {
        let item = plan_resource(resource.clone(), target.clone(), &args, "default").unwrap();
        assert_eq!(item.writes(), writes);
        let mut expected = super::super::fingerprint::Fingerprint::new(&args).unwrap();
        expected
            .add(&("default", &document, &target, &item.desired, label))
            .unwrap();
        let actual = review_token(&args, "default", &[item]).unwrap().unwrap();
        assert_eq!(actual, expected.token().unwrap());
    }
}
