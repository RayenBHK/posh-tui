use super::error::Result;
use super::shell_plan::{decode, shell_error, Operation, ShellTarget};
use super::storage::{atomic_write, digest, private_dir, stage, sync_parent};
use serde::{Deserialize, Serialize};
use std::fs::{self, File, OpenOptions};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

const LIMIT: usize = 10;

#[derive(Serialize, Deserialize)]
struct Record {
    operation: String,
    before: Option<String>,
    after: Option<String>,
    #[serde(default)]
    snapshot: Option<PathBuf>,
    #[serde(default)]
    mode: Option<u32>,
    #[serde(default)]
    theme_id: Option<super::themes::ThemeId>,
}

#[derive(Default, Serialize, Deserialize)]
struct History {
    version: u8,
    records: Vec<Record>,
    pending: Option<Record>,
}

pub struct Snapshot {
    pub bytes: Vec<u8>,
    pub destination: PathBuf,
    pub source: Option<PathBuf>,
    pub executable: PathBuf,
    pub executable_stamp: (u64, Option<std::time::SystemTime>),
}

pub struct ChangePlan {
    pub operation: Operation,
    pub target: ShellTarget,
    pub after: Option<Vec<u8>>,
    pub snapshot: Option<Snapshot>,
    pub label: String,
    pub consume: bool,
    pub notice: Option<String>,
    pub legacy: Option<(PathBuf, String)>,
    pub restore_mode: Option<u32>,
    pub theme_id: Option<super::themes::ThemeId>,
}

pub struct Outcome {
    pub changed: bool,
    pub warning: Option<String>,
}

fn dir(data: &Path, target: &ShellTarget) -> Result<PathBuf> {
    if !data.is_absolute() {
        return Err(shell_error(
            "No durable application data directory is available",
        ));
    }
    Ok(data
        .join("history")
        .join(digest(target.resolved.as_os_str().as_encoded_bytes())))
}

fn hash(bytes: Option<&[u8]>) -> Option<String> {
    bytes.map(digest)
}

fn load(root: &Path) -> Result<History> {
    let history: History = match fs::read(root.join("index.json")) {
        Ok(bytes) => serde_json::from_slice(&bytes)?,
        Err(e) if e.kind() == ErrorKind::NotFound => History {
            version: 1,
            ..History::default()
        },
        Err(e) => return Err(e.into()),
    };
    if history.version != 1 {
        return Err(shell_error("Unsupported shell recovery format"));
    }
    Ok(history)
}

fn save(root: &Path, history: &History) -> Result<()> {
    let path = root.join("index.json");
    atomic_write(&path, &serde_json::to_vec_pretty(history)?)?;
    sync_parent(&path)?;
    Ok(())
}

fn blob(root: &Path, hash: &str) -> Result<Vec<u8>> {
    if hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(shell_error("Invalid recovery checksum"));
    }
    let bytes = fs::read(root.join(hash))?;
    if digest(&bytes) != hash {
        return Err(shell_error("Recovery file checksum mismatch"));
    }
    decode(&bytes)?;
    Ok(bytes)
}

fn finish(history: &mut History, pending: Record) {
    if pending.operation == "undo" {
        history.records.pop();
    } else {
        history.records.push(pending);
        if history.records.len() > LIMIT {
            history.records.remove(0);
        }
    }
}

fn reconcile(history: &mut History, target: &ShellTarget) -> Result<bool> {
    let Some(pending) = history.pending.take() else {
        return Ok(false);
    };
    let current = hash(target.bytes.as_deref());
    if current == pending.after {
        finish(history, pending);
    } else if current != pending.before {
        return Err(shell_error("An interrupted shell edit conflicts with the current file. Inspect its recovery directory."));
    }
    Ok(true)
}

