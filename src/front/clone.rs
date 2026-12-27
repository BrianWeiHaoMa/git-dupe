//! `clone`'s words, its handler, and the lines it prints around Git's own.
//!
//! The words are read before anything else (`Composition/Front` step 2): a help request
//! anywhere before `--` is answered without locating, and a misuse is reported after the
//! locate run, so that outside a repository Git's own message ends the command. `-b`
//! takes the next word as its value, whatever it is, and a later one replaces an earlier
//! one; `--` ends the options. A `URL` or `BRANCH` beginning with `-` is a misuse: each
//! reaches a Git step as a plain word, where Git would read it as an option of its own,
//! and a path that begins with `-` can be written `./-x`.
//!
//! The handler takes the public places, which need no private repository, and leaves the
//! rest to the attachment part, which refuses or attaches. Settle follows in the
//! sequence, whatever this returns: after the refusal in an attached workspace, after a
//! step that failed once the workspace is attached, and after success.

use super::git_version;
use super::help;
use super::lines::{self, Level};
use super::outcome::{self, Outcome};
use super::places::{self, Refusing};
use crate::attachment::{
    self, Cloned, GitdupeKind, Kept, NotCloned, Standing, UnreadableGitdupe, Written,
};
use crate::guards::pathspec;
use crate::guards::places::Worktree;
use crate::guards::quoted::shell_word;
use crate::keeper;
use crate::runner::locate::Workspace;

/// What `clone`'s words ask for.
#[derive(Debug, PartialEq, Eq)]
pub enum Asked<'w> {
    /// `-h` or `--help` before `--`.
    Help,
    /// Attach from `url`, checking out `branch` when one was given.
    Clone {
        url: &'w [u8],
        branch: Option<&'w [u8]>,
    },
    /// Not `clone URL [-b BRANCH]`: the fault, which names nothing typed.
    Misused(&'static [u8]),
}

const NO_URL: &[u8] = b"'git dupe clone' needs the URL of a private repository";
const AN_OPTION: &[u8] = b"'git dupe clone' takes no option but -b";
const NO_BRANCH: &[u8] = b"-b needs a branch name";
const AN_OPERAND: &[u8] = b"'git dupe clone' takes one URL and no directory: it attaches the \
    repository it is run in";
const DASHED_URL: &[u8] = b"the URL cannot begin with '-'; write a path that does as ./<path>";
const DASHED_BRANCH: &[u8] = b"the branch name cannot begin with '-'";

/// Reads `clone URL [-b BRANCH]`, the options before or after `URL`, and `URL` after
/// `--` too.
pub fn read(words: &[Vec<u8>]) -> Asked<'_> {
    if help::requested(words) {
        return Asked::Help;
    }
    let (mut url, mut branch) = (None, None);
    let mut options = true;
    let mut words = words.iter();
    while let Some(word) = words.next() {
        let bytes = word.as_slice();
        if options && bytes == b"-b" {
            match words.next() {
                Some(value) => branch = Some(value.as_slice()),
                None => return Asked::Misused(NO_BRANCH),
            }
        } else if options && bytes == b"--" {
            options = false;
        } else if options && bytes.starts_with(b"-") {
            return Asked::Misused(AN_OPTION);
        } else if url.is_none() {
            url = Some(word.as_slice());
        } else {
            return Asked::Misused(AN_OPERAND);
        }
    }
    let Some(url) = url else {
        return Asked::Misused(NO_URL);
    };
    if url.starts_with(b"-") {
        return Asked::Misused(DASHED_URL);
    }
    if branch.is_some_and(|branch| branch.starts_with(b"-")) {
        return Asked::Misused(DASHED_BRANCH);
    }
    Asked::Clone { url, branch }
}

