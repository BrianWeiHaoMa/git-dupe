//! The write step of `clone` (G2, `Holds/G2`): every privately tracked file absent from
//! the working tree is written, except one at a path the project tracks, and nothing that
//! is there is touched.
//!
//! The order is the guarantee. First the hidden paths, from the keeper, and one public
//! listing under them, which says which of `clone`'s paths the project tracks, the absent
//! ones and the kept ones alike, before anything is written. Its query is the region
//! paths, each replaced by its outermost proper ancestor that exists and is not a
//! directory, by `lstat`, where one stands: never more paths or bytes than settle's region
//! paths (E8, G23), and every path a line could offer to restore lies at or below one of
//! them, so that the one listing answers both questions asked of it: for a path to write,
//! whether the project tracks that path; for a path a restore would name, whether the
//! project tracks any path at or below it (`Written::project_tracks`).
//!
//! Then `ls-files --deleted` names the files absent from disk; a path with an ancestor
//! that exists and is not a directory, by `lstat`, a symbolic link included, is dropped,
//! because Git would write through the link or stop at the file; one the project tracks is
//! left unwritten, because the private version written there would be a change to the
//! project's file that a public `git add` stages (N9); the rest are fed to one
//! `checkout-index` without `--force`, which never overwrites a file and stops at the
//! first path it cannot create, so that it meets none (S7). What is present is looked at
//! only afterwards, by `diff`, whose paths minus the dropped and unwritten ones are the
//! files kept as they were. Each privately tracked path written by `checkout-index`,
//! dropped over an obstruction, or present on disk by `lstat` also has its proper
//! ancestors below the root checked by `lstat` (outermost first, stopping at any
//! non-directory including symbolic links) for a `.git` entry, recording each outermost
//! nested checkout directory once (`Holds/G2`); the keeper's post-checkout on-disk
//! unreadable `.gitdupe` classification is carried beside it (`F5`, `G2`, `G6`, `G25`). Every run is made from
//! the root, because `ls-files` lists and `checkout-index` reads paths relative to the
//! directory it runs from. Its runs are the same whatever the repository holds (G22, R4);
//! the only per-path work is `lstat` of the paths Git named, of the privately tracked
//! paths, and of their ancestors.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::Path;

use super::step;
use crate::bytes;
use crate::guards::operand;
use crate::keeper::{self, Failed, NestedRepositories};
use crate::runner::Run;
use crate::runner::locate::{Workspace, directory_at, present};
use crate::runner::records;

/// What the write step left as it was, each path relative to the root.
pub struct Written {
    /// The outermost ancestor of each absent file that was not written, once however
    /// many it stood in the way of, in byte order, with what stands there.
    pub obstructions: BTreeMap<Vec<u8>, Standing>,
    /// Each file present before the step that differs from the checked-out version, in
    /// content or in kind, in byte order, with why.
    pub kept: BTreeMap<Vec<u8>, Kept>,
    /// Each absent file that was not written because the project tracks its path, in
    /// byte order.
    pub unwritten: BTreeSet<Vec<u8>>,
    /// Each outermost proper ancestor directory below the root holding a `.git` entry
    /// (by `lstat`, stopping at non-directories including symbolic links) above any
    /// privately tracked path written by `checkout-index`, dropped over an obstruction,
    /// or present on disk by `lstat`, in byte order (`Holds/G2`).
    pub nested_checkouts: BTreeSet<Vec<u8>>,
    /// Set when `.gitdupe` stands on disk after checkout and the keeper classifies it as
    /// unreadable (F5, G2, G6, G25).
    pub unreadable_gitdupe: Option<UnreadableGitdupe>,
    /// The paths the project tracks at or below the listing's query.
    publicly_tracked: BTreeSet<Vec<u8>>,
}

impl Written {
    /// Whether the project tracks `path` or a path below it: where it does, a restore
    /// that names `path` would write private files over the project's, or in place of
    /// what holds them.
    pub fn project_tracks(&self, path: &[u8]) -> bool {
        operand::any_at_or_below(&self.publicly_tracked, path)
    }

    /// The outermost nested Git checkout directory strictly above `path`, if any
    /// (`Holds/G2`).
    pub fn nested_checkout_above<'p>(&self, path: &'p [u8]) -> Option<&'p [u8]> {
        operand::ancestors(path).find(|ancestor| self.nested_checkouts.contains(*ancestor))
    }
}

/// What stood at `.gitdupe` on disk before `clone`'s write step, by `lstat`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GitdupeKind {
    File,
    Directory,
    SymbolicLink,
}

