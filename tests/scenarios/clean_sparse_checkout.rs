//! `git dupe clean -X` in public sparse checkouts where a tracked `.gitignore` kept out
//! of the working tree ignores or re-includes an ancestor directory, and in repositories
//! where an ignored ancestor also holds a publicly tracked file (G16, G22, S4, S5).

use std::fs;
use std::path::Path;

use crate::harness::{
    End, ForwardEffect, Output, PUBLIC_LISTING, Scenario, Tree, Twin, changed_since, holds, names,
    private_add, private_commit, region_rules, run_traced, under_each_release, write,
};

/// Sets up an attached repository with NO root `.gitignore` (so `pkg/build/` is ignored
/// solely by sparse-excluded `pkg/.gitignore`), holding `src/app.txt`, `pkg/.gitignore`
/// ignoring `build/`, and `pkg/code.txt`, then enables cone-mode sparse checkout for `src`
/// so `pkg/.gitignore` is kept in the public index and absent from disk.
fn cone_sparse_workspace(s: &Scenario, dir: &Path) {
    s.attached_repository(dir);
    write(dir, "src/app.txt", b"app\n");
    write(dir, "pkg/.gitignore", b"build/\n");
    write(dir, "pkg/code.txt", b"code\n");
    s.git(["add", "--", "src/app.txt", "pkg/.gitignore", "pkg/code.txt"])
        .from(dir)
        .succeeds();
    s.commit_public(dir);
    s.git(["sparse-checkout", "init", "--cone"])
        .from(dir)
        .succeeds();
    s.git(["sparse-checkout", "set", "src"])
        .from(dir)
        .succeeds();
    assert!(
        !dir.join(".gitignore").exists(),
        "root .gitignore should not mask sparse-excluded pkg/.gitignore"
    );
    assert!(
        !dir.join("pkg/.gitignore").exists(),
        "pkg/.gitignore should be absent from the sparse working tree"
    );
}

#[test]
fn cone_sparse_checkout_spares_hidden_paths_across_clean_x_forms() {
    under_each_release(|s| {
        let built = s.dir().join("cone");
        cone_sparse_workspace(s, &built);

        write(&built, "pkg/build/draft.md", b"untracked draft\n");
        write(&built, "pkg/build/tracked.md", b"v1\n");
        write(&built, "pkg/build/notes/deep.md", b"deep note\n");
        write(&built, "pkg/build/out.js", b"build output\n");
        write(&built, "pkg/build/sub/junk.tmp", b"nested junk\n");

        s.git(["dupe", "hide", "pkg/build/draft.md", "pkg/build/notes"])
            .from(&built)
            .succeeds();
        private_add(s, &built, "pkg/build/tracked.md");
        private_commit(s, &built);
        // Unstaged local edits to the privately tracked file must survive `clean -X`.
        write(&built, "pkg/build/tracked.md", b"unsaved v2\n");
        s.git(["dupe", "status"]).from(&built).succeeds();

        let spared = [
            ".gitdupe",
            "pkg/build/draft.md",
            "pkg/build/tracked.md",
            "pkg/build/notes",
        ];
        let twin = Twin::of(s, &built, &spared);

        // Root `-fdX`, root `-fX`, subdirectory `pkg/`, literal pathspecs, and `-i`.
        twin.clean(&["-fdX"]).run();
        twin.clean(&["-fX"]).admitting(&["pkg/build/out.js"]).run();
        twin.clean(&["-fdX"]).below("pkg").run();
        twin.clean(&["-fdX", "--", "pkg/build"]).run();
        twin.clean(&["-fX", "--", "pkg/build"]).run();
        twin.clean(&["-iX"])
            .input(b"1\n")
            .admitting(&["pkg/build/out.js"])
            .run();
        twin.clean(&["-idX"]).input(b"1\n").run();

        // Direct check on the live workspace: hidden files and edits stay, ignored junk goes.
        let cleaned = s.git(["dupe", "clean", "-fdX"]).from(&built).run();
        assert_eq!(cleaned.end, End::Code(0), "{cleaned:?}");
        assert_eq!(
            fs::read(built.join("pkg/build/draft.md")).unwrap(),
            b"untracked draft\n"
        );
        assert_eq!(
            fs::read(built.join("pkg/build/tracked.md")).unwrap(),
            b"unsaved v2\n"
        );
        assert_eq!(
            fs::read(built.join("pkg/build/notes/deep.md")).unwrap(),
            b"deep note\n"
        );
        assert!(!built.join("pkg/build/out.js").exists());
        assert!(!built.join("pkg/build/sub/junk.tmp").exists());
    });
}