/// The handler: names a Git older than F4's range first, before the runs of the public
/// places such a Git can fail; `words` are every word after `clone`, each compared with
/// the public places.
pub fn run(workspace: &Workspace, words: &[Vec<u8>], url: &[u8], branch: Option<&[u8]>) -> Outcome {
    git_version::warn_when_too_old(workspace);
    let places = match places::take(&workspace.facts()) {
        Ok(places) => places,
        Err(ended) => return ended,
    };
    match attachment::clone(workspace, &places, words, url, branch) {
        Ok(Cloned::CheckedOut(written)) => {
            warn(
                &written,
                pathspec::icase_active(workspace.icase_pathspecs()),
            );
            Outcome::Answered
        }
        Ok(Cloned::NoBranch) => {
            let worktree = places.private_repository_named_by(url, &workspace.private_directory());
            lines::write(Level::Hint, &no_branch_hint(worktree));
            Outcome::Answered
        }
        Err(NotCloned::Attached) => outcome::refuse(
            b"this workspace is already attached to a private repository; to start over \
              from a remote, run 'git dupe detach', which refuses while private work is \
              not on a remote ('git dupe detach --force' removes it with the repository), \
              then 'git dupe clone' again",
        ),
        Err(NotCloned::Refused(refusal)) => outcome::refuse_to_attach(workspace, refusal),
        Err(NotCloned::NamesAPublicPlace(word, place)) => {
            places::refuse(Refusing::Clone, &word, &place, workspace.attached())
        }
        Err(NotCloned::Unresolved(unresolved)) => outcome::unresolved(&unresolved),
        // The steps after the line did not run, which only a new `clone` takes (G2).
        Err(NotCloned::Unwritten(unwritten)) => outcome::unwritten(
            &unwritten,
            b"'git dupe detach --force', then 'git dupe clone' again, start over",
        ),
        Err(NotCloned::NoDefaultBranch) => outcome::refuse(
            b"the private remote's HEAD names no branch it has, so there is no default \
              branch to check out; run 'git dupe detach', or 'git dupe detach --force' \
              where it refuses, then 'git dupe clone' again with -b BRANCH",
        ),
        Err(NotCloned::FetchFailed(failed)) => {
            lines::write(Level::Hint, FETCH_FAILED);
            outcome::failed(failed)
        }
        Err(NotCloned::Failed(failed)) => outcome::failed(failed),
    }
}

/// The hint after cloning a private repository with no branch yet: when `worktree` is
/// another worktree of this project, guides pushing to a new branch name there and merging
/// it in that worktree, because pushing `HEAD` onto a branch that worktree has checked out
/// is refused once it commits; otherwise names `git dupe push -u origin HEAD`.
fn no_branch_hint(worktree: Option<&Worktree>) -> Vec<u8> {
    match worktree {
        None => b"the private remote has no branch yet, so nothing was checked out; \
            commit here, then 'git dupe push -u origin HEAD' starts its history"
            .to_vec(),
        Some(worktree) => {
            let worktree = worktree.named();
            [
                &b"the private repository of "[..],
                &worktree,
                b" has no branch yet, so nothing was checked out; commit here, then \
                  'git dupe push origin HEAD:refs/heads/<name>' pushes to a branch name neither \
                  checked out nor already a branch or tag there, and 'git dupe merge <name>' \
                  (with --allow-unrelated-histories if ",
                &worktree,
                b" also committed), run in ",
                &worktree,
                b", takes it",
            ]
            .concat()
        }
    }
}

/// The hint after the fetch failed, which follows Git's own lines and comes before
/// settle's warnings: the workspace this invocation attached has nothing checked out, and
/// the commands that start over. A fetch that failed part way can have brought a commit a
/// tag names, which `detach` without `--force` refuses to lose, so the line names both as
/// the attached workspace's refusal does.
const FETCH_FAILED: &[u8] = b"the fetch failed, so this worktree is now attached to a \
    private repository with nothing checked out, and no private file was written; to \
    start over, run 'git dupe detach', or 'git dupe detach --force' where it refuses, \
    then 'git dupe clone <url>' once <url> can be fetched";

