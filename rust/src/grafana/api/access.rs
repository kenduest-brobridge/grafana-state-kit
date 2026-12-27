use reqwest::Method;
use serde_json::{Map, Value};

use crate::common::{message, Result};
use crate::http::JsonHttpClient;

// Grafana SearchOrgs uses offset = page * perpage, unlike user and team search.
pub(crate) fn list_org_pages<F>(mut request: F) -> Result<Vec<Map<String, Value>>>
where
    F: FnMut(Method, &str, &[(String, String)], Option<&Value>) -> Result<Option<Value>>,
{
    const PAGE_SIZE: usize = 1000;
    let mut rows = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for page in 0usize.. {
        // The first request retains Grafana's documented default of 1000.
        let mut params = Vec::new();
        if page > 0 {
            params.push(("perpage".to_string(), PAGE_SIZE.to_string()));
            params.push(("page".to_string(), page.to_string()));
        }
        let Some(Value::Array(batch)) = request(Method::GET, "/api/orgs", &params, None)? else {
            return Err(message("Unexpected /api/orgs payload from Grafana."));
        };
        let len = batch.len();
        for item in batch {
            let Value::Object(org) = item else {
                return Err(message("Unexpected org entry in /api/orgs response."));
            };
            let id = org
                .get("id")
                .and_then(|v| v.as_u64().or_else(|| v.as_str()?.parse().ok()));
            if !id.is_some_and(|id| id > 0 && seen.insert(id)) {
                return Err(message(
                    "Missing or repeated organization ID in /api/orgs response.",
                ));
            }
            rows.push(org);
        }
        if len < PAGE_SIZE {
            break;
        }
    }
    Ok(rows)
}

pub(crate) fn collect_access_pages(
    page_size: usize,
    mut fetch: impl FnMut(usize) -> Result<Vec<Map<String, Value>>>,
) -> Result<Vec<Map<String, Value>>> {
    if page_size == 0 {
        return Err(message("Access page size must be positive."));
    }
    let mut rows = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for page in 1usize.. {
        let batch = fetch(page)?;
        let last = batch.len() < page_size;
        for row in batch {
            if let Some(id) = row.get("id") {
                if !seen.insert(id.to_string()) {
                    return Err(message(format!(
                        "Grafana returned a repeated access ID on page {page}."
                    )));
                }
            } else if !last {
                return Err(message("Missing ID in paged Grafana access inventory."));
            }
            rows.push(row);
        }
        if last {
            break;
        }
    }
    Ok(rows)
}

pub(crate) struct AccessResourceClient<'a> {
    http: &'a JsonHttpClient,
}

impl<'a> AccessResourceClient<'a> {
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
    pub(crate) fn fetch_current_org(&self) -> Result<Map<String, Value>> {
        match self.request_json(Method::GET, "/api/org", &[], None)? {
            Some(value) => {
                let object = value
                    .as_object()
                    .cloned()
                    .ok_or_else(|| message("Unexpected current-org payload from Grafana."))?;
                Ok(object)
            }
            None => Err(message("Grafana did not return current-org metadata.")),
        }
    }

    pub(crate) fn list_orgs(&self) -> Result<Vec<Map<String, Value>>> {
        super::list_org_pages(|method, path, params, payload| {
            self.request_json(method, path, params, payload)
        })
    }

    pub(crate) fn list_org_users(&self) -> Result<Vec<Map<String, Value>>> {
        match self.request_json(Method::GET, "/api/org/users", &[], None)? {
            Some(Value::Array(items)) => items
                .into_iter()
                .map(|item| {
                    item.as_object()
                        .cloned()
                        .ok_or_else(|| message("Unexpected org user entry in /api/org/users."))
                })
                .collect(),
            Some(_) => Err(message("Unexpected org user list response from Grafana.")),
            None => Err(message("Empty org user list response from Grafana.")),
        }
    }

    pub(crate) fn iter_global_users(&self, page_size: usize) -> Result<Vec<Map<String, Value>>> {
        self.read_pages("/api/users", None, page_size)
    }

    pub(crate) fn iter_teams(
        &self,
        query: Option<&str>,
        page_size: usize,
    ) -> Result<Vec<Map<String, Value>>> {
        self.read_pages(
            "/api/teams/search",
            Some(("teams", query.unwrap_or(""))),
            page_size,
        )
    }

    pub(crate) fn list_service_accounts(
        &self,
        page_size: usize,
    ) -> Result<Vec<Map<String, Value>>> {
        self.read_pages(
            "/api/serviceaccounts/search",
            Some(("serviceAccounts", "")),
            page_size,
        )
    }

    fn read_pages(
        &self,
        path: &str,
        search: Option<(&str, &str)>,
        page_size: usize,
    ) -> Result<Vec<Map<String, Value>>> {
        collect_access_pages(page_size, |page| {
            let mut params = Vec::new();
            if let Some((_, query)) = search {
                params.push(("query".to_string(), query.to_string()));
            }
            params.push(("page".to_string(), page.to_string()));
            params.push(("perpage".to_string(), page_size.to_string()));
            let response = self.request_json(Method::GET, path, &params, None)?;
            let items = match (search, response) {
                (Some((field, _)), Some(Value::Object(mut object))) => object.remove(field),
                (None, value) => value,
                _ => None,
            };
            let Some(Value::Array(items)) = items else {
                return Err(message(format!(
                    "Unexpected Grafana list response from {path}."
                )));
            };
            items
                .into_iter()
                .map(|item| match item {
                    Value::Object(row) => Ok(row),
                    _ => Err(message(format!(
                        "Unexpected entry in Grafana response from {path}."
                    ))),
                })
                .collect()
        })
    }
}
