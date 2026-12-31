use std::path::PathBuf;

// Resolved artifact paths, independent of CLI output, discovery and live connections.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct StagedInputs {
    pub(crate) dashboard_export_dir: Option<PathBuf>,
    pub(crate) dashboard_provisioning_dir: Option<PathBuf>,
    pub(crate) datasource_export_dir: Option<PathBuf>,
    pub(crate) datasource_export_file: Option<PathBuf>,
    pub(crate) datasource_provisioning_file: Option<PathBuf>,
    pub(crate) access_user_export_dir: Option<PathBuf>,
    pub(crate) access_team_export_dir: Option<PathBuf>,
    pub(crate) access_org_export_dir: Option<PathBuf>,
    pub(crate) access_service_account_export_dir: Option<PathBuf>,
    pub(crate) desired_file: Option<PathBuf>,
    pub(crate) source_bundle: Option<PathBuf>,
    pub(crate) target_inventory: Option<PathBuf>,
    pub(crate) alert_export_dir: Option<PathBuf>,
    pub(crate) availability_file: Option<PathBuf>,
    pub(crate) mapping_file: Option<PathBuf>,
}

impl StagedInputs {
    pub(crate) fn has_sources(&self) -> bool {
        self.dashboard_export_dir.is_some()
            || self.dashboard_provisioning_dir.is_some()
            || self.datasource_export_dir.is_some()
            || self.datasource_export_file.is_some()
            || self.datasource_provisioning_file.is_some()
            || self.access_user_export_dir.is_some()
            || self.access_team_export_dir.is_some()
            || self.access_org_export_dir.is_some()
            || self.access_service_account_export_dir.is_some()
            || self.desired_file.is_some()
            || self.source_bundle.is_some()
            || self.alert_export_dir.is_some()
    }
}
