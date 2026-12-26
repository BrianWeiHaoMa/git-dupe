//! What `add` leaves unstaged under the hidden paths, the pathspecs it drops, and
//! its Git runs (G13, G14, G22, G23).

use std::fs;
use std::path::Path;

use crate::harness::{
    End, Output, Runs, Scenario, daily_edited, holds, lines_in_order, long_named, names,
    names_number, names_the_route_to_private, past_one_command_line, private_add, private_commit,
    run_traced, symlink, under_each_release, write,
};

fn staged_blob(s: &Scenario, dir: &Path, path: &str, expected: &[u8]) {
    let output = s.private(dir).git(["show", &format!(":{path}")]).succeeds();
    assert_eq!(output.stdout, expected, "{output:?}");
}

fn not_in_private_index(s: &Scenario, dir: &Path, path: &str) {
    let output = s.private(dir).git(["ls-files", "-z"]).succeeds();
    assert!(
        !output
            .stdout
            .split(|&byte| byte == 0)
            .any(|entry| entry == path.as_bytes()),
        "{path} in private index: {output:?}"
    );
}

fn skipped_one(output: &Output) {
    assert_eq!(output.end, End::Code(0), "{output:?}");
    let warnings = output.lines("warning");
    assert_eq!(warnings.len(), 1, "{output:?}");
    names_number(warnings[0], 1);
    names(warnings[0], b"left unstaged");
    names(warnings[0], b"one file at a time");
    names_the_route_to_private(warnings[0]);
}

#[test]
fn public_files_under_hidden_directories_stay_unstaged_even_with_force() {
    under_each_release(|s| {
        for (index, words) in [
            &["dupe", "add", "notes/"][..],
            &["dupe", "add", "-f", "notes/"],
            &["dupe", "add", "."],
        ]
        .into_iter()
        .enumerate()
        {
            let dir = daily_edited(s, &format!("public-{index}"));
            write(&dir, "notes/shared.md", b"public\n");
            s.git(["add", "-f", "notes/shared.md"])
                .from(&dir)
                .succeeds();
            s.commit_public(&dir);
            let output = s.git(words).from(&dir).run();
            skipped_one(&output);
            staged_blob(s, &dir, "notes/today.md", b"today\n");
            not_in_private_index(s, &dir, "notes/shared.md");
            let status = s
                .git(["dupe", "status", "--porcelain"])
                .from(&dir)
                .succeeds();
            assert!(!holds(&status.stdout, b"notes/shared.md"), "{status:?}");
        }
    });
}

#[test]
fn a_file_tracked_by_both_is_updated_and_warned_by_settle_only() {
    under_each_release(|s| {
        let dir = daily_edited(s, "both");
        write(&dir, "notes/both.md", b"before\n");
        private_add(s, &dir, "notes/both.md");
        private_commit(s, &dir);
        s.git(["add", "-f", "notes/both.md"]).from(&dir).succeeds();
        s.commit_public(&dir);
        write(&dir, "notes/both.md", b"after\n");
        let output = s.git(["dupe", "add", "."]).from(&dir).run();
        assert_eq!(output.end, End::Code(0), "{output:?}");
        lines_in_order(&output, "warning", &[b"notes/both.md"]);
        assert!(
            !holds(output.lines("warning")[0], b"left unstaged"),
            "{output:?}"
        );
        staged_blob(s, &dir, "notes/both.md", b"after\n");
        let diff = s
            .private(&dir)
            .git(["diff", "--cached", "--name-status", "-z"])
            .succeeds();
        names(&diff.stdout, b"M\0notes/both.md\0");
    });
}

#[test]
fn absent_paths_and_paths_beyond_symlinks_do_not_poison_root_add() {
    under_each_release(|s| {
        let dir = daily_edited(s, "dropped");
        write(&dir, ".gitdupe", b"notes\n.vscode\nghost\nlink/x\n");
        let outside = s.dir().join("outside");
        write(&outside, "x/f", b"outside\n");
        symlink(&outside, dir.join("link")).unwrap();
        let output = s.git(["dupe", "add", "."]).from(&dir).run();
        assert_eq!(output.end, End::Code(0), "{output:?}");
        staged_blob(s, &dir, "notes/today.md", b"today\n");
        staged_blob(s, &dir, ".env.local", b"changed\n");
        not_in_private_index(s, &dir, "link/x/f");
        not_in_private_index(s, &dir, "ghost");
        assert_eq!(fs::read(outside.join("x/f")).unwrap(), b"outside\n");
    });
}