fn retain_blob(path: &Path, bytes: &[u8]) -> Result<()> {
    let identical = || -> Result<()> {
        if fs::symlink_metadata(path)?.is_file() && fs::read(path)? == bytes {
            Ok(())
        } else {
            Err(shell_error(format!(
                "Existing snapshot differs: {}",
                path.display()
            )))
        }
    };
    match fs::symlink_metadata(path) {
        Ok(_) => identical(),
        Err(e) if e.kind() == ErrorKind::NotFound => {
            match stage(path, bytes, None)?.persist_noclobber(path) {
                Ok(_) => Ok(sync_parent(path)?),
                Err(e) if e.error.kind() == ErrorKind::AlreadyExists => identical(),
                Err(e) => Err(e.error.into()),
            }
        }
        Err(e) => Err(e.into()),
    }
}

pub fn recover_pending(data: &Path, rc: &Path, dry_run: bool) -> Result<()> {
    if !data.is_absolute() {
        return Ok(());
    }
    let target = ShellTarget::read(rc)?;
    let root = dir(data, &target)?;
    let mut history = load(&root)?;
    if history.pending.is_none() {
        return Ok(());
    }
    if dry_run {
        reconcile(&mut history, &target)?;
        return Ok(());
    }
    let lock = HistoryLock(open_lock(&root.join(".lock"))?);
    lock.0
        .try_lock()
        .map_err(|e| shell_error(format!("Shell recovery is locked: {e}")))?;
    target.check()?;
    history = load(&root)?;
    if reconcile(&mut history, &target)? {
        save(&root, &history)?;
    }
    Ok(())
}

pub fn recorded_theme(data: &Path, target: &ShellTarget) -> Option<super::themes::ThemeId> {
    let root = dir(data, target).ok()?;
    let mut history = load(&root).ok()?;
    reconcile(&mut history, target).ok()?;
    let record = history.records.last()?;
    if record.after != hash(target.bytes.as_deref()) {
        return None;
    }
    let snapshot = record.snapshot.as_ref()?;
    let block = super::shell_plan::decode(target.bytes.as_deref()?).ok()?;
    let range = super::shell_plan::managed_range(block).ok()??;
    if !block[range].contains(snapshot.file_name()?.to_str()?) {
        return None;
    }
    record.theme_id.clone()
}

pub fn prepare_undo(plan: &mut ChangePlan, data: &Path) -> Result<()> {
    let root = dir(data, &plan.target)?;
    let mut history = load(&root)?;
    reconcile(&mut history, &plan.target)?;
    if let Some(record) = history.records.last() {
        if hash(plan.target.bytes.as_deref()) == record.after {
            plan.after = record
                .before
                .as_deref()
                .map(|h| blob(&root, h))
                .transpose()?;
            plan.restore_mode = record.mode;
            plan.consume = true;
            return Ok(());
        }
        plan.after =
            super::shell_plan::propose(plan.target.bytes.as_deref(), Operation::SoftRevert, None)?;
        if plan.after == plan.target.bytes {
            return Err(shell_error(
                "Shell file changed after the last operation. Its backup is preserved.",
            ));
        }
        plan.notice = Some("Shell file changed. This proposal removes only the managed block and preserves the backup.".into());
        return Ok(());
    }
    let mut adjacent = plan.target.logical.as_os_str().to_os_string();
    adjacent.push(".posh-tui.bak");
    let adjacent = PathBuf::from(adjacent);
    let bytes = match fs::read(&adjacent) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == ErrorKind::NotFound => {
            return Err(shell_error("No shell recovery record"))
        }
        Err(e) => return Err(e.into()),
    };
    decode(&bytes)?;
    plan.legacy = Some((adjacent, digest(&bytes)));
    plan.notice = Some(
        "Unverified legacy backup. Review all differences before replacing this shell file.".into(),
    );
    plan.after = Some(bytes);
    Ok(())
}

pub fn executable_stamp(path: &Path) -> Result<(u64, Option<std::time::SystemTime>)> {
    let meta = fs::metadata(path)?;
    Ok((meta.len(), meta.modified().ok()))
}

