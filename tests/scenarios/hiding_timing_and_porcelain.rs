//! Hiding-timing behavior for `.gitdupe` hand-edits and pre-hidden paths under `.gitignore`
//! `!` rules, `status --porcelain` collapsed ignored directories vs `-uall` and staged
//! deletions, and unmatched `unhide` whole-file `.gitdupe` staging alongside retry
//! completion (F5, G6, G7, G11, G12, G24, G25, F10).

use std::fs;

use crate::harness::{
    End, committing, dupe_succeeds, holds, private_commit, privately_tracked, publicly_tracked,
    region_rules, staged_gitdupe, under_each_release, without_maintenance, write,
};

#[test]
fn hand_edited_gitdupe_waits_for_a_settling_command_and_not_help() {
    under_each_release(|s| {
        without_maintenance(s);

        // Exposed path: hand-editing `.gitdupe` and running `git dupe help` leaves
        // `.git/info/exclude` unchanged, so public `git add -A` stages `local/plan`, and
        // a subsequent `git dupe status` prints no exposure warning for that child.
        let exposed = s.dir().join("hand-edit-exposed");
        s.attached_project(&exposed);
        dupe_succeeds(s, &exposed, &["hide", "notes"]);
        private_commit(s, &exposed);

        let mut list = fs::read(exposed.join(".gitdupe")).unwrap();
        list.extend_from_slice(b"local\n");
        write(&exposed, ".gitdupe", &list);
        write(&exposed, "local/plan", b"draft plan\n");

        dupe_succeeds(s, &exposed, &["help"]);
        assert!(
            !region_rules(&exposed).iter().any(|r| r == b"/local"),
            "git dupe help must not run settle"
        );
        let preview = s.git(["add", "-A", "-n"]).from(&exposed).succeeds();
        assert!(
            holds(&preview.stdout, b"local/plan"),
            "public dry-run should still select local/plan before settle: {preview:?}"
        );
        s.git(["add", "-A"]).from(&exposed).succeeds();
        assert!(
            publicly_tracked(s, &exposed)
                .iter()
                .any(|p| p == b"local/plan")
        );
        let later = dupe_succeeds(s, &exposed, &["status", "--short", "-uall"]);
        assert!(
            later.lines("warning").is_empty(),
            "later status prints no warning for publicly tracked child under listed dir: {later:?}"
        );

        // Guided path: running `git dupe status` before public staging updates
        // `.git/info/exclude` so public `git add -A -n` omits `local/plan`.
        let safe = s.dir().join("hand-edit-safe");
        s.attached_project(&safe);
        dupe_succeeds(s, &safe, &["hide", "notes"]);
        private_commit(s, &safe);

        let mut list = fs::read(safe.join(".gitdupe")).unwrap();
        list.extend_from_slice(b"local\n");
        write(&safe, ".gitdupe", &list);
        write(&safe, "local/plan", b"draft plan\n");

        let settled = dupe_succeeds(s, &safe, &["status"]);
        assert!(settled.lines("warning").is_empty(), "{settled:?}");
        assert!(region_rules(&safe).iter().any(|r| r == b"/local"));
        let preview = s.git(["add", "-A", "-n"]).from(&safe).succeeds();
        assert!(
            !holds(&preview.stdout, b"local/plan"),
            "public dry-run should ignore local/plan after settle: {preview:?}"
        );
        assert!(
            s.git(["status", "--porcelain"])
                .from(&safe)
                .succeeds()
                .stdout
                .is_empty()
        );
    });
}

