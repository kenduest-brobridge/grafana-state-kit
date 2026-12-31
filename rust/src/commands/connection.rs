//! Shared CLI options and connection construction for Grafana commands.
use clap::Args;
use rpassword::prompt_password;

use crate::common::{resolve_auth_headers, CliColorChoice, GrafanaCliError, Result};
use crate::grafana_api::{GrafanaApiClient, GrafanaConnection};
use crate::http::JsonHttpClient;
use crate::profile_config::{
    load_selected_profile, resolve_connection_settings, ConnectionMergeInput,
};

pub const DEFAULT_URL: &str = "http://localhost:3000";
pub const DEFAULT_TIMEOUT: u64 = 30;
pub const DEFAULT_ORG_ID: &str = "1";

/// Shared Grafana connection/authentication arguments.
#[derive(Debug, Clone, Args)]
pub struct CommonCliArgs {
    #[arg(
        long,
        value_enum,
        default_value_t = CliColorChoice::Auto,
        help = "Colorize JSON output. Use auto, always, or never.",
        help_heading = "Output Options"
    )]
    pub color: CliColorChoice,
    #[arg(
        long,
        help = "Load connection defaults from the selected repo-local profile in grafana-util.yaml.",
        help_heading = "Connection Options"
    )]
    pub profile: Option<String>,
    #[arg(
        long,
        default_value = "",
        hide_default_value = true,
        help = "Grafana base URL. Required unless supplied by --profile or GRAFANA_URL.",
        help_heading = "Connection Options"
    )]
    pub url: String,
    #[arg(
        long = "token",
        visible_alias = "api-token",
        help = "Grafana API token. Prefer --prompt-token or GRAFANA_API_TOKEN to keep secrets out of shell history.",
        help_heading = "Connection Options"
    )]
    pub api_token: Option<String>,
    #[arg(
        long = "basic-user",
        help = "Grafana Basic auth username. Use with --prompt-password, or set both GRAFANA_USERNAME and GRAFANA_PASSWORD instead.",
        help_heading = "Connection Options"
    )]
    pub username: Option<String>,
    #[arg(
        long = "basic-password",
        help = "Grafana Basic auth password. Prefer --prompt-password to keep secrets out of shell history.",
        help_heading = "Connection Options"
    )]
    pub password: Option<String>,
    #[arg(
        long,
        default_value_t = false,
        help = "Prompt for the Grafana Basic auth password without echo instead of passing --basic-password on the command line.",
        help_heading = "Connection Options"
    )]
    pub prompt_password: bool,
    #[arg(
        long,
        default_value_t = false,
        help = "Prompt for the Grafana API token without echo instead of passing --token on the command line.",
        help_heading = "Connection Options"
    )]
    pub prompt_token: bool,
    #[arg(
        long,
        default_value_t = DEFAULT_TIMEOUT,
        help = "HTTP timeout in seconds.",
        help_heading = "Transport Options"
    )]
    pub timeout: u64,
    #[arg(
        long,
        default_value_t = false,
        help = "Require TLS certificate verification. HTTPS URLs are verified by default.",
        help_heading = "Transport Options"
    )]
    pub verify_ssl: bool,
}

/// Shared Grafana connection/authentication runtime state.
#[derive(Debug, Clone)]
pub struct AuthContext {
    pub url: String,
    pub timeout: u64,
    pub verify_ssl: bool,
    pub auth_mode: String,
    pub headers: Vec<(String, String)>,
}

pub fn build_auth_context(common: &CommonCliArgs) -> Result<AuthContext> {
    let connection = resolve_connection(common, false)?;
    Ok(AuthContext {
        url: connection.base_url,
        timeout: connection.timeout_secs,
        verify_ssl: connection.verify_ssl,
        auth_mode: connection.auth_mode,
        headers: connection.headers,
    })
}

fn materialize_common_auth_with_prompt<F, G>(
    mut common: CommonCliArgs,
    mut prompt_password_reader: F,
    mut prompt_token_reader: G,
) -> Result<CommonCliArgs>
where
    F: FnMut() -> Result<String>,
    G: FnMut() -> Result<String>,
{
    if common.prompt_password && common.password.is_none() {
        common.password = Some(prompt_password_reader()?);
    }
    if common.prompt_token && common.api_token.is_none() {
        common.api_token = Some(prompt_token_reader()?);
    }
    common.prompt_password = false;
    common.prompt_token = false;
    Ok(common)
}

pub(crate) fn materialize_common_auth(common: CommonCliArgs) -> Result<CommonCliArgs> {
    materialize_common_auth_with_prompt(
        common,
        || prompt_password("Grafana Basic auth password: ").map_err(GrafanaCliError::from),
        || prompt_password("Grafana API token: ").map_err(GrafanaCliError::from),
    )
}

pub fn build_http_client(common: &CommonCliArgs) -> Result<JsonHttpClient> {
    Ok(build_api_client(common)?.into_http_client())
}

pub fn build_http_client_for_org(common: &CommonCliArgs, org_id: i64) -> Result<JsonHttpClient> {
    Ok(build_api_client(common)?
        .scoped_to_org(org_id)?
        .into_http_client())
}

pub(crate) fn build_api_client(common: &CommonCliArgs) -> Result<GrafanaApiClient> {
    let connection = resolve_connection(common, false)?;
    GrafanaApiClient::from_connection(connection)
}

