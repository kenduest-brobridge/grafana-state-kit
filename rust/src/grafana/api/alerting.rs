use reqwest::Method;
use serde_json::{Map, Value};

use crate::common::{encode_resource_path_segment, message, Result};
use crate::http::JsonHttpClient;

pub(crate) mod routes {
    use crate::common::{encode_resource_path_segment, message, Result};

    pub(crate) const RULES: &str = "/api/v1/provisioning/alert-rules";
    pub(crate) const CONTACT_POINTS: &str = "/api/v1/provisioning/contact-points";
    pub(crate) const MUTE_TIMINGS: &str = "/api/v1/provisioning/mute-timings";
    pub(crate) const TEMPLATES: &str = "/api/v1/provisioning/templates";
    pub(crate) const POLICIES: &str = "/api/v1/provisioning/policies";

    pub(crate) fn item(collection: &str, identity: &str) -> Result<String> {
        if identity.trim().is_empty() {
            return Err(message("Missing alert resource identity."));
        }
        // URL parsers collapse dot segments before sending the request.
        if matches!(identity, "." | "..") {
            return Err(message("Invalid alert resource path segment."));
        }
        Ok(format!(
            "{collection}/{}",
            encode_resource_path_segment(identity)
        ))
    }
}

pub(crate) struct AlertingResourceClient<'a> {
    http: &'a JsonHttpClient,
}

impl<'a> AlertingResourceClient<'a> {
    pub(crate) fn new(http: &'a JsonHttpClient) -> Self {
        Self { http }
    }

    pub(crate) fn request_json(
        &self,
        method: Method,
        path: &str,
        params: &[(String, String)],
        payload: Option<&Value>,
    ) -> Result<Option<Value>> {
        self.http.request_json(method, path, params, payload)
    }

    pub(crate) fn list_alert_rules(&self) -> Result<Vec<Map<String, Value>>> {
        expect_object_list(
            self.request_json(Method::GET, routes::RULES, &[], None)?,
            "Unexpected alert-rule list response from Grafana.",
        )
    }

    pub(crate) fn list_orgs(&self) -> Result<Vec<Map<String, Value>>> {
        super::list_org_pages(|method, path, params, payload| {
            self.request_json(method, path, params, payload)
        })
    }

    pub(crate) fn search_dashboards(&self, query: &str) -> Result<Vec<Map<String, Value>>> {
        expect_object_list(
            self.request_json(
                Method::GET,
                "/api/search",
                &[
                    ("type".to_string(), "dash-db".to_string()),
                    ("query".to_string(), query.to_string()),
                    ("limit".to_string(), "500".to_string()),
                ],
                None,
            )?,
            "Unexpected dashboard search response from Grafana.",
        )
    }

    pub(crate) fn get_dashboard(&self, uid: &str) -> Result<Map<String, Value>> {
        expect_object(
            self.request_json(
                Method::GET,
                &format!("/api/dashboards/uid/{}", encode_resource_path_segment(uid)),
                &[],
                None,
            )?,
            &format!("Unexpected dashboard payload for UID {uid}."),
        )
    }

    pub(crate) fn get_alert_rule(&self, uid: &str) -> Result<Map<String, Value>> {
        expect_object(
            self.request_json(Method::GET, &routes::item(routes::RULES, uid)?, &[], None)?,
            &format!("Unexpected alert-rule payload for UID {uid}."),
        )
    }

    pub(crate) fn create_alert_rule(
        &self,
        payload: &Map<String, Value>,
    ) -> Result<Map<String, Value>> {
        expect_object(
            self.request_json(
                Method::POST,
                routes::RULES,
                &[],
                Some(&Value::Object(payload.clone())),
            )?,
            "Unexpected alert-rule create response from Grafana.",
        )
    }

    pub(crate) fn update_alert_rule(
        &self,
        uid: &str,
        payload: &Map<String, Value>,
    ) -> Result<Map<String, Value>> {
        expect_object(
            self.request_json(
                Method::PUT,
                &routes::item(routes::RULES, uid)?,
                &[],
                Some(&Value::Object(payload.clone())),
            )?,
            "Unexpected alert-rule update response from Grafana.",
        )
    }

    pub(crate) fn list_contact_points(&self) -> Result<Vec<Map<String, Value>>> {
        expect_object_list(
            self.request_json(Method::GET, routes::CONTACT_POINTS, &[], None)?,
            "Unexpected contact-point list response from Grafana.",
        )
    }

    pub(crate) fn create_contact_point(
        &self,
        payload: &Map<String, Value>,
    ) -> Result<Map<String, Value>> {
        expect_object(
            self.request_json(
                Method::POST,
                routes::CONTACT_POINTS,
                &[],
                Some(&Value::Object(payload.clone())),
            )?,
            "Unexpected contact-point create response from Grafana.",
        )
    }

