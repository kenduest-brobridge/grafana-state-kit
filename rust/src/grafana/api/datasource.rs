use reqwest::Method;
use serde_json::{Map, Value};

use crate::common::{encode_resource_path_segment, message, Result};
use crate::http::JsonHttpClient;

pub(crate) struct DatasourceResourceClient<'a> {
    http: &'a JsonHttpClient,
}

pub(crate) fn datasource_uid(value: &Value) -> Option<&str> {
    value.as_str().filter(|uid| {
        !uid.is_empty()
            && uid.len() <= 40
            && uid
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
    })
}

// A successful HTTP status alone does not establish which resource was created.
pub(crate) fn created_datasource_id(
    response: &Value,
    payload: &Map<String, Value>,
) -> Result<String> {
    let invalid = || {
        message("Unexpected datasource create response from Grafana; creation outcome is unknown. Check the destination before retrying.")
    };
    let datasource = response
        .get("datasource")
        .and_then(Value::as_object)
        .ok_or_else(invalid)?;
    let uid = datasource
        .get("uid")
        .and_then(datasource_uid)
        .ok_or_else(invalid)?;
    let requested_uid = payload
        .get("uid")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty());
    if requested_uid.is_some_and(|expected| expected != uid)
        || response
            .get("uid")
            .is_some_and(|value| value.as_str() != Some(uid))
    {
        return Err(invalid());
    }
    // When Grafana assigns the UID, the name ties the response to this request.
    let names = [response.get("name"), datasource.get("name")];
    if requested_uid.is_none() && names.iter().all(Option::is_none) {
        return Err(invalid());
    }
    for name in names.into_iter().flatten() {
        if !name.is_string() || Some(name) != payload.get("name") {
            return Err(invalid());
        }
    }
    if let (Some(outer), Some(inner)) = (response.get("id"), datasource.get("id")) {
        if outer != inner {
            return Err(invalid());
        }
    }
    Ok(uid.to_owned())
}

impl<'a> DatasourceResourceClient<'a> {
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

    pub(crate) fn list_datasources(&self) -> Result<Vec<Map<String, Value>>> {
        match self.request_json(Method::GET, "/api/datasources", &[], None)? {
            Some(Value::Array(items)) => items
                .into_iter()
                .map(|item| match item {
                    Value::Object(object) => Ok(object),
                    _ => Err(message("Unexpected datasource payload from Grafana.")),
                })
                .collect(),
            _ => Err(message("Unexpected datasource list response from Grafana.")),
        }
    }

    pub(crate) fn fetch_current_org(&self) -> Result<Map<String, Value>> {
        super::fetch_current_org(self.http)
    }

    pub(crate) fn list_orgs(&self) -> Result<Vec<Map<String, Value>>> {
        super::list_org_pages(|method, path, params, payload| {
            self.request_json(method, path, params, payload)
        })
    }

    pub(crate) fn create_org(&self, org_name: &str) -> Result<Map<String, Value>> {
        let payload = Value::Object(Map::from_iter(vec![(
            "name".to_string(),
            Value::String(org_name.to_string()),
        )]));
        match self.request_json(Method::POST, "/api/orgs", &[], Some(&payload))? {
            Some(Value::Object(object)) => Ok(object),
            Some(_) => Err(message("Unexpected create-org payload from Grafana.")),
            None => Err(message("Grafana did not return create-org metadata.")),
        }
    }

    pub(crate) fn create_datasource(
        &self,
        payload: &Map<String, Value>,
    ) -> Result<Map<String, Value>> {
        let response = self.request_json(
            Method::POST,
            "/api/datasources",
            &[],
            Some(&Value::Object(payload.clone())),
        )?;
        let response = response.unwrap_or_default();
        created_datasource_id(&response, payload)?;
        let Value::Object(object) = response else {
            unreachable!("validated datasource response is an object")
        };
        Ok(object)
    }

    pub(crate) fn update_datasource_by_uid(
        &self,
        datasource_uid: &str,
        payload: &Map<String, Value>,
    ) -> Result<Map<String, Value>> {
        match self.request_json(
            Method::PUT,
            &format!(
                "/api/datasources/uid/{}",
                encode_resource_path_segment(datasource_uid)
            ),
            &[],
            Some(&Value::Object(payload.clone())),
        )? {
            Some(Value::Object(object)) => Ok(object),
            _ => Err(message(
                "Unexpected datasource update response from Grafana.",
            )),
        }
    }

    pub(crate) fn delete_datasource_by_uid(&self, datasource_uid: &str) -> Result<Value> {
        Ok(self
            .request_json(
                Method::DELETE,
                &format!(
                    "/api/datasources/uid/{}",
                    encode_resource_path_segment(datasource_uid)
                ),
                &[],
                None,
            )?
            .unwrap_or(Value::Null))
    }
}
