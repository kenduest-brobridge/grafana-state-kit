use std::collections::BTreeSet;

use reqwest::Method;
use serde_json::Value;

use crate::common::{encode_resource_path_segment, message, Result};
use crate::http::JsonHttpClient;

// Also stop servers that return a different, nonterminal token on every page.
const MAX_COLLECTION_PAGES: usize = 10_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AppPlatformApiVersion {
    V1,
    V2,
    V1Beta1,
}

impl AppPlatformApiVersion {
    pub(crate) const fn path_segment(self) -> &'static str {
        match self {
            Self::V1 => "v1",
            Self::V2 => "v2",
            Self::V1Beta1 => "v1beta1",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct AppPlatformResource {
    group: &'static str,
    version: AppPlatformApiVersion,
    plural: &'static str,
    kind: &'static str,
}

impl AppPlatformResource {
    pub(crate) const fn new(
        group: &'static str,
        version: AppPlatformApiVersion,
        plural: &'static str,
        kind: &'static str,
    ) -> Self {
        Self {
            group,
            version,
            plural,
            kind,
        }
    }

    pub(crate) const fn version(self) -> AppPlatformApiVersion {
        self.version
    }

    pub(crate) fn collection_template(self) -> String {
        self.path_for_namespace("{namespace}")
    }

    pub(crate) fn matches_document(self, doc: &Value) -> bool {
        doc["kind"] == self.kind
            && doc["apiVersion"] == format!("{}/{}", self.group, self.version.path_segment())
    }

    pub(crate) fn collection_path(self, namespace: &str) -> String {
        self.path_for_namespace(&encode_resource_path_segment(namespace))
    }

    fn path_for_namespace(self, namespace: &str) -> String {
        format!(
            "/apis/{}/{}/namespaces/{}/{}",
            self.group,
            self.version.path_segment(),
            namespace,
            self.plural
        )
    }

    pub(crate) fn item_path(self, namespace: &str, name: &str) -> String {
        format!(
            "{}/{}",
            self.collection_path(namespace),
            encode_resource_path_segment(name)
        )
    }
}

pub(crate) struct AppPlatformResourceClient<'a> {
    http: &'a JsonHttpClient,
}

impl<'a> AppPlatformResourceClient<'a> {
    pub(crate) fn new(http: &'a JsonHttpClient) -> Self {
        Self { http }
    }

    #[allow(dead_code)]
    pub(crate) fn is_served(&self, resource: AppPlatformResource, namespace: &str) -> Result<bool> {
        let path = resource.collection_path(namespace);
        match self.http.request_json(
            Method::GET,
            &path,
            &[("limit".to_string(), "1".to_string())],
            None,
        ) {
            Ok(value) => {
                let object = collection_object(value, resource, namespace, &path)?;
                collection_continue(&object).map(|_| true)
            }
            Err(error) if error.status_code() == Some(404) => Ok(false),
            Err(error) => Err(error),
        }
    }

    pub(crate) fn list_all(
        &self,
        resource: AppPlatformResource,
        namespace: &str,
        limit: Option<usize>,
    ) -> Result<Vec<Value>> {
        self.list_all_with_params(resource, namespace, limit, Vec::new(), None)
    }

    pub(crate) fn get(
        &self,
        resource: AppPlatformResource,
        namespace: &str,
        name: &str,
    ) -> Result<Value> {
        self.get_with_params(resource, namespace, name, &[])
    }

    pub(crate) fn get_if_exists(
        &self,
        resource: AppPlatformResource,
        namespace: &str,
        name: &str,
    ) -> Result<Option<Value>> {
        match self.get(resource, namespace, name) {
            Ok(value) => Ok(Some(value)),
            Err(error) if error.status_code() == Some(404) => Ok(None),
            Err(error) => Err(error),
        }
    }

