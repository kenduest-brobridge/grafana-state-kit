#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ImportMode {
    Preview,
    Apply,
}

impl ImportMode {
    pub(crate) fn require_intent(dry_run: bool, authorized: bool) -> super::Result<()> {
        if !dry_run && !authorized {
            return Err(super::message("Import requires explicit write intent."));
        }
        Ok(())
    }

    pub(crate) fn from_cli(dry_run: bool, yes: bool, overwrite: bool) -> Self {
        if dry_run || !(yes || overwrite) {
            Self::Preview
        } else {
            Self::Apply
        }
    }
}

#[test]
fn explicit_preview_always_wins_and_only_overwrite_implies_apply() {
    use ImportMode::{Apply, Preview};
    for (yes, overwrite, expected) in [
        (false, false, Preview),
        (true, false, Apply),
        (false, true, Apply),
        (true, true, Apply),
    ] {
        assert_eq!(ImportMode::from_cli(false, yes, overwrite), expected);
        assert_eq!(ImportMode::from_cli(true, yes, overwrite), Preview);
    }
}
