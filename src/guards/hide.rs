//! The hide decision's refusals: what must not become a line of `.gitdupe`, decided over
//! a public listing the caller took before anything is written (F5, G11).
//!
//! Both are decided here and nowhere else, for `hide` and for every other command that
//! hides a path. `.gitdupe` is queried beside the paths only for F5's refusal: it is
//! counted for G11's only when it lies at or below a given path.

use std::collections::BTreeSet;

use super::operand::{self, at_or_below};

/// Why the given paths are not hidden.
#[derive(Debug, PartialEq, Eq)]
pub enum Refusal {
    /// `.gitdupe` is publicly tracked and not privately tracked (F5).
    TracksGitdupe,
    /// `count` publicly tracked paths lie at or below the given paths `under`, a path
    /// tracked by both repositories among them (G11).
    PubliclyTracked { count: usize, under: Vec<Vec<u8>> },
}

/// F5's refusal alone, for a command that rewrites `.gitdupe` without hiding a path.
pub fn gitdupe_refusal(
    gitdupe: &[u8],
    privately_tracked: &BTreeSet<Vec<u8>>,
    publicly_tracked: &BTreeSet<Vec<u8>>,
) -> Option<Refusal> {
    (publicly_tracked.contains(gitdupe) && !privately_tracked.contains(gitdupe))
        .then_some(Refusal::TracksGitdupe)
}

/// The refusal of hiding `paths`, F5's first, or `None` when they may be hidden.
/// `publicly_tracked` is the public listing under `paths` and `.gitdupe`.
pub fn refusal(
    paths: &[Vec<u8>],
    gitdupe: &[u8],
    privately_tracked: &BTreeSet<Vec<u8>>,
    publicly_tracked: &BTreeSet<Vec<u8>>,
) -> Option<Refusal> {
    if let Some(refusal) = gitdupe_refusal(gitdupe, privately_tracked, publicly_tracked) {
        return Some(refusal);
    }
    let mut under: Vec<Vec<u8>> = Vec::new();
    for path in paths {
        if holds_publicly_tracked(path, publicly_tracked) && !under.contains(path) {
            under.push(path.clone());
        }
    }
    if under.is_empty() {
        return None;
    }
    let count = publicly_tracked
        .iter()
        .filter(|tracked| paths.iter().any(|path| at_or_below(tracked, path)))
        .count();
    Some(Refusal::PubliclyTracked { count, under })
}

/// G11's rule: the project tracks something at or below `path`.
fn holds_publicly_tracked(path: &[u8], publicly_tracked: &BTreeSet<Vec<u8>>) -> bool {
    operand::any_at_or_below(publicly_tracked, path)
}

/// Whether `git dupe hide -- <path>`, run from the root, passes `refusal`, the operand a
/// line offers for `path` (`operand::offered`) being read as that literal path.
/// `publicly_tracked` is a public listing that covers `path` and `.gitdupe`. The refusal
/// below a nested repository is not among these: a line that offers the command asks
/// `keeper::hide_takes`, which adds it.
pub fn takes(
    path: &[u8],
    gitdupe: &[u8],
    privately_tracked: &BTreeSet<Vec<u8>>,
    publicly_tracked: &BTreeSet<Vec<u8>>,
) -> bool {
    operand::literal(&operand::offered(path)).is_ok()
        && gitdupe_refusal(gitdupe, privately_tracked, publicly_tracked).is_none()
        && !holds_publicly_tracked(path, publicly_tracked)
}

