//! The nested repository above a path, by `lstat`, and with it whether `git dupe hide` takes
//! the path (G11).
//!
//! A nested repository is a directory holding a `.git` entry of any kind, as G12 and G16
//! count one, whether or not Git would open it. `hide` and `add` refuse a path below one,
//! and so settle's warnings and the hint after a refused list offer `hide` only for a path
//! below none (G25). Both ask `hide_takes`, because the guards' part of it, over two
//! listings, does not look at the disk. The hint after a `mv` decides for itself, and
//! `hide` can refuse what it offers there, a limit `Holds/G19` names.

use std::collections::{BTreeSet, HashMap};
use std::path::Path;

use super::gitdupe;
use crate::guards::{hide, operand};
use crate::runner::locate;

/// What `lstat` found at a proper ancestor below the root.
#[derive(Clone, Copy)]
enum Ancestor {
    /// Absent, a file, or a symbolic link / junction: never descend past it.
    NotDirectory,
    /// A directory with no `.git` entry.
    Directory,
    /// A directory holding a `.git` entry of any kind.
    NestedRepository,
}

/// The nested repositories under `root`. What was found at a directory is kept, so that the
/// number of `lstat`s follows the directories above the paths asked about, not the paths.
pub struct NestedRepositories<'r> {
    root: &'r Path,
    known: HashMap<Vec<u8>, Ancestor>,
}

impl<'r> NestedRepositories<'r> {
    pub fn under(root: &'r Path) -> NestedRepositories<'r> {
        NestedRepositories {
            root,
            known: HashMap::new(),
        }
    }

    /// The outermost proper ancestor of `path` that holds a `.git` entry, looked for from
    /// the root down and beyond nothing that is not a directory, so that `<symlink>/.git`
    /// is never followed.
    pub fn above<'p>(&mut self, path: &'p [u8]) -> Option<&'p [u8]> {
        for ancestor in operand::ancestors(path) {
            let kind = *self.known.entry(ancestor.to_vec()).or_insert_with(|| {
                if !locate::directory_at(self.root, ancestor) {
                    Ancestor::NotDirectory
                } else if locate::nested_repository_at(self.root, ancestor) {
                    Ancestor::NestedRepository
                } else {
                    Ancestor::Directory
                }
            });
            match kind {
                Ancestor::NotDirectory => break,
                Ancestor::Directory => {}
                Ancestor::NestedRepository => return Some(ancestor),
            }
        }
        None
    }
}

/// Whether `git dupe hide -- <path>`, run from the root, would hide `path`: what a line that
/// offers the command asks first (G25). `publicly_tracked` is a public listing that covers
/// `path` and `.gitdupe`. A caller that could not read `.gitdupe` offers nothing and does
/// not ask, because `hide` then refuses every path (F5).
pub fn hide_takes(
    path: &[u8],
    privately_tracked: &BTreeSet<Vec<u8>>,
    publicly_tracked: &BTreeSet<Vec<u8>>,
    nested: &mut NestedRepositories,
) -> bool {
    hide::takes(path, gitdupe::NAME, privately_tracked, publicly_tracked)
        && nested.above(path).is_none()
}