/// An unreadable `.gitdupe` observed on disk after `clone`'s write step (F5, G2, G6, G25).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnreadableGitdupe {
    /// Why `.gitdupe` could not be read as a file.
    pub cause: Vec<u8>,
    /// What stood at `.gitdupe` on disk before the write step, or `None` when `.gitdupe`
    /// was absent and written by `checkout-index`.
    pub kept_on_disk: Option<GitdupeKind>,
    /// What stands at `.gitdupe` on disk after the write step, by `lstat`.
    pub after_checkout: GitdupeKind,
    /// Whether the cloned private `HEAD` tracks `.gitdupe`.
    pub in_head: bool,
}

/// Something at a path that is not a directory, by `lstat`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Standing {
    SymbolicLink,
    /// A file, or anything else that is neither a directory nor a symbolic link.
    File,
}

/// Why a present path differs from the checked-out version.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kept {
    /// Its content or its kind.
    Differs,
    /// A directory stands where the checked-out version has a file.
    Directory,
    /// It lies beyond this symbolic link, the outermost among its ancestors.
    BeyondALink(Vec<u8>),
}

struct DeletedPlan {
    obstructions: BTreeMap<Vec<u8>, Standing>,
    obstructed_paths: BTreeSet<Vec<u8>>,
    dropped: BTreeSet<Vec<u8>>,
    unwritten: BTreeSet<Vec<u8>>,
    written_paths: BTreeSet<Vec<u8>>,
    absent: Vec<u8>,
}

/// Classifies the paths `ls-files -z --deleted` reported before `checkout-index` writes
/// the unobstructed, non-publicly-tracked ones.
fn classify_deleted(
    root: &Path,
    deleted: &[u8],
    publicly_tracked: &BTreeSet<Vec<u8>>,
    known: &mut HashMap<Vec<u8>, Option<Standing>>,
) -> DeletedPlan {
    let mut plan = DeletedPlan {
        obstructions: BTreeMap::new(),
        obstructed_paths: BTreeSet::new(),
        dropped: BTreeSet::new(),
        unwritten: BTreeSet::new(),
        written_paths: BTreeSet::new(),
        absent: Vec::new(),
    };
    for path in records::paths(deleted) {
        // A path the project tracks is named as such whatever stands above it, so that
        // the line naming an obstruction does not stand in for it.
        let tracked = publicly_tracked.contains(&path);
        match obstruction(root, &path, known) {
            Some((ancestor, standing)) => {
                plan.obstructions.insert(ancestor.to_vec(), standing);
                plan.obstructed_paths.insert(path.clone());
                if tracked {
                    plan.unwritten.insert(path);
                } else {
                    plan.dropped.insert(path);
                }
            }
            None if tracked => {
                plan.unwritten.insert(path);
            }
            None => {
                plan.absent.extend_from_slice(&path);
                plan.absent.push(0);
                plan.written_paths.insert(path);
            }
        }
    }
    plan
}

/// The write step in the workspace's private repository, once its index is the
/// checked-out branch's tree.
pub fn write(workspace: &Workspace) -> Result<Written, Failed> {
    let private = workspace.private_directory();
    let root = workspace.root();
    let run = |words: &[&str]| Run::private(&private, root, words).from(root);

    let gitdupe_before = gitdupe_kind(root);
    let hidden = keeper::hidden(workspace)?;
    let mut known = HashMap::new();
    let publicly_tracked = keeper::publicly_tracked(
        workspace,
        &query(root, &hidden.paths.region, &mut known, |path| {
            hidden.paths.named(path)
        }),
    )?;

    let deleted = step(run(&["ls-files", "-z", "--deleted"]).capture_output(), &[0])?;
    let plan = classify_deleted(root, &deleted.stdout, &publicly_tracked, &mut known);

    // Fed paths git-dupe wrote itself, so no pathspec variable of a global option before
    // `dupe` applies to the run (`Composition/Runner`); it runs with nothing to feed too,
    // so that the runs of `clone` stay the same whatever is on disk.
    let checkout = run(&["checkout-index", "-z", "--stdin", "-u"])
        .own_paths()
        .feed(plan.absent)
        .capture_output();
    step(checkout, &[0])?;

    // Check on-disk `.gitdupe` readability after `checkout-index` so it matches what
    // `settle` will read: a kept link whose target `clone` just wrote as UTF-8 is now
    // readable, a newly written link to a UTF-16 target is caught, and an absent
    // sparse-excluded `.gitdupe` draws no G2 warning (`Holds/G2`, F5, G6).
    let unreadable_gitdupe = gitdupe_kind(root).and_then(|after_checkout| {
        keeper::gitdupe_on_disk(workspace)
            .unreadable()
            .map(|cause| UnreadableGitdupe {
                cause: cause.to_string().into_bytes(),
                kept_on_disk: gitdupe_before,
                after_checkout,
                in_head: hidden.paths.privately_tracked.contains(keeper::GITDUPE),
            })
    });

    let nested_checkouts = nested_checkouts_for(
        root,
        &hidden.paths.privately_tracked,
        &plan.written_paths,
        &plan.obstructed_paths,
    );

    let differing = step(
        run(&["diff", "--name-only", "-z", "--no-relative"]).capture_output(),
        &[0],
    )?;
    let mut kept = BTreeMap::new();
    let mut known = HashMap::new();
    for path in records::paths(&differing.stdout) {
        if plan.dropped.contains(&path) || plan.unwritten.contains(&path) {
            continue;
        }
        let why = match obstruction(root, &path, &mut known) {
            Some((link, _)) => Kept::BeyondALink(link.to_vec()),
            None if directory_at(root, &path) => Kept::Directory,
            None => Kept::Differs,
        };
        kept.insert(path, why);
    }

    Ok(Written {
        obstructions: plan.obstructions,
        kept,
        unwritten: plan.unwritten,
        nested_checkouts,
        unreadable_gitdupe,
        publicly_tracked,
    })
}

