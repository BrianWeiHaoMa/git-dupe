//! `detach` after its words: its refusals, the region's deletion, and the removal of the
//! private repository, in the order `State` "`detach`" fixes (G3, `Holds/G3`).
//!
//! 1. A region that stands beyond a symbolic link at `.git/info` refuses, with or without
//!    `--force`, before any run, because no write can delete it there.
//! 2. Without `--force`, the private runs and `lstat` checks decide, each run from the
//!    root, its standard error Git's and its output captured: `--no-optional-locks status`,
//!    so that the private index is left as it was (S8); `lstat` of a stopped rebase's
//!    `autostash` (`rebase-merge/autostash` when `rebase-merge` is a directory, or
//!    `rebase-apply/autostash` when `rebase-apply` is a directory holding a file
//!    `rebasing`) and of a pending merge autostash (`MERGE_AUTOSTASH` regular file, else
//!    `show-ref --verify -q MERGE_AUTOSTASH` for `reftable` storage, S12); `stash list
//!    --encoding=UTF-8 --format=%H`, each line validated as 40 or 64 lowercase ASCII hex
//!    digits (R5, S12); `rev-parse -q --verify HEAD`, whose exit 1 is an unborn `HEAD`;
//!    `config`, whose exit status alone says whether a remote is configured; and
//!    `--no-replace-objects rev-list`, with `GIT_GRAFT_FILE` set to `/dev/null` and Git's
//!    advice on grafts off, fed the stash hashes and `HEAD`'s byte for byte, with
//!    `--not --remotes` only where a remote is configured, so that it walks the history as
//!    stored, a replace ref and a grafts file set aside. A failing run, an unreadable
//!    state check, or a malformed stash hash line is a private repository that cannot be
//!    read, and refuses; a run killed by a signal ends the command with 128 plus its
//!    number. Nothing has changed.
//! 3. The hidden paths: `.gitdupe` and the private listing. Under `--force` a listing that
//!    fails other than by a signal leaves them to the keeper's `remove`, from `.gitdupe` on
//!    disk and the region; without it, it refuses as step 2 does.
//! 4. and 5. The keeper's `remove` lists what public Git tracks under the hidden paths,
//!    deletes the region, and asks what public Git now sees. A listing killed by a signal
//!    ends the command with 128 plus its number, and one that fits on no command line
//!    refuses, each with nothing changed.
//! 6. The caller writes the warnings, while the private index still stands, so that a kill
//!    in the removal cannot leave the privately tracked files named nowhere.
//! 7. `Leaving::remove` removes this worktree's private repository, the one deletion
//!    git-dupe makes of its own (R8). A region that could not be deleted keeps it, and so do a question whose list
//!    did not fit and a question killed by a signal, which ends the command with 128 plus
//!    its number: attached, its region deleted, as a kill after step 4 leaves it.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use super::step;
use crate::keeper::{self, Answered, Failed, NotDeleted, RegionKept};
use crate::runner::locate::Workspace;
use crate::runner::{Against, End, Run};

/// Why `detach` left the workspace attached.
pub enum NotDetached {
    /// `.git/info` is a symbolic link, at this path, and the file read through it holds
    /// the region. Nothing ran.
    RegionBeyondALink(PathBuf),
    /// Git's status of the private repository reports a change not committed.
    Uncommitted,
    /// A stopped private rebase holds an unapplied autostash (`rebase-merge/autostash` or
    /// `rebase-apply/autostash` beside `rebase-apply/rebasing`).
    PendingRebaseAutostash,
    /// A paused private merge or squash holds an unapplied autostash (`MERGE_AUTOSTASH`),
    /// with `merge_standing` true while `MERGE_HEAD` stands on disk.
    PendingMergeAutostash { merge_standing: bool },
    /// A commit on a private branch, tag, or stash entry, or the commit `HEAD` names, is on
    /// no remote-tracking branch in the history as stored; with no remote configured, a
    /// commit at all.
    Unpushed { remote_configured: bool },
    /// A run that decides, or the private listing, failed or gave an unreadable answer:
    /// the private repository cannot be read. Git's message, where it gave one, is already
    /// on standard error.
    Unreadable(Failed),
    /// An `lstat` state check failed unexpectedly or found a non-regular entry where a
    /// sequencer or pseudoref file was expected.
    UnreadablePath(PathBuf, String),
    /// A run was killed by a signal, or the public listing fits on no command line, and the
    /// command ends as that says. Nothing has changed.
    Stopped(Failed),
    /// The region could not be deleted, and stands as it was.
    NotDeleted(NotDeleted),
}