    #[allow(dead_code)]
    pub(crate) fn list_history(
        &self,
        resource: AppPlatformResource,
        namespace: &str,
        name: &str,
        limit: Option<usize>,
    ) -> Result<Vec<Value>> {
        if resource.version() == AppPlatformApiVersion::V1Beta1 {
            return Err(message(
                "Resource history requires a stable v1 or v2 App Platform API.",
            ));
        }
        self.list_all_with_params(
            resource,
            namespace,
            limit,
            vec![
                ("fieldSelector".to_string(), format!("metadata.name={name}")),
                (
                    "labelSelector".to_string(),
                    "grafana.app/get-history=true".to_string(),
                ),
            ],
            Some(name),
        )
    }

    #[allow(dead_code)]
    pub(crate) fn get_at_resource_version(
        &self,
        resource: AppPlatformResource,
        namespace: &str,
        name: &str,
        resource_version: &str,
    ) -> Result<Value> {
        if resource.version() == AppPlatformApiVersion::V1Beta1 {
            return Err(message(
                "Historical reads require a stable v1 or v2 App Platform API.",
            ));
        }
        self.get_with_params(
            resource,
            namespace,
            name,
            &[("resourceVersion".to_string(), resource_version.to_string())],
        )
    }

    fn list_all_with_params(
        &self,
        resource: AppPlatformResource,
        namespace: &str,
        limit: Option<usize>,
        base_params: Vec<(String, String)>,
        expected_name: Option<&str>,
    ) -> Result<Vec<Value>> {
        let path = resource.collection_path(namespace);
        let mut items = Vec::new();
        let mut continuation: Option<String> = None;
        let mut seen_tokens = BTreeSet::new();

        loop {
            let mut params = base_params.clone();
            if let Some(limit) = limit {
                params.push(("limit".to_string(), limit.to_string()));
            }
            if let Some(token) = continuation.as_deref() {
                params.push(("continue".to_string(), token.to_string()));
            }
            let response = collection_page(
                self.http.request_json(Method::GET, &path, &params, None),
                continuation.is_some(),
            )?;
            let object = collection_object(response, resource, namespace, &path)?;
            let page_items = object
                .get("items")
                .and_then(Value::as_array)
                .ok_or_else(|| {
                    message(format!(
                        "App Platform collection payload from {path} is missing an items array."
                    ))
                })?;
            if let Some(expected_name) = expected_name {
                for item in page_items {
                    resource_object(item, resource, namespace, Some(expected_name), &path)?;
                }
            }
            items.extend(page_items.iter().cloned());

            continuation = collection_continue(&object)?.map(str::to_string);
            let Some(token) = continuation.as_ref() else {
                break;
            };
            check_next_page(&mut seen_tokens, token, &path, MAX_COLLECTION_PAGES)?;
        }

        Ok(items)
    }