/// Outermost nested Git checkout directories strictly above any privately tracked path
/// that was written by `checkout-index`, dropped over an obstruction, or is present on
/// disk by `lstat` (`Holds/G2`).
fn nested_checkouts_for(
    root: &Path,
    privately_tracked: &BTreeSet<Vec<u8>>,
    written: &BTreeSet<Vec<u8>>,
    obstructed: &BTreeSet<Vec<u8>>,
) -> BTreeSet<Vec<u8>> {
    let mut nested = NestedRepositories::under(root);
    let mut found = BTreeSet::new();
    for path in privately_tracked {
        if !path.contains(&b'/') {
            continue;
        }
        if !written.contains(path) && !obstructed.contains(path) && !present(root, path) {
            continue;
        }
        if let Some(checkout) = nested.above(path) {
            found.insert(checkout.to_vec());
        }
    }
    found
}

/// What stands at `.gitdupe` under `root`, by `lstat`.
fn gitdupe_kind(root: &Path) -> Option<GitdupeKind> {
    let found = fs::symlink_metadata(bytes::under(root, keeper::GITDUPE)?).ok()?;
    let kind = found.file_type();
    if kind.is_dir() {
        Some(GitdupeKind::Directory)
    } else if kind.is_symlink() {
        Some(GitdupeKind::SymbolicLink)
    } else {
        Some(GitdupeKind::File)
    }
}

/// The public listing's query: each of the `region` paths that `named` admits, a
/// command line being unable to carry the rest (G30), replaced by its outermost proper
/// ancestor that exists and is not a directory where one stands, each once. A path a
/// line offers to restore is a privately tracked file, or the outermost such ancestor of
/// one, so it lies at or below one of these.
fn query(
    root: &Path,
    region: &[Vec<u8>],
    known: &mut HashMap<Vec<u8>, Option<Standing>>,
    named: impl Fn(&[u8]) -> bool,
) -> Vec<Vec<u8>> {
    let mut query = BTreeSet::new();
    for path in region.iter().filter(|path| named(path)) {
        let outermost = obstruction(root, path, known).map_or(&path[..], |(above, _)| above);
        query.insert(outermost.to_vec());
    }
    query.into_iter().collect()
}

/// The outermost proper ancestor of `path` that exists and is not a directory, by
/// `lstat`, and what stands there. The answers for ancestors already looked at are kept
/// in `known`.
fn obstruction<'p>(
    root: &Path,
    path: &'p [u8],
    known: &mut HashMap<Vec<u8>, Option<Standing>>,
) -> Option<(&'p [u8], Standing)> {
    operand::ancestors(path).find_map(|ancestor| {
        let standing = *known
            .entry(ancestor.to_vec())
            .or_insert_with(|| standing(root, ancestor));
        standing.map(|standing| (ancestor, standing))
    })
}

/// What stands at `path` when it exists and is not a directory, by `lstat`.
fn standing(root: &Path, path: &[u8]) -> Option<Standing> {
    let found = fs::symlink_metadata(bytes::under(root, path)?).ok()?;
    let kind = found.file_type();
    if kind.is_dir() {
        None
    } else if kind.is_symlink() {
        Some(Standing::SymbolicLink)
    } else {
        Some(Standing::File)
    }
}

#[cfg(test)]
mod tests;