/// When the caller sets `GIT_INDEX_FILE` (relative to the worktree root, as Git resolves
/// it from both root and subdirectories, or absolute) to an index holding the
/// sparse-excluded `.gitignore` while the default public index lacks it, `clean -X`'s
/// ancestor query reads that same index so hidden paths stay and ignored junk is deleted
/// (`Holds/G16`, S9).
#[test]
fn cone_sparse_checkout_reads_caller_git_index_file_relative_and_absolute() {
    under_each_release(|s| {
        let built = s.dir().join("twin-index");
        cone_sparse_workspace(s, &built);
        let alt_index = built.join(".git/alt-sparse-index");
        fs::copy(built.join(".git/index"), &alt_index).unwrap();
        s.git(["read-tree", "--empty"]).from(&built).succeeds();

        write(&built, "pkg/build/draft.md", b"private draft\n");
        write(&built, "pkg/build/out.js", b"ignored output\n");
        s.git(["dupe", "hide", "pkg/build/draft.md"])
            .from(&built)
            .succeeds();

        // Compare directly against plain `git clean -fdX` with relative `GIT_INDEX_FILE`
        // from both the root and `pkg/`.
        let twin = Twin::of(s, &built, &[".gitdupe", "pkg/build/draft.md"]);
        twin.clean(&["-fdX"])
            .variable("GIT_INDEX_FILE", ".git/alt-sparse-index")
            .run();
        twin.clean(&["-fdX"])
            .below("pkg")
            .variable("GIT_INDEX_FILE", ".git/alt-sparse-index")
            .run();

        // Direct checks for both relative (from `pkg/`) and absolute `GIT_INDEX_FILE`.
        for (case, relative) in [("subdir-relative", true), ("subdir-absolute", false)] {
            let dir = s.dir().join(case);
            cone_sparse_workspace(s, &dir);
            let alt = dir.join(".git/alt-sparse-index");
            fs::copy(dir.join(".git/index"), &alt).unwrap();
            s.git(["read-tree", "--empty"]).from(&dir).succeeds();

            write(&dir, "pkg/build/draft.md", b"private draft\n");
            write(&dir, "pkg/build/out.js", b"ignored output\n");
            s.git(["dupe", "hide", "pkg/build/draft.md"])
                .from(&dir)
                .succeeds();

            let index_value = if relative {
                ".git/alt-sparse-index".to_owned()
            } else {
                alt.to_string_lossy().into_owned()
            };

            let output = s
                .git(["dupe", "clean", "-fdX"])
                .from(&dir.join("pkg"))
                .variable("GIT_INDEX_FILE", &index_value)
                .run();
            assert_eq!(output.end, End::Code(0), "{case}: {output:?}");
            assert_eq!(
                fs::read(dir.join("pkg/build/draft.md")).unwrap(),
                b"private draft\n",
                "{case}: hidden file was deleted"
            );
            assert!(
                !dir.join("pkg/build/out.js").exists(),
                "{case}: ignored non-hidden file was not deleted"
            );
        }
    });
}

#[test]
fn non_cone_sparse_checkout_spares_hidden_paths_and_honors_negation() {
    under_each_release(|s| {
        // Positive rule in sparse-excluded root `.gitignore`: `/notes/`.
        let positive = s.dir().join("non-cone-positive");
        s.attached_project(&positive);
        write(&positive, ".gitignore", b"/notes/\n");
        write(&positive, "public.txt", b"public\n");
        s.git(["add", "--", ".gitignore", "public.txt"])
            .from(&positive)
            .succeeds();
        s.commit_public(&positive);
        s.git(["sparse-checkout", "set", "--no-cone", "/public.txt"])
            .from(&positive)
            .succeeds();
        assert!(!positive.join(".gitignore").exists());

        write(&positive, "notes/draft.md", b"private draft\n");
        write(&positive, "notes/out.js", b"ignored output\n");
        s.git(["dupe", "hide", "notes/draft.md"])
            .from(&positive)
            .succeeds();

        let twin = Twin::of(s, &positive, &[".gitdupe", "notes/draft.md"]);
        twin.clean(&["-fdX"]).run();
        twin.clean(&["-fX"]).admitting(&["notes/out.js"]).run();

        // Reverse negation: `.git/info/exclude` ignores `/notes/`, sparse-excluded root
        // `.gitignore` re-includes `!/notes/`. Plain `git clean -fdX` keeps unignored
        // `notes/guide.md`, so `git dupe clean -fdX` must not lift `notes` and delete it.
        let reverse = s.dir().join("non-cone-reverse");
        s.attached_project(&reverse);
        let exclude = reverse.join(".git/info/exclude");
        let mut content = fs::read(&exclude).unwrap();
        content.extend_from_slice(b"\n/notes/\n");
        fs::write(&exclude, content).unwrap();

        write(&reverse, ".gitignore", b"!/notes/\n");
        write(&reverse, "public.txt", b"public\n");
        s.git(["add", "--", ".gitignore", "public.txt"])
            .from(&reverse)
            .succeeds();
        s.commit_public(&reverse);
        s.git(["sparse-checkout", "set", "--no-cone", "/public.txt"])
            .from(&reverse)
            .succeeds();
        assert!(!reverse.join(".gitignore").exists());

        write(&reverse, "notes/draft.md", b"private draft\n");
        write(&reverse, "notes/guide.md", b"unignored project work\n");
        s.git(["dupe", "hide", "notes/draft.md"])
            .from(&reverse)
            .succeeds();

        let plain = s.git(["clean", "-ndX"]).from(&reverse).succeeds();
        assert!(
            !holds(&plain.stdout, b"notes/guide.md"),
            "plain git clean -ndX should not delete unignored notes/guide.md: {plain:?}"
        );
        let twin = Twin::of(s, &reverse, &[".gitdupe", "notes/draft.md"]);
        twin.clean(&["-fdX"]).run();
        twin.clean(&["-fX"]).run();
        let cleaned = s.git(["dupe", "clean", "-fdX"]).from(&reverse).run();
        assert_eq!(cleaned.end, End::Code(0), "{cleaned:?}");
        assert_eq!(
            fs::read(reverse.join("notes/draft.md")).unwrap(),
            b"private draft\n"
        );
        assert_eq!(
            fs::read(reverse.join("notes/guide.md")).unwrap(),
            b"unignored project work\n"
        );
    });
}