/// One `warning:` per nested checkout directory, obstruction, kept differing file,
/// unreadable `.gitdupe`, and unwritten path, in byte order within each group. A path is
/// relative to the root, as Git listed it, and so is the command each line names, wherever
/// `clone` was run. No line offers a `restore` that would name a path at or below which
/// the project tracks a path (N9) or strictly below a nested Git checkout (`Holds/G2`),
/// offering read-only `show_command` (with `listing_command` on obstructions) instead; an
/// unreadable `.gitdupe` never receives `commit` advice (F5, G2, G6, G25).
fn warn(written: &Written, icase: bool) {
    for checkout in &written.nested_checkouts {
        lines::write(Level::Warning, &nested_checkout(checkout));
    }
    for (path, standing) in &written.obstructions {
        let line = obstructed(
            path,
            *standing,
            written.project_tracks(path),
            written.nested_checkout_above(path),
            icase,
        );
        lines::write(Level::Warning, &line);
    }
    let mut unreadable_warned = false;
    for (path, why) in &written.kept {
        if path == keeper::GITDUPE
            && let Some(unreadable) = &written.unreadable_gitdupe
        {
            lines::write(
                Level::Warning,
                &unreadable_gitdupe(unreadable, Some(why), icase),
            );
            unreadable_warned = true;
            continue;
        }
        let restored = match why {
            Kept::BeyondALink(link) => link,
            Kept::Differs | Kept::Directory => path,
        };
        let line = kept(
            path,
            why,
            written.project_tracks(restored),
            written.nested_checkout_above(restored),
            icase,
        );
        lines::write(Level::Warning, &line);
    }
    if !unreadable_warned && let Some(unreadable) = &written.unreadable_gitdupe {
        lines::write(Level::Warning, &unreadable_gitdupe(unreadable, None, icase));
    }
    for path in &written.unwritten {
        lines::write(Level::Warning, &unwritten(path));
    }
}

/// The warning for an outermost nested Git checkout directory holding privately tracked
/// paths written, obstructed, or present on disk (`Holds/G2`).
fn nested_checkout(checkout: &[u8]) -> Vec<u8> {
    [
        b"privately tracked paths inside ",
        checkout,
        b" lie in another Git repository's working tree; its own Git does not read \
          .git/info/exclude and can stage them",
    ]
    .concat()
}

/// The line of a path that is not a directory where private files lie below it.
fn obstructed(
    path: &[u8],
    standing: Standing,
    project_tracks: bool,
    nested: Option<&[u8]>,
    icase: bool,
) -> Vec<u8> {
    let what: &[u8] = match standing {
        Standing::SymbolicLink => {
            b" was kept: it is a symbolic link, so the private files below it were not \
            written"
        }
        Standing::File => {
            b" was kept: it is a file, not a directory, so the private files below it were \
            not written"
        }
    };
    let listing = listing_command(path, icase);
    let restore = restore_command(path, icase);
    let then: Vec<&[u8]> = if project_tracks {
        vec![
            b"; the project tracks a path at or below it, so they are not to be written \
              there: '",
            &listing,
            b"' run from the root lists them, and 'git dupe show HEAD:<file>' prints each",
        ]
    } else if let Some(checkout) = nested {
        vec![
            b"; it lies inside the nested Git checkout ",
            checkout,
            b", so they are not to be written there: '",
            &listing,
            b"' run from the root lists them, and 'git dupe show HEAD:<file>' prints each",
        ]
    } else {
        vec![
            b"; move it aside, then '",
            &restore,
            b"' run from the root writes them",
        ]
    };
    [&[path, what][..], &then].concat().concat()
}

/// The line of a present path that differs from the checked-out version, where the project
/// tracks, or a nested Git checkout holds, the path a restore would name.
fn kept(
    path: &[u8],
    why: &Kept,
    project_tracks: bool,
    nested: Option<&[u8]>,
    icase: bool,
) -> Vec<u8> {
    if project_tracks {
        return kept_project_tracks(path, why);
    }
    if let Some(checkout) = nested {
        return kept_inside_nested(path, why, checkout);
    }
    match why {
        Kept::Differs => [
            path,
            b" was kept as it was and differs from the private repository's version; '",
            &commit_command(path, icase),
            b"' run from the root keeps it, '",
            &restore_command(path, icase),
            b"' run from the root replaces it",
        ]
        .concat(),
        Kept::Directory => [
            path,
            b" was kept: it is a directory where the private repository has a file; \
              move it aside, then '",
            &restore_command(path, icase),
            b"' run from the root writes the file",
        ]
        .concat(),
        Kept::BeyondALink(link) => [
            path,
            b" was kept: it lies beyond the symbolic link ",
            link,
            b"; move the link aside, then '",
            &restore_command(link, icase),
            b"' run from the root writes the private files below it",
        ]
        .concat(),
    }
}

