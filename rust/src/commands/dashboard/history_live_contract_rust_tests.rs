use super::*;
use serde_json::json;

#[test]
fn history_rejects_missing_or_malformed_version_lists_and_rows() {
    for response in [
        None,
        Some(json!({})),
        Some(json!({"versions": "bad"})),
        Some(json!({"versions": [], "continueToken": 42})),
        Some(json!([{"version": 3}, null])),
        Some(json!({"versions": [{}]})),
        Some(json!([{"version": "3"}])),
        Some(json!([{"version": -1}])),
    ] {
        let result = list_dashboard_history_versions_with_request(
            |_, _, _, _| Ok(response.clone()),
            "cpu",
            20,
        );
        assert!(result.is_err(), "accepted {response:?}");
    }
}

#[test]
fn history_follows_short_pages_until_the_requested_total() {
    let mut calls = 0;
    let versions = list_dashboard_history_versions_with_request(
        |_, _, params, _| {
            calls += 1;
            match calls {
                1 => Ok(Some(json!({"versions": [{"version": 4}], "continueToken": "a+b"}))),
                2 => {
                    assert!(params.contains(&("continueToken".into(), "a+b".into())));
                    Ok(Some(json!({"versions": [{"version": 3}, {"version": 2}], "continueToken": "next"})))
                }
                _ => panic!("requested more than the limit"),
            }
        },
        "cpu",
        2,
    )
    .unwrap();
    assert_eq!(
        versions.iter().map(|v| v.version).collect::<Vec<_>>(),
        [4, 3]
    );
}

#[test]
fn history_rejects_repeated_continuation_tokens() {
    let mut calls = 0;
    let result = list_dashboard_history_versions_with_request(
        |_, _, _, _| {
            calls += 1;
            assert!(calls <= 2);
            Ok(Some(json!({"versions": [], "continueToken": "same"})))
        },
        "cpu",
        2,
    );
    assert!(result.is_err());
}

#[test]
fn history_accepts_empty_lists_and_both_version_formats() {
    for items in [json!([]), json!([{"version": 2}])] {
        for response in [items.clone(), json!({"versions": items})] {
            let versions = list_dashboard_history_versions_with_request(
                |_, _, _, _| Ok(Some(response.clone())),
                "cpu",
                20,
            )
            .unwrap();
            assert_eq!(versions.len(), items.as_array().unwrap().len());
        }
    }
}
