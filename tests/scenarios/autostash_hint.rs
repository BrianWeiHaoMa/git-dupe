//! The hint after a private `merge`, `rebase`, or `pull` whose autostash came back with
//! conflicts (`Holds/G19`, `Holds/G18`, S12): the run exits 0, a stash entry keeps the
//! changes, and the index holds unmerged entries, which such a run leaves no other way but
//! under `--quit`, which `pull` lacks. One `hint:` follows Git's output, naming
//! `git dupe add`, `git dupe stash drop`, `git dupe reset --hard`, and
//! `git dupe stash pop --index` (with `--no-index` pop and apply fallbacks),
//! whether `--autostash` or the configuration asked for the autostash. A merge stopped by
//! its own conflicts exits 1 and gets the line of a merge in progress, not this one, as does
//! a pull stopped by its merge's conflicts; a stopped rebase, a pull's included, gets its own
//! line; a `--quit`, which exits 0 leaving its conflicts unmerged and any autostash
//! unapplied in the stash, gets none. The question is one `ls-files -u -z` after a run that
//! exited 0 and left no stop, and none after any other end, where a merge or a pull asks
//! about a merge in progress instead (G22).

use std::fs;
use std::path::{Path, PathBuf};

use crate::harness::{
    End, MERGE_HEAD, MERGE_IN_PROGRESS_HINT as MERGE, STOPPED_REBASE_HINT, Scenario, asked_after,
    dupe_succeeds, gits_then_one_hint, hinted, holds, migrate_private_to_reftable, private_add,
    private_alias, private_commit, text, transfer_asked_after, under_each_release, unhinted, write,
    write_executable,
};

/// The commands the hint after an autostash that came back with conflicts names.
const AUTOSTASH: [&[u8]; 6] = [
    b"'git dupe add <path>'",
    b"'git dupe stash drop'",
    b"'git dupe reset --hard'",
    b"'git dupe stash pop --index'",
    b"'git dupe stash pop --no-index'",
    b"'git dupe stash apply --no-index'",
];

/// The commands the hint after a paused `merge --no-commit --autostash` names.
const MERGE_AUTOSTASH_PENDING: [&[u8]; 7] = [
    b"'git dupe merge --quit'",
    b"'git dupe stash list'",
    b"when none needs keeping",
    b"'git dupe commit'",
    b"--allow-empty",
    b"'git dupe merge --abort'",
    b"plain 'git stash pop' acts on the project's repository",
];

/// The commands the hint after a paused `merge --squash --autostash` names (no `--abort`).
const SQUASH_AUTOSTASH_PENDING: [&[u8]; 6] = [
    b"'git dupe merge --quit'",
    b"'git dupe stash list'",
    b"when none needs keeping",
    b"'git dupe commit'",
    b"--allow-empty",
    b"plain 'git stash pop' acts on the project's repository",
];

/// The commands the hint after a detaching `checkout -m` / `switch -m` with conflicts names.
const DETACHED_CARRIED: [&[u8]; 8] = [
    b"HEAD is now detached",
    b"'git dupe add <path>'",
    b"'git dupe stash drop'",
    b"'git dupe reset --hard'",
    b"'git dupe stash pop --index'",
    b"'git dupe stash pop --no-index'",
    b"'git dupe stash apply --no-index'",
    b"'git dupe switch -c <new-branch-name>'",
];

/// An attached workspace whose private `notes.txt` and `other.txt` read `one` and `other`
/// in the first commit, `notes.txt` reading `side` on the branch `side` and `other.txt`
/// reading `main` on `main`, which is checked out and tagged `start`; `.gitdupe`, listing
/// both, is committed in the first. Merging or rebasing onto `side` with `notes.txt`
/// edited brings the edit back with conflicts.
fn fixture(s: &Scenario) -> PathBuf {
    for (key, value) in [
        ("user.name", "Scenario"),
        ("user.email", "scenario@example.invalid"),
        ("maintenance.auto", "false"),
        ("core.editor", "true"),
    ] {
        s.git(["config", "--global", key, value]).succeeds();
    }
    let root = s.dir().join("workspace");
    s.repository(&root);
    s.init(&root);
    write(&root, ".gitdupe", b"notes.txt\nother.txt\n");
    write(&root, "other.txt", b"other\n");
    for (switch, path, content) in [
        (&[][..], "notes.txt", "one\n"),
        (&["switch", "-q", "-c", "side"], "notes.txt", "side\n"),
        (&["switch", "-q", "main"], "other.txt", "main\n"),
    ] {
        if !switch.is_empty() {
            s.private(&root).git(switch).succeeds();
        }
        write(&root, path, content.as_bytes());
        for added in [".gitdupe", "notes.txt", "other.txt"] {
            private_add(s, &root, added);
        }
        private_commit(s, &root);
    }
    s.private(&root).git(["tag", "start"]).succeeds();
    s.git(["dupe", "status"]).from(&root).succeeds();
    root
}

