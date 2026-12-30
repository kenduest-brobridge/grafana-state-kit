#![allow(dead_code)]

use crate::alert::{
    build_compare_document, build_contact_point_import_payload, build_mute_timing_import_payload,
    build_policies_import_payload, build_rule_import_payload, build_template_import_payload,
    normalize_compare_payload, CONTACT_POINT_KIND, MUTE_TIMING_KIND, POLICIES_KIND, RULE_KIND,
    TEMPLATE_KIND,
};
use crate::common::{encode_resource_path_segment, message, string_field, Result};
pub(crate) use crate::grafana_api::alerting::request_object_with_request;
pub(crate) use crate::grafana_api::alerting::RulePreviewIndex;
pub(crate) use crate::grafana_api::alerting::{
    request_array_with_request, request_optional_object_with_request,
};
use crate::grafana_api::parse_template_list_response;
use reqwest::Method;
use serde_json::{Map, Value};

fn request_template_list_with_request<F>(request_json: &mut F) -> Result<Vec<Map<String, Value>>>
where
    F: FnMut(Method, &str, &[(String, String)], Option<&Value>) -> Result<Option<Value>>,
{
    parse_template_list_response(request_json(
        Method::GET,
        "/api/v1/provisioning/templates",
        &[],
        None,
    )?)
}

pub(crate) fn find_rule_with_request<F>(
    request_json: F,
    uid: &str,
) -> Result<Option<Map<String, Value>>>
where
    F: FnMut(Method, &str, &[(String, String)], Option<&Value>) -> Result<Option<Value>>,
{
    find_rule_for_import(request_json, uid, None)
}

pub(crate) fn find_rule_for_import<F>(
    request_json: F,
    uid: &str,
    preview: Option<&mut RulePreviewIndex>,
) -> Result<Option<Map<String, Value>>>
where
    F: FnMut(Method, &str, &[(String, String)], Option<&Value>) -> Result<Option<Value>>,
{
    super::alerting::request_optional_object(
        request_json,
        Method::GET,
        &format!(
            "/api/v1/provisioning/alert-rules/{}",
            encode_resource_path_segment(uid)
        ),
        None,
        preview,
    )
}

pub(crate) fn fetch_live_compare_document_with_request<F>(
    mut request_json: F,
    kind: &str,
    payload: &Map<String, Value>,
) -> Result<Option<Value>>
where
    F: FnMut(Method, &str, &[(String, String)], Option<&Value>) -> Result<Option<Value>>,
{
    match kind {
        RULE_KIND => {
            let uid = string_field(payload, "uid", "");
            if uid.is_empty() {
                return Ok(None);
            }
            Ok(
                find_rule_with_request(&mut request_json, &uid)?.map(|remote| {
                    build_compare_document(kind, &normalize_compare_payload(kind, &remote))
                }),
            )
        }
        CONTACT_POINT_KIND => {
            let uid = string_field(payload, "uid", "");
            let rows = request_array_with_request(
                &mut request_json,
                Method::GET,
                "/api/v1/provisioning/contact-points",
                None,
                "Unexpected contact-point list response from Grafana.",
            )?;
            if rows.iter().any(|row| {
                string_field(row, "uid", "").trim().is_empty()
                    && string_field(row, "name", "").trim().is_empty()
            }) {
                return Err(message(
                    "Missing contact-point identity in Grafana response.",
                ));
            }
            let remote = rows
                .into_iter()
                .find(|item| string_field(item, "uid", "") == uid);
            Ok(remote
                .map(|item| build_compare_document(kind, &normalize_compare_payload(kind, &item))))
        }
        MUTE_TIMING_KIND => {
            let name = string_field(payload, "name", "");
            let rows = request_array_with_request(
                &mut request_json,
                Method::GET,
                "/api/v1/provisioning/mute-timings",
                None,
                "Unexpected mute-timing list response from Grafana.",
            )?;
            if rows
                .iter()
                .any(|row| string_field(row, "name", "").trim().is_empty())
            {
                return Err(message("Missing mute-timing name in Grafana response."));
            }
            let remote = rows
                .into_iter()
                .find(|item| string_field(item, "name", "") == name);
            Ok(remote
                .map(|item| build_compare_document(kind, &normalize_compare_payload(kind, &item))))
        }
        TEMPLATE_KIND => {
            let name = string_field(payload, "name", "");
            Ok(request_optional_object_with_request(
                &mut request_json,
                Method::GET,
                &format!(
                    "/api/v1/provisioning/templates/{}",
                    encode_resource_path_segment(&name)
                ),
                None,
            )?
            .map(|remote| build_compare_document(kind, &normalize_compare_payload(kind, &remote))))
        }
        POLICIES_KIND => {
            // A desired policy requires the singleton, even when inventory is optional.
            let remote = request_object_with_request(
                &mut request_json,
                Method::GET,
                "/api/v1/provisioning/policies",
                None,
                "Unexpected notification policy response from Grafana.",
            )?;
            Ok(Some(build_compare_document(
                kind,
                &normalize_compare_payload(kind, &remote),
            )))
        }
        _ => unreachable!(),
    }
}

