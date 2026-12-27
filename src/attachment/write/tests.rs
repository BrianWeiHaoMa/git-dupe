use super::*;
use crate::links_and_modes::symlink;
use std::path::PathBuf;

/// A directory of its own below the system's temporary directory, removed when the
/// check ends.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Scratch {
        let path =
            std::env::temp_dir().join(format!("git-dupe-write-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        Scratch(path)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn the_outermost_ancestor_that_is_not_a_directory_obstructs_by_lstat() {
    let scratch = Scratch::new("obstruction");
    let root = &scratch.0;
    fs::create_dir_all(root.join("dir/sub")).unwrap();
    fs::create_dir_all(root.join("target/deep")).unwrap();
    fs::write(root.join("file"), "a file\n").unwrap();
    fs::write(root.join("dir/inner"), "a file below a directory\n").unwrap();
    symlink("target", root.join("link")).unwrap();
    symlink("missing", root.join("dangling")).unwrap();
    symlink("../target", root.join("dir/link")).unwrap();

    let mut known = HashMap::new();
    let mut asked = |path: &'static [u8]| obstruction(root, path, &mut known);
    // Nothing in the way: a path at the root, absent ancestors, directories.
    assert_eq!(asked(b"top"), None);
    assert_eq!(asked(b"absent/x/y"), None);
    assert_eq!(asked(b"dir/sub/x"), None);
    // A file, however deep below it.
    assert_eq!(asked(b"file/x"), Some((&b"file"[..], Standing::File)));
    assert_eq!(asked(b"file/x/y/z"), Some((&b"file"[..], Standing::File)));
    assert_eq!(
        asked(b"dir/inner/x"),
        Some((&b"dir/inner"[..], Standing::File))
    );
    // A symbolic link to a directory, a dangling one, and one below a directory; the
    // outermost is named even where a file stands further in.
    assert_eq!(
        asked(b"link/deep/x"),
        Some((&b"link"[..], Standing::SymbolicLink))
    );
    assert_eq!(
        asked(b"dangling/x"),
        Some((&b"dangling"[..], Standing::SymbolicLink))
    );
    assert_eq!(
        asked(b"dir/link/x"),
        Some((&b"dir/link"[..], Standing::SymbolicLink))
    );
    fs::write(root.join("target/deep/file"), "a file beyond a link\n").unwrap();
    assert_eq!(
        asked(b"link/deep/file/x"),
        Some((&b"link"[..], Standing::SymbolicLink))
    );
    // The path itself is no ancestor of its own.
    assert_eq!(asked(b"file"), None);
    assert_eq!(asked(b"link"), None);
}

#[test]
fn the_query_is_the_region_paths_each_at_its_outermost_obstruction() {
    let scratch = Scratch::new("query");
    let root = &scratch.0;
    fs::create_dir_all(root.join("dir")).unwrap();
    fs::write(root.join("file"), "a file\n").unwrap();
    symlink("dir", root.join("link")).unwrap();
    let region: Vec<Vec<u8>> = [
        &b".gitdupe"[..],
        b"dir/a",
        b"file/x",
        b"file/y/z",
        b"link/b",
        b"notes",
        b"unnamed",
    ]
    .iter()
    .map(|path| path.to_vec())
    .collect();
    let mut known = HashMap::new();
    let query = query(root, &region, &mut known, |path| path != b"unnamed");
    // Never more paths, and never more bytes, than the region paths it was made from.
    let expected: Vec<Vec<u8>> = [&b".gitdupe"[..], b"dir/a", b"file", b"link", b"notes"]
        .iter()
        .map(|path| path.to_vec())
        .collect();
    assert_eq!(query, expected);
}

#[test]
fn an_answer_already_had_is_not_asked_again() {
    let scratch = Scratch::new("known");
    let root = &scratch.0;
    fs::write(root.join("file"), "a file\n").unwrap();
    let mut known = HashMap::new();
    assert!(obstruction(root, b"file/x", &mut known).is_some());
    fs::remove_file(root.join("file")).unwrap();
    // The remembered answer stands for the same ancestor.
    assert!(obstruction(root, b"file/y", &mut known).is_some());
    assert_eq!(known.len(), 1);
}

#[test]
fn nested_checkouts_detect_written_present_and_obstructed_and_respect_sparse_and_symlinks() {
    let scratch = Scratch::new("nested");
    let root = &scratch.0;
    // Ordinary directory without `.git`, untracked nested repo, submodule-style `.git`
    // file, nested repo inside nested repo, and a symlink pointing to a Git repo.
    fs::create_dir_all(root.join("ordinary")).unwrap();
    fs::write(root.join("ordinary/notes"), "ok\n").unwrap();

    fs::create_dir_all(root.join("repo/.git")).unwrap();
    fs::write(root.join("repo/present"), "already here\n").unwrap();

    fs::create_dir_all(root.join("sub")).unwrap();
    fs::write(root.join("sub/.git"), "gitdir: ../.git/modules/sub\n").unwrap();
    fs::write(root.join("sub/blocker"), "a file\n").unwrap();

    fs::create_dir_all(root.join("outer/.git")).unwrap();
    fs::create_dir_all(root.join("outer/inner/.git")).unwrap();

    fs::create_dir_all(root.join("sparse-repo/.git")).unwrap();

    let target = root.join("external");
    fs::create_dir_all(target.join(".git")).unwrap();
    fs::write(target.join("notes"), "beyond link\n").unwrap();
    symlink(&target, root.join("link-repo")).unwrap();

    let set =
        |items: &[&[u8]]| -> BTreeSet<Vec<u8>> { items.iter().map(|path| path.to_vec()).collect() };
    let tracked = set(&[
        b"ordinary/notes",
        b"repo/present",
        b"sub/blocker/child",
        b"outer/inner/written",
        b"sparse-repo/absent",
        b"link-repo/notes",
        b".gitdupe",
    ]);
    let written = set(&[b"outer/inner/written"]);
    let dropped = set(&[b"sub/blocker/child"]);

    let found = nested_checkouts_for(root, &tracked, &written, &dropped);
    assert_eq!(found, set(&[b"outer", b"repo", b"sub"]));

    // `nested_checkout_above` matches strictly below each outermost nested checkout,
    // never at the directory itself or on unrelated paths.
    let summary = Written {
        obstructions: BTreeMap::new(),
        kept: BTreeMap::new(),
        unwritten: BTreeSet::new(),
        nested_checkouts: found,
        unreadable_gitdupe: None,
        publicly_tracked: BTreeSet::new(),
    };
    assert_eq!(summary.nested_checkout_above(b"repo"), None);
    assert_eq!(
        summary.nested_checkout_above(b"repo/present"),
        Some(&b"repo"[..])
    );
    assert_eq!(
        summary.nested_checkout_above(b"outer/inner/written"),
        Some(&b"outer"[..])
    );
    assert_eq!(
        summary.nested_checkout_above(b"sub/blocker"),
        Some(&b"sub"[..])
    );
    assert_eq!(summary.nested_checkout_above(b"ordinary/notes"), None);
    assert_eq!(summary.nested_checkout_above(b"link-repo/notes"), None);
}

#[test]
fn gitdupe_kind_classifies_absent_file_directory_and_symlink_by_lstat() {
    let scratch = Scratch::new("gitdupe-kind");
    let root = &scratch.0;
    assert_eq!(gitdupe_kind(root), None);

    fs::write(root.join(".gitdupe"), b"\xff\xfen\0").unwrap();
    assert_eq!(gitdupe_kind(root), Some(GitdupeKind::File));

    fs::remove_file(root.join(".gitdupe")).unwrap();
    fs::create_dir(root.join(".gitdupe")).unwrap();
    assert_eq!(gitdupe_kind(root), Some(GitdupeKind::Directory));

    fs::remove_dir(root.join(".gitdupe")).unwrap();
    symlink("nowhere", root.join(".gitdupe")).unwrap();
    assert_eq!(gitdupe_kind(root), Some(GitdupeKind::SymbolicLink));
}
