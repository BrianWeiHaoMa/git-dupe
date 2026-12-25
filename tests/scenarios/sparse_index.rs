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

        // The run of the user's own words advises as the project's Git does, and no more.
        for options in ["-n", "-ndX"] {
            let gits = s.git(["clean", options]).from(&root).succeeds();
            let ours = dupe(&["clean", options]);
            assert_eq!(ours.stderr, gits.stderr, "{options}: {ours:?}");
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
