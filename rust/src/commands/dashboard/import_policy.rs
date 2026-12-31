use crate::common::ImportMode;

use super::ImportArgs;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ImportPolicy {
    CreateOnly,
    Overwrite,
    UpdateExistingOnly,
    MissingOnly,
}

impl ImportPolicy {
    pub(crate) fn can_update(self) -> bool {
        matches!(self, Self::Overwrite | Self::UpdateExistingOnly)
    }

    pub(super) fn flag(self) -> Option<&'static str> {
        match self {
            Self::CreateOnly => None,
            Self::Overwrite => Some("--overwrite"),
            Self::UpdateExistingOnly => Some("--update-existing-only"),
            Self::MissingOnly => Some("--missing-only"),
        }
    }
}

impl ImportArgs {
    // Preserve the normalized CLI flag for callers that inspect the parsed command.
    pub(super) fn normalize_execution(&mut self) {
        self.dry_run = self.is_preview();
    }

    pub(super) fn is_preview(&self) -> bool {
        self.execution_mode() == ImportMode::Preview
    }

    pub(super) fn execution_mode(&self) -> ImportMode {
        ImportMode::from_cli(self.dry_run, self.yes, self.replace_existing)
    }

    // Conflicting raw flags are rejected by validate_import_common_args.
    pub(super) fn policy(&self) -> ImportPolicy {
        if self.replace_existing {
            ImportPolicy::Overwrite
        } else if self.update_existing_only {
            ImportPolicy::UpdateExistingOnly
        } else if self.missing_only {
            ImportPolicy::MissingOnly
        } else {
            ImportPolicy::CreateOnly
        }
    }
}
