//! A project whose index is sparse, holding a directory outside the sparse checkout as one
//! entry. A question of git-dupe's expands that index, on which Git from 2.46.0 on advises
//! cleaning the sparse checkout, which deletes private files standing outside it: no
//! question prints that advice (`Composition/Runner`, G25).

use std::fs;
use std::path::PathBuf;

use crate::harness::{
    End, Scenario, dupe_succeeds, long_named, now_visible, past_one_command_line, private_commit,
    region_rules, under_each_release, warnings, write,
};

/// A project whose sparse checkout holds `docs` and leaves `pkg` out, with a private file
/// below each, in a directory `.gitdupe` lists.
fn sparse_project(s: &Scenario) -> PathBuf {
    let root = s.dir().join("workspace");
    s.attached_project(&root);
    write(&root, "pkg/deep/code.txt", b"public\n");
    s.git(["add", "--", "pkg"]).from(&root).succeeds();
    s.commit_public(&root);
    s.git(["sparse-checkout", "set", "--cone", "--sparse-index", "docs"])
        .from(&root)
        .succeeds();
    // Read before anything stands at `pkg`, where Git expands the entry as it reads it.
    let index = s.git(["ls-files", "--sparse"]).from(&root).succeeds();
    let mut entries = index.stdout.split(|&byte| byte == b'\n');
    assert!(entries.any(|entry| entry == b"pkg/"), "{index:?}");

    for path in ["docs/notes/a.md", "pkg/notes/b.md"] {
        write(&root, path, b"private\n");
    }
    dupe_succeeds(s, &root, &["add", "docs/notes/", "pkg/notes/"]);
    private_commit(s, &root);
    assert_eq!(
        region_rules(&root),
        [&b"/.gitdupe"[..], b"/docs/notes", b"/pkg/notes"]
    );
    write(&root, "docs/notes/a.md", b"edited\n");
    root
}

#[test]
fn no_question_of_the_project_s_sparse_index_prints_git_s_advice_on_expanding_it() {
    under_each_release(|s| {
        let root = sparse_project(s);
        let dupe = |words: &[&str]| dupe_succeeds(s, &root, words);
        let silent = |words: &[&str]| {
            let output = dupe(words);
            assert!(output.stderr.is_empty(), "{words:?}: {output:?}");
        };
        silent(&["log", "-1"]);
        silent(&["status"]);
        silent(&["add", "docs/notes/a.md"]);
        dupe(&["hide", "docs/later.md"]).only_line("hint");
        fs::create_dir_all(root.join("docs/nested/.git")).unwrap();
        let below = s.git(["dupe", "hide", "docs/nested/x"]).from(&root).run();
        assert_eq!(below.end, End::Code(128), "{below:?}");
        below.only_line("fatal");

        // `clean` also silences Git's sparse-index advice (G16, G19), because the
        // `git sparse-checkout reapply` it names deletes hidden files outside the cone.
        for options in ["-n", "-ndx", "-ndX"] {
            silent(&["clean", options]);
        }

        // Past one command line the question is asked of the whole index.
        let listed = fs::read(root.join(".gitdupe")).unwrap();
        let many = long_named("pkg/listed", past_one_command_line()).join("\n");
        let past = [&listed[..], many.as_bytes(), b"\n"].concat();
        write(&root, ".gitdupe", &past);
        silent(&["log", "-1"]);
        write(&root, ".gitdupe", &listed);

        // The hint after this `mv` is decided by a question of its own.
        dupe(&["mv", "docs/notes", "docs/journal"]).only_line("hint");
        let visible = [
            ".gitdupe",
            "docs/journal/a.md",
            "pkg/notes",
            "pkg/notes/b.md",
        ];
        warnings(
            &dupe(&["detach", "--force"]),
            visible.map(now_visible).to_vec(),
        );
    });
}

/// When `add` confirms `--no-index`-ignored candidates against a private `--sparse-index`,
/// `-c advice.sparseIndexExpanded=false` silences Git's sparse-index expansion advice on
/// that `check-ignore` run even when enabled in configuration or before `dupe` (G19, S5).
#[test]
fn indexed_private_check_ignore_in_add_silences_sparse_index_advice() {
    use crate::harness::run_traced;
    under_each_release(|s| {
        let root = s.dir().join("private-sparse-index");
        s.attached_project(&root);
        s.git(["switch", "-qc", "team"]).from(&root).succeeds();
        write(&root, ".gitignore", b"*.log\n");
        write(&root, "notes/shared.log", b"public\n");
        write(&root, "notes/shared.md", b"public\n");
        s.git([
            "add",
            "-f",
            ".gitignore",
            "notes/shared.log",
            "notes/shared.md",
        ])
        .from(&root)
        .succeeds();
        s.commit_public(&root);
        s.git(["switch", "-q", "main"]).from(&root).succeeds();

        write(&root, "notes/a.md", b"private\n");
        write(&root, "pkg/deep/b.md", b"private\n");
        dupe_succeeds(s, &root, &["add", "notes/", "pkg/"]);
        private_commit(s, &root);
        dupe_succeeds(
            s,
            &root,
            &[
                "sparse-checkout",
                "set",
                "--cone",
                "--sparse-index",
                "notes",
            ],
        );
        dupe_succeeds(s, &root, &["config", "advice.sparseIndexExpanded", "true"]);
        // Confirm the private index actually holds a sparse directory entry `pkg/`.
        let index = s.private(&root).git(["ls-files", "--sparse"]).succeeds();
        let mut entries = index.stdout.split(|&byte| byte == b'\n');
        assert!(entries.any(|entry| entry == b"pkg/"), "{index:?}");

        s.git(["switch", "-q", "team"]).from(&root).succeeds();
        write(&root, "notes/a.md", b"edited\n");
        let trace = s.dir().join("private-sparse-index.trace");
        let (with_confirm, runs) = run_traced(
            s.git([
                "-c",
                "advice.sparseIndexExpanded=true",
                "dupe",
                "add",
                "notes/",
            ])
            .from(&root),
            &trace,
        );
        assert_eq!(with_confirm.end, End::Code(0), "{with_confirm:?}");
        // Verify the indexed private `check-ignore` actually ran and carried the setting.
        let own = runs.own();
        let indexed_check = own
            .words()
            .iter()
            .zip(own.commands())
            .find(|(words, cmd)| {
                *cmd == b"check-ignore" && !words.iter().any(|w| w == b"--no-index")
            })
            .map(|(words, _)| words)
            .expect("indexed private check-ignore must run");
        let cmd_at = indexed_check
            .iter()
            .position(|w| w == b"check-ignore")
            .unwrap();
        assert!(
            indexed_check[..cmd_at]
                .windows(2)
                .any(|pair| pair[0] == b"-c" && pair[1] == b"advice.sparseIndexExpanded=false"),
            "missing -c advice.sparseIndexExpanded=false before check-ignore: {indexed_check:?}"
        );

        // Compare stderr byte for byte against `-f`, which skips indexed `check-ignore`:
        // running indexed `check-ignore` must add no Git advice or extra diagnostics.
        let without_confirm = s
            .git([
                "-c",
                "advice.sparseIndexExpanded=true",
                "dupe",
                "add",
                "-f",
                "notes/",
            ])
            .from(&root)
            .run();
        assert_eq!(without_confirm.end, End::Code(0), "{without_confirm:?}");
        assert_eq!(
            with_confirm.stderr, without_confirm.stderr,
            "indexed check-ignore added stderr output:\nwith={with_confirm:?}\nwithout={without_confirm:?}"
        );
    });
}
