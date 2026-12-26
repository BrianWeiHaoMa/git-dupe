//! `git dupe clean` when a publicly tracked file has been replaced on disk by a
//! directory holding a hidden path: under `-x` without `-X`, `-e`, or a non-literal
//! pathspec, sparing the directory whole matches plain `git clean -x` unless an explicit
//! pathspec or starting directory reaches strictly below it; `-fd`, `-fdX`, `-e`, and
//! non-literal pathspecs still enter it while sparing hidden paths (G16, `Holds/G16`, S4).

use std::fs;
use std::path::Path;

use crate::harness::{End, Scenario, Twin, copy, under_each_release, write};

/// Creates a workspace where publicly tracked files `cache` and `sub/cache` have been
/// replaced on disk by directories holding hidden files (`cache/keep`, `cache/keep2`,
/// `sub/cache/keep`) beside untracked and ignored siblings (`junk`, `junk.ign`,
/// `deep/subjunk`), plus an untracked `scratch.txt` and `other/loose.txt`.
fn replaced_file_workspace(s: &Scenario, dir: &Path) {
    s.attached_repository(dir);
    write(dir, ".gitignore", b"*.ign\n");
    write(dir, "cache", b"public file\n");
    write(dir, "sub/cache", b"nested public file\n");
    s.git(["add", "--", ".gitignore", "cache", "sub/cache"])
        .from(dir)
        .succeeds();
    s.commit_public(dir);

    fs::remove_file(dir.join("cache")).unwrap();
    fs::remove_file(dir.join("sub/cache")).unwrap();

    for path in [
        "cache/keep",
        "cache/keep2",
        "cache/junk",
        "cache/junk.ign",
        "cache/deep/subjunk",
        "sub/cache/keep",
        "sub/cache/junk",
        "sub/cache/junk.ign",
        "sub/cache/deep/subjunk",
        "scratch.txt",
        "other/loose.txt",
    ] {
        write(dir, path, format!("{path}\n").as_bytes());
    }
    s.git([
        "dupe",
        "hide",
        "cache/keep",
        "cache/keep2",
        "sub/cache/keep",
    ])
    .from(dir)
    .succeeds();
    s.git(["dupe", "status"]).from(dir).succeeds();
}