pub fn commit(plan: ChangePlan, data: &Path, dry_run: bool) -> Result<Outcome> {
    if dry_run || plan.target.bytes == plan.after {
        return Ok(Outcome {
            changed: false,
            warning: None,
        });
    }
    plan.target.check()?;
    plan.target.ensure_writable()?;
    let root = dir(data, &plan.target)?;
    private_dir(&root)?;
    let lock = HistoryLock(open_lock(&root.join(".lock"))?);
    lock.0
        .try_lock()
        .map_err(|e| shell_error(format!("Shell recovery is locked: {e}")))?;
    plan.target.check()?;
    let mut history = load(&root)?;
    if reconcile(&mut history, &plan.target)? {
        save(&root, &history)?;
    }
    if plan.consume
        && !history.records.last().is_some_and(|record| {
            record.after == hash(plan.target.bytes.as_deref())
                && record.before == hash(plan.after.as_deref())
        })
    {
        return Err(shell_error(
            "Recovery history changed. Open a fresh review.",
        ));
    }
    if let Some((path, expected)) = &plan.legacy {
        if digest(&fs::read(path)?) != *expected {
            return Err(shell_error("Legacy backup changed. Open a fresh review."));
        }
    }
    if let Some(snapshot) = &plan.snapshot {
        if executable_stamp(&snapshot.executable)? != snapshot.executable_stamp {
            return Err(shell_error("Oh My Posh changed. Open a fresh review."));
        }
        if let Some(source) = &snapshot.source {
            if fs::read(source)? != snapshot.bytes {
                return Err(shell_error("Theme source changed. Open a fresh review."));
            }
        }
        let parent = snapshot
            .destination
            .parent()
            .ok_or_else(|| shell_error("Missing snapshot directory"))?;
        private_dir(parent)?;
        retain_blob(&snapshot.destination, &snapshot.bytes)?;
    }
    if let Some(bytes) = &plan.target.bytes {
        retain_blob(&root.join(digest(bytes)), bytes)?;
    }
    #[cfg(unix)]
    let file_mode = {
        use std::os::unix::fs::PermissionsExt;
        plan.target
            .permissions
            .as_ref()
            .map(|permissions| permissions.mode())
    };
    #[cfg(not(unix))]
    let file_mode = None;
    let mut permissions = plan.target.permissions.clone();
    #[cfg(unix)]
    if let Some(mode) = plan.restore_mode {
        use std::os::unix::fs::PermissionsExt;
        permissions = Some(fs::Permissions::from_mode(mode));
    }
    let staged = plan
        .after
        .as_ref()
        .map(|bytes| stage(&plan.target.resolved, bytes, permissions))
        .transpose()?;
    #[cfg(unix)]
    if let (Some(staged), Some(owner)) = (&staged, plan.target.owner) {
        use std::os::unix::fs::MetadataExt;
        let meta = staged.as_file().metadata()?;
        if (meta.uid(), meta.gid()) != owner {
            return Err(shell_error(
                "Cannot preserve the shell file owner and group",
            ));
        }
    }

    history.pending = Some(Record {
        operation: if plan.consume {
            "undo"
        } else {
            plan.operation.title()
        }
        .into(),
        before: hash(plan.target.bytes.as_deref()),
        after: hash(plan.after.as_deref()),
        snapshot: plan.snapshot.map(|s| s.destination),
        mode: file_mode,
        theme_id: plan.theme_id,
    });
    save(&root, &history)?;
    plan.target.check()?;
    match staged {
        Some(staged) if plan.target.bytes.is_none() => {
            staged
                .persist_noclobber(&plan.target.resolved)
                .map_err(|e| e.error)?;
        }
        Some(staged) => {
            staged.persist(&plan.target.resolved).map_err(|e| e.error)?;
        }
        None => fs::remove_file(&plan.target.resolved)?,
    }

    let finalized = (|| -> Result<()> {
        sync_parent(&plan.target.resolved)?;
        let current = ShellTarget::read(&plan.target.logical)?;
        if current.resolved != plan.target.resolved || current.bytes != plan.after {
            return Err(shell_error("Shell file changed during verification"));
        }
        reconcile(&mut history, &current)?;
        save(&root, &history)?;
        prune_blobs(&root, &history)?;
        Ok(())
    })();
    Ok(Outcome {
        changed: true,
        warning: finalized
            .err()
            .map(|e| format!("Shell file was changed. Recovery record needs attention: {e}")),
    })
}

