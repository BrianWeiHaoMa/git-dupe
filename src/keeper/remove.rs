//! Remove: the managed region deleted for `detach`, and what public Git can see once it
//! is gone (G3, G9, `Composition/Keeper`).
//!
//! In this order: one public listing under the region paths, and under the paths of the
//! region as it stands that are neither among the hidden paths nor below one, which names
//! those public Git tracks; the region deleted, by the one write `region` makes; and the
//! question, which follows the deletion because before it the region's own rules ignore
//! every hidden path. The listing goes first because nothing takes the deletion back: one
//! killed by a signal, or that fits on no command line, stops `detach` with the region and
//! the private repository as they were (G21, G23). No Git runs while the lock is held, so
//! the region is read once without it, for the listing's query, and the deletion composes
//! from its own reading under it, which another worktree's command may have changed since
//! (R10, G28).
//!
//! That write leaves out a stale region and hands back the region it deleted and the other
//! worktrees' regions as it read them; each path asked about that public Git still
//! ignores, that its index does not track, and that one of them holds, itself or through
//! an ancestor, is named with the worktrees whose regions hold it, and is not counted as
//! visible (G3, `foreign`). One `check-ignore` asks about each hidden path as it stood that
//! is still present by `lstat`, and about each path of the deleted region that is neither
//! among them nor below one and is present, released as settle releases a path of the
//! starting region (G9); a path the listing names is one public Git does not ignore
//! whatever the question answers (`Holds/G3`). A listing that Git ran and that failed is
//! one warning, as a question that fails is, and, as a failed question names no path as
//! still hidden, no path is then named as one public Git ignores because another worktree
//! hides it: whether public Git tracks it, and so sees it, is not known (G7). A path among
//! them that is no name stands nowhere by `lstat`, so that the filter of what is present
//! would drop it silently: it is named instead of asked about (G3, G30).

use std::collections::{BTreeSet, HashMap};

use super::exposure::{self, Answered, Asked};
use super::foreign::Foreign;
use super::hidden::{self, HiddenPaths};
use super::region::{self, NotDeleted};
use super::{Failed, gitdupe, listing};
use crate::bytes;
use crate::runner::End;
use crate::runner::locate::{Workspace, present};

/// Why the region stands as it was: nothing was written.
pub enum RegionKept {
    /// The public listing was killed by a signal, or fits on no command line.
    Listing(Failed),
    Deletion(NotDeleted),
}

/// Deletes the region and returns the warnings: that a link at the exclude file became a
/// regular file, then the question's, a path another worktree's region still hides among
/// them. `hidden` is the hidden paths as they stood, or `None` where the private
/// repository could not be listed, which leaves them `.gitdupe`, the paths the file on
/// disk lists, and the paths of the region as it stood (`Holds/G3`).
pub fn remove(workspace: &Workspace, hidden: Option<&HiddenPaths>) -> Result<Answered, RegionKept> {
    let standing = region::before_deletion(workspace).map_err(RegionKept::Deletion)?;
    let unlisted;
    let hidden = match hidden {
        Some(hidden) => hidden,
        None => {
            let listed = gitdupe::on_disk(workspace).paths;
            unlisted = HiddenPaths::of([listed, standing.clone()].concat(), BTreeSet::new());
            &unlisted
        }
    };
    let query = query(workspace, hidden, &standing);
    let listed = public_listing(workspace, &query).map_err(RegionKept::Listing)?;

    let deleted = region::delete(workspace).map_err(RegionKept::Deletion)?;
    let foreign = Foreign::of(&deleted.others);
    let mut asked = asked(workspace, hidden, &deleted.paths, &foreign);
    // A listing that failed names nothing as hidden by another worktree.
    if listed.warning.is_some() {
        for (_, kind) in &mut asked {
            if let Asked::Left { owners } | Asked::Released { owners, .. } = kind {
                owners.clear();
            }
        }
    }
    let answered = exposure::warnings(workspace, &asked, &listed.tracked, &mut HashMap::new());
    let unnamed = unnamed(hidden, &deleted.paths);
    let warnings = deleted
        .warning
        .into_iter()
        .chain(listed.warning)
        .chain(unnamed.iter().map(|path| hidden::unnamed_line(path)))
        .chain(answered.warnings)
        .collect();
    Ok(Answered {
        warnings,
        ..answered
    })
}

/// The paths named instead of asked about: each hidden path as it stood that is no name, and
/// each path of the deleted region that is none and is neither among them nor below one.
fn unnamed<'p>(hidden: &'p HiddenPaths, deleted: &'p [Vec<u8>]) -> Vec<&'p [u8]> {
    let released = deleted
        .iter()
        .filter(|path| !hidden.hides(path) && bytes::name(path).is_none());
    hidden
        .unnamed
        .iter()
        .chain(released)
        .map(Vec::as_slice)
        .collect()
}