#[test]
fn indexed_file_replaced_by_directory_matches_plain_clean_across_modes_and_targets() {
    under_each_release(|s| {
        let built = s.dir().join("workspace");
        replaced_file_workspace(s, &built);

        let spared = [".gitdupe", "cache/keep", "cache/keep2", "sub/cache/keep"];
        let twin = Twin::of(s, &built, &spared);

        // Forms where plain `git clean` skips `cache/` and `sub/cache/` whole: both `keep`
        // and `junk` survive, while `scratch.txt` and `other/loose.txt` go as plain Git does.
        twin.clean(&["-fdx"]).run();
        twin.clean(&["-ndx"]).run();
        twin.clean(&["-fx"]).run();
        twin.clean(&["-nx"]).run();
        twin.clean(&["-fdx"]).below("sub").run();
        twin.clean(&["-fdx"]).below("cache").run();
        twin.clean(&["-fdx"]).below("sub/cache").run();
        twin.clean(&["-fdx", "--", "cache"]).run();
        twin.clean(&["-fdx", "--", "sub"]).run();
        twin.clean(&["-fdx", "--", "sub/cache"]).run();
        twin.clean(&["-fdx", "--", "sub", "other"]).run();
        twin.clean(&["-fdx", "--", ".."])
            .below("sub/cache/deep")
            .run();

        // Forms where plain `git clean` enters `cache/` or `sub/cache/`: matching siblings
        // are removed while hidden files survive.
        twin.clean(&["-fd"]).run();
        twin.clean(&["-nd"]).run();
        twin.clean(&["-fdX"]).run();
        twin.clean(&["-ndX"]).run();
        twin.clean(&["-fdx", "--", "cache/junk"]).run();
        twin.clean(&["-fdx", "--", "sub/cache/junk"]).run();
        twin.clean(&["-fdx", "--", "sub/cache/deep"]).run();
        twin.clean(&["-fdx", "--", "junk"]).below("cache").run();
        twin.clean(&["-fdx"]).below("sub/cache/deep").run();
        twin.clean(&["-fdx", "--", "."])
            .below("sub/cache/deep")
            .run();

        // Direct assertion on `-fdx` from root: `cache/junk` and `sub/cache/junk` survive
        // beside the hidden files, and `scratch.txt` is removed.
        let root_copy = s.dir().join("root-fdx");
        copy(&built, &root_copy);
        let out = s.git(["dupe", "clean", "-fdx"]).from(&root_copy).run();
        assert_eq!(out.end, End::Code(0), "{out:?}");
        assert_eq!(
            fs::read(root_copy.join("cache/keep")).unwrap(),
            b"cache/keep\n"
        );
        assert_eq!(
            fs::read(root_copy.join("cache/junk")).unwrap(),
            b"cache/junk\n"
        );
        assert_eq!(
            fs::read(root_copy.join("sub/cache/junk")).unwrap(),
            b"sub/cache/junk\n"
        );
        assert!(!root_copy.join("scratch.txt").exists());

        // Documented G16 bounds: with a user `-e` or a non-literal pathspec, `-fdx` keeps
        // individual sparing so `cache/` is entered and non-hidden siblings matching the
        // user's words are deleted while hidden paths stay.
        let with_e = s.dir().join("with-user-e");
        copy(&built, &with_e);
        let out = s
            .git(["dupe", "clean", "-fdx", "-e", "*.nomatch"])
            .from(&with_e)
            .run();
        assert_eq!(out.end, End::Code(0), "{out:?}");
        assert_eq!(
            fs::read(with_e.join("cache/keep")).unwrap(),
            b"cache/keep\n"
        );
        assert_eq!(
            fs::read(with_e.join("cache/keep2")).unwrap(),
            b"cache/keep2\n"
        );
        assert!(!with_e.join("cache/junk").exists());

        let with_glob = s.dir().join("with-non-literal");
        copy(&built, &with_glob);
        let out = s
            .git(["dupe", "clean", "-fdx", "--", "cache/*"])
            .from(&with_glob)
            .run();
        assert_eq!(out.end, End::Code(0), "{out:?}");
        assert_eq!(
            fs::read(with_glob.join("cache/keep")).unwrap(),
            b"cache/keep\n"
        );
        assert_eq!(
            fs::read(with_glob.join("cache/keep2")).unwrap(),
            b"cache/keep2\n"
        );
        assert!(!with_glob.join("cache/junk").exists());

        // Caller `GIT_INDEX_FILE` decides whether `cache` is an exact indexed entry.
        let alt_copy = s.dir().join("caller-index");
        copy(&built, &alt_copy);
        let alt_index = alt_copy.join(".git/alt-index");
        fs::copy(alt_copy.join(".git/index"), &alt_index).unwrap();
        s.git(["read-tree", "--empty"]).from(&alt_copy).succeeds();
        // With `GIT_INDEX_FILE` holding `cache`, `-fdx` skips `cache/junk`.
        let out = s
            .git(["dupe", "clean", "-fdx"])
            .from(&alt_copy)
            .variable("GIT_INDEX_FILE", ".git/alt-index")
            .run();
        assert_eq!(out.end, End::Code(0), "{out:?}");
        assert!(alt_copy.join("cache/junk").exists());
        assert!(alt_copy.join("cache/keep").exists());
        // With the now-empty default index, `cache` is untracked, so `-fdx` deletes `cache/junk`
        // while sparing `cache/keep`.
        let out = s.git(["dupe", "clean", "-fdx"]).from(&alt_copy).run();
        assert_eq!(out.end, End::Code(0), "{out:?}");
        assert!(!alt_copy.join("cache/junk").exists());
        assert!(alt_copy.join("cache/keep").exists());
    });
}