/// An on-disk `.gitignore` ignoring `build/` while `build/pub.txt` is force-added in the
/// public index: indexed `check-ignore` skips `./build`, so `clean -X` must ask
/// `--no-index` for ancestors at or above a tracked entry and still lift `build`, while
/// keeping `keep_directories_whole` intact for unrelated ignored directories like `pile/`
/// even when `docs/notes.md` sits beside publicly tracked `docs/design.md`.
#[test]
fn ignored_ancestor_holding_a_publicly_tracked_file_is_still_lifted_under_x() {
    under_each_release(|s| {
        let built = s.dir().join("tracked-ancestor");
        s.attached_project(&built);
        write(&built, ".gitignore", b"build/\npile/\n*.tmp\n");
        write(&built, "build/pub.txt", b"public in ignored dir\n");
        s.git(["add", "--", ".gitignore"]).from(&built).succeeds();
        s.git(["add", "-f", "--", "build/pub.txt"])
            .from(&built)
            .succeeds();
        s.commit_public(&built);

        write(&built, "build/priv/draft.md", b"nested private draft\n");
        write(&built, "build/direct.md", b"direct private draft\n");
        write(&built, "build/out.js", b"ignored artifact\n");
        write(&built, "build/priv/junk.tmp", b"nested ignored\n");
        write(&built, "docs/notes.md", b"private doc\n");
        write(&built, "pile/h/mine.md", b"hidden dir content\n");
        write(&built, "pile/junk.tmp", b"kept whole without -d\n");

        s.git([
            "dupe",
            "hide",
            "build/priv/draft.md",
            "build/direct.md",
            "docs/notes.md",
            "pile/h",
        ])
        .from(&built)
        .succeeds();

        let spared = [
            ".gitdupe",
            "build/priv/draft.md",
            "build/direct.md",
            "docs/notes.md",
            "pile/h",
        ];
        let twin = Twin::of(s, &built, &spared);
        twin.clean(&["-fdX"]).run();
        twin.clean(&["-fX"])
            .admitting(&["build/priv/junk.tmp"])
            .run();

        // Direct checks: `-fX` spares hidden paths and keeps `pile/junk.tmp` whole.
        let dry = s.git(["dupe", "clean", "-fX"]).from(&built).run();
        assert_eq!(dry.end, End::Code(0), "{dry:?}");
        assert_eq!(
            fs::read(built.join("build/priv/draft.md")).unwrap(),
            b"nested private draft\n"
        );
        assert_eq!(
            fs::read(built.join("build/direct.md")).unwrap(),
            b"direct private draft\n"
        );
        assert_eq!(
            fs::read(built.join("build/pub.txt")).unwrap(),
            b"public in ignored dir\n"
        );
        assert!(
            built.join("pile/junk.tmp").exists(),
            "pile/ should stay whole without -d"
        );
        assert!(!built.join("build/out.js").exists());
        assert!(!built.join("build/priv/junk.tmp").exists());

        // Recreate junk and verify `-fdX` deletes all ignored non-hidden files and spares hidden ones.
        write(&built, "build/out.js", b"ignored artifact\n");
        write(&built, "build/priv/junk.tmp", b"nested ignored\n");
        let deep = s.git(["dupe", "clean", "-fdX"]).from(&built).run();
        assert_eq!(deep.end, End::Code(0), "{deep:?}");
        assert_eq!(
            fs::read(built.join("build/priv/draft.md")).unwrap(),
            b"nested private draft\n"
        );
        assert_eq!(
            fs::read(built.join("build/direct.md")).unwrap(),
            b"direct private draft\n"
        );
        assert_eq!(
            fs::read(built.join("build/pub.txt")).unwrap(),
            b"public in ignored dir\n"
        );
        assert!(!built.join("build/out.js").exists());
        assert!(!built.join("build/priv/junk.tmp").exists());
        assert!(!built.join("pile/junk.tmp").exists());
    });
}

