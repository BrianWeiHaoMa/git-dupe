//! The listings: the files the private index holds, the paths whose deletion it has
//! staged, and the paths the public index, or the index the user's own command reads,
//! holds under given query paths. Each is one run, `ls-files` or `diff --cached`, its
//! paths root-relative in the `-z` form, whatever directory the command was typed in.

use std::collections::BTreeSet;

use super::Failed;
use crate::guards::pathspec;
use crate::runner::locate::Workspace;
use crate::runner::records;
use crate::runner::{End, Failure, Run, Word};

/// Every file the private index holds, from one private `ls-files` from the root.
pub fn private(workspace: &Workspace) -> Result<BTreeSet<Vec<u8>>, Failed> {
    let directory = workspace.private_directory();
    let run = Run::private(
        &directory,
        workspace.root(),
        ["ls-files", "-z", "--full-name"],
    )
    .from(workspace.root())
    .own_paths()
    .capture_output();
    listed(run, None)
}

/// The paths whose deletion the private index has staged, from one private
/// `diff --cached` from the root (S8): against the empty tree while `HEAD` is unborn, and
/// with no rename pairing a deletion with an addition.
pub fn staged_deletions(workspace: &Workspace) -> Result<BTreeSet<Vec<u8>>, Failed> {
    let directory = workspace.private_directory();
    let words = [
        "diff",
        "--cached",
        "--name-only",
        "-z",
        "--diff-filter=D",
        "--no-renames",
        "--no-relative",
    ];
    let run = Run::private(&directory, workspace.root(), words)
        .from(workspace.root())
        .capture_output();
    listed(run, None)
}

/// What one public `ls-files --stage -z --full-name` found under its query paths: every
/// tracked path and, among them, those whose index entry carries gitlink mode `160000`
/// (a submodule entry).
#[derive(Debug, Default, PartialEq, Eq)]
pub struct PublicStaged {
    pub paths: BTreeSet<Vec<u8>>,
    pub submodules: BTreeSet<Vec<u8>>,
}

/// Like `public`, adding `--stage` so callers that also need to tell a `160000` submodule
/// gitlink from an ordinary tracked file ask in one `ls-files` batch (G22).
pub fn public_staged(workspace: &Workspace, query: &[Vec<u8>]) -> Result<PublicStaged, Failed> {
    let run = public_listing(&["--stage"], query, pathspec::top_literal).from(workspace.root());
    let stdout = run_listing(run, Some(query.len()))?;
    let entries = records::staged_entries(&stdout).ok_or(Failed::Unreadable)?;
    let mut paths = BTreeSet::new();
    let mut submodules = BTreeSet::new();
    for entry in entries {
        if entry.mode == b"160000" {
            submodules.insert(entry.path.to_vec());
        }
        paths.insert(entry.path.to_vec());
    }
    Ok(PublicStaged { paths, submodules })
}

/// The paths the public index holds at or below `query`, root-relative paths each
/// written as `:(top,literal)<path>`, from one public `ls-files` that reads the public
/// index and not a hook's. A list that does not fit on the command line is `TooLong`
/// naming how many paths it carried.
pub fn public(workspace: &Workspace, query: &[Vec<u8>]) -> Result<BTreeSet<Vec<u8>>, Failed> {
    let run = public_listing(&[], query, pathspec::top_literal).from(workspace.root());
    listed(run, Some(query.len()))
}

/// The paths at or below `query` that the index the user's own command reads holds: the
/// one a received `GIT_INDEX_FILE` names, as a hook's does (S9), else the public index.
/// The same listing as `public`, run from the user's directory with that variable kept,
/// as the user's command runs, so that a relative value names the same index for both:
/// `clean` decides by it its nested repositories and which directory at a hidden path
/// Git enters (`Holds/G16`). Each query path is written `:(top,literal,icase)<path>`, so
/// that the listing also names what Git's `clean` enters under `core.ignoreCase` (S18).
pub fn users_index(query: &[Vec<u8>]) -> Result<BTreeSet<Vec<u8>>, Failed> {
    listed(
        public_listing(&[], query, pathspec::top_literal_icase)
            .prefixed(["-c", "advice.sparseIndexExpanded=false"])
            .in_the_users_index(),
        Some(query.len()),
    )
}

/// One public `ls-files` of the paths at or below `query`, each written by `pathspec`,
/// whose `top` magic names the same paths from any directory (S4).
fn public_listing<'r>(
    extra: &[&'static str],
    query: &[Vec<u8>],
    pathspec: fn(&[u8]) -> Vec<u8>,
) -> Run<'r> {
    let words = ["ls-files"]
        .into_iter()
        .chain(extra.iter().copied())
        .chain(["-z", "--full-name", "--"])
        .map(Word::from)
        .chain(query.iter().map(|path| Word::naming(pathspec(path), path)));
    Run::public(words).own_paths().capture_output()
}

/// Runs a listing and returns its standard output once Git exits 0. `carried` is the
/// count of paths on its command line, when it carries a list.
fn run_listing(run: Run, carried: Option<usize>) -> Result<Vec<u8>, Failed> {
    let finished = run.start().map_err(|failure| match (failure, carried) {
        (Failure::TooLong, Some(count)) => Failed::TooLong(count),
        (failure, _) => Failed::NotStarted(failure),
    })?;
    if finished.end != End::Code(0) {
        return Err(Failed::Exited(finished.end));
    }
    Ok(finished.stdout)
}

/// Runs a listing and reads its NUL-terminated paths, each once. `carried` is the count
/// of paths on its command line, when it carries a list.
fn listed(run: Run, carried: Option<usize>) -> Result<BTreeSet<Vec<u8>>, Failed> {
    Ok(records::paths(&run_listing(run, carried)?))
}
