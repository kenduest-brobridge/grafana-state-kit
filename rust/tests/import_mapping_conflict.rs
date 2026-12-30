use std::process::Command;

#[test]
fn interactive_mapping_checks_pairs_before_loading_profile() {
    for (pair, expected) in [
        ("old=old", "two distinct fixed datasource UIDs"),
        ("old=new", "nonexistent-mapping-conflict-test"),
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_grafana-util"))
            .current_dir(tempfile::tempdir().unwrap().path())
            .args([
                "dashboard",
                "import",
                "./input",
                "--profile",
                "nonexistent-mapping-conflict-test",
                "--interactive",
                "--map-datasource",
                pair,
            ])
            .output()
            .unwrap();
        assert!(!output.status.success());
        let error = String::from_utf8_lossy(&output.stderr);
        assert!(error.contains(expected), "{error}");
    }
}