/// An ancestor below an indexed submodule gitlink (`160000`) is routed to `--no-index`
/// rather than indexed `check-ignore` (which refuses paths inside a submodule with exit
/// 128), so `git dupe clean -fdX` cleans root ignored files and spares the hidden path
/// inside the submodule (G16).
#[test]
fn clean_x_with_a_hidden_path_inside_an_indexed_submodule_does_not_fail() {
    under_each_release(|s| {
        let sub = s.dir().join("sub-remote");
        s.repository(&sub);
        write(&sub, "lib.txt", b"lib\n");
        s.git(["add", "--", "lib.txt"]).from(&sub).succeeds();
        s.commit_public(&sub);

        let dir = s.dir().join("with-submodule");
        s.attached_repository(&dir);
        write(&dir, ".gitignore", b"*.tmp\n");
        s.git(["add", "--", ".gitignore"]).from(&dir).succeeds();
        s.git([
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "add",
            "-q",
            sub.to_str().unwrap(),
            "vendor",
        ])
        .from(&dir)
        .succeeds();
        s.commit_public(&dir);

        write(&dir, ".gitdupe", b"vendor/notes/draft.md\n");
        write(&dir, "vendor/notes/draft.md", b"submodule draft\n");
        write(&dir, "out.tmp", b"root ignored\n");
        s.git(["dupe", "status"]).from(&dir).succeeds();

        let cleaned = s.git(["dupe", "clean", "-fdX"]).from(&dir).run();
        assert_eq!(cleaned.end, End::Code(0), "{cleaned:?}");
        assert!(!dir.join("out.tmp").exists(), "{cleaned:?}");
        assert_eq!(
            fs::read(dir.join("vendor/notes/draft.md")).unwrap(),
            b"submodule draft\n"
        );
    });
}

/// Asserts `output` is the sparse-`.gitignore` refusal of `clean -X`: exit 128, empty
/// stdout, one `fatal:` line naming `ancestor` and `ignore`, and never mentioning
/// `sparse-checkout` or `reapply` (G16, `Holds/G16`).
fn refused_missing_gitignore(output: &Output, ancestor: &[u8], ignore: &[u8], context: &str) {
    assert_eq!(output.end, End::Code(128), "{context}: {output:?}");
    assert!(output.stdout.is_empty(), "{context}: {output:?}");
    let line = output.only_line("fatal");
    names(line, ancestor);
    names(line, ignore);
    assert!(
        !holds(line, b"reapply") && !holds(line, b"sparse-checkout"),
        "{context}: refusal must not suggest sparse-checkout reapply: {output:?}"
    );
}

/// Sets up a cone-mode sparse checkout (`src`) holding an off-disk `pkg/.gitignore`
/// (with `pkg_rule`), optional on-disk root `.gitignore` (`root_rule`), and a publicly
/// tracked `pkg/build/kept.txt` inside `pkg/build/`.
fn mixed_cone_sparse_workspace(
    s: &Scenario,
    dir: &Path,
    root_rule: Option<&[u8]>,
    pkg_rule: &[u8],
) {
    s.attached_repository(dir);
    write(dir, "src/app.txt", b"app\n");
    if let Some(rule) = root_rule {
        write(dir, ".gitignore", rule);
        s.git(["add", "--", ".gitignore"]).from(dir).succeeds();
    }
    write(dir, "pkg/.gitignore", pkg_rule);
    write(dir, "pkg/code.txt", b"code\n");
    write(dir, "pkg/build/kept.txt", b"public\n");
    s.git(["add", "--", "src/app.txt", "pkg/.gitignore", "pkg/code.txt"])
        .from(dir)
        .succeeds();
    s.git(["add", "-f", "--", "pkg/build/kept.txt"])
        .from(dir)
        .succeeds();
    s.commit_public(dir);
    s.git(["sparse-checkout", "init", "--cone"])
        .from(dir)
        .succeeds();
    s.git(["sparse-checkout", "set", "src"])
        .from(dir)
        .succeeds();
    assert!(
        !dir.join("pkg/.gitignore").exists(),
        "pkg/.gitignore must be absent from disk in the sparse checkout"
    );
}

