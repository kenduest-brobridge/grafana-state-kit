use std::process::Command;

#[test]
fn interactive_mapping_error_suggests_noninteractive_preview() {
    let output = Command::new(env!("CARGO_BIN_EXE_grafana-util"))
        .args([
            "dashboard",
            "import",
            "--profile",
            "nonexistent-mapping-conflict-test",
            "--interactive",
            "--map-datasource",
            "old=new",
        ])
        .output()
        .unwrap();
    assert!(!output.status.success());
    let error = String::from_utf8_lossy(&output.stderr);
    assert!(error.contains("Remove --interactive"), "{error}");
    assert!(error.contains("--dry-run"), "{error}");
}