/// Puts the private `main` of the workspace at `root` back at `start`, with no stash
/// entry, and edits `notes.txt`.
fn edited(s: &Scenario, root: &Path) {
    s.private(root)
        .git(["reset", "-q", "--hard", "start"])
        .succeeds();
    s.private(root).git(["stash", "clear"]).succeeds();
    write(root, "notes.txt", b"edited\n");
}

/// Gives the workspace at `root` the private remote `origin`, a bare repository beside it
/// whose `main` holds the commit of `side`, as the upstream of `main`: a pull onto `start`
/// with `notes.txt` edited brings the edit back with conflicts, as the merge does.
fn tracking_side(s: &Scenario, root: &Path) {
    let remote = s.dir().join("private.git");
    s.bare_repository(&remote);
    for words in [
        &["remote", "add", "origin", text(&remote)][..],
        &["push", "-q", "origin", "side:main"],
        &["fetch", "-q", "origin"],
        &["branch", "-q", "--set-upstream-to=origin/main", "main"],
    ] {
        dupe_succeeds(s, root, words);
    }
}

/// Whether the private index of the workspace at `root` holds an unmerged entry.
fn unmerged(s: &Scenario, root: &Path) -> bool {
    !s.private(root)
        .git(["ls-files", "-u", "-z"])
        .succeeds()
        .stdout
        .is_empty()
}

/// How many entries the private stash of the workspace at `root` holds.
fn stashed(s: &Scenario, root: &Path) -> usize {
    let listed = s
        .private(root)
        .git(["stash", "list", "--format=%H"])
        .succeeds();
    listed.stdout.split(|&byte| byte == b'\n').count() - 1
}

#[test]
fn a_merge_whose_autostash_comes_back_with_conflicts_ends_with_one_hint() {
    under_each_release(|s| {
        let root = fixture(s);
        edited(s, &root);
        let words = ["merge", "--autostash", "--no-edit", "side"];
        let merged = hinted(s, &root, &words, &AUTOSTASH);
        assert_eq!(merged.end, End::Code(0), "{merged:?}");
        assert!(unmerged(s, &root));
        assert_eq!(stashed(s, &root), 1);
        // Its commands do what it says: resolved, the entry is dropped.
        s.git(["dupe", "add", "notes.txt"]).from(&root).succeeds();
        s.git(["dupe", "stash", "drop"]).from(&root).succeeds();
        assert!(!unmerged(s, &root));
        assert_eq!(stashed(s, &root), 0);

        // Or the changes that came back are thrown away, the entry keeping them.
        edited(s, &root);
        hinted(s, &root, &words, &AUTOSTASH);
        s.git(["dupe", "reset", "--hard"]).from(&root).succeeds();
        assert!(!unmerged(s, &root));
        assert_eq!(stashed(s, &root), 1);
        assert_eq!(fs::read(root.join("notes.txt")).unwrap(), b"side\n");
        let shown = s
            .git(["dupe", "stash", "show", "-p"])
            .from(&root)
            .succeeds();
        assert!(
            shown.stdout.windows(7).any(|window| window == b"+edited"),
            "{shown:?}"
        );
    });
}

#[test]
fn a_rebase_and_the_configured_autostash_end_with_the_same_hint() {
    under_each_release(|s| {
        let root = fixture(s);
        edited(s, &root);
        let rebased = hinted(s, &root, &["rebase", "--autostash", "side"], &AUTOSTASH);
        assert_eq!(rebased.end, End::Code(0), "{rebased:?}");
        assert!(unmerged(s, &root));
        assert_eq!(stashed(s, &root), 1);
        // The configuration asks for the autostash as the option does: the index decides.
        for (key, words) in [
            ("rebase.autoStash", &["rebase", "side"][..]),
            ("merge.autoStash", &["merge", "--no-edit", "side"]),
        ] {
            s.private(&root).git(["config", key, "true"]).succeeds();
            edited(s, &root);
            let ended = hinted(s, &root, words, &AUTOSTASH);
            assert_eq!(ended.end, End::Code(0), "{ended:?}");
            s.private(&root).git(["config", "--unset", key]).succeeds();
        }
        private_alias(s, &root, "ma", "merge --autostash --no-edit");
        edited(s, &root);
        hinted(s, &root, &["ma", "side"], &AUTOSTASH);

        // The unmerged entry lies outside the user's directory: the index is asked whole.
        let below = root.join("below");
        fs::create_dir(&below).unwrap();
        edited(s, &root);
        let moment = "@1700000000 +0000";
        let words = ["merge", "--autostash", "--no-edit", "side"];
        let gits = s
            .private(&root)
            .git(["-c", "help.autocorrect=0"].iter().chain(&words))
            .from(&below)
            .variable("GIT_AUTHOR_DATE", moment)
            .variable("GIT_COMMITTER_DATE", moment)
            .run();
        edited(s, &root);
        let ours = s
            .git(["dupe"].iter().chain(&words))
            .from(&below)
            .variable("GIT_AUTHOR_DATE", moment)
            .variable("GIT_COMMITTER_DATE", moment)
            .run();
        gits_then_one_hint(&ours, &gits, &AUTOSTASH);
        assert_eq!(ours.end, End::Code(0), "{ours:?}");
    });
}