/// Positive and negative off-disk `pkg/.gitignore` rules above a directory (`pkg/build`)
/// holding both a publicly tracked file and a hidden path: `git dupe clean -X` refuses
/// exit 128, deletes nothing, names `pkg/build` and `pkg/.gitignore`, never suggests
/// `git sparse-checkout reapply`, and settles across preview, `-d`, `-i`, subdirectories,
/// literal pathspecs, and caller `GIT_INDEX_FILE` (G16, R3).
#[test]
fn mixed_sparse_off_disk_nested_gitignore_refuses_clean_x_for_positive_and_negative_rules() {
    under_each_release(|s| {
        // Case 1: Positive off-disk rule `build/` in `pkg/.gitignore` (no root `.gitignore`).
        let pos = s.dir().join("positive");
        mixed_cone_sparse_workspace(s, &pos, None, b"build/\n");
        write(&pos, "pkg/build/draft.md", b"untracked draft\n");
        write(&pos, "pkg/build/tracked.md", b"v1\n");
        write(&pos, "pkg/build/out.js", b"ignored artifact\n");
        s.git(["dupe", "hide", "pkg/build/draft.md"])
            .from(&pos)
            .succeeds();
        private_add(s, &pos, "pkg/build/tracked.md");
        private_commit(s, &pos);
        write(&pos, "pkg/build/tracked.md", b"unsaved v2\n");
        s.git(["dupe", "status"]).from(&pos).succeeds();

        let log = s.dir().join("trace");
        let before = Tree::working(&pos);
        for (case, subdir, words) in [
            ("root -ndX", "", &["-ndX"][..]),
            ("root -fdX", "", &["-fdX"]),
            ("root -nX", "", &["-nX"]),
            ("root -fX", "", &["-fX"]),
            ("root -iX", "", &["-iX"]),
            ("root -idX", "", &["-idX"]),
            ("subdir -fdX", "pkg", &["-fdX"]),
            ("pathspec -fdX", "", &["-fdX", "--", "pkg/build"]),
        ] {
            let cmd = s
                .git(["dupe", "clean"].iter().chain(words))
                .from(&pos.join(subdir));
            let (output, runs) = run_traced(cmd, &log);
            refused_missing_gitignore(&output, b"pkg/build", b"pkg/.gitignore", case);
            assert_eq!(runs.of("clean"), 0, "{case}: {runs:?}");
            assert!(changed_since(&before, &pos).is_empty(), "{case}");
        }
        assert_eq!(
            fs::read(pos.join("pkg/build/draft.md")).unwrap(),
            b"untracked draft\n"
        );
        assert_eq!(
            fs::read(pos.join("pkg/build/tracked.md")).unwrap(),
            b"unsaved v2\n"
        );
        assert_eq!(
            fs::read(pos.join("pkg/build/out.js")).unwrap(),
            b"ignored artifact\n"
        );

        // Settle still runs on the refusal (G6, R3): a line added to `.gitdupe` by hand
        // reaches `.git/info/exclude` even when `clean -fdX` refuses.
        let listed = fs::read(pos.join(".gitdupe")).unwrap();
        write(&pos, ".gitdupe", &[&listed[..], b"by-hand\n"].concat());
        let output = s.git(["dupe", "clean", "-fdX"]).from(&pos).run();
        refused_missing_gitignore(&output, b"pkg/build", b"pkg/.gitignore", "settle");
        assert!(region_rules(&pos).contains(&b"/by-hand".to_vec()));
        write(&pos, ".gitdupe", &listed);

        // Caller `GIT_INDEX_FILE` (relative and absolute) while default index is empty.
        let alt = pos.join(".git/alt-mixed-index");
        fs::copy(pos.join(".git/index"), &alt).unwrap();
        s.git(["read-tree", "--empty"]).from(&pos).succeeds();
        for (case, index_val) in [
            ("relative GIT_INDEX_FILE", ".git/alt-mixed-index".to_owned()),
            (
                "absolute GIT_INDEX_FILE",
                alt.to_string_lossy().into_owned(),
            ),
        ] {
            let (output, runs) = run_traced(
                s.git(["dupe", "clean", "-fdX"])
                    .from(&pos.join("pkg"))
                    .variable("GIT_INDEX_FILE", &index_val),
                &log,
            );
            refused_missing_gitignore(&output, b"pkg/build", b"pkg/.gitignore", case);
            assert_eq!(runs.of("clean"), 0, "{case}: {runs:?}");
            assert!(changed_since(&before, &pos).is_empty(), "{case}");
        }

        // Case 2: Negative off-disk rule `!build/` in `pkg/.gitignore` overriding root `build/`.
        let neg = s.dir().join("negative");
        mixed_cone_sparse_workspace(s, &neg, Some(b"build/\n"), b"!build/\n");
        write(&neg, "pkg/build/draft.md", b"private draft\n");
        write(&neg, "pkg/build/wip.txt", b"unignored work\n");
        s.git(["dupe", "hide", "pkg/build/draft.md"])
            .from(&neg)
            .succeeds();
        let plain = s.git(["clean", "-ndX"]).from(&neg).succeeds();
        assert!(
            !holds(&plain.stdout, b"pkg/build/wip.txt"),
            "plain git clean -ndX must spare unignored wip.txt: {plain:?}"
        );
        let before_neg = Tree::working(&neg);
        for words in [&["-ndX"][..], &["-fdX"]] {
            let (output, runs) = run_traced(
                s.git(["dupe", "clean"].iter().chain(words)).from(&neg),
                &log,
            );
            refused_missing_gitignore(
                &output,
                b"pkg/build",
                b"pkg/.gitignore",
                &format!("negative {words:?}"),
            );
            assert_eq!(runs.of("clean"), 0, "{words:?}: {runs:?}");
            assert!(changed_since(&before_neg, &neg).is_empty(), "{words:?}");
        }
        assert_eq!(
            fs::read(neg.join("pkg/build/wip.txt")).unwrap(),
            b"unignored work\n"
        );
        assert_eq!(
            fs::read(neg.join("pkg/build/draft.md")).unwrap(),
            b"private draft\n"
        );
    });
}

