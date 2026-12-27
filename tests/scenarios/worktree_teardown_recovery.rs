//! Linked-worktree teardown recovery edge cases (G3, G25, F10):
//!
//! - Conflicted paused private merges and rebases with a pending split-stage autostash:
//!   `--quit` preserves the `^2` staged snapshot in `stash list` while leaving `UU` conflicts
//!   (and detached `HEAD` for rebase), which resolving conflicts or `git dupe reset --merge`
//!   (after saving wanted edits/resolutions and naming wanted replayed commits before
//!   switching branches) clears so `commit` and `stash pop --index` succeed across
//!   `git worktree remove`.
//! - Conflicted paused private merges and rebases without a distinct staged autostash version:
//!   aborting (or finishing) clears conflicts and preserves the working-tree edit cleanly.
//! - Step 4 `git dupe stash show --only-untracked --name-only 'stash@{0}'` catches restored
//!   `-u`/`-a` files even outside hidden paths, failed pops preserve `stash@{0}^3` beside
//!   `^2` and `stash@{0}`, `git dupe diff --name-only --exit-code … --` disambiguates
//!   literal filenames and prints differing paths alongside exit 1, and explicit
//!   `git dupe stash pop --no-index` overrides `stash.index=true`.

use std::fs;

use crate::harness::{
    End, Scenario, Worktree, committing, common_private_url, dupe_succeeds, holds,
    linked_on_branch, private_add, private_commit, under_each_release, without_maintenance, write,
};

