//! The order before `git worktree remove` that the manual page's WORKTREES section gives
//! (the product's fourth accepted limit, G3, G27, In use 11), followed as written in a
//! linked worktree attached from the main worktree's private repository: each step shows
//! the reader the work it is for, and after the steps every kind of private work that
//! `git worktree remove` would delete without a word is in the main worktree's private
//! repository, so that removing the worktree deletes nothing that exists nowhere else.

use std::fs;

use crate::harness::{
    End, Output, Scenario, Worktree, committing, common_private_url, dupe_succeeds, holds,
    linked_on_branch, private_add, private_commit, under_each_release, without_maintenance, write,
};

/// The main worktree, hiding `notes`, and a linked worktree attached from its private
/// repository holding every kind of work no other copy holds: a new file in no commit, a
/// file the project ignores, a stash entry with a staged version, a commit on a second
/// private branch, a commit only an annotated tag names, and a file under `build`, which the main worktree alone hides and the
/// project's `.gitignore` ignores.
fn worktree_with_unsaved_work(s: &Scenario) -> (Worktree, Worktree) {
    let root = s.dir().join("project");
    s.attached_project(&root);
    for (path, bytes) in [("notes/a.md", &b"first\n"[..]), (".gitdupe", b"notes\n")] {
        write(&root, path, bytes);
        private_add(s, &root, path);
    }
    private_commit(s, &root);
    let main = Worktree::read(s, &root);
    let wt = linked_on_branch(s, &main.root, &s.dir().join("project-agent"), "agent");
    dupe_succeeds(s, &wt.root, &["clone", &common_private_url(s, &wt.root)]);
    committing(s, &wt.root);
    committing(s, &main.root);
    dupe_succeeds(s, &main.root, &["hide", "build"]);

    let here = &wt.root;
    dupe_succeeds(s, here, &["switch", "-q", "-c", "second"]);
    write(here, "notes/second.md", b"on a second branch\n");
    dupe_succeeds(s, here, &["add", "notes/second.md"]);
    dupe_succeeds(s, here, &["commit", "-q", "-m", "second"]);
    dupe_succeeds(s, here, &["switch", "-q", "--detach", "main"]);
    write(here, "notes/tagged.md", b"only a tag names it\n");
    dupe_succeeds(s, here, &["add", "notes/tagged.md"]);
    dupe_succeeds(s, here, &["commit", "-q", "-m", "tagged"]);
    dupe_succeeds(s, here, &["tag", "-a", "-m", "kept", "kept"]);
    dupe_succeeds(s, here, &["switch", "-q", "main"]);
    // A stash entry holding a staged version and a later one.
    write(here, "notes/a.md", b"staged draft\n");
    dupe_succeeds(s, here, &["add", "notes/a.md"]);
    write(here, "notes/a.md", b"stashed\n");
    dupe_succeeds(s, here, &["stash", "-q"]);
    write(here, "notes/new.md", b"in no commit\n");
    // The project's `.gitignore` ignores `build/` wherever it stands.
    write(here, "notes/build/trace.txt", b"ignored by the project\n");
    write(
        here,
        "build/idea.md",
        b"hidden by the main worktree alone\n",
    );
    (main, wt)
}

/// `git dupe <words>` in `wt`, which must exit 0.
fn dupe(s: &Scenario, wt: &Worktree, words: &[&str]) -> Output {
    dupe_succeeds(s, &wt.root, words)
}