#[test]
fn a_merge_or_rebase_that_stops_or_brings_nothing_back_gets_no_autostash_hint() {
    under_each_release(|s| {
        let root = fixture(s);
        edited(s, &root);
        unhinted(s, &root, &["merge", "--autostash", "-h"]);
        // Nothing edited: the merge exits 0 with nothing unmerged.
        s.private(&root)
            .git(["reset", "-q", "--hard", "start"])
            .succeeds();
        let clean = unhinted(s, &root, &["merge", "--no-edit", "side"]);
        assert_eq!(clean.end, End::Code(0), "{clean:?}");
        // A merge stopped by its own conflicts leaves unmerged entries and exits 1: the line
        // of a merge in progress, not the autostash's.
        s.private(&root)
            .git(["reset", "-q", "--hard", "start"])
            .succeeds();
        write(&root, "notes.txt", b"main\n");
        private_add(s, &root, "notes.txt");
        private_commit(s, &root);
        let conflicted = hinted(s, &root, &["merge", "--no-edit", "side"], &MERGE);
        assert_eq!(conflicted.end, End::Code(1), "{conflicted:?}");
        assert!(
            !holds(&conflicted.stderr, b"'git dupe stash drop'"),
            "{conflicted:?}"
        );
        assert!(unmerged(s, &root));
        let aborted = unhinted(s, &root, &["merge", "--abort"]);
        assert_eq!(aborted.end, End::Code(0), "{aborted:?}");
        // A rebase stopped by a conflict gets the stop's line, not the autostash's.
        let stopped = hinted(s, &root, &["rebase", "side"], &STOPPED_REBASE_HINT);
        assert_eq!(stopped.end, End::Code(1), "{stopped:?}");
        let aborted = unhinted(s, &root, &["rebase", "--abort"]);
        assert_eq!(aborted.end, End::Code(0), "{aborted:?}");

        // `--quit` exits 0 leaving the conflicts unmerged, and no autostash came back.
        let conflicted = s.private(&root).git(["merge", "--no-edit", "side"]).run();
        assert_eq!(conflicted.end, End::Code(1), "{conflicted:?}");
        for _ in 0..2 {
            let quit = unhinted(s, &root, &["merge", "--quit"]);
            assert_eq!(quit.end, End::Code(0), "{quit:?}");
            assert!(unmerged(s, &root));
        }
        s.private(&root).git(["reset", "-q", "--hard"]).succeeds();
        // With an autostash, `rebase --quit` keeps it in the stash, never applied: its
        // `stash drop` would throw the edit away.
        write(&root, "other.txt", b"edited\n");
        let stopped = hinted(
            s,
            &root,
            &["rebase", "--autostash", "side"],
            &STOPPED_REBASE_HINT,
        );
        assert_eq!(stopped.end, End::Code(1), "{stopped:?}");
        let quit = unhinted(s, &root, &["rebase", "--quit"]);
        assert_eq!(quit.end, End::Code(0), "{quit:?}");
        assert!(unmerged(s, &root));
        assert_eq!(stashed(s, &root), 1);
    });
}

#[test]
fn the_unmerged_entries_are_asked_about_once_after_a_run_that_exited_0() {
    under_each_release(|s| {
        let root = fixture(s);
        let unmerged_entries: &[&str] = &["ls-files", "-u", "-z"];
        let merge_autostash: &[&str] = &["show-ref", "--verify", "-q", "MERGE_AUTOSTASH"];
        let merge = ["merge", "--no-edit", "side"];
        asked_after(
            s,
            &root,
            &merge,
            End::Code(0),
            &[unmerged_entries, merge_autostash],
        );
        s.private(&root)
            .git(["reset", "-q", "--hard", "start"])
            .succeeds();
        write(&root, "notes.txt", b"main\n");
        private_add(s, &root, "notes.txt");
        private_commit(s, &root);
        // Stopped by its own conflicts, exit 1: asked whether a merge is in progress.
        asked_after(s, &root, &merge, End::Code(1), &[MERGE_HEAD]);
        asked_after(
            s,
            &root,
            &["merge", "--abort"],
            End::Code(0),
            &[unmerged_entries, merge_autostash],
        );
        asked_after(s, &root, &["rebase", "side"], End::Code(1), &[]);
        asked_after(
            s,
            &root,
            &["rebase", "--abort"],
            End::Code(0),
            &[unmerged_entries],
        );
        s.private(&root).git(["merge", "--no-edit", "side"]).run();
        asked_after(s, &root, &["merge", "--quit"], End::Code(0), &[]);
    });
}

