use std::fs;

use serde_json::Value;

use crate::common::{message, Result};
use crate::dashboard::{DashboardImportInputFormat, ImportArgs};

// Keep a single input isolated from adjacent files throughout discovery and apply.
pub(super) fn prepare(args: &ImportArgs) -> Result<Option<(tempfile::TempDir, ImportArgs)>> {
    let metadata = match fs::symlink_metadata(&args.input_dir) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error.into()),
    };
    if metadata.file_type().is_symlink() || !metadata.is_file() {
        return Ok(None);
    }
    if args.use_export_org {
        return Err(message(
            "A single dashboard file cannot be used with --use-export-org.",
        ));
    }
    let bytes = fs::read(&args.input_dir)?;
    let document: Value = serde_json::from_slice(&bytes).map_err(|error| {
        message(format!(
            "Invalid dashboard JSON in {}: {error}",
            args.input_dir.display()
        ))
    })?;
    crate::dashboard::files::check_restore_input(&document)?;
    let object = document
        .as_object()
        .ok_or_else(|| message("Dashboard input must be a JSON object."))?;
    if object.contains_key("__inputs") || object.contains_key("__requires") {
        return Err(message("Dashboard input contains Grafana web-import placeholders. Resolve them in Grafana before importing."));
    }
    let is_v2 =
        object.get("apiVersion").and_then(Value::as_str) == Some("dashboard.grafana.app/v2");
    if is_v2 {
        if object.get("kind").and_then(Value::as_str) != Some("Dashboard")
            || document
                .pointer("/metadata/name")
                .and_then(Value::as_str)
                .is_none_or(|name| name.trim().is_empty())
            || !document.get("spec").is_some_and(Value::is_object)
        {
            return Err(message("Dashboard resource-v2 input requires kind Dashboard, a non-empty metadata.name, and an object spec."));
        }
        if !matches!(
            args.input_format,
            DashboardImportInputFormat::Auto | DashboardImportInputFormat::ResourceV2
        ) {
            return Err(message(
                "Dashboard resource-v2 input requires --input-format auto or resource-v2.",
            ));
        }
    } else {
        if object
            .get("apiVersion")
            .and_then(Value::as_str)
            .is_some_and(|version| version.starts_with("dashboard.grafana.app/"))
        {
            return Err(message("Unsupported dashboard resource input; use a Classic or dashboard.grafana.app/v2 Dashboard file."));
        }
        let dashboard = crate::dashboard::files::extract_dashboard_object(object)?;
        if dashboard
            .get("uid")
            .and_then(Value::as_str)
            .is_none_or(|uid| uid.trim().is_empty())
        {
            return Err(message("Classic dashboard input requires a non-empty uid."));
        }
        if !matches!(
            args.input_format,
            DashboardImportInputFormat::Auto | DashboardImportInputFormat::Raw
        ) {
            return Err(message(
                "Classic dashboard input requires --input-format auto or raw.",
            ));
        }
    }
    let mut builder = tempfile::Builder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        builder.permissions(fs::Permissions::from_mode(0o700));
    }
    let temp = builder.prefix("grafana-dashboard-import-").tempdir()?;
    super::backup::write_private(&temp.path().join("dashboard.json"), &bytes)?;
    let mut scoped = args.clone();
    scoped.input_dir = temp.path().to_path_buf();
    Ok(Some((temp, scoped)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dashboard::{DashboardCliArgs, DashboardCommand};
    use clap::Parser;
    use serde_json::json;

    fn args(path: &std::path::Path) -> ImportArgs {
        let mut args = match DashboardCliArgs::try_parse_from(["grafana-util", "import"])
            .unwrap()
            .command
        {
            DashboardCommand::Import(args) => args,
            _ => unreachable!(),
        };
        args.input_dir = path.to_path_buf();
        args
    }

    #[test]
    fn isolates_classic_and_v2_files_and_preserves_bytes() {
        let source = tempfile::tempdir().unwrap();
        let path = source.path().join("selected.json");
        fs::write(source.path().join("sibling.json"), "{} ").unwrap();
        for document in [
            json!({"uid":"cpu","title":"CPU"}),
            json!({"kind":"Dashboard","apiVersion":"dashboard.grafana.app/v2","metadata":{"name":"cpu","namespace":"default"},"spec":{}}),
        ] {
            let bytes = serde_json::to_vec(&document).unwrap();
            fs::write(&path, &bytes).unwrap();
            let (temp, scoped) = prepare(&args(&path)).unwrap().unwrap();
            assert_eq!(scoped.input_dir, temp.path());
            assert_eq!(fs::read(temp.path().join("dashboard.json")).unwrap(), bytes);
            assert_eq!(fs::read_dir(temp.path()).unwrap().count(), 1);
        }
    }

    #[test]
    fn rejects_placeholders_and_missing_identity_before_import() {
        let source = tempfile::tempdir().unwrap();
        let path = source.path().join("selected.json");
        for document in [
            json!({"uid":"cpu","__inputs":[]}),
            json!({"dashboard":{"uid":"cpu","__inputs":[]}}),
            json!({"title":"missing uid"}),
            json!({"kind":"Dashboard","apiVersion":"dashboard.grafana.app/v2","metadata":{},"spec":{}}),
            json!({"kind":"Dashboard","apiVersion":"dashboard.grafana.app/v2","metadata":{"name":"cpu"},"spec":{"query":{"labels":{"grafana.app/export-label":"DS"}}}}),
        ] {
            fs::write(&path, document.to_string()).unwrap();
            assert!(prepare(&args(&path)).is_err(), "{document}");
        }
    }

    #[test]
    fn rejects_explicit_format_mismatch_and_routed_org() {
        let source = tempfile::tempdir().unwrap();
        let path = source.path().join("selected.json");
        fs::write(&path, json!({"uid":"cpu"}).to_string()).unwrap();
        let mut args = args(&path);
        args.input_format = DashboardImportInputFormat::ResourceV2;
        assert!(prepare(&args).is_err());
        args.input_format = DashboardImportInputFormat::Auto;
        args.use_export_org = true;
        assert!(prepare(&args).is_err());
    }

    #[derive(Parser)]
    struct ExportCli {
        #[command(flatten)]
        args: crate::dashboard::ExportArgs,
    }

    #[test]
    fn local_single_exports_round_trip_through_import_preview() {
        use reqwest::Method;
        let output = tempfile::tempdir().unwrap();
        for model in ["classic", "v2"] {
            let mut export =
                ExportCli::try_parse_from(["export", "--dashboard-uid", "cpu", "--model", model])
                    .unwrap()
                    .args;
            export.output_dir = output.path().to_path_buf();
            let document = json!({"kind":"Dashboard","apiVersion":"dashboard.grafana.app/v2","metadata":{"name":"cpu","namespace":"default","resourceVersion":"7"},"spec":{"title":"CPU","elements":{},"variables":[]}});
            crate::dashboard::export::export_dashboards_with_request(
                |method, path, _, _| {
                    assert_eq!(method, Method::GET);
                    Ok(Some(match path {
                        "/api/dashboards/uid/cpu" => json!({"dashboard":{"uid":"cpu","title":"CPU","schemaVersion":39,"panels":[]}}),
                        "/api/org" => json!({"id":1}),
                        path if path.ends_with("/dashboards/cpu") => document.clone(),
                        _ => panic!("unexpected export request {path}"),
                    }))
                },
                &export,
            ).unwrap();
            let path = output.path().join(format!("share/cpu.{model}.json"));
            let mut import = args(&path);
            import.dry_run = true;
            let count = super::super::apply::import_dashboards_with_request(
                |method, path, _, _| {
                    assert_eq!(method, Method::GET, "preview must not write");
                    if path.ends_with("/dashboards") {
                        return Ok(Some(json!({"kind":"DashboardList","apiVersion":"dashboard.grafana.app/v2","metadata":{},"items":[]})));
                    }
                    match path {
                        "/api/search" | "/api/datasources" | "/api/plugins" => Ok(Some(json!([]))),
                        "/api/org" => Ok(Some(json!({"id":1}))),
                        _ => Err(crate::common::api_response(404, path, "not found")),
                    }
                },
                &import,
            ).unwrap();
            assert_eq!(count, 1, "{model}");
        }
    }
}