#[test]
fn a_missing_hidden_directory_keeps_pathspecs_for_tracked_deletions() {
    under_each_release(|s| {
        let dir = daily_edited(s, "deletions");
        write(&dir, ".gitdupe", b"notes\n.vscode\ngone\n");
        for path in ["gone/a", "gone/b"] {
            write(&dir, path, b"private\n");
        }
        private_add(s, &dir, "gone");
        private_add(s, &dir, ".gitdupe");
        private_commit(s, &dir);
        fs::remove_dir_all(dir.join("gone")).unwrap();
        let output = s.git(["dupe", "add", "."]).from(&dir).run();
        assert_eq!(output.end, End::Code(0), "{output:?}");
        let diff = s
            .private(&dir)
            .git(["diff", "--cached", "--name-status", "-z"])
            .succeeds();
        for path in [b"D\0gone/a\0".as_slice(), b"D\0gone/b\0"] {
            names(&diff.stdout, path);
        }
    });
}

#[test]
fn update_and_refresh_drop_hidden_directories_with_no_tracked_files() {
    under_each_release(|s| {
        for option in ["-u", "--refresh"] {
            let dir = daily_edited(s, option);
            write(&dir, ".gitdupe", b"notes\n.vscode\nscratch\n");
            write(&dir, "scratch/x", b"untracked\n");
            let output = s.git(["dupe", "add", option, "."]).from(&dir).run();
            assert_eq!(output.end, End::Code(0), "{output:?}");
            not_in_private_index(s, &dir, "scratch/x");
            not_in_private_index(s, &dir, "notes/today.md");
            if option == "-u" {
                staged_blob(s, &dir, ".env.local", b"changed\n");
            }
        }
    });
}

#[test]
fn ignored_public_files_lose_exclusions_but_remain_unstaged_with_force() {
    under_each_release(|s| {
        let dir = daily_edited(s, "ignored-public");
        write(&dir, "notes/shared.log", b"public\n");
        let mut ignore = fs::read(dir.join(".gitignore")).unwrap();
        ignore.extend_from_slice(b"*.log\n");
        write(&dir, ".gitignore", &ignore);
        s.git(["add", "-f", ".gitignore", "notes/shared.log"])
            .from(&dir)
            .succeeds();
        s.commit_public(&dir);
        for words in [&["dupe", "add", "."][..], &["dupe", "add", "-f", "."]] {
            let output = s.git(words).from(&dir).run();
            skipped_one(&output);
            not_in_private_index(s, &dir, "notes/shared.log");
            staged_blob(s, &dir, "notes/today.md", b"today\n");
        }
    });
}

/// A literal operand's skipped path is asked about as a form's is: Git's `add` answers an
/// exclusion of an ignored path with its message and exit 1, staged or not, which is no
/// answer to the developer's words (G14, G15), while under `-f` the exclusion stays.
#[test]
fn a_directory_operand_stages_beside_a_skipped_path_the_project_ignores() {
    under_each_release(|s| {
        let dir = daily_edited(s, "ignored-public");
        write(&dir, "notes/shared.log", b"public\n");
        let mut ignore = fs::read(dir.join(".gitignore")).unwrap();
        ignore.extend_from_slice(b"*.log\n*.tmp\n");
        write(&dir, ".gitignore", &ignore);
        s.git(["add", "-f", ".gitignore", "notes/shared.log"])
            .from(&dir)
            .succeeds();
        s.commit_public(&dir);
        for (operand, content) in [
            ("notes/", &b"one\n"[..]),
            ("notes", b"two\n"),
            ("./notes", b"three\n"),
        ] {
            write(&dir, "notes/today.md", content);
            let output = s.git(["dupe", "add", operand]).from(&dir).run();
            skipped_one(&output);
            assert_eq!(output.end, End::Code(0), "{operand}: {output:?}");
            not_in_private_index(s, &dir, "notes/shared.log");
            staged_blob(s, &dir, "notes/today.md", content);
        }

        write(&dir, "notes/today.md", b"forced\n");
        let forced = s.git(["dupe", "add", "-f", "notes/"]).from(&dir).run();
        skipped_one(&forced);
        assert_eq!(forced.end, End::Code(0), "{forced:?}");
        not_in_private_index(s, &dir, "notes/shared.log");
        staged_blob(s, &dir, "notes/today.md", b"forced\n");

        // The operand's own path is never asked about: Git's answer and the hint stand.
        write(&dir, "notes/cache.tmp", b"ignored\n");
        let refused = s.git(["dupe", "add", "notes/cache.tmp"]).from(&dir).run();
        assert_eq!(refused.end, End::Code(1), "{refused:?}");
        names(&refused.stderr, b"'git dupe add -f <path>'");
    });
}