    pub(crate) fn update_contact_point(
        &self,
        uid: &str,
        payload: &Map<String, Value>,
    ) -> Result<Map<String, Value>> {
        expect_object(
            self.request_json(
                Method::PUT,
                &routes::item(routes::CONTACT_POINTS, uid)?,
                &[],
                Some(&Value::Object(payload.clone())),
            )?,
            "Unexpected contact-point update response from Grafana.",
        )
    }

    pub(crate) fn list_mute_timings(&self) -> Result<Vec<Map<String, Value>>> {
        expect_object_list(
            self.request_json(Method::GET, routes::MUTE_TIMINGS, &[], None)?,
            "Unexpected mute-timing list response from Grafana.",
        )
    }

    pub(crate) fn create_mute_timing(
        &self,
        payload: &Map<String, Value>,
    ) -> Result<Map<String, Value>> {
        expect_object(
            self.request_json(
                Method::POST,
                routes::MUTE_TIMINGS,
                &[],
                Some(&Value::Object(payload.clone())),
            )?,
            "Unexpected mute-timing create response from Grafana.",
        )
    }

    pub(crate) fn update_mute_timing(
        &self,
        name: &str,
        payload: &Map<String, Value>,
    ) -> Result<Map<String, Value>> {
        expect_object(
            self.request_json(
                Method::PUT,
                &routes::item(routes::MUTE_TIMINGS, name)?,
                &[],
                Some(&Value::Object(payload.clone())),
            )?,
            "Unexpected mute-timing update response from Grafana.",
        )
    }

    pub(crate) fn get_notification_policies(&self) -> Result<Map<String, Value>> {
        expect_object(
            self.request_json(Method::GET, routes::POLICIES, &[], None)?,
            "Unexpected notification policy response from Grafana.",
        )
    }

    pub(crate) fn update_notification_policies(
        &self,
        payload: &Map<String, Value>,
    ) -> Result<Map<String, Value>> {
        expect_object(
            self.request_json(
                Method::PUT,
                routes::POLICIES,
                &[],
                Some(&Value::Object(payload.clone())),
            )?,
            "Unexpected notification policy update response from Grafana.",
        )
    }

    pub(crate) fn delete_notification_policies(&self) -> Result<Value> {
        Ok(self
            .request_json(Method::DELETE, routes::POLICIES, &[], None)?
            .unwrap_or(Value::Null))
    }

    pub(crate) fn list_templates(&self) -> Result<Vec<Map<String, Value>>> {
        parse_template_list_response(self.request_json(
            Method::GET,
            routes::TEMPLATES,
            &[],
            None,
        )?)
    }

    pub(crate) fn get_template(&self, name: &str) -> Result<Map<String, Value>> {
        expect_object(
            self.request_json(
                Method::GET,
                &routes::item(routes::TEMPLATES, name)?,
                &[],
                None,
            )?,
            &format!("Unexpected template payload for name {name}."),
        )
    }

    pub(crate) fn update_template(
        &self,
        name: &str,
        payload: &Map<String, Value>,
    ) -> Result<Map<String, Value>> {
        let mut body = payload.clone();
        body.remove("name");
        expect_object(
            self.request_json(
                Method::PUT,
                &routes::item(routes::TEMPLATES, name)?,
                &[],
                Some(&Value::Object(body)),
            )?,
            "Unexpected template update response from Grafana.",
        )
    }

    pub(crate) fn delete_alert_rule(&self, uid: &str) -> Result<Value> {
        Ok(self
            .request_json(
                Method::DELETE,
                &routes::item(routes::RULES, uid)?,
                &[],
                None,
            )?
            .unwrap_or(Value::Null))
    }

    pub(crate) fn delete_contact_point(&self, uid: &str) -> Result<Value> {
        Ok(self
            .request_json(
                Method::DELETE,
                &routes::item(routes::CONTACT_POINTS, uid)?,
                &[],
                None,
            )?
            .unwrap_or(Value::Null))
    }

    pub(crate) fn delete_mute_timing(&self, name: &str) -> Result<Value> {
        Ok(self
            .request_json(
                Method::DELETE,
                &routes::item(routes::MUTE_TIMINGS, name)?,
                &[("version".to_string(), String::new())],
                None,
            )?
            .unwrap_or(Value::Null))
    }

    pub(crate) fn delete_template(&self, name: &str) -> Result<Value> {
        Ok(self
            .request_json(
                Method::DELETE,
                &routes::item(routes::TEMPLATES, name)?,
                &[("version".to_string(), String::new())],
                None,
            )?
            .unwrap_or(Value::Null))
    }
}

pub(crate) fn request_object_with_request<F>(
    request_json: &mut F,
    method: Method,
    path: &str,
    payload: Option<&Value>,
    error_message: &str,
) -> Result<Map<String, Value>>
where
    F: FnMut(Method, &str, &[(String, String)], Option<&Value>) -> Result<Option<Value>>,
{
    match request_json(method, path, &[], payload)? {
        Some(Value::Object(object)) => Ok(object),
        _ => Err(message(error_message)),
    }
}