#[test]
fn the_order_before_git_worktree_remove_leaves_no_private_work_only_there() {
    under_each_release(|s| {
        without_maintenance(s);
        let (main, wt) = worktree_with_unsaved_work(s);

        // 1. What no commit holds under the hidden paths, then add, with -f for `!!`, and
        // commit.
        let status = dupe(s, &wt, &["status", "--short", "-uall"]);
        assert!(holds(&status.stdout, b"?? notes/new.md\n"), "{status:?}");
        assert!(holds(&status.stdout, b"!! notes/build/"), "{status:?}");
        // 2. The file under a path the main worktree alone hides, which that status does
        // not list, is named by the warning; the project ignores it too, so -f adds it.
        assert!(!holds(&status.stdout, b" build/"), "{status:?}");
        let warning = status
            .lines("warning")
            .into_iter()
            .find(|line| line.starts_with(b"build stands here and is hidden by"))
            .unwrap_or_else(|| panic!("no warning for build: {status:?}"));
        assert!(holds(warning, b"the main worktree alone"), "{status:?}");
        dupe(s, &wt, &["add", "notes/new.md"]);
        dupe(s, &wt, &["add", "-f", "notes/build/trace.txt"]);
        dupe(s, &wt, &["commit", "-q", "-m", "files in no commit"]);
        let plain = s.git(["dupe", "add", "build"]).from(&wt.root).run();
        assert_eq!(
            plain.end,
            End::Code(1),
            "Git says the project ignores it: {plain:?}"
        );
        dupe(s, &wt, &["add", "-f", "build"]);
        dupe(s, &wt, &["commit", "-q", "-m", "build"]);
        let after = dupe(s, &wt, &["status", "--short", "-uall"]);
        assert!(after.stdout.is_empty(), "{after:?}");
        assert!(after.lines("warning").is_empty(), "{after:?}");

        // 3. The stash entries, which a push does not send: pop with the index, commit what
        // is staged, then the rest.
        let stashes = dupe(s, &wt, &["stash", "list"]);
        assert_eq!(
            stashes.stdout.split(|&b| b == b'\n').count(),
            2,
            "{stashes:?}"
        );
        dupe(s, &wt, &["stash", "pop", "-q", "--index"]);
        dupe(s, &wt, &["commit", "-q", "-m", "the staged draft"]);
        dupe(s, &wt, &["commit", "-q", "-a", "-m", "the stash"]);
        assert!(dupe(s, &wt, &["stash", "list"]).stdout.is_empty());

        // 4. The commits no remote-tracking branch holds, on HEAD, a branch, or a tag, then
        // the push of each: another branch by its name, and the tag's commit and the branch
        // the main worktree has checked out each to a branch of a new name there, the merge
        // in the main worktree taking the second.
        let unpushed: &[&str] = &[
            "log",
            "HEAD",
            "--branches",
            "--tags",
            "--not",
            "--remotes",
            "--format=%s",
        ];
        dupe(s, &wt, &["fetch", "-q", "--all", "--prune"]);
        let listed = dupe(s, &wt, unpushed);
        for subject in [
            &b"second\n"[..],
            b"tagged\n",
            b"files in no commit\n",
            b"build\n",
            b"the staged draft\n",
            b"the stash\n",
        ] {
            assert!(holds(&listed.stdout, subject), "{listed:?}");
        }
        dupe(s, &wt, &["push", "-q", "origin", "second"]);
        dupe(s, &wt, &["push", "-q", "origin", "kept~0:refs/heads/kept"]);
        dupe(
            s,
            &wt,
            &["push", "-q", "origin", "HEAD:refs/heads/handback"],
        );
        dupe_succeeds(s, &main.root, &["merge", "-q", "handback"]);
        dupe(s, &wt, &["fetch", "-q", "--all", "--prune"]);
        let left = dupe(s, &wt, unpushed);
        assert!(left.stdout.is_empty(), "{left:?}");

        // Every kind of work is in the main worktree's private repository.
        for (revision, bytes) in [
            ("second:notes/second.md", &b"on a second branch\n"[..]),
            ("HEAD:notes/new.md", b"in no commit\n"),
            ("HEAD:notes/build/trace.txt", b"ignored by the project\n"),
            ("HEAD:notes/a.md", b"stashed\n"),
            ("HEAD^:notes/a.md", b"staged draft\n"),
            ("HEAD:build/idea.md", b"hidden by the main worktree alone\n"),
            ("refs/heads/kept:notes/tagged.md", b"only a tag names it\n"),
        ] {
            let shown = main.private(s).git(["show", revision]).succeeds();
            assert_eq!(shown.stdout, bytes, "{revision}");
        }

        // So `git worktree remove`, which the private files on disk do not stop, deletes
        // nothing that exists nowhere else.
        s.git(["worktree", "remove", wt.root.to_str().unwrap()])
            .from(&main.root)
            .succeeds();
        assert!(!wt.root.exists());
        assert!(!wt.git_directory.exists());
        assert_eq!(
            fs::read(main.root.join("notes/new.md")).unwrap(),
            b"in no commit\n"
        );
    });
}

