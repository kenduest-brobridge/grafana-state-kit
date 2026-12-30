use reqwest::Method;
use serde_json::{Map, Value};

use crate::common::Result;
use crate::grafana_api::AccessResourceClient;
use crate::http::JsonHttpClient;
use crate::project_status_live as project_status_live_support;

use super::build_service_account_review_signals;
use super::build_team_review_signals;
use super::build_user_review_signals;
use super::{
    LiveScopeReading, ACCESS_FINDING_KIND_ORGS_COUNT, ACCESS_FINDING_KIND_ORGS_UNREADABLE,
    ACCESS_FINDING_KIND_SERVICE_ACCOUNTS_COUNT, ACCESS_FINDING_KIND_SERVICE_ACCOUNTS_UNREADABLE,
    ACCESS_FINDING_KIND_TEAMS_COUNT, ACCESS_FINDING_KIND_TEAMS_UNREADABLE,
    ACCESS_FINDING_KIND_USERS_COUNT, ACCESS_FINDING_KIND_USERS_UNREADABLE,
    ACCESS_SOURCE_KIND_LIVE_GLOBAL_USERS, ACCESS_SOURCE_KIND_LIVE_ORGS,
    ACCESS_SOURCE_KIND_LIVE_ORG_USERS, ACCESS_SOURCE_KIND_LIVE_SERVICE_ACCOUNTS,
    ACCESS_SOURCE_KIND_LIVE_TEAMS, DEFAULT_PAGE_SIZE,
};

pub(super) fn list_live_service_accounts_with_request<F>(
    mut request_json: F,
) -> Result<Vec<Map<String, Value>>>
where
    F: FnMut(Method, &str, &[(String, String)], Option<&Value>) -> Result<Option<Value>>,
{
    crate::access::service_account::list_all_service_accounts_with_request(&mut request_json)
}

pub(super) fn read_live_users_with_request<F>(request_json: &mut F) -> LiveScopeReading
where
    F: FnMut(Method, &str, &[(String, String)], Option<&Value>) -> Result<Option<Value>>,
{
    read_users(
        super::list_org_users_with_request(&mut *request_json),
        || super::iter_global_users_with_request(request_json, DEFAULT_PAGE_SIZE),
    )
}

pub(super) fn read_live_users(client: &AccessResourceClient<'_>) -> LiveScopeReading {
    read_users(client.list_org_users(), || {
        client.iter_global_users(DEFAULT_PAGE_SIZE)
    })
}

fn http_diagnostic(error: &crate::common::GrafanaCliError) -> Option<String> {
    error
        .status_code()
        .map(|_| project_status_live_support::read_diagnostic(error))
}

fn read_users(
    org_users: Result<Vec<Map<String, Value>>>,
    global_users: impl FnOnce() -> Result<Vec<Map<String, Value>>>,
) -> LiveScopeReading {
    let (users, source) = match org_users {
        Ok(users) => (users, ACCESS_SOURCE_KIND_LIVE_ORG_USERS),
        Err(org_error) if org_error.status_code() == Some(404) => match global_users() {
            Ok(users) => (users, ACCESS_SOURCE_KIND_LIVE_GLOBAL_USERS),
            Err(global_error) => {
                let diagnostic = (org_error.status_code().is_some()
                    || global_error.status_code().is_some())
                .then(|| {
                    format!(
                        "org users: {}, global users: {}",
                        project_status_live_support::read_diagnostic(&org_error),
                        project_status_live_support::read_diagnostic(&global_error),
                    )
                });
                return LiveScopeReading::unreadable(
                    "users",
                    "live.users.count",
                    ACCESS_FINDING_KIND_USERS_UNREADABLE,
                    diagnostic,
                );
            }
        },
        Err(error) => {
            return LiveScopeReading::unreadable(
                "users",
                "live.users.count",
                ACCESS_FINDING_KIND_USERS_UNREADABLE,
                Some(project_status_live_support::read_diagnostic(&error)),
            );
        }
    };
    LiveScopeReading::readable(
        "users",
        source,
        "live.users.count",
        ACCESS_FINDING_KIND_USERS_COUNT,
        users.len(),
        build_user_review_signals(&users),
    )
}

pub(super) fn read_live_teams_with_request<F>(request_json: &mut F) -> LiveScopeReading
where
    F: FnMut(Method, &str, &[(String, String)], Option<&Value>) -> Result<Option<Value>>,
{
    match super::iter_teams_with_request(&mut *request_json, None) {
        Ok(teams) => LiveScopeReading::readable(
            "teams",
            ACCESS_SOURCE_KIND_LIVE_TEAMS,
            "live.teams.count",
            ACCESS_FINDING_KIND_TEAMS_COUNT,
            teams.len(),
            build_team_review_signals(&teams),
        ),
        Err(error) => LiveScopeReading::unreadable(
            "teams",
            "live.teams.count",
            ACCESS_FINDING_KIND_TEAMS_UNREADABLE,
            http_diagnostic(&error),
        ),
    }
}

