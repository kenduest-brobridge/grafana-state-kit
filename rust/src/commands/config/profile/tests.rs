use crate::common::{validation, Result};
use crate::profile_cli::profile_cli_render::{
    build_display_profile, render_profile_current_json, render_profile_current_text,
    render_profile_example, render_profile_validate_json, render_profile_validate_text,
    ProfileCurrentDocument, ProfileValidateCheck, ProfileValidateDocument,
};
use crate::profile_cli::profile_cli_runtime::{
    apply_profile_add_with_store, current_profile_document, health_check_message,
    should_prompt_storage, validate_selected_profile, ProfileAddAction,
};
use crate::profile_cli::{ProfileAddArgs, ProfileExampleMode, ProfileSecretStorageMode};
use crate::profile_config::{
    load_profile_config_file, resolve_connection_settings, ConnectionMergeInput, ConnectionProfile,
    SelectedProfile,
};
use crate::profile_secret_store::OsSecretStore;
use clap::{CommandFactory, Parser};
use serde_json::Value;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use tempfile::tempdir;

#[derive(Default)]
struct MemoryOsSecretStore {
    values: RefCell<BTreeMap<String, String>>,
}

#[test]
fn profile_add_help_explains_credential_persistence() {
    let mut command = crate::profile_cli::ProfileCliArgs::command();
    let help = command
        .find_subcommand_mut("add")
        .unwrap()
        .render_help()
        .to_string();
    assert!(help.contains("file (plaintext)"));
    assert!(help.contains("A prompt only hides input; it does not prevent storage"));
    assert!(help.contains("--token-env or --password-env"));
    assert!(help.contains("--store-secret os or encrypted-file"));
}

#[test]
fn profile_add_storage_choice_is_limited_to_new_interactive_prompted_credentials() {
    use crate::profile_cli::{ProfileCliArgs, ProfileCommand};
    let parse = |extra: &[&str]| {
        let mut argv = vec![
            "profile",
            "add",
            "prod",
            "--url",
            "https://example.com",
            "--prompt-token",
        ];
        argv.extend_from_slice(extra);
        let ProfileCommand::Add(args) = ProfileCliArgs::try_parse_from(argv).unwrap().command
        else {
            panic!("expected add");
        };
        args
    };
    let args = parse(&[]);
    assert_eq!(args.store_secret, None);
    assert!(should_prompt_storage(&args, true, false));
    assert!(!should_prompt_storage(&args, false, false));
    assert!(!should_prompt_storage(&args, true, true));
    let explicit = parse(&["--store-secret", "file"]);
    assert_eq!(explicit.store_secret, Some(ProfileSecretStorageMode::File));
    assert!(!should_prompt_storage(&explicit, true, false));
}

impl OsSecretStore for MemoryOsSecretStore {
    fn set_secret(&self, key: &str, value: &str) -> Result<()> {
        self.values
            .borrow_mut()
            .insert(key.to_string(), value.to_string());
        Ok(())
    }

    fn get_secret(&self, key: &str) -> Result<String> {
        self.values
            .borrow()
            .get(key)
            .cloned()
            .ok_or_else(|| validation(format!("missing key {key}")))
    }
}

#[test]
fn full_profile_example_mentions_all_secret_modes() {
    let rendered = render_profile_example(ProfileExampleMode::Full);
    assert!(rendered.contains("provider: os"));
    assert!(rendered.contains("provider: encrypted-file"));
    assert!(rendered.contains("passphrase_env: GRAFANA_UTIL_SECRET_PASSPHRASE"));
    assert!(rendered.contains("casual disclosure"));
}

#[test]
fn profile_add_creates_plaintext_profile_config() {
    let temp = tempdir().unwrap();
    let config_path = temp.path().join("grafana-util.yaml");
    let store = MemoryOsSecretStore::default();
    let result = apply_profile_add_with_store(
        &ProfileAddArgs {
            name: "dev".to_string(),
            url: "http://127.0.0.1:3000".to_string(),
            token: Some("secret-token".to_string()),
            token_env: None,
            prompt_token: false,
            basic_user: None,
            basic_password: None,
            password_env: None,
            prompt_password: false,
            org_id: None,
            timeout: Some(30),
            verify_ssl: false,
            insecure: true,
            ca_cert: None,
            set_default: true,
            replace_existing: false,
            store_secret: None,
            secret_file: None,
            prompt_secret_passphrase: false,
            secret_passphrase_env: None,
        },
        &config_path,
        &store,
    );

    assert!(result.is_ok());
    let config = load_profile_config_file(&config_path).unwrap();
    assert_eq!(config.default_profile.as_deref(), Some("dev"));
    let profile = config.profiles.get("dev").unwrap();
    assert_eq!(profile.token.as_deref(), Some("secret-token"));
    assert_eq!(profile.timeout, Some(30));
    assert_eq!(profile.insecure, Some(true));
}

