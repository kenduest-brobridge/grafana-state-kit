//! Stage the complete export, including all organizations, before publishing files.
use super::super::files::{check_dashboard_artifact, stage_dashboard_artifact};
use crate::common::{message, Result};
use serde::Serialize;
use std::collections::BTreeSet;
use std::fs;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use tempfile::{TempDir, TempPath};

#[derive(Default)]
pub(super) struct ExportBatch {
    root: PathBuf,
    dry_run: bool,
    changes: Vec<Change>,
    directories: BTreeSet<PathBuf>,
    staging: Vec<(PathBuf, TempDir)>,
    confirmations: Vec<String>,
}

struct Change {
    path: PathBuf,
    before: Option<fs::Metadata>,
    staged: Option<TempPath>,
}

fn matches(before: Option<&fs::Metadata>, now: Option<&fs::Metadata>) -> bool {
    match (before, now) {
        (None, None) => true,
        (Some(a), Some(b)) => {
            #[cfg(unix)]
            {
                use std::os::unix::fs::MetadataExt;
                if (a.dev(), a.ino(), a.mode()) != (b.dev(), b.ino(), b.mode()) {
                    return false;
                }
            }
            a.len() == b.len() && a.modified().ok() == b.modified().ok()
        }
        _ => false,
    }
}

impl ExportBatch {
    pub fn new(root: &Path, dry_run: bool) -> Self {
        Self {
            root: root.to_owned(),
            dry_run,
            ..Self::default()
        }
    }

    // Trust the chosen output root, never a link inside the export tree.
    fn check_tree(&self, path: &Path) -> Result<()> {
        let relative = path
            .strip_prefix(&self.root)
            .map_err(|_| message("Destination outside dashboard export directory."))?;
        let mut current = self.root.clone();
        for component in relative.components() {
            let std::path::Component::Normal(name) = component else {
                return Err(message("Invalid dashboard export path."));
            };
            current.push(name);
            match fs::symlink_metadata(&current) {
                Ok(meta) if meta.is_symlink() => {
                    return Err(message(format!(
                        "Refusing symbolic link in dashboard export path: {}",
                        current.display()
                    )));
                }
                Ok(_) => {}
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
                Err(err) => return Err(err.into()),
            }
        }
        Ok(())
    }

    pub fn check_directory(path: &Path) -> Result<()> {
        if path.try_exists()? && !path.is_dir() {
            return Err(message(format!(
                "Expected an export directory: {}",
                path.display()
            )));
        }
        Ok(())
    }

    pub fn directory(&mut self, path: &Path) -> Result<()> {
        self.check_tree(path)?;
        Self::check_directory(path)?;
        if !self.dry_run {
            self.plan_directory(path)?;
        }
        Ok(())
    }

    fn plan_directory<'a>(&mut self, path: &'a Path) -> Result<&'a Path> {
        for dir in path.ancestors().take_while(|p| !p.as_os_str().is_empty()) {
            if dir.try_exists()? {
                return Ok(dir);
            }
            self.directories.insert(dir.to_owned());
        }
        Ok(Path::new("."))
    }

    fn staging_parent<'a>(&'a mut self, parent: &'a Path) -> Result<&'a Path> {
        // Stage on the destination filesystem without creating the export tree.
        let ancestor = self.plan_directory(parent)?;
        if ancestor == parent {
            return Ok(parent);
        }
        if let Some(index) = self.staging.iter().position(|(p, _)| p == ancestor) {
            return Ok(self.staging[index].1.path());
        }
        let mut builder = tempfile::Builder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            builder.permissions(fs::Permissions::from_mode(0o700));
        }
        let dir = builder.tempdir_in(ancestor)?;
        self.staging.push((ancestor.to_owned(), dir));
        Ok(self.staging.last().unwrap().1.path())
    }

    pub fn append(&mut self, mut batch: Self) {
        debug_assert_eq!(self.dry_run, batch.dry_run);
        self.changes.append(&mut batch.changes);
        self.directories.append(&mut batch.directories);
        self.staging.append(&mut batch.staging);
        self.confirmations.append(&mut batch.confirmations);
    }

    pub fn confirm_on_success(&mut self, line: String) {
        self.confirmations.push(line);
    }

    pub fn stage(
        &mut self,
        path: &Path,
        overwrite: bool,
        write: impl FnOnce(&mut fs::File) -> Result<()>,
    ) -> Result<()> {
        self.check_tree(path.parent().unwrap_or(path))?;
        let before = check_dashboard_artifact(path, overwrite)?;
        if self.dry_run {
            return Ok(());
        }
        let parent = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        let staged =
            stage_dashboard_artifact(self.staging_parent(parent)?, before.as_ref(), write)?;
        self.changes.push(Change {
            path: path.to_owned(),
            before,
            staged: Some(staged),
        });
        Ok(())
    }

    pub fn json(&mut self, payload: &impl Serialize, path: &Path, overwrite: bool) -> Result<()> {
        self.stage(path, overwrite, |file| {
            let mut writer = BufWriter::new(file);
            serde_json::to_writer_pretty(&mut writer, payload)?;
            writer.write_all(b"\n")?;
            writer.flush()?;
            Ok(())
        })
    }

    pub fn index(&mut self, payload: &impl Serialize, path: &Path) -> Result<()> {
        self.json(payload, path, true)
    }

    pub fn remove_history(&mut self, path: PathBuf) -> Result<()> {
        let before = check_dashboard_artifact(&path, true)?;
        if self.dry_run {
            return Ok(());
        }
        self.changes.push(Change {
            path,
            before,
            staged: None,
        });
        Ok(())
    }

    pub fn publish(self) -> Result<()> {
        for change in &self.changes {
            self.check_tree(change.path.parent().unwrap_or(&change.path))?;
        }
        for dir in &self.directories {
            self.check_tree(dir)?;
            if dir.try_exists()? {
                return Err(message(format!(
                    "Export directory appeared during preparation: {}",
                    dir.display()
                )));
            }
        }
        let mut created = CreatedDirectories::default();
        for dir in self.directories {
            created.create(dir)?;
        }
        let mut applied = Vec::new();
        for change in self.changes {
            match change.publish() {
                Ok(undo) => applied.push(undo),
                Err(error) => {
                    let mut failures = Vec::new();
                    for undo in applied.into_iter().rev() {
                        if let Err(detail) = undo.restore() {
                            failures.push(detail);
                        }
                    }
                    if !failures.is_empty() {
                        return Err(error.with_context(format!(
                            "Incomplete dashboard export. Check recovery files before retrying: {}",
                            failures.join(", ")
                        )));
                    }
                    return Err(error);
                }
            }
        }
        created.commit();
        drop(applied);
        for line in self.confirmations {
            println!("{line}");
        }
        Ok(())
    }
}

