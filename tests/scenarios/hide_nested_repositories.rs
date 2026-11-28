//! `git dupe hide` and `git dupe add` refuse any operand strictly below a directory
//! holding a `.git` entry (a nested repository, as G12 and G16 count one), naming the
//! outermost such directory, distinguishing a public submodule checkout from a publicly
//! tracked path and from an untracked nested repository, writing nothing, and still
//! settling the managed region (G6, G11, G13, G22, G25, R3).

use std::ffi::OsStr;
use std::fs;
use std::path::Path;

use crate::harness::{
    End, Scenario, gitdupe_written_and_staged, holds, lines_in_order, names, region_rules,
    run_traced, symlink, under_each_release, write,
};

fn add_public_submodule(s: &Scenario, root: &Path, path: &str) {
    let library = s
        .dir()
        .join(format!("sub-source-{}", path.replace('/', "-")));
    s.repository(&library);
    s.git([
        OsStr::new("-c"),
        OsStr::new("protocol.file.allow=always"),
        OsStr::new("submodule"),
        OsStr::new("add"),
        OsStr::new("-q"),
        library.as_os_str(),
        OsStr::new(path),
    ])
    .from(root)
    .succeeds();
    s.commit_public(root);
}

#[test]
fn hide_and_add_refuse_paths_inside_submodule_and_untracked_nested_repo_before_writing() {
    under_each_release(|s| {
        let dir = s.dir().join("project");
        s.attached_project(&dir);
        add_public_submodule(s, &dir, "vendor/sub");
        write(&dir, "vendor/sub/drafts/a.md", b"in submodule\n");

        let nested = dir.join("scratch/nested");
        s.repository(&nested);
        write(&dir, "scratch/nested/drafts/a.md", b"in nested\n");
        write(&dir, "ok_dir/a.md", b"ok\n");

        for (base, is_submodule) in [("vendor/sub", true), ("scratch/nested", false)] {
            let dir_operand = format!("{base}/drafts");
            let file_operand = format!("{base}/drafts/a.md");
            let missing_operand = format!("{base}/missing/note.md");
            let cases: Vec<Vec<&str>> = vec![
                vec!["hide", &dir_operand],
                vec!["hide", &file_operand],
                vec!["hide", &missing_operand],
                vec!["hide", "ok_dir/", &dir_operand],
                vec!["add", &dir_operand],
                vec!["add", &file_operand],
                vec!["add", &missing_operand],
                vec!["add", "-n", &dir_operand],
                vec!["add", "-u", &dir_operand],
                vec!["add", "ok_dir/", &dir_operand],
            ];
            for words in cases {
                let before_gitdupe = fs::read(dir.join(".gitdupe")).ok();
                let before_private = s
                    .private(&dir)
                    .git(["ls-files", "--stage", "-z"])
                    .succeeds()
                    .stdout;
                let before_public = s
                    .git(["ls-files", "--stage", "-z"])
                    .from(&dir)
                    .succeeds()
                    .stdout;

                let output = s
                    .git(["dupe"].into_iter().chain(words.iter().copied()))
                    .from(&dir)
                    .run();
                assert_eq!(output.end, End::Code(128), "{words:?}: {output:?}");
                assert!(output.stdout.is_empty(), "{words:?}: {output:?}");
                assert!(output.lines("hint").is_empty(), "{words:?}: {output:?}");
                let fatal = output.only_line("fatal");
                names(fatal, base.as_bytes());
                if is_submodule {
                    names(fatal, b"submodule");
                    assert!(
                        !holds(fatal, b"git dupe init"),
                        "{words:?}: must not offer attaching inside a submodule: {output:?}"
                    );
                } else {
                    assert!(
                        !holds(fatal, b"submodule"),
                        "{words:?}: untracked nested repo is not a submodule: {output:?}"
                    );
                    names(fatal, b"git dupe init");
                }
                assert_eq!(
                    fs::read(dir.join(".gitdupe")).ok(),
                    before_gitdupe,
                    "{words:?}"
                );
                assert_eq!(
                    s.private(&dir)
                        .git(["ls-files", "--stage", "-z"])
                        .succeeds()
                        .stdout,
                    before_private,
                    "{words:?}"
                );
                assert_eq!(
                    s.git(["ls-files", "--stage", "-z"])
                        .from(&dir)
                        .succeeds()
                        .stdout,
                    before_public,
                    "{words:?}"
                );
            }
        }
    });
}

#[test]
fn nested_repo_refusals_still_settle_and_keep_a_single_public_listing() {
    under_each_release(|s| {
        let dir = s.dir().join("settle");
        s.attached_project(&dir);
        add_public_submodule(s, &dir, "vendor/sub");
        write(&dir, "vendor/sub/drafts/a.md", b"in submodule\n");
        write(&dir, "ok_dir/a.md", b"ok\n");

        for (index, words) in [
            vec!["hide", "vendor/sub/drafts"],
            vec!["add", "ok_dir/", "vendor/sub/drafts"],
        ]
        .into_iter()
        .enumerate()
        {
            let marker = format!("pending-{index}");
            write(&dir, ".gitdupe", format!("{marker}\n").as_bytes());
            assert!(
                !region_rules(&dir)
                    .iter()
                    .any(|rule| rule == format!("/{marker}").as_bytes()),
                "region must start stale before {words:?}"
            );
            let (output, runs) = run_traced(
                s.git(["dupe"].into_iter().chain(words.iter().copied()))
                    .from(&dir),
                &s.dir().join(format!("trace-{index}")),
            );
            assert_eq!(output.end, End::Code(128), "{words:?}: {output:?}");
            names(output.only_line("fatal"), b"vendor/sub");
            // Settle updated `.git/info/exclude` despite the refusal (G6, R3).
            assert!(
                region_rules(&dir)
                    .iter()
                    .any(|rule| rule == format!("/{marker}").as_bytes()),
                "region was not settled after {words:?}: {:?}",
                region_rules(&dir)
            );
            // Fixed Git runs: locate rev-parse, handler private ls-files, handler one
            // public ls-files --stage, then settle's private ls-files, public ls-files,
            // and check-ignore (G22).
            let own = runs.own();
            assert_eq!(
                own.commands(),
                [
                    b"rev-parse".as_slice(),
                    b"ls-files",
                    b"ls-files",
                    b"ls-files",
                    b"ls-files",
                    b"check-ignore",
                ],
                "{words:?}: {own:?}"
            );
        }
    });
}