fn kept_project_tracks(path: &[u8], why: &Kept) -> Vec<u8> {
    let show = show_command(path);
    match why {
        Kept::Differs => [
            path,
            b" was kept: the project tracks it, so this is the project's file, and the \
              private version written there would be a change to it that a public \
              'git add' stages; '",
            &show,
            b"' prints the private version, to keep under another name",
        ]
        .concat(),
        Kept::Directory => [
            path,
            b" was kept: it is a directory where the private repository has a file, and \
              the project tracks a path at or below it, so the file is not to be written \
              there; '",
            &show,
            b"' prints it",
        ]
        .concat(),
        Kept::BeyondALink(link) => [
            path,
            b" was kept: it lies beyond the symbolic link ",
            link,
            b", and the project tracks a path at or below that link, so the private files \
              are not to be written there; '",
            &show,
            b"' prints this one",
        ]
        .concat(),
    }
}

fn kept_inside_nested(path: &[u8], why: &Kept, checkout: &[u8]) -> Vec<u8> {
    let show = show_command(path);
    match why {
        Kept::Differs => [
            path,
            b" was kept: it differs from the private repository's version and lies inside \
              the nested Git checkout ",
            checkout,
            b", so the private version is not to be written there; '",
            &show,
            b"' prints the private version, to keep under another name",
        ]
        .concat(),
        Kept::Directory => [
            path,
            b" was kept: it is a directory where the private repository has a file and \
              lies inside the nested Git checkout ",
            checkout,
            b", so the file is not to be written there; '",
            &show,
            b"' prints it",
        ]
        .concat(),
        Kept::BeyondALink(link) => [
            path,
            b" was kept: it lies beyond the symbolic link ",
            link,
            b" inside the nested Git checkout ",
            checkout,
            b", so the private files are not to be written there; '",
            &show,
            b"' prints this one",
        ]
        .concat(),
    }
}

/// The warning for an unreadable `.gitdupe` kept on disk (or written from an unreadable
/// `HEAD:.gitdupe`): never advises committing it, warns that public Git can stage returned
/// files while no managed region is written until `.gitdupe` is readable UTF-8 and
/// `git dupe status` runs, leads with saving it as UTF-8 or inspecting `HEAD:.gitdupe`,
/// and preserves moving a directory or symbolic link aside before any `restore`.
fn unreadable_gitdupe(unreadable: &UnreadableGitdupe, kept: Option<&Kept>, icase: bool) -> Vec<u8> {
    const EXPOSURE: &[u8] = b"; while .gitdupe cannot be read, no managed region is \
        written and public Git can stage returned files until .gitdupe is readable UTF-8 \
        and 'git dupe status' runs";
    let differs = kept.is_some();
    let prefix = unreadable_gitdupe_prefix(unreadable, differs);
    let remedy = unreadable_gitdupe_remedy(unreadable, differs, icase);
    [&prefix[..], EXPOSURE, &remedy].concat()
}

fn unreadable_gitdupe_prefix(unreadable: &UnreadableGitdupe, differs: bool) -> Vec<u8> {
    match (unreadable.kept_on_disk, differs) {
        (Some(GitdupeKind::Directory), true) => {
            b".gitdupe was kept: it is a directory where the private repository has a file \
              and cannot be read as a file"
                .to_vec()
        }
        (Some(GitdupeKind::Directory), false) => {
            b".gitdupe was kept: it is a directory and cannot be read as a file".to_vec()
        }
        (Some(GitdupeKind::File), true) => [
            &b".gitdupe was kept as it was and differs from the private repository's \
              version, but cannot be read as a file ("[..],
            &unreadable.cause,
            b")",
        ]
        .concat(),
        (Some(GitdupeKind::File | GitdupeKind::SymbolicLink), _) => [
            &b".gitdupe was kept as it was and cannot be read as a file ("[..],
            &unreadable.cause,
            b")",
        ]
        .concat(),
        (None, _) => [
            &b".gitdupe cannot be read as a file ("[..],
            &unreadable.cause,
            b")",
        ]
        .concat(),
    }
}