#[test]
fn multi_stash_teardown_drains_all_stashes_including_staged_only_and_index_conflict() {
    under_each_release(|s| {
        without_maintenance(s);
        let root = s.dir().join("project");
        s.attached_project(&root);
        for (path, bytes) in [
            ("notes/a.md", &b"base a\n"[..]),
            ("notes/b.md", b"base b\n"),
            ("notes/c.md", b"base c\n"),
            ("notes/d.md", b"base d\n"),
            (".gitdupe", b"notes\n"),
        ] {
            write(&root, path, bytes);
            private_add(s, &root, path);
        }
        private_commit(s, &root);
        let main = Worktree::read(s, &root);
        let wt = linked_on_branch(s, &main.root, &s.dir().join("project-stashes"), "stashes");
        dupe_succeeds(s, &wt.root, &["clone", &common_private_url(s, &wt.root)]);
        committing(s, &wt.root);
        committing(s, &main.root);

        let here = &wt.root;
        // Stash 1 (oldest): staged-only edit. After `git dupe commit`, unconditional
        // `git dupe commit -a` exits 1, so teardown runs `commit -a` only when unstaged
        // tracked changes remain.
        write(here, "notes/b.md", b"staged-only b\n");
        dupe(s, &wt, &["add", "notes/b.md"]);
        dupe(s, &wt, &["stash", "push", "-q", "-m", "staged-only"]);

        // Stash 2: both staged and unstaged edits.
        write(here, "notes/a.md", b"staged a\n");
        dupe(s, &wt, &["add", "notes/a.md"]);
        write(here, "notes/a.md", b"unstaged a\n");
        dupe(
            s,
            &wt,
            &["stash", "push", "-q", "-m", "staged-and-unstaged"],
        );

        // Stash 3 (newest): staged edit on `notes/c.md` reverted in working tree plus an
        // unstaged edit on `notes/d.md`, followed by a conflicting commit on `notes/c.md`.
        // `stash pop --index` fails and keeps the stash entry intact (preserving the
        // staged snapshot in `stash@{0}^2:notes/c.md`). Rather than silently discarding
        // the staged snapshot with a plain `stash pop`, we verify the stash and its
        // staged snapshot survive, recover both edits, commit them, and drop the entry.
        write(here, "notes/c.md", b"stashed index c\n");
        dupe(s, &wt, &["add", "notes/c.md"]);
        write(here, "notes/c.md", b"base c\n");
        write(here, "notes/d.md", b"unstaged d\n");
        dupe(s, &wt, &["stash", "push", "-q", "-m", "index-conflict"]);
        write(here, "notes/c.md", b"committed c\n");
        dupe(s, &wt, &["add", "notes/c.md"]);
        dupe(s, &wt, &["commit", "-q", "-m", "advance c"]);

        let mut popped = 0;
        let mut recovered_failed_pop_and_dropped = false;
        let mut skipped_commit_a_on_staged_only = false;
        while !dupe(s, &wt, &["stash", "list"]).stdout.is_empty() {
            popped += 1;
            let try_index = s
                .git(["dupe", "stash", "pop", "-q", "--index"])
                .from(here)
                .run();
            if try_index.end != End::Code(0) {
                // Failed pop keeps the stash entry and its staged snapshot (`^2`).
                let staged_snapshot = dupe(s, &wt, &["show", "stash@{0}^2:notes/c.md"]);
                assert_eq!(staged_snapshot.stdout, b"stashed index c\n");
                let unstaged_snapshot = dupe(s, &wt, &["show", "stash@{0}:notes/d.md"]);
                assert_eq!(unstaged_snapshot.stdout, b"unstaged d\n");
                write(here, "notes/c.md", &staged_snapshot.stdout);
                write(here, "notes/d.md", &unstaged_snapshot.stdout);
                dupe(s, &wt, &["add", "notes/c.md", "notes/d.md"]);
                dupe(s, &wt, &["commit", "-q", "-m", "recovered-index-conflict"]);
                dupe(s, &wt, &["stash", "drop", "-q", "stash@{0}"]);
                recovered_failed_pop_and_dropped = true;
                continue;
            }
            let has_staged = s
                .git(["dupe", "diff", "--cached", "--quiet"])
                .from(here)
                .run();
            if has_staged.end == End::Code(1) {
                dupe(s, &wt, &["commit", "-q", "-m", &format!("staged-{popped}")]);
            }
            let has_unstaged = s.git(["dupe", "diff", "--quiet"]).from(here).run();
            if has_unstaged.end == End::Code(1) {
                dupe(
                    s,
                    &wt,
                    &["commit", "-q", "-a", "-m", &format!("unstaged-{popped}")],
                );
            } else {
                // Confirm that an unconditional `commit -a` would have exited 1 here.
                let redundant = s
                    .git(["dupe", "commit", "-q", "-a", "-m", "redundant"])
                    .from(here)
                    .run();
                assert_eq!(redundant.end, End::Code(1), "{redundant:?}");
                skipped_commit_a_on_staged_only = true;
            }
        }
        assert_eq!(popped, 3);
        assert!(recovered_failed_pop_and_dropped);
        assert!(skipped_commit_a_on_staged_only);
        assert!(dupe(s, &wt, &["stash", "list"]).stdout.is_empty());

        dupe(
            s,
            &wt,
            &["push", "-q", "origin", "HEAD:refs/heads/stashes-back"],
        );
        dupe_succeeds(s, &main.root, &["merge", "-q", "stashes-back"]);
        for (revision, expected) in [
            ("HEAD:notes/a.md", &b"unstaged a\n"[..]),
            ("HEAD~2:notes/a.md", b"staged a\n"),
            ("HEAD:notes/b.md", b"staged-only b\n"),
            ("HEAD:notes/c.md", b"stashed index c\n"),
            ("HEAD:notes/d.md", b"unstaged d\n"),
        ] {
            let shown = main.private(s).git(["show", revision]).succeeds();
            assert_eq!(shown.stdout, expected, "{revision}");
        }
    });
}