#[cfg(test)]
pub(crate) fn determine_import_action_with_request<F>(
    mut request_json: F,
    kind: &str,
    payload: &Map<String, Value>,
    replace_existing: bool,
) -> Result<&'static str>
where
    F: FnMut(Method, &str, &[(String, String)], Option<&Value>) -> Result<Option<Value>>,
{
    match kind {
        RULE_KIND => {
            let uid = string_field(payload, "uid", "");
            if uid.is_empty() {
                return Ok("would-create");
            }
            if request_optional_object_with_request(
                &mut request_json,
                Method::GET,
                &format!(
                    "/api/v1/provisioning/alert-rules/{}",
                    encode_resource_path_segment(&uid)
                ),
                None,
            )?
            .is_some()
            {
                if replace_existing {
                    Ok("would-update")
                } else {
                    Ok("would-fail-existing")
                }
            } else {
                Ok("would-create")
            }
        }
        CONTACT_POINT_KIND => {
            let uid = string_field(payload, "uid", "");
            let exists = request_array_with_request(
                &mut request_json,
                Method::GET,
                "/api/v1/provisioning/contact-points",
                None,
                "Unexpected contact-point list response from Grafana.",
            )?
            .into_iter()
            .any(|item| string_field(&item, "uid", "") == uid);
            if exists {
                if replace_existing {
                    Ok("would-update")
                } else {
                    Ok("would-fail-existing")
                }
            } else {
                Ok("would-create")
            }
        }
        MUTE_TIMING_KIND => {
            let name = string_field(payload, "name", "");
            let exists = request_array_with_request(
                &mut request_json,
                Method::GET,
                "/api/v1/provisioning/mute-timings",
                None,
                "Unexpected mute-timing list response from Grafana.",
            )?
            .into_iter()
            .any(|item| string_field(&item, "name", "") == name);
            if exists {
                if replace_existing {
                    Ok("would-update")
                } else {
                    Ok("would-fail-existing")
                }
            } else {
                Ok("would-create")
            }
        }
        TEMPLATE_KIND => {
            let name = string_field(payload, "name", "");
            let exists = request_optional_object_with_request(
                &mut request_json,
                Method::GET,
                &format!(
                    "/api/v1/provisioning/templates/{}",
                    encode_resource_path_segment(&name)
                ),
                None,
            )?
            .is_some();
            if exists {
                if replace_existing {
                    Ok("would-update")
                } else {
                    Ok("would-fail-existing")
                }
            } else {
                Ok("would-create")
            }
        }
        POLICIES_KIND => Ok("would-update"),
        _ => unreachable!(),
    }
}