fn prune_blobs(root: &Path, history: &History) -> Result<()> {
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        if name.len() == 64
            && name.bytes().all(|byte| byte.is_ascii_hexdigit())
            && entry.file_type()?.is_file()
            && !history
                .records
                .iter()
                .chain(history.pending.iter())
                .any(|record| record.before.as_deref() == Some(name))
        {
            fs::remove_file(entry.path())?;
        }
    }
    Ok(())
}

struct HistoryLock(File);

impl Drop for HistoryLock {
    fn drop(&mut self) {
        // Release explicitly even if a concurrently spawned child inherited this
        // descriptor briefly between fork and exec.
        let _ = self.0.unlock();
    }
}

fn open_lock(path: &Path) -> std::io::Result<File> {
    let mut options = OpenOptions::new();
    options.read(true).write(true).create(true).truncate(false);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::shell_plan::propose;

    fn plan(path: &Path, operation: Operation) -> ChangePlan {
        let target = ShellTarget::read(path).unwrap();
        let after = if operation == Operation::Undo {
            None
        } else {
            propose(target.bytes.as_deref(), operation, Some("example init")).unwrap()
        };
        ChangePlan {
            operation,
            target,
            after,
            snapshot: None,
            label: operation.title().into(),
            consume: false,
            notice: None,
            legacy: None,
            restore_mode: None,
            theme_id: None,
        }
    }

    #[test]
    fn restart_and_undo_restore_absence_and_empty_files() {
        for initial in [
            None,
            Some(b"".as_slice()),
            Some(b"export KEEP=yes\r\n ".as_slice()),
        ] {
            let tmp = tempfile::tempdir().unwrap();
            let rc = tmp.path().join("fish/config.fish");
            if let Some(bytes) = initial {
                atomic_write(&rc, bytes).unwrap();
            }
            let data = tmp.path().join("data");
            assert!(
                commit(plan(&rc, Operation::Apply), &data, false)
                    .unwrap()
                    .changed
            );
            let mut undo = plan(&rc, Operation::Undo);
            prepare_undo(&mut undo, &data).unwrap();
            assert!(undo.consume);
            commit(undo, &data, false).unwrap();
            assert_eq!(ShellTarget::read(&rc).unwrap().bytes.as_deref(), initial);
            assert!(prepare_undo(&mut plan(&rc, Operation::Undo), &data).is_err());
        }
    }

    #[test]
    fn recovery_stack_reconciles_a_pending_write_and_checks_backup_integrity() {
        let root = tempfile::tempdir().unwrap();
        let rc = root.path().join(".bashrc");
        let data = root.path().join("data");
        fs::write(&rc, b"original\n").unwrap();
        let first = plan(&rc, Operation::Apply);
        let a = first.after.clone();
        commit(first, &data, false).unwrap();
        let mut second = plan(&rc, Operation::Apply);
        second.after = propose(
            second.target.bytes.as_deref(),
            Operation::Apply,
            Some("second init"),
        )
        .unwrap();
        let directory = dir(&data, &second.target).unwrap();
        let mut history = load(&directory).unwrap();
        let before = hash(second.target.bytes.as_deref());
        let after = hash(second.after.as_deref());
        retain_blob(
            &directory.join(before.as_ref().unwrap()),
            a.as_deref().unwrap(),
        )
        .unwrap();
        history.pending = Some(Record {
            operation: "Apply theme".into(),
            before,
            after,
            snapshot: None,
            mode: None,
            theme_id: None,
        });
        save(&directory, &history).unwrap();
        atomic_write(&rc, second.after.as_deref().unwrap()).unwrap();

        let mut undo = plan(&rc, Operation::Undo);
        prepare_undo(&mut undo, &data).unwrap();
        assert_eq!(undo.after, a);
        commit(undo, &data, false).unwrap();
        let mut undo = plan(&rc, Operation::Undo);
        let first = load(&directory).unwrap().records.pop().unwrap();
        let backup = directory.join(first.before.as_ref().unwrap());
        let original = fs::read(&backup).unwrap();
        fs::write(&backup, b"corrupt").unwrap();
        assert!(prepare_undo(&mut undo, &data).is_err());
        assert_eq!(fs::read(&rc).ok(), a);
        fs::write(backup, &original).unwrap();
        prepare_undo(&mut undo, &data).unwrap();
        assert!(commit(undo, &data, false).unwrap().changed);
        assert_eq!(fs::read(&rc).unwrap(), original);
    }

    #[cfg(unix)]
    #[test]
    fn preserves_symlink_and_mode_and_rejects_retargeting() {
        use std::os::unix::fs::{symlink, PermissionsExt};
        let root = tempfile::tempdir().unwrap();
        let rc = root.path().join(".bashrc");
        let first = root.path().join("dotfile");
        let second = root.path().join("other");
        fs::write(&first, "# first\n").unwrap();
        fs::set_permissions(&first, fs::Permissions::from_mode(0o640)).unwrap();
        fs::write(&second, "# second\n").unwrap();
        symlink(&first, &rc).unwrap();
        let data = root.path().join("data");
        commit(plan(&rc, Operation::Apply), &data, false).unwrap();
        assert_eq!(fs::read_link(&rc).unwrap(), first);
        assert_eq!(
            fs::metadata(&first).unwrap().permissions().mode() & 0o777,
            0o640
        );
        let stale = plan(&rc, Operation::SoftRevert);
        fs::remove_file(&rc).unwrap();
        symlink(&second, &rc).unwrap();
        assert!(commit(stale, &data, false).is_err());
        assert_eq!(fs::read_to_string(second).unwrap(), "# second\n");
    }

    #[test]
    fn a_noop_and_a_concurrent_lock_do_not_replace_recovery() {
        let root = tempfile::tempdir().unwrap();
        let rc = root.path().join(".bashrc");
        let data = root.path().join("data");
        commit(plan(&rc, Operation::Apply), &data, false).unwrap();
        let directory = dir(&data, &ShellTarget::read(&rc).unwrap()).unwrap();
        let index = directory.join("index.json");
        let original = fs::read(&index).unwrap();
        assert!(
            !commit(plan(&rc, Operation::Apply), &data, false)
                .unwrap()
                .changed
        );
        let lock = open_lock(&directory.join(".lock")).unwrap();
        lock.try_lock().unwrap();
        assert!(commit(plan(&rc, Operation::SoftRevert), &data, false).is_err());
        lock.unlock().unwrap();
        assert_eq!(fs::read(index).unwrap(), original);
    }

    #[test]
    fn conflict_preserves_changes_and_dry_run_creates_nothing() {
        let tmp = tempfile::tempdir().unwrap();
        let rc = tmp.path().join(".bashrc");
        let data = tmp.path().join("data");
        commit(plan(&rc, Operation::Apply), &data, true).unwrap();
        assert!(!rc.exists() && !data.exists());
        let stale = plan(&rc, Operation::Apply);
        fs::write(&rc, "# external\n").unwrap();
        assert!(commit(stale, &data, false).is_err());
        assert!(!data.exists());
        commit(plan(&rc, Operation::Apply), &data, false).unwrap();
        let mut updated = fs::read(&rc).unwrap();
        updated.extend_from_slice(b"export KEEP=yes\n");
        fs::write(&rc, updated).unwrap();
        let mut undo = plan(&rc, Operation::Undo);
        prepare_undo(&mut undo, &data).unwrap();
        assert!(!undo.consume && undo.notice.is_some());
        commit(undo, &data, false).unwrap();
        assert_eq!(
            fs::read_to_string(rc).unwrap(),
            "# external\nexport KEEP=yes\n"
        );
    }
}
