//! `git dupe clean -X` in public sparse checkouts where a tracked `.gitignore` kept out
//! of the working tree ignores or re-includes an ancestor directory, and in repositories
//! where an ignored ancestor also holds a publicly tracked file (G16, G22, S4, S5).

use std::fs;
use std::path::Path;

use crate::harness::{
    End, Scenario, Twin, holds, private_add, private_commit, under_each_release, write,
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
