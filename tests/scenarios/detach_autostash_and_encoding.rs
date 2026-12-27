//! `git dupe detach` stash hash encoding (`i18n.logOutputEncoding`) and pending merge or
//! rebase autostash refusals (G3, G22, G25, R5, S12):
//!
//! - `stash list --encoding=UTF-8 --format=%H` reads stash hashes independently of
//!   `i18n.logOutputEncoding` (even `UTF-16LE` with a 1-hex-char pushed tag matching the
//!   stash hash's first digit), while user-facing `git dupe log` and `git dupe stash list`
//!   still honor the configured encoding.
//! - Without `--force`, `detach` refuses exit 128 changing nothing while a paused private
//!   merge (`MERGE_AUTOSTASH`, under both `files` and `reftable` storage) or a stopped
//!   private rebase (`rebase-merge/autostash` or `rebase-apply/autostash` beside
//!   `rebase-apply/rebasing`) holds an unapplied autostash, without over-refusing a paused
//!   operation that has no autostash or a repository whose branch and tag are named
//!   `MERGE_AUTOSTASH`.
//! - `--quit`, `--abort`, or completing the operation clears the pending-autostash refusal
//!   (`--quit` shifting the saved autostash into normal stash checking), `--force` still
//!   detaches, and an indeterminate or corrupted state check refuses exit 128 as unreadable.

use std::fs;
use std::path::Path;

use crate::harness::{
    End, Scenario, Transfer, Tree, detached, dupe_succeeds, holds, migrate_private_to_reftable,
    names, private_add, private_commit, refusal, region, stale_timestamp, under_each_release,
    write,
};

fn assert_refused_unchanged(s: &Scenario, transfer: &Transfer, expected: &[&[u8]]) -> Vec<u8> {
    stale_timestamp(&transfer.root);
    let before = transfer.everything();
    let output = s.git(["dupe", "detach"]).from(&transfer.root).run();
    let mut parts: Vec<&[u8]> = expected.to_vec();
    parts.push(b"git dupe detach --force");
    let line = refusal(&output, &parts).to_vec();
    before.unchanged();
    assert!(transfer.root.join(".git/dupe").is_dir());
    assert!(region(&transfer.root).is_some());
    line
}

fn assert_clean_status(s: &Scenario, root: &Path) {
    let status = s
        .private(root)
        .git([
            "--no-optional-locks",
            "status",
            "--porcelain",
            "-z",
            "--untracked-files=no",
        ])
        .succeeds();
    assert!(status.stdout.is_empty(), "{status:?}");
}

/// Gives a pushed workspace two divergent pushed branches (`main` and `side`) that both
/// touch `notes/a.md`, leaving `main` checked out and pushed.
fn divergent_pushed(s: &Scenario, name: &str) -> Transfer {
    for (key, value) in [
        ("user.name", "Scenario"),
        ("user.email", "scenario@example.invalid"),
        ("maintenance.auto", "false"),
        ("core.editor", "true"),
    ] {
        s.git(["config", "--global", key, value]).succeeds();
    }
    let transfer = s.pushed_workspace(name);
    let root = &transfer.root;
    dupe_succeeds(s, root, &["switch", "-q", "-c", "side"]);
    write(root, "notes/a.md", b"side\n");
    private_add(s, root, "notes/a.md");
    private_commit(s, root);
    dupe_succeeds(s, root, &["push", "-q", "-u", "origin", "side"]);
    dupe_succeeds(s, root, &["switch", "-q", "main"]);
    write(root, "notes/a.md", b"main\n");
    private_add(s, root, "notes/a.md");
    private_commit(s, root);
    dupe_succeeds(s, root, &["push", "-q", "origin", "main"]);
    transfer
}

