use super::super::resource_v2_render::{
    render_resource_v2_dry_run_json, render_resource_v2_dry_run_table,
    render_resource_v2_dry_run_text, ResourceV2DryRunRow,
};
use super::{resource_ownership, ImportArgs, PlannedResource, API_VERSION};
use crate::common::Result;
use crate::dashboard::cli_defs::DryRunOutputFormat;
use serde_json::Value;

fn row(namespace: &str, item: &PlannedResource) -> ResourceV2DryRunRow {
    let mut row = ResourceV2DryRunRow::new(
        API_VERSION,
        namespace,
        &item.resource.name,
        item.resource.path.display().to_string(),
        item.action,
    );
    row.folder = item
        .desired
        .pointer("/metadata/annotations/grafana.app~1folder")
        .and_then(Value::as_str)
        .map(str::to_string);
    row.ownership = resource_ownership(item.live.as_ref());
    row.blocker = item.blocker.clone();
    row.changed_fields = item.changed_fields.clone();
    row
}

#[cfg(feature = "tui")]
pub(super) fn select(
    args: &ImportArgs,
    namespace: &str,
    planned: &mut Vec<PlannedResource>,
) -> Result<bool> {
    use super::Action;
    use crate::dashboard::import_interactive_resource_v2::{
        run_resource_v2_interactive_review, ResourceV2Ownership, ResourceV2ReviewAction,
        ResourceV2ReviewRow,
    };
    use std::collections::BTreeSet;
    let review_rows = planned
        .iter()
        .map(|item| {
            let row = row(namespace, item);
            ResourceV2ReviewRow {
                source_path: item.resource.path.clone(),
                namespace: row.namespace,
                api_version: row.api_version,
                name: row.name,
                folder: row.folder,
                ownership: match row.ownership.as_deref() {
                    Some("api-managed") => ResourceV2Ownership::ApiManaged,
                    Some("file-provisioned") => ResourceV2Ownership::FileProvisioned,
                    Some("Git Sync-managed" | "git-sync-managed") => {
                        ResourceV2Ownership::GitSyncManaged
                    }
                    Some("managed-unknown") => ResourceV2Ownership::ManagedUnknown,
                    Some(value) => ResourceV2Ownership::Unknown(value.to_string()),
                    None => ResourceV2Ownership::ApiManaged,
                },
                action: match row.action {
                    Action::Create => ResourceV2ReviewAction::Create,
                    Action::Update => ResourceV2ReviewAction::Update,
                    Action::NoChange => ResourceV2ReviewAction::NoChange,
                    Action::Skip => ResourceV2ReviewAction::Skip,
                    Action::Blocked => ResourceV2ReviewAction::Blocked,
                },
                blocker: row.blocker,
                changed_fields: row.changed_fields,
            }
        })
        .collect();
    let Some(selected) =
        run_resource_v2_interactive_review(review_rows, args.is_preview(), &args.map_datasource)?
    else {
        return Ok(false);
    };
    let selected = selected.into_iter().collect::<BTreeSet<_>>();
    planned.retain(|item| selected.contains(&item.resource.path));
    Ok(true)
}

#[cfg(not(feature = "tui"))]
pub(super) fn select(_: &ImportArgs, _: &str, _: &mut Vec<PlannedResource>) -> Result<bool> {
    crate::dashboard::tui_not_built("import --interactive")
}

pub(super) fn render_warning(warning: &str) {
    eprintln!("Warning: {warning}");
}

pub(super) fn render(
    args: &ImportArgs,
    namespace: &str,
    planned: &[PlannedResource],
    token: Option<&str>,
) -> Result<()> {
    let rows = planned
        .iter()
        .map(|item| row(namespace, item))
        .collect::<Vec<_>>();
    if args.json || matches!(args.output_format, Some(DryRunOutputFormat::Json)) {
        print!("{}", render_resource_v2_dry_run_json(&rows, token)?);
    } else if args.table || matches!(args.output_format, Some(DryRunOutputFormat::Table)) {
        for line in render_resource_v2_dry_run_table(
            &rows,
            !args.no_header,
            (!args.output_columns.is_empty()).then_some(args.output_columns.as_slice()),
        ) {
            println!("{line}");
        }
    } else {
        let text = render_resource_v2_dry_run_text(&rows);
        if !text.is_empty() {
            println!("{text}");
        }
    }
    Ok(())
}