pub(crate) fn request_array_with_request<F>(
    request_json: &mut F,
    method: Method,
    path: &str,
    payload: Option<&Value>,
    error_message: &str,
) -> Result<Vec<Map<String, Value>>>
where
    F: FnMut(Method, &str, &[(String, String)], Option<&Value>) -> Result<Option<Value>>,
{
    expect_object_list(request_json(method, path, &[], payload)?, error_message)
}

// One read-only preview on one target. Never share this index with apply.
#[derive(Default)]
pub(crate) struct RulePreviewIndex(Option<std::collections::HashSet<String>>);

pub(crate) enum OptionalAlertRead<'a> {
    Rule(&'a str, Option<&'a mut RulePreviewIndex>),
    Template(&'a str),
    // Optional plan inventory only. A 404 contributes no prune candidates
    // and does not establish that a policy can be created or replaced.
    PolicyInventory,
}

pub(crate) fn request_optional_object<F>(
    mut request_json: F,
    resource: OptionalAlertRead<'_>,
) -> Result<Option<Map<String, Value>>>
where
    F: FnMut(Method, &str, &[(String, String)], Option<&Value>) -> Result<Option<Value>>,
{
    let (base, id, field, preview, accepts_null_list) = match resource {
        OptionalAlertRead::Rule(uid, preview) => (routes::RULES, uid, "uid", preview, false),
        OptionalAlertRead::Template(name) => (routes::TEMPLATES, name, "name", None, true),
        OptionalAlertRead::PolicyInventory => {
            return match request_json(Method::GET, routes::POLICIES, &[], None) {
                Err(error) if error.status_code() == Some(404) => Ok(None),
                Ok(None) => Ok(None),
                Ok(Some(Value::Object(object))) => Ok(Some(object)),
                Ok(Some(_)) => Err(message("Unexpected alert request object response.")),
                Err(error) => Err(error),
            };
        }
    };
    match request_json(Method::GET, &routes::item(base, id)?, &[], None) {
        Ok(Some(Value::Object(row))) if row.get(field).and_then(Value::as_str) == Some(id) => {
            Ok(Some(row))
        }
        Ok(_) => Err(message(format!(
            "Missing or mismatched {field} in {base} detail response."
        ))),
        Err(error) if error.status_code() == Some(404) => {
            // A removed provisioning route also returns 404 for every item.
            if let Some(ids) = preview.as_ref().and_then(|index| index.0.as_ref()) {
                if ids.contains(id) {
                    return Err(error.with_context(
                        "Grafana lists the requested item but its detail endpoint returned 404",
                    ));
                }
                return Ok(None);
            }
            let result = request_json(Method::GET, base, &[], None)?;
            let rows = match result {
                Some(Value::Null) if accepts_null_list => return Ok(None),
                Some(Value::Array(rows)) => rows,
                _ => {
                    return Err(message(format!(
                        "Unexpected collection response from {base}."
                    )))
                }
            };
            let mut keys = std::collections::HashSet::new();
            for row in rows {
                let key = row
                    .get(field)
                    .and_then(Value::as_str)
                    .filter(|s| !s.trim().is_empty())
                    .ok_or_else(|| message(format!("Missing {field} in {base}.")))?;
                if key == id {
                    return Err(error.with_context(
                        "Grafana lists the requested item but its detail endpoint returned 404",
                    ));
                }
                if preview.is_some() {
                    keys.insert(key.to_owned());
                }
            }
            if let Some(index) = preview {
                index.0 = Some(keys);
            }
            Ok(None)
        }
        Err(error) => Err(error),
    }
}

pub(crate) fn expect_object(
    value: Option<Value>,
    error_message: &str,
) -> Result<Map<String, Value>> {
    match value {
        Some(Value::Object(object)) => Ok(object),
        _ => Err(message(error_message)),
    }
}

pub(crate) fn expect_object_list(
    value: Option<Value>,
    error_message: &str,
) -> Result<Vec<Map<String, Value>>> {
    match value {
        Some(Value::Array(items)) => items
            .into_iter()
            .map(|item| match item {
                Value::Object(object) => Ok(object),
                _ => Err(message(error_message)),
            })
            .collect(),
        _ => Err(message(error_message)),
    }
}

pub(crate) fn parse_template_list_response(
    value: Option<Value>,
) -> Result<Vec<Map<String, Value>>> {
    match value {
        Some(Value::Null) => Ok(Vec::new()),
        other => expect_object_list(
            other,
            "Unexpected notification-template list response from Grafana.",
        ),
    }
}

#[cfg(test)]
#[path = "resource_path_tests.rs"]
mod resource_path_tests;
