//! What `git dupe clean -X` does where Git enters a directory git-dupe's bytes do not name:
//! a hidden directory spelled in another ASCII case on a volume that equates spellings, and
//! a junction on Windows (G16, the sixth and seventh limits, S4, S18, S24). Git enters a
//! directory under which the index holds a path, in any spelling, so that a pattern
//! keeping the directory out would make everything below it ignored; the listing is asked
//! in every spelling of its case, and one entry it reaches that way alone keeps no
//! directory out at all.

use std::fs;
use std::path::{Path, PathBuf};

use crate::harness::{
    End, Output, Scenario, Tree, changed_since, equates_spellings, holds, junction, names,
    private_add, report, symlink, under_each_release, word, write,
};

/// Whether the volume this scenario needs is absent here, which it then reports.
fn no_such_volume(s: &Scenario) -> bool {
    if word() == "linux" {
        report(
            "clean_case_spellings unavailable: it checks a volume that equates spellings, on \
             macOS and on Windows alone",
        );
        return true;
    }
    if !equates_spellings(s.dir()) {
        report(
            "clean_case_spellings unavailable: the scenarios' directory distinguishes case, \
             where macOS's default volume and NTFS do not",
        );
        return true;
    }
    false
}

/// A project that ignores `*.log`, hiding `notes` before anything stands at it. On a volume
/// that equates spellings `Notes` is then that directory, whatever the path's own spelling.
fn hiding_notes(s: &Scenario, name: &str) -> PathBuf {
    let root = s.dir().join(name);
    s.attached_project(&root);
    write(
        &root,
        ".gitignore",
        b".env.local\n.vscode/\nbuild/\n*.log\n",
    );
    s.git(["add", "--", ".gitignore"]).from(&root).succeeds();
    s.commit_public(&root);
    s.git(["dupe", "hide", "notes"]).from(&root).succeeds();
    root
}

/// `path` made public with `-f`, as a file reaches a hidden directory's other spelling.
fn public_file(s: &Scenario, root: &Path, path: &str) {
    write(root, path, b"public\n");
    s.git(["add", "-f", "--", path]).from(root).succeeds();
    s.commit_public(root);
}

/// `git dupe clean WORDS` from the root, exit 0 and no `warning:`.
fn cleaned(s: &Scenario, root: &Path, words: &[&str]) -> Output {
    let command = ["dupe", "clean"].iter().chain(words);
    let output = s.git(command).from(root).run();
    assert_eq!(output.end, End::Code(0), "{words:?}: {output:?}");
    assert!(output.lines("warning").is_empty(), "{words:?}: {output:?}");
    output
}

fn stands(root: &Path, path: &str, content: &[u8], words: &[&str]) {
    let read = fs::read(root.join(path));
    assert_eq!(
        read.ok().as_deref(),
        Some(content),
        "{path} after {words:?}"
    );
}

fn gone(root: &Path, path: &str, words: &[&str]) {
    assert!(!root.join(path).exists(), "{path} after {words:?}");
}

#[test]
fn a_hidden_directory_the_project_tracks_a_file_in_under_another_spelling_keeps_its_files() {
    under_each_release(|s| {
        if no_such_volume(s) {
            return;
        }
        let root = hiding_notes(s, "project");
        public_file(s, &root, "Notes/README.md");
        write(&root, "Notes/draft.md", b"draft\n");

        let asked = cleaned(s, &root, &["-nX"]);
        assert!(
            !holds(&asked.stdout.to_ascii_lowercase(), b"notes"),
            "{asked:?}"
        );
        for words in [
            &["-fX"][..],
            &["-fx"],
            &["-fdX"],
            &["-fdx"],
            &["-fX", "--", "Notes"],
            &["-fx", "--", "Notes/draft.md"],
        ] {
            cleaned(s, &root, words);
            stands(&root, "Notes/draft.md", b"draft\n", words);
            stands(&root, "Notes/README.md", b"public\n", words);
        }

        // A staged file edited afterwards keeps the edit.
        let staged = s.git(["dupe", "add", "--", "Notes/draft.md"]);
        staged.from(&root).succeeds();
        write(&root, "Notes/draft.md", b"edited\n");
        cleaned(s, &root, &["-fX"]);
        stands(&root, "Notes/draft.md", b"edited\n", &["-fX"]);
    });
}