    fn get_with_params(
        &self,
        resource: AppPlatformResource,
        namespace: &str,
        name: &str,
        params: &[(String, String)],
    ) -> Result<Value> {
        let path = resource.item_path(namespace, name);
        match self.http.request_json(Method::GET, &path, params, None)? {
            Some(value @ Value::Object(_)) => {
                resource_object(&value, resource, namespace, Some(name), &path)?;
                Ok(value)
            }
            Some(_) => Err(message(format!(
                "Unexpected App Platform resource payload from {path}."
            ))),
            None => Err(message(format!(
                "Unexpected empty App Platform resource payload from {path}."
            ))),
        }
    }
}

// A missing continuation page must not trigger a fallback to another API.
pub(crate) fn collection_page(
    response: Result<Option<Value>>,
    continued: bool,
) -> Result<Option<Value>> {
    match response {
        Err(error) if continued && error.status_code() == Some(404) => Err(message(format!(
            "Incomplete collection: continuation request failed: {error}"
        ))),
        other => other,
    }
}

pub(crate) fn collection_continue(object: &serde_json::Map<String, Value>) -> Result<Option<&str>> {
    let Some(metadata) = object.get("metadata") else {
        return Ok(None);
    };
    let invalid = || {
        message("Invalid pagination metadata: expected an object with an optional string continue token.")
    };
    let metadata = metadata.as_object().ok_or_else(invalid)?;
    let token = match metadata.get("continue") {
        None => None,
        Some(Value::String(token)) => (!token.is_empty()).then_some(token.as_str()),
        Some(_) => return Err(invalid()),
    };
    if let Some(remaining) = metadata.get("remainingItemCount") {
        let count = remaining.as_u64().ok_or_else(|| {
            message("Invalid pagination metadata: expected a nonnegative remainingItemCount.")
        })?;
        if count > 0 && token.is_none() {
            return Err(message(
                "Incomplete collection: missing continuation token.",
            ));
        }
    }
    Ok(token)
}

fn check_next_page(
    seen: &mut BTreeSet<String>,
    token: &str,
    path: &str,
    max_pages: usize,
) -> Result<()> {
    if !seen.insert(token.to_string()) {
        return Err(message(format!(
            "App Platform collection from {path} repeated continue token."
        )));
    }
    if seen.len() >= max_pages {
        return Err(message(format!(
            "Incomplete collection from {path} exceeded {max_pages} pages."
        )));
    }
    Ok(())
}

#[test]
fn app_collection_guards_unique_and_repeated_tokens_without_echoing_them() {
    let mut seen = BTreeSet::new();
    check_next_page(&mut seen, "first", "/items", 2).unwrap();
    for token in ["first", "second"] {
        let error = check_next_page(&mut seen, token, "/items", 2).unwrap_err();
        assert!(!error.to_string().contains(token));
    }
}

fn collection_object(
    value: Option<Value>,
    resource: AppPlatformResource,
    namespace: &str,
    path: &str,
) -> Result<serde_json::Map<String, Value>> {
    let Some(Value::Object(object)) = value else {
        return Err(message(format!(
            "Unexpected empty or non-object App Platform collection payload from {path}."
        )));
    };
    let expected_api_version = format!("{}/{}", resource.group, resource.version.path_segment());
    let expected_kind = format!("{}List", resource.kind);
    if object.get("apiVersion").and_then(Value::as_str) != Some(&expected_api_version)
        || object.get("kind").and_then(Value::as_str) != Some(&expected_kind)
    {
        return Err(message(format!(
            "App Platform collection payload from {path} has unexpected apiVersion or kind; expected {expected_api_version}/{expected_kind}."
        )));
    }
    if object.get("items").and_then(Value::as_array).is_none() {
        return Err(message(format!(
            "App Platform collection payload from {path} is missing an items array."
        )));
    }
    for item in object
        .get("items")
        .and_then(Value::as_array)
        .expect("items array was validated above")
    {
        resource_object(item, resource, namespace, None, path)?;
    }
    Ok(object)
}

fn resource_object(
    value: &Value,
    resource: AppPlatformResource,
    namespace: &str,
    expected_name: Option<&str>,
    path: &str,
) -> Result<()> {
    let object = value.as_object().ok_or_else(|| {
        message(format!(
            "App Platform resource payload from {path} must be a JSON object."
        ))
    })?;
    let expected_api_version = format!("{}/{}", resource.group, resource.version.path_segment());
    if object.get("apiVersion").and_then(Value::as_str) != Some(&expected_api_version) {
        return Err(message(format!(
            "App Platform resource payload from {path} has unexpected apiVersion; expected {expected_api_version}."
        )));
    }
    if object.get("kind").and_then(Value::as_str) != Some(resource.kind) {
        return Err(message(format!(
            "App Platform resource payload from {path} has unexpected kind; expected {}.",
            resource.kind
        )));
    }
    let metadata = object
        .get("metadata")
        .and_then(Value::as_object)
        .ok_or_else(|| {
            message(format!(
                "App Platform resource payload from {path} is missing metadata."
            ))
        })?;
    let name = metadata
        .get("name")
        .and_then(Value::as_str)
        .filter(|name| !name.trim().is_empty())
        .ok_or_else(|| {
            message(format!(
                "App Platform resource payload from {path} is missing metadata.name."
            ))
        })?;
    if expected_name.is_some_and(|expected| name != expected) {
        return Err(message(format!(
            "App Platform resource payload from {path} has metadata.name {name:?}; expected {:?}.",
            expected_name.expect("expected name is present")
        )));
    }
    if metadata.get("namespace").and_then(Value::as_str) != Some(namespace) {
        return Err(message(format!(
            "App Platform resource payload from {path} has an unexpected namespace; expected {namespace}."
        )));
    }
    Ok(())
}