#[test]
fn utf16le_stash_encoding_with_matching_one_char_tag_refuses_detach_and_preserves_display() {
    under_each_release(|s| {
        for encoding in ["UTF-8", "UTF-16LE"] {
            let transfer = s.pushed_workspace(&format!("enc-{encoding}"));
            let root = &transfer.root;
            write(root, "notes/a.md", b"pending-stash\n");
            dupe_succeeds(s, root, &["stash", "push", "-q"]);
            let stash_oid = s
                .private(root)
                .git(["rev-parse", "refs/stash"])
                .succeeds()
                .stdout;
            let first_hex = std::str::from_utf8(&stash_oid[..1]).unwrap();
            // Tag a pushed commit with the stash hash's first hex digit so NUL truncation
            // of a UTF-16LE stash hash would resolve to a pushed commit instead of failing.
            dupe_succeeds(s, root, &["tag", first_hex, "HEAD"]);
            dupe_succeeds(s, root, &["config", "i18n.logOutputEncoding", encoding]);
            assert_clean_status(s, root);

            assert_refused_unchanged(s, &transfer, &[b"no remote-tracking branch"]);
            let kept = dupe_succeeds(s, root, &["show", "refs/stash:notes/a.md"]);
            assert_eq!(kept.stdout, b"pending-stash\n");

            // User-facing `log` and `stash list` still honor `i18n.logOutputEncoding`.
            let dupe_log = dupe_succeeds(s, root, &["log", "-1", "--format=%s"]);
            let git_log = s.private(root).git(["log", "-1", "--format=%s"]).succeeds();
            assert_eq!(dupe_log.stdout, git_log.stdout);
            let dupe_stash = dupe_succeeds(s, root, &["stash", "list", "--format=%s"]);
            let git_stash = s
                .private(root)
                .git(["stash", "list", "--format=%s"])
                .succeeds();
            assert_eq!(dupe_stash.stdout, git_stash.stdout);
            if encoding == "UTF-16LE" {
                assert!(dupe_log.stdout.contains(&0), "{dupe_log:?}");
                assert!(dupe_stash.stdout.contains(&0), "{dupe_stash:?}");
            }

            // `--force` still detaches cleanly under `UTF-16LE`.
            let before = Tree::working(root);
            dupe_succeeds(s, root, &["detach", "--force"]);
            detached(root);
            assert!(before.changed_in(&Tree::working(root)).is_empty());
        }
    });
}