/// The publicly tracked paths below a hidden directory are too many for one command line, the
/// hidden paths few: each is left unstaged, whatever form reached it, and what is private
/// beside them is staged.
#[test]
fn exclusions_over_one_command_line_keep_every_skipped_path_unstaged() {
    under_each_release(|s| {
        let dir = daily_edited(s, "too-long");
        write(&dir, ".gitdupe", b"notes\n.vscode\nvendor\n");
        let skipped = long_named("vendor", past_one_command_line());
        for path in &skipped {
            write(&dir, path, b"public\n");
        }
        s.git(["add", "-f", "--", "vendor"]).from(&dir).succeeds();
        s.commit_public(&dir);
        write(&dir, "vendor/mine.md", b"private\n");
        for words in [
            &["dupe", "add", "."][..],
            &["dupe", "add", "-A"],
            &["dupe", "add", "-f", "."],
            &["dupe", "add", "vendor/"],
        ] {
            let trace = s.dir().join("too-long-trace");
            let (output, runs) = run_traced(s.git(words).from(&dir), &trace);
            assert_eq!(output.end, End::Code(0), "{words:?}: {output:?}");
            names_number(output.only_line("warning"), skipped.len());
            assert!(runs.of("add") <= 2, "{words:?}: {runs:?}");
            staged_blob(s, &dir, "vendor/mine.md", b"private\n");
            let vendor = s.private(&dir).git(["ls-files", "-z", "vendor"]).succeeds();
            assert_eq!(vendor.stdout, b"vendor/mine.md\0", "{words:?}");
            // Privately tracked and ignored by the project: under `.` and `-A`, the one path
            // of a second run.
            let edited = !words.contains(&"vendor/");
            let environment: &[u8] = if edited { b"changed\n" } else { b"private\n" };
            staged_blob(s, &dir, ".env.local", environment);
            s.private(&dir).git(["reset", "-q"]).succeeds();
        }
    });
}

#[test]
fn git_run_count_does_not_grow_with_privately_tracked_files() {
    under_each_release(|s| {
        let mut previous: Option<Runs> = None;
        for count in [5, 500] {
            let dir = daily_edited(s, &format!("runs-{count}"));
            // Replace daily_state's one notes file, so the directory has exactly count
            // privately tracked files, then leave today.md untracked for the add run.
            s.private(&dir).git(["rm", "notes/a.md"]).succeeds();
            fs::remove_file(dir.join("notes/today.md")).unwrap();
            for index in 0..count {
                write(&dir, &format!("notes/{index}.md"), b"private\n");
            }
            private_add(s, &dir, "notes");
            private_commit(s, &dir);
            write(&dir, "notes/today.md", b"today\n");
            let (output, runs) = run_traced(
                s.git(["dupe", "add", "."]).from(&dir),
                &s.dir().join(format!("trace-{count}")),
            );
            assert_eq!(output.end, End::Code(0), "{output:?}");
            staged_blob(s, &dir, "notes/today.md", b"today\n");
            staged_blob(s, &dir, ".env.local", b"changed\n");
            if let Some(before) = &previous {
                assert_eq!(
                    runs.count(),
                    before.count(),
                    "before: {before:?}; after: {runs:?}"
                );
            }
            previous = Some(runs);
        }
    });
}

/// Every word other than an operand reaches Git's `add` as written and in its order, before
/// `--` and the pathspecs.
#[test]
fn option_words_reach_gits_add_as_written() {
    under_each_release(|s| {
        for (index, options) in [
            &["-v", "--chmod", "+x"][..],
            &["--chmod=-x", "-Nv"],
            &["--ignore-missing", "-n", "--sparse"],
        ]
        .into_iter()
        .enumerate()
        {
            let dir = daily_edited(s, &format!("words-{index}"));
            write(&dir, "x.sh", b"echo private\n");
            let (output, runs) = run_traced(
                s.git(
                    ["dupe", "add"]
                        .into_iter()
                        .chain(options.iter().copied())
                        .chain(["x.sh"]),
                )
                .from(&dir),
                &s.dir().join(format!("words-{index}.trace")),
            );
            assert_eq!(output.end, End::Code(0), "{output:?}");
            let own = runs.own();
            let adds: Vec<&Vec<Vec<u8>>> = own
                .words()
                .iter()
                .zip(own.commands())
                .filter(|(_, command)| *command == b"add")
                .map(|(words, _)| words)
                .collect();
            assert_eq!(adds.len(), 1, "{runs:?}");
            let words = adds[0];
            let command = words.iter().position(|word| word == b"add").unwrap();
            let end = words.iter().position(|word| word == b"--").unwrap();
            let given: Vec<&[u8]> = options.iter().map(|word| word.as_bytes()).collect();
            let passed: Vec<&[u8]> = words[command + 1..end].iter().map(Vec::as_slice).collect();
            assert_eq!(passed, given, "{runs:?}");
        }
    });
}

