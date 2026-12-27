//! Unit checks for `clean`'s sparse-checkout missing-`.gitignore` refusal and `-x`
//! indexed-ancestor sparing (`Holds/G16`, G22, S4, S5, R9).

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use super::super::{missing_gitignore, resolved_targets, spare_indexed_ancestors};
use super::{paths, set};

#[test]
fn missing_gitignore_refuses_root_and_nested_off_disk_tracked_ignore_files() {
    let askable = paths(&["pkg", "pkg/build"]);
    let no_index: Vec<&[u8]> = askable.iter().map(Vec::as_slice).collect();
    let tracked = set(&["pkg/.gitignore", "pkg/build/kept", "pkg/build/.gitignore"]);
    let exact_names = |parent: &[u8]| match parent {
        b"" => Some(paths(&["pkg", "a"])),
        b"pkg" => Some(paths(&["build"])),
        b"a" => Some(paths(&["b"])),
        _ => Some(Vec::new()),
    };

    // Root `.gitignore` tracked and absent on disk: outermost, named on the first ancestor.
    assert_eq!(
        missing_gitignore(
            &askable,
            &no_index,
            &tracked,
            true,
            |_| false,
            |_| true,
            exact_names
        ),
        Some((&b"pkg"[..], b".gitignore".to_vec()))
    );

    // Root `.gitignore` on disk (or untracked); `pkg/.gitignore` tracked and absent on disk.
    assert_eq!(
        missing_gitignore(
            &askable,
            &no_index,
            &tracked,
            false,
            |_| false,
            |_| true,
            exact_names
        ),
        Some((&b"pkg/build"[..], b"pkg/.gitignore".to_vec()))
    );

    // `pkg/.gitignore` readable on disk: `pkg/build/.gitignore` is inside `pkg/build`, not a
    // proper ancestor of `pkg/build`, so no refusal fires.
    assert_eq!(
        missing_gitignore(
            &askable,
            &no_index,
            &tracked,
            false,
            |path| path == b"pkg/.gitignore",
            |_| true,
            exact_names
        ),
        None
    );

    // A deeper `no_index` ancestor (`pkg/build/sub`) sees `pkg/build/.gitignore` above it.
    let deeper = paths(&["pkg/build", "pkg/build/sub"]);
    let deeper_no_index: Vec<&[u8]> = deeper.iter().map(Vec::as_slice).collect();
    assert_eq!(
        missing_gitignore(
            &deeper,
            &deeper_no_index,
            &tracked,
            false,
            |path| path == b"pkg/.gitignore",
            |_| true,
            exact_names
        ),
        Some((&b"pkg/build/sub"[..], b"pkg/build/.gitignore".to_vec()))
    );

    // Outermost missing `.gitignore` wins when two proper ancestors both lack theirs.
    let deep = paths(&["a/b/c"]);
    let deep_no_index: Vec<&[u8]> = deep.iter().map(Vec::as_slice).collect();
    let both = set(&["a/.gitignore", "a/b/.gitignore", "a/b/c/kept"]);
    assert_eq!(
        missing_gitignore(
            &deep,
            &deep_no_index,
            &both,
            false,
            |_| false,
            |_| true,
            exact_names
        ),
        Some((&b"a/b/c"[..], b"a/.gitignore".to_vec()))
    );

    // Exact `.gitignore` basename match: `.GITIGNORE` or a directory `.gitignore/child`
    // does not count.
    let non_matching = set(&["pkg/.GITIGNORE", "pkg/.gitignore/child", "pkg/build/kept"]);
    assert_eq!(
        missing_gitignore(
            &askable,
            &no_index,
            &non_matching,
            false,
            |_| false,
            |_| true,
            exact_names
        ),
        None
    );

    // No askable ancestors: never refuses.
    assert_eq!(
        missing_gitignore(&[], &[], &tracked, true, |_| false, |_| true, exact_names),
        None
    );
}

