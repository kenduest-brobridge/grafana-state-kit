//! Import orchestration for Dashboard resources, including input normalization and apply contract handling.

use reqwest::Method;
use serde_json::Value;

use crate::common::Result;
#[cfg(feature = "tui")]
use crate::dashboard::import_interactive;
use crate::dashboard::{build_http_client_for_org, DiffArgs, ImportArgs};
use crate::http::{JsonHttpClient, JsonHttpClientConfig};

use super::compare::diff_dashboards_with_request;
use super::lookup::ImportLookupCache;
use super::overwrite_warning::OverwriteWarning;

#[path = "apply_backend.rs"]
mod apply_backend;
#[path = "apply_live.rs"]
mod apply_live;
#[path = "apply_prepare.rs"]
mod apply_prepare;
#[path = "apply_render.rs"]
pub(super) mod apply_render;
#[path = "datasource_mapping.rs"]
pub(super) mod datasource_mapping;
#[cfg(test)]
#[path = "datasource_mapping_tests.rs"]
mod datasource_mapping_tests;
#[path = "apply_live_render.rs"]
pub(super) mod output;

use apply_backend::{ClientImportBackend, LiveImportBackend, RequestImportBackend};
use apply_live::run_live_import;
pub(in crate::dashboard) use apply_prepare::validate_import_common_args;
use apply_prepare::{prepare_import_run, validate_import_args, PreparedImportRun};
#[cfg(test)]
pub(crate) use apply_prepare::{validate_import_output_columns, validate_resource_v2_import_args};
use apply_render::render_dry_run_report;

// Borrow the selected lane while its temporary single-file directory is alive.
// Replay uses the caller's input, never the staging path or resolved credentials.
#[derive(Clone, Copy)]
pub(super) struct ImportContext<'a> {
    pub(super) args: &'a ImportArgs,
    pub(super) original: &'a ImportArgs,
    pub(super) source: Option<&'a std::path::Path>,
    pub(super) policy: crate::dashboard::ImportPolicy,
    mode: crate::common::ImportMode,
}

impl<'a> ImportContext<'a> {
    pub(super) fn validated(
        args: &'a ImportArgs,
        original: &'a ImportArgs,
        source: Option<&'a std::path::Path>,
    ) -> Result<Self> {
        validate_import_args(args)?;
        Ok(Self::from_validated(args, original, source))
    }

    // The only post-validation change is binding the current org for Classic fingerprints.
    fn from_validated(
        args: &'a ImportArgs,
        original: &'a ImportArgs,
        source: Option<&'a std::path::Path>,
    ) -> Self {
        Self {
            args,
            original,
            source,
            policy: args.policy(),
            mode: args.execution_mode(),
        }
    }

    pub(super) fn is_preview(self) -> bool {
        self.mode == crate::common::ImportMode::Preview
    }

    fn display_path(self, resolved: &'a std::path::Path) -> &'a std::path::Path {
        self.source.unwrap_or(resolved)
    }

    pub(super) fn into_live(self) -> Result<LiveImport<'a>> {
        if self.is_preview() {
            return Err(crate::common::message(
                "Cannot write dashboards during preview.",
            ));
        }
        Ok(LiveImport(self))
    }
}

pub(super) struct LiveImport<'a>(ImportContext<'a>);

impl<'a> LiveImport<'a> {
    pub(super) fn context(&self) -> ImportContext<'a> {
        self.0
    }
}

#[test]
fn single_file_output_preserves_the_input_path() {
    let original = crate::dashboard::dashboard_rust_tests::make_import_args("selected.json".into());
    let mut staged = original.clone();
    staged.input_dir = "staged".into();
    let context = ImportContext::validated(&staged, &original, Some(&original.input_dir)).unwrap();
    assert_eq!(context.display_path(&staged.input_dir), original.input_dir);
    assert_eq!(
        context.display_path(std::path::Path::new("staged/item.json")),
        original.input_dir
    );
    let directory = ImportContext::validated(&staged, &staged, None).unwrap();
    assert_eq!(directory.display_path(&staged.input_dir), staged.input_dir);
}

