use crate::dashboard::ImportArgs;

pub(super) struct OverwriteWarning(bool);

impl OverwriteWarning {
    // A routed import can supply its own per-org fingerprint after this check.
    pub(super) fn new(args: &ImportArgs) -> Self {
        Self(super::fingerprint::supported(args) && args.if_match.is_none())
    }

    pub(super) fn warn_once(&mut self) {
        if std::mem::take(&mut self.0) {
            eprintln!("Warning: overwriting dashboards without --if-match.");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::OverwriteWarning;
    use crate::dashboard::dashboard_rust_tests::make_import_args;

    #[test]
    fn overwrite_warning_only_for_missing_supported_review() {
        let mut args = make_import_args("input".into());
        args.dry_run = false;
        args.update_existing_only = true;
        let mut warning = OverwriteWarning::new(&args);
        assert!(warning.0);
        warning.warn_once();
        assert!(!warning.0);
        args.if_match = Some("a".repeat(64));
        assert!(!OverwriteWarning::new(&args).0);
        args.if_match = None;
        args.interactive = true;
        assert!(!OverwriteWarning::new(&args).0);
        args.interactive = false;
        args.use_export_org = true;
        assert!(OverwriteWarning::new(&args).0);
        args.create_missing_orgs = true;
        assert!(!OverwriteWarning::new(&args).0);
    }
}