#[test]
fn multi_worktree_hand_back_from_detached_head_and_concurrent_worktrees() {
    under_each_release(|s| {
        without_maintenance(s);
        let root = s.dir().join("project");
        s.attached_project(&root);
        for (path, bytes) in [("notes/a.md", &b"base\n"[..]), (".gitdupe", b"notes\n")] {
            write(&root, path, bytes);
            private_add(s, &root, path);
        }
        private_commit(s, &root);
        let main = Worktree::read(s, &root);
        committing(s, &main.root);

        let wt1 = linked_on_branch(s, &main.root, &s.dir().join("project-agent-1"), "wt-one");
        let wt2 = linked_on_branch(s, &main.root, &s.dir().join("project-agent-2"), "wt-two");
        for wt in [&wt1, &wt2] {
            dupe_succeeds(s, &wt.root, &["clone", &common_private_url(s, &wt.root)]);
            committing(s, &wt.root);
        }

        // Worktree 1 on a detached HEAD: unqualified `HEAD:agent-one` fails, while full
        // `HEAD:refs/heads/agent-one` succeeds.
        dupe(s, &wt1, &["switch", "-q", "--detach"]);
        write(&wt1.root, "notes/wt1.md", b"from wt1\n");
        dupe(s, &wt1, &["add", "notes/wt1.md"]);
        dupe(s, &wt1, &["commit", "-q", "-m", "wt1 detached commit"]);
        let short = s
            .git(["dupe", "push", "-q", "origin", "HEAD:agent-one"])
            .from(&wt1.root)
            .run();
        assert_ne!(short.end, End::Code(0), "{short:?}");
        dupe(
            s,
            &wt1,
            &["push", "-q", "origin", "HEAD:refs/heads/agent-one"],
        );

        // Worktree 2 concurrently pushing to the same name is rejected; choosing its own
        // fresh unused name succeeds.
        write(&wt2.root, "notes/wt2.md", b"from wt2\n");
        dupe(s, &wt2, &["add", "notes/wt2.md"]);
        dupe(s, &wt2, &["commit", "-q", "-m", "wt2 commit"]);
        let collision = s
            .git(["dupe", "push", "-q", "origin", "HEAD:refs/heads/agent-one"])
            .from(&wt2.root)
            .run();
        assert_eq!(collision.end, End::Code(1), "{collision:?}");
        dupe(
            s,
            &wt2,
            &["push", "-q", "origin", "HEAD:refs/heads/agent-two"],
        );

        // Main worktree merges both distinct branches cleanly.
        dupe_succeeds(s, &main.root, &["merge", "-q", "agent-one"]);
        dupe_succeeds(
            s,
            &main.root,
            &["merge", "-q", "-m", "merge wt2", "agent-two"],
        );
        assert_eq!(
            fs::read(main.root.join("notes/wt1.md")).unwrap(),
            b"from wt1\n"
        );
        assert_eq!(
            fs::read(main.root.join("notes/wt2.md")).unwrap(),
            b"from wt2\n"
        );

        // When a tag in main shares the branch name, `git dupe merge refs/heads/<name>`
        // disambiguates the branch from the tag.
        dupe_succeeds(s, &main.root, &["tag", "shared-name"]);
        write(&wt2.root, "notes/wt2-tag.md", b"disambiguated\n");
        dupe(s, &wt2, &["add", "notes/wt2-tag.md"]);
        dupe(s, &wt2, &["commit", "-q", "-m", "wt2 tag collision"]);
        dupe(
            s,
            &wt2,
            &["push", "-q", "origin", "HEAD:refs/heads/shared-name"],
        );
        dupe_succeeds(
            s,
            &main.root,
            &[
                "merge",
                "-q",
                "-m",
                "merge disambiguated",
                "refs/heads/shared-name",
            ],
        );
        assert_eq!(
            fs::read(main.root.join("notes/wt2-tag.md")).unwrap(),
            b"disambiguated\n"
        );
    });
}

