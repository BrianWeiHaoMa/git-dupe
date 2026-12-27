//! Recovery after plain `git clean -fx` (without `-d`) or a path-limited plain `git clean`:
//! inspecting `git dupe status --short`, checking for public-overlap warnings, and restoring
//! only confirmed missing paths by name (`git dupe restore -- <paths>` from the root, using
//! `--literal-pathspecs` for metacharacter names, or `:(top,literal)<path>` from a
//! subdirectory) brings back deleted private files while preserving surviving unstaged edits
//! and project files at tracked-by-both paths, whereas `git dupe restore :/` resets every
//! privately tracked file as last staged (G24, F10).

use std::fs;

use crate::harness::{
    End, dupe_succeeds, holds, name_accepted, private_add, private_commit, public_status,
    region_rules, under_each_release, without_maintenance, write,
};

#[test]
fn partial_clean_named_restore_recovers_missing_files_and_preserves_unstaged_edits() {
    under_each_release(|s| {
        without_maintenance(s);
        let root = s.dir().join("partial-root");
        s.attached_project(&root);
        write(&root, "notes/plan", b"committed plan\n");
        write(&root, "AGENTS.md", b"agent rules\n");
        dupe_succeeds(s, &root, &["add", "notes/", "AGENTS.md"]);
        private_commit(s, &root);

        // Make an unstaged edit inside `notes/` before plain `git clean -fx` (without `-d`).
        write(&root, "notes/plan", b"surviving unstaged edit\n");

        // Plain `git clean -fx` removes `.gitdupe` and `AGENTS.md` at the root while
        // sparing `notes/plan` inside the directory.
        s.git(["clean", "-fx"]).from(&root).succeeds();
        assert!(fs::symlink_metadata(root.join(".gitdupe")).is_err());
        assert!(fs::symlink_metadata(root.join("AGENTS.md")).is_err());
        assert_eq!(
            fs::read(root.join("notes/plan")).unwrap(),
            b"surviving unstaged edit\n"
        );

        // Step 1: inspect `git dupe status --short` and check warnings.
        let status = dupe_succeeds(s, &root, &["status", "--short"]);
        assert!(holds(&status.stdout, b" D .gitdupe\n"), "{status:?}");
        assert!(holds(&status.stdout, b" D AGENTS.md\n"), "{status:?}");
        assert!(holds(&status.stdout, b" M notes/plan\n"), "{status:?}");
        assert!(status.lines("warning").is_empty(), "{status:?}");

        // Step 2: restore only confirmed missing paths by name from the root.
        dupe_succeeds(s, &root, &["restore", "--", ".gitdupe", "AGENTS.md"]);
        assert_eq!(fs::read(root.join(".gitdupe")).unwrap(), b"notes\n");
        assert_eq!(fs::read(root.join("AGENTS.md")).unwrap(), b"agent rules\n");
        assert_eq!(
            fs::read(root.join("notes/plan")).unwrap(),
            b"surviving unstaged edit\n"
        );
        assert!(public_status(s, &root).is_empty());
        assert_eq!(
            region_rules(&root),
            [&b"/.gitdupe"[..], b"/AGENTS.md", b"/notes"]
        );

        // From a subdirectory, verify both the documented `:(top,literal)<path>` form and
        // ordinary short `:/<path>` on non-magic names preserve `notes/plan`'s edit.
        let nested = root.join("notes");
        for paths in [
            [":/.gitdupe", ":/AGENTS.md"],
            [":(top,literal).gitdupe", ":(top,literal)AGENTS.md"],
        ] {
            s.git(["clean", "-fx"]).from(&root).succeeds();
            assert!(fs::symlink_metadata(root.join(".gitdupe")).is_err());
            assert!(fs::symlink_metadata(root.join("AGENTS.md")).is_err());
            dupe_succeeds(s, &nested, &["restore", "--", paths[0], paths[1]]);
            assert_eq!(fs::read(root.join(".gitdupe")).unwrap(), b"notes\n");
            assert_eq!(fs::read(root.join("AGENTS.md")).unwrap(), b"agent rules\n");
            assert_eq!(
                fs::read(root.join("notes/plan")).unwrap(),
                b"surviving unstaged edit\n"
            );
        }

        // Path-limited plain `git clean -fx -- AGENTS.md` leaves `.gitdupe` and `notes/plan`
        // standing; restoring only `AGENTS.md` preserves `notes/plan`'s edit.
        s.git(["clean", "-fx", "--", "AGENTS.md"])
            .from(&root)
            .succeeds();
        assert!(fs::symlink_metadata(root.join("AGENTS.md")).is_err());
        let limited_status = dupe_succeeds(s, &root, &["status", "--short"]);
        assert!(
            holds(&limited_status.stdout, b" D AGENTS.md\n"),
            "{limited_status:?}"
        );
        assert!(
            holds(&limited_status.stdout, b" M notes/plan\n"),
            "{limited_status:?}"
        );
        dupe_succeeds(s, &root, &["restore", "--", "AGENTS.md"]);
        assert_eq!(fs::read(root.join("AGENTS.md")).unwrap(), b"agent rules\n");
        assert_eq!(
            fs::read(root.join("notes/plan")).unwrap(),
            b"surviving unstaged edit\n"
        );
    });
}

