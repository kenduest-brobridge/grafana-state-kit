use std::collections::BTreeSet;

use reqwest::Method;
use serde_json::{Map, Value};

use crate::common::{encode_resource_path_segment, message, string_field, value_as_object, Result};
use crate::http::JsonHttpClient;

#[cfg(test)]
#[path = "dashboard_resource_v2_tests.rs"]
mod dashboard_resource_v2_tests;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DashboardResourceApiVersion {
    V1,
    V2,
}

impl DashboardResourceApiVersion {
    fn path_segment(self) -> Result<&'static str> {
        match self {
            Self::V1 => Ok("v1"),
            Self::V2 => Ok("v2"),
        }
    }
}

#[allow(dead_code)]
pub(crate) fn dashboard_resource_path(
    version: DashboardResourceApiVersion,
    namespace: &str,
) -> Result<String> {
    Ok(format!(
        "/apis/dashboard.grafana.app/{}/namespaces/{}/dashboards",
        version.path_segment()?,
        encode_resource_path_segment(namespace)
    ))
}

#[allow(dead_code)]
pub(crate) fn dashboard_resource_item_path(
    version: DashboardResourceApiVersion,
    namespace: &str,
    name: &str,
) -> Result<String> {
    Ok(format!(
        "{}/{}",
        dashboard_resource_path(version, namespace)?,
        encode_resource_path_segment(name)
    ))
}

#[allow(dead_code)]
pub(crate) fn dashboard_resource_v2_name(payload: &Value) -> Result<&str> {
    payload
        .as_object()
        .and_then(|object| object.get("metadata"))
        .and_then(Value::as_object)
        .and_then(|metadata| metadata.get("name"))
        .and_then(Value::as_str)
        .filter(|name| !name.is_empty())
        .ok_or_else(|| message("Dashboard resource v2 payload is missing metadata.name."))
}

#[allow(dead_code)]
pub(crate) fn validate_dashboard_resource_v2_response(
    value: Option<Value>,
    expected_namespace: &str,
    expected_name: &str,
) -> Result<Value> {
    let Some(Value::Object(object)) = value else {
        return Err(message(format!(
            "Unexpected dashboard resource v2 response for {expected_name}."
        )));
    };
    let response_name = object
        .get("metadata")
        .and_then(Value::as_object)
        .and_then(|metadata| metadata.get("name"))
        .and_then(Value::as_str);
    let response_namespace = object
        .get("metadata")
        .and_then(Value::as_object)
        .and_then(|metadata| metadata.get("namespace"))
        .and_then(Value::as_str);
    if object.get("apiVersion").and_then(Value::as_str) != Some("dashboard.grafana.app/v2")
        || object.get("kind").and_then(Value::as_str) != Some("Dashboard")
        || response_name != Some(expected_name)
        || response_namespace != Some(expected_namespace)
    {
        return Err(message(format!(
            "Unexpected dashboard resource v2 response for {expected_name}."
        )));
    }
    Ok(Value::Object(object))
}

pub(crate) fn validate_dashboard_resource_v2_list_response(
    value: Option<Value>,
    namespace: &str,
) -> Result<Value> {
    let Some(Value::Object(object)) = value else {
        return Err(message(format!(
            "Unexpected dashboard resource v2 discovery payload for namespace {namespace}."
        )));
    };
    super::collection_continue(&object)?;
    if object.get("apiVersion").and_then(Value::as_str) != Some("dashboard.grafana.app/v2")
        || object.get("kind").and_then(Value::as_str) != Some("DashboardList")
        || object.get("items").and_then(Value::as_array).is_none()
    {
        return Err(message(format!(
            "Unexpected dashboard resource v2 discovery payload for namespace {namespace}; expected an items array."
        )));
    }
    Ok(Value::Object(object))
}

pub(crate) struct DashboardResourceClient<'a> {
    http: &'a JsonHttpClient,
}

impl<'a> DashboardResourceClient<'a> {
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

    #[allow(dead_code)]
    pub(crate) fn probe_dashboard_resource_v2(&self, namespace: &str) -> Result<bool> {
        let path = dashboard_resource_path(DashboardResourceApiVersion::V2, namespace)?;
        match self.request_json(
            Method::GET,
            &path,
            &[("limit".to_string(), "1".to_string())],
            None,
        ) {
            Ok(value) => {
                validate_dashboard_resource_v2_list_response(value, namespace).map(|_| true)
            }
            Err(error) if error.status_code() == Some(404) => Ok(false),
            Err(error) => Err(error),
        }
    }

