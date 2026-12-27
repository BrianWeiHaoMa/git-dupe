//! The hint after a `git dupe mv` that moves a listed directory, a parent of listed paths,
//! or a subdirectory out of a listed ancestor to a place nothing remaining in `.gitdupe`
//! hides (`Holds/G19` entry 10, G25).
//!
//! - Decided from the words, the run's end, `.gitdupe`, the public index, and `lstat`,
//!   never Git's text (R5): after exit 0, for each source that stood before and stands no
//!   more whose new place held nothing before and holds a directory after (no dry run,
//!   help before `--`/`--end-of-options`, failed run, `mv -k` skip, or `git dupe git mv`).
//! - No option of `mv` takes a value, so a dashed word before `--`/`--end-of-options`
//!   other than `-` is an option and the last operand is the destination; `--dry-run`
//!   (prefix >= 3) or short `n` sets dry-run until a later `--no-dry-run` (prefix >= 6).
//! - Each listed path at or below a moved source goes to the deepest such source; remaining
//!   listed paths are `.gitdupe` minus all moved listed paths. Case (a) hides uncovered
//!   mapped `[L_i]` and unhides `L_i`; case (b) hides the new place of a source strictly
//!   below a listed ancestor without unhiding it, advising to check what stands there first.
//! - `.gitdupe` is read only when a directory moved; if any path to hide exists, one
//!   bounded public listing under moved `[L_i]`, partial sources of (b), and paths to hide
//!   follows (G22, `Composition/Keeper`). Any hit moves affected source operands back;
//!   otherwise paths holding `*`, `?`, or `[` fall back to editing `.gitdupe` (G11).

use std::collections::BTreeSet;
use std::path::Path;

use super::lines::{self, Level};
use super::outcome::Outcome;
use crate::guards::operand::{self, Cleaned, NotLiteral};
use crate::guards::quoted::shell_word;
use crate::keeper;
use crate::runner::End;
use crate::runner::locate::{self, Workspace};

/// A source operand and the place Git moves it to, both root-relative.
#[derive(Debug, PartialEq, Eq)]
struct Move {
    from: Vec<u8>,
    to: Vec<u8>,
}

/// One moved source directory that leaves at least one path to hide.
#[derive(Debug, PartialEq, Eq)]
struct Affected<'m> {
    source: &'m Move,
    kind: AffectedKind,
}

#[derive(Debug, PartialEq, Eq)]
enum AffectedKind {
    /// Case (a): all moved listed paths `[L_i]` claimed by this source, plus the uncovered
    /// `(L_i, mapped)` pairs to unhide/hide.
    Listed {
        moved: Vec<Vec<u8>>,
        pairs: Vec<(Vec<u8>, Vec<u8>)>,
    },
    /// Case (b): a subdirectory moved out of a listed ancestor; `source.to` is to hide
    /// while the ancestor stays listed.
    Partial,
}

impl Affected<'_> {
    /// `(old_path, new_path_to_hide)` pairs for this affected source.
    fn pairs(&self) -> Vec<(&[u8], &[u8])> {
        match &self.kind {
            AffectedKind::Listed { pairs, .. } => pairs
                .iter()
                .map(|(old, new)| (old.as_slice(), new.as_slice()))
                .collect(),
            AffectedKind::Partial => vec![(&self.source.from, &self.source.to)],
        }
    }

    /// Old paths checked in the public listing: all moved `[L_i]` for (a), or the partial
    /// source for (b) (`Holds/G19` entry 10).
    fn checked_old(&self) -> Vec<&[u8]> {
        match &self.kind {
            AffectedKind::Listed { moved, .. } => moved.iter().map(Vec::as_slice).collect(),
            AffectedKind::Partial => vec![&self.source.from],
        }
    }
}

/// What a `mv` may have moved, decided from its words and from what stood at its
/// destination before the run.
pub struct Then(Vec<Move>);

/// What the run of `words`, the command word first, may move in `workspace`: each source
/// that stands, to a new place where nothing stands, before the run (deduplicated by source).
pub fn before(words: &[Vec<u8>], workspace: &Workspace) -> Then {
    let root = workspace.root();
    let mut seen = BTreeSet::new();
    let mut found = moves(words, workspace.prefix(), root, |path| {
        locate::directory_at(root, path)
    });
    found.retain(|moved| {
        locate::present(root, &moved.from)
            && !locate::present(root, &moved.to)
            && seen.insert(moved.from.clone())
    });
    Then(found)
}