#[cfg(test)]
pub(crate) fn import_resource_document_with_request<F>(
    mut request_json: F,
    kind: &str,
    payload: &Map<String, Value>,
    replace_existing: bool,
) -> Result<(String, String)>
where
    F: FnMut(Method, &str, &[(String, String)], Option<&Value>) -> Result<Option<Value>>,
{
    match kind {
        RULE_KIND => {
            let uid = string_field(payload, "uid", "");
            if replace_existing
                && !uid.is_empty()
                && request_optional_object_with_request(
                    &mut request_json,
                    Method::GET,
                    &format!(
                        "/api/v1/provisioning/alert-rules/{}",
                        encode_resource_path_segment(&uid)
                    ),
                    None,
                )?
                .is_some()
            {
                let result = request_object_with_request(
                    &mut request_json,
                    Method::PUT,
                    &format!(
                        "/api/v1/provisioning/alert-rules/{}",
                        encode_resource_path_segment(&uid)
                    ),
                    Some(&Value::Object(payload.clone())),
                    "Unexpected alert-rule update response from Grafana.",
                )?;
                return Ok(("updated".to_string(), string_field(&result, "uid", &uid)));
            }
            let result = request_object_with_request(
                &mut request_json,
                Method::POST,
                "/api/v1/provisioning/alert-rules",
                Some(&Value::Object(payload.clone())),
                "Unexpected alert-rule create response from Grafana.",
            )?;
            Ok(("created".to_string(), string_field(&result, "uid", &uid)))
        }
        CONTACT_POINT_KIND => {
            let uid = string_field(payload, "uid", "");
            if replace_existing && !uid.is_empty() {
                let existing: Vec<String> = request_array_with_request(
                    &mut request_json,
                    Method::GET,
                    "/api/v1/provisioning/contact-points",
                    None,
                    "Unexpected contact-point list response from Grafana.",
                )?
                .into_iter()
                .map(|item| string_field(&item, "uid", ""))
                .collect();
                if existing.iter().any(|item| item == &uid) {
                    let result = request_object_with_request(
                        &mut request_json,
                        Method::PUT,
                        &format!(
                            "/api/v1/provisioning/contact-points/{}",
                            encode_resource_path_segment(&uid)
                        ),
                        Some(&Value::Object(payload.clone())),
                        "Unexpected contact-point update response from Grafana.",
                    )?;
                    return Ok(("updated".to_string(), string_field(&result, "uid", &uid)));
                }
            }
            let result = request_object_with_request(
                &mut request_json,
                Method::POST,
                "/api/v1/provisioning/contact-points",
                Some(&Value::Object(payload.clone())),
                "Unexpected contact-point create response from Grafana.",
            )?;
            Ok(("created".to_string(), string_field(&result, "uid", &uid)))
        }
        MUTE_TIMING_KIND => {
            let name = string_field(payload, "name", "");
            if replace_existing && !name.is_empty() {
                let existing: Vec<String> = request_array_with_request(
                    &mut request_json,
                    Method::GET,
                    "/api/v1/provisioning/mute-timings",
                    None,
                    "Unexpected mute-timing list response from Grafana.",
                )?
                .into_iter()
                .map(|item| string_field(&item, "name", ""))
                .collect();
                if existing.iter().any(|item| item == &name) {
                    let result = request_object_with_request(
                        &mut request_json,
                        Method::PUT,
                        &format!(
                            "/api/v1/provisioning/mute-timings/{}",
                            encode_resource_path_segment(&name)
                        ),
                        Some(&Value::Object(payload.clone())),
                        "Unexpected mute-timing update response from Grafana.",
                    )?;
                    return Ok(("updated".to_string(), string_field(&result, "name", &name)));
                }
            }
            let result = request_object_with_request(
                &mut request_json,
                Method::POST,
                "/api/v1/provisioning/mute-timings",
                Some(&Value::Object(payload.clone())),
                "Unexpected mute-timing create response from Grafana.",
            )?;
            Ok(("created".to_string(), string_field(&result, "name", &name)))
        }
        TEMPLATE_KIND => {
            let name = string_field(payload, "name", "");
            let existing = request_optional_object_with_request(
                &mut request_json,
                Method::GET,
                &format!(
                    "/api/v1/provisioning/templates/{}",
                    encode_resource_path_segment(&name)
                ),
                None,
            )?;
            if existing.is_some() && !replace_existing {
                return Err(message(format!(
                    "Template {name:?} already exists. Preview updates with --overwrite --dry-run."
                )));
            }
            let mut template_payload = payload.clone();
            if let Some(current) = existing {
                template_payload.insert(
                    "version".to_string(),
                    Value::String(string_field(&current, "version", "")),
                );
            } else {
                template_payload.insert("version".to_string(), Value::String(String::new()));
            }
            let mut body = template_payload.clone();
            body.remove("name");
            let result = request_object_with_request(
                &mut request_json,
                Method::PUT,
                &format!(
                    "/api/v1/provisioning/templates/{}",
                    encode_resource_path_segment(&name)
                ),
                Some(&Value::Object(body)),
                "Unexpected template update response from Grafana.",
            )?;
            let status = if template_payload
                .get("version")
                .and_then(Value::as_str)
                .unwrap_or("")
                .is_empty()
            {
                "created"
            } else {
                "updated"
            };
            Ok((status.to_string(), string_field(&result, "name", &name)))
        }
        POLICIES_KIND => {
            let result = request_object_with_request(
                &mut request_json,
                Method::PUT,
                "/api/v1/provisioning/policies",
                Some(&Value::Object(payload.clone())),
                "Unexpected notification policy update response from Grafana.",
            )?;
            Ok((
                "updated".to_string(),
                string_field(&result, "receiver", "root"),
            ))
        }
        _ => unreachable!(),
    }
}