#[test]
fn a_pull_whose_autostash_comes_back_with_conflicts_ends_with_the_same_hint() {
    under_each_release(|s| {
        let root = fixture(s);
        tracking_side(s, &root);
        edited(s, &root);
        let words = ["pull", "--autostash", "--no-rebase", "--no-edit"];
        let pulled = hinted(s, &root, &words, &AUTOSTASH);
        assert_eq!(pulled.end, End::Code(0), "{pulled:?}");
        assert!(unmerged(s, &root));
        assert_eq!(stashed(s, &root), 1);
        // Its commands do what it says: resolved, the entry is dropped.
        s.git(["dupe", "add", "notes.txt"]).from(&root).succeeds();
        s.git(["dupe", "stash", "drop"]).from(&root).succeeds();
        assert!(!unmerged(s, &root));
        assert_eq!(stashed(s, &root), 0);
        // A rebasing pull, its autostash asked for by the configuration.
        s.private(&root)
            .git(["config", "rebase.autoStash", "true"])
            .succeeds();
        edited(s, &root);
        let rebased = hinted(s, &root, &["pull", "--rebase"], &AUTOSTASH);
        assert_eq!(rebased.end, End::Code(0), "{rebased:?}");
        assert!(unmerged(s, &root));
        s.private(&root)
            .git(["config", "--unset", "rebase.autoStash"])
            .succeeds();
        private_alias(s, &root, "pa", "pull --autostash --no-rebase --no-edit");
        edited(s, &root);
        hinted(s, &root, &["pa"], &AUTOSTASH);
        edited(s, &root);
        unhinted(s, &root, &["pull", "--autostash", "-h"]);

        // Nothing edited: the pull exits 0 with nothing unmerged.
        s.private(&root)
            .git(["reset", "-q", "--hard", "start"])
            .succeeds();
        let clean = unhinted(
            s,
            &root,
            &["pull", "--autostash", "--no-rebase", "--no-edit"],
        );
        assert_eq!(clean.end, End::Code(0), "{clean:?}");
        // A pull stopped by its merge's conflicts exits 1: the line of a merge in progress.
        // Stopped by its rebase's, it gets the stop's line (`Holds/G18`).
        s.private(&root)
            .git(["reset", "-q", "--hard", "start"])
            .succeeds();
        write(&root, "notes.txt", b"main\n");
        private_add(s, &root, "notes.txt");
        private_commit(s, &root);
        let words = ["pull", "--no-rebase", "--no-edit"];
        let conflicted = hinted(s, &root, &words, &MERGE);
        assert_eq!(conflicted.end, End::Code(1), "{conflicted:?}");
        assert!(unmerged(s, &root));
        s.git(["dupe", "merge", "--abort"]).from(&root).succeeds();
        let stopped = hinted(s, &root, &["pull", "--rebase"], &STOPPED_REBASE_HINT);
        assert_eq!(stopped.end, End::Code(1), "{stopped:?}");
        s.git(["dupe", "rebase", "--abort"]).from(&root).succeeds();
    });
}

#[test]
fn the_unmerged_entries_are_asked_about_once_after_a_pull_that_exited_0() {
    under_each_release(|s| {
        let root = fixture(s);
        tracking_side(s, &root);
        let unmerged_entries: &[&str] = &["ls-files", "-u", "-z"];
        let pull = ["pull", "--no-rebase", "--no-edit"];
        transfer_asked_after(s, &root, &pull, End::Code(0), true, &[unmerged_entries]);
        // Given a refspec, `HEAD` is not read; the words after it are options to Git.
        let refspec = ["pull", "origin", "main", "--no-rebase", "--no-edit"];
        transfer_asked_after(s, &root, &refspec, End::Code(0), false, &[unmerged_entries]);
        // Stopped by its merge's conflicts, exit 1: asked whether a merge is in progress.
        s.private(&root)
            .git(["reset", "-q", "--hard", "start"])
            .succeeds();
        write(&root, "notes.txt", b"main\n");
        private_add(s, &root, "notes.txt");
        private_commit(s, &root);
        transfer_asked_after(s, &root, &pull, End::Code(1), true, &[MERGE_HEAD]);
    });
}