#[test]
fn outermost_nested_repo_wins_and_tracked_file_replaced_by_nested_repo_never_offers_attach() {
    under_each_release(|s| {
        let dir = s.dir().join("edge");
        s.attached_project(&dir);

        // Nested repository inside a nested repository: outermost directory is named.
        s.repository(&dir.join("outer"));
        s.repository(&dir.join("outer/inner"));
        write(&dir, "outer/inner/drafts/a.md", b"deep\n");
        for words in [
            ["dupe", "hide", "outer/inner/drafts"],
            ["dupe", "add", "outer/inner/drafts"],
        ] {
            let output = s.git(words).from(&dir).run();
            assert_eq!(output.end, End::Code(128), "{words:?}: {output:?}");
            let fatal = output.only_line("fatal");
            names(fatal, b"outer");
            assert!(
                !holds(fatal, b"inside the nested repository outer/inner"),
                "{words:?}: should name outermost outer: {output:?}"
            );
        }

        // A `100644` publicly tracked file replaced on disk by a nested repository:
        // refused naming it, never called a submodule, never offering `git dupe init`.
        write(&dir, "vendor/replaced", b"tracked file\n");
        s.git(["add", "vendor/replaced"]).from(&dir).succeeds();
        s.commit_public(&dir);
        fs::remove_file(dir.join("vendor/replaced")).unwrap();
        s.repository(&dir.join("vendor/replaced"));
        write(&dir, "vendor/replaced/drafts/a.md", b"draft\n");
        for words in [
            ["dupe", "hide", "vendor/replaced/drafts"],
            ["dupe", "add", "vendor/replaced/drafts"],
        ] {
            let output = s.git(words).from(&dir).run();
            assert_eq!(output.end, End::Code(128), "{words:?}: {output:?}");
            let fatal = output.only_line("fatal");
            names(fatal, b"vendor/replaced");
            assert!(!holds(fatal, b"submodule"), "{words:?}: {output:?}");
            assert!(!holds(fatal, b"git dupe init"), "{words:?}: {output:?}");
            names(fatal, b"project's Git tracks");
        }

        // An untracked nested checkout whose `.git` is a file (`--separate-git-dir`):
        // G4 forbids `git dupe init` there, so the refusal must not offer `git dupe init`.
        let separate_git_dir = s.dir().join("separate.git");
        let separate_work = dir.join("scratch/separate");
        s.git([
            OsStr::new("init"),
            OsStr::new("-q"),
            OsStr::new("--separate-git-dir"),
            separate_git_dir.as_os_str(),
            separate_work.as_os_str(),
        ])
        .succeeds();
        write(&dir, "scratch/separate/drafts/a.md", b"separate\n");
        for words in [
            ["dupe", "hide", "scratch/separate/drafts"],
            ["dupe", "add", "scratch/separate/drafts"],
        ] {
            let output = s.git(words).from(&dir).run();
            assert_eq!(output.end, End::Code(128), "{words:?}: {output:?}");
            let fatal = output.only_line("fatal");
            names(fatal, b"scratch/separate");
            assert!(!holds(fatal, b"submodule"), "{words:?}: {output:?}");
            assert!(!holds(fatal, b"git dupe init"), "{words:?}: {output:?}");
            names(fatal, b"hide scratch/separate itself");
        }
    });
}

#[test]
fn hiding_untracked_nested_repo_itself_works_and_symlink_ancestors_are_not_followed() {
    under_each_release(|s| {
        let dir = s.dir().join("self-and-link");
        s.attached_project(&dir);
        s.repository(&dir.join("scratch/nested-repo"));
        write(&dir, "scratch/nested-repo/file.txt", b"inside\n");

        // Hiding the untracked nested repository directory itself continues to work.
        let output = s
            .git(["dupe", "hide", "scratch/nested-repo"])
            .from(&dir)
            .run();
        assert_eq!(output.end, End::Code(0), "{output:?}");
        lines_in_order(&output, "hint", &[b"scratch/nested-repo"]);
        gitdupe_written_and_staged(s, &dir, b"scratch/nested-repo\n");
        assert_eq!(
            region_rules(&dir),
            [b"/.gitdupe".as_slice(), b"/scratch/nested-repo"]
        );
        assert!(
            s.git(["status", "--porcelain"])
                .from(&dir)
                .succeeds()
                .stdout
                .is_empty()
        );

        // A symbolic link pointing to a directory holding `.git` is never followed by
        // the ancestor check, so `link/drafts` is not refused as inside a nested repo.
        let target = s.dir().join("external-repo");
        s.repository(&target);
        write(&target, "drafts/a.md", b"through link\n");
        symlink(&target, dir.join("link")).unwrap();
        let linked = s.git(["dupe", "hide", "link/drafts"]).from(&dir).run();
        assert_eq!(linked.end, End::Code(0), "{linked:?}");
        assert!(linked.lines("fatal").is_empty(), "{linked:?}");
        gitdupe_written_and_staged(s, &dir, b"scratch/nested-repo\nlink/drafts\n");
    });
}
