use crate::common::{message, Result};
use serde_json::{Map, Value};

const MASK: &str = "[REDACTED]";

pub(crate) fn recheck_contact(
    uid: &str,
    expected: &Map<String, Value>,
    current: &[Map<String, Value>],
) -> Result<()> {
    let mut matches = current
        .iter()
        .filter(|item| item.get("uid").and_then(Value::as_str) == Some(uid));
    if matches.next() != Some(expected) || matches.next().is_some() {
        return Err(message(format!(
            "Contact point UID {} changed or is no longer unique since preflight. Stopped before updating it. Compare the target and preview again.",
            safe_contact_uid(uid)
        )));
    }
    Ok(())
}

pub(super) fn safe_contact_uid(uid: &str) -> &str {
    if (1..=128).contains(&uid.len())
        && uid
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_' | b'.'))
    {
        uid
    } else {
        "<unavailable>"
    }
}

fn contains_mask(value: &Value) -> bool {
    match value {
        Value::String(text) => text.trim() == MASK,
        Value::Object(fields) => fields.values().any(contains_mask),
        Value::Array(items) => items.iter().any(contains_mask),
        _ => false,
    }
}

// Classic provisioning PUT resolves this marker against the current integration.
// POST has no prior secret and can silently store the marker itself.
pub(crate) fn validate_contact_write(
    desired: &Map<String, Value>,
    live: Option<&Map<String, Value>>,
) -> Result<()> {
    fn settings(body: &Map<String, Value>) -> Option<&Map<String, Value>> {
        body.get("settings").and_then(Value::as_object)
    }
    let uid = safe_contact_uid(
        desired
            .get("uid")
            .and_then(Value::as_str)
            .unwrap_or_default(),
    );
    let reject = |reason: &str| message(format!("Contact point UID {uid}. {reason}"));
    let next = settings(desired)
        .ok_or_else(|| reject("Invalid contact point settings. Supply a settings object."))?;
    let old = live
        .map(|body| {
            settings(body).ok_or_else(|| {
                reject("Cannot verify live contact point secrets. Check target settings before retrying.")
            })
        })
        .transpose()?;
    for (key, value) in next {
        if contains_mask(value)
            && (value != MASK || old.and_then(|fields| fields.get(key)) != Some(value))
        {
            return Err(reject(
                "Missing contact point secret. No matching target secret can be reused. Replace [REDACTED] with a real value in a private input copy.",
            ));
        }
    }
    if let (Some(live), Some(old)) = (live, old) {
        for (key, value) in old {
            if !contains_mask(value) {
                continue;
            }
            if value != MASK {
                return Err(reject(
                    "Cannot verify a nested or malformed contact point secret marker. Manage this contact point separately.",
                ));
            }
            if live.get("type") != desired.get("type") {
                return Err(reject(
                    "Refusing to discard a contact point secret. Restore the target integration type to retain the secret, or manage the type change separately.",
                ));
            }
            if next
                .get(key)
                .and_then(Value::as_str)
                .is_none_or(|v| v.trim().is_empty())
            {
                return Err(reject(
                    "Refusing to discard a contact point secret. Keep the matching [REDACTED] field to retain the target secret, or provide a new value in a private input copy.",
                ));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn contact_secret_errors_identify_only_the_safe_uid_and_recovery_action() {
        let mut point = json!({
            "uid": "ops_1.eu-west",
            "name": "private-name",
            "type": "slack",
            "settings": {"private-key": MASK, "url": "https://private.example"}
        });
        let missing = validate_contact_write(point.as_object().unwrap(), None)
            .unwrap_err()
            .to_string();
        assert!(missing.contains("UID ops_1.eu-west"));
        assert!(missing.contains("Replace [REDACTED]"));
        assert!(!missing.contains("private-"));
        assert!(!missing.contains("private.example"));

        let live = point.clone();
        point["settings"] = json!({});
        let omitted = validate_contact_write(point.as_object().unwrap(), live.as_object())
            .unwrap_err()
            .to_string();
        assert!(omitted.contains("UID ops_1.eu-west"));
        assert!(omitted.contains("retain the target secret"));
        assert!(!omitted.contains("private-"));

        for uid in [
            "",
            "bad\nUID",
            "\u{1b}[31m",
            "https://private.example",
            "警報",
        ] {
            point["uid"] = json!(uid);
            let error = validate_contact_write(point.as_object().unwrap(), live.as_object())
                .unwrap_err()
                .to_string();
            assert_eq!(error, omitted.replace("ops_1.eu-west", "<unavailable>"));
        }
        assert_eq!(safe_contact_uid(&"a".repeat(129)), "<unavailable>");
    }

    #[test]
    fn contact_secret_requires_a_matching_live_field_or_an_explicit_value() {
        let point = |kind: &str, settings: Value| {
            json!({"type":kind,"settings":settings})
                .as_object()
                .unwrap()
                .clone()
        };
        let old = point("webhook", json!({"password":MASK}));
        let explicit = point("webhook", json!({"password":"synthetic"}));
        assert!(validate_contact_write(&old, None).is_err());
        assert!(validate_contact_write(&old, Some(&old)).is_ok());
        assert!(validate_contact_write(&explicit, Some(&old)).is_ok());
        assert!(validate_contact_write(&explicit, None).is_ok());
        assert!(validate_contact_write(&old, Some(&explicit)).is_err());
        for unsupported in [
            point("webhook", json!({"password":" [REDACTED] "})),
            point("webhook", json!({"headers":[{"value":MASK}]})),
        ] {
            assert!(validate_contact_write(&unsupported, None).is_err());
            assert!(validate_contact_write(&explicit, Some(&unsupported)).is_err());
        }
        for changed in [
            point("slack", json!({"password":MASK})),
            point("webhook", json!({"url":MASK})),
            point("webhook", json!({"password":null})),
            point("webhook", json!({"password":" "})),
            point("webhook", json!({"password":false})),
            point("webhook", json!({})),
        ] {
            assert!(validate_contact_write(&changed, Some(&old)).is_err());
        }
    }
}