// Only remove empty directories that still have the identity we created.
#[derive(Default)]
struct CreatedDirectories {
    #[cfg(unix)]
    paths: Vec<(PathBuf, u64, u64)>,
}

impl CreatedDirectories {
    fn create(&mut self, path: PathBuf) -> Result<()> {
        // BTreeSet visits ancestors first. Never adopt a concurrent mkdir.
        fs::create_dir(&path)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            let meta = fs::symlink_metadata(&path)?;
            self.paths.push((path, meta.dev(), meta.ino()));
        }
        Ok(())
    }

    fn commit(&mut self) {
        #[cfg(unix)]
        self.paths.clear();
    }
}

#[cfg(unix)]
impl Drop for CreatedDirectories {
    fn drop(&mut self) {
        use std::os::unix::fs::MetadataExt;
        for (path, dev, ino) in self.paths.iter().rev() {
            if fs::symlink_metadata(path)
                .is_ok_and(|m| m.is_dir() && (m.dev(), m.ino()) == (*dev, *ino))
            {
                let _ = fs::remove_dir(path);
            }
        }
    }
}

struct Undo {
    path: PathBuf,
    previous: Option<TempDir>,
    published: Option<fs::Metadata>,
}

impl Change {
    fn publish(self) -> Result<Undo> {
        self.publish_with_link(|from, to| fs::hard_link(from, to))
    }

    fn publish_with_link(
        self,
        link: impl FnOnce(&Path, &Path) -> std::io::Result<()>,
    ) -> Result<Undo> {
        let path = self.path;
        let current = check_dashboard_artifact(&path, true)?;
        if !matches(self.before.as_ref(), current.as_ref()) {
            return Err(message(format!(
                "Export destination changed during preparation: {}",
                path.display()
            )));
        }
        // Keep the old contents available until every index has been published.
        let previous = if let Some(original) = current {
            let dir = tempfile::tempdir_in(
                path.parent()
                    .filter(|p| !p.as_os_str().is_empty())
                    .unwrap_or(Path::new(".")),
            )?;
            let backup = dir.path().join("previous");
            if let Err(error) = link(&path, &backup) {
                use std::io::ErrorKind;
                if !matches!(
                    error.kind(),
                    ErrorKind::Unsupported | ErrorKind::PermissionDenied
                ) {
                    return Err(error.into());
                }
                // Some filesystems disallow hard links. Never copy a substituted file.
                let mut source = fs::File::open(&path)?;
                if !matches(Some(&original), Some(&source.metadata()?)) {
                    return Err(message(format!(
                        "Export source changed before backup: {}",
                        path.display()
                    )));
                }
                let mut copy = fs::File::create_new(&backup)?;
                copy.set_permissions(original.permissions())?;
                std::io::copy(&mut source, &mut copy)?;
                copy.sync_all()?;
            }
            if !matches(Some(&original), Some(&fs::symlink_metadata(&path)?)) {
                return Err(message(format!(
                    "Export destination changed during backup: {}",
                    path.display()
                )));
            }
            Some(dir)
        } else {
            None
        };
        let published = if let Some(file) = self.staged {
            let metadata = fs::metadata(&file)?;
            if previous.is_some() {
                file.persist(&path)
            } else {
                file.persist_noclobber(&path)
            }
            .map_err(|err| err.error)?;
            Some(metadata)
        } else {
            fs::remove_file(&path)?;
            None
        };
        Ok(Undo {
            path,
            previous,
            published,
        })
    }
}

