//! Unit checks for `clean`'s sparse-checkout missing-`.gitignore` refusal and `-x`
//! indexed-ancestor sparing (`Holds/G16`, S4).

use std::collections::BTreeSet;
use std::path::Path;

use super::super::{missing_gitignore, resolved_targets, spare_indexed_ancestors};
use super::{paths, set};

#[test]
fn missing_gitignore_refuses_root_and_nested_off_disk_tracked_ignore_files() {
    let with_tracked_owned = paths(&["pkg", "pkg/build"]);
    let with_tracked: Vec<&[u8]> = with_tracked_owned.iter().map(Vec::as_slice).collect();
    let tracked = set(&["pkg/.gitignore", "pkg/build/kept", "pkg/build/.gitignore"]);

    // Root `.gitignore` tracked and absent on disk: outermost, named on the first ancestor.
    assert_eq!(
        missing_gitignore(&with_tracked, &tracked, true, |_| false),
        Some((&b"pkg"[..], b".gitignore".to_vec()))
    );

    // Root `.gitignore` on disk (or untracked); `pkg/.gitignore` tracked and absent on disk.
    assert_eq!(
        missing_gitignore(&with_tracked, &tracked, false, |_| false),
        Some((&b"pkg/build"[..], b"pkg/.gitignore".to_vec()))
    );

    // `pkg/.gitignore` present on disk: `pkg/build/.gitignore` is inside `pkg/build`, not a
    // proper ancestor of `pkg/build`, so no refusal fires.
    assert_eq!(
        missing_gitignore(&with_tracked, &tracked, false, |path| path
            == b"pkg/.gitignore"),
        None
    );

    // A deeper `with_tracked` ancestor (`pkg/build/sub`) sees `pkg/build/.gitignore` above it.
    let deeper_owned = paths(&["pkg/build", "pkg/build/sub"]);
    let deeper: Vec<&[u8]> = deeper_owned.iter().map(Vec::as_slice).collect();
    assert_eq!(
        missing_gitignore(&deeper, &tracked, false, |path| path == b"pkg/.gitignore"),
        Some((&b"pkg/build/sub"[..], b"pkg/build/.gitignore".to_vec()))
    );

    // Outermost missing `.gitignore` wins when two proper ancestors both lack theirs.
    let deep_owned = paths(&["a/b/c"]);
    let deep: Vec<&[u8]> = deep_owned.iter().map(Vec::as_slice).collect();
    let both = set(&["a/.gitignore", "a/b/.gitignore", "a/b/c/kept"]);
    assert_eq!(
        missing_gitignore(&deep, &both, false, |_| false),
        Some((&b"a/b/c"[..], b"a/.gitignore".to_vec()))
    );

    // Exact byte match: another case from an `icase` listing or a directory named `.gitignore/`
    // does not trigger the refusal.
    let non_matching = set(&["pkg/.GITIGNORE", "pkg/.gitignore/child", "pkg/build/kept"]);
    assert_eq!(
        missing_gitignore(&with_tracked, &non_matching, false, |_| false),
        None
    );

    // No `with_tracked` ancestors: never refuses.
    assert_eq!(missing_gitignore(&[], &tracked, true, |_| false), None);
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
