use std::path::PathBuf;

use crate::common::Result;
use crate::http::{JsonHttpClient, JsonHttpClientConfig};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct GrafanaConnection {
    pub base_url: String,
    pub headers: Vec<(String, String)>,
    pub timeout_secs: u64,
    pub verify_ssl: bool,
    pub ca_cert: Option<PathBuf>,
    pub auth_mode: String,
}

impl GrafanaConnection {
    pub(crate) fn new(
        base_url: String,
        headers: Vec<(String, String)>,
        timeout_secs: u64,
        verify_ssl: bool,
        ca_cert: Option<PathBuf>,
        auth_mode: String,
    ) -> Self {
        Self {
            base_url,
            headers,
            timeout_secs,
            verify_ssl,
            ca_cert,
            auth_mode,
        }
    }

    pub(crate) fn with_org_id(&self, org_id: i64) -> Self {
        let mut scoped = self.clone();
        scoped.set_org_id(org_id);
        scoped
    }

    pub(crate) fn set_org_id(&mut self, org_id: i64) {
        self.headers
            .retain(|(name, _)| !name.eq_ignore_ascii_case("X-Grafana-Org-Id"));
        self.headers
            .push(("X-Grafana-Org-Id".to_string(), org_id.to_string()));
    }

    pub(crate) fn build_http_client(&self) -> Result<JsonHttpClient> {
        JsonHttpClient::new_with_ca_cert(self.http_config(), self.ca_cert.as_deref())
    }

    pub(crate) fn single_attempt_client(&self) -> Result<JsonHttpClient> {
        JsonHttpClient::single_attempt(self.http_config(), self.ca_cert.as_deref())
    }

    fn http_config(&self) -> JsonHttpClientConfig {
        JsonHttpClientConfig {
            base_url: self.base_url.clone(),
            headers: self.headers.clone(),
            timeout_secs: self.timeout_secs,
            verify_ssl: self.verify_ssl,
        }
    }
}
