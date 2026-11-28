//! The hints after a `pull` that Git refuses for where `HEAD` stands or for how it was told
//! to meet divergent branches (`Holds/G18`, G25): on a detached `HEAD`, given no repository
//! or a repository word and no refspec, the pull of a remote's branch; and after a pull told
//! to fast-forward only, by `--ff-only` or `pull.ff=only`, that exited 128, the merge and the
//! rebase of what it fetched. Git's own run and output unchanged, then one `hint:`; none
//! after a help request or `git dupe git` (G19, G20, F9); neither adds a run (G22). The
//! detached hint follows exit 1 alone, with which Git's advice for it comes: a pull given a
//! path on a detached `HEAD` has the remote's `HEAD` to merge, and where it cannot, Git
//! exits 128 with the divergent-branches or fast-forward-only advice, whose hint follows.
//! A rebase a pull began that stops with nothing unmerged, at an `edit` or a `break`, a
//! reword whose editor failed, or a todo list Git cannot read, draws the line of a stopped
//! rebase, because Git's advice there names plain `git commit --amend`, where its advice at
//! a conflict names only commands that fail in the project's repository (`Holds/G19`).
//! A merge-mode pull stopped at its merge's conflicts, and a pull Git refused because that
//! merge stands, draw the line of a private merge in progress instead of any other, after
//! one question, `MERGE_HEAD`, that every pull that did not exit 0 puts unless a rebase
//! stands stopped. The hints `transfer_advice` pins, and the autostash's
//! (`autostash_hint`), stay as they are.

use std::fs;

use crate::harness::{
    End, MERGE_HEAD, MERGE_IN_PROGRESS_HINT as MERGE, STOPPED_REBASE_HINT as STOPPED_REBASE,
    Scenario, Transfer, commit_here, committing, diverged, dupe_succeeds, gits_then_one_hint,
    hinted, holds, private_add, private_commit, remote_moves_on, sequence_editor,
    succeeded_without_a_hint, text, transfer_asked_after, under_each_release, unhinted,
    without_maintenance, write,
};

const DETACHED: &[u8] = b"'git dupe pull <remote> <branch>'";
const FAST_FORWARD_ONLY: [&[u8]; 2] = [
    b"'git dupe merge --no-ff FETCH_HEAD'",
    b"'git dupe rebase FETCH_HEAD'",
];
const UNRECONCILED: &[u8] = b"'git dupe config pull.rebase";
const NOT_TRACKING: &[u8] = b"'git dupe branch --set-upstream-to=<remote>/<branch>'";

/// Whether the private `HEAD` of the workspace `t` holds the commit its private remote's
/// `main` names.
fn holds_the_remotes_main(s: &Scenario, t: &Transfer) -> bool {
    let named = s
        .git(["rev-parse", "main"])
        .from(&t.private_remote)
        .succeeds();
    let commit = String::from_utf8(named.stdout).unwrap();
    let asked = s
        .private(&t.root)
        .git(["merge-base", "--is-ancestor", commit.trim_end(), "HEAD"])
        .run();
    asked.end == End::Code(0)
}

/// The private `notes/a.md` of the workspace at `t` reads `side` on a new branch `side` and
/// `main` on `main`, which is checked out, and `git dupe merge side` stops on the conflict,
/// leaving unmerged entries in the index.
fn conflicted(s: &Scenario, t: &Transfer) {
    let root = &t.root;
    for (switch, content) in [
        (&["switch", "-q", "-c", "side"][..], "side\n"),
        (&["switch", "-q", "main"], "main\n"),
    ] {
        dupe_succeeds(s, root, switch);
        write(root, "notes/a.md", content.as_bytes());
        private_add(s, root, "notes/a.md");
        private_commit(s, root);
    }
    let merged = s
        .git(["dupe", "merge", "--no-edit", "side"])
        .from(root)
        .run();
    assert_eq!(merged.end, End::Code(1), "{merged:?}");
}