#[test]
fn teardown_mm_entry_commits_staged_and_working_versions_separately() {
    under_each_release(|s| {
        without_maintenance(s);
        let root = s.dir().join("mm-project");
        s.attached_project(&root);
        for (path, bytes) in [("notes/plan.md", &b"base\n"[..]), (".gitdupe", b"notes\n")] {
            write(&root, path, bytes);
            private_add(s, &root, path);
        }
        private_commit(s, &root);
        let main = Worktree::read(s, &root);
        committing(s, &main.root);
        let wt = linked_on_branch(s, &main.root, &s.dir().join("mm-agent"), "mm-agent");
        dupe_succeeds(s, &wt.root, &["clone", &common_private_url(s, &wt.root)]);
        committing(s, &wt.root);

        write(&wt.root, "notes/plan.md", b"staged version B\n");
        dupe(s, &wt, &["add", "notes/plan.md"]);
        let staged_oid = dupe(s, &wt, &["rev-parse", ":notes/plan.md"])
            .stdout
            .trim_ascii_end()
            .to_vec();
        write(&wt.root, "notes/plan.md", b"working version C\n");
        let mm_status = dupe(s, &wt, &["status", "--short", "-uall"]);
        assert!(
            holds(&mm_status.stdout, b"MM notes/plan.md\n"),
            "{mm_status:?}"
        );

        // Step 2: commit staged index version first, then stage and commit working edit.
        dupe(s, &wt, &["commit", "-q", "-m", "staged mm"]);
        let after_first = dupe(s, &wt, &["status", "--short", "-uall"]);
        assert!(
            holds(&after_first.stdout, b" M notes/plan.md\n"),
            "{after_first:?}"
        );
        dupe(s, &wt, &["add", "notes/plan.md"]);
        dupe(s, &wt, &["commit", "-q", "-m", "working mm"]);
        dupe(s, &wt, &["push", "-q", "origin", "HEAD:refs/heads/mm"]);
        dupe_succeeds(s, &main.root, &["merge", "-q", "mm"]);
        s.git(["worktree", "remove", wt.root.to_str().unwrap()])
            .from(&main.root)
            .succeeds();
        assert!(!wt.root.exists());
        main.private(s)
            .git(["cat-file", "-e", std::str::from_utf8(&staged_oid).unwrap()])
            .succeeds();
        assert_eq!(
            main.private(s)
                .git(["show", "HEAD^:notes/plan.md"])
                .succeeds()
                .stdout,
            b"staged version B\n"
        );
        assert_eq!(
            main.private(s)
                .git(["show", "HEAD:notes/plan.md"])
                .succeeds()
                .stdout,
            b"working version C\n"
        );
    });
}

/// Main worktree with divergent `main` and `side` private branches for paused autostash
/// merge/rebase teardown scenarios.
fn worktree_with_divergent_private_branches(s: &Scenario, name: &str) -> Worktree {
    let root = s.dir().join(name);
    s.attached_project(&root);
    for (path, bytes) in [("notes/a.md", &b"base\n"[..]), (".gitdupe", b"notes\n")] {
        write(&root, path, bytes);
        private_add(s, &root, path);
    }
    private_commit(s, &root);
    let main = Worktree::read(s, &root);
    committing(s, &main.root);
    dupe_succeeds(s, &main.root, &["switch", "-q", "-c", "side"]);
    write(&main.root, "notes/a.md", b"side\n");
    dupe_succeeds(s, &main.root, &["commit", "-q", "-a", "-m", "side"]);
    dupe_succeeds(s, &main.root, &["switch", "-q", "main"]);
    write(&main.root, "notes/a.md", b"main-v2\n");
    dupe_succeeds(s, &main.root, &["commit", "-q", "-a", "-m", "main-v2"]);
    main
}

