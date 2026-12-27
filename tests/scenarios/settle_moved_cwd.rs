//! Located public runs across a moved working directory and linked worktrees (`Composition/Runner`,
//! G6, G16, G19): once `locate` discovers the public Git directory and workspace root, post-`locate`
//! public runs replace caller-relative `GIT_DIR` and `GIT_WORK_TREE` with those absolute paths so
//! renaming the occupied working directory still settles against the real workspace and linked
//! worktrees target their own Git directory rather than the common one.

use std::ffi::OsStr;
use std::fs;
use std::path::{Component, Path, PathBuf};

use crate::harness::{
    End, Scenario, holds, linked_on_branch, private_add, private_commit, region_rules,
    under_each_release, warnings_in_any_order, word, write,
};

/// Lexical relative path from absolute `from` to absolute `to`, using `/` separators.
fn relative_path(from: &Path, to: &Path) -> String {
    let from: Vec<Component> = from.components().collect();
    let to: Vec<Component> = to.components().collect();
    let shared = from
        .iter()
        .zip(&to)
        .take_while(|(left, right)| left == right)
        .count();
    let mut parts: Vec<String> = from[shared..].iter().map(|_| "..".to_string()).collect();
    parts.extend(
        to[shared..]
            .iter()
            .map(|component| component.as_os_str().to_string_lossy().into_owned()),
    );
    parts.join("/")
}

/// A workspace where `.gitignore` re-includes `journal/notes/a`, the public index tracks
/// `journal/notes/both` (absent on disk), the private repository commits `notes/a` and
/// `notes/both`, and empty `journal/` stands ready as the move destination.
fn moved_cwd_fixture(s: &Scenario, name: &str) -> PathBuf {
    let root = s.dir().join(name);
    s.attached_repository(&root);
    write(&root, ".gitignore", b"!journal/notes/a\n");
    write(&root, "journal/notes/both", b"public\n");
    s.git(["add", "--", ".gitignore", "journal/notes/both"])
        .from(&root)
        .succeeds();
    s.commit_public(&root);
    fs::remove_dir_all(root.join("journal")).unwrap();
    fs::create_dir(root.join("journal")).unwrap();

    write(&root, "notes/a", b"private\n");
    write(&root, "notes/both", b"private-both\n");
    private_add(s, &root, "notes/a");
    private_add(s, &root, "notes/both");
    private_commit(s, &root);
    root
}

#[test]
fn moved_cwd_with_relative_work_tree_or_git_dir_settles_against_the_located_workspace() {
    under_each_release(|s| {
        if word() == "windows" {
            s.unavailable(
                "settle_moved_cwd: moving the occupied working directory",
                "Windows forbids renaming a directory held open as a process working directory",
            );
            return;
        }

        // Control: absolute `--work-tree` keeps settle anchored even when cwd moves deeper.
        let control_root = moved_cwd_fixture(s, "control");
        let abs_work_tree = format!("--work-tree={}", control_root.display());
        let control = s
            .git([
                "-C",
                "notes",
                abs_work_tree.as_str(),
                "dupe",
                "mv",
                "../notes",
                "../journal",
            ])
            .from(&control_root)
            .succeeds();
        let expected_warnings: &[&[&[u8]]] = &[
            &[b"journal/notes/a", b".gitignore:1"],
            &[b"journal/notes/both"],
        ];
        warnings_in_any_order(&control, expected_warnings);
        assert_eq!(
            region_rules(&control_root),
            [
                b"/.gitdupe".as_slice(),
                b"/journal/notes/a",
                b"/journal/notes/both"
            ]
        );

        let variants: &[(&str, &[&str])] = &[
            (
                "relative-work-tree",
                &[
                    "-C",
                    "notes",
                    "--work-tree=..",
                    "dupe",
                    "mv",
                    "../notes",
                    "../journal",
                ],
            ),
            (
                "relative-git-dir-and-work-tree",
                &[
                    "-C",
                    "notes",
                    "--git-dir=../.git",
                    "--work-tree=..",
                    "dupe",
                    "mv",
                    "../notes",
                    "../journal",
                ],
            ),
            (
                "git-bypass-relative-git-dir-and-work-tree",
                &[
                    "-C",
                    "notes",
                    "--git-dir=../.git",
                    "--work-tree=..",
                    "dupe",
                    "git",
                    "mv",
                    "../notes",
                    "../journal",
                ],
            ),
        ];

        for &(label, args) in variants {
            let root = moved_cwd_fixture(s, label);
            let output = s.git(args.iter().copied()).from(&root).succeeds();
            warnings_in_any_order(&output, expected_warnings);
            assert_eq!(
                output.lines("warning"),
                control.lines("warning"),
                "{label}: {output:?}"
            );
            assert_eq!(
                region_rules(&root),
                [
                    b"/.gitdupe".as_slice(),
                    b"/journal/notes/a",
                    b"/journal/notes/both"
                ],
                "{label}"
            );
            assert!(
                !holds(&output.stderr, b"exposure was not checked"),
                "{label}: {output:?}"
            );
        }

        // Combined interaction: when `.gitdupe` also lists `notes`, moving the occupied
        // working directory under relative `--git-dir` and `--work-tree` emits both the
        // `mv` hint (whose public listing is located) and the immediate G6 exposure warning.
        let combined = moved_cwd_fixture(s, "combined-mv-hint");
        write(&combined, ".gitdupe", b"notes\n");
        private_add(s, &combined, ".gitdupe");
        private_commit(s, &combined);
        let output = s
            .git([
                "-C",
                "notes",
                "--git-dir=../.git",
                "--work-tree=..",
                "dupe",
                "mv",
                "../notes",
                "../journal",
            ])
            .from(&combined)
            .succeeds();
        warnings_in_any_order(&output, expected_warnings);
        let hints = output.lines("hint");
        assert_eq!(hints.len(), 1, "{output:?}");
        assert!(
            holds(hints[0], b"'git dupe mv -- journal/notes notes'"),
            "{output:?}"
        );
    });
}