#[test]
fn a_pull_on_a_detached_head_names_the_pull_of_a_remotes_branch() {
    under_each_release(|s| {
        without_maintenance(s);
        let t = s.pushed_workspace("workspace");
        let root = &t.root;
        committing(s, root);
        let backup = s.dir().join("backup.git");
        s.bare_repository(&backup);
        dupe_succeeds(s, root, &["remote", "add", "backup", text(&backup)]);
        remote_moves_on(s, &t, "there");
        dupe_succeeds(s, root, &["checkout", "-q", "--detach"]);
        dupe_succeeds(s, root, &["config", "alias.pl", "pull"]);
        // Given no repository, or any repository word and no refspec: no branch key names an
        // upstream, and Git fails, exit 1.
        for words in [
            &["pull"][..],
            &["pull", "origin"],
            &["pull", "backup"],
            &["pull", "-v", "origin"],
            &["pl"],
        ] {
            let ours = hinted(s, root, words, &[DETACHED]);
            assert_eq!(ours.end, End::Code(1), "{words:?}: {ours:?}");
            assert!(!holds(&ours.stderr, NOT_TRACKING), "{ours:?}");
        }
        // Neither adds a run but the question of a merge in progress, which follows every
        // pull that did not exit 0, and the one given no repository reads `HEAD`.
        transfer_asked_after(s, root, &["pull"], End::Code(1), true, &[MERGE_HEAD]);
        let origin = &["pull", "origin"];
        transfer_asked_after(s, root, origin, End::Code(1), true, &[MERGE_HEAD]);
        // A help request: Git's output alone.
        for words in [
            &["pull", "-h"][..],
            &["pull", "-v", "--help"],
            &["pull", "origin", "--help"],
        ] {
            unhinted(s, root, words);
        }
        // Given a refspec, a pull that fails for a branch the remote lacks: no hint.
        let missing = unhinted(s, root, &["pull", "origin", "nosuch"]);
        assert_eq!(missing.end, End::Code(1), "{missing:?}");
        // Given a refspec, Git pulls that branch: no hint; the command the hint names brings
        // the remote's commit to the detached `HEAD`.
        assert!(!holds_the_remotes_main(s, &t));
        let ours = unhinted(s, root, &["pull", "origin", "main"]);
        succeeded_without_a_hint(&ours);
        assert!(holds_the_remotes_main(s, &t));
        let unmerged: &[&str] = &["ls-files", "-u", "-z"];
        transfer_asked_after(
            s,
            root,
            &["pull", "origin", "main"],
            End::Code(0),
            false,
            &[unmerged],
        );
        // Given a path, Git merges the remote's `HEAD`: where the two have diverged and
        // nothing chooses how to reconcile them, the hint Git's advice there calls for.
        s.git(["symbolic-ref", "HEAD", "refs/heads/main"])
            .from(&t.private_remote)
            .succeeds();
        commit_here(s, root, "detached");
        remote_moves_on(s, &t, "again");
        let path = text(&t.private_remote);
        let ours = hinted(s, root, &["pull", path], &[UNRECONCILED]);
        assert_eq!(ours.end, End::Code(128), "{ours:?}");
        assert!(!holds(&ours.stderr, DETACHED), "{ours:?}");
        // Told to fast-forward only, it refuses, exit 128: the hint for that, where the
        // detached one follows exit 1 alone.
        let ours = hinted(s, root, &["pull", "--ff-only", path], &FAST_FORWARD_ONLY);
        assert_eq!(ours.end, End::Code(128), "{ours:?}");
        assert!(!holds(&ours.stderr, DETACHED), "{ours:?}");
    });
}

