//! Shared CLI options and connection construction for Grafana commands.
use clap::Args;
use rpassword::prompt_password;

use crate::common::{CliColorChoice, GrafanaCliError, Result};
use crate::grafana_api::{AuthInputs, GrafanaApiClient, GrafanaConnection};
use crate::http::JsonHttpClient;
use crate::profile_config::ConnectionMergeInput;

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
    GrafanaConnection::resolve(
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
        AuthInputs {
            api_token: common.api_token.as_deref(),
            username: common.username.as_deref(),
            password: common.password.as_deref(),
            prompt_password: common.prompt_password,
            prompt_token: common.prompt_token,
        },
        include_resolved_org_header,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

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
