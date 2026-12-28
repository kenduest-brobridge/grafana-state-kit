//! Import orchestration for Dashboard resources, including input normalization and apply contract handling.

use reqwest::Method;
use serde_json::Value;

use crate::common::Result;
#[cfg(feature = "tui")]
use crate::dashboard::import_interactive;
use crate::dashboard::{build_http_client_for_org, DiffArgs, ImportArgs};
use crate::http::{JsonHttpClient, JsonHttpClientConfig};

use super::compare::diff_dashboards_with_request;
use super::dry_run::{
    collect_import_dry_run_report_with_client, collect_import_dry_run_report_with_request,
};
use super::lookup::ImportLookupCache;

#[path = "apply_backend.rs"]
mod apply_backend;
#[path = "apply_live.rs"]
mod apply_live;
#[path = "apply_prepare.rs"]
mod apply_prepare;
#[path = "apply_render.rs"]
mod apply_render;
#[path = "datasource_mapping.rs"]
pub(super) mod datasource_mapping;
#[cfg(test)]
#[path = "datasource_mapping_tests.rs"]
mod datasource_mapping_tests;

use apply_backend::{ClientImportBackend, LiveImportBackend, RequestImportBackend};
use apply_live::run_live_import;
use apply_prepare::{
    prepare_import_run, validate_import_args, validate_import_common_args, PreparedImportRun,
};
#[cfg(test)]
pub(crate) use apply_prepare::{validate_import_output_columns, validate_resource_v2_import_args};
use apply_render::render_dry_run_report;

/// Purpose: implementation note.
pub fn diff_dashboards_with_client(client: &JsonHttpClient, args: &DiffArgs) -> Result<usize> {
    diff_dashboards_with_request(
        |method, path, params, payload| client.request_json(method, path, params, payload),
        args,
    )
}

/// Purpose: implementation note.
pub(crate) fn import_dashboards_with_request<F>(
    mut request_json: F,
    args: &ImportArgs,
) -> Result<usize>
where
    F: FnMut(Method, &str, &[(String, String)], Option<&Value>) -> Result<Option<Value>>,
{
    let original = args;
    let requested_org_id = args.org_id;
    validate_import_common_args(args)?;
    super::backup::check_destination(args)?;
    let single = super::single_file::prepare(args)?;
    let source = single.as_ref().map(|_| args.input_dir.as_path());
    let args = single.as_ref().map_or(args, |(_, scoped)| scoped);
    let mut resolved = super::auto::resolve_auto_import_with_request(&mut request_json, args)?;
    eprintln!(
        "{}",
        super::auto::selection_stderr_line(&resolved, "import", false)
    );
    let args = &resolved.args;
    validate_import_args(args)?;
    if args.input_format == crate::dashboard::DashboardImportInputFormat::ResourceV2 {
        return super::resource_v2::run_dashboard_v2_import_with_request_preflight(
            &mut request_json,
            args,
            resolved.resource_v2_preflight_complete,
            source,
            original,
        );
    }
    let args = &mut resolved.args;
    if super::fingerprint::supported(args)
        && (args.dry_run || args.if_match.is_some())
        && args.org_id.is_none()
    {
        let org = crate::dashboard::list::fetch_current_org_with_request(&mut request_json)?;
        args.org_id = Some(crate::dashboard::list::org_id_value(&org)?);
    }
    if args.dry_run {
        let (report, token) = super::dry_run::preview_with_request(&mut request_json, args)?;
        return render_dry_run_report(report, args, source, original, token);
    }

    let mut lookup_cache = ImportLookupCache::default();
    let prepared = prepare_request_import_run(&mut request_json, args, &mut lookup_cache)?;
    if prepared.dashboard_files.is_empty() && args.if_match.is_none() {
        return Ok(0);
    }
    let mut backend = RequestImportBackend::new(&mut request_json);
    validate_live_import_backend(&mut backend, args, &prepared, &mut lookup_cache)?;
    run_live_import(
        &mut backend,
        args,
        &prepared,
        &mut lookup_cache,
        requested_org_id,
    )
}