#[test]
fn unnormalized_import_requires_write_intent() {
    use crate::dashboard::{normalize_dashboard_cli_args, DashboardCliArgs, DashboardCommand};
    use clap::Parser;

    for (flags, preview) in [
        (vec![], true),
        (vec!["--update-existing-only"], true),
        (vec!["--missing-only"], true),
        (vec!["--overwrite", "--dry-run"], true),
        (vec!["--yes"], false),
        (vec!["--overwrite"], false),
    ] {
        let raw = DashboardCliArgs::try_parse_from(
            ["grafana-util", "import", "--input-dir", "input"]
                .into_iter()
                .chain(flags),
        )
        .unwrap();
        for invocation in [raw.clone(), normalize_dashboard_cli_args(raw)] {
            let DashboardCommand::Import(args) = invocation.command else {
                panic!()
            };
            let context = ImportContext::validated(&args, &args, None).unwrap();
            assert_eq!(context.into_live().is_err(), preview);
        }
    }
}

#[test]
fn validated_import_rejects_conflicts_and_preview_writes() {
    let mut args = crate::dashboard::dashboard_rust_tests::make_import_args("input".into());
    args.dry_run = true;
    args.replace_existing = true;
    assert!(ImportContext::validated(&args, &args, None)
        .unwrap()
        .into_live()
        .is_err());
    args.update_existing_only = true;
    assert!(ImportContext::validated(&args, &args, None).is_err());
}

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
    run_import(
        &mut RequestImportBackend::new(&mut request_json),
        args,
        args,
        &mut OverwriteWarning::new(args),
    )
}

fn run_import<B: LiveImportBackend>(
    backend: &mut B,
    args: &ImportArgs,
    original: &ImportArgs,
    warning: &mut OverwriteWarning,
) -> Result<usize> {
    validate_import_common_args(args)?;
    super::backup::check_destination(args)?;
    let single = super::single_file::prepare(args)?;
    let source = single.as_ref().map(|_| args.input_dir.as_path());
    let args = single.as_ref().map_or(args, |(_, scoped)| scoped);
    let mut request_json =
        |method, path: &str, params: &[(String, String)], payload: Option<&Value>| {
            backend.request_json(method, path, params, payload)
        };
    let mut resolved = super::auto::resolve_auto_import_with_request(&mut request_json, args)?;
    apply_render::routing(&resolved);
    let args = &mut resolved.args;
    validate_import_args(args)?;
    if args.input_format == crate::dashboard::DashboardImportInputFormat::ResourceV2 {
        return super::resource_v2::run_dashboard_v2_import_with_request_preflight(
            &mut request_json,
            ImportContext::from_validated(args, original, source),
            resolved.resource_v2_preflight_complete,
        );
    }
    if super::fingerprint::supported(args)
        && (args.is_preview() || args.if_match.is_some())
        && args.org_id.is_none()
    {
        let org = crate::dashboard::list::fetch_current_org_with_request(&mut request_json)?;
        args.org_id = Some(crate::dashboard::list::org_id_value(&org)?);
    }
    let context = ImportContext::from_validated(args, original, source);
    if context.is_preview() {
        let (report, token) = backend.preview(args)?;
        return render_dry_run_report(report, context, token);
    }

    let live = context.into_live()?;
    let mut lookup_cache = ImportLookupCache::default();
    let mut prepared = backend.prepare(args, &mut lookup_cache)?;
    if prepared.dashboard_files.is_empty() && args.if_match.is_none() {
        return Ok(0);
    }
    validate_live_import_backend(backend, args, &mut prepared, &mut lookup_cache)?;
    run_live_import(backend, live, &prepared, &mut lookup_cache, warning)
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
    prepared: &mut PreparedImportRun,
    lookup_cache: &mut ImportLookupCache,
) -> Result<()> {
    backend.validate_export_org(
        lookup_cache,
        args,
        prepared.resolved_import.metadata_dir(),
        prepared.metadata.as_ref(),
    )?;
    if args.missing_only {
        let mut seen = std::collections::BTreeMap::new();
        let mut missing = std::collections::BTreeMap::new();
        for file in &prepared.dashboard_files {
            let document = prepared.mapped.load(file)?;
            let obj = crate::common::value_as_object(&document, "Expected dashboard object.")?;
            let dashboard = crate::dashboard::extract_dashboard_object(obj)?;
            let uid = crate::common::string_field(dashboard, "uid", "");
            super::lookup::missing_only_uid(&uid)?;
            super::validation::record_dashboard_uid(&mut seen, &uid, file)?;
            if backend
                .fetch_existing_dashboard(lookup_cache, &uid)?
                .is_none()
            {
                missing.insert(file.clone(), document);
            } else if args.verbose || args.progress {
                output::skipped_existing(&uid);
            }
        }
        let skipped = prepared.dashboard_files.len() - missing.len();
        prepared.skipped_existing = skipped;
        output::skipped_existing_count(skipped);
        prepared
            .dashboard_files
            .retain(|file| missing.contains_key(file));
        prepared.mapped = datasource_mapping::MappedDashboards::pin_selected(missing);
        if prepared.dashboard_files.is_empty() {
            return Ok(());
        }
    }
    backend.validate_dependencies(
        prepared.resolved_import.dashboard_dir(),
        &prepared.mapped,
        args.strict_schema,
        args.target_schema_version,
    )
}