#[test]
fn pre_hidden_absent_path_and_move_under_gitignore_bang_rules_warn_once_present() {
    under_each_release(|s| {
        without_maintenance(s);

        // Case 1: `*` + `!*/` + `!*.md`. Pre-hiding absent `notes/` succeeds with no
        // exposure warning and prints the qualified absent-path hint. Once `notes/new.md`
        // exists, `git dupe status` diagnoses `.gitignore:2`, while public `git add -A -n`
        // still selects `notes/new.md` until the rule is resolved.
        let created = s.dir().join("pre-hide-created");
        s.attached_project(&created);
        write(&created, ".gitignore", b"*\n!*/\n!*.md\n");
        s.git(["add", "-f", ".gitignore"]).from(&created).succeeds();
        s.commit_public(&created);

        let hid = dupe_succeeds(s, &created, &["hide", "notes/"]);
        assert!(
            hid.lines("warning").is_empty(),
            "absent notes/ cannot match !*/ yet: {hid:?}"
        );
        let hint = hid.only_line("hint");
        assert!(holds(hint, b"nothing stands there yet"), "{hid:?}");
        assert!(
            holds(
                hint,
                b"run 'git dupe status' from the root before public staging"
            ),
            "{hid:?}"
        );
        assert!(
            holds(hint, b"exposure warnings, such as a .gitignore '!' rule"),
            "{hid:?}"
        );

        write(&created, "notes/new.md", b"private markdown\n");
        write(&created, "notes/new.txt", b"ignored text\n");
        let before_status = s.git(["add", "-A", "-n"]).from(&created).succeeds();
        assert!(
            holds(&before_status.stdout, b"notes/new.md"),
            "{before_status:?}"
        );
        assert!(
            !holds(&before_status.stdout, b"notes/new.txt"),
            "{before_status:?}"
        );

        let diagnosed = dupe_succeeds(s, &created, &["status"]);
        let warnings = diagnosed.lines("warning");
        assert!(
            warnings
                .iter()
                .any(|w| holds(w, b"notes") && holds(w, b".gitignore:2")),
            "expected .gitignore:2 warning after creation: {diagnosed:?}"
        );
        // `git dupe status` diagnoses exposure; it does not stop a winning `!` rule.
        let still_exposed = s.git(["add", "-A", "-n"]).from(&created).succeeds();
        assert!(
            holds(&still_exposed.stdout, b"notes/new.md"),
            "public add -A -n must still select notes/new.md until rule is resolved: {still_exposed:?}"
        );

        // Resolving the rule in `.gitignore` stops exposure and clears the warning.
        write(&created, ".gitignore", b"*\n!*/\n!*.md\nnotes/\n");
        let resolved = dupe_succeeds(s, &created, &["status"]);
        assert!(resolved.lines("warning").is_empty(), "{resolved:?}");
        let clean = s.git(["add", "-A", "-n"]).from(&created).succeeds();
        assert!(!holds(&clean.stdout, b"notes/new.md"), "{clean:?}");
    });
}

#[test]
fn directory_moved_into_pre_hidden_path_under_bang_rule_warns_until_resolved() {
    under_each_release(|s| {
        without_maintenance(s);
        let moved = s.dir().join("pre-hide-moved");
        s.attached_project(&moved);
        write(&moved, ".gitignore", b"!notes/\n");
        s.git(["add", "-f", ".gitignore"]).from(&moved).succeeds();
        s.commit_public(&moved);

        let hid = dupe_succeeds(s, &moved, &["hide", "notes/"]);
        assert!(hid.lines("warning").is_empty(), "{hid:?}");
        write(&moved, "draft/item.md", b"moved note\n");
        fs::rename(moved.join("draft"), moved.join("notes")).unwrap();

        let diagnosed = dupe_succeeds(s, &moved, &["status"]);
        assert!(
            diagnosed
                .lines("warning")
                .iter()
                .any(|w| holds(w, b"notes") && holds(w, b".gitignore:1")),
            "{diagnosed:?}"
        );
        let exposed = s.git(["add", "-A", "-n"]).from(&moved).succeeds();
        assert!(holds(&exposed.stdout, b"notes/item.md"), "{exposed:?}");

        // Moving to an un-negated pre-hidden path resolves the exposure.
        dupe_succeeds(s, &moved, &["hide", "private-notes/"]);
        fs::rename(moved.join("notes"), moved.join("private-notes")).unwrap();
        dupe_succeeds(s, &moved, &["unhide", "notes"]);
        let resolved = dupe_succeeds(s, &moved, &["status"]);
        assert!(resolved.lines("warning").is_empty(), "{resolved:?}");
        let clean = s.git(["add", "-A", "-n"]).from(&moved).succeeds();
        assert!(!holds(&clean.stdout, b"private-notes/item.md"), "{clean:?}");
    });
}