fn prepare_request_import_run<F>(
    request_json: &mut F,
    args: &ImportArgs,
    lookup_cache: &mut ImportLookupCache,
) -> Result<PreparedImportRun>
where
    F: FnMut(Method, &str, &[(String, String)], Option<&Value>) -> Result<Option<Value>>,
{
    prepare_import_run(
        &mut |resolved_import, dashboard_files| {
            #[cfg(feature = "tui")]
            {
                super::selected_dashboard_files(
                    request_json,
                    lookup_cache,
                    args,
                    resolved_import,
                    resolved_import.dashboard_dir(),
                    dashboard_files,
                )
            }
            #[cfg(not(feature = "tui"))]
            {
                let _ = request_json;
                let _ = lookup_cache;
                super::selected_dashboard_files(
                    args,
                    resolved_import,
                    resolved_import.dashboard_dir(),
                    dashboard_files,
                )
            }
        },
        args,
    )
}

fn validate_live_import_backend<B: LiveImportBackend>(
    backend: &mut B,
    args: &ImportArgs,
    prepared: &PreparedImportRun,
    lookup_cache: &mut ImportLookupCache,
) -> Result<()> {
    backend.validate_export_org(
        lookup_cache,
        args,
        prepared.resolved_import.metadata_dir(),
        prepared.metadata.as_ref(),
    )?;
    backend.validate_dependencies(
        prepared.resolved_import.dashboard_dir(),
        &prepared.mapped,
        args.strict_schema,
        args.target_schema_version,
    )
}

/// Purpose: implementation note.
pub fn import_dashboards_with_client(client: &JsonHttpClient, args: &ImportArgs) -> Result<usize> {
    let original = args;
    let requested_org_id = args.org_id;
    validate_import_common_args(args)?;
    super::backup::check_destination(args)?;
    let single = super::single_file::prepare(args)?;
    let source = single.as_ref().map(|_| args.input_dir.as_path());
    let args = single.as_ref().map_or(args, |(_, scoped)| scoped);
    let mut resolved = super::auto::resolve_auto_import_with_request(
        &mut |method, path, params, payload| client.request_json(method, path, params, payload),
        args,
    )?;
    eprintln!(
        "{}",
        super::auto::selection_stderr_line(&resolved, "import", false)
    );
    let args = &resolved.args;
    validate_import_args(args)?;
    if args.input_format == crate::dashboard::DashboardImportInputFormat::ResourceV2 {
        return super::resource_v2::run_dashboard_v2_import_with_request_preflight(
            &mut |method, path, params, payload| client.request_json(method, path, params, payload),
            args,
            resolved.resource_v2_preflight_complete,
            source,
            original,
        );
    }
    let args = &mut resolved.args;
    if super::fingerprint::supported(args)
        && (args.dry_run || args.if_match.is_some())
        && args.org_id.is_none()
    {
        let org = crate::grafana_api::DashboardResourceClient::new(client).fetch_current_org()?;
        args.org_id = Some(crate::dashboard::list::org_id_value(&org)?);
    }
    if args.dry_run {
        let (report, token) = collect_import_dry_run_report_with_client(client, args)?;
        return render_dry_run_report(report, args, source, original, token);
    }
    let mut backend = ClientImportBackend::new(client);
    let mut lookup_cache = ImportLookupCache::default();
    let prepared = prepare_client_import_run(&mut backend, args, &mut lookup_cache)?;
    if prepared.dashboard_files.is_empty() && args.if_match.is_none() {
        return Ok(0);
    }
    validate_live_import_backend(&mut backend, args, &prepared, &mut lookup_cache)?;
    run_live_import(
        &mut backend,
        args,
        &prepared,
        &mut lookup_cache,
        requested_org_id,
    )
}