    #[allow(dead_code)]
    pub(crate) fn fetch_dashboard_resource_v2_if_exists(
        &self,
        namespace: &str,
        name: &str,
    ) -> Result<Option<Value>> {
        let path = dashboard_resource_item_path(DashboardResourceApiVersion::V2, namespace, name)?;
        match self.request_json(Method::GET, &path, &[], None) {
            Ok(value) => validate_dashboard_resource_v2_response(value, namespace, name).map(Some),
            Err(error) if error.status_code() == Some(404) => Ok(None),
            Err(error) => Err(error),
        }
    }

    #[allow(dead_code)]
    pub(crate) fn create_dashboard_resource_v2(
        &self,
        namespace: &str,
        payload: &Value,
    ) -> Result<Value> {
        let expected_name = dashboard_resource_v2_name(payload)?;
        let path = dashboard_resource_path(DashboardResourceApiVersion::V2, namespace)?;
        validate_dashboard_resource_v2_response(
            self.request_json(Method::POST, &path, &[], Some(payload))?,
            namespace,
            expected_name,
        )
    }

    #[allow(dead_code)]
    pub(crate) fn update_dashboard_resource_v2(
        &self,
        namespace: &str,
        name: &str,
        payload: &Value,
    ) -> Result<Value> {
        let payload_name = dashboard_resource_v2_name(payload)?;
        if payload_name != name {
            return Err(message(format!(
                "Dashboard resource v2 payload name {payload_name} does not match request name {name}."
            )));
        }
        let path = dashboard_resource_item_path(DashboardResourceApiVersion::V2, namespace, name)?;
        validate_dashboard_resource_v2_response(
            self.request_json(Method::PUT, &path, &[], Some(payload))?,
            namespace,
            name,
        )
    }

