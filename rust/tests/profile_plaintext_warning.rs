use std::process::{Command, Output};

fn add(config: &std::path::Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_grafana-util"))
        .env("GRAFANA_UTIL_CONFIG", config)
        .args([
            "config",
            "profile",
            "add",
            "dev",
            "--url",
            "https://example.com",
        ])
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn warns_only_when_a_credential_is_stored_in_plaintext() {
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("config.yaml");
    for args in [
        vec!["--token", "test-token"],
        vec![
            "--basic-user",
            "admin",
            "--basic-password",
            "test-password",
            "--overwrite",
            "--store-secret",
            "file",
        ],
    ] {
        let output = add(&config, &args);
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let stderr = String::from_utf8(output.stderr).unwrap();
        let stdout = String::from_utf8(output.stdout).unwrap();
        assert!(stderr.contains("plaintext"));
        assert!(stderr.contains("--token-env"));
        assert!(stderr.contains("--password-env"));
        assert!(stderr.contains("encrypted-file"));
        assert!(!stdout.contains("plaintext"));
        assert!(!stderr.contains("test-token") && !stderr.contains("test-password"));
        assert!(!stdout.contains("test-token") && !stdout.contains("test-password"));
    }
    let duplicate = add(&config, &["--token", "test-token"]);
    assert!(!duplicate.status.success());
    assert!(String::from_utf8_lossy(&duplicate.stderr).contains("--overwrite"));
    assert!(!String::from_utf8_lossy(&duplicate.stderr).contains("plaintext"));
    let legacy = add(
        &config,
        &["--token-env", "TEST_TOKEN", "--replace-existing"],
    );
    assert!(!legacy.status.success());
    for args in [
        vec!["--token-env", "TEST_TOKEN", "--overwrite"],
        vec![
            "--basic-user",
            "admin",
            "--password-env",
            "TEST_PASSWORD",
            "--overwrite",
        ],
        vec![
            "--token",
            "test-token",
            "--store-secret",
            "encrypted-file",
            "--overwrite",
        ],
    ] {
        let output = add(&config, &args);
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(!String::from_utf8_lossy(&output.stderr).contains("plaintext"));
    }
}