#[test]
fn full_restore_resets_every_tracked_path_including_surviving_unstaged_edits() {
    under_each_release(|s| {
        without_maintenance(s);
        let root = s.dir().join("full-reset");
        s.attached_project(&root);
        write(&root, "notes/plan", b"committed plan\n");
        write(&root, "AGENTS.md", b"agent rules\n");
        dupe_succeeds(s, &root, &["add", "notes/", "AGENTS.md"]);
        private_commit(s, &root);

        // Stage a newer version of `notes/plan`, then write an unstaged working edit.
        write(&root, "notes/plan", b"staged plan\n");
        private_add(s, &root, "notes/plan");
        write(&root, "notes/plan", b"surviving unstaged edit\n");

        s.git(["clean", "-fx"]).from(&root).succeeds();
        assert!(fs::symlink_metadata(root.join(".gitdupe")).is_err());
        assert!(fs::symlink_metadata(root.join("AGENTS.md")).is_err());
        assert_eq!(
            fs::read(root.join("notes/plan")).unwrap(),
            b"surviving unstaged edit\n"
        );

        // Intentionally running `git dupe restore :/` brings back deleted files AND resets
        // `notes/plan` to its last staged content, overwriting the surviving unstaged edit.
        let reset = s.git(["dupe", "restore", ":/"]).from(&root).run();
        assert_eq!(reset.end, End::Code(0), "{reset:?}");
        assert_eq!(fs::read(root.join(".gitdupe")).unwrap(), b"notes\n");
        assert_eq!(fs::read(root.join("AGENTS.md")).unwrap(), b"agent rules\n");
        assert_eq!(fs::read(root.join("notes/plan")).unwrap(), b"staged plan\n");
    });
}

