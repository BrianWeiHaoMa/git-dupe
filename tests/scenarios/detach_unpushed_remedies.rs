//! `git dupe detach` without `--force`, when refusing over commits on no remote-tracking
//! branch, names remedies for branches, tags (`<tag>~0:refs/heads/<name>`), detached
//! `HEAD` (`HEAD:refs/heads/<name>`), and stash entries (`git dupe stash pop`/`drop`),
//! following each printed remedy clears `detach` to exit 0, and `detach`'s counted Git
//! runs remain unchanged (G3, G22, G25).

use std::path::Path;

use crate::harness::{
    End, Scenario, detached, dupe_succeeds, names, private_add, private_commit, refusal,
    run_traced, under_each_release, write,
};

const EXPECTED_REFUSAL_RUNS: [&[u8]; 7] = [
    b"rev-parse",
    b"status",
    b"show-ref",
    b"stash",
    b"rev-parse",
    b"config",
    b"rev-list",
];

fn stash_change(s: &Scenario, root: &Path, content: &[u8]) {
    write(root, "notes/a.md", content);
    s.private(root)
        .git([
            "-c",
            "user.name=Scenario",
            "-c",
            "user.email=scenario@example.invalid",
            "stash",
            "push",
            "-q",
        ])
        .succeeds();
}

fn assert_unpushed_refusal_and_runs(s: &Scenario, root: &Path, trace_name: &str) {
    let (output, runs) = run_traced(
        s.git(["dupe", "detach"]).from(root),
        &s.dir().join(trace_name),
    );
    let line = refusal(
        &output,
        &[
            b"no remote-tracking branch",
            b"'git dupe push <remote> <branch>'",
            b"'git dupe push'",
            b"'git dupe push <remote> <tag>~0:refs/heads/<name>'",
            b"'refs/tags/<tag>'",
            b"'git dupe push <remote> HEAD:refs/heads/<name>'",
            b"'git dupe stash pop'",
            b"'git dupe stash drop'",
            b"'git dupe stash list'",
            b"'git dupe detach --force'",
        ],
    );
    names(line, b"stash entry");
    names(line, b"detached HEAD");
    let own = runs.own();
    assert_eq!(
        own.commands(),
        EXPECTED_REFUSAL_RUNS,
        "{trace_name}: {own:?}"
    );
}

#[test]
fn stash_remedies_drop_and_pop_commit_push_both_clear_detach() {
    under_each_release(|s| {
        // Remedy 1: `git dupe stash drop` clears `detach`.
        let drop_case = s.pushed_workspace("stash-drop");
        stash_change(s, &drop_case.root, b"stashed-drop\n");
        assert_unpushed_refusal_and_runs(s, &drop_case.root, "trace-stash-drop");
        assert!(
            !dupe_succeeds(s, &drop_case.root, &["stash", "list"])
                .stdout
                .is_empty()
        );
        dupe_succeeds(s, &drop_case.root, &["stash", "drop", "-q"]);
        dupe_succeeds(s, &drop_case.root, &["detach"]);
        detached(&drop_case.root);

        // Remedy 2: `git dupe stash pop`, commit, and `git dupe push` clears `detach`.
        let pop_case = s.pushed_workspace("stash-pop");
        stash_change(s, &pop_case.root, b"stashed-pop\n");
        assert_unpushed_refusal_and_runs(s, &pop_case.root, "trace-stash-pop");
        dupe_succeeds(s, &pop_case.root, &["stash", "pop", "-q"]);
        dupe_succeeds(s, &pop_case.root, &["add", "-u"]);
        private_commit(s, &pop_case.root);
        dupe_succeeds(s, &pop_case.root, &["push", "-q"]);
        dupe_succeeds(s, &pop_case.root, &["detach"]);
        detached(&pop_case.root);
    });
}

#[test]
fn tag_remedy_clears_detach_for_lightweight_and_annotated_tags() {
    under_each_release(|s| {
        for (name, annotated) in [("light-tag", false), ("ann-tag", true)] {
            let transfer = s.pushed_workspace(name);
            let root = &transfer.root;
            dupe_succeeds(s, root, &["switch", "-q", "--detach", "main"]);
            write(
                root,
                "notes/a.md",
                format!("commit for {name}\n").as_bytes(),
            );
            private_add(s, root, "notes/a.md");
            private_commit(s, root);
            if annotated {
                s.private(root)
                    .git([
                        "-c",
                        "user.name=Scenario",
                        "-c",
                        "user.email=scenario@example.invalid",
                        "tag",
                        "-a",
                        name,
                        "-m",
                        "annotated tag",
                    ])
                    .succeeds();
            } else {
                dupe_succeeds(s, root, &["tag", name]);
            }
            dupe_succeeds(s, root, &["switch", "-q", "main"]);

            assert_unpushed_refusal_and_runs(s, root, &format!("trace-{name}"));

            // Pushing the tag ref alone does NOT create a remote-tracking branch, so
            // `detach` still refuses until `<tag>~0:refs/heads/<name>` is pushed.
            dupe_succeeds(
                s,
                root,
                &["push", "-q", "origin", &format!("refs/tags/{name}")],
            );
            let still_refused = s.git(["dupe", "detach"]).from(root).run();
            assert_eq!(
                still_refused.end,
                End::Code(128),
                "{name}: {still_refused:?}"
            );

            // Following the printed `<tag>~0:refs/heads/<name>` remedy clears `detach`.
            dupe_succeeds(
                s,
                root,
                &[
                    "push",
                    "-q",
                    "origin",
                    &format!("{name}~0:refs/heads/kept-{name}"),
                ],
            );
            dupe_succeeds(s, root, &["detach"]);
            detached(root);
        }
    });
}

#[test]
fn detached_head_remedy_clears_detach() {
    under_each_release(|s| {
        let transfer = s.pushed_workspace("detached-head");
        let root = &transfer.root;
        dupe_succeeds(s, root, &["switch", "-q", "--detach"]);
        write(root, "notes/a.md", b"detached commit\n");
        private_add(s, root, "notes/a.md");
        private_commit(s, root);

        assert_unpushed_refusal_and_runs(s, root, "trace-detached-head");

        // Following `git dupe push <remote> HEAD:refs/heads/<name>` clears `detach`.
        dupe_succeeds(
            s,
            root,
            &["push", "-q", "origin", "HEAD:refs/heads/kept-head"],
        );
        dupe_succeeds(s, root, &["detach"]);
        detached(root);
    });
}

#[test]
fn non_current_branch_remedy_clears_detach() {
    under_each_release(|s| {
        let transfer = s.pushed_workspace("other-branch");
        let root = &transfer.root;
        dupe_succeeds(s, root, &["switch", "-q", "-c", "topic"]);
        write(root, "notes/a.md", b"topic commit\n");
        private_add(s, root, "notes/a.md");
        private_commit(s, root);
        dupe_succeeds(s, root, &["switch", "-q", "main"]);

        assert_unpushed_refusal_and_runs(s, root, "trace-other-branch");

        // Following `git dupe push <remote> <branch>` clears `detach` even while on `main`.
        dupe_succeeds(s, root, &["push", "-q", "origin", "topic"]);
        dupe_succeeds(s, root, &["detach"]);
        detached(root);
    });
}