#[test]
fn missing_gitignore_handles_differing_on_disk_spelling_for_indexed_and_no_index_ancestors() {
    let askable = paths(&["tree/build"]);
    let no_index_all: Vec<&[u8]> = askable.iter().map(Vec::as_slice).collect();
    let tracked = set(&["Tree/.gitignore"]);

    // Indexed ancestor (`no_index` empty): on-disk `Tree` differs from `tree` -> refuses.
    assert_eq!(
        missing_gitignore(
            &askable,
            &[],
            &tracked,
            false,
            |_| false,
            |dir| dir == b"tree",
            |parent| (parent == b"").then(|| paths(&["Tree"])),
        ),
        Some((&b"tree/build"[..], b"Tree/.gitignore".to_vec()))
    );

    // Indexed ancestor: exact on-disk `tree` (case-sensitive Linux) -> does NOT refuse on
    // `Tree/.gitignore` or even missing `tree/.gitignore`.
    let both_tracked = set(&["Tree/.gitignore", "tree/.gitignore"]);
    assert_eq!(
        missing_gitignore(
            &askable,
            &[],
            &both_tracked,
            false,
            |_| false,
            |dir| dir == b"tree",
            |parent| (parent == b"").then(|| paths(&["tree"])),
        ),
        None
    );

    // Absent directory on disk (`directory_at == false`): does NOT differ on disk, never
    // calls `names_in`, does NOT refuse indexed ancestor or `no_index` ancestor over
    // case-variant `Tree/.gitignore`.
    let read_calls = RefCell::new(0usize);
    assert_eq!(
        missing_gitignore(
            &askable,
            &no_index_all,
            &tracked,
            false,
            |_| false,
            |_| false,
            |_| {
                *read_calls.borrow_mut() += 1;
                None
            },
        ),
        None
    );
    assert_eq!(*read_calls.borrow(), 0);

    // `no_index` ancestor with exact on-disk `tree` and both `Tree/.gitignore` and
    // `tree/.gitignore` missing: does not differ on disk, so picks exact `tree/.gitignore`
    // rather than byte-earlier `Tree/.gitignore`.
    assert_eq!(
        missing_gitignore(
            &askable,
            &no_index_all,
            &both_tracked,
            false,
            |_| false,
            |dir| dir == b"tree",
            |parent| (parent == b"").then(|| paths(&["tree"])),
        ),
        Some((&b"tree/build"[..], b"tree/.gitignore".to_vec()))
    );

    // Same setup, but on-disk is `Tree` (differs): picks first in byte order (`Tree/.gitignore`).
    assert_eq!(
        missing_gitignore(
            &askable,
            &no_index_all,
            &both_tracked,
            false,
            |_| false,
            |dir| dir == b"tree",
            |parent| (parent == b"").then(|| paths(&["Tree"])),
        ),
        Some((&b"tree/build"[..], b"Tree/.gitignore".to_vec()))
    );

    // `no_index` ancestor with exact on-disk `tree`, `Tree/.gitignore` missing and
    // `tree/.gitignore` readable: does NOT refuse.
    assert_eq!(
        missing_gitignore(
            &askable,
            &no_index_all,
            &both_tracked,
            false,
            |p| p == b"tree/.gitignore",
            |dir| dir == b"tree",
            |parent| (parent == b"").then(|| paths(&["tree"])),
        ),
        None
    );

    // Reverse case on case-insensitive FS: indexed ancestor `a/cache`, tracked `a/.gitignore`
    // missing, on-disk `A` differs -> refuses naming `a/cache` and `a/.gitignore`.
    assert_eq!(
        missing_gitignore(
            &paths(&["a/cache"]),
            &[],
            &set(&["a/.gitignore"]),
            false,
            |_| false,
            |dir| dir == b"a",
            |parent| (parent == b"").then(|| paths(&["A"])),
        ),
        Some((&b"a/cache"[..], b"a/.gitignore".to_vec()))
    );

    // Deep differing component (`a/b` where `a` is exact and `b` is `B` on disk) and
    // unreadable parent directory (`names_in` returns `None`) both count as differing.
    assert_eq!(
        missing_gitignore(
            &paths(&["a/b/c"]),
            &[],
            &set(&["a/B/.gitignore"]),
            false,
            |_| false,
            |dir| dir == b"a/b",
            |parent| match parent {
                b"" => Some(paths(&["a"])),
                b"a" => Some(paths(&["B"])),
                _ => None,
            },
        ),
        Some((&b"a/b/c"[..], b"a/B/.gitignore".to_vec()))
    );
    assert_eq!(
        missing_gitignore(
            &paths(&["a/b/c"]),
            &[],
            &set(&["a/b/.gitignore"]),
            false,
            |_| false,
            |dir| dir == b"a/b",
            |parent| match parent {
                b"" => Some(paths(&["a"])),
                b"a" => None,
                _ => None,
            },
        ),
        Some((&b"a/b/c"[..], b"a/b/.gitignore".to_vec()))
    );

    // Decomposed NFD directory on disk (`Cafe\u{0301}`) vs NFC `<dir>` (`Caf\u{00e9}`).
    let nfc_dir = "Caf\u{00e9}";
    let nfd_dir = "Cafe\u{0301}";
    let nfc_anc = format!("{nfc_dir}/build");
    let nfc_ig = format!("{nfc_dir}/.gitignore");
    assert_eq!(
        missing_gitignore(
            &[nfc_anc.as_bytes().to_vec()],
            &[],
            &BTreeSet::from([nfc_ig.as_bytes().to_vec()]),
            false,
            |_| false,
            |dir| dir == nfc_dir.as_bytes(),
            |parent| (parent == b"").then(|| vec![nfd_dir.as_bytes().to_vec()]),
        ),
        Some((nfc_anc.as_bytes(), nfc_ig.into_bytes()))
    );

    // Unified byte order across indexed and `no_index` ancestors: `a/build` (indexed,
    // differing `a`) is reported before `b/build` (`no_index`, missing root `.gitignore`).
    let mixed_askable = paths(&["a/build", "b/build"]);
    assert_eq!(
        missing_gitignore(
            &mixed_askable,
            &[b"b/build".as_slice()],
            &set(&["A/.gitignore"]),
            true,
            |_| false,
            |dir| dir == b"a",
            |parent| (parent == b"").then(|| paths(&["A"])),
        ),
        Some((&b"a/build"[..], b"A/.gitignore".to_vec()))
    );
}

