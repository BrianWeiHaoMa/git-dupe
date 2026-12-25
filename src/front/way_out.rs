//! The refusal of a list of paths that does not fit on one Git command line, and the way
//! out it names (G23, G25): a directory that `git dupe hide` would take, one hidden path
//! in place of the many in it; or, for `status` where no directory is named, Git's own
//! status of the private repository, which is given no list. `add` and `clean` have no such
//! route: Git's own, unguarded, stage and delete what git-dupe keeps from them.
//!
//! What the code below cannot show:
//!
//! - The directory comes from the list that was refused, never from the hidden paths at
//!   large. Only a path the list holds for being hidden counts: hiding a directory above
//!   one the user named, a staged deletion, or an exclusion leaves the list as it is, or
//!   hides again what was just released.
//! - No size is computed. Whether hiding shortens the list enough is whether the refused
//!   run, as the command would make it then, would start (`Run::fits`): where even every
//!   directory that could be hidden leaves it too long, naming one would send the developer
//!   to hide it for nothing.
//! - Of the directories `hide` would take, the narrowest that holds most of what the widest
//!   does is named, because everything else in it is hidden with it. A list still too long
//!   then names the next.
//! - One public listing and one run that asks whether the words fit, at most, whatever the
//!   number of paths and directories, and none where no two of the paths share a directory
//!   (G22, R4).

use std::collections::{BTreeMap, BTreeSet};

use super::lines::{self, Level};
use super::outcome::{self, Outcome};
use crate::guards::operand;
use crate::guards::quoted::shell_word;
use crate::keeper::{self, GITDUPE, Hidden, NestedRepositories};
use crate::runner::locate::Workspace;

/// G23's refusal of a list of `count` paths, and one `hint:` where hiding a directory is a
/// way out. `hidden` is what the refused command read, and `held` the paths the list holds
/// for being hidden, each gone from it once a directory above the path is hidden. `fits`
/// says whether the refused run would fit once these directories are hidden too.
pub fn refuse(
    workspace: &Workspace,
    hidden: &Hidden,
    count: usize,
    held: &[&[u8]],
    fits: impl FnOnce(&BTreeSet<Vec<u8>>) -> bool,
) -> Outcome {
    let refused = outcome::list_too_long(count);
    if let Some(hide) = hide_line(workspace, hidden, held, fits) {
        lines::write(Level::Hint, &hide);
    }
    refused
}

/// `refuse` for `status`: where hiding a directory is no way out, the `hint:` names Git's own
/// status.
pub fn refuse_status(
    workspace: &Workspace,
    hidden: &Hidden,
    count: usize,
    held: &[&[u8]],
    fits: impl FnOnce(&BTreeSet<Vec<u8>>) -> bool,
) -> Outcome {
    let refused = outcome::list_too_long(count);
    let hide = hide_line(workspace, hidden, held, fits);
    lines::write(Level::Hint, hide.as_deref().unwrap_or(STATUS_LINE));
    refused
}

/// The hint's line where hiding a directory is a way out.
fn hide_line(
    workspace: &Workspace,
    hidden: &Hidden,
    held: &[&[u8]],
    fits: impl FnOnce(&BTreeSet<Vec<u8>>) -> bool,
) -> Option<Vec<u8>> {
    let found = directory(workspace, hidden, held)?;
    fits(&found.widest).then(|| line(&found.named))
}

/// The directory that hiding would put in place of most of `held`, where `hide` takes one.
fn directory(workspace: &Workspace, hidden: &Hidden, held: &[&[u8]]) -> Option<Found> {
    // `hide` refuses while it cannot read the file it would write (F5).
    if hidden.gitdupe.unreadable().is_some() {
        return None;
    }
    let shared = shared(held);
    // What the project tracks below any of them, it tracks below an outermost one.
    let mut query: Vec<Vec<u8>> = shared
        .keys()
        .filter(|directory| operand::ancestors(directory).next().is_none())
        .map(|directory| directory.to_vec())
        .collect();
    if query.is_empty() {
        return None;
    }
    query.push(GITDUPE.to_vec());
    let publicly_tracked = keeper::publicly_tracked_for_a_hint(workspace, &query).ok()?;
    let privately_tracked = &hidden.paths.privately_tracked;
    let mut nested = NestedRepositories::under(workspace.root());
    found(shared, |directory| {
        keeper::hide_takes(directory, privately_tracked, &publicly_tracked, &mut nested)
    })
}

/// The directories above two of `paths` or more, each with how many it holds.
fn shared<'p>(paths: &[&'p [u8]]) -> BTreeMap<&'p [u8], usize> {
    let mut holding = BTreeMap::new();
    for directory in paths.iter().flat_map(|path| operand::ancestors(path)) {
        *holding.entry(directory).or_insert(0) += 1;
    }
    holding.retain(|_, count| *count > 1);
    holding
}

#[derive(Debug, PartialEq, Eq)]
struct Found {
    /// The directory a hint names.
    named: Vec<u8>,
    /// Every directory that can be hidden and lies below no other that can: what hiding
    /// one after another comes to.
    widest: BTreeSet<Vec<u8>>,
}