/// What a list of `paths` holds once `directories` are hidden: each path at or below none of
/// them, and each of them, in byte order.
pub fn once_hidden(paths: &[Vec<u8>], directories: &BTreeSet<Vec<u8>>) -> Vec<Vec<u8>> {
    let staying = paths
        .iter()
        .filter(|path| !operand::at_or_below_any(path, directories));
    let once: BTreeSet<&Vec<u8>> = staying.chain(directories).collect();
    once.into_iter().cloned().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const GITDUPE: &[u8] = b".gitdupe";

    fn set(paths: &[&[u8]]) -> BTreeSet<Vec<u8>> {
        paths.iter().map(|path| path.to_vec()).collect()
    }

    fn paths(paths: &[&[u8]]) -> Vec<Vec<u8>> {
        paths.iter().map(|path| path.to_vec()).collect()
    }

    fn refused(given: &[&[u8]], private: &[&[u8]], public: &[&[u8]]) -> Option<Refusal> {
        refusal(&paths(given), GITDUPE, &set(private), &set(public))
    }

    fn tracked(count: usize, under: &[&[u8]]) -> Option<Refusal> {
        Some(Refusal::PubliclyTracked {
            count,
            under: paths(under),
        })
    }

    #[test]
    fn a_publicly_tracked_path_or_one_below_is_refused_with_their_count() {
        assert_eq!(
            refused(&[b"README.md"], &[], &[b"README.md"]),
            tracked(1, &[b"README.md"])
        );
        assert_eq!(
            refused(&[b"docs"], &[], &[b"docs/design.md", b"docs/api.md"]),
            tracked(2, &[b"docs"])
        );
        // Every publicly tracked path under any given path, each once; the given paths
        // holding one, in the order given, each once.
        assert_eq!(
            refused(
                &[b"notes", b"docs", b"docs/api.md", b"README.md", b"docs"],
                &[],
                &[b"docs/design.md", b"docs/api.md", b"README.md"]
            ),
            tracked(3, &[b"docs", b"docs/api.md", b"README.md"])
        );
    }

    #[test]
    fn a_path_tracked_by_both_counts_and_gitdupe_counts_only_below_a_given_path() {
        assert_eq!(
            refused(&[b"conf"], &[b"conf/local.ini"], &[b"conf/local.ini"]),
            tracked(1, &[b"conf"])
        );
        // `.gitdupe` tracked by both is queried but lies below no given path.
        assert_eq!(
            refused(
                &[b"docs"],
                &[GITDUPE],
                &[b"docs/design.md", b"docs/api.md", GITDUPE]
            ),
            tracked(2, &[b"docs"])
        );
        assert_eq!(refused(&[b"x"], &[GITDUPE], &[GITDUPE]), None);
        assert_eq!(
            refused(&[GITDUPE], &[GITDUPE], &[GITDUPE]),
            tracked(1, &[GITDUPE])
        );
    }

    #[test]
    fn a_publicly_tracked_gitdupe_not_privately_tracked_refuses_first() {
        assert_eq!(
            refused(&[b"x"], &[], &[GITDUPE]),
            Some(Refusal::TracksGitdupe)
        );
        assert_eq!(
            refused(&[b"README.md"], &[], &[GITDUPE, b"README.md"]),
            Some(Refusal::TracksGitdupe)
        );
        assert_eq!(
            gitdupe_refusal(GITDUPE, &set(&[]), &set(&[GITDUPE])),
            Some(Refusal::TracksGitdupe)
        );
        assert_eq!(
            gitdupe_refusal(GITDUPE, &set(&[GITDUPE]), &set(&[GITDUPE])),
            None
        );
        assert_eq!(gitdupe_refusal(GITDUPE, &set(&[]), &set(&[])), None);
    }

    #[test]
    fn a_line_offers_hide_only_for_a_path_it_takes() {
        let taken = |path: &[u8], private: &[&[u8]], public: &[&[u8]]| {
            takes(path, GITDUPE, &set(private), &set(public))
        };
        assert!(taken(b"notes", &[b"notes/a"], &[b"notes-old/a", b"notesX"]));
        // Offered as `./:x`.
        assert!(taken(b":x", &[], &[]));
        for pattern in [&b"a[1]"[..], b"a*", b"a?/b"] {
            assert!(!taken(pattern, &[], &[]));
        }
        for public in [&b"notes"[..], b"notes/shared.md", b"notes/a/b"] {
            assert!(!taken(b"notes", &[public], &[public]));
        }
        assert!(!taken(b"notes", &[], &[GITDUPE]));
        assert!(taken(b"notes", &[GITDUPE], &[GITDUPE]));
    }

    #[test]
    fn a_hidden_directory_stands_in_place_of_the_paths_it_holds() {
        let paths =
            |paths: &[&[u8]]| -> Vec<Vec<u8>> { paths.iter().map(|path| path.to_vec()).collect() };
        let hidden = paths(&[b".gitdupe", b"n-old/a", b"n/a", b"n/b/c", b"x"]);
        assert_eq!(
            once_hidden(&hidden, &set(&[b"n"])),
            paths(&[b".gitdupe", b"n", b"n-old/a", b"x"])
        );
        assert_eq!(once_hidden(&hidden, &set(&[])), hidden);
    }

    #[test]
    fn nothing_public_at_or_below_the_paths_refuses_nothing() {
        assert_eq!(refused(&[b"notes"], &[], &[]), None);
        // Above, beside, and sharing a name's beginning are not below.
        assert_eq!(
            refused(
                &[b"docs/design.md/x", b"notes"],
                &[],
                &[b"docs/design.md", b"notes-old/a", b"notesx"]
            ),
            None
        );
        // A privately tracked file below the path is no refusal.
        assert_eq!(refused(&[b"notes"], &[b"notes/today.md"], &[]), None);
    }
}