#[test]
fn everything_below_the_directory_is_spared_and_what_lies_elsewhere_is_not() {
    under_each_release(|s| {
        if no_such_volume(s) {
            return;
        }
        let root = hiding_notes(s, "project");
        public_file(s, &root, "Notes/README.md");
        write(&root, "Notes/draft.md", b"draft\n");
        write(&root, "Notes/junk.log", b"ignored\n");
        write(&root, "out.log", b"ignored\n");

        let words = &["-fX"];
        cleaned(s, &root, words);
        gone(&root, "out.log", words);
        for (path, content) in [
            ("Notes/draft.md", &b"draft\n"[..]),
            ("Notes/junk.log", b"ignored\n"),
            ("Notes/README.md", b"public\n"),
        ] {
            stands(&root, path, content, words);
        }
    });
}

/// One entry reached through its case withholds the pattern from every spared path: the
/// bytes cannot say which directory it lies under, and a build that saw `other/README.md`
/// covered by its bytes and kept the pattern would lose `Notes/draft.md`.
#[test]
fn one_entry_reached_through_its_case_keeps_no_directory_out_at_all() {
    under_each_release(|s| {
        if no_such_volume(s) {
            return;
        }
        let root = hiding_notes(s, "project");
        s.git(["dupe", "hide", "other"]).from(&root).succeeds();
        public_file(s, &root, "Notes/README.md");
        public_file(s, &root, "other/README.md");
        write(&root, "Notes/draft.md", b"draft\n");
        write(&root, "other/draft.md", b"draft\n");

        let words = &["-fX"];
        cleaned(s, &root, words);
        for path in ["Notes/draft.md", "other/draft.md"] {
            stands(&root, path, b"draft\n", words);
        }
    });
}

/// A directory holding a `.git` entry above the hidden directory, under which the project
/// tracks the path in another spelling: the listing is asked about that ancestor too, and
/// what it names through the ancestor's bytes still reaches the hidden directory.
#[test]
fn an_ancestor_holding_a_git_entry_hides_no_entry_reached_through_its_case() {
    under_each_release(|s| {
        if no_such_volume(s) {
            return;
        }
        let root = hiding_notes(s, "project");
        s.git(["dupe", "hide", "outer/notes"])
            .from(&root)
            .succeeds();
        fs::create_dir_all(root.join("outer/.git")).unwrap();
        public_file(s, &root, "outer/Notes/README");
        write(&root, "outer/Notes/private", b"private\n");

        let words = &["-fX"];
        cleaned(s, &root, words);
        stands(&root, "outer/Notes/private", b"private\n", words);
    });
}

/// G16's corner, on a volume of any kind: while the project tracks a path that, read
/// without regard to its case, lies at or below a hidden directory, a directory at a hidden
/// path is no one entry to Git, so that the ignored file beside it in a directory no rule
/// names goes where plain `git clean -X` keeps it. Where spellings are told apart `Notes`
/// is another directory, which the listing names the same way.
#[test]
fn an_entry_reached_through_its_case_gives_up_the_directory_kept_whole_beside_a_hidden_one() {
    under_each_release(|s| {
        let root = hiding_notes(s, "project");
        s.git(["dupe", "hide", "tmp/notes"]).from(&root).succeeds();
        write(&root, "notes/draft.md", b"draft\n");
        write(&root, "tmp/notes/secret", b"secret\n");
        write(&root, "tmp/junk.log", b"ignored\n");

        let words = &["-fX"];
        cleaned(s, &root, words);
        stands(&root, "tmp/junk.log", b"ignored\n", words);

        public_file(s, &root, "Notes/README.md");
        cleaned(s, &root, words);
        gone(&root, "tmp/junk.log", words);
        stands(&root, "tmp/notes/secret", b"secret\n", words);
        stands(&root, "notes/draft.md", b"draft\n", words);
        stands(&root, "Notes/README.md", b"public\n", words);
    });
}