#[test]
fn teardown_paused_autostash_merge_quit_preserves_staged_and_working_versions() {
    under_each_release(|s| {
        without_maintenance(s);
        let main = worktree_with_divergent_private_branches(s, "autostash-merge-quit");
        let wt = linked_on_branch(s, &main.root, &s.dir().join("merge-quit-wt"), "merge-quit");
        dupe_succeeds(s, &wt.root, &["clone", &common_private_url(s, &wt.root)]);
        committing(s, &wt.root);

        // Stage B and write working C before pausing merge with `--autostash`.
        write(&wt.root, "notes/a.md", b"pending merge staged B\n");
        dupe(s, &wt, &["add", "notes/a.md"]);
        write(&wt.root, "notes/a.md", b"pending merge working C\n");
        dupe(
            s,
            &wt,
            &[
                "merge",
                "-q",
                "--no-commit",
                "--autostash",
                "-Xours",
                "origin/side",
            ],
        );
        assert!(
            dupe(s, &wt, &["status", "--short", "-uall"])
                .stdout
                .is_empty()
        );
        assert!(dupe(s, &wt, &["stash", "list"]).stdout.is_empty());

        // Step 1 `merge --quit` moves the pending autostash with its `^2` staged snapshot
        // into `stash list`, then `stash pop --index` + two commits preserves both versions.
        dupe(s, &wt, &["merge", "--quit"]);
        assert!(!dupe(s, &wt, &["stash", "list"]).stdout.is_empty());
        dupe(s, &wt, &["stash", "pop", "-q", "--index"]);
        dupe(s, &wt, &["commit", "-q", "-m", "saved merge autostash B"]);
        dupe(
            s,
            &wt,
            &["commit", "-q", "-a", "-m", "saved merge autostash C"],
        );
        dupe(
            s,
            &wt,
            &["push", "-q", "origin", "HEAD:refs/heads/saved-merge-auto"],
        );
        dupe_succeeds(s, &main.root, &["merge", "-q", "saved-merge-auto"]);
        s.git(["worktree", "remove", wt.root.to_str().unwrap()])
            .from(&main.root)
            .succeeds();
        assert_eq!(
            main.private(s)
                .git(["show", "HEAD^:notes/a.md"])
                .succeeds()
                .stdout,
            b"pending merge staged B\n"
        );
        assert_eq!(
            main.private(s)
                .git(["show", "HEAD:notes/a.md"])
                .succeeds()
                .stdout,
            b"pending merge working C\n"
        );
    });
}

#[test]
fn teardown_paused_autostash_rebase_quit_preserves_staged_and_working_versions() {
    under_each_release(|s| {
        without_maintenance(s);
        let main = worktree_with_divergent_private_branches(s, "autostash-rebase-quit");
        let wt = linked_on_branch(
            s,
            &main.root,
            &s.dir().join("rebase-quit-wt"),
            "rebase-quit",
        );
        dupe_succeeds(s, &wt.root, &["clone", &common_private_url(s, &wt.root)]);
        committing(s, &wt.root);

        // Stage B and write working C before pausing rebase with `--autostash`.
        write(&wt.root, "notes/a.md", b"pending rebase staged B\n");
        dupe(s, &wt, &["add", "notes/a.md"]);
        write(&wt.root, "notes/a.md", b"pending rebase working C\n");
        let paused = s
            .git(["dupe", "rebase", "--autostash", "--exec", "false", "HEAD^"])
            .from(&wt.root)
            .run();
        assert_ne!(paused.end, End::Code(0), "{paused:?}");
        assert!(
            dupe(s, &wt, &["status", "--short", "-uall"])
                .stdout
                .is_empty()
        );
        assert!(dupe(s, &wt, &["stash", "list"]).stdout.is_empty());

        // Step 1 `rebase --quit` preserves `^2` in `stash list`; `stash pop --index` + two
        // commits keeps both blobs in the receiving worktree after `git worktree remove`.
        dupe(s, &wt, &["rebase", "--quit"]);
        assert!(!dupe(s, &wt, &["stash", "list"]).stdout.is_empty());
        dupe(s, &wt, &["stash", "pop", "-q", "--index"]);
        dupe(s, &wt, &["commit", "-q", "-m", "saved rebase autostash B"]);
        dupe(
            s,
            &wt,
            &["commit", "-q", "-a", "-m", "saved rebase autostash C"],
        );
        dupe(
            s,
            &wt,
            &["push", "-q", "origin", "HEAD:refs/heads/saved-rebase-auto"],
        );
        dupe_succeeds(s, &main.root, &["merge", "-q", "saved-rebase-auto"]);
        s.git(["worktree", "remove", wt.root.to_str().unwrap()])
            .from(&main.root)
            .succeeds();
        assert_eq!(
            main.private(s)
                .git(["show", "HEAD^:notes/a.md"])
                .succeeds()
                .stdout,
            b"pending rebase staged B\n"
        );
        assert_eq!(
            main.private(s)
                .git(["show", "HEAD:notes/a.md"])
                .succeeds()
                .stdout,
            b"pending rebase working C\n"
        );
    });
}