#[test]
fn partial_clean_recovery_checks_public_overlaps_before_restoring() {
    under_each_release(|s| {
        without_maintenance(s);
        let root = s.dir().join("public-overlap");
        s.attached_project(&root);
        write(&root, "notes/plan", b"committed plan\n");
        write(&root, "AGENTS.md", b"agent rules\n");
        write(&root, "shared.md", b"private shared\n");
        dupe_succeeds(s, &root, &["add", "notes/", "AGENTS.md", "shared.md"]);
        private_commit(s, &root);

        // The project later adds `shared.md` with project content so both repos track it,
        // while the private index holds a newer staged edit than `HEAD`.
        write(&root, "shared.md", b"private staged\n");
        private_add(s, &root, "shared.md");
        write(&root, "shared.md", b"project shared\n");
        s.git(["add", "-f", "shared.md"]).from(&root).succeeds();
        s.commit_public(&root);

        // Keep a surviving unstaged edit in `notes/plan`, then run plain `git clean -fx`.
        write(&root, "notes/plan", b"surviving edit\n");
        s.git(["clean", "-fx"]).from(&root).succeeds();
        assert!(fs::symlink_metadata(root.join(".gitdupe")).is_err());
        assert!(fs::symlink_metadata(root.join("AGENTS.md")).is_err());
        assert_eq!(
            fs::read(root.join("shared.md")).unwrap(),
            b"project shared\n"
        );

        // `git dupe status --short` names both the missing private files and the
        // tracked-by-both overlap on `shared.md`.
        let status = dupe_succeeds(s, &root, &["status", "--short"]);
        assert!(holds(&status.stdout, b" D .gitdupe\n"), "{status:?}");
        assert!(holds(&status.stdout, b" D AGENTS.md\n"), "{status:?}");
        assert!(holds(&status.stdout, b" M notes/plan\n"), "{status:?}");
        assert!(holds(&status.stdout, b"MM shared.md\n"), "{status:?}");
        assert!(
            status
                .lines("warning")
                .iter()
                .any(|line| holds(line, b"shared.md") && holds(line, b"both")),
            "{status:?}"
        );

        // Restoring only the confirmed missing private files preserves `notes/plan` and
        // leaves the project's `shared.md` untouched, while `git dupe show HEAD:shared.md`
        // and `git dupe show :shared.md` read committed and staged private versions.
        dupe_succeeds(s, &root, &["restore", "--", ".gitdupe", "AGENTS.md"]);
        assert_eq!(fs::read(root.join(".gitdupe")).unwrap(), b"notes\n");
        assert_eq!(fs::read(root.join("AGENTS.md")).unwrap(), b"agent rules\n");
        assert_eq!(
            fs::read(root.join("notes/plan")).unwrap(),
            b"surviving edit\n"
        );
        assert_eq!(
            fs::read(root.join("shared.md")).unwrap(),
            b"project shared\n"
        );
        assert!(public_status(s, &root).is_empty());
        assert_eq!(
            dupe_succeeds(s, &root, &["show", "HEAD:shared.md"]).stdout,
            b"private shared\n"
        );
        assert_eq!(
            dupe_succeeds(s, &root, &["show", ":shared.md"]).stdout,
            b"private staged\n"
        );
    });
}

#[test]
fn partial_clean_literal_restore_preserves_siblings_for_metacharacter_filenames() {
    under_each_release(|s| {
        without_maintenance(s);
        let root = s.dir().join("literal-restore");
        s.attached_project(&root);
        write(&root, "notes/a.md", b"staged sibling\n");
        write(&root, "notes/[ab].md", b"literal bracket file\n");
        dupe_succeeds(s, &root, &["add", "notes/"]);
        private_commit(s, &root);

        // Keep an unstaged edit on `notes/a.md`, delete `notes/[ab].md`.
        write(&root, "notes/a.md", b"surviving sibling edit\n");
        fs::remove_file(root.join("notes/[ab].md")).unwrap();

        // Root `--literal-pathspecs` restore recovers `notes/[ab].md` without matching
        // `notes/a.md` as a character-class pattern.
        s.git([
            "--literal-pathspecs",
            "dupe",
            "restore",
            "--",
            "notes/[ab].md",
        ])
        .from(&root)
        .succeeds();
        assert_eq!(
            fs::read(root.join("notes/[ab].md")).unwrap(),
            b"literal bracket file\n"
        );
        assert_eq!(
            fs::read(root.join("notes/a.md")).unwrap(),
            b"surviving sibling edit\n"
        );

        // Subdirectory `:(top,literal)<path>` form preserves the sibling too.
        fs::remove_file(root.join("notes/[ab].md")).unwrap();
        dupe_succeeds(
            s,
            &root.join("notes"),
            &["restore", "--", ":(top,literal)notes/[ab].md"],
        );
        assert_eq!(
            fs::read(root.join("notes/[ab].md")).unwrap(),
            b"literal bracket file\n"
        );
        assert_eq!(
            fs::read(root.join("notes/a.md")).unwrap(),
            b"surviving sibling edit\n"
        );

        // Where the platform accepts `*` in a filename, test `notes*` beside `notes/a.md`.
        if name_accepted(
            &root,
            b"notes*",
            "partial_clean_recovery: literal filename holding `*`",
        ) {
            write(&root, "notes*", b"literal star file\n");
            s.git(["--literal-pathspecs", "dupe", "git", "add", "--", "notes*"])
                .from(&root)
                .succeeds();
            private_commit(s, &root);
            fs::remove_file(root.join("notes*")).unwrap();
            s.git(["--literal-pathspecs", "dupe", "restore", "--", "notes*"])
                .from(&root)
                .succeeds();
            assert_eq!(
                fs::read(root.join("notes*")).unwrap(),
                b"literal star file\n"
            );
            assert_eq!(
                fs::read(root.join("notes/a.md")).unwrap(),
                b"surviving sibling edit\n"
            );
        }
    });
}