pub(crate) fn request_live_resources_by_kind_with_request<F>(
    request_json: &mut F,
    kind: &str,
) -> Result<Vec<Map<String, Value>>>
where
    F: FnMut(Method, &str, &[(String, String)], Option<&Value>) -> Result<Option<Value>>,
{
    match kind {
        RULE_KIND => request_array_with_request(
            request_json,
            Method::GET,
            "/api/v1/provisioning/alert-rules",
            None,
            "Unexpected alert-rule list response from Grafana.",
        ),
        CONTACT_POINT_KIND => request_array_with_request(
            request_json,
            Method::GET,
            "/api/v1/provisioning/contact-points",
            None,
            "Unexpected contact-point list response from Grafana.",
        ),
        MUTE_TIMING_KIND => request_array_with_request(
            request_json,
            Method::GET,
            "/api/v1/provisioning/mute-timings",
            None,
            "Unexpected mute-timing list response from Grafana.",
        ),
        TEMPLATE_KIND => request_template_list_with_request(request_json),
        POLICIES_KIND => Ok(request_optional_object_with_request(
            request_json,
            Method::GET,
            "/api/v1/provisioning/policies",
            None,
        )?
        .into_iter()
        .collect()),
        _ => unreachable!(),
    }
}

pub(crate) fn apply_create_with_request<F>(
    request_json: &mut F,
    kind: &str,
    payload: &Map<String, Value>,
) -> Result<Value>
where
    F: FnMut(Method, &str, &[(String, String)], Option<&Value>) -> Result<Option<Value>>,
{
    match kind {
        RULE_KIND => Ok(request_json(
            Method::POST,
            "/api/v1/provisioning/alert-rules",
            &[],
            Some(&Value::Object(build_rule_import_payload(payload)?)),
        )?
        .unwrap_or(Value::Null)),
        CONTACT_POINT_KIND => Ok(request_json(
            Method::POST,
            "/api/v1/provisioning/contact-points",
            &[],
            Some(&Value::Object(build_contact_point_import_payload(payload)?)),
        )?
        .unwrap_or(Value::Null)),
        MUTE_TIMING_KIND => Ok(request_json(
            Method::POST,
            "/api/v1/provisioning/mute-timings",
            &[],
            Some(&Value::Object(build_mute_timing_import_payload(payload)?)),
        )?
        .unwrap_or(Value::Null)),
        TEMPLATE_KIND => {
            let mut template_payload = build_template_import_payload(payload)?;
            let name = string_field(&template_payload, "name", "");
            template_payload.insert("version".to_string(), Value::String(String::new()));
            template_payload.remove("name");
            Ok(request_json(
                Method::PUT,
                &format!(
                    "/api/v1/provisioning/templates/{}",
                    encode_resource_path_segment(&name)
                ),
                &[],
                Some(&Value::Object(template_payload)),
            )?
            .unwrap_or(Value::Null))
        }
        POLICIES_KIND => Ok(request_json(
            Method::PUT,
            "/api/v1/provisioning/policies",
            &[],
            Some(&Value::Object(build_policies_import_payload(payload)?)),
        )?
        .unwrap_or(Value::Null)),
        _ => Err(message(format!("Unsupported alert create kind {kind}."))),
    }
}

pub(crate) fn apply_prepared_rule_update_with_request<F>(
    request_json: &mut F,
    uid: &str,
    payload: &Map<String, Value>,
) -> Result<Value>
where
    F: FnMut(Method, &str, &[(String, String)], Option<&Value>) -> Result<Option<Value>>,
{
    Ok(request_json(
        Method::PUT,
        &format!(
            "/api/v1/provisioning/alert-rules/{}",
            encode_resource_path_segment(uid)
        ),
        &[],
        Some(&Value::Object(payload.clone())),
    )?
    .unwrap_or(Value::Null))
}