#[test]
fn missing_gitignore_reads_each_parent_directory_at_most_once_and_only_when_needed() {
    let askable = paths(&["a/b/x", "a/b/y", "a/c/z"]);
    let tracked = set(&["A/.gitignore", "a/B/.gitignore"]);

    // When all tracked `.gitignore` files are readable, `names_in` is never called.
    let calls: RefCell<BTreeMap<Vec<u8>, usize>> = RefCell::new(BTreeMap::new());
    assert_eq!(
        missing_gitignore(
            &askable,
            &[],
            &tracked,
            false,
            |_| true,
            |_| true,
            |parent| {
                *calls.borrow_mut().entry(parent.to_vec()).or_insert(0) += 1;
                Some(paths(&["a", "b"]))
            },
        ),
        None
    );
    assert!(calls.borrow().is_empty());

    // When missing `.gitignore` files exist on exact-spelling dirs, each parent is read at
    // most once across all three askable ancestors.
    assert_eq!(
        missing_gitignore(
            &askable,
            &[],
            &tracked,
            false,
            |_| false,
            |_| true,
            |parent| {
                *calls.borrow_mut().entry(parent.to_vec()).or_insert(0) += 1;
                match parent {
                    b"" => Some(paths(&["a"])),
                    b"a" => Some(paths(&["b", "c"])),
                    _ => Some(Vec::new()),
                }
            },
        ),
        None
    );
    assert_eq!(
        *calls.borrow(),
        BTreeMap::from([(b"".to_vec(), 1), (b"a".to_vec(), 1)])
    );
}