#[test]
fn teardown_stash_pop_rechecks_private_status_for_restored_untracked_files() {
    under_each_release(|s| {
        without_maintenance(s);
        let root = s.dir().join("untracked-stash-project");
        s.attached_project(&root);
        for (path, bytes) in [("notes/a.md", &b"base\n"[..]), (".gitdupe", b"notes\n")] {
            write(&root, path, bytes);
            private_add(s, &root, path);
        }
        private_commit(s, &root);
        let main = Worktree::read(s, &root);
        committing(s, &main.root);
        let wt = linked_on_branch(
            s,
            &main.root,
            &s.dir().join("untracked-stash-wt"),
            "u-stash",
        );
        dupe_succeeds(s, &wt.root, &["clone", &common_private_url(s, &wt.root)]);
        committing(s, &wt.root);

        // Stash an untracked file under the hidden directory through G17's bypass.
        write(&wt.root, "notes/loose.md", b"stashed untracked\n");
        dupe(s, &wt, &["git", "stash", "push", "-q", "-u"]);
        assert!(
            dupe(s, &wt, &["status", "--short", "-uall"])
                .stdout
                .is_empty()
        );

        // Step 4: pop with `--index`, then recheck `git dupe status --short -uall`, which
        // catches the restored `??` file that `commit -a` would miss.
        dupe(s, &wt, &["stash", "pop", "-q", "--index"]);
        let popped = dupe(s, &wt, &["status", "--short", "-uall"]);
        assert!(holds(&popped.stdout, b"?? notes/loose.md\n"), "{popped:?}");
        dupe(s, &wt, &["add", "notes/loose.md"]);
        dupe(s, &wt, &["commit", "-q", "-m", "restored loose file"]);
        dupe(
            s,
            &wt,
            &["push", "-q", "origin", "HEAD:refs/heads/untracked-back"],
        );
        dupe_succeeds(s, &main.root, &["merge", "-q", "untracked-back"]);
        s.git(["worktree", "remove", wt.root.to_str().unwrap()])
            .from(&main.root)
            .succeeds();
        assert_eq!(
            main.private(s)
                .git(["show", "HEAD:notes/loose.md"])
                .succeeds()
                .stdout,
            b"stashed untracked\n"
        );
    });
}

