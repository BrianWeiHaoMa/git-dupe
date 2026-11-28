//! The hint after private `commit`, `cherry-pick`, `revert`, and `merge` exit 128 while
//! unmerged entries stand in the private index (`Holds/G19`, G22, G25, S12): after a
//! conflicting `stash pop` or `merge --squash` (no `MERGE_HEAD`/`CHERRY_PICK_HEAD`/
//! `REVERT_HEAD`), each exits 128 naming `git dupe add <path>` and `git dupe rm <path>`.
//! Existing `MERGE_HEAD`, `CHERRY_PICK_HEAD`, and `REVERT_HEAD` hints keep precedence over
//! the generic unmerged hint, while `commit -m x` during a stopped merge prints the unmerged
//! hint. Exit-0 runs of `commit`, `cherry-pick`, and `revert` add zero extra Git runs.

use std::path::{Path, PathBuf};

use crate::harness::{
    End, MERGE_HEAD, MERGE_IN_PROGRESS_HINT as MERGE, Scenario, asked_after, dupe_succeeds, hinted,
    holds, private_add, private_commit, under_each_release, unhinted, write,
};

const UNMERGED_HINT: [&[u8]; 5] = [
    b"'git dupe add <path>'",
    b"'git dupe rm <path>'",
    b"'git --literal-pathspecs dupe git add -- <path>'",
    b"'git --literal-pathspecs dupe rm -- <path>'",
    b"plain 'git add' and 'git rm' act on the project's repository",
];

fn fixture(s: &Scenario, name: &str) -> PathBuf {
    for (key, value) in [
        ("user.name", "Scenario"),
        ("user.email", "scenario@example.invalid"),
        ("maintenance.auto", "false"),
        ("core.editor", "true"),
    ] {
        s.git(["config", "--global", key, value]).succeeds();
    }
    let root = s.dir().join(name);
    s.repository(&root);
    s.init(&root);
    write(&root, ".gitdupe", b"notes.txt\n");
    private_add(s, &root, ".gitdupe");
    write(&root, "notes.txt", b"base\n");
    private_add(s, &root, "notes.txt");
    private_commit(s, &root);

    dupe_succeeds(s, &root, &["switch", "-q", "-c", "side"]);
    write(&root, "notes.txt", b"side\n");
    private_add(s, &root, "notes.txt");
    private_commit(s, &root);

    dupe_succeeds(s, &root, &["switch", "-q", "main"]);
    write(&root, "notes.txt", b"main\n");
    private_add(s, &root, "notes.txt");
    private_commit(s, &root);
    root
}

fn head_sha(s: &Scenario, root: &Path, rev: &str) -> String {
    let out = s.private(root).git(["rev-parse", rev]).succeeds();
    String::from_utf8(out.stdout).unwrap().trim().to_owned()
}

#[test]
fn commit_cherry_pick_revert_and_merge_exiting_128_over_unmerged_entries_name_add_and_rm() {
    under_each_release(|s| {
        let root = fixture(s, "stash-pop-conflict");
        let side = head_sha(s, &root, "side");

        // Conflicting `stash pop` leaves unmerged entries with no `MERGE_HEAD`.
        write(&root, "notes.txt", b"stashed\n");
        dupe_succeeds(s, &root, &["stash", "push"]);
        write(&root, "notes.txt", b"after-stash\n");
        private_add(s, &root, "notes.txt");
        private_commit(s, &root);
        let popped = s.git(["dupe", "stash", "pop"]).from(&root).run();
        assert_eq!(popped.end, End::Code(1), "{popped:?}");
        assert_eq!(s.private(&root).git(MERGE_HEAD).run().end, End::Code(1));

        for words in [
            &["commit", "-m", "x"][..],
            &["cherry-pick", &side],
            &["cherry-pick", "-n", &side],
            &["revert", "HEAD"],
            &["revert", "-n", "HEAD"],
            &["merge", "side"],
        ] {
            let ours = hinted(s, &root, words, &UNMERGED_HINT);
            assert_eq!(ours.end, End::Code(128), "{words:?}: {ours:?}");
        }
        // Help requests get no hint.
        for words in [
            &["commit", "-h"][..],
            &["cherry-pick", "-h"],
            &["revert", "-h"],
            &["merge", "-h"],
        ] {
            unhinted(s, &root, words);
        }

        // Same after a conflicting `merge --squash` (also leaves no `MERGE_HEAD`).
        let sq = fixture(s, "squash-conflict");
        let sq_side = head_sha(s, &sq, "side");
        let squashed = s.git(["dupe", "merge", "--squash", "side"]).from(&sq).run();
        assert_eq!(squashed.end, End::Code(1), "{squashed:?}");
        assert_eq!(s.private(&sq).git(MERGE_HEAD).run().end, End::Code(1));
        for words in [
            &["commit", "-m", "x"][..],
            &["cherry-pick", &sq_side],
            &["revert", "HEAD"],
            &["merge", "side"],
        ] {
            let ours = hinted(s, &sq, words, &UNMERGED_HINT);
            assert_eq!(ours.end, End::Code(128), "{words:?}: {ours:?}");
        }

        // For a filename holding pathspec metacharacters (`draft[1].md`) beside a clean
        // `draft1.md`, following the hint's `--literal-pathspecs` form resolves only the
        // bracketed path without touching `draft1.md`.
        let lit = fixture(s, "literal-conflict");
        write(&lit, "notes/draft1.md", b"clean\n");
        write(&lit, "notes/draft[1].md", b"base\n");
        dupe_succeeds(s, &lit, &["hide", "notes"]);
        s.git([
            "--literal-pathspecs",
            "dupe",
            "git",
            "add",
            "--",
            "notes/draft[1].md",
        ])
        .from(&lit)
        .succeeds();
        dupe_succeeds(s, &lit, &["add", "notes/draft1.md"]);
        private_commit(s, &lit);
        dupe_succeeds(s, &lit, &["switch", "-q", "-c", "lit-side"]);
        write(&lit, "notes/draft[1].md", b"side\n");
        s.git([
            "--literal-pathspecs",
            "dupe",
            "git",
            "add",
            "--",
            "notes/draft[1].md",
        ])
        .from(&lit)
        .succeeds();
        private_commit(s, &lit);
        dupe_succeeds(s, &lit, &["switch", "-q", "main"]);
        write(&lit, "notes/draft[1].md", b"main\n");
        s.git([
            "--literal-pathspecs",
            "dupe",
            "git",
            "add",
            "--",
            "notes/draft[1].md",
        ])
        .from(&lit)
        .succeeds();
        private_commit(s, &lit);
        let lit_squash = s
            .git(["dupe", "merge", "--squash", "lit-side"])
            .from(&lit)
            .run();
        assert_eq!(lit_squash.end, End::Code(1), "{lit_squash:?}");
        let lit_commit = hinted(s, &lit, &["commit", "-m", "x"], &UNMERGED_HINT);
        assert_eq!(lit_commit.end, End::Code(128), "{lit_commit:?}");
        s.git([
            "--literal-pathspecs",
            "dupe",
            "rm",
            "--",
            "notes/draft[1].md",
        ])
        .from(&lit)
        .succeeds();
        let tracked = s.private(&lit).git(["ls-files"]).succeeds();
        let tracked = String::from_utf8(tracked.stdout).unwrap();
        assert!(tracked.contains("notes/draft1.md"), "{tracked}");
        assert!(!tracked.contains("notes/draft[1].md"), "{tracked}");
    });
}