#[test]
fn porcelain_collapses_ignored_parent_while_uall_and_explicit_add_keep_siblings_out() {
    under_each_release(|s| {
        without_maintenance(s);
        let root = s.dir().join("porcelain-collapse");
        s.attached_project(&root);
        // `s.attached_project` ignores `build/` in `.gitignore`.
        dupe_succeeds(s, &root, &["hide", "build/local"]);
        private_commit(s, &root);
        write(&root, "build/local", b"mine\n");
        write(&root, "build/code", b"generated\n");

        // Default `--porcelain` collapses `build/` because `build/` is ignored and holds
        // no privately tracked file yet (G12).
        let collapsed = dupe_succeeds(s, &root, &["status", "--porcelain"]);
        assert_eq!(collapsed.stdout, b"!! build/\n", "{collapsed:?}");

        // `--porcelain -uall` expands to the individual hidden path alone.
        let expanded = dupe_succeeds(s, &root, &["status", "--porcelain", "-uall"]);
        assert_eq!(expanded.stdout, b"!! build/local\n", "{expanded:?}");

        // Selecting the intended hidden path explicitly keeps `build/code` out of private
        // history.
        dupe_succeeds(s, &root, &["add", "-f", "--", "build/local"]);
        let tracked = privately_tracked(s, &root);
        assert!(tracked.iter().any(|p| p == b"build/local"), "{tracked:?}");
        assert!(!tracked.iter().any(|p| p == b"build/code"), "{tracked:?}");
        assert_eq!(fs::read(root.join(".gitdupe")).unwrap(), b"build/local\n");

        // Contrast on a fresh copy: feeding the collapsed `build/` to `git dupe add -f`
        // hides `build` and stages `build/code` too.
        let broad = s.dir().join("porcelain-broad");
        s.attached_project(&broad);
        dupe_succeeds(s, &broad, &["hide", "build/local"]);
        private_commit(s, &broad);
        write(&broad, "build/local", b"mine\n");
        write(&broad, "build/code", b"generated\n");
        dupe_succeeds(s, &broad, &["add", "-f", "--", "build/"]);
        let broad_tracked = privately_tracked(s, &broad);
        assert!(
            broad_tracked.iter().any(|p| p == b"build/code"),
            "{broad_tracked:?}"
        );

        // Staged deletion released from hidden coverage still appears in `--porcelain -uall`
        // alongside `??` for the file on disk (which public Git now sees too).
        let released = s.dir().join("porcelain-released");
        s.attached_project(&released);
        write(&released, "plan.md", b"standalone\n");
        dupe_succeeds(s, &released, &["add", "plan.md"]);
        private_commit(s, &released);
        let rm = dupe_succeeds(s, &released, &["rm", "--cached", "--", "plan.md"]);
        assert!(
            rm.lines("warning").iter().any(|w| holds(w, b"plan.md")),
            "{rm:?}"
        );
        let status = dupe_succeeds(s, &released, &["status", "--porcelain", "-uall"]);
        assert!(holds(&status.stdout, b"D  plan.md\n"), "{status:?}");
        assert!(holds(&status.stdout, b"?? plan.md\n"), "{status:?}");
        let public = s.git(["status", "--porcelain"]).from(&released).succeeds();
        assert!(holds(&public.stdout, b"?? plan.md\n"), "{public:?}");
    });
}