fn divergent_main_and_side(s: &Scenario, name: &str) -> Worktree {
    let root = s.dir().join(name);
    s.attached_project(&root);
    let mut ignore = fs::read(root.join(".gitignore")).unwrap_or_default();
    ignore.extend_from_slice(b"*.local\n");
    write(&root, ".gitignore", &ignore);
    s.git(["add", ".gitignore"]).from(&root).succeeds();
    s.commit_public(&root);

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

fn linked_clone(s: &Scenario, main: &Worktree, dir: &str, branch: &str) -> Worktree {
    let wt = linked_on_branch(s, &main.root, &s.dir().join(dir), branch);
    dupe_succeeds(s, &wt.root, &["clone", &common_private_url(s, &wt.root)]);
    committing(s, &wt.root);
    wt
}

#[test]
fn conflicted_autostash_quit_then_reset_merge_preserves_staged_and_working_versions() {
    under_each_release(|s| {
        without_maintenance(s);
        for kind in ["merge", "rebase"] {
            let main = divergent_main_and_side(s, &format!("conflicted-quit-{kind}"));
            let wt = linked_clone(s, &main, &format!("wt-quit-{kind}"), &format!("q-{kind}"));
            write(&wt.root, "notes/untracked.md", b"keep untracked\n");
            write(&wt.root, "notes/a.md", b"staged-B\n");
            dupe_succeeds(s, &wt.root, &["add", "notes/a.md"]);
            write(&wt.root, "notes/a.md", b"working-C\n");

            let conflicted = s
                .git(["dupe", kind, "--autostash", "origin/side"])
                .from(&wt.root)
                .run();
            assert_ne!(conflicted.end, End::Code(0), "{kind}: {conflicted:?}");

            // `--quit` preserves the split-stage autostash in `stash list`, but leaves
            // `UU` conflicts (and detached HEAD for rebase) where `commit`, `stash pop
            // --index`, and `--abort` all fail until cleared.
            dupe_succeeds(s, &wt.root, &[kind, "--quit"]);
            let st = dupe_succeeds(s, &wt.root, &["status", "--short", "-uall"]);
            assert!(holds(&st.stdout, b"UU notes/a.md\n"), "{kind}: {st:?}");
            assert_eq!(
                s.git(["dupe", "commit", "-q", "-m", "blocked"])
                    .from(&wt.root)
                    .run()
                    .end,
                End::Code(128)
            );
            assert_ne!(
                s.git(["dupe", "stash", "pop", "-q", "--index"])
                    .from(&wt.root)
                    .run()
                    .end,
                End::Code(0)
            );
            assert_eq!(
                s.git(["dupe", kind, "--abort"]).from(&wt.root).run().end,
                End::Code(128)
            );

            // Clearing conflicts with `git dupe reset --merge` (and re-attaching `main`
            // for rebase) unblocks Step 4 `stash pop --index`, preserving `B`, `C`, and
            // unrelated untracked files across `git worktree remove`.
            dupe_succeeds(s, &wt.root, &["reset", "--merge"]);
            if kind == "rebase" {
                dupe_succeeds(s, &wt.root, &["switch", "-q", "main"]);
            }
            dupe_succeeds(s, &wt.root, &["stash", "pop", "-q", "--index"]);
            dupe_succeeds(s, &wt.root, &["commit", "-q", "-m", "saved B"]);
            dupe_succeeds(s, &wt.root, &["add", "--", "notes/untracked.md"]);
            dupe_succeeds(
                s,
                &wt.root,
                &["commit", "-q", "-a", "-m", "saved C and loose"],
            );
            dupe_succeeds(
                s,
                &wt.root,
                &["push", "-q", "origin", &format!("HEAD:refs/heads/r-{kind}")],
            );
            dupe_succeeds(s, &main.root, &["merge", "-q", &format!("r-{kind}")]);
            s.git(["worktree", "remove", wt.root.to_str().unwrap()])
                .from(&main.root)
                .succeeds();
            for (rev, expected) in [
                ("HEAD^:notes/a.md", &b"staged-B\n"[..]),
                ("HEAD:notes/a.md", b"working-C\n"),
                ("HEAD:notes/untracked.md", b"keep untracked\n"),
            ] {
                assert_eq!(
                    main.private(s).git(["show", rev]).succeeds().stdout,
                    expected,
                    "{kind} {rev}"
                );
            }
        }
    });
}

#[test]
fn conflicted_autostash_quit_resolved_on_detached_head_preserves_resolution_and_stash() {
    under_each_release(|s| {
        without_maintenance(s);
        let main = divergent_main_and_side(s, "conflicted-resolve");
        let wt = linked_clone(s, &main, "wt-resolve", "resolve-wt");
        write(&wt.root, "notes/a.md", b"staged-B\n");
        dupe_succeeds(s, &wt.root, &["add", "notes/a.md"]);
        write(&wt.root, "notes/a.md", b"working-C\n");

        let conflicted = s
            .git(["dupe", "rebase", "--autostash", "origin/side"])
            .from(&wt.root)
            .run();
        assert_ne!(conflicted.end, End::Code(0), "{conflicted:?}");
        dupe_succeeds(s, &wt.root, &["rebase", "--quit"]);

        // Resolving `UU` on detached `HEAD` and naming it (`branch <name> HEAD`) keeps the
        // resolved commit reachable in Step 5 even after switching back to `main`, while
        // Step 4's retained stash (`stash@{0}^2` and `stash@{0}`) recovers both `B` and `C`.
        write(&wt.root, "notes/a.md", b"resolved-merge\n");
        dupe_succeeds(s, &wt.root, &["add", "notes/a.md"]);
        dupe_succeeds(s, &wt.root, &["commit", "-q", "-m", "resolved on detached"]);
        dupe_succeeds(s, &wt.root, &["branch", "kept-replayed", "HEAD"]);
        dupe_succeeds(s, &wt.root, &["switch", "-q", "main"]);
        dupe_succeeds(s, &wt.root, &["stash", "pop", "-q", "--index"]);
        dupe_succeeds(s, &wt.root, &["commit", "-q", "-m", "recovered B"]);
        dupe_succeeds(s, &wt.root, &["commit", "-q", "-a", "-m", "recovered C"]);
        dupe_succeeds(s, &wt.root, &["push", "-q", "origin", "kept-replayed"]);
        dupe_succeeds(
            s,
            &wt.root,
            &["push", "-q", "origin", "HEAD:refs/heads/recovered-main"],
        );
        s.git(["worktree", "remove", wt.root.to_str().unwrap()])
            .from(&main.root)
            .succeeds();
        for (rev, expected) in [
            (
                "refs/heads/kept-replayed:notes/a.md",
                &b"resolved-merge\n"[..],
            ),
            ("refs/heads/recovered-main^:notes/a.md", b"staged-B\n"),
            ("refs/heads/recovered-main:notes/a.md", b"working-C\n"),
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
fn conflicted_paused_operation_without_distinct_staged_autostash_aborts_cleanly() {
    under_each_release(|s| {
        without_maintenance(s);
        for kind in ["merge", "rebase"] {
            let main = divergent_main_and_side(s, &format!("conflicted-abort-{kind}"));
            let wt = linked_clone(s, &main, &format!("wt-abort-{kind}"), &format!("a-{kind}"));
            write(&wt.root, "notes/a.md", b"working-only\n");
            let conflicted = s
                .git(["dupe", kind, "--autostash", "origin/side"])
                .from(&wt.root)
                .run();
            assert_ne!(conflicted.end, End::Code(0), "{kind}: {conflicted:?}");

            // With no distinct staged autostash version, `--abort` restores the branch,
            // clears conflicts, and brings back `working-only`.
            dupe_succeeds(s, &wt.root, &[kind, "--abort"]);
            assert_eq!(
                fs::read(wt.root.join("notes/a.md")).unwrap(),
                b"working-only\n"
            );
            dupe_succeeds(
                s,
                &wt.root,
                &["commit", "-q", "-a", "-m", "saved working-only"],
            );
            dupe_succeeds(
                s,
                &wt.root,
                &[
                    "push",
                    "-q",
                    "origin",
                    &format!("HEAD:refs/heads/ab-{kind}"),
                ],
            );
            dupe_succeeds(s, &main.root, &["merge", "-q", &format!("ab-{kind}")]);
            s.git(["worktree", "remove", wt.root.to_str().unwrap()])
                .from(&main.root)
                .succeeds();
            assert_eq!(
                main.private(s)
                    .git(["show", "HEAD:notes/a.md"])
                    .succeeds()
                    .stdout,
                b"working-only\n"
            );
        }
    });
}

#[test]
fn step4_diff_name_only_exit_code_and_no_index_handle_stash_variants() {
    under_each_release(|s| {
        without_maintenance(s);
        let main = divergent_main_and_side(s, "step4-diff-check");
        let wt = linked_clone(s, &main, "wt-step4-diff", "step4-diff-wt");

        // 1. Split-stage stash: both `--name-only --exit-code … --` checks print
        //    `notes/a.md` and exit 1 even when a root file is literally named `stash@{0}^2`.
        write(&wt.root, "stash@{0}^2", b"disambiguated filename\n");
        write(&wt.root, "notes/a.md", b"staged-B\n");
        dupe_succeeds(s, &wt.root, &["add", "notes/a.md"]);
        write(&wt.root, "notes/a.md", b"working-C\n");
        dupe_succeeds(s, &wt.root, &["stash", "push", "-q"]);
        for pair in [["stash@{0}^1", "stash@{0}^2"], ["stash@{0}^2", "stash@{0}"]] {
            let diff = s
                .git([
                    "dupe",
                    "diff",
                    "--name-only",
                    "--exit-code",
                    pair[0],
                    pair[1],
                    "--",
                ])
                .from(&wt.root)
                .run();
            assert_eq!(diff.end, End::Code(1), "{pair:?}: {diff:?}");
            assert_eq!(diff.stdout, b"notes/a.md\n", "{pair:?}: {diff:?}");
        }
        dupe_succeeds(s, &wt.root, &["stash", "drop", "-q"]);

        // 2. Working-only stash: `^1..^2 --` prints nothing and exits 0.
        write(&wt.root, "notes/a.md", b"working-only\n");
        dupe_succeeds(s, &wt.root, &["stash", "push", "-q"]);
        let no_staged = s
            .git([
                "dupe",
                "diff",
                "--name-only",
                "--exit-code",
                "stash@{0}^1",
                "stash@{0}^2",
                "--",
            ])
            .from(&wt.root)
            .run();
        assert_eq!(no_staged.end, End::Code(0), "{no_staged:?}");
        assert!(no_staged.stdout.is_empty(), "{no_staged:?}");
        dupe_succeeds(s, &wt.root, &["stash", "drop", "-q"]);

        // 3. Staged-only stash: `^2..^0 --` prints nothing and exits 0, and explicit
        //    `git dupe stash pop --no-index` overrides `stash.index=true`.
        write(&wt.root, "notes/a.md", b"staged-only\n");
        dupe_succeeds(s, &wt.root, &["add", "notes/a.md"]);
        dupe_succeeds(s, &wt.root, &["stash", "push", "-q"]);
        let same_as_wt = s
            .git([
                "dupe",
                "diff",
                "--name-only",
                "--exit-code",
                "stash@{0}^2",
                "stash@{0}",
                "--",
            ])
            .from(&wt.root)
            .run();
        assert_eq!(same_as_wt.end, End::Code(0), "{same_as_wt:?}");
        assert!(same_as_wt.stdout.is_empty(), "{same_as_wt:?}");
        dupe_succeeds(s, &wt.root, &["config", "stash.index", "true"]);
        dupe_succeeds(s, &wt.root, &["stash", "pop", "-q", "--no-index"]);
        assert_eq!(
            fs::read(wt.root.join("notes/a.md")).unwrap(),
            b"staged-only\n"
        );
    });
}

#[test]
fn step4_pre_pop_untracked_list_and_post_pop_staging_save_hidden_and_unhidden_files() {
    under_each_release(|s| {
        without_maintenance(s);
        let main = divergent_main_and_side(s, "step4-post-pop");
        let wt = linked_clone(s, &main, "wt-step4-pop", "step4-pop-wt");

        // Stash tracked edit + untracked `??` + ignored `!!` under `notes/` AND an
        // ignored file outside hidden paths (`outside.local`), which both private and
        // public `status --short -uall` omit after popping.
        write(&wt.root, "notes/a.md", b"tracked-edit\n");
        write(&wt.root, "notes/loose.md", b"restored-untracked\n");
        write(&wt.root, "notes/secret.local", b"restored-ignored\n");
        write(&wt.root, "outside.local", b"outside-ignored\n");
        dupe_succeeds(
            s,
            &wt.root,
            &[
                "git",
                "stash",
                "push",
                "-q",
                "-a",
                "--",
                "notes/",
                "outside.local",
            ],
        );

        // Pre-pop `stash show --only-untracked --name-only 'stash@{0}'` records all three
        // extra paths, including `outside.local`.
        let recorded = dupe_succeeds(
            s,
            &wt.root,
            &[
                "stash",
                "show",
                "--only-untracked",
                "--name-only",
                "stash@{0}",
            ],
        );
        for path in [
            &b"notes/loose.md\n"[..],
            b"notes/secret.local\n",
            b"outside.local\n",
        ] {
            assert!(holds(&recorded.stdout, path), "{recorded:?}");
        }

        dupe_succeeds(s, &wt.root, &["stash", "pop", "-q", "--index"]);
        let status = dupe_succeeds(s, &wt.root, &["status", "--short", "-uall"]);
        assert!(holds(&status.stdout, b" M notes/a.md\n"), "{status:?}");
        assert!(holds(&status.stdout, b"?? notes/loose.md\n"), "{status:?}");
        assert!(
            holds(&status.stdout, b"!! notes/secret.local\n"),
            "{status:?}"
        );
        assert!(
            !holds(&status.stdout, b"outside.local"),
            "private status is confined to hidden paths: {status:?}"
        );
        assert!(
            s.git(["status", "--short", "-uall"])
                .from(&wt.root)
                .succeeds()
                .stdout
                .is_empty()
        );

        // Staging everything from status plus the pre-pop list saves every file across
        // `git worktree remove`.
        dupe_succeeds(s, &wt.root, &["add", "--", "notes/loose.md"]);
        dupe_succeeds(
            s,
            &wt.root,
            &["add", "-f", "--", "notes/secret.local", "outside.local"],
        );
        dupe_succeeds(
            s,
            &wt.root,
            &["commit", "-q", "-m", "restored loose and ignored"],
        );
        dupe_succeeds(
            s,
            &wt.root,
            &["commit", "-q", "-a", "-m", "restored tracked"],
        );
        assert!(
            dupe_succeeds(s, &wt.root, &["status", "--short", "-uall"])
                .stdout
                .is_empty()
        );
        dupe_succeeds(
            s,
            &wt.root,
            &["push", "-q", "origin", "HEAD:refs/heads/step4-back"],
        );
        dupe_succeeds(s, &main.root, &["merge", "-q", "step4-back"]);
        s.git(["worktree", "remove", wt.root.to_str().unwrap()])
            .from(&main.root)
            .succeeds();
        for (rev, expected) in [
            ("HEAD:notes/a.md", &b"tracked-edit\n"[..]),
            ("HEAD:notes/loose.md", b"restored-untracked\n"),
            ("HEAD:notes/secret.local", b"restored-ignored\n"),
            ("HEAD:outside.local", b"outside-ignored\n"),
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
fn step4_failed_pop_preserves_third_parent_untracked_and_ignored_snapshot() {
    under_each_release(|s| {
        without_maintenance(s);
        let main = divergent_main_and_side(s, "step4-third-parent");
        let wt = linked_clone(s, &main, "wt-step4-p3", "step4-p3-wt");

        write(&wt.root, "notes/a.md", b"tracked-edit\n");
        write(&wt.root, "notes/recovered.local", b"stashed-ignored\n");
        dupe_succeeds(
            s,
            &wt.root,
            &["git", "stash", "push", "-q", "-a", "--", "notes/"],
        );
        // Recreating `notes/recovered.local` makes `stash pop --index` fail and keep
        // the stash entry with `stash@{0}^3:notes/recovered.local` intact.
        write(&wt.root, "notes/recovered.local", b"newer-on-disk\n");
        let failed = s
            .git(["dupe", "stash", "pop", "-q", "--index"])
            .from(&wt.root)
            .run();
        assert_ne!(failed.end, End::Code(0), "{failed:?}");
        assert_eq!(
            dupe_succeeds(s, &wt.root, &["show", "stash@{0}^3:notes/recovered.local"]).stdout,
            b"stashed-ignored\n"
        );
        assert_eq!(
            fs::read(wt.root.join("notes/recovered.local")).unwrap(),
            b"newer-on-disk\n"
        );
        // Backing up the whole entry via explicit refspec keeps all three parents.
        dupe_succeeds(
            s,
            &wt.root,
            &["push", "-q", "origin", "stash@{0}:refs/heads/saved-stash"],
        );
        dupe_succeeds(s, &wt.root, &["stash", "drop", "-q"]);
        s.git(["worktree", "remove", wt.root.to_str().unwrap()])
            .from(&main.root)
            .succeeds();
        assert_eq!(
            main.private(s)
                .git(["show", "refs/heads/saved-stash^3:notes/recovered.local"])
                .succeeds()
                .stdout,
            b"stashed-ignored\n"
        );
    });
}