/// Whether public Git tracks a path at or below any moved listed path, partial source, or
/// path to hide.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PublicCollision {
    None,
    /// Public Git tracks a path under at least one path to hide (`hide` refuses it).
    AtNew,
    /// Public Git tracks a path under a moved listed path or partial source and none under
    /// any path to hide: hiding the new place could hide a publicly tracked file.
    AtOld,
    /// Public Git tracks paths under both old and new places.
    Both,
}

/// Writes the hint after a run that ended as `ended`, where it moved a directory leaving
/// at least one path to hide; a listing that fails or does not fit gives none (G23).
pub fn after(then: Then, ended: &Outcome, workspace: &Workspace) {
    if then.0.is_empty() || !matches!(ended, Outcome::Git(End::Code(0))) {
        return;
    }
    let root = workspace.root();
    let moved_dirs: Vec<&Move> = then
        .0
        .iter()
        .filter(|moved| {
            !locate::present(root, &moved.from) && locate::directory_at(root, &moved.to)
        })
        .collect();
    if moved_dirs.is_empty() {
        return;
    }
    let listed: BTreeSet<Vec<u8>> = keeper::listed_paths(workspace).into_iter().collect();
    if listed.is_empty() {
        return;
    }
    let affected = affected_moves(&moved_dirs, &listed);
    if affected.is_empty() {
        return;
    }
    let query = query_paths(&affected);
    let Ok(tracked) = keeper::publicly_tracked_for_a_hint(workspace, &query) else {
        return;
    };
    let collision = collision_of(&affected, &tracked);
    lines::write(Level::Hint, &line(&affected, collision));
}

/// The moves of `words` from the user's `prefix`, `directory` saying where a directory
/// stands: none for another command, a help request before `--`/`--end-of-options`, or a
/// dry run.
fn moves(
    words: &[Vec<u8>],
    prefix: &[u8],
    root: &Path,
    directory: impl Fn(&[u8]) -> bool,
) -> Vec<Move> {
    let Some((b"mv", rest)) = words
        .split_first()
        .map(|(word, rest)| (word.as_slice(), rest))
    else {
        return Vec::new();
    };
    let mut operands = Vec::new();
    let mut dry = false;
    let mut words = rest.iter().map(Vec::as_slice);
    for word in words.by_ref() {
        match word {
            b"--" | b"--end-of-options" => break,
            b"-h" | b"--help" => return Vec::new(),
            _ if dry_run(word) => dry = true,
            _ if word.len() >= 6 && b"--no-dry-run".starts_with(word) => dry = false,
            _ if word.starts_with(b"-") && word != b"-" => {}
            _ => operands.push(word),
        }
    }
    if dry {
        return Vec::new();
    }
    operands.extend(words);
    let Some((destination, sources)) = operands.split_last() else {
        return Vec::new();
    };
    let (destination, into) = match operand::resolve(destination, prefix, root) {
        Cleaned::Inside(path) => {
            let into = sources.len() > 1 || directory(&path);
            (path, into)
        }
        Cleaned::Root => (Vec::new(), true),
        Cleaned::Outside(_) => return Vec::new(),
    };
    sources
        .iter()
        .filter_map(|source| match operand::resolve(source, prefix, root) {
            Cleaned::Inside(from) if into => {
                let name = from.rsplit(|byte| *byte == b'/').next().unwrap_or(&from);
                let to = if destination.is_empty() {
                    name.to_vec()
                } else {
                    [&destination[..], b"/", name].concat()
                };
                Some(Move { from, to })
            }
            Cleaned::Inside(from) => Some(Move {
                from,
                to: destination.clone(),
            }),
            Cleaned::Root | Cleaned::Outside(_) => None,
        })
        .collect()
}

/// Whether `mv` reads `word` as `--dry-run`: the word or a prefix of it at least three
/// bytes long, which no other long option of `mv` begins with, or a word of short options
/// holding `n`.
fn dry_run(word: &[u8]) -> bool {
    match word.strip_prefix(b"--") {
        Some(_) => word.len() >= 3 && b"--dry-run".starts_with(word),
        None => word.starts_with(b"-") && word.contains(&b'n'),
    }
}

