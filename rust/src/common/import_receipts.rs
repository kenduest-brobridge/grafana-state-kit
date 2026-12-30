use super::{message, Result};
use std::cell::RefCell;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

// CLI dispatch and import writes are synchronous. One journal per invocation.
thread_local! {
    static RECEIPTS: RefCell<Receipts> = RefCell::default();
}

#[derive(Default)]
struct Receipts {
    origin: String,
    file: Option<(File, PathBuf)>,
    op: usize,
}

pub(super) fn set_origin(origin: &str) {
    RECEIPTS.with_borrow_mut(|state| origin.clone_into(&mut state.origin));
}

#[cfg(test)]
fn state_root() -> io::Result<PathBuf> {
    thread_local! {
        static TEST_STATE: tempfile::TempDir = tempfile::tempdir().unwrap();
    }
    Ok(TEST_STATE.with(|root| root.path().to_owned()))
}

#[cfg(not(test))]
fn state_root() -> io::Result<PathBuf> {
    std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| {
            std::env::var_os("HOME")
                .map(PathBuf::from)
                .filter(|path| path.is_absolute())
                .map(|home| home.join(".local/state"))
        })
        .ok_or_else(|| io::Error::other("Set HOME or XDG_STATE_HOME to an absolute path"))
}

fn create_file(root: &Path) -> io::Result<(File, PathBuf)> {
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.recursive(true).create(root)?;
    let mut dir = root.to_path_buf();
    for part in ["grafana-util", "imports"] {
        dir.push(part);
        builder.create(&dir)?;
        let meta = dir.symlink_metadata()?;
        if !meta.is_dir() {
            return Err(io::Error::other("Unsafe import journal directory"));
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let forbidden = if part == "imports" { 0o077 } else { 0o022 };
            if meta.permissions().mode() & forbidden != 0 {
                return Err(io::Error::other(format!(
                    "Unsafe permissions on {dir:?}. Use a private directory."
                )));
            }
            File::open(dir.parent().unwrap())?.sync_all()?;
        }
    }
    let file = tempfile::Builder::new()
        .prefix("grafana-created-")
        .suffix(".jsonl")
        .tempfile_in(&dir)?;
    #[cfg(unix)]
    File::open(&dir)?.sync_all()?;
    file.keep().map_err(|err| err.error)
}

impl Receipts {
    fn append(&mut self, state: &str, kind: &str, org: &str, id: &str) -> io::Result<()> {
        if state == "intent" {
            self.op += 1;
        }
        if self.file.is_none() {
            self.file = Some(create_file(&state_root()?)?);
            eprintln!(
                "Creation journal (removed on success): {:?}",
                self.file.as_ref().unwrap().1
            );
        }
        let (file, _) = self.file.as_mut().unwrap();
        let entry = serde_json::json!({"server": self.origin, "kind": kind, "org": org, "id": id, "op": self.op, "state": state});
        let mut bytes = serde_json::to_vec(&entry)?;
        bytes.push(b'\n');
        file.write_all(&bytes)?;
        file.sync_all()
    }
}

pub(crate) fn begin_creation(kind: &str, org: &str, id: &str) -> Result<()> {
    RECEIPTS
        .with_borrow_mut(|state| state.append("intent", kind, org, id))
        .map_err(|err| {
            message(format!(
                "Cannot save creation intent for {kind}: {err}. This request was not sent."
            ))
        })
}

pub(crate) fn record_created(kind: &str, org: &str, id: &str) -> Result<()> {
    RECEIPTS.with_borrow_mut(|state| state.append("confirmed", kind, org, id)).map_err(|err| {
        message(format!("Created {kind} org={org:?} id={id:?}, but could not save the receipt: {err}. Inspect Grafana before retrying."))
    })
}

pub(crate) fn finish_receipts(success: bool) {
    if let Some((file, path)) = RECEIPTS.take().file {
        drop(file);
        if success {
            if let Err(err) = fs::remove_file(&path) {
                eprintln!("Could not remove creation journal {path:?}: {err}");
            }
        } else {
            eprintln!("Check confirmed creations in {path:?}. An intent without confirmation has unknown outcome. Verify it in Grafana before retrying or removing anything.");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creation_list_survives_failure_but_not_success() {
        let root = tempfile::tempdir().unwrap();
        for success in [false, true] {
            let (file, path) = create_file(root.path()).unwrap();
            RECEIPTS.with_borrow_mut(|s| s.file = Some((file, path.clone())));
            set_origin("https://example.invalid");
            begin_creation("dashboard", "1", "a\nb").unwrap();
            record_created("dashboard", "1", "a\nb").unwrap();
            begin_creation("team", "2", "row:1").unwrap();
            if success {
                record_created("team", "2", "42").unwrap();
            }
            let text = fs::read_to_string(&path).unwrap();
            let rows: Vec<serde_json::Value> = text
                .lines()
                .map(|line| serde_json::from_str(line).unwrap())
                .collect();
            assert_eq!(rows.len(), if success { 4 } else { 3 });
            assert_eq!(rows[0]["id"], "a\nb");
            assert_eq!(rows[0]["op"], rows[1]["op"]);
            assert_eq!(rows[1]["state"], "confirmed");
            assert_eq!(rows[2]["op"], 2);
            assert_eq!(rows[2]["state"], "intent");
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                assert_eq!(path.metadata().unwrap().permissions().mode() & 0o077, 0);
            }
            finish_receipts(success);
            assert_eq!(path.exists(), !success);
        }
    }

    #[cfg(unix)]
    #[test]
    fn journal_rejects_link_and_shared_directory() {
        use std::os::unix::fs::{symlink, PermissionsExt};
        let root = tempfile::tempdir().unwrap();
        let other = tempfile::tempdir().unwrap();
        let app = root.path().join("grafana-util");
        symlink(other.path(), &app).unwrap();
        assert!(create_file(root.path()).is_err());
        assert!(!other.path().join("imports").exists());
        fs::remove_file(&app).unwrap();
        let imports = app.join("imports");
        fs::create_dir_all(&imports).unwrap();
        fs::set_permissions(&imports, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(create_file(root.path()).is_err());
    }
}