/// Off-disk root `.gitignore` in a non-cone sparse checkout, and an unstaged deletion of
/// a tracked `.gitignore` on disk, both refuse `clean -X` exit 128 deleting nothing
/// (`Holds/G16` and its `Limits:`).
#[test]
fn mixed_sparse_off_disk_root_gitignore_and_unstaged_deletion_refuse_clean_x() {
    under_each_release(|s| {
        // Non-cone sparse checkout keeping root `.gitignore` off disk above tracked `build/kept`.
        let root_off = s.dir().join("root-off-disk");
        s.attached_repository(&root_off);
        write(&root_off, ".gitignore", b"build/\n");
        write(&root_off, "public.txt", b"public\n");
        write(&root_off, "build/kept.txt", b"public\n");
        s.git(["add", "--", ".gitignore", "public.txt"])
            .from(&root_off)
            .succeeds();
        s.git(["add", "-f", "--", "build/kept.txt"])
            .from(&root_off)
            .succeeds();
        s.commit_public(&root_off);
        s.git(["sparse-checkout", "set", "--no-cone", "/public.txt"])
            .from(&root_off)
            .succeeds();
        assert!(!root_off.join(".gitignore").exists());

        write(&root_off, "build/draft.md", b"private draft\n");
        write(&root_off, "build/out.js", b"ignored\n");
        s.git(["dupe", "hide", "build/draft.md"])
            .from(&root_off)
            .succeeds();

        let before = Tree::working(&root_off);
        for words in [&["-ndX"][..], &["-fdX"]] {
            let output = s
                .git(["dupe", "clean"].iter().chain(words))
                .from(&root_off)
                .run();
            refused_missing_gitignore(&output, b"build", b".gitignore", &format!("root {words:?}"));
            assert!(changed_since(&before, &root_off).is_empty());
        }

        // Unstaged deletion of a tracked `pkg/.gitignore` (not a sparse checkout).
        let deleted = s.dir().join("unstaged-deleted-gitignore");
        s.attached_repository(&deleted);
        write(&deleted, "pkg/.gitignore", b"build/\n");
        write(&deleted, "pkg/build/kept.txt", b"public\n");
        s.git(["add", "--", "pkg/.gitignore"])
            .from(&deleted)
            .succeeds();
        s.git(["add", "-f", "--", "pkg/build/kept.txt"])
            .from(&deleted)
            .succeeds();
        s.commit_public(&deleted);
        fs::remove_file(deleted.join("pkg/.gitignore")).unwrap();
        write(&deleted, "pkg/build/draft.md", b"private draft\n");
        write(&deleted, "pkg/build/out.js", b"ignored\n");
        s.git(["dupe", "hide", "pkg/build/draft.md"])
            .from(&deleted)
            .succeeds();
        let before = Tree::working(&deleted);
        let output = s.git(["dupe", "clean", "-fdX"]).from(&deleted).run();
        refused_missing_gitignore(&output, b"pkg/build", b"pkg/.gitignore", "unstaged delete");
        assert!(changed_since(&before, &deleted).is_empty());
    });
}