#[test]
fn paused_autostash_merge_and_completing_commit_hints_cover_conflict_clean_squash_and_reftable() {
    under_each_release(|s| {
        let root = fixture(s);
        // Make `main` and `side` both modify `notes.txt` so `--no-commit --autostash -Xtheirs`
        // pauses cleanly, then `commit --no-edit` reapplies the autostash with conflicts.
        write(&root, "notes.txt", b"main-line\n");
        private_add(s, &root, "notes.txt");
        private_commit(s, &root);
        s.private(&root).git(["tag", "-f", "start"]).succeeds();

        // 1. Paused `merge --no-ff --no-commit --autostash` -> pending hint, then
        //    completing `commit --no-edit` conflicting on autostash -> `AUTOSTASH` hint.
        edited(s, &root);
        let paused = hinted(
            s,
            &root,
            &[
                "merge",
                "--no-ff",
                "--no-commit",
                "--autostash",
                "-Xtheirs",
                "side",
            ],
            &MERGE_AUTOSTASH_PENDING,
        );
        assert_eq!(paused.end, End::Code(0), "{paused:?}");
        assert!(!unmerged(s, &root));
        // `--dry-run` leaves `MERGE_AUTOSTASH` pending and prints no hint.
        let dry = unhinted(s, &root, &["commit", "--dry-run"]);
        assert_eq!(dry.end, End::Code(0), "{dry:?}");
        let completed = hinted(s, &root, &["commit", "--no-edit"], &AUTOSTASH);
        assert_eq!(completed.end, End::Code(0), "{completed:?}");
        assert!(unmerged(s, &root));
        assert_eq!(stashed(s, &root), 1);

        // 2. Clean completing commit (autostash on untouched `other.txt` reapplies cleanly)
        //    must stay quiet.
        s.private(&root)
            .git(["reset", "-q", "--hard", "start"])
            .succeeds();
        s.private(&root).git(["stash", "clear"]).succeeds();
        write(&root, "other.txt", b"clean-autostash\n");
        let paused = hinted(
            s,
            &root,
            &["merge", "--no-commit", "--autostash", "-Xtheirs", "side"],
            &MERGE_AUTOSTASH_PENDING,
        );
        assert_eq!(paused.end, End::Code(0), "{paused:?}");
        let clean_commit = unhinted(s, &root, &["commit", "--no-edit"]);
        assert_eq!(clean_commit.end, End::Code(0), "{clean_commit:?}");
        assert!(!unmerged(s, &root));
        assert_eq!(
            fs::read(root.join("other.txt")).unwrap(),
            b"clean-autostash\n"
        );

        // 3. Paused `merge --squash --autostash`: no `MERGE_HEAD`, so hint omits
        //    `merge --abort`, and completing `commit -m sq` with conflict prints `AUTOSTASH`.
        edited(s, &root);
        let squashed = hinted(
            s,
            &root,
            &["merge", "--squash", "--autostash", "-Xtheirs", "side"],
            &SQUASH_AUTOSTASH_PENDING,
        );
        assert_eq!(squashed.end, End::Code(0), "{squashed:?}");
        assert!(!holds(&squashed.stderr, b"merge --abort"), "{squashed:?}");
        let sq_commit = hinted(s, &root, &["commit", "-m", "sq"], &AUTOSTASH);
        assert_eq!(sq_commit.end, End::Code(0), "{sq_commit:?}");
        assert!(unmerged(s, &root));

        // 4. Ordinary commit exiting 0 adds zero extra Git runs (G22).
        s.private(&root)
            .git(["reset", "-q", "--hard", "start"])
            .succeeds();
        s.private(&root).git(["stash", "clear"]).succeeds();
        write(&root, "other.txt", b"ordinary\n");
        private_add(s, &root, "other.txt");
        asked_after(s, &root, &["commit", "-m", "ordinary"], End::Code(0), &[]);

        // 5. Under `reftable` storage (Git 2.48+ / 2.56.0): paused merge and completing
        //    commit both work even though `MERGE_AUTOSTASH` is not a file on disk.
        s.private(&root)
            .git(["reset", "-q", "--hard", "start"])
            .succeeds();
        if migrate_private_to_reftable(s, &root, "autostash_hint: reftable MERGE_AUTOSTASH") {
            edited(s, &root);
            let paused = hinted(
                s,
                &root,
                &["merge", "--no-commit", "--autostash", "-Xtheirs", "side"],
                &MERGE_AUTOSTASH_PENDING,
            );
            assert_eq!(paused.end, End::Code(0), "{paused:?}");
            assert!(!root.join(".git/dupe/MERGE_AUTOSTASH").exists());
            let completed = hinted(s, &root, &["commit", "--no-edit"], &AUTOSTASH);
            assert_eq!(completed.end, End::Code(0), "{completed:?}");
            assert!(unmerged(s, &root));
        }
    });
}