#[test]
fn profile_add_creates_encrypted_file_store_ref_and_runtime_can_resolve_it() {
    let temp = tempdir().unwrap();
    let config_path = temp.path().join("nested").join("grafana-util.yaml");
    let store = MemoryOsSecretStore::default();
    let result = apply_profile_add_with_store(
        &ProfileAddArgs {
            name: "prod".to_string(),
            url: "https://grafana.example.com".to_string(),
            token: None,
            token_env: None,
            prompt_token: false,
            basic_user: Some("admin".to_string()),
            basic_password: Some("s3cr3t".to_string()),
            password_env: None,
            prompt_password: false,
            org_id: None,
            timeout: None,
            verify_ssl: true,
            insecure: false,
            ca_cert: None,
            set_default: true,
            replace_existing: false,
            store_secret: Some(ProfileSecretStorageMode::EncryptedFile),
            secret_file: None,
            prompt_secret_passphrase: false,
            secret_passphrase_env: None,
        },
        &config_path,
        &store,
    );

    assert!(result.is_ok());
    let config = load_profile_config_file(&config_path).unwrap();
    let profile = config.profiles.get("prod").unwrap();
    assert!(profile.password.is_none());
    let store_ref = profile.password_store.as_ref().unwrap();
    assert_eq!(store_ref.provider, "encrypted-file");
    assert_eq!(
        store_ref.path.as_deref(),
        Some(Path::new(".grafana-util.secrets.yaml"))
    );
    assert!(config_path
        .parent()
        .unwrap()
        .join(".grafana-util.secrets.yaml")
        .exists());
    assert!(config_path
        .parent()
        .unwrap()
        .join(".grafana-util.secrets.key")
        .exists());

    let selected = SelectedProfile {
        name: "prod".to_string(),
        source_path: config_path.clone(),
        profile: profile.clone(),
    };
    let resolved = resolve_connection_settings(
        ConnectionMergeInput {
            url: "http://127.0.0.1:3000",
            url_default: "http://127.0.0.1:3000",
            api_token: None,
            username: None,
            password: None,
            org_id: None,
            timeout: 30,
            timeout_default: 30,
            verify_ssl: false,
            insecure: false,
            ca_cert: None,
        },
        Some(&selected),
    )
    .unwrap();
    assert_eq!(resolved.username.as_deref(), Some("admin"));
    assert_eq!(resolved.password.as_deref(), Some("s3cr3t"));
    assert!(resolved.verify_ssl);
}

#[test]
fn profile_add_sets_verify_ssl_for_https_profiles_by_default() {
    let temp = tempdir().unwrap();
    let config_path = temp.path().join("grafana-util.yaml");
    let store = MemoryOsSecretStore::default();

    apply_profile_add_with_store(
        &ProfileAddArgs {
            name: "prod".to_string(),
            url: "https://grafana.example.com".to_string(),
            token: None,
            token_env: Some("GRAFANA_API_TOKEN".to_string()),
            prompt_token: false,
            basic_user: None,
            basic_password: None,
            password_env: None,
            prompt_password: false,
            org_id: None,
            timeout: None,
            verify_ssl: false,
            insecure: false,
            ca_cert: None,
            set_default: true,
            replace_existing: false,
            store_secret: Some(ProfileSecretStorageMode::File),
            secret_file: None,
            prompt_secret_passphrase: false,
            secret_passphrase_env: None,
        },
        &config_path,
        &store,
    )
    .unwrap();

    let config = load_profile_config_file(&config_path).unwrap();
    let profile = config.profiles.get("prod").unwrap();
    assert_eq!(profile.verify_ssl, Some(true));
}