pub(super) fn read_live_teams(client: &AccessResourceClient<'_>) -> LiveScopeReading {
    match client.iter_teams(None, DEFAULT_PAGE_SIZE) {
        Ok(teams) => LiveScopeReading::readable(
            "teams",
            ACCESS_SOURCE_KIND_LIVE_TEAMS,
            "live.teams.count",
            ACCESS_FINDING_KIND_TEAMS_COUNT,
            teams.len(),
            build_team_review_signals(&teams),
        ),
        Err(error) => LiveScopeReading::unreadable(
            "teams",
            "live.teams.count",
            ACCESS_FINDING_KIND_TEAMS_UNREADABLE,
            http_diagnostic(&error),
        ),
    }
}

pub(super) fn read_live_orgs_with_request<F>(request_json: &mut F) -> LiveScopeReading
where
    F: FnMut(Method, &str, &[(String, String)], Option<&Value>) -> Result<Option<Value>>,
{
    match project_status_live_support::list_visible_orgs_with_request(request_json) {
        Ok(orgs) => {
            let orgs: Vec<Map<String, Value>> = orgs;
            LiveScopeReading::readable(
                "orgs",
                ACCESS_SOURCE_KIND_LIVE_ORGS,
                "live.orgs.count",
                ACCESS_FINDING_KIND_ORGS_COUNT,
                orgs.len(),
                Vec::new(),
            )
        }
        Err(error) => LiveScopeReading::unreadable(
            "orgs",
            "live.orgs.count",
            ACCESS_FINDING_KIND_ORGS_UNREADABLE,
            http_diagnostic(&error),
        ),
    }
}

pub(super) fn read_live_orgs(client: &JsonHttpClient) -> LiveScopeReading {
    match project_status_live_support::list_visible_orgs(client) {
        Ok(orgs) => {
            let orgs: Vec<Map<String, Value>> = orgs;
            LiveScopeReading::readable(
                "orgs",
                ACCESS_SOURCE_KIND_LIVE_ORGS,
                "live.orgs.count",
                ACCESS_FINDING_KIND_ORGS_COUNT,
                orgs.len(),
                Vec::new(),
            )
        }
        Err(error) => LiveScopeReading::unreadable(
            "orgs",
            "live.orgs.count",
            ACCESS_FINDING_KIND_ORGS_UNREADABLE,
            http_diagnostic(&error),
        ),
    }
}

pub(super) fn read_live_service_accounts_with_request<F>(request_json: &mut F) -> LiveScopeReading
where
    F: FnMut(Method, &str, &[(String, String)], Option<&Value>) -> Result<Option<Value>>,
{
    match list_live_service_accounts_with_request(&mut *request_json) {
        Ok(service_accounts) => LiveScopeReading::readable(
            "service accounts",
            ACCESS_SOURCE_KIND_LIVE_SERVICE_ACCOUNTS,
            "live.serviceAccounts.count",
            ACCESS_FINDING_KIND_SERVICE_ACCOUNTS_COUNT,
            service_accounts.len(),
            build_service_account_review_signals(&service_accounts),
        ),
        Err(error) => LiveScopeReading::unreadable(
            "service accounts",
            "live.serviceAccounts.count",
            ACCESS_FINDING_KIND_SERVICE_ACCOUNTS_UNREADABLE,
            http_diagnostic(&error),
        ),
    }
}

pub(super) fn read_live_service_accounts(client: &AccessResourceClient<'_>) -> LiveScopeReading {
    match client.list_service_accounts(DEFAULT_PAGE_SIZE) {
        Ok(service_accounts) => LiveScopeReading::readable(
            "service accounts",
            ACCESS_SOURCE_KIND_LIVE_SERVICE_ACCOUNTS,
            "live.serviceAccounts.count",
            ACCESS_FINDING_KIND_SERVICE_ACCOUNTS_COUNT,
            service_accounts.len(),
            build_service_account_review_signals(&service_accounts),
        ),
        Err(error) => LiveScopeReading::unreadable(
            "service accounts",
            "live.serviceAccounts.count",
            ACCESS_FINDING_KIND_SERVICE_ACCOUNTS_UNREADABLE,
            http_diagnostic(&error),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::read_users;

    #[test]
    fn user_scope_errors_do_not_fallback_to_global_users() {
        for code in [401, 403, 429, 500, 503] {
            let error = crate::common::api_response(code, "/api/org/users", "PRIVATE_DETAIL");
            let reading = read_users(Err(error), || panic!("unexpected global users request"));
            assert!(!reading.is_readable());
            let diagnostic = reading.diagnostic.unwrap();
            assert!(diagnostic.contains(&code.to_string()));
            assert!(!diagnostic.contains("PRIVATE_DETAIL"));
        }
        let reading = read_users(Err(crate::common::message("malformed")), || {
            panic!("unexpected global users request")
        });
        assert!(!reading.is_readable());
    }
}
