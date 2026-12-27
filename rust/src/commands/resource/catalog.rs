use clap::ValueEnum;
use serde::Serialize;

use super::cli_defs::ResourceKind;
use crate::common::{message, Result};
use crate::grafana_api::{AppPlatformApiVersion, AppPlatformResource};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ResourceSelector {
    pub(crate) kind: ResourceKind,
    pub(crate) identity: String,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct ResourceKindRecord {
    pub(crate) kind: &'static str,
    pub(crate) singular: &'static str,
    pub(crate) description: &'static str,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct ResourceDescribeRecord {
    pub(crate) kind: &'static str,
    pub(crate) singular: &'static str,
    pub(crate) selector: &'static str,
    pub(crate) list_endpoint: String,
    pub(crate) get_endpoint: String,
    pub(crate) description: &'static str,
}

impl ResourceKind {
    pub(super) fn fixed_api(self) -> Option<AppPlatformResource> {
        use AppPlatformApiVersion::{V1Beta1, V1, V2};
        const NOTIFY: &str = "notifications.alerting.grafana.app";
        const RULES: &str = "rules.alerting.grafana.app";
        let (group, version, plural, kind) = match self {
            Self::Playlists => ("playlist.grafana.app", V1, "playlists", "Playlist"),
            Self::Variables => ("dashboard.grafana.app", V2, "variables", "Variable"),
            Self::Preferences => ("preferences.grafana.app", V1, "preferences", "Preferences"),
            Self::Repositories => (
                "provisioning.grafana.app",
                V1Beta1,
                "repositories",
                "Repository",
            ),
            Self::AppAlertRules => (RULES, V1Beta1, "alertrules", "AlertRule"),
            Self::RecordingRules => (RULES, V1Beta1, "recordingrules", "RecordingRule"),
            Self::RuleSequences => (RULES, V1Beta1, "rulesequences", "RuleSequence"),
            Self::Receivers => (NOTIFY, V1Beta1, "receivers", "Receiver"),
            Self::RoutingTrees => (NOTIFY, V1Beta1, "routingtrees", "RoutingTree"),
            Self::TemplateGroups => (NOTIFY, V1Beta1, "templategroups", "TemplateGroup"),
            Self::TimeIntervals => (NOTIFY, V1Beta1, "timeintervals", "TimeInterval"),
            Self::InhibitionRules => (NOTIFY, V1Beta1, "inhibitionrules", "InhibitionRule"),
            Self::SecureValues => ("secret.grafana.app", V1Beta1, "securevalues", "SecureValue"),
            Self::Dashboards
            | Self::Folders
            | Self::Datasources
            | Self::AlertRules
            | Self::Orgs => return None,
        };
        Some(AppPlatformResource::new(group, version, plural, kind))
    }

    fn endpoints(self) -> (String, String) {
        let (list, get) = match self {
            Self::Dashboards => ("GET /api/search", "GET /api/dashboards/uid/{uid}"),
            Self::Folders => ("GET /api/folders", "GET /api/folders/{uid}"),
            Self::Datasources => ("GET /api/datasources", "GET /api/datasources/uid/{uid}"),
            Self::AlertRules => (
                "GET /api/v1/provisioning/alert-rules",
                "GET /api/v1/provisioning/alert-rules/{uid}",
            ),
            Self::Orgs => ("GET /api/orgs", "GET /api/orgs/{id}"),
            _ => {
                let api = self
                    .fixed_api()
                    .expect("catalog entry has a fixed App Platform API");
                let list = format!("GET {}", api.collection_template());
                let key = if self == Self::Playlists {
                    "{uid}"
                } else {
                    "{name}"
                };
                let get = format!("{list}/{key}");
                return (list, get);
            }
        };
        (list.to_string(), get.to_string())
    }
}

fn supported_kinds() -> impl Iterator<Item = ResourceKind> {
    ResourceKind::value_variants().iter().copied()
}

fn supported_kind_names() -> String {
    supported_kinds()
        .map(|kind| kind.as_str())
        .collect::<Vec<_>>()
        .join(", ")
}

pub(crate) fn supported_kind_records() -> Vec<ResourceKindRecord> {
    supported_kinds()
        .map(|kind| ResourceKindRecord {
            kind: kind.as_str(),
            singular: kind.singular_label(),
            description: kind.description(),
        })
        .collect()
}

pub(crate) fn describe_records(kind: Option<ResourceKind>) -> Vec<ResourceDescribeRecord> {
    supported_kinds()
        .filter(|candidate| kind.is_none_or(|selected| selected == *candidate))
        .map(|kind| {
            let (list_endpoint, get_endpoint) = kind.endpoints();
            ResourceDescribeRecord {
                kind: kind.as_str(),
                singular: kind.singular_label(),
                selector: kind.selector_pattern(),
                list_endpoint,
                get_endpoint,
                description: kind.description(),
            }
        })
        .collect()
}

pub(crate) fn parse_selector(input: &str) -> Result<ResourceSelector> {
    let (kind, identity) = input
        .split_once('/')
        .ok_or_else(|| {
            message(
                "Resource selector must use <kind>/<identity>. Use grafana-util status resource describe to see selector patterns and grafana-util status resource kinds to list supported kinds.",
            )
        })?;
    let kind = kind.trim();
    let identity = identity.trim();
    if kind.is_empty() || identity.is_empty() {
        return Err(message(
            "Resource selector kind and identity cannot be empty.",
        ));
    }
    let kind = ResourceKind::from_str(kind, false).map_err(|_| {
        message(format!(
            "Unsupported resource selector kind '{kind}'. Use grafana-util status resource describe to see selector patterns. Supported kinds: {}.",
            supported_kind_names()
        ))
    })?;
    Ok(ResourceSelector {
        kind,
        identity: identity.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_metadata_catalog_uses_distinct_routes_and_named_selectors() {
        for (kind, api, plural) in [
            (
                "app-alert-rules",
                "rules.alerting.grafana.app/v1beta1",
                "alertrules",
            ),
            (
                "recording-rules",
                "rules.alerting.grafana.app/v1beta1",
                "recordingrules",
            ),
            (
                "rule-sequences",
                "rules.alerting.grafana.app/v1beta1",
                "rulesequences",
            ),
            ("variables", "dashboard.grafana.app/v2", "variables"),
        ] {
            let selector = parse_selector(&format!("{kind}/example")).unwrap();
            let record = &describe_records(Some(selector.kind))[0];
            let path = format!("GET /apis/{api}/namespaces/{{namespace}}/{plural}");
            assert_eq!(record.list_endpoint, path);
            assert_eq!(record.get_endpoint, format!("{path}/{{name}}"));
            assert_eq!(record.selector, format!("{kind}/<name>"));
        }
    }

    #[test]
    fn parse_selector_requires_kind_and_identity() {
        let error = parse_selector("dashboards").unwrap_err().to_string();
        assert!(error.contains("<kind>/<identity>"));
        assert!(error.contains("resource describe"));
        assert!(error.contains("resource kinds"));
    }

    #[test]
    fn parse_selector_trims_whitespace() {
        let selector = parse_selector(" dashboards / cpu-main ").unwrap();
        assert_eq!(selector.kind, ResourceKind::Dashboards);
        assert_eq!(selector.identity, "cpu-main");
    }

    #[test]
    fn parse_selector_accepts_supported_kinds() {
        let selector = parse_selector("datasources/prom-main").unwrap();
        assert_eq!(selector.kind, ResourceKind::Datasources);
        assert_eq!(selector.identity, "prom-main");
    }

    #[test]
    fn playlist_selector_and_description_use_stable_uid_resource_api() {
        let selector = parse_selector("playlists/ops-rotation").unwrap();
        assert_eq!(selector.kind, ResourceKind::Playlists);
        assert_eq!(selector.identity, "ops-rotation");
        let records = describe_records(Some(selector.kind));
        assert_eq!(records[0].selector, "playlists/<uid>");
        assert!(records[0].get_endpoint.contains("playlist.grafana.app/v1"));
        assert_eq!(supported_kind_records().len(), 18);
    }

    #[test]
    fn parse_selector_rejects_unsupported_kind_with_help() {
        let error = parse_selector("widgets/demo").unwrap_err().to_string();
        assert!(error.contains("Unsupported resource selector kind 'widgets'."));
        assert!(error.contains("resource describe"));
        assert!(error.contains("dashboards, folders, datasources, alert-rules, orgs"));
        assert!(error.contains("receivers, routing-trees"));
    }

    #[test]
    fn describe_records_include_selector_and_endpoints() {
        let records = describe_records(Some(ResourceKind::Dashboards));
        assert_eq!(records.len(), 1);
        let record = &records[0];
        assert_eq!(record.kind, "dashboards");
        assert_eq!(record.selector, "dashboards/<uid>");
        assert_eq!(record.list_endpoint, "GET /api/search");
        assert_eq!(record.get_endpoint, "GET /api/dashboards/uid/{uid}");
    }

    #[test]
    fn parse_selector_accepts_grafana_13_preview_kinds() {
        let receiver = parse_selector("receivers/oncall").unwrap();
        assert_eq!(receiver.kind, ResourceKind::Receivers);
        let secret = parse_selector("secure-values/pagerduty-token").unwrap();
        assert_eq!(secret.kind, ResourceKind::SecureValues);
    }
}