#[test]
fn build_display_profile_masks_and_reveals_plaintext_secrets() {
    let selected = SelectedProfile {
        name: "prod".to_string(),
        source_path: PathBuf::from("grafana-util.yaml"),
        profile: ConnectionProfile {
            url: Some("https://grafana.example.com".to_string()),
            token: Some("abc123".to_string()),
            password: Some("secret".to_string()),
            ..ConnectionProfile::default()
        },
    };

    let masked = build_display_profile(&selected, false, None).unwrap();
    assert_eq!(masked.token.as_deref(), Some("********"));
    assert_eq!(masked.password.as_deref(), Some("********"));

    let revealed = build_display_profile(&selected, true, None).unwrap();
    assert_eq!(revealed.token.as_deref(), Some("abc123"));
    assert_eq!(revealed.password.as_deref(), Some("secret"));
}

#[test]
fn review_guard_profile_diagnostics_omit_query_and_fragment() {
    let selected = SelectedProfile {
        name: "test".to_string(),
        source_path: PathBuf::from("grafana-util.yaml"),
        profile: ConnectionProfile {
            url: Some("https://grafana.example.com/subpath?key=SENTINEL#SENTINEL".to_string()),
            token: Some("fixture".to_string()),
            ..Default::default()
        },
    };
    let shown = build_display_profile(&selected, false, None).unwrap();
    assert_eq!(
        shown.url.as_deref(),
        Some("https://grafana.example.com/subpath")
    );
    let validation = validate_selected_profile(selected, false).unwrap();
    assert!(validation
        .checks
        .iter()
        .all(|check| !check.message.contains("SENTINEL")));
}

#[test]
fn profile_regression_current_masks_credentials_and_show_strips_url_userinfo() {
    let selected = SelectedProfile {
        name: "test".to_string(),
        source_path: PathBuf::from("grafana-util.yaml"),
        profile: ConnectionProfile {
            url: Some("https://user:url-secret@grafana.example.com/subpath".to_string()),
            token: Some("token-secret".to_string()),
            password: Some("password-secret".to_string()),
            ..Default::default()
        },
    };
    let current = current_profile_document(selected.clone()).unwrap();
    let rendered = render_profile_current_json(&current).unwrap();
    assert!(!rendered.contains("-secret"));
    assert!(!render_profile_current_text(&current).contains("-secret"));
    let shown = build_display_profile(&selected, false, None).unwrap();
    assert_eq!(
        shown.url.as_deref(),
        Some("https://grafana.example.com/subpath")
    );
    assert_eq!(current.profile.as_ref(), Some(&shown));
}

#[test]
fn profile_regression_static_validation_rejects_invalid_auth_shape() {
    let mut selected = SelectedProfile {
        name: "test".to_string(),
        source_path: PathBuf::from("grafana-util.yaml"),
        profile: ConnectionProfile {
            url: Some("https://grafana.example.com".to_string()),
            username: Some("admin".to_string()),
            ..Default::default()
        },
    };
    assert!(validate_selected_profile(selected.clone(), false).is_err());
    selected.profile.password = Some("password".to_string());
    assert!(validate_selected_profile(selected.clone(), false).is_ok());
    selected.profile.token = Some("token".to_string());
    assert!(validate_selected_profile(selected, false).is_err());
}

#[test]
fn profile_regression_health_requires_healthy_database() {
    use serde_json::json;
    for health in [
        None,
        Some(json!(null)),
        Some(json!([])),
        Some(json!({})),
        Some(json!({"database": false})),
        Some(json!({"database": "failing"})),
    ] {
        assert!(health_check_message(health).is_err());
    }
    assert!(health_check_message(Some(json!({"database": "ok"}))).is_ok());
}

#[test]
fn render_profile_current_document_includes_selection_metadata() {
    let document = ProfileCurrentDocument {
        config_path: PathBuf::from("grafana-util.yaml"),
        config_exists: true,
        selected_profile: Some("prod".to_string()),
        auth_mode: "basic".to_string(),
        secret_mode: "encrypted-file".to_string(),
        profile: None,
    };

    let rendered = render_profile_current_json(&document).unwrap();
    let value: Value = serde_json::from_str(&rendered).unwrap();
    assert_eq!(value["config_path"], "grafana-util.yaml");
    assert_eq!(value["config_exists"], true);
    assert_eq!(value["selected_profile"], "prod");
    assert_eq!(value["auth_mode"], "basic");
    assert_eq!(value["secret_mode"], "encrypted-file");
    assert!(value["profile"].is_null());
    assert!(render_profile_current_text(&document).contains("selected_profile: prod"));
}

