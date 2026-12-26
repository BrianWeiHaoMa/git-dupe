//! How a literal-operand `git dupe` command (`add`, `add -f`, `unhide`) offered by `hide`
//! or `add` names a root-relative path from the workspace root (G11, G13, G14, G25).
//!
//! Paths free of `*`, `?`, and `[` are named directly from the root. Paths whose parent
//! (or final directory) holds `*`, `?`, or `[` split at the deepest pattern-bearing
//! component so the offered command enters that directory via `git -C <dir>` and passes a
//! pattern-free relative operand — `./.` for `add`/`add -f` when the directory itself is
//! the target (G13's literal-operand form, rather than `.`, which only updates already
//! hidden paths) and `.` for `unhide` — whenever `<dir>` is a real directory inside this
//! workspace (not a symlink, beyond no symlink, and holding neither a nested `.git` entry
//! nor a bare Git directory at itself or any ancestor below the root). Otherwise no
//! literal-operand command exists and callers emit safe `.gitdupe` edit prose.

use std::collections::HashMap;
use std::path::Path;

use crate::guards::operand;
use crate::guards::quoted::shell_word;
use crate::keeper;
use crate::runner::locate::{directory_at, nested_repository_at, present};

/// How a literal-operand `git dupe` command names a path from the workspace root.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum OfferedTarget {
    Root(Vec<u8>),
    InDir {
        dir: Vec<u8>,
        rel: Vec<u8>,
        is_dot: bool,
    },
    None,
}

impl OfferedTarget {
    /// Renders `'git dupe <subcommand> -- <operand>'` or
    /// `'git -C <dir> dupe <subcommand> -- <rel>'`. When `is_dot` is true, `add` subcommands
    /// use `./.` (literal operand) instead of `.` (hidden-paths form).
    pub(super) fn command(&self, subcommand: &[u8]) -> Option<Vec<u8>> {
        match self {
            OfferedTarget::Root(operand) => {
                Some([&b"'git dupe "[..], subcommand, b" -- ", operand, b"'"].concat())
            }
            OfferedTarget::InDir { dir, rel, is_dot } => {
                let operand: &[u8] = if *is_dot && subcommand.starts_with(b"add") {
                    b"./."
                } else {
                    rel.as_slice()
                };
                Some(
                    [
                        &b"'git -C "[..],
                        dir.as_slice(),
                        b" dupe ",
                        subcommand,
                        b" -- ",
                        operand,
                        b"'",
                    ]
                    .concat(),
                )
            }
            OfferedTarget::None => None,
        }
    }
}

/// Splits a path holding `*`, `?`, or `[` at its deepest pattern-bearing component into
/// `(dir, rel, is_dot)`. When the last component itself holds a pattern byte, `dir` is the
/// whole path, `rel` is `.`, and `is_dot` is true.
pub(super) fn split_pattern_dir(path: &[u8]) -> Option<(Vec<u8>, Vec<u8>, bool)> {
    let mut deepest = None;
    let mut start = 0;
    for (at, &byte) in path.iter().enumerate() {
        if byte == b'/' {
            if operand::holds_a_pattern_byte(&path[start..at]) {
                deepest = Some(at);
            }
            start = at + 1;
        }
    }
    if operand::holds_a_pattern_byte(&path[start..]) {
        return Some((path.to_vec(), b".".to_vec(), true));
    }
    let slash = deepest?;
    Some((path[..slash].to_vec(), path[slash + 1..].to_vec(), false))
}

/// Whether `dir` below `root` looks like a bare Git directory (`HEAD`, `objects/`, and
/// `refs/` or `reftable/`), which `git -C` would discover as its own repository instead of
/// the outer workspace.
fn bare_repository_at(root: &Path, dir: &[u8]) -> bool {
    directory_at(root, dir)
        && present(root, &[dir, b"/HEAD"].concat())
        && directory_at(root, &[dir, b"/objects"].concat())
        && (directory_at(root, &[dir, b"/refs"].concat())
            || directory_at(root, &[dir, b"/reftable"].concat()))
}

fn repository_boundary_at(root: &Path, dir: &[u8]) -> bool {
    nested_repository_at(root, dir) || bare_repository_at(root, dir)
}

/// Whether `dir` below `root` is a real directory that `git -C` from the root enters inside
/// this same workspace: exists as a directory by `lstat`, has no symbolic link among its
/// proper ancestors, and holds no nested or bare Git repository at itself or any proper
/// ancestor below `root`.
pub(super) fn usable_dir(root: &Path, dir: &[u8]) -> bool {
    directory_at(root, dir)
        && keeper::link_above(root, dir, &mut HashMap::new()).is_none()
        && !repository_boundary_at(root, dir)
        && operand::ancestors(dir).all(|above| !repository_boundary_at(root, above))
}

/// Chooses the offered command target for `path` given `is_usable_dir`.
pub(super) fn offered_target(path: &[u8], is_usable_dir: impl Fn(&[u8]) -> bool) -> OfferedTarget {
    match split_pattern_dir(path) {
        None => OfferedTarget::Root(shell_word(&operand::offered(path))),
        Some((dir, rel, is_dot)) if is_usable_dir(&dir) => OfferedTarget::InDir {
            dir: shell_word(&dir),
            rel: shell_word(&operand::offered(&rel)),
            is_dot,
        },
        Some(_) => OfferedTarget::None,
    }
}