pub(crate) fn build_http_client_for_org_from_api(
    api: &GrafanaApiClient,
    org_id: i64,
) -> Result<JsonHttpClient> {
    Ok(api.scoped_to_org(org_id)?.into_http_client())
}

pub(crate) fn resolve_connection(
    common: &CommonCliArgs,
    include_resolved_org_header: bool,
) -> Result<GrafanaConnection> {
    resolve_profile_connection(
        common.profile.as_deref(),
        ConnectionMergeInput {
            url: &common.url,
            url_default: "",
            api_token: common.api_token.as_deref(),
            username: common.username.as_deref(),
            password: common.password.as_deref(),
            org_id: None,
            timeout: common.timeout,
            timeout_default: DEFAULT_TIMEOUT,
            verify_ssl: common.verify_ssl,
            insecure: false,
            ca_cert: None,
        },
        AuthPrompts {
            prompt_password: common.prompt_password,
            prompt_token: common.prompt_token,
        },
        include_resolved_org_header,
    )
}

#[derive(Clone, Copy, Default)]
pub(crate) struct AuthPrompts {
    pub prompt_password: bool,
    pub prompt_token: bool,
}

pub(crate) fn resolve_profile_connection(
    profile_name: Option<&str>,
    merge_input: ConnectionMergeInput<'_>,
    prompts: AuthPrompts,
    include_resolved_org_header: bool,
) -> Result<GrafanaConnection> {
    let selected_profile = load_selected_profile(profile_name)?;
    let resolved = resolve_connection_settings(merge_input, selected_profile.as_ref())?;

    let token = if prompts.prompt_token && merge_input.api_token.is_none() {
        None
    } else {
        resolved.api_token.as_deref()
    };
    let username = if prompts.prompt_password {
        merge_input.username.or(resolved.username.as_deref())
    } else {
        resolved.username.as_deref()
    };
    let password = if prompts.prompt_password && merge_input.password.is_none() {
        None
    } else {
        resolved.password.as_deref()
    };

    let headers = resolve_auth_headers(
        token,
        username,
        password,
        prompts.prompt_password,
        prompts.prompt_token,
    )?;
    let auth_mode = auth_mode_from_headers(&headers);
    let mut connection = GrafanaConnection::new(
        resolved.url,
        headers,
        resolved.timeout,
        resolved.verify_ssl,
        resolved.ca_cert,
        auth_mode,
    );
    if include_resolved_org_header {
        if let Some(org_id) = resolved.org_id {
            connection.set_org_id(org_id);
        }
    }
    Ok(connection)
}

fn auth_mode_from_headers(headers: &[(String, String)]) -> String {
    headers
        .iter()
        .find(|(name, _)| name == "Authorization")
        .map(|(_, value)| {
            if value.starts_with("Basic ") {
                "basic".to_string()
            } else {
                "token".to_string()
            }
        })
        .unwrap_or_else(|| "unknown".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auth_mode_reports_basic_and_token_headers() {
        assert_eq!(
            auth_mode_from_headers(&[("Authorization".to_string(), "Basic abc".to_string())]),
            "basic"
        );
        assert_eq!(
            auth_mode_from_headers(&[("Authorization".to_string(), "Bearer abc".to_string())]),
            "token"
        );
    }

    #[test]
    fn grafana_connection_resolve_adds_org_scope_when_requested() {
        let input = ConnectionMergeInput {
            url: "http://localhost:3000",
            url_default: "",
            api_token: Some("token-123"),
            username: None,
            password: None,
            org_id: Some(7),
            timeout: 30,
            timeout_default: 30,
            verify_ssl: false,
            insecure: false,
            ca_cert: None,
        };
        let connection =
            resolve_profile_connection(None, input, AuthPrompts::default(), true).unwrap();

        assert_eq!(connection.auth_mode, "token");
        assert!(connection
            .headers
            .iter()
            .any(|(name, value)| name == "X-Grafana-Org-Id" && value == "7"));

        let unscoped =
            resolve_profile_connection(None, input, AuthPrompts::default(), false).unwrap();
        assert!(!unscoped
            .headers
            .iter()
            .any(|(name, _)| name == "X-Grafana-Org-Id"));
    }

    fn make_common() -> CommonCliArgs {
        CommonCliArgs {
            color: crate::common::CliColorChoice::Auto,
            profile: None,
            url: "http://127.0.0.1:3000".to_string(),
            api_token: None,
            username: Some("admin".to_string()),
            password: None,
            prompt_password: true,
            prompt_token: false,
            timeout: DEFAULT_TIMEOUT,
            verify_ssl: false,
        }
    }

    #[test]
    fn materialize_common_auth_prompts_password_once_and_clears_prompt_flags() {
        let mut prompts = 0usize;
        let resolved = materialize_common_auth_with_prompt(
            make_common(),
            || {
                prompts += 1;
                Ok("prompted-password".to_string())
            },
            || panic!("token prompt should not be used"),
        )
        .unwrap();

        assert_eq!(prompts, 1);
        assert_eq!(resolved.password.as_deref(), Some("prompted-password"));
        assert!(!resolved.prompt_password);
        assert!(!resolved.prompt_token);
    }
}