/// Outcome of checking whether `MERGE_AUTOSTASH` stands in a private repository (`Holds/G3`,
/// `Holds/G19`, S12): one home shared by `detach` and passthrough `advice`.
pub enum MergeAutostash {
    /// Regular file `<private>/MERGE_AUTOSTASH` by `lstat`, or `git show-ref --verify -q
    /// MERGE_AUTOSTASH` exited 0 (for `reftable` storage).
    Present,
    /// Absent on disk and `show-ref` exited 1.
    Absent,
    /// Unexpected `lstat` failure, non-regular entry at `MERGE_AUTOSTASH`, or failing
    /// `show-ref` run.
    Failed(AutostashProbeError),
}

/// Why an autostash state check could not determine presence or absence.
pub enum AutostashProbeError {
    Git(Failed),
    Path(PathBuf, String),
}

/// A workspace whose region is deleted and whose private repository still stands.
pub struct Leaving {
    /// Under `--force`, why the private repository could not be listed: the hidden paths
    /// asked about were then `.gitdupe`, the paths it lists, and the region's.
    pub unlisted: Option<Failed>,
    /// The region's deletion and the exposure question: the warnings, in order, how many
    /// of them name a path as now visible, and the count of a list that did not fit (G23).
    pub removed: Answered,
    private_directory: PathBuf,
}

/// Why the private repository still stands after the region was deleted.
pub enum NotRemoved {
    /// The exposure question's list of this many paths did not fit on one command line:
    /// nothing is removed while what public Git sees is unknown.
    TooLong(usize),
    /// The exposure question's run was killed by a signal, and the command ends as it did.
    Killed(Failed),
    /// The removal failed at this path, part of the private repository perhaps gone.
    Failed(PathBuf, io::Error),
}

/// Steps 1 to 5 of `detach`, with or without `force`.
pub fn detach(workspace: &Workspace, force: bool) -> Result<Leaving, NotDetached> {
    if let Some(link) = keeper::region_beyond_a_link(workspace) {
        return Err(NotDetached::RegionBeyondALink(link));
    }
    if !force {
        decide(workspace)?;
    }
    let (hidden, unlisted) = match keeper::hidden(workspace) {
        Ok(hidden) => (Some(hidden), None),
        Err(failed @ Failed::Exited(End::Signal(_))) => return Err(NotDetached::Stopped(failed)),
        Err(failed) if force => (None, Some(failed)),
        Err(failed) => return Err(NotDetached::Unreadable(failed)),
    };
    let removed =
        keeper::remove(workspace, hidden.as_ref().map(|hidden| &hidden.paths)).map_err(|kept| {
            match kept {
                RegionKept::Listing(failed) => NotDetached::Stopped(failed),
                RegionKept::Deletion(not_deleted) => NotDetached::NotDeleted(not_deleted),
            }
        })?;
    Ok(Leaving {
        unlisted,
        removed,
        private_directory: workspace.private_directory(),
    })
}

impl Leaving {
    /// Step 7: removes the private repository recursively, once the warnings are written.
    pub fn remove(self) -> Result<(), NotRemoved> {
        if let Some(count) = self.removed.refused {
            return Err(NotRemoved::TooLong(count));
        }
        if let Some(killed) = self.removed.killed {
            return Err(NotRemoved::Killed(killed));
        }
        // A file another process holds open without delete sharing can stop this partway on
        // Windows (S24): the failure names it, and `detach --force` removes the rest.
        fs::remove_dir_all(&self.private_directory)
            .map_err(|cause| NotRemoved::Failed(self.private_directory, cause))
    }
}