#[test]
fn unmatched_unhide_stages_dirty_gitdupe_in_full_and_completes_retries() {
    under_each_release(|s| {
        without_maintenance(s);

        // 1. Dirty regular `.gitdupe` on disk: unmatched `unhide typo` removes no line yet
        // stages the entire `.gitdupe` file including unrelated unstaged edits.
        let dirty = s.dir().join("unhide-dirty");
        s.attached_project(&dirty);
        dupe_succeeds(s, &dirty, &["hide", "keep"]);
        private_commit(s, &dirty);

        write(&dirty, ".gitdupe", b"keep\ndraft\n");
        let before = dupe_succeeds(s, &dirty, &["status", "--porcelain"]);
        assert_eq!(before.stdout, b" M .gitdupe\n", "{before:?}");

        let ran = dupe_succeeds(s, &dirty, &["unhide", "typo"]);
        let hint = ran.only_line("hint");
        assert!(
            holds(
                hint,
                b"typo is not listed in .gitdupe; there is no line to remove"
            ),
            "{ran:?}"
        );
        assert_eq!(fs::read(dirty.join(".gitdupe")).unwrap(), b"keep\ndraft\n");
        assert_eq!(staged_gitdupe(s, &dirty).unwrap(), b"keep\ndraft\n");
        let after = dupe_succeeds(s, &dirty, &["status", "--porcelain"]);
        assert_eq!(after.stdout, b"M  .gitdupe\n", "{after:?}");

        // 2. Retry after interrupted staging: first `unhide drop` writes `.gitdupe` and
        // fails staging on `index.lock`; after clearing the lock, retrying `unhide drop`
        // finds no line to remove yet completes staging of the written file.
        let retry = s.dir().join("unhide-retry");
        s.attached_project(&retry);
        dupe_succeeds(s, &retry, &["hide", "keep", "drop"]);
        private_commit(s, &retry);

        let lock = retry.join(".git/dupe/index.lock");
        fs::write(&lock, b"").unwrap();
        let failed = s.git(["dupe", "unhide", "drop"]).from(&retry).run();
        assert_ne!(failed.end, End::Code(0), "{failed:?}");
        assert_eq!(fs::read(retry.join(".gitdupe")).unwrap(), b"keep\n");
        assert_eq!(staged_gitdupe(s, &retry).unwrap(), b"keep\ndrop\n");

        fs::remove_file(&lock).unwrap();
        let retried = dupe_succeeds(s, &retry, &["unhide", "drop"]);
        assert!(
            holds(
                retried.only_line("hint"),
                b"drop is not listed in .gitdupe; there is no line to remove"
            ),
            "{retried:?}"
        );
        assert_eq!(staged_gitdupe(s, &retry).unwrap(), b"keep\n");
    });
}

#[test]
fn unmatched_unhide_stages_unmerged_regular_gitdupe_in_full() {
    under_each_release(|s| {
        without_maintenance(s);
        let unmerged = s.dir().join("unhide-unmerged");
        s.attached_project(&unmerged);
        committing(s, &unmerged);
        dupe_succeeds(s, &unmerged, &["hide", "keep"]);
        private_commit(s, &unmerged);
        dupe_succeeds(s, &unmerged, &["switch", "-q", "-c", "drop-list"]);
        dupe_succeeds(s, &unmerged, &["rm", "-q", ".gitdupe"]);
        dupe_succeeds(s, &unmerged, &["commit", "-q", "-m", "drop list"]);
        dupe_succeeds(s, &unmerged, &["switch", "-q", "main"]);
        dupe_succeeds(s, &unmerged, &["hide", "main-only"]);
        dupe_succeeds(s, &unmerged, &["commit", "-q", "-m", "add main-only"]);

        let merged = s.git(["dupe", "merge", "drop-list"]).from(&unmerged).run();
        assert_ne!(merged.end, End::Code(0), "{merged:?}");
        assert!(
            !dupe_succeeds(s, &unmerged, &["ls-files", "-u"])
                .stdout
                .is_empty()
        );
        assert!(unmerged.join(".gitdupe").is_file());
        dupe_succeeds(s, &unmerged, &["unhide", "typo"]);
        assert!(
            dupe_succeeds(s, &unmerged, &["ls-files", "-u"])
                .stdout
                .is_empty()
        );
        assert_eq!(staged_gitdupe(s, &unmerged).unwrap(), b"keep\nmain-only\n");
    });
}

