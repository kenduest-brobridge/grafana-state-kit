use crate::common::api_response;
use crate::grafana_api::alerting::{request_optional_object, OptionalAlertRead};
use reqwest::Method;

#[test]
fn contact_point_import_preserves_forbidden_without_retry_or_create_fallback() {
    use crate::alert::live::import_resource_document_with_request;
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
    for (base, field, is_rule) in [("alert-rules", "uid", true), ("templates", "name", false)] {
        let path = format!("/api/v1/provisioning/{base}/a%2Fb");
        for body in [
            None,
            Some(json!({})),
            Some(json!({(field): "other"})),
            Some(json!({(field): "a/b"})),
        ] {
            let result = request_optional_object(
                |_, requested, _, _| {
                    assert_eq!(requested, path);
                    Ok(body.clone())
                },
                if is_rule {
                    OptionalAlertRead::Rule("a/b", None)
                } else {
                    OptionalAlertRead::Template("a/b")
                },
            );
            assert_eq!(result.is_ok(), body == Some(json!({(field): "a/b"})));
        }
    }
}

#[test]
fn dot_segments_fail_before_alert_requests() {
    for id in [".", ".."] {
        request_optional_object(
            |_, _, _, _| panic!("dot segment reached HTTP"),
            OptionalAlertRead::Template(id),
        )
        .unwrap_err();
        crate::alert::live::apply_delete_with_request(
            &mut |_, _, _, _| panic!("dot segment reached DELETE"),
            crate::alert::RULE_KIND,
            id,
            false,
        )
        .unwrap_err();
    }
}

#[test]
fn blank_alert_identity_fails_before_network_access() {
    for resource in [
        OptionalAlertRead::Rule(" \t", None),
        OptionalAlertRead::Template("  "),
    ] {
        let result = request_optional_object(
            |_, _, _, _| panic!("blank identity must not reach Grafana"),
            resource,
        );
        assert!(result
            .unwrap_err()
            .to_string()
            .contains("Missing alert resource identity"));
    }
}

#[test]
fn alert_identity_is_encoded_once_and_compared_as_data() {
    let mut paths = Vec::new();
    let error = request_optional_object(
        |method, path, _, body| {
            assert_eq!(method, Method::GET);
            assert!(body.is_none());
            paths.push(path.to_owned());
            if paths.len() == 1 {
                return Err(api_response(404, path, ""));
            }
            Ok(Some(serde_json::json!([{"name":"ops%2F/on call"}])))
        },
        OptionalAlertRead::Template("ops%2F/on call"),
    )
    .unwrap_err();
    assert_eq!(error.status_code(), Some(404));
    assert_eq!(
        paths,
        [
            "/api/v1/provisioning/templates/ops%252F%2Fon%20call",
            "/api/v1/provisioning/templates",
        ]
    );
}

#[test]
fn desired_policy_404_is_not_a_create_but_optional_inventory_can_be_empty() {
    use crate::alert::live::{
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
    for (collection, read, accepts_null) in [
        ("templates", OptionalAlertRead::Template("missing"), true),
        (
            "alert-rules",
            OptionalAlertRead::Rule("missing", None),
            false,
        ),
    ] {
        let base = format!("/api/v1/provisioning/{collection}");
        let result = request_optional_object(
            |_, path, _, _| {
                if path == base {
                    return Ok(Some(serde_json::Value::Null));
                }
                Err(api_response(404, path, ""))
            },
            read,
        );
        assert_eq!(matches!(result, Ok(None)), accepts_null);
    }
}

#[test]
fn alert_item_404_requires_a_served_collection() {
    for code in [404, 401, 403, 500] {
        for (collection, read) in [
            ("alert-rules", OptionalAlertRead::Rule("missing", None)),
            ("templates", OptionalAlertRead::Template("missing")),
        ] {
            let base = format!("/api/v1/provisioning/{collection}");
            let error = request_optional_object(
                |method, path, _, _| {
                    assert_eq!(method, Method::GET);
                    Err(api_response(
                        if path == base { code } else { 404 },
                        path,
                        "",
                    ))
                },
                read,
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
        let result = request_optional_object(
            |_, path, _, _| match path {
                "/api/v1/provisioning/alert-rules/cpu" => Err(api_response(404, path, "")),
                "/api/v1/provisioning/alert-rules" => Ok(response.clone()),
                _ => panic!("unexpected request {path}"),
            },
            OptionalAlertRead::Rule("cpu", None),
        );
        assert!(result.is_err());
    }
}

#[test]
fn request_optional_object_treats_http_404_as_missing() {
    let result = request_optional_object(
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
        OptionalAlertRead::Rule("missing-rule", None),
    )
    .unwrap();

    assert!(result.is_none());
}