#[test]
fn detaching_checkout_merge_with_conflicts_prefers_conflict_hint_over_switch_dash() {
    under_each_release(|s| {
        let root = fixture(s);
        // Track a public file and leave an uncommitted public edit so following the private
        // hint never touches the project's edit.
        write(&root, "README.md", b"public-base\n");
        s.git(["add", "README.md"]).from(&root).succeeds();
        s.commit_public(&root);
        write(&root, "README.md", b"public-edit\n");

        let side_hash = String::from_utf8(
            s.private(&root)
                .git(["rev-parse", "side"])
                .succeeds()
                .stdout,
        )
        .unwrap();
        let side_hash = side_hash.trim().to_owned();
        s.private(&root).git(["tag", "side-tag", "side"]).succeeds();

        for words in [
            &["checkout", "-m", side_hash.as_str()][..],
            &["checkout", "-m", "side-tag"],
            &["checkout", "-m", "side^0"],
            &["checkout", "--merg", "side^0"],
            &["checkout", "--m", "side^0"],
            &["switch", "-m", "--detach", "side"],
            &["switch", "--merg", "--detach", "side"],
        ] {
            edited(s, &root);
            let ours = hinted(s, &root, words, &DETACHED_CARRIED);
            assert_eq!(ours.end, End::Code(0), "{words:?}: {ours:?}");
            assert!(unmerged(s, &root), "{words:?}");
            assert!(
                !holds(&ours.stderr, b"'git dupe switch -'"),
                "offered switch - over conflicts for {words:?}: {ours:?}"
            );
            // Conditioned stash/reset wording stays accurate on 2.43.0 and 2.55.0+.
            let stderr = String::from_utf8_lossy(&ours.stderr);
            let hint = stderr.lines().last().unwrap();
            let conditioned = hint.find("where Git also kept them").unwrap();
            assert!(hint.find("'git dupe add <path>'").unwrap() < conditioned);
            assert!(hint.find("'git dupe stash drop'").unwrap() > conditioned);
            assert!(hint.find("'git dupe reset --hard'").unwrap() > conditioned);
            assert!(hint.find("'git dupe stash pop --index'").unwrap() > conditioned);
            assert!(hint.find("'git dupe stash pop --no-index'").unwrap() > conditioned);
            assert!(hint.find("'git dupe stash apply --no-index'").unwrap() > conditioned);
            assert!(!hint.contains("'git dupe stash pop'"), "{hint}");

            // Reset back to `main` for next spelling.
            s.private(&root).git(["reset", "-q", "--hard"]).succeeds();
            s.private(&root).git(["switch", "-q", "main"]).succeeds();
        }

        // Following the hint's resolve + `switch -c` keeps commits and preserves the
        // public edit.
        edited(s, &root);
        hinted(s, &root, &["checkout", "-m", &side_hash], &DETACHED_CARRIED);
        write(&root, "notes.txt", b"resolved\n");
        dupe_succeeds(s, &root, &["add", "notes.txt"]);
        dupe_succeeds(s, &root, &["switch", "-c", "saved"]);
        assert_eq!(fs::read(root.join("README.md")).unwrap(), b"public-edit\n");

        // Clean control: detaching `checkout -m` with no conflicts falls through to the
        // normal detached-`HEAD` hint naming `switch -c` and `switch -`.
        s.private(&root).git(["reset", "-q", "--hard"]).succeeds();
        s.private(&root).git(["switch", "-q", "main"]).succeeds();
        s.private(&root)
            .git(["reset", "-q", "--hard", "start"])
            .succeeds();
        let clean = hinted(
            s,
            &root,
            &["checkout", "-m", "side^0"],
            &[
                b"'git dupe switch -c <new-branch-name>'",
                b"'git dupe switch -'",
            ],
        );
        assert_eq!(clean.end, End::Code(0), "{clean:?}");

        // Failed post-run state query emits no hint and keeps Git's exit 0. Use `$GIT_DIR`
        // rather than interpolating an absolute path into single quotes so paths holding
        // apostrophes stay valid shell syntax.
        s.private(&root).git(["switch", "-q", "main"]).succeeds();
        edited(s, &root);
        let head = root.join(".git/dupe/HEAD");
        write_executable(
            s,
            &root.join(".git/dupe/hooks/post-checkout"),
            b"#!/bin/sh\nprintf 'broken\\n' > \"$GIT_DIR/HEAD\"\n",
        );
        let gits = s
            .private(&root)
            .git(["-c", "help.autocorrect=0", "checkout", "-m", "side^0"])
            .run();
        fs::write(&head, b"ref: refs/heads/main\n").unwrap();
        edited(s, &root);
        let ours = s
            .git(["dupe", "checkout", "-m", "side^0"])
            .from(&root)
            .run();
        assert_eq!(gits.end, End::Code(0), "{gits:?}");
        assert_eq!(ours.end, gits.end, "{ours:?}");
        assert_eq!(ours.stdout, gits.stdout, "{ours:?}");
        let trailing = ours
            .stderr
            .strip_prefix(gits.stderr.as_slice())
            .unwrap_or_else(|| panic!("not Git's output first: {ours:?}"));
        assert!(!holds(trailing, b"hint: "), "{ours:?}");
    });
}