/// The paths the question asks about, in order: each hidden path as it stood that is still
/// present by `lstat`, then each path of the deleted region neither among them nor below
/// one that is present, released; each with the worktrees whose regions hold it or an
/// ancestor of it.
fn asked<'p, 'o>(
    workspace: &Workspace,
    hidden: &'p HiddenPaths,
    deleted: &'p [Vec<u8>],
    foreign: &Foreign<'o>,
) -> Vec<(&'p [u8], Asked<'o>)> {
    let left = hidden
        .hidden
        .iter()
        .map(Vec::as_slice)
        .filter(|path| present(workspace.root(), path))
        .map(|path| {
            let owners = foreign.hiding(path);
            (path, Asked::Left { owners })
        });
    let released = released(workspace, hidden, deleted)
        // No private repository stands once `detach` ends, so `hide` is not named (G4).
        .map(|path| {
            let released = Asked::Released {
                hideable: false,
                owners: foreign.hiding(path),
            };
            (path, released)
        });
    left.chain(released).collect()
}

/// The paths of `region`, this worktree's, that are neither among the hidden paths nor
/// below one and are present by `lstat`.
fn released<'p>(
    workspace: &Workspace,
    hidden: &HiddenPaths,
    region: &'p [Vec<u8>],
) -> impl Iterator<Item = &'p [u8]> {
    region
        .iter()
        .map(Vec::as_slice)
        .filter(|path| !hidden.hides(path) && present(workspace.root(), path))
}

/// The public listing's query: the region paths present by `lstat`, and the paths of the
/// region as it stands that its deletion releases. Every path the question will ask about
/// lies at or below one of them: a hidden path present lies at or below a present region
/// path, so a hidden directory is one query path however many files it holds (`Holds/G3`).
fn query(workspace: &Workspace, hidden: &HiddenPaths, standing: &[Vec<u8>]) -> Vec<Vec<u8>> {
    hidden
        .region
        .iter()
        .map(Vec::as_slice)
        .filter(|path| present(workspace.root(), path))
        .chain(released(workspace, hidden, standing))
        .map(<[u8]>::to_vec)
        .collect()
}

/// The public listing, as `remove` reads it.
#[derive(Default)]
struct Listed {
    /// What public Git tracks under the query; none where the listing failed.
    tracked: BTreeSet<Vec<u8>>,
    /// That Git ran the listing and it failed, and why.
    warning: Option<Vec<u8>>,
}

/// Takes the public listing under `query`. One killed by a signal, or that fits on no
/// command line, is the error, which stops `detach` before anything is written.
fn public_listing(workspace: &Workspace, query: &[Vec<u8>]) -> Result<Listed, Failed> {
    // An empty query would list the whole index.
    if query.is_empty() {
        return Ok(Listed::default());
    }
    match listing::public(workspace, query) {
        Ok(tracked) => Ok(Listed {
            tracked,
            warning: None,
        }),
        Err(stopped @ (Failed::TooLong(_) | Failed::Exited(End::Signal(_)))) => Err(stopped),
        Err(failed) => Ok(Listed {
            tracked: BTreeSet::new(),
            warning: Some(
                [
                    b"cannot list what public Git tracks under the hidden paths (",
                    &failed.cause()[..],
                    b"); a path it tracks is visible to it and may not be named, \
                      and none is named as hidden by another worktree",
                ]
                .concat(),
            ),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::links_and_modes::names_every_byte_string;

    #[test]
    fn a_path_that_is_no_name_is_named_though_lstat_finds_nothing_there() {
        let listed = vec![b"notes".to_vec(), b"a/\xff".to_vec()];
        let hidden = HiddenPaths::of(listed, BTreeSet::new());
        let deleted = [
            b".gitdupe".to_vec(),
            b"a/\xff".to_vec(),
            b"gone/\xff".to_vec(),
            b"notes".to_vec(),
        ];
        let named = unnamed(&hidden, &deleted);
        if names_every_byte_string() {
            assert!(named.is_empty());
        } else {
            assert_eq!(named, [&b"a/\xff"[..], b"gone/\xff"]);
        }
    }

    #[test]
    fn under_force_the_paths_on_disk_and_the_region_are_named_the_same() {
        // What `remove` builds where the private repository could not be listed.
        let deleted = [b"a/\xff".to_vec()];
        let unlisted = HiddenPaths::of([vec![], deleted.to_vec()].concat(), BTreeSet::new());
        let named = unnamed(&unlisted, &deleted);
        assert_eq!(named.len(), usize::from(!names_every_byte_string()));
    }
}