/// Classifies `moved_dirs` against `.gitdupe`'s `listed` paths into case (a) listed moves
/// and case (b) partial-subtree moves (`Holds/G19` entry 10).
fn affected_moves<'m>(moved_dirs: &[&'m Move], listed: &BTreeSet<Vec<u8>>) -> Vec<Affected<'m>> {
    let mut claimed: Vec<Vec<&[u8]>> = vec![Vec::new(); moved_dirs.len()];
    let mut all_moved_listed: BTreeSet<&[u8]> = BTreeSet::new();
    for path in listed {
        // Assign each listed path to the deepest moved source that covers it, so nested
        // multi-source moves like `mv a/b a dst` map `a/b` to `dst/b` rather than `dst/a/b`.
        let owner = moved_dirs
            .iter()
            .enumerate()
            .filter(|(_, moved)| operand::at_or_below(path, &moved.from))
            .max_by_key(|(_, moved)| moved.from.len())
            .map(|(index, _)| index);
        if let Some(index) = owner {
            claimed[index].push(path.as_slice());
            all_moved_listed.insert(path.as_slice());
        }
    }
    let remaining_listed: BTreeSet<Vec<u8>> = listed
        .iter()
        .filter(|path| !all_moved_listed.contains(path.as_slice()))
        .cloned()
        .collect();

    let mut affected = Vec::new();
    for (index, &source) in moved_dirs.iter().enumerate() {
        if !claimed[index].is_empty() {
            let mut pairs = Vec::new();
            for &old in &claimed[index] {
                let mapped = if old == source.from.as_slice() {
                    source.to.clone()
                } else {
                    [&source.to[..], &old[source.from.len()..]].concat()
                };
                if !operand::at_or_below_any(&mapped, &remaining_listed) {
                    pairs.push((old.to_vec(), mapped));
                }
            }
            if !pairs.is_empty() {
                let moved = claimed[index].iter().map(|path| path.to_vec()).collect();
                affected.push(Affected {
                    source,
                    kind: AffectedKind::Listed { moved, pairs },
                });
            }
        } else if operand::ancestors(&source.from).any(|above| listed.contains(above))
            && !operand::at_or_below_any(&source.to, &remaining_listed)
        {
            affected.push(Affected {
                source,
                kind: AffectedKind::Partial,
            });
        }
    }
    affected
}

/// The bounded public-listing query paths for `affected`: moved `[L_i]`, partial sources
/// of (b), and paths to hide, preserving order without duplicates (`Composition/Keeper`).
fn query_paths(affected: &[Affected]) -> Vec<Vec<u8>> {
    let mut query = Vec::new();
    let mut seen = BTreeSet::new();
    for item in affected {
        for path in item
            .checked_old()
            .into_iter()
            .chain(item.pairs().into_iter().map(|(_, new)| new))
        {
            if seen.insert(path) {
                query.push(path.to_vec());
            }
        }
    }
    query
}

/// Classifies publicly tracked hits against `affected`'s old places and paths to hide.
fn collision_of(affected: &[Affected], tracked: &BTreeSet<Vec<u8>>) -> PublicCollision {
    let mut at_old = false;
    let mut at_new = false;
    for item in affected {
        for old in item.checked_old() {
            at_old |= tracked.iter().any(|path| operand::at_or_below(path, old));
        }
        for (_, new) in item.pairs() {
            at_new |= tracked.iter().any(|path| operand::at_or_below(path, new));
        }
    }
    match (at_old, at_new) {
        (false, false) => PublicCollision::None,
        (false, true) => PublicCollision::AtNew,
        (true, false) => PublicCollision::AtOld,
        (true, true) => PublicCollision::Both,
    }
}

/// The hint for `affected`, at least one: where `collision` is not `None`, the project's
/// Git tracking a path under an old place or path to hide, the move of each affected source
/// back.
fn line(affected: &[Affected], collision: PublicCollision) -> Vec<u8> {
    let (mut from, mut to_hide, mut to_unhide, mut partial_new) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for item in affected {
        for (old, new) in item.pairs() {
            from.push(old);
            to_hide.push(new);
            if matches!(item.kind, AffectedKind::Listed { .. }) {
                to_unhide.push(old);
            } else {
                partial_new.push(new);
            }
        }
    }
    let (it, they_stand, they_stood) = match to_hide.as_slice() {
        [_] => (&b"it"[..], &b"it stands"[..], &b"it stood"[..]),
        _ => (&b"them"[..], &b"they stand"[..], &b"they stood"[..]),
    };
    let mut lead = [
        &listing(&from)[..],
        b" moved to ",
        &listing(&to_hide),
        b", which .gitdupe does not list, so that what the private repository does not \
          track where ",
        they_stand,
        b" now is visible to public Git",
    ]
    .concat();
    if collision != PublicCollision::None {
        lead.extend_from_slice(&move_back_tail(
            affected,
            from.len(),
            they_stand,
            they_stood,
            collision,
        ));
        return lead;
    }
    lead.extend_from_slice(b"; ");
    if !partial_new.is_empty() {
        lead.extend_from_slice(b"check what stands at ");
        lead.extend_from_slice(&listing(&partial_new));
        lead.extend_from_slice(b" first, then ");
    }
    lead.extend_from_slice(&remedy(&to_hide, &to_unhide, !partial_new.is_empty(), it));
    lead
}