/// Scope bounds of the `-X` refusal: selective `-fdX` still runs when no missing tracked
/// `.gitignore` sits above a `with_tracked` ancestor (e.g. only an untracked `.gitignore`
/// or a `.gitignore` inside the ancestor itself); `-fxX` falls through to Git's own
/// refusal; and a failing root `.gitignore` index query stops before `clean` deletes
/// anything (G16, G23, G30).
#[test]
fn clean_x_does_not_over_refuse_and_guards_query_failure_and_x_beside_x() {
    under_each_release(|s| {
        // Control: tracked `pkg/build/kept.txt` with NO tracked `.gitignore` at root or `pkg/`,
        // only an off-disk `pkg/build/.gitignore` inside `pkg/build/` itself (which cannot
        // ignore `pkg/build/` as a directory) and an ignore rule in `.git/info/exclude`.
        let ctrl = s.dir().join("no-missing-ancestor-gitignore");
        s.attached_repository(&ctrl);
        write(&ctrl, "src/app.txt", b"app\n");
        write(&ctrl, "pkg/build/kept.txt", b"public\n");
        write(&ctrl, "pkg/build/.gitignore", b"*.o\n");
        s.git(["add", "--", "src/app.txt", "pkg/build/.gitignore"])
            .from(&ctrl)
            .succeeds();
        s.git(["add", "-f", "--", "pkg/build/kept.txt"])
            .from(&ctrl)
            .succeeds();
        s.commit_public(&ctrl);
        s.git(["sparse-checkout", "init", "--cone"])
            .from(&ctrl)
            .succeeds();
        s.git(["sparse-checkout", "set", "src"])
            .from(&ctrl)
            .succeeds();
        assert!(!ctrl.join(".gitignore").exists());
        assert!(!ctrl.join("pkg/.gitignore").exists());
        assert!(!ctrl.join("pkg/build/.gitignore").exists());
        let exclude = ctrl.join(".git/info/exclude");
        let mut content = fs::read(&exclude).unwrap();
        content.extend_from_slice(b"\npkg/build/\n");
        fs::write(&exclude, content).unwrap();

        write(&ctrl, "pkg/build/draft.md", b"private draft\n");
        write(&ctrl, "pkg/build/out.o", b"ignored\n");
        s.git(["dupe", "hide", "pkg/build/draft.md"])
            .from(&ctrl)
            .succeeds();

        let cleaned = s.git(["dupe", "clean", "-fdX"]).from(&ctrl).run();
        assert_eq!(cleaned.end, End::Code(0), "{cleaned:?}");
        assert_eq!(
            fs::read(ctrl.join("pkg/build/draft.md")).unwrap(),
            b"private draft\n"
        );
        assert!(!ctrl.join("pkg/build/out.o").exists());

        // `-fxX` (both `-x` and `-X`) on a mixed-sparse repo lets Git refuse `-x` beside `-X`
        // instead of emitting our missing-`.gitignore` refusal (`Holds/G16`).
        let both = s.dir().join("both-x-and-X");
        mixed_cone_sparse_workspace(s, &both, None, b"build/\n");
        write(&both, "pkg/build/draft.md", b"private draft\n");
        write(&both, "pkg/build/out.js", b"ignored\n");
        s.git(["dupe", "hide", "pkg/build/draft.md"])
            .from(&both)
            .succeeds();
        let before = Tree::working(&both);
        let output = s.git(["dupe", "clean", "-fxX"]).from(&both).run();
        assert_eq!(output.end, End::Code(128), "{output:?}");
        assert!(
            !holds(&output.stderr, b"git dupe clean -X cannot ask"),
            "expected Git's own -x/-X refusal: {output:?}"
        );
        assert!(changed_since(&before, &both).is_empty());

        // A failing root `.gitignore` index query (`:(top,literal).gitignore` after the first
        // ancestor listing succeeds) stops before `clean` runs, deletes nothing, and settles
        // (G16, G23, R3).
        write(&ctrl, "pkg/build/out.o", b"ignored\n");
        let listed = fs::read(ctrl.join(".gitdupe")).unwrap();
        write(
            &ctrl,
            ".gitdupe",
            &[&listed[..], b"settled-on-fail\n"].concat(),
        );
        let before_ctrl = Tree::working(&ctrl);
        let root_query: Vec<&str> = PUBLIC_LISTING
            .iter()
            .copied()
            .chain([":(top,literal).gitignore"])
            .collect();
        let forwarded = s.forwarded(
            "root-gitignore-query",
            &["clean", "-fdX"],
            false,
            &root_query,
            ForwardEffect::Exit(128),
        );
        let output = forwarded.run(&ctrl);
        assert_eq!(output.end, End::Code(128), "{output:?}");
        assert!(changed_since(&before_ctrl, &ctrl).is_empty(), "{output:?}");
        assert!(ctrl.join("pkg/build/draft.md").exists());
        assert!(ctrl.join("pkg/build/out.o").exists());
        assert!(region_rules(&ctrl).contains(&b"/settled-on-fail".to_vec()));
    });
}