impl Undo {
    fn restore(self) -> std::result::Result<(), String> {
        let restored = check_dashboard_artifact(&self.path, true).is_ok_and(|now| {
            matches(self.published.as_ref(), now.as_ref())
                && match &self.previous {
                    Some(dir) => fs::rename(dir.path().join("previous"), &self.path).is_ok(),
                    None => fs::remove_file(&self.path).is_ok(),
                }
        });
        if restored {
            return Ok(());
        }
        let mut detail = self.path.display().to_string();
        if let Some(dir) = self.previous {
            detail.push_str(&format!(
                " (original: {})",
                dir.keep().join("previous").display()
            ));
        }
        Err(detail)
    }
}

#[test]
#[cfg(unix)]
fn publication_refuses_a_substituted_parent() {
    let dir = tempfile::tempdir().unwrap();
    let other = tempfile::tempdir().unwrap();
    let output = dir.path().join("new");
    let mut batch = ExportBatch::new(dir.path(), false);
    batch.index(&1, &output.join("raw/index.json")).unwrap();
    std::os::unix::fs::symlink(other.path(), &output).unwrap();
    assert!(batch.publish().is_err());
    assert!(output.is_symlink());
    assert!(!other.path().join("raw").exists());
}

#[test]
fn aborted_scope_does_not_create_export_tree_or_leave_staged_files() {
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("new/export");
    let mut scope = ExportBatch::new(dir.path(), false);
    scope.directory(&output.join("objects")).unwrap();
    scope.index(&1, &output.join("raw/folder/a.json")).unwrap();
    let mut batch = ExportBatch::new(dir.path(), false);
    batch.append(scope);
    assert!(batch
        .stage(&output.join("index.json"), true, |_| Err(message("failed")))
        .is_err());
    drop(batch);
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
}

#[test]
fn dry_run_checks_destinations_without_staging_or_removing_history() {
    let dir = tempfile::tempdir().unwrap();
    let old = dir.path().join("v1.history.json");
    fs::write(&old, "previous").unwrap();
    let new = dir.path().join("new");
    let mut batch = ExportBatch::new(dir.path(), true);
    batch.directory(&new).unwrap();
    batch
        .stage(&new.join("test"), false, |_| panic!("unexpected write"))
        .unwrap();
    batch.remove_history(old.clone()).unwrap();
    assert!(batch.changes.is_empty());
    batch.publish().unwrap();
    assert!(!new.exists());
    assert_eq!(fs::read_to_string(&old).unwrap(), "previous");

    for dry_run in [true, false] {
        let mut batch = ExportBatch::new(dir.path(), dry_run);
        assert!(batch.directory(&old).is_err());
        assert!(batch.json(&1, &old, false).is_err());
        assert!(batch.index(&1, dir.path()).is_err());
        assert!(batch.remove_history(dir.path().to_owned()).is_err());
    }
}

#[test]
fn unsupported_hard_links_still_allow_overwrite_and_rollback() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("old");
    fs::write(&path, "original").unwrap();
    let mut batch = ExportBatch::new(dir.path(), false);
    batch.index(&1, &path).unwrap();
    let undo = batch
        .changes
        .pop()
        .unwrap()
        .publish_with_link(|_, _| Err(std::io::ErrorKind::Unsupported.into()))
        .unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), "1\n");
    undo.restore().unwrap();
    assert_eq!(fs::read_to_string(path).unwrap(), "original");
}

#[test]
fn late_destination_change_rolls_back_replacements_creations_and_history() {
    let dir = tempfile::tempdir().unwrap();
    let path = |name| dir.path().join(name);
    fs::write(path("old"), "original").unwrap();
    fs::write(path("history"), "version").unwrap();
    let mut batch = ExportBatch::new(dir.path(), false);
    batch.index(&1, &path("old")).unwrap();
    batch.index(&2, &path("nested/export/new")).unwrap();
    batch.remove_history(path("history")).unwrap();
    batch.index(&3, &path("index")).unwrap();
    fs::write(path("index"), "concurrent").unwrap();
    assert!(batch.publish().unwrap_err().to_string().contains("changed"));
    assert_eq!(fs::read_to_string(path("old")).unwrap(), "original");
    assert!(!path("nested/export/new").exists());
    #[cfg(unix)]
    assert!(!path("nested").exists());
    assert_eq!(fs::read_to_string(path("history")).unwrap(), "version");
    assert_eq!(fs::read_to_string(path("index")).unwrap(), "concurrent");
}

#[test]
#[cfg(unix)]
fn failed_publication_preserves_foreign_files_and_replaced_directories() {
    let dir = tempfile::tempdir().unwrap();
    let path = |name| dir.path().join(name);
    let mut created = CreatedDirectories::default();
    created.create(path("shared")).unwrap();
    created.create(path("replaced")).unwrap();
    fs::write(path("shared/foreign"), "other").unwrap();
    fs::rename(path("replaced"), path("moved")).unwrap();
    fs::create_dir(path("replaced")).unwrap();
    drop(created);
    assert!(path("replaced").is_dir());
    assert!(path("shared/foreign").exists());
}
