use crate::common::api_response;
use crate::grafana_api::alert_live::request_optional_object_with_request;
use reqwest::Method;

#[test]
fn contact_point_import_preserves_forbidden_without_retry_or_create_fallback() {
    use crate::grafana_api::alert_live::import_resource_document_with_request;
    use serde_json::json;

    let payload = json!({
        "uid": "cp-main",
        "name": "Main",
        "type": "webhook",
        "settings": {"url": "http://127.0.0.1/hook"}
    });
    for forbidden_method in [Method::GET, Method::PUT, Method::POST] {
        let mut calls = Vec::new();
        let replace_existing = forbidden_method != Method::POST;
        let error = import_resource_document_with_request(
            |method, path, _params, _payload| {
                calls.push((method.clone(), path.to_string()));
                if method == forbidden_method {
                    return Err(api_response(
                        403,
                        format!("http://127.0.0.1:3000{path}"),
                        r#"{"message":"permission denied"}"#,
                    ));
                }
                assert_eq!(method, Method::GET);
                Ok(Some(json!([payload.clone()])))
            },
            super::CONTACT_POINT_KIND,
            payload.as_object().unwrap(),
            replace_existing,
        )
        .unwrap_err();

        assert_eq!(error.status_code(), Some(403));
        assert!(error.to_string().contains("permission denied"));
        let expected = if forbidden_method == Method::PUT {
            vec![
                (
                    Method::GET,
                    "/api/v1/provisioning/contact-points".to_string(),
                ),
                (
                    Method::PUT,
                    "/api/v1/provisioning/contact-points/cp-main".to_string(),
                ),
            ]
        } else {
            vec![(
                forbidden_method,
                "/api/v1/provisioning/contact-points".to_string(),
            )]
        };
        assert_eq!(calls, expected);
    }
}

#[test]
fn alert_detail_requires_the_requested_identity_on_success() {
    use serde_json::json;
    for (base, field) in [("alert-rules", "uid"), ("templates", "name")] {
        let path = format!("/api/v1/provisioning/{base}/a%2Fb");
        for body in [
            None,
            Some(json!({})),
            Some(json!({(field): "other"})),
            Some(json!({(field): "a/b"})),
        ] {
            let result = request_optional_object_with_request(
                |_, requested, _, _| {
                    assert_eq!(requested, path);
                    Ok(body.clone())
                },
                Method::GET,
                &path,
                None,
            );
            assert_eq!(result.is_ok(), body == Some(json!({(field): "a/b"})));
        }
    }
}

#[test]
fn desired_policy_404_is_not_a_create_but_optional_inventory_can_be_empty() {
    use crate::grafana_api::alert_live::{
        fetch_live_compare_document_with_request, request_live_resources_by_kind_with_request,
    };
    let mut missing =
        |_: Method, path: &str, _: &[(String, String)], _: Option<&serde_json::Value>| {
            assert_eq!(path, "/api/v1/provisioning/policies");
            Err(api_response(404, path, ""))
        };
    let result = fetch_live_compare_document_with_request(
        &mut missing,
        super::POLICIES_KIND,
        &Default::default(),
    );
    assert_eq!(result.unwrap_err().status_code(), Some(404));
    assert!(
        request_live_resources_by_kind_with_request(&mut missing, super::POLICIES_KIND)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn only_template_collections_accept_null_after_detail_404() {
    for (collection, accepts_null) in [("templates", true), ("alert-rules", false)] {
        let base = format!("/api/v1/provisioning/{collection}");
        let result = request_optional_object_with_request(
            |_, path, _, _| {
                if path == base {
                    return Ok(Some(serde_json::Value::Null));
                }
                Err(api_response(404, path, ""))
            },
            Method::GET,
            &format!("{base}/missing"),
            None,
        );
        assert_eq!(matches!(result, Ok(None)), accepts_null);
    }
}

#[test]
fn alert_item_404_requires_a_served_collection() {
    for collection in ["alert-rules", "templates"] {
        let base = format!("/api/v1/provisioning/{collection}");
        for code in [404, 401, 403, 500] {
            let error = request_optional_object_with_request(
                |method, path, _, _| {
                    assert_eq!(method, Method::GET);
                    Err(api_response(
                        if path == base { code } else { 404 },
                        path,
                        "",
                    ))
                },
                Method::GET,
                &format!("{base}/missing"),
                None,
            )
            .unwrap_err();
            assert_eq!(error.status_code(), Some(code));
        }
    }
}

#[test]
fn missing_alert_detail_rejects_invalid_or_contradictory_inventory() {
    for response in [
        None,
        Some(serde_json::json!({})),
        Some(serde_json::json!([{}])),
        Some(serde_json::json!([{"uid":"cpu"}])),
    ] {
        let result = request_optional_object_with_request(
            |_, path, _, _| match path {
                "/api/v1/provisioning/alert-rules/cpu" => Err(api_response(404, path, "")),
                "/api/v1/provisioning/alert-rules" => Ok(response.clone()),
                _ => panic!("unexpected request {path}"),
            },
            Method::GET,
            "/api/v1/provisioning/alert-rules/cpu",
            None,
        );
        assert!(result.is_err());
    }
}

#[test]
fn request_optional_object_with_request_treats_http_404_as_missing() {
    let result = request_optional_object_with_request(
        |_method, path, _params, _payload| {
            if path == "/api/v1/provisioning/alert-rules" {
                return Ok(Some(serde_json::json!([])));
            }
            Err(api_response(
                404,
                format!("http://127.0.0.1:3000{path}"),
                "",
            ))
        },
        Method::GET,
        "/api/v1/provisioning/alert-rules/missing-rule",
        None,
    )
    .unwrap();

    assert!(result.is_none());
}