#[test]
fn paused_autostash_merge_hint_leads_with_quit_and_preserves_staged_version() {
    under_each_release(|s| {
        let root = fixture(s);
        for (mode, has_abort) in [("--no-commit", true), ("--squash", false)] {
            s.private(&root)
                .git(["reset", "-q", "--hard", "start"])
                .succeeds();
            s.private(&root).git(["stash", "clear"]).succeeds();
            write(&root, "other.txt", b"staged-B\n");
            private_add(s, &root, "other.txt");
            write(&root, "other.txt", b"working-C\n");

            let expected: &[&[u8]] = if has_abort {
                &MERGE_AUTOSTASH_PENDING
            } else {
                &SQUASH_AUTOSTASH_PENDING
            };
            let paused = hinted(s, &root, &["merge", mode, "--autostash", "side"], expected);
            assert_eq!(paused.end, End::Code(0), "{mode}: {paused:?}");
            let stderr = String::from_utf8_lossy(&paused.stderr);
            let hint = stderr.lines().last().unwrap();
            let quit = hint.find("'git dupe merge --quit'").unwrap();
            let qualified = hint.find("when none needs keeping").unwrap();
            let commit = hint.find("'git dupe commit'").unwrap();
            assert!(quit < qualified && qualified < commit, "{mode}: {hint}");
            if has_abort {
                assert!(hint.contains("clearing MERGE_HEAD"), "{hint}");
                assert!(qualified < hint.find("'git dupe merge --abort'").unwrap());
            } else {
                assert!(!hint.contains("merge --abort"), "{mode}: {hint}");
            }

            // Following the printed `'git dupe merge --quit'` ends the merge (clearing
            // `MERGE_HEAD` when present) and preserves `^2` in `stash list`.
            dupe_succeeds(s, &root, &["merge", "--quit"]);
            if has_abort {
                let merge_head = s
                    .private(&root)
                    .git(["rev-parse", "-q", "--verify", "MERGE_HEAD"])
                    .run();
                assert_eq!(merge_head.end, End::Code(1), "MERGE_HEAD cleared");
            }
            assert_eq!(stashed(s, &root), 1, "{mode}");
            let saved_staged = s
                .private(&root)
                .git(["show", "stash@{0}^2:other.txt"])
                .succeeds();
            assert_eq!(saved_staged.stdout, b"staged-B\n", "{mode}");
            dupe_succeeds(s, &root, &["reset", "-q", "--hard"]);
            dupe_succeeds(s, &root, &["stash", "pop", "--index", "-q"]);
            let restored_staged = s.private(&root).git(["show", ":other.txt"]).succeeds();
            assert_eq!(restored_staged.stdout, b"staged-B\n", "{mode}");
            assert_eq!(fs::read(root.join("other.txt")).unwrap(), b"working-C\n");
            assert_eq!(stashed(s, &root), 0, "{mode}");
        }
    });
}

