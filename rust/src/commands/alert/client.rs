//! Minimal Grafana alerting API client.
//! Wraps typed request wrappers for list/import/export flows and hides raw HTTP plumbing from CLI handlers.
use serde_json::{Map, Value};

use crate::common::Result;
use crate::grafana_api::{AlertingResourceClient, GrafanaApiClient, GrafanaConnection};

use super::AlertAuthContext;

/// Struct definition for GrafanaAlertClient.
pub struct GrafanaAlertClient {
    api: GrafanaApiClient,
}

impl GrafanaAlertClient {
    pub fn new(context: &AlertAuthContext) -> Result<Self> {
        Ok(Self {
            api: GrafanaApiClient::from_connection(GrafanaConnection::new(
                context.url.clone(),
                context.headers.clone(),
                context.timeout,
                context.verify_ssl,
                None,
                "unknown".to_string(),
            ))?,
        })
    }

    pub(super) fn alerting(&self) -> AlertingResourceClient<'_> {
        self.api.alerting()
    }

    pub fn list_alert_rules(&self) -> Result<Vec<Map<String, Value>>> {
        self.alerting().list_alert_rules()
    }

    pub fn list_orgs(&self) -> Result<Vec<Map<String, Value>>> {
        self.alerting().list_orgs()
    }

    pub(super) fn current_org_id(&self) -> Result<i64> {
        self.api
            .access()
            .fetch_current_org()?
            .get("id")
            .and_then(Value::as_i64)
            .filter(|id| *id > 0)
            .ok_or_else(|| crate::common::message("Missing or invalid Grafana organization ID."))
    }

    /// Search dashboards by query.
    pub fn search_dashboards(&self, query: &str) -> Result<Vec<Map<String, Value>>> {
        self.alerting().search_dashboards(query)
    }

    pub fn get_dashboard(&self, uid: &str) -> Result<Map<String, Value>> {
        self.alerting().get_dashboard(uid)
    }

    pub(super) fn find_rule(
        &self,
        uid: &str,
        preview: Option<&mut crate::grafana_api::alert_live::RulePreviewIndex>,
    ) -> Result<Option<Map<String, Value>>> {
        crate::grafana_api::alert_live::find_rule_for_import(
            |method, path, params, body| self.alerting().request_json(method, path, params, body),
            uid,
            preview,
        )
    }

    pub fn create_alert_rule(&self, payload: &Map<String, Value>) -> Result<Map<String, Value>> {
        self.alerting().create_alert_rule(payload)
    }

    pub fn update_alert_rule(
        &self,
        uid: &str,
        payload: &Map<String, Value>,
    ) -> Result<Map<String, Value>> {
        self.alerting().update_alert_rule(uid, payload)
    }

    pub fn list_contact_points(&self) -> Result<Vec<Map<String, Value>>> {
        self.alerting().list_contact_points()
    }

    pub fn create_contact_point(&self, payload: &Map<String, Value>) -> Result<Map<String, Value>> {
        self.alerting().create_contact_point(payload)
    }

    pub fn update_contact_point(
        &self,
        uid: &str,
        payload: &Map<String, Value>,
    ) -> Result<Map<String, Value>> {
        self.alerting().update_contact_point(uid, payload)
    }

    pub fn list_mute_timings(&self) -> Result<Vec<Map<String, Value>>> {
        self.alerting().list_mute_timings()
    }

    pub fn create_mute_timing(&self, payload: &Map<String, Value>) -> Result<Map<String, Value>> {
        self.alerting().create_mute_timing(payload)
    }

    pub fn update_mute_timing(
        &self,
        name: &str,
        payload: &Map<String, Value>,
    ) -> Result<Map<String, Value>> {
        self.alerting().update_mute_timing(name, payload)
    }

    pub fn get_notification_policies(&self) -> Result<Map<String, Value>> {
        self.alerting().get_notification_policies()
    }

    pub fn update_notification_policies(
        &self,
        payload: &Map<String, Value>,
    ) -> Result<Map<String, Value>> {
        self.alerting().update_notification_policies(payload)
    }

    pub fn list_templates(&self) -> Result<Vec<Map<String, Value>>> {
        self.alerting().list_templates()
    }

    pub fn get_template(&self, name: &str) -> Result<Map<String, Value>> {
        self.alerting().get_template(name)
    }

    pub fn update_template(
        &self,
        name: &str,
        payload: &Map<String, Value>,
    ) -> Result<Map<String, Value>> {
        self.alerting().update_template(name, payload)
    }
}
