//! `detach` after its words: its refusals, the region's deletion, and the removal of the
//! private repository, in the order `State` "`detach`" fixes (G3, `Holds/G3`).
//!
//! 1. A region that stands beyond a symbolic link at `.git/info` refuses, with or without
//!    `--force`, before any run, because no write can delete it there.
//! 2. Without `--force`, the private runs decide, each from the root, its standard error
//!    Git's and its output captured: `--no-optional-locks status`, so that the private
//!    index is left as it was (S8); `stash list`; `rev-parse -q --verify HEAD`, whose exit
//!    1 is an unborn `HEAD`; `config`, whose exit status alone says whether a remote is
//!    configured; and `--no-replace-objects rev-list`, with `GIT_GRAFT_FILE` set to
//!    `/dev/null` and Git's advice on grafts off, fed the stash hashes and `HEAD`'s byte
//!    for byte, with `--not --remotes` only where a remote is configured, so that it walks
//!    the history as stored, a replace ref and a grafts file set aside. Whether an answer
//!    is empty is all that is read of it. A run that fails, or does not start, is a
//!    private repository that cannot be read, and refuses; one killed by a signal ends the
//!    command with 128 plus its number. Nothing has changed.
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
use std::path::PathBuf;

use super::step;
use crate::keeper::{self, Answered, Failed, NotDeleted, RegionKept};
use crate::runner::locate::Workspace;
use crate::runner::{End, Run};

/// Why `detach` left the workspace attached.
pub enum NotDetached {
    /// `.git/info` is a symbolic link, at this path, and the file read through it holds
    /// the region. Nothing ran.
    RegionBeyondALink(PathBuf),
    /// Git's status of the private repository reports a change not committed.
    Uncommitted,
    /// A commit on a private branch, tag, or stash entry, or the commit `HEAD` names, is on
    /// no remote-tracking branch in the history as stored; with no remote configured, a
    /// commit at all.
    Unpushed { remote_configured: bool },
    /// A run that decides, or the private listing, failed: the private repository cannot
    /// be read. Git's message, where it gave one, is already on standard error.
    Unreadable(Failed),
    /// A run was killed by a signal, or the public listing fits on no command line, and the
    /// command ends as that says. Nothing has changed.
    Stopped(Failed),
    /// The region could not be deleted, and stands as it was.
    NotDeleted(NotDeleted),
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
    let mut commits = step(run(&["stash", "list", "--format=%H"]), &[0])
        .map_err(unreadable)?
        .stdout;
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

#[cfg(test)]
mod tests {
    use super::*;

    /// A directory of the test's own below the system's temporary one, removed after.
    struct Scratch(PathBuf);

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn leaving(private_directory: PathBuf, refused: Option<usize>) -> Leaving {
        Leaving {
            unlisted: None,
            removed: Answered {
                warnings: Vec::new(),
                visible: 0,
                refused,
                killed: None,
            },
            private_directory,
        }
    }

    #[test]
    fn nothing_is_removed_while_what_public_git_sees_is_unknown() {
        let scratch =
            Scratch(std::env::temp_dir().join(format!("git-dupe-detach-{}", std::process::id())));
        let private = scratch.0.join("dupe");
        fs::create_dir_all(private.join("objects")).unwrap();
        assert!(matches!(
            leaving(private.clone(), Some(3)).remove(),
            Err(NotRemoved::TooLong(3))
        ));
        assert!(private.join("objects").is_dir());
        let mut killed = leaving(private.clone(), None);
        killed.removed.killed = Some(Failed::Exited(End::Signal(15)));
        assert!(matches!(
            killed.remove(),
            Err(NotRemoved::Killed(Failed::Exited(End::Signal(15))))
        ));
        assert!(private.join("objects").is_dir());

        assert!(leaving(private.clone(), None).remove().is_ok());
        assert!(!private.exists());
        // A removal that fails names the path it was asked to remove.
        match leaving(private.clone(), None).remove() {
            Err(NotRemoved::Failed(path, _)) => assert_eq!(path, private),
            _ => panic!("removing nothing succeeded"),
        }
        assert!(scratch.0.is_dir());
    }
}