#[test]
fn in_progress_hints_keep_precedence_and_exit_0_adds_no_git_runs() {
    under_each_release(|s| {
        let root = fixture(s, "precedence");
        let side = head_sha(s, &root, "side");

        // With `MERGE_HEAD` standing: `merge` keeps `MERGE`, while `commit -m x` gets
        // the unmerged hint.
        let merged = hinted(s, &root, &["merge", "--no-edit", "side"], &MERGE);
        assert_eq!(merged.end, End::Code(1), "{merged:?}");
        let merge_again = hinted(s, &root, &["merge", "side"], &MERGE);
        assert_eq!(merge_again.end, End::Code(128), "{merge_again:?}");
        assert!(
            !holds(&merge_again.stderr, b"'git dupe rm <path>'"),
            "{merge_again:?}"
        );

        let commit_during_merge = hinted(s, &root, &["commit", "-m", "x"], &UNMERGED_HINT);
        assert_eq!(
            commit_during_merge.end,
            End::Code(128),
            "{commit_during_merge:?}"
        );
        dupe_succeeds(s, &root, &["merge", "--abort"]);

        // With `CHERRY_PICK_HEAD` standing: `cherry-pick` keeps `CHERRY_PICK`.
        let picked = s.git(["dupe", "cherry-pick", &side]).from(&root).run();
        assert_eq!(picked.end, End::Code(1), "{picked:?}");
        let pick_again = hinted(
            s,
            &root,
            &["cherry-pick", &side],
            &[b"'git dupe cherry-pick --continue'"],
        );
        assert_eq!(pick_again.end, End::Code(128), "{pick_again:?}");
        assert!(
            !holds(&pick_again.stderr, b"'git dupe rm <path>'"),
            "{pick_again:?}"
        );
        dupe_succeeds(s, &root, &["cherry-pick", "--abort"]);

        // With `REVERT_HEAD` standing: `revert` keeps `REVERT`.
        let reverted = s.git(["dupe", "revert", "HEAD~1"]).from(&root).run();
        assert_eq!(reverted.end, End::Code(1), "{reverted:?}");
        let revert_again = hinted(
            s,
            &root,
            &["revert", "HEAD"],
            &[b"'git dupe revert --continue'"],
        );
        assert_eq!(revert_again.end, End::Code(128), "{revert_again:?}");
        assert!(
            !holds(&revert_again.stderr, b"'git dupe rm <path>'"),
            "{revert_again:?}"
        );
        dupe_succeeds(s, &root, &["revert", "--abort"]);

        // Exit-0 runs of `commit`, `cherry-pick`, and `revert` add zero extra Git runs (G22).
        write(&root, "notes.txt", b"clean-1\n");
        private_add(s, &root, "notes.txt");
        asked_after(s, &root, &["commit", "-m", "clean-1"], End::Code(0), &[]);
        dupe_succeeds(s, &root, &["switch", "-q", "-c", "extra"]);
        write(&root, "other.txt", b"extra\n");
        private_add(s, &root, "other.txt");
        private_commit(s, &root);
        let extra = head_sha(s, &root, "extra");
        dupe_succeeds(s, &root, &["switch", "-q", "main"]);
        asked_after(s, &root, &["cherry-pick", &extra], End::Code(0), &[]);
        asked_after(
            s,
            &root,
            &["revert", "--no-edit", "HEAD"],
            End::Code(0),
            &[],
        );
    });
}