/// Among the `shared` directories, those `hide` would take, by `takes`: the widest, and the
/// one to name, the narrowest that holds more than half of the paths in the widest that
/// holds the most.
fn found(shared: BTreeMap<&[u8], usize>, mut takes: impl FnMut(&[u8]) -> bool) -> Option<Found> {
    let taken: BTreeMap<&[u8], usize> = shared
        .into_iter()
        .filter(|(directory, _)| takes(directory))
        .collect();
    let widest: Vec<(&[u8], usize)> = taken
        .iter()
        .filter(|(directory, _)| {
            !operand::ancestors(directory).any(|above| taken.contains_key(above))
        })
        .map(|(directory, count)| (*directory, *count))
        .collect();
    // Of those that hold as many, the first in byte order: the last one met is kept.
    let (most, count) = widest.iter().rev().max_by_key(|(_, count)| *count)?;
    // No two directories beside each other hold more than half each, so that these lie one
    // below another, and byte order puts the narrowest last.
    let named = taken
        .iter()
        .filter(|(directory, _)| operand::at_or_below(directory, most))
        .filter(|(_, held)| *held * 2 > *count)
        .map(|(directory, _)| *directory)
        .next_back()?;
    Some(Found {
        named: named.to_vec(),
        widest: widest.iter().map(|(path, _)| path.to_vec()).collect(),
    })
}

/// The hint's line where `status` names no directory. It says what Git's own status leaves
/// out, because the refused one asks for untracked files unless the user's words say not to,
/// and that this is a default, which the user's configuration can change (F2).
const STATUS_LINE: &[u8] = b"'git dupe git status' needs no such list: Git's own status of \
    the private repository shows the changes to the files tracked there and, by default, no \
    untracked file";

/// The hint's line that names a directory. The path is root-relative, and so is the command,
/// as `hide`'s own hint says of `unhide`. It says that all else there is hidden too, because
/// a file the developer means to publish may stand beside the hidden ones.
fn line(directory: &[u8]) -> Vec<u8> {
    [
        directory,
        b" holds hidden paths of that list; run from the root, 'git dupe hide -- ",
        &shell_word(&operand::offered(directory)),
        b"' hides it whole, one path in their place, and with it everything else there, \
          now or later",
    ]
    .concat()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The directory named, and the widest, for a list of `paths` where `hide` refuses
    /// `refused`.
    fn chosen(paths: &[&[u8]], refused: &[&[u8]]) -> Option<(Vec<u8>, Vec<Vec<u8>>)> {
        let found = found(shared(paths), |directory| !refused.contains(&directory))?;
        Some((found.named, found.widest.into_iter().collect()))
    }

    fn named(named: &[u8], widest: &[&[u8]]) -> Option<(Vec<u8>, Vec<Vec<u8>>)> {
        let widest = widest.iter().map(|path| path.to_vec()).collect();
        Some((named.to_vec(), widest))
    }

    #[test]
    fn a_directory_above_one_path_or_none_is_no_way_out() {
        assert_eq!(chosen(&[], &[]), None);
        assert_eq!(chosen(&[b"a", b"b", b".gitdupe"], &[]), None);
        // Beside each other, and sharing a name's beginning, are not together.
        let apart: [&[u8]; 4] = [b"notes/a", b"notes-old/a", b"notesX/a", b"x/notes/a"];
        assert_eq!(chosen(&apart, &[]), None);
        assert_eq!(
            chosen(&[b"notes/a", b"notes/b"], &[]),
            named(b"notes", &[b"notes"])
        );
    }

    #[test]
    fn the_narrowest_directory_that_holds_most_of_them_is_named() {
        let mostly: [&[u8]; 5] = [
            b"work/one",
            b"work/private/deep/a",
            b"work/private/deep/b",
            b"work/private/deep/c",
            b"work/private-old/d",
        ];
        assert_eq!(
            chosen(&mostly, &[]),
            named(b"work/private/deep", &[b"work"])
        );
        // Half is not most.
        let halves: [&[u8]; 4] = [b"n/a/1", b"n/a/2", b"n/b/1", b"n/b/2"];
        assert_eq!(chosen(&halves, &[]), named(b"n", &[b"n"]));
    }

    #[test]
    fn of_the_directories_beside_each_other_the_fullest_is_named_and_then_the_first() {
        let paths: [&[u8]; 6] = [b"a/1", b"b/1", b"b/2", b"b/3", b"c/1", b"c/2"];
        assert_eq!(chosen(&paths, &[]), named(b"b", &[b"b", b"c"]));
        assert_eq!(
            chosen(&[b"b/1", b"b/2", b"a/1", b"a/2"], &[]),
            named(b"a", &[b"a", b"b"])
        );
    }

    #[test]
    fn a_directory_hide_refuses_gives_way_to_those_it_takes() {
        let paths: [&[u8]; 5] = [b"n/a/1", b"n/a/2", b"n/b/1", b"n/b/2", b"n/b/3"];
        // As where the project tracks a path in `n`.
        assert_eq!(chosen(&paths, &[b"n"]), named(b"n/b", &[b"n/a", b"n/b"]));
        // As where `n/b` lies in a nested repository `n`, or its name holds a pattern byte.
        assert_eq!(chosen(&paths, &[b"n/b"]), named(b"n", &[b"n"]));
        assert_eq!(chosen(&paths, &[b"n", b"n/a", b"n/b"]), None);
    }

    #[test]
    fn the_line_offers_a_command_a_shell_hands_the_one_path_and_says_what_goes_with_it() {
        assert_eq!(
            line(b"notes"),
            b"notes holds hidden paths of that list; run from the root, 'git dupe hide -- notes' \
              hides it whole, one path in their place, and with it everything else there, now \
              or later"
        );
        for (directory, offered) in [
            (&b"two $words/n"[..], &b"-- \"two \\$words/n\"'"[..]),
            (b"it's x!!y", b"-- 'it'\\''s x!!y''"),
            (b":x", b"-- ./:x'"),
            (b"-x", b"-- -x'"),
        ] {
            let line = line(directory);
            let found = line.windows(offered.len()).any(|window| window == offered);
            assert!(found, "{}", line.escape_ascii());
        }
    }
}
