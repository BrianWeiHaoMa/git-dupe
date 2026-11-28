//! Tracked-only `git dupe add` options (`-u`/`--update`, `-p`/`--patch`, `-e`/`--edit`,
//! `--refresh`, `--renormalize`) do not hide an unhidden directory operand first while
//! keeping `G14` exclusions for publicly tracked files; `--chmod` is not tracked-only and
//! still hides (or refuses) an unhidden directory operand (G13, G14, S4).

use std::fs;

use crate::harness::{
    End, daily_state, gitdupe_written_and_staged, holds, lines_in_order, names, names_number,
    private_add, private_commit, privately_staged, under_each_release, write,
};

struct Case {
    options: &'static [&'static str],
    input: Option<&'static [u8]>,
    stages_notes: bool,
}

#[test]
fn tracked_only_options_do_not_hide_mixed_directory_or_stage_public_files() {
    under_each_release(|s| {
        let cases = [
            Case {
                options: &["-u"],
                input: None,
                stages_notes: true,
            },
            Case {
                options: &["--update"],
                input: None,
                stages_notes: true,
            },
            Case {
                options: &["-p"],
                input: Some(b"y\n"),
                stages_notes: true,
            },
            Case {
                options: &["--patch"],
                input: Some(b"y\n"),
                stages_notes: true,
            },
            Case {
                options: &["-e"],
                input: None,
                stages_notes: true,
            },
            Case {
                options: &["--edit"],
                input: None,
                stages_notes: true,
            },
            Case {
                options: &["--refresh"],
                input: None,
                stages_notes: false,
            },
            Case {
                options: &["--renormalize"],
                input: None,
                stages_notes: true,
            },
        ];
        for (index, case) in cases.iter().enumerate() {
            let options = case.options;
            let input = case.input;
            let stages_notes = &case.stages_notes;
            let dir = s.dir().join(format!("mixed-{index}"));
            daily_state(s, &dir);
            // `docs/` holds public `docs/design.md` and private `docs/notes.md`; `docs`
            // is not listed in `.gitdupe`.
            write(&dir, "docs/notes.md", b"updated private\n");
            write(&dir, "docs/design.md", b"edited public\n");
            write(&dir, "docs/untracked.md", b"new untracked\n");
            let gitdupe_before = fs::read(dir.join(".gitdupe")).unwrap();

            let mut cmd = s
                .git(
                    ["dupe", "add"]
                        .into_iter()
                        .chain(options.iter().copied())
                        .chain(["docs/"]),
                )
                .from(&dir)
                .variable("GIT_EDITOR", "true");
            if let Some(bytes) = input {
                cmd = cmd.input(bytes);
            }
            let output = cmd.run();
            assert_eq!(output.end, End::Code(0), "{options:?}: {output:?}");
            assert!(output.lines("hint").is_empty(), "{options:?}: {output:?}");
            assert_eq!(
                fs::read(dir.join(".gitdupe")).unwrap(),
                gitdupe_before,
                "{options:?}: docs must not be hidden"
            );
            // `docs/design.md` was excluded and reported as 1 skipped public path (G14).
            let warnings = output.lines("warning");
            assert_eq!(warnings.len(), 1, "{options:?}: {output:?}");
            names_number(warnings[0], 1);
            let tracked = s.private(&dir).git(["ls-files", "-z"]).succeeds().stdout;
            assert!(
                !holds(&tracked, b"docs/design.md\0"),
                "{options:?}: public file staged privately: {tracked:?}"
            );
            assert!(
                !holds(&tracked, b"docs/untracked.md\0"),
                "{options:?}: untracked file staged: {tracked:?}"
            );
            if *stages_notes {
                assert_eq!(
                    privately_staged(s, &dir),
                    b"M\0docs/notes.md\0",
                    "{options:?}"
                );
                assert_eq!(
                    s.private(&dir)
                        .git(["show", ":docs/notes.md"])
                        .succeeds()
                        .stdout,
                    b"updated private\n",
                    "{options:?}"
                );
            } else {
                assert!(privately_staged(s, &dir).is_empty(), "{options:?}");
            }
        }

        // Dry-run combined with `-u` prints no "would be hidden" hint either, and naming a
        // publicly tracked file directly under `-u` is still refused (G14).
        let dir = s.dir().join("mixed-dry-and-file");
        daily_state(s, &dir);
        write(&dir, "docs/notes.md", b"updated\n");
        let dry = s.git(["dupe", "add", "-n", "-u", "docs/"]).from(&dir).run();
        assert_eq!(dry.end, End::Code(0), "{dry:?}");
        assert!(dry.lines("hint").is_empty(), "{dry:?}");

        let refused = s
            .git(["dupe", "add", "-u", "docs/design.md"])
            .from(&dir)
            .run();
        assert_eq!(refused.end, End::Code(128), "{refused:?}");
        names(refused.only_line("fatal"), b"docs/design.md");
    });
}