#[test]
fn pending_merge_autostash_refuses_detach_under_files_and_reftable_until_cleared() {
    under_each_release(|s| {
        // 1. Paused `merge --no-commit --autostash`: `MERGE_HEAD` + `MERGE_AUTOSTASH`,
        //    clean status, all commits pushed.
        let quit_case = divergent_pushed(s, "merge-quit");
        write(&quit_case.root, "notes/a.md", b"pending-merge\n");
        dupe_succeeds(
            s,
            &quit_case.root,
            &["merge", "--no-commit", "--autostash", "-Xours", "side"],
        );
        assert_clean_status(s, &quit_case.root);
        assert_eq!(
            dupe_succeeds(s, &quit_case.root, &["show", "MERGE_AUTOSTASH:notes/a.md"]).stdout,
            b"pending-merge\n"
        );
        assert_refused_unchanged(
            s,
            &quit_case,
            &[
                b"unapplied merge autostash",
                b"'git dupe merge --quit'",
                b"preserve any distinct staged version",
                b"'git dupe stash list'",
                b"'git dupe commit'",
                b"'git dupe merge --abort'",
            ],
        );
        // `merge --quit` moves the pending autostash into a normal stash entry: refusal
        // transitions to the normal unpushed-stash refusal, then `stash drop` clears it.
        dupe_succeeds(s, &quit_case.root, &["merge", "--quit"]);
        let line = assert_refused_unchanged(s, &quit_case, &[b"no remote-tracking branch"]);
        assert!(!holds(&line, b"unapplied merge autostash"), "{line:?}");
        dupe_succeeds(s, &quit_case.root, &["stash", "drop", "-q"]);
        dupe_succeeds(s, &quit_case.root, &["detach"]);
        detached(&quit_case.root);

        // 2. `merge --abort` clears the refusal and restores the edit; committing and
        //    pushing clears it too; `--force` detaches immediately.
        let abort_case = divergent_pushed(s, "merge-abort");
        write(&abort_case.root, "notes/a.md", b"pending-abort\n");
        dupe_succeeds(
            s,
            &abort_case.root,
            &["merge", "--no-commit", "--autostash", "-Xours", "side"],
        );
        dupe_succeeds(s, &abort_case.root, &["merge", "--abort"]);
        assert_eq!(
            fs::read(abort_case.root.join("notes/a.md")).unwrap(),
            b"pending-abort\n"
        );
        // Committing and pushing the restored edit lets `detach` exit 0.
        dupe_succeeds(s, &abort_case.root, &["commit", "-qam", "kept"]);
        dupe_succeeds(s, &abort_case.root, &["push", "-q", "origin", "main"]);
        dupe_succeeds(s, &abort_case.root, &["detach"]);
        detached(&abort_case.root);

        let finish_case = divergent_pushed(s, "merge-finish");
        write(&finish_case.root, "notes/a.md", b"pending-finish\n");
        dupe_succeeds(
            s,
            &finish_case.root,
            &["merge", "--no-commit", "--autostash", "-Xours", "side"],
        );
        dupe_succeeds(s, &finish_case.root, &["commit", "--no-edit"]);
        dupe_succeeds(s, &finish_case.root, &["commit", "-qam", "after-merge"]);
        dupe_succeeds(s, &finish_case.root, &["push", "-q", "origin", "main"]);
        dupe_succeeds(s, &finish_case.root, &["detach"]);
        detached(&finish_case.root);

        // 3. `merge --squash --autostash`: no `MERGE_HEAD`, so refusal names `merge --quit`
        //    and omits `merge --abort` (which would fail without `MERGE_HEAD`).
        let squash_case = divergent_pushed(s, "merge-squash");
        write(&squash_case.root, "notes/a.md", b"pending-squash\n");
        dupe_succeeds(
            s,
            &squash_case.root,
            &["merge", "--squash", "--autostash", "-Xours", "side"],
        );
        assert_clean_status(s, &squash_case.root);
        let line = assert_refused_unchanged(
            s,
            &squash_case,
            &[b"unapplied merge autostash", b"'git dupe merge --quit'"],
        );
        assert!(!holds(&line, b"merge --abort"), "{line:?}");
        dupe_succeeds(s, &squash_case.root, &["detach", "--force"]);
        detached(&squash_case.root);

        // 4. Non-over-refusal controls: paused merge WITHOUT autostash, and a pushed branch
        //    and tag literally named `MERGE_AUTOSTASH`, are NOT refused.
        let no_autostash = divergent_pushed(s, "merge-no-autostash");
        dupe_succeeds(
            s,
            &no_autostash.root,
            &["merge", "--no-commit", "-Xours", "side"],
        );
        assert_clean_status(s, &no_autostash.root);
        dupe_succeeds(s, &no_autostash.root, &["detach"]);
        detached(&no_autostash.root);

        let same_name = s.pushed_workspace("branch-tag-merge-autostash");
        dupe_succeeds(s, &same_name.root, &["branch", "MERGE_AUTOSTASH", "HEAD"]);
        dupe_succeeds(s, &same_name.root, &["tag", "MERGE_AUTOSTASH", "HEAD"]);
        dupe_succeeds(s, &same_name.root, &["detach"]);
        detached(&same_name.root);

        // 5. Under `reftable` storage (Git 2.54+ / 2.56.0): `MERGE_AUTOSTASH` has no file on
        //    disk, yet `show-ref --verify -q MERGE_AUTOSTASH` still catches it while ignoring
        //    a branch and tag of the same name.
        let reftable = divergent_pushed(s, "merge-reftable");
        if migrate_private_to_reftable(
            s,
            &reftable.root,
            "detach_autostash_and_encoding: reftable MERGE_AUTOSTASH",
        ) {
            write(&reftable.root, "notes/a.md", b"pending-reftable\n");
            dupe_succeeds(
                s,
                &reftable.root,
                &["merge", "--no-commit", "--autostash", "-Xours", "side"],
            );
            assert!(
                !reftable.root.join(".git/dupe/MERGE_AUTOSTASH").exists(),
                "expected MERGE_AUTOSTASH in reftable only"
            );
            assert_clean_status(s, &reftable.root);
            assert_refused_unchanged(
                s,
                &reftable,
                &[
                    b"unapplied merge autostash",
                    b"'git dupe merge --quit'",
                    b"preserve any distinct staged version",
                    b"'git dupe stash list'",
                    b"'git dupe commit'",
                    b"'git dupe merge --abort'",
                ],
            );
            dupe_succeeds(s, &reftable.root, &["merge", "--abort"]);
            dupe_succeeds(s, &reftable.root, &["checkout", "--", "notes/a.md"]);
            dupe_succeeds(s, &reftable.root, &["branch", "MERGE_AUTOSTASH", "HEAD"]);
            dupe_succeeds(s, &reftable.root, &["tag", "MERGE_AUTOSTASH", "HEAD"]);
            dupe_succeeds(s, &reftable.root, &["detach"]);
            detached(&reftable.root);
        }
    });
}