#[test]
fn autostash_conflict_hint_remedy_preserves_staged_version_and_handles_index_conflict() {
    under_each_release(|s| {
        let root = fixture(s);
        // Set up staged `staged-B` + working `working-C` on `notes.txt`, pause a merge
        // that takes `side`, then complete with `commit` so the autostash conflicts.
        s.private(&root)
            .git(["reset", "-q", "--hard", "start"])
            .succeeds();
        write(&root, "notes.txt", b"staged-B\n");
        private_add(s, &root, "notes.txt");
        write(&root, "notes.txt", b"working-C\n");
        dupe_succeeds(
            s,
            &root,
            &["merge", "--no-commit", "--autostash", "-Xtheirs", "side"],
        );
        let completed = hinted(s, &root, &["commit", "-m", "merged"], &AUTOSTASH);
        assert_eq!(completed.end, End::Code(0), "{completed:?}");
        assert!(!holds(&completed.stderr, b"'git dupe stash pop'"));
        assert_eq!(stashed(s, &root), 1);

        // On post-merge `HEAD`, restoring the index conflicts before applying any change:
        // `stash pop --index` keeps the entry untouched; with `stash.index=true`, `stash
        // apply --no-index` overrides `stash.index`, runs the working merge, and keeps it.
        dupe_succeeds(s, &root, &["reset", "-q", "--hard"]);
        let idx_conflict = s.git(["dupe", "stash", "pop", "--index"]).from(&root).run();
        assert_ne!(idx_conflict.end, End::Code(0), "{idx_conflict:?}");
        assert!(!unmerged(s, &root));
        assert_eq!(stashed(s, &root), 1);
        s.private(&root)
            .git(["config", "stash.index", "true"])
            .succeeds();
        let apply_no_idx = s
            .git(["dupe", "stash", "apply", "--no-index"])
            .from(&root)
            .run();
        assert_ne!(apply_no_idx.end, End::Code(0), "{apply_no_idx:?}");
        assert!(unmerged(s, &root));
        assert_eq!(stashed(s, &root), 1);
        let kept = s
            .private(&root)
            .git(["show", "stash@{0}^2:notes.txt"])
            .succeeds();
        assert_eq!(kept.stdout, b"staged-B\n");

        // On the pre-merge base, `stash pop --index` restores both staged and working edits.
        dupe_succeeds(s, &root, &["reset", "-q", "--hard", "start"]);
        dupe_succeeds(s, &root, &["stash", "pop", "--index", "-q"]);
        let index = s.private(&root).git(["show", ":notes.txt"]).succeeds();
        assert_eq!(index.stdout, b"staged-B\n");
        assert_eq!(fs::read(root.join("notes.txt")).unwrap(), b"working-C\n");
        assert_eq!(stashed(s, &root), 0);

        // With `stash.index=true` and no distinct staged version, an index-context conflict
        // fails `pop --index` while `apply --no-index` merges keeping the entry and `pop
        // --no-index` merges and drops it.
        write(&root, "notes.txt", b"1\n2\n3\n4\n5\n");
        private_add(s, &root, "notes.txt");
        private_commit(s, &root);
        write(&root, "notes.txt", b"1-stash\n2\n3\n4\n5\n");
        private_add(s, &root, "notes.txt");
        s.private(&root).git(["stash", "push", "-q"]).succeeds();
        write(&root, "notes.txt", b"1\n2\n3-head\n4\n5\n");
        private_add(s, &root, "notes.txt");
        private_commit(s, &root);
        let idx_fail = s.git(["dupe", "stash", "pop", "--index"]).from(&root).run();
        assert_ne!(idx_fail.end, End::Code(0));
        assert_eq!(stashed(s, &root), 1);
        dupe_succeeds(s, &root, &["stash", "apply", "--no-index", "-q"]);
        let merged = b"1-stash\n2\n3-head\n4\n5\n";
        assert_eq!(fs::read(root.join("notes.txt")).unwrap(), merged);
        assert_eq!(stashed(s, &root), 1);
        dupe_succeeds(s, &root, &["reset", "-q", "--hard"]);
        dupe_succeeds(s, &root, &["stash", "pop", "--no-index", "-q"]);
        assert_eq!(fs::read(root.join("notes.txt")).unwrap(), merged);
        assert_eq!(stashed(s, &root), 0);
    });
}

#[test]
fn partial_pop_index_conflict_unblocks_no_index_after_clearing() {
    under_each_release(|s| {
        let root = fixture(s);
        // Stage an unrelated file (`other.txt`) and leave a conflicting working edit on
        // `notes.txt`: `pop --index` leaves unmerged entries, so immediate `apply
        // --no-index` refuses until the partial application is cleared.
        s.private(&root)
            .git(["reset", "-q", "--hard", "start"])
            .succeeds();
        write(&root, "other.txt", b"staged-other\n");
        private_add(s, &root, "other.txt");
        write(&root, "notes.txt", b"working-conflict\n");
        let merged = hinted(
            s,
            &root,
            &["merge", "--autostash", "--no-edit", "side"],
            &AUTOSTASH,
        );
        assert_eq!(merged.end, End::Code(0), "{merged:?}");
        assert!(holds(&merged.stderr, b"clearing any partial application"));
        assert!(holds(
            &merged.stderr,
            b"'stash@{0}^2' is recovered or unneeded"
        ));

        dupe_succeeds(s, &root, &["reset", "-q", "--hard"]);
        let partial = s.git(["dupe", "stash", "pop", "--index"]).from(&root).run();
        assert_ne!(partial.end, End::Code(0));
        assert!(unmerged(s, &root));
        assert_eq!(stashed(s, &root), 1);
        write(&root, "other.txt", b"untouched\n");
        let blocked = s
            .git(["dupe", "stash", "apply", "--no-index"])
            .from(&root)
            .run();
        assert_ne!(blocked.end, End::Code(0), "{blocked:?}");
        assert_eq!(fs::read(root.join("other.txt")).unwrap(), b"untouched\n");
        dupe_succeeds(s, &root, &["reset", "-q", "--hard"]);
        assert_eq!(fs::read(root.join("other.txt")).unwrap(), b"main\n");
        let cleared = s
            .git(["dupe", "stash", "apply", "--no-index"])
            .from(&root)
            .run();
        assert_ne!(cleared.end, End::Code(0));
        assert!(unmerged(s, &root));
        assert_eq!(fs::read(root.join("other.txt")).unwrap(), b"staged-other\n");
        assert_eq!(stashed(s, &root), 1);
        let kept = s
            .private(&root)
            .git(["show", "stash@{0}^2:other.txt"])
            .succeeds();
        assert_eq!(kept.stdout, b"staged-other\n");
    });
}