#[test]
fn partial_clean_public_file_obstructing_parent_is_caught_by_public_ls_files() {
    under_each_release(|s| {
        without_maintenance(s);
        let root = s.dir().join("parent-obstruction");
        s.attached_project(&root);
        // Track only `notes/plan` privately (not `notes/` in `.gitdupe`).
        write(&root, "notes/plan", b"private committed plan\n");
        write(&root, "root-private.md", b"root private\n");
        private_add(s, &root, "notes/plan");
        private_add(s, &root, "root-private.md");
        private_commit(s, &root);
        write(&root, "notes/plan", b"private staged plan\n");
        private_add(s, &root, "notes/plan");

        // Replace `notes/` with a publicly tracked regular file `notes` holding an
        // unstaged edit, and remove `root-private.md` as a partial clean does.
        fs::remove_dir_all(root.join("notes")).unwrap();
        write(&root, "notes", b"public committed\n");
        s.git(["add", "notes"]).from(&root).succeeds();
        s.commit_public(&root);
        write(&root, "notes", b"public unstaged edit\n");
        fs::remove_file(root.join("root-private.md")).unwrap();

        // `git dupe status --short` shows both deletions with NO overlap warning because
        // `notes` itself is not a hidden path.
        let status = dupe_succeeds(s, &root, &["status", "--short"]);
        assert!(holds(&status.stdout, b"MD notes/plan\n"), "{status:?}");
        assert!(holds(&status.stdout, b" D root-private.md\n"), "{status:?}");
        assert!(status.lines("warning").is_empty(), "{status:?}");

        // Checking public `git ls-files` catches the obstructing public file `notes` so
        // only the non-overlapping `root-private.md` is restored and `notes` stays intact,
        // while `show HEAD:` and `show :` read both private versions of `notes/plan`.
        let public_at_parent = s.git(["ls-files", "--", "notes"]).from(&root).succeeds();
        assert_eq!(public_at_parent.stdout, b"notes\n");
        dupe_succeeds(s, &root, &["restore", "--", "root-private.md"]);
        assert_eq!(
            fs::read(root.join("root-private.md")).unwrap(),
            b"root private\n"
        );
        assert_eq!(
            fs::read(root.join("notes")).unwrap(),
            b"public unstaged edit\n"
        );
        assert_eq!(
            dupe_succeeds(s, &root, &["show", "HEAD:notes/plan"]).stdout,
            b"private committed plan\n"
        );
        assert_eq!(
            dupe_succeeds(s, &root, &["show", ":notes/plan"]).stdout,
            b"private staged plan\n"
        );
    });
}

#[test]
fn partial_clean_literal_restore_handles_leading_bang_and_caret() {
    under_each_release(|s| {
        without_maintenance(s);
        let root = s.dir().join("bang-caret");
        s.attached_project(&root);
        write(&root, "notes/plan", b"committed plan\n");
        write(&root, "!bang", b"committed bang\n");
        write(&root, "^caret", b"committed caret\n");
        dupe_succeeds(s, &root, &["add", "notes/", "!bang", "^caret"]);
        private_commit(s, &root);

        // From a subdirectory, `--no-literal-pathspecs dupe restore -- ':(top,literal)<path>'`
        // restores `!bang` and `^caret` even when `GIT_LITERAL_PATHSPECS=1` is set, without
        // parsing `:/!` or `:/^` as exclude magic and without overwriting `notes/plan`.
        write(&root, "notes/plan", b"surviving edit\n");
        fs::remove_file(root.join("!bang")).unwrap();
        fs::remove_file(root.join("^caret")).unwrap();
        let nested = root.join("notes");
        s.git([
            "--no-literal-pathspecs",
            "dupe",
            "restore",
            "--",
            ":(top,literal)!bang",
            ":(top,literal)^caret",
        ])
        .variable("GIT_LITERAL_PATHSPECS", "1")
        .from(&nested)
        .succeeds();
        assert_eq!(fs::read(root.join("!bang")).unwrap(), b"committed bang\n");
        assert_eq!(fs::read(root.join("^caret")).unwrap(), b"committed caret\n");
        assert_eq!(
            fs::read(root.join("notes/plan")).unwrap(),
            b"surviving edit\n"
        );

        // Confirm why unguarded `:/<path>` is unsafe from a subdirectory: `:/!bang` and
        // `:/^caret` parse as `top`+`exclude` magic and revert `notes/plan`.
        for unsafe_arg in [":/!bang", ":/^caret"] {
            write(&root, "notes/plan", b"surviving edit\n");
            dupe_succeeds(s, &nested, &["restore", "--", unsafe_arg]);
            assert_eq!(
                fs::read(root.join("notes/plan")).unwrap(),
                b"committed plan\n",
                "{unsafe_arg} unexpectedly spared notes/plan"
            );
        }
    });
}

