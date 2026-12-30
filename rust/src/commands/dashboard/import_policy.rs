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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ExecutionMode {
    Preview,
    Apply,
}

impl ExecutionMode {
    fn from_cli(dry_run: bool, yes: bool, overwrite: bool) -> Self {
        if dry_run || !(yes || overwrite) {
            Self::Preview
        } else {
            Self::Apply
        }
    }
}

impl ImportArgs {
    // Only normalize CLI input. Internal replay and authoring callers set the mode directly.
    pub(super) fn normalize_execution(&mut self) {
        self.dry_run = ExecutionMode::from_cli(self.dry_run, self.yes, self.replace_existing)
            == ExecutionMode::Preview;
    }

    pub(super) fn is_preview(&self) -> bool {
        self.execution_mode() == ExecutionMode::Preview
    }

    pub(super) fn execution_mode(&self) -> ExecutionMode {
        if self.dry_run {
            ExecutionMode::Preview
        } else {
            ExecutionMode::Apply
        }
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

#[test]
fn explicit_preview_always_wins_and_only_overwrite_implies_apply() {
    use ExecutionMode::{Apply, Preview};
    for (yes, overwrite, expected) in [
        (false, false, Preview),
        (true, false, Apply),
        (false, true, Apply),
        (true, true, Apply),
    ] {
        assert_eq!(ExecutionMode::from_cli(false, yes, overwrite), expected);
        assert_eq!(ExecutionMode::from_cli(true, yes, overwrite), Preview);
    }
}