#[test]
fn a_pull_told_to_fast_forward_only_that_cannot_names_the_merge_and_rebase_of_what_it_fetched() {
    under_each_release(|s| {
        without_maintenance(s);
        let t = s.pushed_workspace("workspace");
        let root = &t.root;
        committing(s, root);
        diverged(s, &t, "first");
        dupe_succeeds(s, root, &["config", "alias.pff", "pull --ff-only"]);
        // `--ff-only` typed, whatever else is: Git refuses, exit 128.
        for words in [
            &["pull", "--ff-only"][..],
            &["pull", "--ff-only", "origin"],
            &["pull", "--ff-only", "origin", "main"],
            &["pull", "-v", "--rebase", "--ff-only"],
            &["pff"],
        ] {
            let ours = hinted(s, root, words, &FAST_FORWARD_ONLY);
            assert_eq!(ours.end, End::Code(128), "{words:?}: {ours:?}");
            assert!(!holds(&ours.stderr, UNRECONCILED), "{ours:?}");
        }
        let unmerged: &[&str] = &["ls-files", "-u", "-z"];
        let ff_only = &["pull", "--ff-only"];
        transfer_asked_after(
            s,
            root,
            ff_only,
            End::Code(128),
            true,
            &[MERGE_HEAD, unmerged],
        );
        transfer_asked_after(
            s,
            root,
            &["pull", "--ff-only", "origin", "main"],
            End::Code(128),
            false,
            &[MERGE_HEAD, unmerged],
        );
        for words in [
            &["pull", "--ff-only", "-h"][..],
            &["pull", "--ff-only", "--help"],
        ] {
            unhinted(s, root, words);
        }

        // `pull.ff` set to `only`, where no word of the six overrides it.
        dupe_succeeds(s, root, &["config", "pull.ff", "only"]);
        for words in [&["pull"][..], &["pull", "origin", "main"]] {
            let ours = hinted(s, root, words, &FAST_FORWARD_ONLY);
            assert_eq!(ours.end, End::Code(128), "{words:?}: {ours:?}");
        }
        // A word of the six overrides it: with an unstaged change, Git refuses to rebase
        // before it fetches, exit 128, and neither hint follows.
        write(root, "notes/a.md", b"unstaged\n");
        for words in [&["pull", "--rebase"][..], &["pull", "-r"]] {
            assert_eq!(unhinted(s, root, words).end, End::Code(128), "{words:?}");
        }
        write(root, "notes/a.md", b"private\n");
        // Git compares the value exactly, and refuses this one, exit 128.
        dupe_succeeds(s, root, &["config", "pull.ff", "Only"]);
        assert_eq!(unhinted(s, root, &["pull"]).end, End::Code(128));
        dupe_succeeds(s, root, &["config", "--unset", "pull.ff"]);
        // Set by a `-c` before `dupe`.
        let gits = s
            .private(root)
            .git(["-c", "pull.ff=only", "-c", "help.autocorrect=0", "pull"])
            .run();
        let ours = s
            .git(["-c", "pull.ff=only", "dupe", "pull"])
            .from(root)
            .run();
        gits_then_one_hint(&ours, &gits, &FAST_FORWARD_ONLY);
        assert_eq!(ours.end, End::Code(128), "{ours:?}");

        // Each command the hint names does what it says: the merge of what the pull fetched,
        // then, diverged again, the rebase onto it.
        let merged = s
            .git(["dupe", "merge", "--no-ff", "--no-edit", "FETCH_HEAD"])
            .from(root)
            .run();
        succeeded_without_a_hint(&merged);
        assert!(holds_the_remotes_main(s, &t));
        s.private(root)
            .git(["rev-parse", "-q", "--verify", "HEAD^2"])
            .succeeds();
        diverged(s, &t, "second");
        assert!(!holds_the_remotes_main(s, &t));
        hinted(s, root, &["pull", "--ff-only"], &FAST_FORWARD_ONLY);
        let rebased = s.git(["dupe", "rebase", "FETCH_HEAD"]).from(root).run();
        succeeded_without_a_hint(&rebased);
        assert!(holds_the_remotes_main(s, &t));
        let pulled = s.git(["dupe", "pull", "--ff-only"]).from(root).run();
        succeeded_without_a_hint(&pulled);

        // Under `--append` an earlier fetch's entries stand first in `FETCH_HEAD`, where the
        // rebase would take them: the line makes no claim given it.
        let backup = s.dir().join("backup.git");
        s.bare_repository(&backup);
        dupe_succeeds(s, root, &["remote", "add", "backup", text(&backup)]);
        dupe_succeeds(s, root, &["push", "-q", "backup", "main"]);
        diverged(s, &t, "third");
        dupe_succeeds(s, root, &["fetch", "-q", "backup"]);
        let appended = [
            FAST_FORWARD_ONLY[0],
            FAST_FORWARD_ONLY[1],
            b"given neither --append nor -a",
            b"from one remote alone, not from all or a group",
        ];
        let ours = hinted(s, root, &["pull", "--ff-only", "--append"], &appended);
        assert_eq!(ours.end, End::Code(128), "{ours:?}");
    });
}