/// The hide/unhide commands, or `.gitdupe` edit prose when a path holds a pattern byte.
fn remedy(to_hide: &[&[u8]], to_unhide: &[&[u8]], has_partial: bool, it: &[u8]) -> Vec<u8> {
    let offerable = to_hide
        .iter()
        .chain(to_unhide)
        .all(|path| operand::literal(&operand::offered(path)) != Err(NotLiteral::Pattern));
    if offerable {
        let mut out = [
            &b"run from the root, 'git dupe hide --"[..],
            &operands(to_hide),
        ]
        .concat();
        if to_unhide.is_empty() {
            out.extend_from_slice(b"' hides ");
            out.extend_from_slice(it);
            out.extend_from_slice(b", leaving existing .gitdupe entries in place");
        } else {
            out.extend_from_slice(b"' and then 'git dupe unhide --");
            out.extend_from_slice(&operands(to_unhide));
            if has_partial {
                out.extend_from_slice(b"' update the listing");
            } else {
                out.extend_from_slice(b"' move the listing with ");
                out.extend_from_slice(it);
            }
        }
        return out;
    }
    let stage = b", and run 'git dupe add -- .gitdupe' from the root to stage it";
    let head = if to_unhide.is_empty() {
        [&b"edit .gitdupe to add "[..], &listing(to_hide)].concat()
    } else if has_partial {
        [
            &b"edit .gitdupe to add "[..],
            &listing(to_hide),
            b" and remove ",
            &listing(to_unhide),
        ]
        .concat()
    } else {
        [
            &b"edit .gitdupe so that it lists "[..],
            &listing(to_hide),
            b" in place of ",
            &listing(to_unhide),
        ]
        .concat()
    };
    [&head[..], stage].concat()
}

/// The move-back suffix when public Git tracks a path under an old place or path to hide,
/// moving each affected source operand back to its source.
fn move_back_tail(
    affected: &[Affected],
    moved_count: usize,
    they_stand: &[u8],
    they_stood: &[u8],
    collision: PublicCollision,
) -> Vec<u8> {
    let backs: Vec<Vec<u8>> = affected
        .iter()
        .map(|item| {
            [
                &b"'git dupe mv --"[..],
                &operands(&[&item.source.to, &item.source.from]),
                b"'",
            ]
            .concat()
        })
        .collect();
    let backs: Vec<&[u8]> = backs.iter().map(Vec::as_slice).collect();
    let reason: Vec<u8> = match collision {
        PublicCollision::AtNew => {
            b", and public Git tracks a path there, so that git dupe hide refuses it; ".to_vec()
        }
        PublicCollision::AtOld => [
            &b", and public Git tracks a path where "[..],
            they_stood,
            b", so hiding where ",
            they_stand,
            b" now could hide a publicly tracked file; ",
        ]
        .concat(),
        PublicCollision::Both => [
            &b", and public Git tracks paths where "[..],
            they_stood,
            b" and where ",
            they_stand,
            b" now, so that git dupe hide refuses it; ",
        ]
        .concat(),
        PublicCollision::None => unreachable!(),
    };
    let tail: &[u8] = match (backs.len(), moved_count) {
        (1, 1) => b" moves it back",
        (1, _) => b" moves them back",
        (_, _) => b" move them back",
    };
    [&reason[..], b"run from the root, ", &listing(&backs), tail].concat()
}

/// `paths` as operands of one command, each after a space.
fn operands(paths: &[&[u8]]) -> Vec<u8> {
    paths
        .iter()
        .flat_map(|path| [&b" "[..], &shell_word(&operand::offered(path))].concat())
        .collect()
}

/// `paths` named in a sentence: joined with commas and a final `and`.
fn listing(paths: &[&[u8]]) -> Vec<u8> {
    match paths {
        [] => Vec::new(),
        [one] => one.to_vec(),
        [first, second] => [first, &b" and "[..], second].concat(),
        [rest @ .., last] => {
            let mut joined: Vec<u8> = rest
                .iter()
                .flat_map(|path| [path, &b", "[..]].concat())
                .collect();
            joined.extend_from_slice(b"and ");
            joined.extend_from_slice(last);
            joined
        }
    }
}

#[cfg(test)]
mod tests;