    #[allow(dead_code)]
    pub(crate) fn search_dashboards(&self, query: &str) -> Result<Vec<Map<String, Value>>> {
        self.expect_object_list(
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

    pub(crate) fn list_folders(&self) -> Result<Vec<Map<String, Value>>> {
        // The legacy endpoint returns only immediate children, even for admins.
        let mut parents = std::collections::VecDeque::from([(String::new(), false)]);
        let mut seen = BTreeSet::new();
        let mut folders: Vec<Map<String, Value>> = Vec::new();
        const LIMIT: usize = 1000;
        while let Some((parent, shared_view)) = parents.pop_front() {
            for page in 1usize.. {
                let mut params = vec![
                    ("limit".into(), LIMIT.to_string()),
                    ("page".into(), page.to_string()),
                ];
                if !parent.is_empty() {
                    params.push(("parentUid".into(), parent.clone()));
                }
                let Some(Value::Array(batch)) =
                    self.request_json(Method::GET, "/api/folders", &params, None)?
                else {
                    return Err(message("Unexpected folder list response from Grafana."));
                };
                let count = batch.len();
                // With nesting disabled, 12.0–12.1 ignore parentUid. Only accept
                // an exact replay of the root page on the first child lookup.
                if page == 1
                    && !parent.is_empty()
                    && folders.first().and_then(|row| row["uid"].as_str()) == Some(&parent)
                    && count == folders.len().min(LIMIT)
                    && batch.iter().zip(&folders).all(|(entry, root)| {
                        entry.as_object() == Some(root) && !root.contains_key("parentUid")
                    })
                {
                    return Ok(folders);
                }
                for entry in batch {
                    let Value::Object(mut folder) = entry else {
                        return Err(message("Unexpected folder entry from Grafana."));
                    };
                    let uid = string_field(&folder, "uid", "");
                    if uid.trim().is_empty() || !seen.insert(uid.clone()) {
                        return Err(message(
                            "Missing or repeated UID in Grafana folder inventory.",
                        ));
                    }
                    // Grafana's virtual shared view has no persisted parent or pagination.
                    let shared = uid == "sharedwithme"
                        && folder.get("id").and_then(Value::as_i64) == Some(-1);
                    parents.push_back((uid, shared));
                    if shared {
                        continue;
                    }
                    if !parent.is_empty() && !shared_view {
                        folder
                            .entry("parentUid")
                            .or_insert_with(|| Value::String(parent.clone()));
                    }
                    folders.push(folder);
                }
                if shared_view || count < LIMIT {
                    break;
                }
            }
        }
        Ok(folders)
    }

    pub(crate) fn list_dashboard_summaries(
        &self,
        page_size: usize,
    ) -> Result<Vec<Map<String, Value>>> {
        Self::list_dashboard_summaries_with_request(
            |method, path, params, payload| self.request_json(method, path, params, payload),
            page_size,
        )
    }

    pub(crate) fn list_dashboard_summaries_with_request<F>(
        mut request_json: F,
        page_size: usize,
    ) -> Result<Vec<Map<String, Value>>>
    where
        F: FnMut(Method, &str, &[(String, String)], Option<&Value>) -> Result<Option<Value>>,
    {
        if page_size == 0 {
            return Err(message("Dashboard search page size must be positive."));
        }
        let mut dashboards = Vec::new();
        let mut seen_uids = BTreeSet::new();
        let mut page = 1;

        loop {
            let params = vec![
                ("type".to_string(), "dash-db".to_string()),
                ("limit".to_string(), page_size.to_string()),
                ("page".to_string(), page.to_string()),
            ];
            let response = request_json(Method::GET, "/api/search", &params, None)?;
            let batch = match response {
                Some(Value::Array(batch)) => batch,
                _ => return Err(message("Unexpected search response from Grafana.")),
            };
            if batch.is_empty() {
                break;
            }

            let batch_len = batch.len();
            let previous_count = dashboards.len();
            for item in batch {
                let object = match item {
                    Value::Object(object) => object,
                    _ => {
                        return Err(message(
                            "Unexpected dashboard summary payload from Grafana.",
                        ));
                    }
                };
                let uid = string_field(&object, "uid", "");
                if uid.trim().is_empty() {
                    return Err(message(format!(
                        "Dashboard summary on search page {page} has no valid UID."
                    )));
                }
                if seen_uids.insert(uid) {
                    dashboards.push(object);
                }
            }

            if batch_len < page_size {
                break;
            }
            if dashboards.len() == previous_count {
                return Err(message(format!(
                    "Dashboard search page {page} returned no new UIDs."
                )));
            }
            page += 1;
        }

        Ok(dashboards)
    }

    pub(crate) fn fetch_current_org(&self) -> Result<Map<String, Value>> {
        match self.request_json(Method::GET, "/api/org", &[], None)? {
            Some(Value::Object(object)) => Ok(object),
            Some(_) => Err(message("Unexpected current-org payload from Grafana.")),
            None => Err(message("Grafana did not return current-org metadata.")),
        }
    }

    pub(crate) fn list_orgs(&self) -> Result<Vec<Map<String, Value>>> {
        super::list_org_pages(|method, path, params, payload| {
            self.request_json(method, path, params, payload)
        })
    }

    #[allow(dead_code)]
    pub(crate) fn list_dashboard_resources(
        &self,
        version: DashboardResourceApiVersion,
        namespace: &str,
        limit: Option<usize>,
        continue_token: Option<&str>,
    ) -> Result<Value> {
        let version = version.path_segment()?;
        let path = format!(
            "/apis/dashboard.grafana.app/{version}/namespaces/{}/dashboards",
            encode_resource_path_segment(namespace)
        );
        let mut params = Vec::new();
        if let Some(limit) = limit {
            params.push(("limit".to_string(), limit.to_string()));
        }
        if let Some(continue_token) = continue_token.filter(|value| !value.is_empty()) {
            params.push(("continue".to_string(), continue_token.to_string()));
        }
        match self.request_json(Method::GET, &path, &params, None)? {
            Some(Value::Object(object)) => Ok(Value::Object(object)),
            Some(_) => Err(message(format!(
                "Unexpected dashboard resource list payload for namespace {namespace}."
            ))),
            None => Err(message(format!(
                "Unexpected empty dashboard resource list payload for namespace {namespace}."
            ))),
        }
    }

    #[allow(dead_code)]
    pub(crate) fn list_dashboard_resources_if_supported(
        &self,
        version: DashboardResourceApiVersion,
        namespace: &str,
        limit: Option<usize>,
        continue_token: Option<&str>,
    ) -> Result<Option<Value>> {
        match self.list_dashboard_resources(version, namespace, limit, continue_token) {
            Ok(value) => Ok(Some(value)),
            Err(error) if error.status_code() == Some(404) => Ok(None),
            Err(error) => Err(error),
        }
    }

    #[allow(dead_code)]
    pub(crate) fn fetch_dashboard_resource(
        &self,
        version: DashboardResourceApiVersion,
        namespace: &str,
        name: &str,
    ) -> Result<Value> {
        let version = version.path_segment()?;
        let path = format!(
            "/apis/dashboard.grafana.app/{version}/namespaces/{}/dashboards/{}",
            encode_resource_path_segment(namespace),
            encode_resource_path_segment(name)
        );
        match self.request_json(Method::GET, &path, &[], None)? {
            Some(Value::Object(object)) => Ok(Value::Object(object)),
            Some(_) => Err(message(format!(
                "Unexpected dashboard resource payload for {namespace}/{name}."
            ))),
            None => Err(message(format!(
                "Unexpected empty dashboard resource payload for {namespace}/{name}."
            ))),
        }
    }

    #[allow(dead_code)]
    pub(crate) fn fetch_dashboard_resource_if_exists(
        &self,
        version: DashboardResourceApiVersion,
        namespace: &str,
        name: &str,
    ) -> Result<Option<Value>> {
        match self.fetch_dashboard_resource(version, namespace, name) {
            Ok(value) => Ok(Some(value)),
            Err(error) if error.status_code() == Some(404) => Ok(None),
            Err(error) => Err(error),
        }
    }

    pub(crate) fn fetch_folder_if_exists(&self, uid: &str) -> Result<Option<Map<String, Value>>> {
        match self.request_json(
            Method::GET,
            &format!("/api/folders/{}", encode_resource_path_segment(uid)),
            &[],
            None,
        ) {
            Ok(Some(Value::Object(object))) => Ok(Some(object)),
            Ok(Some(_)) => Err(message(format!("Unexpected folder payload for UID {uid}."))),
            Ok(None) => Ok(None),
            Err(error) if error.status_code() == Some(404) => Ok(None),
            Err(error) => Err(error),
        }
    }

    pub(crate) fn fetch_dashboard(&self, uid: &str) -> Result<Value> {
        match self.request_json(
            Method::GET,
            &format!("/api/dashboards/uid/{}", encode_resource_path_segment(uid)),
            &[],
            None,
        )? {
            Some(value) => {
                let object = value_as_object(
                    &value,
                    &format!("Unexpected dashboard payload for UID {uid}."),
                )?;
                if !object.contains_key("dashboard") {
                    return Err(message(format!(
                        "Unexpected dashboard payload for UID {uid}."
                    )));
                }
                Ok(value)
            }
            None => Err(message(format!(
                "Unexpected empty dashboard payload for UID {uid}."
            ))),
        }
    }

    pub(crate) fn fetch_dashboard_if_exists(&self, uid: &str) -> Result<Option<Value>> {
        match self.fetch_dashboard(uid) {
            Ok(value) => Ok(Some(value)),
            Err(error) if error.status_code() == Some(404) => Ok(None),
            Err(error) => Err(error),
        }
    }

    #[allow(dead_code)]
    pub(crate) fn fetch_library_panel(&self, uid: &str) -> Result<Value> {
        match self.request_json(
            Method::GET,
            &format!(
                "/api/library-elements/{}",
                encode_resource_path_segment(uid)
            ),
            &[],
            None,
        )? {
            Some(value) => {
                let object = value_as_object(
                    &value,
                    &format!("Unexpected library panel payload for UID {uid}."),
                )?;
                if !object.contains_key("result") {
                    return Err(message(format!(
                        "Unexpected library panel payload for UID {uid}."
                    )));
                }
                Ok(value)
            }
            None => Err(message(format!(
                "Unexpected empty library panel payload for UID {uid}."
            ))),
        }
    }

    #[allow(dead_code)]
    pub(crate) fn fetch_dashboard_permissions(&self, uid: &str) -> Result<Vec<Map<String, Value>>> {
        let path = format!(
            "/api/dashboards/uid/{}/permissions",
            encode_resource_path_segment(uid)
        );
        self.expect_object_list(
            self.request_json(Method::GET, &path, &[], None)?,
            &format!("Unexpected dashboard permissions payload for UID {uid}."),
        )
    }

    #[allow(dead_code)]
    pub(crate) fn fetch_folder_permissions(&self, uid: &str) -> Result<Vec<Map<String, Value>>> {
        let path = format!(
            "/api/folders/{}/permissions",
            encode_resource_path_segment(uid)
        );
        self.expect_object_list(
            self.request_json(Method::GET, &path, &[], None)?,
            &format!("Unexpected folder permissions payload for UID {uid}."),
        )
    }

    pub(crate) fn create_folder_entry(
        &self,
        title: &str,
        uid: &str,
        parent_uid: Option<&str>,
    ) -> Result<Map<String, Value>> {
        let mut payload = Map::new();
        payload.insert("uid".to_string(), Value::String(uid.to_string()));
        payload.insert("title".to_string(), Value::String(title.to_string()));
        if let Some(parent_uid) = parent_uid.filter(|value| !value.is_empty()) {
            payload.insert(
                "parentUid".to_string(),
                Value::String(parent_uid.to_string()),
            );
        }

        match self.request_json(
            Method::POST,
            "/api/folders",
            &[],
            Some(&Value::Object(payload)),
        )? {
            Some(Value::Object(object)) => Ok(object),
            Some(_) => Err(message(format!(
                "Unexpected folder create response for UID {uid}."
            ))),
            None => Err(message(format!(
                "Unexpected empty folder create response for UID {uid}."
            ))),
        }
    }

    pub(crate) fn update_folder_request(
        &self,
        uid: &str,
        payload: &Map<String, Value>,
    ) -> Result<Map<String, Value>> {
        let path = format!("/api/folders/{}", encode_resource_path_segment(uid));
        match self.request_json(
            Method::PUT,
            &path,
            &[],
            Some(&Value::Object(payload.clone())),
        )? {
            Some(Value::Object(object)) => Ok(object),
            Some(_) => Err(message(format!(
                "Unexpected folder update response for UID {uid}."
            ))),
            None => Err(message(format!(
                "Unexpected empty folder update response for UID {uid}."
            ))),
        }
    }

    pub(crate) fn import_dashboard_request(&self, payload: &Value) -> Result<Value> {
        match self.request_json(Method::POST, "/api/dashboards/db", &[], Some(payload))? {
            Some(value) => {
                value_as_object(&value, "Unexpected dashboard import response from Grafana.")?;
                Ok(value)
            }
            None => Err(message(
                "Unexpected empty dashboard import response from Grafana.",
            )),
        }
    }

    pub(crate) fn delete_dashboard_request(&self, uid: &str) -> Result<Map<String, Value>> {
        let path = format!("/api/dashboards/uid/{}", encode_resource_path_segment(uid));
        match self.request_json(Method::DELETE, &path, &[], None)? {
            Some(Value::Object(object)) => Ok(object),
            Some(_) => Err(message(format!(
                "Unexpected dashboard delete response for UID {uid}."
            ))),
            None => Err(message(format!(
                "Unexpected empty dashboard delete response for UID {uid}."
            ))),
        }
    }

    pub(crate) fn delete_folder_request(&self, uid: &str) -> Result<Map<String, Value>> {
        let path = format!("/api/folders/{}", encode_resource_path_segment(uid));
        match self.request_json(Method::DELETE, &path, &[], None)? {
            Some(Value::Object(object)) => Ok(object),
            Some(_) => Err(message(format!(
                "Unexpected folder delete response for UID {uid}."
            ))),
            None => Err(message(format!(
                "Unexpected empty folder delete response for UID {uid}."
            ))),
        }
    }

    pub(crate) fn list_datasources(&self) -> Result<Vec<Map<String, Value>>> {
        self.expect_object_list(
            self.request_json(Method::GET, "/api/datasources", &[], None)?,
            "Unexpected datasource list response from Grafana.",
        )
    }

    fn expect_object_list(
        &self,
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
            None => Ok(Vec::new()),
            _ => Err(message(error_message)),
        }
    }
}