#[test]
fn teardown_recheck_after_foreign_directory_adoption_preserves_ignored_children() {
    under_each_release(|s| {
        without_maintenance(s);
        let root = s.dir().join("adopt-project");
        s.attached_project(&root);
        let mut ignore = fs::read(root.join(".gitignore")).unwrap_or_default();
        ignore.extend_from_slice(b"*.local\n");
        write(&root, ".gitignore", &ignore);
        s.git(["add", ".gitignore"]).from(&root).succeeds();
        s.commit_public(&root);
        write(&root, "notes/draft.md", b"initial\n");
        dupe_succeeds(s, &root, &["add", "notes/"]);
        private_commit(s, &root);
        let main = Worktree::read(s, &root);
        committing(s, &main.root);

        let wt = linked_on_branch(s, &main.root, &s.dir().join("adopt-agent"), "adopt-agent");
        dupe_succeeds(s, &wt.root, &["clone", &common_private_url(s, &wt.root)]);
        committing(s, &wt.root);

        // Main hides `drafts` after B cloned; B creates `drafts/idea`, ignored
        // `drafts/idea.local`, and ignored metacharacter `drafts/[ab].local`.
        dupe_succeeds(s, &main.root, &["hide", "drafts"]);
        private_commit(s, &main.root);
        write(&wt.root, "drafts/idea", b"shared idea\n");
        write(&wt.root, "drafts/idea.local", b"local ignored idea\n");
        write(&wt.root, "drafts/[ab].local", b"bracket ignored idea\n");

        let before_adopt = dupe(s, &wt, &["status", "--short", "-uall"]);
        assert!(before_adopt.stdout.is_empty(), "{before_adopt:?}");
        assert!(
            before_adopt
                .lines("warning")
                .iter()
                .any(|line| line.starts_with(b"drafts stands here and is hidden by")),
            "{before_adopt:?}"
        );

        // `git dupe add drafts` succeeds with exit 0 and no ignored-file diagnostic (G15).
        let added = dupe(s, &wt, &["add", "drafts"]);
        assert!(
            !holds(&added.stderr, b"idea.local"),
            "ordinary git add gives no ignored diagnostic beside non-ignored siblings: {added:?}"
        );

        // Checklist step 3 recheck: repeat `git dupe status --short -uall`, spot `!!`, and
        // force-add wanted ignored files (using `--literal-pathspecs dupe git add -f` for
        // the bracketed name G13 rejects) before committing.
        let recheck = dupe(s, &wt, &["status", "--short", "-uall"]);
        assert!(holds(&recheck.stdout, b"A  drafts/idea\n"), "{recheck:?}");
        assert!(
            holds(&recheck.stdout, b"!! drafts/idea.local\n"),
            "{recheck:?}"
        );
        assert!(
            holds(&recheck.stdout, b"!! drafts/[ab].local\n"),
            "{recheck:?}"
        );
        dupe(s, &wt, &["add", "-f", "--", "drafts/idea.local"]);
        let rejected = s
            .git(["dupe", "add", "-f", "--", "drafts/[ab].local"])
            .from(&wt.root)
            .run();
        assert_eq!(rejected.end, End::Code(129), "{rejected:?}");
        s.git([
            "--literal-pathspecs",
            "dupe",
            "git",
            "add",
            "-f",
            "--",
            "drafts/[ab].local",
        ])
        .from(&wt.root)
        .succeeds();
        dupe(s, &wt, &["commit", "-q", "-m", "adopted drafts"]);
        let clean = dupe(s, &wt, &["status", "--short", "-uall"]);
        assert!(clean.stdout.is_empty(), "{clean:?}");
        assert!(clean.lines("warning").is_empty(), "{clean:?}");

        dupe(
            s,
            &wt,
            &["push", "-q", "origin", "HEAD:refs/heads/drafts-back"],
        );
        dupe_succeeds(s, &main.root, &["merge", "-q", "drafts-back"]);
        s.git(["worktree", "remove", wt.root.to_str().unwrap()])
            .from(&main.root)
            .succeeds();
        for (rev, expected) in [
            ("HEAD:drafts/idea", &b"shared idea\n"[..]),
            ("HEAD:drafts/idea.local", b"local ignored idea\n"),
            ("HEAD:drafts/[ab].local", b"bracket ignored idea\n"),
        ] {
            assert_eq!(
                main.private(s).git(["show", rev]).succeeds().stdout,
                expected,
                "{rev}"
            );
        }
    });
}

#[test]
fn teardown_public_status_uall_catches_untracked_files_under_show_untracked_files_no() {
    under_each_release(|s| {
        without_maintenance(s);
        let root = s.dir().join("untracked-project");
        s.attached_project(&root);
        let main = Worktree::read(s, &root);
        s.git(["config", "--local", "status.showUntrackedFiles", "no"])
            .from(&main.root)
            .succeeds();
        let wt = linked_on_branch(
            s,
            &main.root,
            &s.dir().join("untracked-checked"),
            "u-checked",
        );
        dupe_succeeds(s, &wt.root, &["init"]);
        write(&wt.root, "personal.md", b"untracked non-ignored\n");

        let ignored = s.git(["check-ignore", "personal.md"]).from(&wt.root).run();
        assert_eq!(ignored.end, End::Code(1), "{ignored:?}");
        assert!(
            s.git(["status", "--porcelain"])
                .from(&wt.root)
                .succeeds()
                .stdout
                .is_empty()
        );
        assert!(
            dupe(s, &wt, &["status", "--short", "-uall"])
                .stdout
                .is_empty()
        );
        let caught = s
            .git(["status", "--short", "-uall"])
            .from(&wt.root)
            .succeeds();
        assert!(
            holds(&caught.stdout, b"?? personal.md\n"),
            "public git status --short -uall must catch loose files under showUntrackedFiles=no: {caught:?}"
        );

        // Confirm why that check matters: without it, `git worktree remove` succeeds
        // without `--force` and deletes `personal.md`.
        s.git(["worktree", "remove", wt.root.to_str().unwrap()])
            .from(&main.root)
            .succeeds();
        assert!(!wt.root.exists());
    });
}