#[test]
fn partial_clean_literal_restore_handles_backslash_and_ignored_parent_check() {
    under_each_release(|s| {
        without_maintenance(s);
        let root = s.dir().join("backslash-and-ignored");
        s.attached_project(&root);
        let mut ignore = fs::read(root.join(".gitignore")).unwrap_or_default();
        ignore.extend_from_slice(b"blocked\n");
        write(&root, ".gitignore", &ignore);
        s.git(["add", ".gitignore"]).from(&root).succeeds();
        s.commit_public(&root);

        // An ignored project file obstructing a private parent is caught by
        // `git status --short -uall --ignored` where plain `git status` omits it.
        write(&root, "blocked/plan", b"private plan\n");
        private_add(s, &root, "blocked/plan");
        private_commit(s, &root);
        fs::remove_dir_all(root.join("blocked")).unwrap();
        write(&root, "blocked", b"ignored project file\n");
        assert!(public_status(s, &root).is_empty());
        let with_ignored = s
            .git(["status", "--short", "-uall", "--ignored"])
            .from(&root)
            .succeeds();
        assert!(
            holds(&with_ignored.stdout, b"!! blocked\n"),
            "{with_ignored:?}"
        );

        // On platforms accepting `\` in filenames (Linux/macOS), `--literal-pathspecs` from
        // the root and `--no-literal-pathspecs` + `:(top,literal)` from a subdirectory
        // restore `notes/a\b` without overwriting a surviving unstaged edit in `notes/ab`.
        write(&root, "notes/ab", b"committed ab\n");
        dupe_succeeds(s, &root, &["add", "notes/"]);
        private_commit(s, &root);
        let nested = root.join("notes");
        if name_accepted(
            &nested,
            b"a\\b",
            "partial_clean_recovery: literal filename holding `\\`",
        ) {
            write(&root, "notes/a\\b", b"committed backslash\n");
            dupe_succeeds(s, &root, &["add", "--", "notes/a\\b"]);
            private_commit(s, &root);
            write(&root, "notes/ab", b"surviving ab edit\n");
            fs::remove_file(root.join("notes/a\\b")).unwrap();
            s.git(["--literal-pathspecs", "dupe", "restore", "--", "notes/a\\b"])
                .from(&root)
                .succeeds();
            assert_eq!(
                fs::read(root.join("notes/a\\b")).unwrap(),
                b"committed backslash\n"
            );
            assert_eq!(
                fs::read(root.join("notes/ab")).unwrap(),
                b"surviving ab edit\n"
            );

            fs::remove_file(root.join("notes/a\\b")).unwrap();
            s.git([
                "--no-literal-pathspecs",
                "dupe",
                "restore",
                "--",
                ":(top,literal)notes/a\\b",
            ])
            .from(&nested)
            .succeeds();
            assert_eq!(
                fs::read(root.join("notes/a\\b")).unwrap(),
                b"committed backslash\n"
            );
            assert_eq!(
                fs::read(root.join("notes/ab")).unwrap(),
                b"surviving ab edit\n"
            );
        }
    });
}