#[test]
fn the_fast_forward_only_hint_follows_a_128_that_got_no_other_hint() {
    under_each_release(|s| {
        without_maintenance(s);
        let t = s.pushed_workspace("workspace");
        let root = &t.root;
        committing(s, root);
        // On a branch with no upstream, Git fails, exit 1: the upstream's hint alone.
        dupe_succeeds(s, root, &["switch", "-q", "-c", "topic"]);
        let ours = hinted(s, root, &["pull", "--ff-only"], &[NOT_TRACKING]);
        assert_eq!(ours.end, End::Code(1), "{ours:?}");
        assert!(!holds(&ours.stderr, FAST_FORWARD_ONLY[0]), "{ours:?}");
        dupe_succeeds(s, root, &["switch", "-q", "main"]);
        // A pull whose fetch fails exits 1: no hint.
        let aside = s.dir().join("aside.git");
        fs::rename(&t.private_remote, &aside).unwrap();
        assert_eq!(unhinted(s, root, &["pull", "--ff-only"]).end, End::Code(1));
        fs::rename(&aside, &t.private_remote).unwrap();
        // Over unmerged entries Git refuses before it fetches, exit 128: a merge stands in
        // progress, and its line follows instead of the fast-forward-only one.
        conflicted(s, &t);
        let ours = hinted(s, root, &["pull", "--ff-only"], &MERGE);
        assert_eq!(ours.end, End::Code(128), "{ours:?}");
        assert!(!holds(&ours.stderr, FAST_FORWARD_ONLY[0]), "{ours:?}");
        // On a detached `HEAD` there, given no repository, Git refuses with 128: the merge's
        // line again, neither the divergent-branches nor the detached one, with a way
        // chosen or not.
        dupe_succeeds(s, root, &["merge", "--abort"]);
        dupe_succeeds(s, root, &["checkout", "-q", "--detach"]);
        let merged = s
            .git(["dupe", "merge", "--no-edit", "side"])
            .from(root)
            .run();
        assert_eq!(merged.end, End::Code(1), "{merged:?}");
        let ours = hinted(s, root, &["pull"], &MERGE);
        assert_eq!(ours.end, End::Code(128), "{ours:?}");
        assert!(!holds(&ours.stderr, UNRECONCILED), "{ours:?}");
        assert!(!holds(&ours.stderr, DETACHED), "{ours:?}");
        dupe_succeeds(s, root, &["config", "pull.rebase", "false"]);
        let ours = hinted(s, root, &["pull"], &MERGE);
        assert_eq!(ours.end, End::Code(128), "{ours:?}");
    });
}

/// A conflict too, because the plain commands Git's advice names act in the project's
/// repository where a rebase stands paused there (`Holds/G18`): with one paused, its
/// conflict resolved and staged, the private hint is what stands between the developer and
/// a public `--abort` that throws that resolution away.
#[test]
fn a_pull_stopped_at_its_rebases_conflict_names_the_private_rebase_beside_a_public_one() {
    under_each_release(|s| {
        without_maintenance(s);
        let t = s.pushed_workspace("workspace");
        let root = &t.root;
        committing(s, root);

        // The project's own rebase, paused at a conflict resolved and staged.
        s.git(["switch", "-q", "-c", "public-side"])
            .from(root)
            .succeeds();
        write(root, "README.md", b"side\n");
        s.git(["add", "README.md"]).from(root).succeeds();
        s.commit_public(root);
        s.git(["switch", "-q", "main"]).from(root).succeeds();
        write(root, "README.md", b"main\n");
        s.git(["add", "README.md"]).from(root).succeeds();
        s.commit_public(root);
        let paused = s.git(["rebase", "public-side"]).from(root).run();
        assert_eq!(paused.end, End::Code(1), "{paused:?}");
        write(root, "README.md", b"resolved\n");
        s.git(["add", "README.md"]).from(root).succeeds();
        let public_rebase = root.join(".git/rebase-merge");
        assert!(public_rebase.is_dir());
        let public_index = fs::read(root.join(".git/index")).unwrap();

        // The private pull, stopped at a conflict of its own.
        remote_moves_on(s, &t, "shared");
        write(root, "notes/shared.md", b"here\n");
        dupe_succeeds(s, root, &["add", "notes/shared.md"]);
        dupe_succeeds(s, root, &["commit", "-m", "shared here"]);
        let ours = hinted(s, root, &["pull", "--rebase"], &STOPPED_REBASE);
        assert_eq!(ours.end, End::Code(1), "{ours:?}");
        assert!(public_rebase.is_dir());
        assert_eq!(fs::read(root.join(".git/index")).unwrap(), public_index);
        dupe_succeeds(s, root, &["rebase", "--abort"]);
        // The stop decides: nothing is asked of the index (G22).
        transfer_asked_after(s, root, &["pull", "--rebase"], End::Code(1), true, &[]);
    });
}