/// Distinguishes an exact indexed file (`cache`), an indexed submodule gitlink (`vendor`,
/// with and without `vendor/.git`), and a directory holding only a tracked descendant
/// (`dir/pub.txt`): plain `git clean` parity holds across all three while hidden paths stay.
#[test]
fn indexed_parent_distinguishes_exact_file_gitlink_and_tracked_descendant() {
    under_each_release(|s| {
        let sub_remote = s.dir().join("sub-remote");
        s.repository(&sub_remote);
        write(&sub_remote, "lib.txt", b"lib\n");
        s.git(["add", "--", "lib.txt"]).from(&sub_remote).succeeds();
        s.commit_public(&sub_remote);

        let built = s.dir().join("kinds");
        s.attached_repository(&built);
        write(&built, "cache", b"public file\n");
        write(&built, "dir/pub.txt", b"descendant\n");
        s.git(["add", "--", "cache", "dir/pub.txt"])
            .from(&built)
            .succeeds();
        s.git([
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "add",
            "-q",
            sub_remote.to_str().unwrap(),
            "vendor",
        ])
        .from(&built)
        .succeeds();
        s.commit_public(&built);

        // Replace `cache` file with directory; add hidden + junk files under all three.
        fs::remove_file(built.join("cache")).unwrap();
        for path in [
            "cache/keep",
            "cache/junk",
            "dir/keep",
            "dir/junk",
            "vendor/keep",
            "vendor/junk",
        ] {
            write(&built, path, format!("{path}\n").as_bytes());
        }
        // `vendor` holds `.git` (submodule), so `hide` refuses paths below it; list all
        // three in `.gitdupe` directly as a user or clone can have them.
        write(&built, ".gitdupe", b"cache/keep\ndir/keep\nvendor/keep\n");
        s.git(["dupe", "status"]).from(&built).succeeds();

        let spared = [".gitdupe", "cache/keep", "dir/keep", "vendor/keep"];
        let twin = Twin::of(s, &built, &spared);
        twin.clean(&["-fdx"]).run();
        twin.clean(&["-fd"]).run();
        twin.clean(&["-fdx", "--", "cache/junk"]).run();
        twin.clean(&["-fdx", "--", "vendor/junk"]).run();

        // Direct check: `-fdx` keeps `cache/junk` (exact indexed file) and `vendor/junk`
        // (gitlink), while deleting `dir/junk` (tracked descendant only).
        let live = s.dir().join("live-with-gitlink");
        copy(&built, &live);
        let out = s.git(["dupe", "clean", "-fdx"]).from(&live).run();
        assert_eq!(out.end, End::Code(0), "{out:?}");
        assert!(live.join("cache/keep").exists());
        assert!(live.join("cache/junk").exists());
        assert!(live.join("vendor/keep").exists());
        assert!(live.join("vendor/junk").exists());
        assert!(live.join("dir/keep").exists());
        assert!(live.join("dir/pub.txt").exists());
        assert!(!live.join("dir/junk").exists());

        // Gitlink (`160000`) whose inner `.git` has been removed from disk: still matches
        // plain `git clean` across `-fdx`, `-fd`, and `-- vendor/junk`.
        let no_dotgit = s.dir().join("gitlink-no-dotgit");
        copy(&built, &no_dotgit);
        let vendor_git = no_dotgit.join("vendor/.git");
        if vendor_git.is_dir() {
            fs::remove_dir_all(&vendor_git).unwrap();
        } else {
            fs::remove_file(&vendor_git).unwrap();
        }
        let twin_no_git = Twin::of(s, &no_dotgit, &spared);
        twin_no_git.clean(&["-fdx"]).run();
        twin_no_git.clean(&["-fd"]).run();
        twin_no_git.clean(&["-fdx", "--", "vendor/junk"]).run();

        // Unmerged directory/file conflict (stage-2 file `cache` beside stage-3 descendant
        // `cache/public`): plain `git clean -fdx` enters `cache/` and deletes `cache/junk`,
        // so `git dupe clean -fdx` must not collapse `cache/keep` to `cache`.
        let conflict = s.dir().join("df-conflict");
        s.attached_repository(&conflict);
        write(&conflict, "a.txt", b"base\n");
        s.git(["add", "--", "a.txt"]).from(&conflict).succeeds();
        s.commit_public(&conflict);
        let blob = s
            .git(["hash-object", "-w", "--stdin"])
            .from(&conflict)
            .input(b"blob\n")
            .succeeds();
        let hash = String::from_utf8(blob.stdout).unwrap();
        let hash = hash.trim();
        let entries = format!("100644 {hash} 2\tcache\n100644 {hash} 3\tcache/public\n");
        s.git(["update-index", "--index-info"])
            .from(&conflict)
            .input(entries.as_bytes())
            .succeeds();
        write(&conflict, "cache/keep", b"keep\n");
        write(&conflict, "cache/junk", b"junk\n");
        write(&conflict, ".gitdupe", b"cache/keep\n");
        s.git(["dupe", "status"]).from(&conflict).succeeds();
        let twin_conflict = Twin::of(s, &conflict, &[".gitdupe", "cache/keep"]);
        twin_conflict.clean(&["-fdx"]).run();
        twin_conflict.clean(&["-ndx"]).run();
    });
}
