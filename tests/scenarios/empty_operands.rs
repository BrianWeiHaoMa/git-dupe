//! Explicit empty path operands (`""`) are usage errors, exit 129, in `add`, `stage`,
//! `status`, `hide`, and `unhide`, reported after location and attachment checks and before
//! anything changes, while help, unknown options, option values, `clean`, operand-free
//! forms, and explicit `.` / `./` keep their existing behavior (G11–G13, G26, F6).

use std::fs;
use std::path::Path;

use crate::harness::{
    End, Output, Scenario, Tree, dupe_succeeds, holds, locate_words, names, private_alias,
    private_commit, region_rules, run_traced, unchanged, under_each_release, usage_line, write,
};

fn command_text(s: &Scenario, command: &str) -> Vec<u8> {
    let output = s.git(["dupe", "help", command]).succeeds();
    assert!(output.stderr.is_empty(), "{output:?}");
    output.stdout
}

fn empty_usage_error(output: &Output, text: &[u8]) {
    assert_eq!(output.end, End::Code(129), "{output:?}");
    assert!(output.stdout.is_empty(), "{output:?}");
    let line = output.line_then("error", usage_line(text));
    names(line, b"''");
    names(line, b"empty");
    assert!(!holds(line, b"git dupe git"), "{output:?}");
}

fn public_and_private_indexes(s: &Scenario, dir: &Path) -> (Vec<u8>, Vec<u8>) {
    let public = s.git(["ls-files", "--stage", "-z"]).from(dir).succeeds();
    let private = s.private(dir).git(["ls-files", "--stage", "-z"]).succeeds();
    (public.stdout, private.stdout)
}

#[test]
fn empty_operand_is_rejected_at_root_subdirectory_mixed_and_aliased_without_changing_state() {
    under_each_release(|s| {
        let dir = s.dir().join("attached");
        s.attached_project(&dir);
        write(&dir, "notes/a.md", b"private\n");
        dupe_succeeds(s, &dir, &["add", "notes/"]);
        private_commit(s, &dir);
        // Subdirectory with loose files and a directory that `add`/`hide` would touch if
        // `""` expanded to `box` or if earlier operands ran before `""` was rejected.
        write(&dir, "box/one/file.txt", b"one\n");
        write(&dir, "box/two.txt", b"two\n");
        write(&dir, "notes/b.md", b"new\n");
        // An unsettled `.gitdupe` edit and `!` rule prove no settle runs on usage error.
        write(&dir, ".gitdupe", b"notes\nscratch\n");
        write(&dir, ".gitignore", b"!scratch\n");
        private_alias(s, &dir, "emptyadd", "add -- ''");
        private_alias(s, &dir, "emptystage", "stage ''");
        private_alias(s, &dir, "emptystatus", "status ''");
        private_alias(s, &dir, "emptyhide", "hide ''");
        private_alias(s, &dir, "emptyunhide", "unhide ''");

        let texts = [
            ("add", command_text(s, "add")),
            ("stage", command_text(s, "add")),
            ("status", command_text(s, "status")),
            ("hide", command_text(s, "hide")),
            ("unhide", command_text(s, "unhide")),
        ];
        let text_of = |command: &str| {
            texts
                .iter()
                .find(|(name, _)| *name == command)
                .unwrap()
                .1
                .as_slice()
        };

        let before_tree = Tree::of(&dir);
        let before_indexes = public_and_private_indexes(s, &dir);
        let before_rules = region_rules(&dir);
        let subdir = dir.join("box");

        let cases: &[(&str, &Path, &[&str])] = &[
            // `add`
            ("add", &dir, &["dupe", "add", ""]),
            ("add", &dir, &["dupe", "add", "--", ""]),
            ("add", &dir, &["dupe", "add", "-A", ""]),
            ("add", &dir, &["dupe", "add", "box/one", ""]),
            ("add", &dir, &["dupe", "add", "", "box/one"]),
            ("add", &subdir, &["dupe", "add", ""]),
            ("add", &subdir, &["dupe", "add", "--", ""]),
            ("add", &subdir, &["dupe", "add", "one", ""]),
            ("add", &subdir, &["dupe", "add", "--chmod", "", ""]),
            ("add", &dir, &["dupe", "emptyadd"]),
            // `stage`
            ("stage", &dir, &["dupe", "stage", ""]),
            ("stage", &dir, &["dupe", "stage", "--", ""]),
            ("stage", &subdir, &["dupe", "stage", "--", ""]),
            ("stage", &subdir, &["dupe", "stage", "one", ""]),
            ("stage", &dir, &["dupe", "emptystage"]),
            // `status`
            ("status", &dir, &["dupe", "status", ""]),
            ("status", &dir, &["dupe", "status", "--", ""]),
            ("status", &dir, &["dupe", "status", "-s", "--", ""]),
            ("status", &dir, &["dupe", "status", "notes", ""]),
            ("status", &subdir, &["dupe", "status", ""]),
            ("status", &subdir, &["dupe", "status", "--", ""]),
            ("status", &dir, &["dupe", "emptystatus"]),
            // `hide`
            ("hide", &dir, &["dupe", "hide", ""]),
            ("hide", &dir, &["dupe", "hide", "--", ""]),
            ("hide", &dir, &["dupe", "hide", "box/one", ""]),
            ("hide", &dir, &["dupe", "hide", "", "box/one"]),
            ("hide", &subdir, &["dupe", "hide", ""]),
            ("hide", &subdir, &["dupe", "hide", "--", ""]),
            ("hide", &subdir, &["dupe", "hide", "one", ""]),
            ("hide", &dir, &["dupe", "emptyhide"]),
            // `unhide`
            ("unhide", &dir, &["dupe", "unhide", ""]),
            ("unhide", &dir, &["dupe", "unhide", "--", ""]),
            ("unhide", &dir, &["dupe", "unhide", "notes", ""]),
            ("unhide", &dir, &["dupe", "unhide", "", "notes"]),
            ("unhide", &subdir, &["dupe", "unhide", ""]),
            ("unhide", &subdir, &["dupe", "unhide", "--", ""]),
            ("unhide", &dir, &["dupe", "emptyunhide"]),
        ];

        for &(command, from, words) in cases {
            let output = s.git(words).from(from).run();
            empty_usage_error(&output, text_of(command));
            unchanged(&before_tree, &dir);
            assert_eq!(
                public_and_private_indexes(s, &dir),
                before_indexes,
                "{words:?} from {}",
                from.display()
            );
            assert_eq!(region_rules(&dir), before_rules, "{words:?}");
            assert_eq!(
                fs::read(dir.join(".gitdupe")).unwrap(),
                b"notes\nscratch\n",
                "{words:?}"
            );
        }
    });
}