fn prepare_client_import_run(
    backend: &mut ClientImportBackend<'_>,
    args: &ImportArgs,
    lookup_cache: &mut ImportLookupCache,
) -> Result<PreparedImportRun> {
    prepare_import_run(
        &mut |resolved_import, _dashboard_files| {
            #[cfg(feature = "tui")]
            {
                import_interactive::select_import_dashboard_files_with_client(
                    &backend.dashboard,
                    lookup_cache,
                    args,
                    resolved_import,
                    _dashboard_files.as_slice(),
                )
            }
            #[cfg(not(feature = "tui"))]
            {
                let _ = backend;
                let _ = lookup_cache;
                let _ = _dashboard_files;
                let _ = resolved_import;
                if args.interactive {
                    return super::super::tui_not_built("import --interactive");
                }
                Ok(None)
            }
        },
        args,
    )
}

fn verify_org(client: &JsonHttpClient, expected: i64) -> Result<()> {
    let org = crate::grafana_api::DashboardResourceClient::new(client).fetch_current_org()?;
    let actual = crate::dashboard::list::org_id_value(&org)?;
    if actual != expected {
        return Err(crate::common::message(format!(
            "Grafana did not select the requested organization {expected}. Current organization is {actual}."
        )));
    }
    Ok(())
}

pub(super) fn review_org(id: i64, args: &ImportArgs) -> Result<(String, Vec<Value>)> {
    let client = build_http_client_for_org(&args.common, id)?;
    verify_org(&client, id)?;
    let mut backend = ClientImportBackend::new(&client);
    let mut cache = ImportLookupCache::default();
    let prepared = prepare_client_import_run(&mut backend, args, &mut cache)?;
    validate_live_import_backend(&mut backend, args, &prepared, &mut cache)?;
    let indexed = super::lookup::indexed_folders(
        args,
        prepared.resolved_import.metadata_dir(),
        &prepared.folders_by_uid,
    )?;
    let mut preview = args.clone();
    preview.dry_run = true;
    let (review, documents) =
        apply_live::review_targets(&mut backend, &preview, &prepared, &mut cache, &indexed)?;
    Ok((
        review
            .token()
            .ok_or_else(|| crate::common::message("Missing organization review fingerprint."))?,
        documents,
    ))
}

pub(crate) fn import_dashboards_with_org_clients(args: &ImportArgs) -> Result<usize> {
    datasource_mapping::validate_options(args)?;
    let context = super::build_import_auth_context(args)?;
    let client = JsonHttpClient::new(JsonHttpClientConfig {
        base_url: context.url.clone(),
        headers: context.headers.clone(),
        timeout_secs: context.timeout,
        verify_ssl: context.verify_ssl,
    })?;
    let mut scoped = args.clone();
    scoped.common.url = context.url;
    scoped.common.verify_ssl = context.verify_ssl;
    let args = &scoped;
    if !args.use_export_org {
        if let Some(id) = args.org_id {
            verify_org(&client, id)?;
        }
        return import_dashboards_with_request(
            |method, path, params, payload| client.request_json(method, path, params, payload),
            args,
        );
    }
    validate_import_common_args(args)?;
    super::backup::check_destination(args)?;
    if args.input_dir.is_file() {
        return Err(crate::common::message(
            "A single dashboard file cannot be used with --use-export-org.",
        ));
    }
    let resolved = super::auto::resolve_auto_import_with_request(
        &mut |method, path, params, payload| client.request_json(method, path, params, payload),
        args,
    )?;
    eprintln!(
        "{}",
        super::auto::selection_stderr_line(&resolved, "import", false)
    );
    let args = &resolved.args;
    validate_import_args(args)?;
    super::routed::import_dashboards_by_export_org_with_request(
        |method, path, params, payload| client.request_json(method, path, params, payload),
        |target_org_id, scoped_args| {
            let scoped_client = build_http_client_for_org(&args.common, target_org_id)?;
            verify_org(&scoped_client, target_org_id)?;
            import_dashboards_with_client(&scoped_client, scoped_args)
        },
        |target_org_id, scoped_args| {
            let scoped_client = build_http_client_for_org(&args.common, target_org_id)?;
            verify_org(&scoped_client, target_org_id)?;
            collect_import_dry_run_report_with_request(
                |method, path, params, payload| {
                    scoped_client.request_json(method, path, params, payload)
                },
                scoped_args,
            )
        },
        args,
    )
}