/// A private sparse checkout omitting a negating `notes/.gitignore` (`!keep.dat` over
/// root `*.dat`) still keeps a skipped publicly tracked `notes/keep.dat` out of the
/// private index and committed tree across `add .`, `add -A`, `add notes/`, `stage .`,
/// and `add -f notes/` (G14, F6).
#[test]
fn private_sparse_negating_gitignore_keeps_skipped_public_file_unstaged() {
    under_each_release(|s| {
        for (index, words) in [
            &["dupe", "add", "."][..],
            &["dupe", "add", "-A"],
            &["dupe", "add", "notes/"],
            &["dupe", "stage", "."],
            &["dupe", "add", "-f", "notes/"],
        ]
        .into_iter()
        .enumerate()
        {
            let dir = s.dir().join(format!("private-sparse-{index}"));
            s.attached_project(&dir);
            s.git(["switch", "-qc", "team"]).from(&dir).succeeds();
            write(&dir, "notes/keep.dat", b"public\n");
            s.git(["add", "notes/keep.dat"]).from(&dir).succeeds();
            write(&dir, ".gitignore", b"*.dat\n");
            s.git(["add", ".gitignore"]).from(&dir).succeeds();
            s.commit_public(&dir);
            s.git(["switch", "-q", "main"]).from(&dir).succeeds();

            write(&dir, "notes/a.md", b"first\n");
            write(&dir, "notes/.gitignore", b"!keep.dat\n");
            s.git(["dupe", "add", "notes/"]).from(&dir).succeeds();
            private_commit(s, &dir);
            s.git([
                "dupe",
                "sparse-checkout",
                "set",
                "--no-cone",
                "/*",
                "!/notes/.gitignore",
            ])
            .from(&dir)
            .succeeds();
            assert!(!dir.join("notes/.gitignore").exists());

            s.git(["switch", "-q", "team"]).from(&dir).succeeds();
            write(&dir, "notes/a.md", b"second\n");
            let public_before = s.git(["ls-files", "--stage", "-z"]).from(&dir).succeeds();

            let output = s.git(words).from(&dir).run();
            skipped_one(&output);
            let diff = s
                .private(&dir)
                .git(["diff", "--cached", "--name-status", "-z"])
                .succeeds();
            assert_eq!(diff.stdout, b"M\0notes/a.md\0", "{words:?}: {diff:?}");
            staged_blob(s, &dir, "notes/a.md", b"second\n");
            not_in_private_index(s, &dir, "notes/keep.dat");
            let public_after = s.git(["ls-files", "--stage", "-z"]).from(&dir).succeeds();
            assert_eq!(public_after.stdout, public_before.stdout, "{words:?}");

            private_commit(s, &dir);
            let tree = s
                .private(&dir)
                .git(["ls-tree", "-r", "--name-only", "-z", "HEAD"])
                .succeeds();
            let committed: Vec<&[u8]> = tree
                .stdout
                .split(|&byte| byte == 0)
                .filter(|entry| !entry.is_empty())
                .collect();
            assert!(committed.contains(&b"notes/a.md".as_slice()), "{tree:?}");
            assert!(
                !committed.contains(&b"notes/keep.dat".as_slice()),
                "{tree:?}"
            );
        }
    });
}

/// An untracked hidden directory ignored by `--no-index` but re-included by a private
/// sparse checkout's off-disk `.gitignore` keeps its form pathspec and stages without `-f`
/// (G15).
#[test]
fn private_sparse_negating_gitignore_stages_re_included_untracked_hidden_dir() {
    under_each_release(|s| {
        for (index, words) in [
            &["dupe", "add", "."][..],
            &["dupe", "add", "./"],
            &["dupe", "stage", "."],
        ]
        .into_iter()
        .enumerate()
        {
            let dir = s.dir().join(format!("sparse-form-{index}"));
            s.attached_project(&dir);
            write(&dir, ".gitignore", b"box/\n");
            s.git(["add", ".gitignore"]).from(&dir).succeeds();
            s.commit_public(&dir);

            write(&dir, "sub/.gitignore", b"!box/\n");
            s.git(["dupe", "add", "sub/.gitignore"])
                .from(&dir)
                .succeeds();
            s.git(["dupe", "hide", "sub/box"]).from(&dir).succeeds();
            private_commit(s, &dir);
            s.git([
                "dupe",
                "sparse-checkout",
                "set",
                "--no-cone",
                "/*",
                "!/sub/.gitignore",
            ])
            .from(&dir)
            .succeeds();
            assert!(!dir.join("sub/.gitignore").exists());

            write(&dir, "sub/box/draft.md", b"private\n");
            let output = s.git(words).from(&dir.join("sub/box")).run();
            assert_eq!(output.end, End::Code(0), "{words:?}: {output:?}");
            staged_blob(s, &dir, "sub/box/draft.md", b"private\n");
        }
    });
}