fn unreadable_gitdupe_remedy(
    unreadable: &UnreadableGitdupe,
    differs: bool,
    icase: bool,
) -> Vec<u8> {
    let show = show_command(keeper::GITDUPE);
    let restore = restore_command(keeper::GITDUPE, icase);
    match (unreadable.kept_on_disk, differs, unreadable.in_head) {
        (Some(GitdupeKind::Directory), true, _) => [
            &b"; inspect the private version with '"[..],
            &show,
            b"' and, if it is a readable UTF-8 file, move it aside, then '",
            &restore,
            b"' run from the root writes the file (otherwise move it aside, save a UTF-8 \
              .gitdupe, and run 'git dupe status')",
        ]
        .concat(),
        (Some(GitdupeKind::Directory), false, true) => [
            &b"; move it aside and save a UTF-8 .gitdupe (or inspect '"[..],
            &show,
            b"'), then run 'git dupe status'",
        ]
        .concat(),
        (Some(GitdupeKind::Directory), false, false) => b"; move it aside and save a UTF-8 \
            .gitdupe (or leave it absent), then run 'git dupe status'"
            .to_vec(),
        (Some(GitdupeKind::SymbolicLink), true, _) => [
            &b"; save its target as UTF-8 and run 'git dupe status', or inspect the private \
              version with '"[..],
            &show,
            b"' and, if it is a readable UTF-8 file, move the link aside, then '",
            &restore,
            b"' run from the root writes the file",
        ]
        .concat(),
        (Some(GitdupeKind::SymbolicLink), false, true) | (None, _, true)
            if unreadable.after_checkout == GitdupeKind::SymbolicLink =>
        {
            [
                &b"; save its target as UTF-8 (or inspect '"[..],
                &show,
                b"') or move the link aside, then run 'git dupe status'",
            ]
            .concat()
        }
        (Some(GitdupeKind::SymbolicLink), false, false) => b"; save its target as UTF-8 \
            or move the link aside, then run 'git dupe status'"
            .to_vec(),
        (Some(GitdupeKind::File), true, _) => [
            &b"; save .gitdupe as UTF-8 and run 'git dupe status', or inspect the private \
              version with '"[..],
            &show,
            b"' and, if it is a readable UTF-8 file, replace it with '",
            &restore,
            b"' run from the root",
        ]
        .concat(),
        (_, false, true) | (None, _, true) => [
            &b"; save .gitdupe as UTF-8 (or inspect '"[..],
            &show,
            b"'), then run 'git dupe status'",
        ]
        .concat(),
        (_, false, false) | (None, _, false) => {
            b"; save .gitdupe as UTF-8, then run 'git dupe status'".to_vec()
        }
    }
}

/// The line of an absent file the project tracks, which the write step left unwritten.
fn unwritten(path: &[u8]) -> Vec<u8> {
    [
        path,
        b" was not written: the project tracks it and its file is missing from disk, and \
          the private version written there would be a change to the project's file that \
          a public 'git add' stages; '",
        &show_command(path),
        b"' prints the private version",
    ]
    .concat()
}

/// `git dupe commit` of `path` alone, which keeps the file as it stands.
fn commit_command(path: &[u8], icase: bool) -> Vec<u8> {
    pathspec::offered_command(b"dupe commit", path, icase)
}

/// `git dupe show HEAD:<path>`, which prints the private version from any directory: Git
/// reads the path after `HEAD:` from the root of the commit's tree, and as no pathspec, so
/// no magic or setting applies; the revision and path are one word as a shell reads it.
fn show_command(path: &[u8]) -> Vec<u8> {
    [
        &b"git dupe show "[..],
        &shell_word(&[&b"HEAD:"[..], path].concat()),
    ]
    .concat()
}

/// `git dupe ls-files` of `path` alone, which lists the private files at or below it.
fn listing_command(path: &[u8], icase: bool) -> Vec<u8> {
    pathspec::offered_command(b"dupe ls-files", path, icase)
}

/// `git dupe restore` of `path` alone, which Git runs, as a line offers it (G25).
fn restore_command(path: &[u8], icase: bool) -> Vec<u8> {
    pathspec::offered_command(b"dupe restore", path, icase)
}

#[cfg(test)]
mod tests;