/// Step 2: whether the private repository holds work that exists nowhere else.
fn decide(workspace: &Workspace) -> Result<(), NotDetached> {
    let private = workspace.private_directory();
    let root = workspace.root();
    let run = |words: &[&str]| {
        Run::private(&private, root, words.iter().copied())
            .from(root)
            .capture_output()
    };
    let no_optional_locks = ["--no-optional-locks"];
    let history_as_stored = [
        "--no-replace-objects",
        "-c",
        "advice.graftFileDeprecated=false",
    ];

    let status =
        run(&["status", "--porcelain", "-z", "--untracked-files=no"]).prefixed(no_optional_locks);
    if !step(status, &[0]).map_err(unreadable)?.stdout.is_empty() {
        return Err(NotDetached::Uncommitted);
    }
    if rebase_autostash_stands(&private).map_err(probe_error)? {
        return Err(NotDetached::PendingRebaseAutostash);
    }
    match merge_autostash(Against::Private {
        git_directory: &private,
        root,
    }) {
        MergeAutostash::Present => {
            let merge_standing = merge_head_stands(&private).unwrap_or(false);
            return Err(NotDetached::PendingMergeAutostash { merge_standing });
        }
        MergeAutostash::Absent => {}
        MergeAutostash::Failed(err) => return Err(probe_error(err)),
    }
    // Force UTF-8 so `i18n.logOutputEncoding` (e.g. UTF-16LE) cannot inject NULs into the
    // hash stream fed to `rev-list --stdin`, and validate each hash line strictly (`Holds/G3`,
    // R5, S12).
    let mut commits = step(
        run(&["stash", "list", "--encoding=UTF-8", "--format=%H"]),
        &[0],
    )
    .map_err(unreadable)?
    .stdout;
    if !valid_stash_hashes(&commits) {
        return Err(NotDetached::Unreadable(Failed::Unreadable));
    }
    // `HEAD`'s commit is fed because, detached, it is on no branch or tag that `--branches`
    // and `--tags` reach; exit 1, with nothing printed, is an unborn `HEAD`, which names
    // no commit and adds nothing (S12).
    let head = step(run(&["rev-parse", "-q", "--verify", "HEAD"]), &[0, 1]).map_err(unreadable)?;
    if head.end == End::Code(0) {
        commits.extend(head.stdout);
    }
    // A remote with a `pushurl` and no `url` is one Git lists, and so is configured (G3).
    let remotes = run(&[
        "config",
        "-z",
        "--get-regexp",
        r"^remote\..*\.(url|pushurl)$",
    ]);
    let remote_configured = step(remotes, &[0, 1]).map_err(unreadable)?.end == End::Code(0);
    let mut words = vec!["rev-list", "-n", "1", "--branches", "--tags", "--stdin"];
    // With no remote configured every commit counts, whatever stale remote-tracking refs
    // remain (`Holds/G3`).
    if remote_configured {
        words.extend(["--not", "--remotes"]);
    }
    // A replace ref and a grafts file, `info/grafts`, graft or substitute commits in this
    // repository's view alone, and a remote holds the history as stored, so the walk
    // follows the parents as stored: the global option, which leaves a grafts file in
    // force, stands before the command word, where `rev-list` would refuse it, and the
    // grafts file Git reads instead is `/dev/null`, empty. Git advises that grafts are
    // deprecated whenever it opens a grafts file, `/dev/null` too, and that advice, which
    // names plain `git` commands, is off for this run (`Holds/G3`, S12).
    let walk = run(&words)
        .prefixed(history_as_stored)
        .variable("GIT_GRAFT_FILE", "/dev/null")
        .feed(commits);
    let found = step(walk, &[0]).map_err(unreadable)?;
    if !found.stdout.is_empty() {
        return Err(NotDetached::Unpushed { remote_configured });
    }
    Ok(())
}

/// A deciding run that failed: killed by a signal, or a private repository that cannot be
/// read.
fn unreadable(failed: Failed) -> NotDetached {
    match failed {
        Failed::Exited(End::Signal(_)) => NotDetached::Stopped(failed),
        failed => NotDetached::Unreadable(failed),
    }
}

fn probe_error(err: AutostashProbeError) -> NotDetached {
    match err {
        AutostashProbeError::Git(failed) => unreadable(failed),
        AutostashProbeError::Path(path, cause) => NotDetached::UnreadablePath(path, cause),
    }
}

fn is_absent(err: &io::Error) -> bool {
    matches!(
        err.kind(),
        io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
    )
}