#[test]
fn a_pull_whose_rebase_stops_with_nothing_unmerged_names_the_private_rebase() {
    under_each_release(|s| {
        without_maintenance(s);
        let t = s.pushed_workspace("workspace");
        let root = &t.root;
        committing(s, root);
        diverged(s, &t, "notes");
        let abort = || dupe_succeeds(s, root, &["rebase", "--abort"]);

        // An `edit` and a `break` exit 0, through the words and through an alias.
        sequence_editor(s, root, "edit", "sed '1s/^pick /edit /'");
        dupe_succeeds(
            s,
            root,
            &["config", "alias.rebasing", "pull --rebase=interactive"],
        );
        for words in [&["pull", "--rebase=interactive"][..], &["rebasing"]] {
            let edit = hinted(s, root, words, &STOPPED_REBASE);
            assert_eq!(edit.end, End::Code(0), "{edit:?}");
            abort();
        }
        // The stop is read by `lstat`: an `edit` adds no Git run (G22).
        let words = &["pull", "--rebase=interactive"];
        transfer_asked_after(s, root, words, End::Code(0), true, &[]);
        abort();
        sequence_editor(
            s,
            root,
            "break",
            "awk '{ print } NR == 1 { print \"break\" }'",
        );
        let stopped = hinted(s, root, words, &STOPPED_REBASE);
        assert_eq!(stopped.end, End::Code(0), "{stopped:?}");
        abort();

        // A reword whose editor failed, and a todo list Git cannot read, exit 1, as a
        // conflict does, and the stop alone decides: nothing is asked of the index (G22).
        sequence_editor(s, root, "reword", "sed '1s/^pick /reword /'");
        dupe_succeeds(s, root, &["config", "core.editor", "false"]);
        let reword = hinted(s, root, words, &STOPPED_REBASE);
        assert_eq!(reword.end, End::Code(1), "{reword:?}");
        abort();
        transfer_asked_after(s, root, words, End::Code(1), true, &[]);
        abort();
        dupe_succeeds(s, root, &["config", "core.editor", "true"]);
        sequence_editor(s, root, "unreadable", "sed '1s/^pick /pickk /'");
        let unreadable = hinted(s, root, words, &STOPPED_REBASE);
        assert_eq!(unreadable.end, End::Code(1), "{unreadable:?}");
        abort();

        // A help request: Git's output alone.
        unhinted(s, root, &["pull", "--rebase=interactive", "-h"]);
    });
}

#[test]
fn a_pull_stopped_at_its_merges_conflict_names_the_private_merge() {
    under_each_release(|s| {
        without_maintenance(s);
        let t = s.pushed_workspace("workspace");
        let root = &t.root;
        committing(s, root);
        remote_moves_on(s, &t, "shared");
        write(root, "notes/shared.md", b"here\n");
        dupe_succeeds(s, root, &["add", "notes/shared.md"]);
        dupe_succeeds(s, root, &["commit", "-m", "shared here"]);
        let merging = ["pull", "--no-rebase", "--no-edit"];
        let stopped = hinted(s, root, &merging, &MERGE);
        assert_eq!(stopped.end, End::Code(1), "{stopped:?}");
        // Refused while the merge stands: its line, not the divergent-branches one.
        for words in [&["pull"][..], &["pull", "--no-rebase"], &["pull", "origin"]] {
            let refused = hinted(s, root, words, &MERGE);
            assert_eq!(refused.end, End::Code(128), "{words:?}: {refused:?}");
            assert!(!holds(&refused.stderr, UNRECONCILED), "{refused:?}");
        }
        transfer_asked_after(s, root, &["pull"], End::Code(128), true, &[MERGE_HEAD]);
        unhinted(s, root, &["pull", "-h"]);
        // The commands the line names conclude it.
        write(root, "notes/shared.md", b"both\n");
        dupe_succeeds(s, root, &["add", "notes/shared.md"]);
        dupe_succeeds(s, root, &["config", "core.editor", "true"]);
        dupe_succeeds(s, root, &["merge", "--continue"]);
        assert!(holds_the_remotes_main(s, &t));
        let asked = s.private(root).git(MERGE_HEAD).run();
        assert_eq!(asked.end, End::Code(1), "{asked:?}");
    });
}