/// A junction at a hidden path, under which the index holds a path: `lstat` calls it a link
/// and Git walks it (S24), so the listing is asked about it as about a directory.
#[test]
fn a_junction_at_a_hidden_path_keeps_what_stands_in_it() {
    under_each_release(|s| {
        if word() != "windows" {
            report("clean_case_spellings unavailable: it checks a junction, on Windows alone");
            return;
        }
        let root = s.dir().join("project");
        s.attached_project(&root);
        s.git(["dupe", "hide", "notes", "backing"])
            .from(&root)
            .succeeds();
        write(&root, "backing/draft.md", b"draft\n");
        write(&root, "backing/README.md", b"public\n");
        junction(&root.join("backing"), &root.join("notes"));
        let forced = s.git(["add", "-f", "--", "notes/README.md"]);
        forced.from(&root).succeeds();
        write(&root, "scratch.txt", b"scratch\n");

        for words in [&["-fX"][..], &["-fdX"], &["-fx"], &["-fdx"]] {
            cleaned(s, &root, words);
            stands(&root, "backing/draft.md", b"draft\n", words);
            stands(&root, "backing/README.md", b"public\n", words);
        }
        // Removed here, because no cleanup of the scenario's directory may walk it.
        fs::remove_dir(root.join("notes")).unwrap();
    });
}

/// A symbolic link at a hidden path, not above one: Git's `clean` does not enter it, and the
/// listing's answer for it changes nothing that stands (G16).
#[test]
fn a_symbolic_link_at_a_hidden_path_is_kept_with_what_it_leads_to() {
    under_each_release(|s| {
        let root = s.dir().join("project");
        s.attached_project(&root);
        s.git(["dupe", "hide", "notes", "backing"])
            .from(&root)
            .succeeds();
        write(&root, "backing/draft.md", b"draft\n");
        private_add(s, &root, "backing/draft.md");
        public_file(s, &root, "backing/README.md");
        symlink("backing", root.join("notes")).unwrap();

        for words in [&["-fX"][..], &["-fdX"]] {
            cleaned(s, &root, words);
            let link = fs::symlink_metadata(root.join("notes"));
            assert!(link.unwrap().file_type().is_symlink(), "after {words:?}");
            stands(&root, "backing/draft.md", b"draft\n", words);
            stands(&root, "backing/README.md", b"public\n", words);
        }
    });
}

/// Multi-spelling hidden directories (`tree/Hidden` beside `tree/hidden`) and a nested
/// repository matched by ASCII case alongside another hidden directory (`Repo/.git` beside
/// `repo/b`) are `case-reached` under `clean -fX` when the index tracks a file under one
/// spelling: no hidden directory receives `-e '<rule>/'`, so on a case-insensitive volume
/// `tree/Hidden/private` survives and on every volume an ignored sibling beside an
/// unrelated hidden directory (`tmp/junk.log`) is removed (G16, `Holds/G16`).
#[test]
fn multi_spelling_hidden_directories_and_nested_repo_are_case_reached_under_clean_x() {
    under_each_release(|s| {
        // Case 1: Two ASCII-case spellings of a hidden directory (`tree/Hidden`, `tree/hidden`)
        // with `tree/Hidden/public` tracked and `tree/Hidden/private` untracked.
        let root = s.dir().join("multi-spelling");
        s.attached_project(&root);
        write(&root, ".gitignore", b"*.log\n");
        s.git(["add", "--", ".gitignore"]).from(&root).succeeds();
        s.commit_public(&root);
        write(&root, "tree/Hidden/private", b"private\n");
        write(&root, "tree/hidden/other", b"other\n");
        write(&root, "tmp/notes/secret", b"secret\n");
        write(&root, "tmp/junk.log", b"ignored\n");
        write(&root, ".gitdupe", b"tree/Hidden\ntree/hidden\ntmp/notes\n");
        s.git(["dupe", "status"]).from(&root).succeeds();
        public_file(s, &root, "tree/Hidden/public");

        cleaned(s, &root, &["-fX"]);
        stands(&root, "tree/Hidden/private", b"private\n", &["-fX"]);
        stands(&root, "tree/Hidden/public", b"public\n", &["-fX"]);
        stands(&root, "tmp/notes/secret", b"secret\n", &["-fX"]);
        gone(&root, "tmp/junk.log", &["-fX"]);

        // Case 2: Untracked nested repository `Repo/.git` above `Repo/a` beside `repo/b`
        // (hidden directory holding tracked `repo/b/public`).
        let nested = s.dir().join("nested-case-reached");
        s.attached_project(&nested);
        write(&nested, ".gitignore", b"*.log\n");
        s.git(["add", "--", ".gitignore"]).from(&nested).succeeds();
        s.commit_public(&nested);
        fs::create_dir_all(nested.join("Repo/.git")).unwrap();
        write(&nested, "Repo/a", b"nested-private\n");
        write(&nested, "repo/b/private", b"b-private\n");
        write(&nested, "tmp/notes/secret", b"secret\n");
        write(&nested, "tmp/junk.log", b"ignored\n");
        write(&nested, ".gitdupe", b"Repo/a\nrepo/b\ntmp/notes\n");
        s.git(["dupe", "status"]).from(&nested).succeeds();
        public_file(s, &nested, "repo/b/public");

        cleaned(s, &nested, &["-fX"]);
        stands(&nested, "Repo/a", b"nested-private\n", &["-fX"]);
        stands(&nested, "repo/b/private", b"b-private\n", &["-fX"]);
        stands(&nested, "repo/b/public", b"public\n", &["-fX"]);
        stands(&nested, "tmp/notes/secret", b"secret\n", &["-fX"]);
        gone(&nested, "tmp/junk.log", &["-fX"]);
    });
}