#[test]
fn pending_rebase_autostash_refuses_detach_for_merge_and_apply_backends() {
    under_each_release(|s| {
        // 1. Default merge backend (`rebase-merge/autostash`) paused with clean status.
        let merge_backend = divergent_pushed(s, "rebase-merge");
        write(&merge_backend.root, "notes/a.md", b"pending-rebase\n");
        let stopped = s
            .git(["dupe", "rebase", "--autostash", "--exec", "false", "HEAD^"])
            .from(&merge_backend.root)
            .run();
        assert_eq!(stopped.end, End::Code(1), "{stopped:?}");
        assert!(
            merge_backend
                .root
                .join(".git/dupe/rebase-merge/autostash")
                .is_file()
        );
        assert_clean_status(s, &merge_backend.root);
        assert_refused_unchanged(
            s,
            &merge_backend,
            &[
                b"unapplied rebase autostash",
                b"'git dupe rebase --quit'",
                b"preserve any distinct staged version",
                b"'git dupe stash list'",
                b"'git dupe rebase --continue'",
                b"'git dupe rebase --abort'",
            ],
        );
        // `--quit` moves the autostash into normal `refs/stash` checking.
        dupe_succeeds(s, &merge_backend.root, &["rebase", "--quit"]);
        let line = assert_refused_unchanged(s, &merge_backend, &[b"no remote-tracking branch"]);
        assert!(!holds(&line, b"unapplied rebase autostash"), "{line:?}");
        dupe_succeeds(s, &merge_backend.root, &["detach", "--force"]);
        detached(&merge_backend.root);

        // 2. `--apply` backend (`rebase-apply/rebasing` + `rebase-apply/autostash`) paused
        //    with clean status after resolving to identical tree.
        let apply_backend = divergent_pushed(s, "rebase-apply");
        write(&apply_backend.root, "notes/a.md", b"pending-apply\n");
        let stopped = s
            .git(["dupe", "rebase", "--apply", "--autostash", "side"])
            .from(&apply_backend.root)
            .run();
        assert_eq!(stopped.end, End::Code(1), "{stopped:?}");
        s.private(&apply_backend.root)
            .git(["checkout", "--ours", "notes/a.md"])
            .succeeds();
        private_add(s, &apply_backend.root, "notes/a.md");
        assert!(
            apply_backend
                .root
                .join(".git/dupe/rebase-apply/rebasing")
                .is_file()
        );
        assert!(
            apply_backend
                .root
                .join(".git/dupe/rebase-apply/autostash")
                .is_file()
        );
        assert_clean_status(s, &apply_backend.root);
        assert_refused_unchanged(
            s,
            &apply_backend,
            &[
                b"unapplied rebase autostash",
                b"'git dupe rebase --quit'",
                b"preserve any distinct staged version",
                b"'git dupe stash list'",
                b"'git dupe rebase --continue'",
                b"'git dupe rebase --abort'",
            ],
        );
        // `--abort` restores the edit and clears the pending-autostash refusal.
        dupe_succeeds(s, &apply_backend.root, &["rebase", "--abort"]);
        assert_eq!(
            fs::read(apply_backend.root.join("notes/a.md")).unwrap(),
            b"pending-apply\n"
        );
        dupe_succeeds(s, &apply_backend.root, &["checkout", "--", "notes/a.md"]);
        dupe_succeeds(s, &apply_backend.root, &["detach"]);
        detached(&apply_backend.root);

        // 3. Non-over-refusal control: paused rebase WITHOUT autostash, clean status, all
        //    commits pushed -> `detach` succeeds.
        let no_autostash = divergent_pushed(s, "rebase-no-autostash");
        let stopped = s
            .git(["dupe", "rebase", "--exec", "false", "HEAD^"])
            .from(&no_autostash.root)
            .run();
        assert_eq!(stopped.end, End::Code(1), "{stopped:?}");
        assert!(no_autostash.root.join(".git/dupe/rebase-merge").is_dir());
        assert!(
            !no_autostash
                .root
                .join(".git/dupe/rebase-merge/autostash")
                .exists()
        );
        assert_clean_status(s, &no_autostash.root);
        dupe_succeeds(s, &no_autostash.root, &["detach"]);
        detached(&no_autostash.root);
    });
}