/// Under `--sparse-index`, `git dupe clean` silences Git's `advice.sparseIndexExpanded`
/// (`git sparse-checkout reapply`) even when the caller passes `-c advice.sparseIndexExpanded=true`
/// before `dupe`, configures it, or sets it in an alias prefix, while preserving stdout and
/// exit status (G16, G19).
#[test]
fn sparse_index_clean_silences_reapply_advice_even_when_caller_enables_it() {
    under_each_release(|s| {
        let dir = s.dir().join("sparse-index-clean");
        s.attached_repository(&dir);
        write(&dir, ".gitignore", b"*.tmp\n");
        write(&dir, "src/a.txt", b"a\n");
        write(&dir, "pkg/tracked.txt", b"tracked\n");
        s.git(["add", "--", ".gitignore", "src/a.txt", "pkg/tracked.txt"])
            .from(&dir)
            .succeeds();
        s.commit_public(&dir);
        s.git(["sparse-checkout", "set", "--cone", "--sparse-index", "src"])
            .from(&dir)
            .succeeds();

        write(&dir, "pkg/draft.md", b"private draft\n");
        write(&dir, "pkg/junk.txt", b"untracked junk\n");
        write(&dir, "pkg/out.tmp", b"ignored temp\n");
        s.git(["dupe", "hide", "pkg/draft.md"])
            .from(&dir)
            .succeeds();

        // Default, caller `-c advice.sparseIndexExpanded=true`, configured true, and alias
        // prefix setting it true: none prints `sparse-checkout reapply`, and stdout still
        // reports the expected paths.
        s.git([
            "config",
            "--global",
            "alias.spclean",
            "-c advice.sparseIndexExpanded=true clean -ndx",
        ])
        .succeeds();
        for (case, args) in [
            ("default -ndx", &["dupe", "clean", "-ndx"][..]),
            ("default -ndX", &["dupe", "clean", "-ndX"]),
            (
                "caller -c true -ndx",
                &[
                    "-c",
                    "advice.sparseIndexExpanded=true",
                    "dupe",
                    "clean",
                    "-ndx",
                ],
            ),
            (
                "caller -c true -ndX",
                &[
                    "-c",
                    "advice.sparseIndexExpanded=true",
                    "dupe",
                    "clean",
                    "-ndX",
                ],
            ),
            ("alias -c true", &["dupe", "spclean"]),
        ] {
            let output = s.git(args.iter().copied()).from(&dir).run();
            assert_eq!(output.end, End::Code(0), "{case}: {output:?}");
            assert!(
                output.stderr.is_empty(),
                "{case}: expected silent stderr: {output:?}"
            );
            assert!(
                !holds(&output.stderr, b"sparse-checkout reapply"),
                "{case}: {output:?}"
            );
            assert!(
                !holds(&output.stdout, b"pkg/draft.md"),
                "{case}: {output:?}"
            );
            if args.contains(&"-ndX") {
                assert!(holds(&output.stdout, b"pkg/out.tmp"), "{case}: {output:?}");
            } else {
                assert!(holds(&output.stdout, b"pkg/junk.txt"), "{case}: {output:?}");
            }
        }

        // Actual `-fdx` with configured `advice.sparseIndexExpanded=true`: deletes junk and
        // temp, spares `pkg/draft.md`, and prints no advice.
        s.git(["config", "advice.sparseIndexExpanded", "true"])
            .from(&dir)
            .succeeds();
        let cleaned = s.git(["dupe", "clean", "-fdx"]).from(&dir).run();
        assert_eq!(cleaned.end, End::Code(0), "{cleaned:?}");
        assert!(cleaned.stderr.is_empty(), "{cleaned:?}");
        assert_eq!(
            fs::read(dir.join("pkg/draft.md")).unwrap(),
            b"private draft\n"
        );
        assert!(!dir.join("pkg/junk.txt").exists());
        assert!(!dir.join("pkg/out.tmp").exists());
    });
}