#[test]
fn empty_operand_waits_for_location_and_attachment() {
    under_each_release(|s| {
        let unattached = s.dir().join("unattached");
        s.repository(&unattached);
        let locate = s.git(locate_words(false)).run();
        assert_eq!(locate.end, End::Code(128), "{locate:?}");

        for command in ["add", "stage", "status", "hide", "unhide"] {
            for words in [&["dupe", command, ""][..], &["dupe", command, "--", ""]] {
                let in_plain = s.git(words).from(&unattached).run();
                assert_eq!(in_plain.end, End::Code(128), "{words:?}: {in_plain:?}");
                assert!(in_plain.stdout.is_empty(), "{words:?}: {in_plain:?}");
                names(in_plain.only_line("fatal"), b"git dupe init");

                let outside = s.git(words).run();
                assert_eq!(outside.end, locate.end, "{words:?}: {outside:?}");
                assert_eq!(outside.stderr, locate.stderr, "{words:?}: {outside:?}");
                assert!(outside.stdout.is_empty(), "{words:?}: {outside:?}");
            }
        }
    });
}

#[test]
fn help_unknown_options_option_values_clean_and_valid_forms_stay_unchanged() {
    under_each_release(|s| {
        let dir = s.dir().join("boundaries");
        s.attached_project(&dir);
        write(&dir, "notes/a.md", b"before\n");
        write(&dir, "tmp/hidden/keep.md", b"keep\n");
        dupe_succeeds(s, &dir, &["add", "notes/", "tmp/hidden/"]);
        private_commit(s, &dir);
        write(&dir, "notes/a.md", b"after\n");
        write(&dir, "box/draft.md", b"box\n");
        write(&dir, "loose.txt", b"loose\n");

        // `-h` and `--help` before `--` win even beside `""` and outside any repository.
        let log = s.dir().join("trace");
        for (command, help_cmd) in [
            ("add", "add"),
            ("stage", "add"),
            ("status", "status"),
            ("hide", "hide"),
            ("unhide", "unhide"),
        ] {
            let expected = command_text(s, help_cmd);
            for flag in ["-h", "--help"] {
                let (output, runs) = run_traced(s.git(["dupe", command, "", flag]), &log);
                assert_eq!(output.end, End::Code(0), "{command} {flag}: {output:?}");
                assert_eq!(output.stdout, expected, "{command} {flag}");
                assert!(output.stderr.is_empty(), "{command} {flag}: {output:?}");
                assert_eq!(runs.commands(), [b"dupe".as_slice()], "{command} {flag}");
            }
        }

        // Unknown options before `--` still decide ahead of `""` and before locating.
        for (command, bad) in [
            ("add", "--bogus"),
            ("stage", "--bogus"),
            ("status", "--porc"),
        ] {
            let (output, runs) = run_traced(s.git(["dupe", command, "", bad]), &log);
            assert_eq!(output.end, End::Code(129), "{command} {bad}: {output:?}");
            let line = output.line_then(
                "error",
                usage_line(&command_text(
                    s,
                    if command == "stage" { "add" } else { command },
                )),
            );
            names(line, bad.as_bytes());
            names(line, b"git dupe git");
            assert_eq!(runs.commands(), [b"dupe".as_slice()], "{command} {bad}");
        }

        // Empty option values (`add --chmod ""`, `clean -e ""`) are not operands.
        for words in [
            &["dupe", "add", "--chmod", "", "notes/a.md"][..],
            &["dupe", "add", "--chmod=", "notes/a.md"],
        ] {
            let ours = s.git(words).from(&dir).run();
            let gits = s
                .private(&dir)
                .git(["add"].into_iter().chain(words[2..].iter().copied()))
                .run();
            assert_eq!(ours.end, gits.end, "{words:?}: {ours:?} vs {gits:?}");
            assert!(
                !ours
                    .lines("error")
                    .iter()
                    .any(|line| holds(line, b"empty path")),
                "{words:?}: {ours:?}"
            );
        }
        let clean_opt = s.git(["dupe", "clean", "-n", "-e", ""]).from(&dir).run();
        assert_eq!(clean_opt.end, End::Code(0), "{clean_opt:?}");
        assert!(holds(&clean_opt.stdout, b"loose.txt"), "{clean_opt:?}");

        // `clean`'s operands stay Git's own (reaches `git clean` with `-- ""` and exits
        // with Git's own status and stderr, never 129 and never refused as non-literal
        // over loose directory `tmp`).
        let clean_trace = s.dir().join("clean-empty.trace");
        let (clean_empty, clean_runs) = run_traced(
            s.git(["dupe", "clean", "-n", "--", ""]).from(&dir),
            &clean_trace,
        );
        let plain_clean_empty = s.git(["clean", "-n", "--", ""]).from(&dir).run();
        assert_eq!(
            clean_empty.end, plain_clean_empty.end,
            "{clean_empty:?} vs {plain_clean_empty:?}"
        );
        assert_ne!(clean_empty.end, End::Code(129), "{clean_empty:?}");
        assert_eq!(
            clean_empty.stderr, plain_clean_empty.stderr,
            "{clean_empty:?} vs {plain_clean_empty:?}"
        );
        let own_clean = clean_runs.own();
        let clean_words = own_clean
            .words()
            .iter()
            .zip(own_clean.commands())
            .find(|(_, cmd)| *cmd == b"clean")
            .map(|(words, _)| words)
            .expect("git dupe clean must invoke public git clean with the empty operand");
        assert!(
            clean_words.ends_with(&[b"--".to_vec(), Vec::new()]),
            "expected clean invocation ending with `-- \"\"`: {clean_words:?}"
        );
        assert!(dir.join("loose.txt").exists());
        assert!(dir.join("tmp/hidden/keep.md").exists());

        // `git dupe git` passes `""` through unguarded.
        for command in ["add", "status"] {
            let ours = s.git(["dupe", "git", command, "--", ""]).from(&dir).run();
            let gits = s.private(&dir).git([command, "--", ""]).run();
            assert_eq!(ours.end, gits.end, "{command}: {ours:?} vs {gits:?}");
        }

        // Operand-free invocations and explicit `.` / `./` keep working.
        assert_eq!(s.git(["dupe", "status"]).from(&dir).run().end, End::Code(0));
        assert_eq!(
            s.git(["dupe", "status", "."]).from(&dir).run().end,
            End::Code(0)
        );
        assert_eq!(
            s.git(["dupe", "status", "./"])
                .from(&dir.join("notes"))
                .run()
                .end,
            End::Code(0)
        );
        assert_eq!(s.git(["dupe", "add"]).from(&dir).run().end, End::Code(0));
        assert_eq!(
            s.git(["dupe", "add", "."]).from(&dir).run().end,
            End::Code(0)
        );
        assert_eq!(
            s.git(["dupe", "add", "./"]).from(&dir).run().end,
            End::Code(0)
        );
        assert_eq!(
            s.git(["dupe", "add", "-A"]).from(&dir).run().end,
            End::Code(0)
        );
        assert_eq!(
            s.git(["dupe", "hide", "."])
                .from(&dir.join("box"))
                .run()
                .end,
            End::Code(0)
        );
        assert!(
            fs::read(dir.join(".gitdupe"))
                .unwrap()
                .windows(3)
                .any(|w| w == b"box")
        );
    });
}