#[test]
fn linked_worktree_located_public_runs_keep_worktree_git_dir_and_clean_cwd() {
    under_each_release(|s| {
        let main = s.dir().join("main");
        s.repository(&main);
        write(&main, "only-on-main.txt", b"main\n");
        s.git(["add", "only-on-main.txt"]).from(&main).succeeds();
        s.commit_public(&main);

        let wt_root = s.dir().join("side");
        let wt = linked_on_branch(s, &main, &wt_root, "side");
        s.git(["rm", "-q", "only-on-main.txt"])
            .from(&wt.root)
            .succeeds();
        write(&wt.root, "only-on-side.txt", b"side\n");
        write(&wt.root, "sub/tracked.txt", b"tracked\n");
        s.git(["add", "only-on-side.txt", "sub/tracked.txt"])
            .from(&wt.root)
            .succeeds();
        s.commit_public(&wt.root);
        s.init(&wt.root);

        let rel_git_dir = relative_path(&wt.root.join("sub"), &wt.git_directory);
        let git_dir_opt = format!("--git-dir={rel_git_dir}");

        // Post-locate public listing targets the linked worktree's own Git directory (its
        // index tracks `only-on-side.txt`, not `only-on-main.txt`), not the common directory.
        let refused = s
            .git([
                "-C",
                "sub",
                git_dir_opt.as_str(),
                "--work-tree=..",
                "dupe",
                "hide",
                "../only-on-side.txt",
            ])
            .from(&wt.root)
            .run();
        assert_eq!(refused.end, End::Code(128), "{refused:?}");

        let allowed = s
            .git([
                "-C",
                "sub",
                git_dir_opt.as_str(),
                "--work-tree=..",
                "dupe",
                "hide",
                "../only-on-main.txt",
            ])
            .from(&wt.root)
            .succeeds();
        assert!(allowed.lines("warning").is_empty(), "{allowed:?}");

        // `clean` still executes from the user's directory (`sub/`) while its relative
        // `GIT_DIR` and `GIT_WORK_TREE` are located.
        write(&wt.root, "root-junk.txt", b"root\n");
        write(&wt.root, "sub/local-junk.txt", b"sub\n");
        let clean = s
            .git([
                "-C",
                "sub",
                git_dir_opt.as_str(),
                "--work-tree=..",
                "dupe",
                "clean",
                "-n",
            ])
            .from(&wt.root)
            .succeeds();
        assert!(holds(&clean.stdout, b"local-junk.txt"), "{clean:?}");
        assert!(!holds(&clean.stdout, b"root-junk.txt"), "{clean:?}");

        // On Unix, moving the occupied cwd inside the linked worktree also settles cleanly.
        if word() == "windows" {
            s.unavailable(
                "settle_moved_cwd: moving the occupied working directory in a linked worktree",
                "Windows forbids renaming a directory held open as a process working directory",
            );
            return;
        }
        write(&wt.root, ".gitignore", b"!journal/notes/a\n");
        s.git(["add", ".gitignore"]).from(&wt.root).succeeds();
        s.commit_public(&wt.root);
        fs::create_dir(wt.root.join("journal")).unwrap();
        write(&wt.root, "notes/a", b"private\n");
        s.git([OsStr::new("dupe"), OsStr::new("add"), OsStr::new("notes/a")])
            .from(&wt.root)
            .succeeds();
        s.git([
            OsStr::new("-c"),
            OsStr::new("user.name=Test"),
            OsStr::new("-c"),
            OsStr::new("user.email=test@example.invalid"),
            OsStr::new("dupe"),
            OsStr::new("commit"),
            OsStr::new("-q"),
            OsStr::new("-m"),
            OsStr::new("add notes"),
        ])
        .from(&wt.root)
        .succeeds();
        let rel_from_notes = relative_path(&wt.root.join("notes"), &wt.git_directory);
        let notes_git_dir = format!("--git-dir={rel_from_notes}");
        let moved = s
            .git([
                "-C",
                "notes",
                notes_git_dir.as_str(),
                "--work-tree=..",
                "dupe",
                "mv",
                "../notes",
                "../journal",
            ])
            .from(&wt.root)
            .succeeds();
        warnings_in_any_order(&moved, &[&[b"journal/notes/a", b".gitignore:1"]]);
        assert!(
            !holds(&moved.stderr, b"exposure was not checked"),
            "{moved:?}"
        );
    });
}