#[test]
fn teardown_literal_pathspecs_add_needs_pathspec_env_vars_unset() {
    under_each_release(|s| {
        without_maintenance(s);
        let root = s.dir().join("teardown-pathspec-env");
        s.attached_project(&root);
        let mut ignore = fs::read(root.join(".gitignore")).unwrap_or_default();
        ignore.extend_from_slice(b"*.local\n");
        write(&root, ".gitignore", &ignore);
        s.git(["add", ".gitignore"]).from(&root).succeeds();
        s.commit_public(&root);
        dupe_succeeds(s, &root, &["hide", "drafts"]);
        write(&root, "drafts/[ab].local", b"metachar\n");
        write(&root, "drafts/a.local", b"sibling\n");

        // With `GIT_ICASE_PATHSPECS=1` or `GIT_GLOB_PATHSPECS=1` exported, Git refuses
        // `--literal-pathspecs` with exit 128; unsetting all three global pathspec
        // variables as documented lets the teardown form stage only the exact
        // metacharacter file under each variable and all three together.
        for var in ["GIT_ICASE_PATHSPECS", "GIT_GLOB_PATHSPECS"] {
            let blocked = s
                .git([
                    "--literal-pathspecs",
                    "dupe",
                    "git",
                    "add",
                    "-f",
                    "--",
                    "drafts/[ab].local",
                ])
                .from(&root)
                .variable(var, "1")
                .run();
            assert_eq!(blocked.end, End::Code(128), "{var}: {blocked:?}");
        }
        // Keep the metacharacter path single-quoted inside the script: MSYS `sh.exe` on
        // Windows glob-expands unquoted native argv words holding `[` before `$1` runs.
        let script = "unset GIT_ICASE_PATHSPECS GIT_GLOB_PATHSPECS GIT_NOGLOB_PATHSPECS; \
                      git --literal-pathspecs dupe git add -f -- 'drafts/[ab].local'";
        for vars in [
            &[("GIT_ICASE_PATHSPECS", "1")][..],
            &[("GIT_GLOB_PATHSPECS", "1")][..],
            &[("GIT_NOGLOB_PATHSPECS", "1")][..],
            &[
                ("GIT_ICASE_PATHSPECS", "1"),
                ("GIT_GLOB_PATHSPECS", "1"),
                ("GIT_NOGLOB_PATHSPECS", "1"),
            ][..],
        ] {
            let mut cmd = s.program(s.shell(), ["-c", script]).from(&root);
            for &(k, v) in vars {
                cmd = cmd.variable(k, v);
            }
            let ok = cmd.run();
            assert_eq!(ok.end, End::Code(0), "{vars:?}: {ok:?}");
            let staged = s.private(&root).git(["ls-files", "-z"]).succeeds().stdout;
            assert!(
                staged.split(|&b| b == 0).any(|p| p == b"drafts/[ab].local"),
                "{vars:?}: {staged:?}"
            );
            assert!(
                !staged.split(|&b| b == 0).any(|p| p == b"drafts/a.local"),
                "{vars:?}: {staged:?}"
            );
            dupe_succeeds(
                s,
                &root,
                &["rm", "--cached", "-q", "--", ":(literal)drafts/[ab].local"],
            );
        }
    });
}

#[test]
fn absent_path_inside_bare_subdir_names_root_for_status_exposure_check() {
    under_each_release(|s| {
        without_maintenance(s);
        let root = s.dir().join("bare-absent");
        s.attached_project(&root);
        write(&root, ".gitignore", b"!cache\\[1\\]/draft/\n");
        s.git(["add", "-f", ".gitignore"]).from(&root).succeeds();
        s.commit_public(&root);

        let bare = root.join("cache[1]");
        fs::create_dir_all(&bare).unwrap();
        s.git(["init", "--bare", "-q"]).from(&bare).succeeds();

        let hid = s
            .git([
                "--git-dir=../.git",
                "--work-tree=..",
                "dupe",
                "hide",
                "draft",
            ])
            .from(&bare)
            .succeeds();
        let hint = hid.only_line("hint");
        assert!(
            holds(
                hint,
                b"run 'git dupe status' from the root before public staging"
            ),
            "{hid:?}"
        );

        write(&root, "cache[1]/draft/note", b"draft\n");
        // Running plain `git dupe status` from the bare directory fails (no work tree),
        // while running it from the workspace root as the hint directs reports the warning.
        let from_bare = s.git(["dupe", "status"]).from(&bare).run();
        assert_eq!(from_bare.end, End::Code(128), "{from_bare:?}");
        let from_root = dupe_succeeds(s, &root, &["status"]);
        assert!(
            from_root
                .lines("warning")
                .iter()
                .any(|w| holds(w, b"cache[1]/draft") && holds(w, b".gitignore:1")),
            "{from_root:?}"
        );
    });
}