/// Purpose: implementation note.
pub fn import_dashboards_with_client(client: &JsonHttpClient, args: &ImportArgs) -> Result<usize> {
    import_with_warning(client, args, &mut OverwriteWarning::new(args))
}

// The caller may supply a client resolved from a profile or the environment.
// Fingerprints and write summaries must use the server the client will contact.
fn args_for_client(client: &JsonHttpClient, args: &ImportArgs) -> ImportArgs {
    let mut scoped = args.clone();
    scoped.common.url = client.base_url().to_owned();
    scoped
}

fn import_with_warning(
    client: &JsonHttpClient,
    args: &ImportArgs,
    warning: &mut OverwriteWarning,
) -> Result<usize> {
    run_import(
        &mut ClientImportBackend::new(client),
        &args_for_client(client, args),
        args,
        warning,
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
    let mut prepared = prepare_client_import_run(&mut backend, args, &mut cache)?;
    validate_live_import_backend(&mut backend, args, &mut prepared, &mut cache)?;
    let indexed = super::lookup::indexed_folders(
        args,
        prepared.resolved_import.metadata_dir(),
        &prepared.folders_by_uid,
    )?;
    let mut preview = args_for_client(&client, args);
    preview.dry_run = true;
    let (review, documents, _) =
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
        base_url: context.url,
        headers: context.headers,
        timeout_secs: context.timeout,
        verify_ssl: context.verify_ssl,
    })?;
    let mut scoped = args_for_client(&client, args);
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
    let source_root = &args.input_dir;
    let resolved = super::auto::resolve_auto_import_with_request(
        &mut |method, path, params, payload| client.request_json(method, path, params, payload),
        args,
    )?;
    apply_render::routing(&resolved);
    let args = &resolved.args;
    let execution = ImportContext::validated(args, args, None)?;
    let mut warning = OverwriteWarning::new(args);
    super::routed::run(
        |method, path, params, payload| client.request_json(method, path, params, payload),
        |target_org_id, scoped_args| {
            let scoped_client = build_http_client_for_org(&args.common, target_org_id)?;
            verify_org(&scoped_client, target_org_id)?;
            // These modes only establish the selected targets inside each org.
            if !execution.is_preview()
                && (args.interactive || args.create_missing_orgs)
                && execution.policy.can_update()
            {
                let mut scoped = scoped_args.clone();
                scoped.backup_dir = Some(crate::common::automatic_backup_dir(source_root)?);
                return import_with_warning(&scoped_client, &scoped, &mut warning);
            }
            import_with_warning(&scoped_client, scoped_args, &mut warning)
        },
        |target_org_id, scoped_args| {
            let scoped_client = build_http_client_for_org(&args.common, target_org_id)?;
            verify_org(&scoped_client, target_org_id)?;
            let preview = args_for_client(&scoped_client, scoped_args);
            super::dry_run::preview_with_request(
                |method, path, params, payload| {
                    scoped_client.request_json(method, path, params, payload)
                },
                &preview,
                true,
            )
        },
        review_org,
        args,
    )
}
