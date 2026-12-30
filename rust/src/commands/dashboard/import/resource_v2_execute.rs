use super::super::apply::{ImportContext, LiveImport};
use super::super::resource_v2_apply::{
    execute_resource_v2_apply, ResourceV2ApplyAction, ResourceV2ApplyOperation,
};
use super::super::resource_v2_render::redact_resource_v2_text;
use super::super::{backup, begin_creation, overwrite_warning, record_creation, render, replay};
use super::{read_v2_target, recheck_v2_target, Action, ImportPolicy, PlannedResource};
use crate::common::{api_response, message, GrafanaCliError, Result};
use crate::grafana_api::{
    dashboard_resource_item_path, validate_dashboard_resource_v2_response,
    DashboardResourceApiVersion,
};
use reqwest::Method;
use serde_json::Value;

#[derive(Debug)]
struct ResourceV2Write {
    method: Method,
    path: String,
    payload: Value,
}

enum WriteFailure {
    Intent(GrafanaCliError),
    Remote(GrafanaCliError),
    Receipt(GrafanaCliError),
}

impl WriteFailure {
    fn into_parts(self) -> (&'static str, GrafanaCliError) {
        match self {
            Self::Intent(error) => ("not-sent", error),
            Self::Receipt(error) => ("created-receipt-failed", error),
            Self::Remote(error) => match error.status_code() {
                Some(400..=407 | 409..=499) => ("failed", error),
                _ => ("unconfirmed", error),
            },
        }
    }
}

#[test]
fn journal_failures_preserve_the_known_write_outcome() {
    let failure = || message("disk full");
    assert_eq!(WriteFailure::Intent(failure()).into_parts().0, "not-sent");
    assert_eq!(
        WriteFailure::Receipt(failure()).into_parts().0,
        "created-receipt-failed"
    );
    assert_eq!(
        WriteFailure::Remote(failure()).into_parts().0,
        "unconfirmed"
    );
}

fn redact_resource_v2_apply_error(error: GrafanaCliError) -> GrafanaCliError {
    let rendered = redact_resource_v2_text(&error.to_string());
    match error.status_code() {
        Some(status_code) => api_response(status_code, "resource-v2 apply", rendered),
        None => message(rendered),
    }
}

fn prepare<F>(
    request: &mut F,
    context: ImportContext<'_>,
    namespace: &str,
    planned: &mut [PlannedResource],
) -> Result<()>
where
    F: FnMut(Method, &str, &[(String, String)], Option<&Value>) -> Result<Option<Value>>,
{
    let args = context.args;
    if let Some(item) = planned.iter().find(|item| item.action == Action::Blocked) {
        return Err(message(format!(
            "Refusing resource-v2 import for {}: {}",
            item.resource.name,
            item.blocker.as_deref().unwrap_or("blocked")
        )));
    }
    backup::save(
        args,
        planned
            .iter()
            .filter(|item| item.action == Action::Update)
            .filter_map(|item| item.live.as_ref()),
        None,
    )?;
    let reviewed = args.interactive || args.if_match.is_some() || args.backup_dir.is_some();
    for item in planned.iter() {
        if item.action == Action::Update || (reviewed && item.action == Action::Create) {
            recheck_v2_target(request, namespace, &item.resource.name, item.live.as_ref())?;
        }
    }
    if context.policy == ImportPolicy::MissingOnly {
        for item in planned.iter_mut() {
            if item.action == Action::Create
                && read_v2_target(request, namespace, &item.resource.name)?.is_some()
            {
                item.action = Action::Skip;
            }
        }
        let skipped = planned
            .iter()
            .filter(|item| item.action == Action::Skip)
            .count();
        super::super::apply::output::skipped_existing_count(skipped);
    }
    Ok(())
}

pub(super) fn apply<F>(
    request: &mut F,
    live: LiveImport<'_>,
    namespace: &str,
    collection: String,
    mut planned: Vec<PlannedResource>,
) -> Result<usize>
where
    F: FnMut(Method, &str, &[(String, String)], Option<&Value>) -> Result<Option<Value>>,
{
    let context = live.context();
    let ImportContext {
        args,
        original,
        source,
        ..
    } = context;
    prepare(request, context, namespace, &mut planned)?;
    let mut counts = render::ImportCounts::default();
    let mut operations = Vec::new();
    for item in planned {
        counts.record(item.action.as_str());
        let (action, method, path) = match item.action {
            Action::Create => (
                ResourceV2ApplyAction::Create,
                Method::POST,
                collection.clone(),
            ),
            Action::Update => (
                ResourceV2ApplyAction::Update,
                Method::PUT,
                dashboard_resource_item_path(
                    DashboardResourceApiVersion::V2,
                    namespace,
                    &item.resource.name,
                )?,
            ),
            Action::NoChange | Action::Skip => continue,
            Action::Blocked => return Err(message("Cannot apply a blocked dashboard resource.")),
        };
        operations.push(ResourceV2ApplyOperation {
            identity: item.resource.name,
            action,
            payload: ResourceV2Write {
                method,
                path,
                payload: item.desired,
            },
        });
    }
    let mut warning = overwrite_warning::OverwriteWarning::new(original);
    crate::common::report_import_target(
        "Dashboard",
        &args.common.url,
        &format!("namespace:{}", render::display_namespace(namespace)),
        &counts.summary(),
    );
    let report = execute_resource_v2_apply(operations, |operation| {
        if operation.action == ResourceV2ApplyAction::Update {
            warning.warn_once();
        }
        let write = &operation.payload;
        let org = render::display_namespace(namespace);
        if operation.action == ResourceV2ApplyAction::Create {
            begin_creation("dashboard", org, &operation.identity).map_err(WriteFailure::Intent)?;
        }
        let response = request(
            write.method.clone(),
            &write.path,
            &[],
            Some(&write.payload),
        )
        .map_err(WriteFailure::Remote)?;
        validate_dashboard_resource_v2_response(response, namespace, &operation.identity)
            .map_err(WriteFailure::Remote)?;
        if operation.action == ResourceV2ApplyAction::Create {
            record_creation("dashboard", org, &operation.identity, None)
                .map_err(WriteFailure::Receipt)?;
        }
        Ok::<(), WriteFailure>(())
    })
    .map_err(|failure| {
        replay::suggest_after_stop(original, args, source);
        let (label, error) = failure.write_error.into_parts();
        let display_name = |name: &str| redact_resource_v2_text(name).escape_debug().to_string();
        let completed = failure
            .completed
            .iter()
            .map(|item| display_name(&item.identity))
            .collect::<Vec<_>>()
            .join(", ");
        let not_attempted = failure
            .not_attempted
            .iter()
            .map(|item| display_name(&item.identity))
            .collect::<Vec<_>>()
            .join(", ");
        redact_resource_v2_apply_error(error).with_context(format!(
            "Resource-v2 partial apply: completed=[{completed}]; {label}={}; not-attempted=[{not_attempted}]; no rollback was attempted",
            display_name(&failure.failed.identity)
        ))
    })?;
    Ok(report.completed.len())
}