#[test]
fn indeterminate_autostash_state_refuses_detach_as_unreadable_while_force_detaches() {
    under_each_release(|s| {
        // A directory standing at `MERGE_AUTOSTASH` cannot be read as a regular file and
        // must fail safe (exit 128, unreadable) without authorizing removal.
        let transfer = s.pushed_workspace("corrupt-merge-autostash");
        let bad = transfer.root.join(".git/dupe/MERGE_AUTOSTASH");
        fs::create_dir(&bad).unwrap();
        let line = assert_refused_unchanged(
            s,
            &transfer,
            &[b"cannot be read", b"fix or remove that entry"],
        );
        names(&line, b"not a regular file");
        assert!(!holds(&line, b"git dupe init"), "{line:?}");
        let before = Tree::working(&transfer.root);
        dupe_succeeds(s, &transfer.root, &["detach", "--force"]);
        detached(&transfer.root);
        assert!(before.changed_in(&Tree::working(&transfer.root)).is_empty());

        // Same for a directory standing at `rebase-merge/autostash`.
        let rebase_bad = s.pushed_workspace("corrupt-rebase-autostash");
        fs::create_dir_all(rebase_bad.root.join(".git/dupe/rebase-merge/autostash")).unwrap();
        let line = assert_refused_unchanged(
            s,
            &rebase_bad,
            &[b"cannot be read", b"fix or remove that entry"],
        );
        names(&line, b"not a regular file");
        assert!(!holds(&line, b"git dupe init"), "{line:?}");
        let before = Tree::working(&rebase_bad.root);
        dupe_succeeds(s, &rebase_bad.root, &["detach", "--force"]);
        detached(&rebase_bad.root);
        assert!(
            before
                .changed_in(&Tree::working(&rebase_bad.root))
                .is_empty()
        );
    });
}

#[test]
fn split_stage_pending_autostash_quit_remedy_preserves_both_blobs_across_detach() {
    under_each_release(|s| {
        for (kind, quit_cmd) in [
            ("merge", &b"'git dupe merge --quit'"[..]),
            ("rebase", &b"'git dupe rebase --quit'"[..]),
        ] {
            let transfer = divergent_pushed(s, &format!("split-{kind}"));
            let root = &transfer.root;
            write(root, "notes/a.md", b"staged-B\n");
            private_add(s, root, "notes/a.md");
            write(root, "notes/a.md", b"working-C\n");
            if kind == "merge" {
                let args = [
                    "merge",
                    "-q",
                    "--no-commit",
                    "--autostash",
                    "-Xours",
                    "side",
                ];
                dupe_succeeds(s, root, &args);
            } else {
                let args = ["dupe", "rebase", "--autostash", "--exec", "false", "HEAD^"];
                assert_eq!(s.git(args).from(root).run().end, End::Code(1));
            }
            assert_clean_status(s, root);
            assert_refused_unchanged(
                s,
                &transfer,
                &[
                    quit_cmd,
                    b"preserve any distinct staged version",
                    b"'git dupe stash list'",
                ],
            );

            // Following the printed `--quit` -> `stash pop --index` -> two commits -> push
            // remedy preserves both `staged-B` and `working-C` in the remote across `detach`.
            dupe_succeeds(s, root, &[kind, "--quit"]);
            if kind == "rebase" {
                dupe_succeeds(s, root, &["switch", "-q", "main"]);
            }
            dupe_succeeds(s, root, &["stash", "pop", "-q", "--index"]);
            dupe_succeeds(s, root, &["commit", "-q", "-m", "saved staged B"]);
            dupe_succeeds(s, root, &["commit", "-q", "-a", "-m", "saved working C"]);
            dupe_succeeds(s, root, &["push", "-q", "origin", "main"]);
            dupe_succeeds(s, root, &["detach"]);
            detached(root);

            for (rev, want) in [
                ("refs/heads/main^:notes/a.md", &b"staged-B\n"[..]),
                ("refs/heads/main:notes/a.md", b"working-C\n"),
            ] {
                let got = s
                    .git(["show", rev])
                    .from(&transfer.private_remote)
                    .succeeds();
                assert_eq!(got.stdout, want, "{kind} {rev}");
            }
        }
    });
}