#[test]
fn a_pull_during_a_stopped_rebase_or_unmerged_index_follows_strict_precedence() {
    under_each_release(|s| {
        without_maintenance(s);
        let t = s.pushed_workspace("workspace");
        let root = &t.root;
        committing(s, root);
        remote_moves_on(s, &t, "shared");
        write(root, "notes/shared.md", b"here\n");
        dupe_succeeds(s, root, &["add", "notes/shared.md"]);
        dupe_succeeds(s, root, &["commit", "-m", "shared here"]);

        // Start a stopped private rebase with a conflict.
        let stopped = hinted(s, root, &["pull", "--rebase"], &STOPPED_REBASE);
        assert_eq!(stopped.end, End::Code(1), "{stopped:?}");

        // Repeating `pull` in any mode while the rebase stands stopped exits 128 with
        // `STOPPED_REBASE`, never `pull.rebase`, `FETCH_HEAD`, or the generic unmerged hint.
        for words in [
            &["pull"][..],
            &["pull", "--ff-only"],
            &["pull", "--rebase"],
            &["pull", "--no-rebase"],
        ] {
            let ours = hinted(s, root, words, &STOPPED_REBASE);
            assert_eq!(ours.end, End::Code(128), "{words:?}: {ours:?}");
            assert!(!holds(&ours.stderr, UNRECONCILED), "{words:?}: {ours:?}");
            assert!(
                !holds(&ours.stderr, FAST_FORWARD_ONLY[0]),
                "{words:?}: {ours:?}"
            );
            assert!(
                !holds(&ours.stderr, b"'git dupe rm <path>'"),
                "{words:?}: {ours:?}"
            );
        }
        // `RebaseStopped` is pure `lstat`: zero extra Git runs after `pull`.
        transfer_asked_after(s, root, &["pull"], End::Code(128), true, &[]);
        dupe_succeeds(s, root, &["rebase", "--abort"]);

        // Now create unmerged entries without `MERGE_HEAD` or a stopped rebase via a
        // conflicting `stash pop`.
        write(root, "notes/shared.md", b"stashed\n");
        dupe_succeeds(s, root, &["stash", "push"]);
        write(root, "notes/shared.md", b"committed\n");
        dupe_succeeds(s, root, &["add", "notes/shared.md"]);
        dupe_succeeds(s, root, &["commit", "-m", "before pop"]);
        let popped = s.git(["dupe", "stash", "pop"]).from(root).run();
        assert_eq!(popped.end, End::Code(1), "{popped:?}");
        assert_eq!(s.private(root).git(MERGE_HEAD).run().end, End::Code(1));

        let unmerged_hint: [&[u8]; 3] = [
            b"'git dupe add <path>'",
            b"'git dupe rm <path>'",
            b"plain 'git add' and 'git rm' act on the project's repository",
        ];
        for words in [&["pull"][..], &["pull", "--ff-only"]] {
            let ours = hinted(s, root, words, &unmerged_hint);
            assert_eq!(ours.end, End::Code(128), "{words:?}: {ours:?}");
            assert!(!holds(&ours.stderr, UNRECONCILED), "{words:?}: {ours:?}");
            assert!(
                !holds(&ours.stderr, FAST_FORWARD_ONLY[0]),
                "{words:?}: {ours:?}"
            );
        }
        let unmerged_cmd: &[&str] = &["ls-files", "-u", "-z"];
        transfer_asked_after(
            s,
            root,
            &["pull"],
            End::Code(128),
            true,
            &[MERGE_HEAD, unmerged_cmd],
        );
    });
}
