//! `detach`'s words, its handler, and the lines it prints.
//!
//! The words are read before anything else (`Composition/Front` step 2): a help request
//! anywhere before `--` is answered without locating, and a misuse is reported after the
//! locate run and the unattached refusal. `detach` is no command G6 covers: the sequence
//! gives it neither the starting region of step (6) nor the settle of step (8), whatever
//! it returns (R3).

use std::path::Path;

use super::help;
use super::lines::{self, Level};
use super::outcome::{self, Outcome};
use crate::attachment::{self, NotDetached, NotRemoved};
use crate::bytes;
use crate::keeper::NotDeleted;
use crate::runner::locate::Workspace;

/// What `detach`'s words ask for.
#[derive(Debug, PartialEq, Eq)]
pub enum Asked {
    /// `-h` or `--help` before `--`.
    Help,
    /// Detach, with `--force` or without.
    Detach { force: bool },
    /// Not `detach [--force]`: the fault, which names nothing typed.
    Misused(&'static [u8]),
}

const AN_OPTION: &[u8] = b"'git dupe detach' takes no option but --force";
const AN_OPERAND: &[u8] =
    b"'git dupe detach' takes no operand: it detaches the repository it is run in";

/// Reads `detach [--force]`: `--force` as written, given once or more, and nothing else;
/// `--` ends the options, and nothing may follow.
pub fn read(words: &[Vec<u8>]) -> Asked {
    if help::requested(words) {
        return Asked::Help;
    }
    let end_of_options = words
        .iter()
        .position(|word| word.as_slice() == b"--")
        .unwrap_or(words.len());
    let (options, after) = words.split_at(end_of_options);
    if after.len() > 1 {
        return Asked::Misused(AN_OPERAND);
    }
    let mut force = false;
    for word in options {
        match word.as_slice() {
            b"--force" => force = true,
            option if option.starts_with(b"-") => return Asked::Misused(AN_OPTION),
            _ => return Asked::Misused(AN_OPERAND),
        }
    }
    Asked::Detach { force }
}

/// The handler: deletes the region, writes the warnings while the private repository
/// still stands, then removes it, and ends with one `hint:` counting the paths the
/// warnings named as now visible, where they named any.
pub fn run(workspace: &Workspace, force: bool) -> Outcome {
    let leaving = match attachment::detach(workspace, force) {
        Ok(leaving) => leaving,
        Err(not_detached) => return refuse(not_detached),
    };
    if let Some(failed) = &leaving.unlisted {
        lines::write(
            Level::Warning,
            &[
                b"cannot list the private repository (",
                &failed.cause()[..],
                b"); the paths asked about are .gitdupe, the paths it lists, and those of \
                  the managed region",
            ]
            .concat(),
        );
    }
    for warning in &leaving.removed.warnings {
        lines::write(Level::Warning, warning);
    }
    let visible = leaving.removed.visible;
    match leaving.remove() {
        Ok(()) => {
            if visible > 0 {
                lines::write(Level::Hint, &now_visible(visible));
            }
            Outcome::Answered
        }
        Err(NotRemoved::TooLong(count)) => outcome::list_too_long(count),
        Err(NotRemoved::Killed(failed)) => outcome::failed(failed),
        Err(NotRemoved::Failed(path, cause)) => outcome::refuse(
            &[
                b"cannot remove ",
                bytes::of(path.as_os_str()),
                b": ",
                cause.to_string().as_bytes(),
                b"; the managed region is deleted; run 'git dupe detach --force' to finish",
            ]
            .concat(),
        ),
    }
}

/// The closing `hint:`: how many formerly hidden paths the warnings above named as
/// visible, which a public `git add -A` would now stage. It counts only what was named: a
/// path the question could not answer for may be visible too.
fn now_visible(count: usize) -> Vec<u8> {
    let (paths, are, them) = match count {
        1 => ("path", "is", "it"),
        _ => ("paths", "are", "them"),
    };
    format!(
        "{count} formerly hidden {paths} named above {are} now visible to public Git; \
         check 'git status' before 'git add -A' stages {them}"
    )
    .into_bytes()
}

fn refuse(not_detached: NotDetached) -> Outcome {
    let line = match not_detached {
        NotDetached::RegionBeyondALink(link) => beyond_a_link(&link),
        NotDetached::Uncommitted => b"the private repository has changes not committed, \
            which detaching would lose; commit them, or run 'git dupe detach --force' to \
            remove them with it"
            .to_vec(),
        NotDetached::Unpushed { remote_configured } => unpushed_line(remote_configured).to_vec(),
        NotDetached::Unreadable(failed) => [
            b"the private repository cannot be read (",
            &failed.cause()[..],
            b"); run 'git dupe init' to complete what an interrupted init left, or \
              'git dupe detach --force' to remove it",
        ]
        .concat(),
        NotDetached::Stopped(failed) => return outcome::failed(failed),
        NotDetached::NotDeleted(not_deleted) => region_stands(not_deleted),
    };
    outcome::refuse(&line)
}

/// The refusal while private commits exist on no remote-tracking branch (G3).
fn unpushed_line(remote_configured: bool) -> &'static [u8] {
    if remote_configured {
        b"a private commit on a branch, tag, stash entry, or detached HEAD is on no \
          remote-tracking branch, and detaching would lose it; run \
          'git dupe push <remote> <branch>' (or 'git dupe push' on that branch) for a \
          branch, 'git dupe push <remote> <tag>~0:refs/heads/<name>' for a tag's commit \
          (and 'refs/tags/<tag>' to keep the tag itself), \
          'git dupe push <remote> HEAD:refs/heads/<name>' for a detached HEAD, or \
          'git dupe stash pop' (then commit and push) or 'git dupe stash drop' for an \
          entry of 'git dupe stash list', or run 'git dupe detach --force' to remove it \
          with the private repository"
    } else {
        b"no remote is configured to keep the private commits (on a branch, tag, stash \
          entry, or detached HEAD), and detaching would lose them; add a private remote \
          and push them (or drop entries of 'git dupe stash list' with \
          'git dupe stash drop'), or run 'git dupe detach --force' to remove them with \
          the private repository"
    }
}