/// On a case-insensitive volume (macOS APFS, Windows NTFS), `clean -X` refuses exit 128
/// deleting nothing when an ancestor directory stands on disk in another spelling than the
/// hidden path's directory and a tracked `.gitignore` matching it in ASCII case lacks a
/// readable regular file on disk — in both the positive (`Tree/.gitignore` with `.gitdupe`
/// `tree/build/keep`) and reverse (`a/.gitignore` with on-disk `A/cache/`) directions, for
/// a live symlink at `Tree/.gitignore`, and on macOS APFS for a decomposed NFD directory on
/// disk (`Cafe\u{0301}`) under NFC `Caf\u{00e9}/.gitignore` (G16, G22, S4, S5).
#[test]
fn case_variant_sparse_gitignore_refuses_clean_x_on_case_insensitive_volume() {
    under_each_release(|s| {
        if no_such_volume(s) {
            return;
        }
        let assert_refused = |output: &Output, ancestor: &[u8], ignore: &[u8], ctx: &str| {
            assert_eq!(output.end, End::Code(128), "{ctx}: {output:?}");
            assert!(output.stdout.is_empty(), "{ctx}: {output:?}");
            let fatals = output.lines("fatal");
            assert_eq!(fatals.len(), 1, "{ctx}: {output:?}");
            let line = fatals[0];
            names(line, ancestor);
            names(line, ignore);
            assert!(
                !holds(line, b"reapply") && !holds(line, b"sparse-checkout"),
                "{ctx}: {output:?}"
            );
        };

        // Case 1: Positive off-disk `Tree/.gitignore` (`/build/`), on-disk `Tree/build/`,
        // `.gitdupe` lists `tree/build/keep` (indexed ancestor: no tracked file under build).
        let pos = s.dir().join("case-pos");
        s.attached_repository(&pos);
        write(&pos, "src/app.txt", b"app\n");
        write(&pos, "Tree/.gitignore", b"/build/\n");
        s.git(["add", "--", "src/app.txt", "Tree/.gitignore"])
            .from(&pos)
            .succeeds();
        s.commit_public(&pos);
        s.git(["sparse-checkout", "init", "--cone"])
            .from(&pos)
            .succeeds();
        s.git(["sparse-checkout", "set", "src"])
            .from(&pos)
            .succeeds();
        write(&pos, "Tree/build/keep", b"private\n");
        write(&pos, "Tree/build/out.tmp", b"ignored\n");
        write(&pos, ".gitdupe", b"tree/build/keep\n");
        s.git(["dupe", "status"]).from(&pos).succeeds();

        let before = Tree::working(&pos);
        for flags in ["-ndX", "-fdX", "-fX"] {
            let output = s.git(["dupe", "clean", flags]).from(&pos).run();
            assert_refused(&output, b"tree/build", b"Tree/.gitignore", flags);
            assert!(changed_since(&before, &pos).is_empty(), "{flags}");
        }
        stands(&pos, "Tree/build/keep", b"private\n", &["-fdX"]);

        // Live symlink at `Tree/.gitignore` also refuses (Git uses O_NOFOLLOW).
        write(&pos, "Tree/rules", b"*.other\n");
        symlink("rules", pos.join("Tree/.gitignore")).unwrap();
        let output = s.git(["dupe", "clean", "-fdX"]).from(&pos).run();
        assert_refused(&output, b"tree/build", b"Tree/.gitignore", "live-symlink");
        stands(&pos, "Tree/build/keep", b"private\n", &["-fdX"]);

        // Control: readable regular file at `Tree/.gitignore` succeeds selectively.
        fs::remove_file(pos.join("Tree/.gitignore")).unwrap();
        write(&pos, "Tree/.gitignore", b"/build/\n");
        cleaned(s, &pos, &["-fdX"]);
        stands(&pos, "Tree/build/keep", b"private\n", &["-fdX"]);
        gone(&pos, "Tree/build/out.tmp", &["-fdX"]);

        // Case 2: Reverse case — off-disk `a/.gitignore` (`/cache`), on-disk `A/cache/`,
        // `.gitdupe` lists `a/cache/private`, unignored `A/cache/visible` beside it.
        let rev = s.dir().join("case-rev");
        s.attached_repository(&rev);
        write(&rev, "src/app.txt", b"app\n");
        write(&rev, "a/.gitignore", b"/cache\n");
        s.git(["add", "--", "src/app.txt", "a/.gitignore"])
            .from(&rev)
            .succeeds();
        s.commit_public(&rev);
        s.git(["sparse-checkout", "init", "--cone"])
            .from(&rev)
            .succeeds();
        s.git(["sparse-checkout", "set", "src"])
            .from(&rev)
            .succeeds();
        write(&rev, "A/cache/private", b"private\n");
        write(&rev, "A/cache/visible", b"unignored\n");
        write(&rev, ".gitdupe", b"a/cache/private\n");
        s.git(["dupe", "status"]).from(&rev).succeeds();

        let before_rev = Tree::working(&rev);
        for flags in ["-ndX", "-fdX"] {
            let output = s.git(["dupe", "clean", flags]).from(&rev).run();
            assert_refused(&output, b"a/cache", b"a/.gitignore", flags);
            assert!(changed_since(&before_rev, &rev).is_empty(), "{flags}");
        }
        stands(&rev, "A/cache/visible", b"unignored\n", &["-fdX"]);

        // Case 3: macOS APFS NFD on-disk directory (`Cafe\u{0301}`) vs NFC `Caf\u{00e9}/.gitignore`.
        if word() == "macos" {
            let nfd = s.dir().join("apfs-nfd");
            s.attached_repository(&nfd);
            write(&nfd, "src/app.txt", b"app\n");
            write(&nfd, "Caf\u{00e9}/.gitignore", b"/build/\n");
            s.git(["add", "--", "src/app.txt", "Caf\u{00e9}/.gitignore"])
                .from(&nfd)
                .succeeds();
            s.commit_public(&nfd);
            s.git(["sparse-checkout", "init", "--cone"])
                .from(&nfd)
                .succeeds();
            s.git(["sparse-checkout", "set", "src"])
                .from(&nfd)
                .succeeds();
            write(&nfd, "Cafe\u{0301}/build/keep", b"private\n");
            write(&nfd, "Cafe\u{0301}/build/out.tmp", b"ignored\n");
            write(&nfd, ".gitdupe", "Caf\u{00e9}/build/keep\n".as_bytes());
            s.git(["dupe", "status"]).from(&nfd).succeeds();

            let before_nfd = Tree::working(&nfd);
            let output = s.git(["dupe", "clean", "-fdX"]).from(&nfd).run();
            assert_refused(
                &output,
                "Caf\u{00e9}/build".as_bytes(),
                "Caf\u{00e9}/.gitignore".as_bytes(),
                "apfs-nfd",
            );
            assert!(changed_since(&before_nfd, &nfd).is_empty(), "apfs-nfd");
            stands(&nfd, "Cafe\u{0301}/build/keep", b"private\n", &["-fdX"]);
        }
    });
}
