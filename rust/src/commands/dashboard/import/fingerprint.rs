use crate::common::{message, Result};
use crate::dashboard::{FolderInventoryItem, ImportArgs};
use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

pub(super) fn supported(args: &ImportArgs) -> bool {
    !args.interactive
        && !args.create_missing_orgs
        && (args.replace_existing || args.update_existing_only)
}

pub(super) struct Fingerprint(Option<Sha256>);

pub(super) fn classic_snapshot(value: &Value) -> [&Value; 9] {
    let meta = &value["meta"];
    [
        &value["dashboard"],
        &meta["folderUid"],
        &meta["canSave"],
        &meta["canEdit"],
        &meta["provisioned"],
        &meta["provisionedExternalId"],
        &meta["managedBy"],
        &meta["managedRepository"],
        &meta["repository"],
    ]
}

impl Fingerprint {
    pub(super) fn new(args: &ImportArgs) -> Result<Self> {
        let mut result =
            Self((supported(args) && (args.dry_run || args.if_match.is_some())).then(Sha256::new));
        result.add(&(
            "dashboard-import-v1",
            &args.common.url,
            args.common.verify_ssl,
            args.org_id,
            format!("{:?}", args.input_format),
            args.replace_existing,
            args.update_existing_only,
            &args.import_message,
            &args.import_folder_uid,
            args.ensure_folders,
            args.require_matching_folder_path,
            args.require_matching_export_org,
            args.strict_schema,
            args.target_schema_version,
        ))?;
        Ok(result)
    }

    pub(super) fn add(&mut self, item: &impl Serialize) -> Result<()> {
        if let Some(hash) = &mut self.0 {
            hash.update(serde_json::to_vec(item)?);
            hash.update(b"\n");
        }
        Ok(())
    }

    pub(super) fn classic(
        args: &ImportArgs,
        indexed: &BTreeMap<String, String>,
        folders: &BTreeMap<String, FolderInventoryItem>,
    ) -> Result<Self> {
        let mut result = Self::new(args)?;
        if args.ensure_folders || args.require_matching_folder_path {
            result.add(&(indexed, folders))?;
        }
        Ok(result)
    }

    pub(super) fn dashboard(&mut self, source: &Value, current: Option<&Value>) -> Result<()> {
        self.add(&(source, current.map(classic_snapshot)))
    }

    pub(super) fn token(self) -> Option<String> {
        self.0.map(|hash| format!("{:x}", hash.finalize()))
    }

    pub(super) fn finish(self, args: &ImportArgs) -> Result<Option<String>> {
        let token = self.verify(args)?;
        if let Some(token) = &token {
            if let Some(org) = args.org_id {
                eprintln!("Preview fingerprint: {token} (single org {org})");
            } else {
                eprintln!("Preview fingerprint: {token}");
            }
        }
        Ok(token)
    }

    pub(super) fn verify(self, args: &ImportArgs) -> Result<Option<String>> {
        if let Some(token) = self.token() {
            if args
                .if_match
                .as_ref()
                .is_some_and(|expected| *expected != token)
            {
                return Err(message("Dashboard input, options or target changed after preview. Run --dry-run again before importing."));
            }
            if args.dry_run {
                return Ok(Some(token));
            }
        }
        Ok(None)
    }
}