/// Index-aware confirmation keeps both boundaries: an ignored hidden directory holding a
/// privately tracked file moves to the `-u` second run without failing exit 1, and a
/// `--no-index`-ignored skipped path with a privately tracked file strictly below it keeps
/// its exclusion even when an off-disk `.gitignore` negates it (G13, G14, G15).
#[test]
fn tracked_below_boundaries_hold_in_private_ignore_confirmation() {
    under_each_release(|s| {
        let dir = s.dir().join("tracked-below");
        s.attached_project(&dir);
        s.git(["switch", "-qc", "team"]).from(&dir).succeeds();
        write(&dir, "notes/box.box", b"public\n");
        write(&dir, ".gitignore", b"*.box\nignored_dir/\n");
        s.git(["add", "-f", ".gitignore", "notes/box.box"])
            .from(&dir)
            .succeeds();
        s.commit_public(&dir);
        s.git(["switch", "-q", "main"]).from(&dir).succeeds();

        write(&dir, "notes/a.md", b"first\n");
        write(&dir, "notes/.gitignore", b"!box.box\n");
        write(&dir, "notes/box.box/priv.md", b"private-below\n");
        write(&dir, "ignored_dir/tracked.md", b"before\n");
        s.git(["dupe", "add", "-f", "notes/", "ignored_dir/"])
            .from(&dir)
            .succeeds();
        private_commit(s, &dir);
        s.git([
            "dupe",
            "sparse-checkout",
            "set",
            "--no-cone",
            "/*",
            "!/notes/.gitignore",
        ])
        .from(&dir)
        .succeeds();
        assert!(!dir.join("notes/.gitignore").exists());

        // Bring public `notes/box.box` into the public index without clobbering disk.
        s.git(["read-tree", "team"]).from(&dir).succeeds();
        write(&dir, ".gitignore", b"*.box\nignored_dir/\n");
        write(&dir, "notes/a.md", b"second\n");
        write(&dir, "notes/box.box/extra.txt", b"under-skipped\n");
        write(&dir, "ignored_dir/tracked.md", b"after\n");
        write(&dir, "ignored_dir/untracked.txt", b"ignored\n");

        let output = s.git(["dupe", "add", "."]).from(&dir).run();
        skipped_one(&output);
        staged_blob(s, &dir, "notes/a.md", b"second\n");
        staged_blob(s, &dir, "ignored_dir/tracked.md", b"after\n");
        not_in_private_index(s, &dir, "ignored_dir/untracked.txt");
        not_in_private_index(s, &dir, "notes/box.box");
        not_in_private_index(s, &dir, "notes/box.box/extra.txt");
    });
}

/// A skipped public path strictly below a `160000` private submodule entry gets no
/// exclusion pathspec, so `add .`, `add -A`, and `add -f .` do not fail exit 128 and still
/// stage sibling private files while leaving the public path unstaged (G13, G14).
#[test]
fn skipped_path_below_private_submodule_drops_exclusion_even_with_force() {
    under_each_release(|s| {
        let dir = daily_edited(s, "private-gitlink");
        let head = String::from_utf8(s.private(&dir).git(["rev-parse", "HEAD"]).succeeds().stdout)
            .unwrap();
        let oid = head.trim();
        write(&dir, "sub/public.txt", b"public\n");
        s.git(["add", "sub/public.txt"]).from(&dir).succeeds();
        s.commit_public(&dir);
        s.private(&dir)
            .git([
                "update-index",
                "--add",
                "--cacheinfo",
                &format!("160000,{oid},sub"),
            ])
            .succeeds();
        private_commit(s, &dir);

        for words in [
            &["dupe", "add", "."][..],
            &["dupe", "add", "-A"],
            &["dupe", "add", "-f", "."],
        ] {
            write(&dir, "notes/today.md", b"today\n");
            let output = s.git(words).from(&dir).run();
            skipped_one(&output);
            staged_blob(s, &dir, "notes/today.md", b"today\n");
            not_in_private_index(s, &dir, "sub/public.txt");
            s.private(&dir).git(["reset", "-q"]).succeeds();
        }
    });
}