#[test]
fn tracked_only_options_leave_unhidden_directory_unlisted_after_unhide() {
    under_each_release(|s| {
        let cases: &[(&[&str], Option<&[u8]>)] = &[
            (&["-u"], None),
            (&["-p"], Some(b"y\n")),
            (&["-e"], None),
            (&["--refresh"], None),
            (&["--renormalize"], None),
        ];
        for (index, (options, input)) in cases.iter().enumerate() {
            let dir = s.dir().join(format!("unhidden-{index}"));
            daily_state(s, &dir);
            write(&dir, "notes/a.md", b"v1\n");
            private_add(s, &dir, "notes/a.md");
            private_commit(s, &dir);
            s.git(["dupe", "unhide", "notes"]).from(&dir).succeeds();
            private_commit(s, &dir);
            assert_eq!(fs::read(dir.join(".gitdupe")).unwrap(), b".vscode\n");
            write(&dir, "notes/a.md", b"v2\n");
            write(&dir, "notes/untracked.md", b"not tracked\n");

            let mut cmd = s
                .git(
                    ["dupe", "add"]
                        .into_iter()
                        .chain(options.iter().copied())
                        .chain(["notes/"]),
                )
                .from(&dir)
                .variable("GIT_EDITOR", "true");
            if let Some(bytes) = input {
                cmd = cmd.input(bytes);
            }
            let output = cmd.run();
            assert_eq!(output.end, End::Code(0), "{options:?}: {output:?}");
            assert!(output.lines("hint").is_empty(), "{options:?}: {output:?}");
            assert_eq!(
                fs::read(dir.join(".gitdupe")).unwrap(),
                b".vscode\n",
                "{options:?}: notes must stay unlisted"
            );
            let tracked = s.private(&dir).git(["ls-files", "-z"]).succeeds().stdout;
            assert!(!holds(&tracked, b"notes/untracked.md\0"), "{options:?}");
        }
    });
}

#[test]
fn chmod_is_not_tracked_only_and_still_hides_newdir_and_refuses_mixed_docs() {
    under_each_release(|s| {
        let dir = s.dir().join("chmod");
        daily_state(s, &dir);
        write(&dir, "newdir/run.sh", b"#!/bin/sh\n");

        let added = s
            .git(["dupe", "add", "--chmod=+x", "newdir/"])
            .from(&dir)
            .run();
        assert_eq!(added.end, End::Code(0), "{added:?}");
        lines_in_order(&added, "hint", &[b"newdir"]);
        gitdupe_written_and_staged(s, &dir, b"notes\n.vscode\nnewdir\n");
        let staged = s
            .private(&dir)
            .git(["ls-files", "--stage", "--", "newdir/run.sh"])
            .succeeds()
            .stdout;
        assert!(
            staged.starts_with(b"100755 "),
            "expected executable mode: {}",
            String::from_utf8_lossy(&staged)
        );

        let before_gitdupe = fs::read(dir.join(".gitdupe")).unwrap();
        let before_private = s
            .private(&dir)
            .git(["ls-files", "--stage", "-z"])
            .succeeds()
            .stdout;
        let refused = s
            .git(["dupe", "add", "--chmod=+x", "docs/"])
            .from(&dir)
            .run();
        assert_eq!(refused.end, End::Code(128), "{refused:?}");
        names_number(refused.only_line("fatal"), 1);
        names(refused.only_line("fatal"), b"git rm --cached");
        assert!(refused.lines("hint").is_empty(), "{refused:?}");
        assert_eq!(fs::read(dir.join(".gitdupe")).unwrap(), before_gitdupe);
        assert_eq!(
            s.private(&dir)
                .git(["ls-files", "--stage", "-z"])
                .succeeds()
                .stdout,
            before_private
        );
    });
}