/// Checks whether a stopped private rebase holds an unapplied `autostash` file (`Holds/G3`,
/// S12): `rebase-merge/autostash` when `rebase-merge` is a directory, or
/// `rebase-apply/autostash` when `rebase-apply` is a directory holding a regular file
/// `rebasing`. Unexpected `lstat` failures or non-regular `autostash` entries return `Err`
/// so `detach` without `--force` refuses as unreadable rather than authorizing removal.
fn rebase_autostash_stands(private: &Path) -> Result<bool, AutostashProbeError> {
    let rebase_merge = private.join("rebase-merge");
    match fs::symlink_metadata(&rebase_merge) {
        Ok(meta) if meta.is_dir() => {
            if regular_file_or_absent(&rebase_merge.join("autostash"))? {
                return Ok(true);
            }
        }
        Ok(_) => {}
        Err(err) if is_absent(&err) => {}
        Err(err) => return Err(AutostashProbeError::Path(rebase_merge, err.to_string())),
    }
    let rebase_apply = private.join("rebase-apply");
    match fs::symlink_metadata(&rebase_apply) {
        Ok(meta) if meta.is_dir() => {
            let rebasing = rebase_apply.join("rebasing");
            match fs::symlink_metadata(&rebasing) {
                Ok(meta) if meta.is_file() => {
                    regular_file_or_absent(&rebase_apply.join("autostash"))
                }
                Ok(_) => Ok(false),
                Err(err) if is_absent(&err) => Ok(false),
                Err(err) => Err(AutostashProbeError::Path(rebasing, err.to_string())),
            }
        }
        Ok(_) => Ok(false),
        Err(err) if is_absent(&err) => Ok(false),
        Err(err) => Err(AutostashProbeError::Path(rebase_apply, err.to_string())),
    }
}

fn regular_file_or_absent(path: &Path) -> Result<bool, AutostashProbeError> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_file() => Ok(true),
        Ok(_) => Err(AutostashProbeError::Path(
            path.to_path_buf(),
            "not a regular file".into(),
        )),
        Err(err) if is_absent(&err) => Ok(false),
        Err(err) => Err(AutostashProbeError::Path(
            path.to_path_buf(),
            err.to_string(),
        )),
    }
}

/// Whether `MERGE_AUTOSTASH` stands in the private repository `against` names (`Holds/G3`,
/// `Holds/G19`, S12): checks `lstat` on `<private>/MERGE_AUTOSTASH` (a regular file) first
/// so `files` ref storage needs no Git run when present (and Git 2.43.0 works where
/// `show-ref` does not resolve root pseudorefs), then falls back to `git show-ref --verify
/// -q MERGE_AUTOSTASH` when `lstat` finds nothing there (for Git 2.54+ `reftable` storage).
pub fn merge_autostash(against: Against) -> MergeAutostash {
    let Some(git_directory) = against.private_repository() else {
        return MergeAutostash::Failed(AutostashProbeError::Git(Failed::Unreadable));
    };
    match regular_file_or_absent(&git_directory.join("MERGE_AUTOSTASH")) {
        Ok(true) => return MergeAutostash::Present,
        Err(err) => return MergeAutostash::Failed(err),
        Ok(false) => {}
    }
    let mut run =
        Run::against(against, ["show-ref", "--verify", "-q", "MERGE_AUTOSTASH"]).capture_output();
    if let Against::Private { root, .. } = against {
        run = run.from(root);
    }
    match run.start() {
        Ok(finished) if finished.end == End::Code(0) => MergeAutostash::Present,
        Ok(finished) if finished.end == End::Code(1) => MergeAutostash::Absent,
        Ok(finished) => {
            MergeAutostash::Failed(AutostashProbeError::Git(Failed::Exited(finished.end)))
        }
        Err(failure) => {
            MergeAutostash::Failed(AutostashProbeError::Git(Failed::NotStarted(failure)))
        }
    }
}

/// Whether `<git_directory>/MERGE_HEAD` is a regular file by `lstat` (S12: Git writes
/// `MERGE_HEAD` on disk under both `files` and `reftable` ref storage while a merge stands,
/// and omits it under `--squash`).
pub fn merge_head_stands(git_directory: &Path) -> Result<bool, io::Error> {
    match fs::symlink_metadata(git_directory.join("MERGE_HEAD")) {
        Ok(meta) => Ok(meta.is_file()),
        Err(err) if is_absent(&err) => Ok(false),
        Err(err) => Err(err),
    }
}

/// Whether `output` is the hash-line output of `git stash list --encoding=UTF-8 --format=%H`
/// (`Holds/G3`, R5, S12): empty when no stash exists, or one or more LF-terminated lines
/// each holding 40 (SHA-1) or 64 (SHA-256) lowercase ASCII hexadecimal digits.
fn valid_stash_hashes(output: &[u8]) -> bool {
    if output.is_empty() {
        return true;
    }
    let Some(body) = output.strip_suffix(b"\n") else {
        return false;
    };
    body.split(|&byte| byte == b'\n').all(|line| {
        matches!(line.len(), 40 | 64)
            && line
                .iter()
                .all(|&byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
    })
}

#[cfg(test)]
mod tests;