#[test]
fn render_profile_validate_document_includes_check_rows() {
    let document = ProfileValidateDocument {
        config_path: PathBuf::from("grafana-util.yaml"),
        profile: "prod".to_string(),
        valid: true,
        live_checked: true,
        auth_mode: "token".to_string(),
        secret_mode: "os".to_string(),
        checks: vec![
            ProfileValidateCheck {
                name: "selection".to_string(),
                status: "ok".to_string(),
                message: "Selected profile `prod`.".to_string(),
            },
            ProfileValidateCheck {
                name: "live".to_string(),
                status: "ok".to_string(),
                message: "Grafana /api/health succeeded.".to_string(),
            },
        ],
    };

    let rendered = render_profile_validate_json(&document).unwrap();
    let value: Value = serde_json::from_str(&rendered).unwrap();
    assert_eq!(value["config_path"], "grafana-util.yaml");
    assert_eq!(value["profile"], "prod");
    assert_eq!(value["valid"], true);
    assert_eq!(value["live_checked"], true);
    assert_eq!(value["auth_mode"], "token");
    assert_eq!(value["secret_mode"], "os");
    assert_eq!(value["checks"].as_array().map(Vec::len), Some(2));
    assert_eq!(value["checks"][0]["name"], "selection");
    assert_eq!(value["checks"][1]["name"], "live");
    assert!(render_profile_validate_text(&document).contains("live_checked: true"));
}

#[test]
fn apply_profile_add_replaces_existing_profile_when_requested() {
    let dir = tempdir().unwrap();
    let config_path = dir.path().join("grafana-util.yaml");
    let store = MemoryOsSecretStore::default();
    let first = ProfileAddArgs {
        name: "prod".to_string(),
        url: "https://grafana.example.com".to_string(),
        token: None,
        token_env: Some("GRAFANA_TOKEN".to_string()),
        prompt_token: false,
        basic_user: None,
        basic_password: None,
        password_env: None,
        prompt_password: false,
        org_id: None,
        timeout: None,
        verify_ssl: false,
        insecure: false,
        ca_cert: None,
        set_default: false,
        replace_existing: false,
        store_secret: Some(ProfileSecretStorageMode::File),
        secret_file: None,
        prompt_secret_passphrase: false,
        secret_passphrase_env: None,
    };
    apply_profile_add_with_store(&first, &config_path, &store).unwrap();

    let second = ProfileAddArgs {
        name: "prod".to_string(),
        url: "https://grafana.example.com".to_string(),
        token: None,
        token_env: None,
        prompt_token: false,
        basic_user: Some("admin".to_string()),
        basic_password: Some("secret".to_string()),
        password_env: None,
        prompt_password: false,
        org_id: None,
        timeout: None,
        verify_ssl: false,
        insecure: false,
        ca_cert: None,
        set_default: true,
        replace_existing: true,
        store_secret: Some(ProfileSecretStorageMode::File),
        secret_file: None,
        prompt_secret_passphrase: false,
        secret_passphrase_env: None,
    };

    let outcome = apply_profile_add_with_store(&second, &config_path, &store).unwrap();
    let config = load_profile_config_file(&config_path).unwrap();
    let profile = &config.profiles["prod"];

    assert_eq!(outcome.action, ProfileAddAction::Updated);
    assert!(outcome.default_set);
    assert_eq!(profile.username.as_deref(), Some("admin"));
    assert_eq!(profile.password.as_deref(), Some("secret"));
    assert!(profile.token_env.is_none());
}