pub(crate) fn apply_update_with_request<F>(
    request_json: &mut F,
    kind: &str,
    identity: &str,
    payload: &Map<String, Value>,
) -> Result<Value>
where
    F: FnMut(Method, &str, &[(String, String)], Option<&Value>) -> Result<Option<Value>>,
{
    match kind {
        RULE_KIND => {
            let mut body = build_rule_import_payload(payload)?;
            if !body.contains_key("uid") && !identity.is_empty() {
                body.insert("uid".to_string(), Value::String(identity.to_string()));
            }
            let uid = string_field(&body, "uid", identity);
            apply_prepared_rule_update_with_request(request_json, &uid, &body)
        }
        CONTACT_POINT_KIND => {
            let mut body = build_contact_point_import_payload(payload)?;
            if !body.contains_key("uid") && !identity.is_empty() {
                body.insert("uid".to_string(), Value::String(identity.to_string()));
            }
            let uid = string_field(&body, "uid", identity);
            Ok(request_json(
                Method::PUT,
                &format!(
                    "/api/v1/provisioning/contact-points/{}",
                    encode_resource_path_segment(&uid)
                ),
                &[],
                Some(&Value::Object(body)),
            )?
            .unwrap_or(Value::Null))
        }
        MUTE_TIMING_KIND => {
            let body = build_mute_timing_import_payload(payload)?;
            let name = string_field(&body, "name", identity);
            Ok(request_json(
                Method::PUT,
                &format!(
                    "/api/v1/provisioning/mute-timings/{}",
                    encode_resource_path_segment(&name)
                ),
                &[],
                Some(&Value::Object(body)),
            )?
            .unwrap_or(Value::Null))
        }
        TEMPLATE_KIND => {
            let mut body = build_template_import_payload(payload)?;
            let name = string_field(&body, "name", identity);
            let existing = request_optional_object_with_request(
                &mut *request_json,
                Method::GET,
                &format!(
                    "/api/v1/provisioning/templates/{}",
                    encode_resource_path_segment(&name)
                ),
                None,
            )?;
            body.insert(
                "version".to_string(),
                Value::String(
                    existing
                        .as_ref()
                        .map(|item| string_field(item, "version", ""))
                        .unwrap_or_default(),
                ),
            );
            body.remove("name");
            Ok(request_json(
                Method::PUT,
                &format!(
                    "/api/v1/provisioning/templates/{}",
                    encode_resource_path_segment(&name)
                ),
                &[],
                Some(&Value::Object(body)),
            )?
            .unwrap_or(Value::Null))
        }
        POLICIES_KIND => Ok(request_json(
            Method::PUT,
            "/api/v1/provisioning/policies",
            &[],
            Some(&Value::Object(build_policies_import_payload(payload)?)),
        )?
        .unwrap_or(Value::Null)),
        _ => Err(message(format!("Unsupported alert update kind {kind}."))),
    }
}

pub(crate) fn apply_delete_with_request<F>(
    request_json: &mut F,
    kind: &str,
    identity: &str,
    allow_policy_reset: bool,
) -> Result<Value>
where
    F: FnMut(Method, &str, &[(String, String)], Option<&Value>) -> Result<Option<Value>>,
{
    match kind {
        RULE_KIND => Ok(request_json(
            Method::DELETE,
            &format!(
                "/api/v1/provisioning/alert-rules/{}",
                encode_resource_path_segment(identity)
            ),
            &[],
            None,
        )?
        .unwrap_or(Value::Null)),
        CONTACT_POINT_KIND => Ok(request_json(
            Method::DELETE,
            &format!(
                "/api/v1/provisioning/contact-points/{}",
                encode_resource_path_segment(identity)
            ),
            &[],
            None,
        )?
        .unwrap_or(Value::Null)),
        MUTE_TIMING_KIND => Ok(request_json(
            Method::DELETE,
            &format!(
                "/api/v1/provisioning/mute-timings/{}",
                encode_resource_path_segment(identity)
            ),
            &[("version".to_string(), String::new())],
            None,
        )?
        .unwrap_or(Value::Null)),
        TEMPLATE_KIND => Ok(request_json(
            Method::DELETE,
            &format!(
                "/api/v1/provisioning/templates/{}",
                encode_resource_path_segment(identity)
            ),
            &[("version".to_string(), String::new())],
            None,
        )?
        .unwrap_or(Value::Null)),
        POLICIES_KIND => {
            if !allow_policy_reset {
                return Err(message(
                    "Refusing live notification policy reset without --allow-policy-reset.",
                ));
            }
            Ok(
                request_json(Method::DELETE, "/api/v1/provisioning/policies", &[], None)?
                    .unwrap_or(Value::Null),
            )
        }
        _ => Err(message(format!("Unsupported alert delete kind {kind}."))),
    }
}