/// The refusal while the region could not be deleted, and stands as it was.
fn region_stands(not_deleted: NotDeleted) -> Vec<u8> {
    match not_deleted {
        NotDeleted::BeyondALink(link) => beyond_a_link(&link),
        NotDeleted::Failed { file, cause } => [
            b"cannot delete the managed region of ",
            bytes::of(file.as_os_str()),
            b": ",
            cause.to_string().as_bytes(),
            b"; nothing is detached",
        ]
        .concat(),
        NotDeleted::NotLocked { file, cause } => [
            b"cannot take the lock on ",
            bytes::of(file.as_os_str()),
            b" to delete the managed region: ",
            cause.to_string().as_bytes(),
            b"; nothing is detached",
        ]
        .concat(),
    }
}

/// The refusal while the region stands beyond a link at `.git/info` (G3).
fn beyond_a_link(link: &Path) -> Vec<u8> {
    [
        bytes::of(link.as_os_str()),
        b" is a symbolic link, and the managed region in the file read through it cannot \
          be deleted there; make .git/info a directory again, then detach",
    ]
    .concat()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keeper::RegionKept;

    fn words(words: &[&str]) -> Vec<Vec<u8>> {
        words.iter().map(|word| word.as_bytes().to_vec()).collect()
    }

    #[test]
    fn detach_reads_force_as_written_and_nothing_else() {
        let detach = |force| Asked::Detach { force };
        assert_eq!(read(&words(&[])), detach(false));
        assert_eq!(read(&words(&["--"])), detach(false));
        assert_eq!(read(&words(&["--force"])), detach(true));
        assert_eq!(read(&words(&["--force", "--"])), detach(true));
        assert_eq!(read(&words(&["--force", "--force"])), detach(true));
    }

    #[test]
    fn any_other_word_is_a_misuse() {
        for (misuse, fault) in [
            (&["x"][..], AN_OPERAND),
            (&[""], AN_OPERAND),
            (&["--force", "x"], AN_OPERAND),
            (&["--", "x"], AN_OPERAND),
            (&["--", "--force"], AN_OPERAND),
            (&["--", "-h"], AN_OPERAND),
            (&["-f"], AN_OPTION),
            (&["--forc"], AN_OPTION),
            (&["--force=yes"], AN_OPTION),
            (&["--no-force"], AN_OPTION),
            (&["-"], AN_OPTION),
            (&["x", "--force"], AN_OPERAND),
        ] {
            assert_eq!(read(&words(misuse)), Asked::Misused(fault), "{misuse:?}");
        }
    }

    #[test]
    fn a_region_whose_lock_cannot_be_taken_stands_and_names_the_lock() {
        // No common Git directory for the lock file: the keeper's deletion stops before
        // anything else, and the refusal names the lock file and its cause, not the exclude
        // file.
        let root = std::env::temp_dir().join(format!("git-dupe-unlocked-{}", std::process::id()));
        let workspace = Workspace::at_root(&root);
        let Err(RegionKept::Deletion(not_deleted)) = crate::keeper::remove(&workspace, None) else {
            panic!("the region was deleted without its lock");
        };
        let line = region_stands(not_deleted);
        let expected = [b"cannot take the lock on ", bytes::of(root.as_os_str())].concat();
        let names_the_region = line
            .windows(30)
            .any(|window| window == b" to delete the managed region:");
        assert!(
            line.starts_with(&expected)
                && names_the_region
                && line.ends_with(b"; nothing is detached"),
            "{}",
            line.escape_ascii()
        );
        assert!(!root.exists());
    }

    #[test]
    fn unpushed_refusal_names_remedies_that_clear_remote_tracking_check() {
        let line = unpushed_line(true);
        assert!(!line.contains(&b'\n'));
        for part in [
            &b"no remote-tracking branch"[..],
            b"'git dupe push <remote> <branch>'",
            b"'git dupe push'",
            b"'git dupe push <remote> <tag>~0:refs/heads/<name>'",
            b"'refs/tags/<tag>'",
            b"'git dupe push <remote> HEAD:refs/heads/<name>'",
            b"'git dupe stash pop'",
            b"'git dupe stash drop'",
            b"'git dupe stash list'",
            b"'git dupe detach --force'",
        ] {
            assert!(
                line.windows(part.len()).any(|window| window == part),
                "missing {}: {}",
                String::from_utf8_lossy(part),
                String::from_utf8_lossy(line)
            );
        }
        let no_remote = unpushed_line(false);
        assert!(!no_remote.contains(&b'\n'));
        for part in [
            &b"no remote is configured"[..],
            b"stash entry",
            b"detached HEAD",
            b"'git dupe stash list'",
            b"'git dupe stash drop'",
            b"'git dupe detach --force'",
        ] {
            assert!(
                no_remote.windows(part.len()).any(|window| window == part),
                "missing {}: {}",
                String::from_utf8_lossy(part),
                String::from_utf8_lossy(no_remote)
            );
        }
    }

    #[test]
    fn a_help_request_anywhere_before_the_end_of_options_decides() {
        for request in [
            &["-h"][..],
            &["--help"],
            &["--force", "--help"],
            &["x", "-h"],
            &["-f", "-h", "--", "y"],
        ] {
            assert_eq!(read(&words(request)), Asked::Help, "{request:?}");
        }
    }
}