#[test]
fn profile_regression_apply_profile_add_writes_os_store_refs_and_preserves_duplicates() {
    let dir = tempdir().unwrap();
    let config_path = dir.path().join("grafana-util.yaml");
    let store = MemoryOsSecretStore::default();
    let mut args = ProfileAddArgs {
        name: "prod".to_string(),
        url: "https://admin:url-secret@grafana.example.com/subpath".to_string(),
        token: None,
        token_env: None,
        prompt_token: false,
        basic_user: Some("admin".to_string()),
        basic_password: Some("secret".to_string()),
        password_env: None,
        prompt_password: false,
        org_id: None,
        timeout: None,
        verify_ssl: false,
        insecure: false,
        ca_cert: None,
        set_default: false,
        replace_existing: false,
        store_secret: Some(ProfileSecretStorageMode::Os),
        secret_file: None,
        prompt_secret_passphrase: false,
        secret_passphrase_env: None,
    };

    apply_profile_add_with_store(&args, &config_path, &store).unwrap();
    args.basic_password = Some("unwanted-replacement".to_string());
    let error = apply_profile_add_with_store(&args, &config_path, &store).unwrap_err();
    assert!(error.to_string().contains("--replace-existing"));
    let config = load_profile_config_file(&config_path).unwrap();
    let profile = &config.profiles["prod"];

    assert!(profile.password.is_none());
    assert_eq!(
        profile
            .password_store
            .as_ref()
            .map(|item| item.provider.as_str()),
        Some("os")
    );
    assert_eq!(
        store
            .get_secret("grafana-util/profile/prod/password")
            .unwrap(),
        "secret"
    );
    assert_eq!(
        profile.url.as_deref(),
        Some("https://grafana.example.com/subpath")
    );
}

#[test]
fn apply_profile_add_writes_encrypted_file_refs_relative_to_config_dir() {
    let dir = tempdir().unwrap();
    let config_path = dir.path().join("envs/dev/grafana-util.yaml");
    let store = MemoryOsSecretStore::default();
    let args = ProfileAddArgs {
        name: "stage".to_string(),
        url: "https://grafana.example.com".to_string(),
        token: Some("secret-token".to_string()),
        token_env: None,
        prompt_token: false,
        basic_user: None,
        basic_password: None,
        password_env: None,
        prompt_password: false,
        org_id: None,
        timeout: None,
        verify_ssl: false,
        insecure: false,
        ca_cert: None,
        set_default: false,
        replace_existing: false,
        store_secret: Some(ProfileSecretStorageMode::EncryptedFile),
        secret_file: None,
        prompt_secret_passphrase: false,
        secret_passphrase_env: None,
    };

    let outcome = apply_profile_add_with_store(&args, &config_path, &store).unwrap();
    let config = load_profile_config_file(&config_path).unwrap();
    let profile = &config.profiles["stage"];

    assert!(outcome.local_key_warning);
    assert!(outcome.gitignore_updated);
    assert!(dir
        .path()
        .join("envs/dev/.grafana-util.secrets.yaml")
        .exists());
    assert!(dir
        .path()
        .join("envs/dev/.grafana-util.secrets.key")
        .exists());
    assert_eq!(
        profile
            .token_store
            .as_ref()
            .and_then(|item| item.path.clone()),
        Some(PathBuf::from(".grafana-util.secrets.yaml"))
    );
    assert_eq!(
        std::fs::read_to_string(dir.path().join("envs/dev/.gitignore")).unwrap(),
        ".grafana-util.secrets.key\n.grafana-util.secrets.yaml\n"
    );
}

#[test]
fn apply_profile_add_appends_missing_secret_entries_to_existing_gitignore() {
    let dir = tempdir().unwrap();
    let config_path = dir.path().join("grafana-util.yaml");
    std::fs::write(
        dir.path().join(".gitignore"),
        "target/\n.grafana-util.secrets.yaml\n",
    )
    .unwrap();
    let store = MemoryOsSecretStore::default();
    let args = ProfileAddArgs {
        name: "stage".to_string(),
        url: "https://grafana.example.com".to_string(),
        token: Some("secret-token".to_string()),
        token_env: None,
        prompt_token: false,
        basic_user: None,
        basic_password: None,
        password_env: None,
        prompt_password: false,
        org_id: None,
        timeout: None,
        verify_ssl: false,
        insecure: false,
        ca_cert: None,
        set_default: false,
        replace_existing: false,
        store_secret: Some(ProfileSecretStorageMode::EncryptedFile),
        secret_file: None,
        prompt_secret_passphrase: false,
        secret_passphrase_env: None,
    };

    let outcome = apply_profile_add_with_store(&args, &config_path, &store).unwrap();

    assert!(outcome.gitignore_updated);
    assert_eq!(
        std::fs::read_to_string(dir.path().join(".gitignore")).unwrap(),
        "target/\n.grafana-util.secrets.yaml\n.grafana-util.secrets.key\n"
    );
}