#[test]
fn spare_indexed_ancestors_collapses_exact_entries_unless_a_target_reaches_strictly_below() {
    let spared = paths(&[
        ".gitdupe",
        "cache/keep1",
        "cache/sub/keep2",
        "sub/file/draft",
        "dir/keep",
        "other/keep",
    ]);
    // Exact entries `cache` and `sub/file`; `dir` has only a tracked descendant `dir/pub.txt`;
    // `Other` differs in case.
    let tracked = set(&["cache", "sub/file", "dir/pub.txt", "Other"]);

    // Root with no pathspec: exact ancestors collapse and deduplicate; descendant and case
    // mismatch stay individual.
    assert_eq!(
        spare_indexed_ancestors(&spared, &tracked, &[]),
        paths(&[".gitdupe", "cache", "sub/file", "dir/keep", "other/keep"])
    );

    // Target equal to `cache` or above `sub/file` or disjoint: still collapses.
    for targets in [
        paths(&["cache"]),
        paths(&["sub"]),
        paths(&["sub", "elsewhere"]),
        paths(&["cache2/junk"]),
    ] {
        assert_eq!(
            spare_indexed_ancestors(&spared, &tracked, &targets),
            paths(&[".gitdupe", "cache", "sub/file", "dir/keep", "other/keep"]),
            "{targets:?}"
        );
    }

    // Target strictly below `cache`: `cache` paths stay individual while `sub/file` still
    // collapses.
    assert_eq!(
        spare_indexed_ancestors(&spared, &tracked, &paths(&["cache/junk"])),
        paths(&[
            ".gitdupe",
            "cache/keep1",
            "cache/sub/keep2",
            "sub/file",
            "dir/keep",
            "other/keep",
        ])
    );

    // Target strictly below `sub/file` (deep): `sub/file` stays individual while `cache` still
    // collapses.
    assert_eq!(
        spare_indexed_ancestors(&spared, &tracked, &paths(&["sub/file/deep/x"])),
        paths(&[
            ".gitdupe",
            "cache",
            "sub/file/draft",
            "dir/keep",
            "other/keep",
        ])
    );

    // Empty tracked set changes nothing.
    assert_eq!(
        spare_indexed_ancestors(&spared, &BTreeSet::new(), &[]),
        spared
    );

    // Unmerged directory/file conflict (both `cache` and `cache/public` in the index): plain
    // `git clean -x` enters `cache/`, so `cache/keep1` must not collapse to `cache`.
    let conflicted = set(&["cache", "cache/public", "sub/file"]);
    assert_eq!(
        spare_indexed_ancestors(&spared, &conflicted, &[]),
        paths(&[
            ".gitdupe",
            "cache/keep1",
            "cache/sub/keep2",
            "sub/file",
            "dir/keep",
            "other/keep",
        ])
    );
}

#[test]
fn resolved_targets_handles_prefix_operands_root_outside_and_empty_words() {
    let root = Path::new("/proj");
    // No operands: uses prefix (empty at root).
    assert!(resolved_targets(&[], b"", root).is_empty());
    assert_eq!(
        resolved_targets(&[], b"sub/cache/", root),
        paths(&["sub/cache"])
    );
    assert_eq!(
        resolved_targets(&[], b"sub/cache/deep/", root),
        paths(&["sub/cache/deep"])
    );

    // Explicit operands override prefix; empty words, `:/`, and paths outside root contribute
    // no target strictly below any ancestor.
    assert_eq!(
        resolved_targets(&[b".."], b"sub/cache/deep/", root),
        paths(&["sub/cache"])
    );
    assert_eq!(
        resolved_targets(&[b"."], b"sub/cache/deep/", root),
        paths(&["sub/cache/deep"])
    );
    assert_eq!(
        resolved_targets(&[b"junk"], b"sub/cache/", root),
        paths(&["sub/cache/junk"])
    );
    assert!(
        resolved_targets(
            &[b"", b":/", b"../../../../outside"],
            b"sub/cache/deep/",
            root
        )
        .is_empty()
    );
    assert_eq!(
        resolved_targets(&[b"../../../other"], b"sub/cache/deep/", root),
        paths(&["other"])
    );
}
