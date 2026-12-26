//! `git dupe detach` without `--force`, when refusing over commits on no remote-tracking
//! branch, names remedies for branches, tags (`<tag>~0:refs/heads/<name>`), detached
//! `HEAD` (`HEAD:refs/heads/<name>`), and stash entries (`git dupe stash pop --index` with
//! separate staged and working-tree commits, or `git dupe stash drop`), following each
//! printed remedy clears `detach` to exit 0 while preserving distinct staged and working
//! blobs, and `detach`'s counted Git runs remain unchanged (G3, G22, G25).

use std::path::Path;

use crate::harness::{
    End, Scenario, detached, dupe_succeeds, holds, names, private_add, private_commit, refusal,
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
            b"'git dupe stash pop --index'",
            b"stopping on conflict, where Git keeps the entry",
            b"commit staged changes before working-tree edits",
            b"'git dupe stash drop'",
            b"'git dupe stash list'",
            b"'git dupe detach --force'",
        ],
    );
    assert!(
        !holds(line, b"'git dupe stash pop'"),
        "refusal offered plain stash pop without --index: {}",
        String::from_utf8_lossy(line)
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

        // Remedy 2: `git dupe stash pop --index`, committing staged changes before
        // working-tree edits, and `git dupe push` clears `detach` while preserving both
        // distinct staged (`B`) and working (`C`) blobs in the remote.
        let pop_case = s.pushed_workspace("stash-pop");
        write(&pop_case.root, "notes/a.md", b"staged B\n");
        private_add(s, &pop_case.root, "notes/a.md");
        let staged_oid = dupe_succeeds(s, &pop_case.root, &["rev-parse", ":notes/a.md"])
            .stdout
            .trim_ascii_end()
            .to_vec();
        write(&pop_case.root, "notes/a.md", b"working C\n");
        let working_oid = dupe_succeeds(s, &pop_case.root, &["hash-object", "notes/a.md"])
            .stdout
            .trim_ascii_end()
            .to_vec();
        assert_ne!(staged_oid, working_oid);
        s.private(&pop_case.root)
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

        assert_unpushed_refusal_and_runs(s, &pop_case.root, "trace-stash-pop");
        dupe_succeeds(s, &pop_case.root, &["stash", "pop", "-q", "--index"]);
        assert_eq!(
            dupe_succeeds(s, &pop_case.root, &["show", ":notes/a.md"]).stdout,
            b"staged B\n"
        );
        assert_eq!(
            std::fs::read(pop_case.root.join("notes/a.md")).unwrap(),
            b"working C\n"
        );
        private_commit(s, &pop_case.root);
        dupe_succeeds(s, &pop_case.root, &["add", "-u"]);
        private_commit(s, &pop_case.root);
        dupe_succeeds(s, &pop_case.root, &["push", "-q"]);
        dupe_succeeds(s, &pop_case.root, &["detach"]);
        detached(&pop_case.root);

        let staged_oid_str = std::str::from_utf8(&staged_oid).unwrap();
        let working_oid_str = std::str::from_utf8(&working_oid).unwrap();
        let remote_objects = s
            .git(["rev-list", "--objects", "--all"])
            .from(&pop_case.private_remote)
            .succeeds()
            .stdout;
        assert!(
            holds(&remote_objects, &staged_oid),
            "staged blob {staged_oid_str} missing from remote"
        );
        assert!(
            holds(&remote_objects, &working_oid),
            "working blob {working_oid_str} missing from remote"
        );
        assert_eq!(
            s.git(["show", "refs/heads/main^:notes/a.md"])
                .from(&pop_case.private_remote)
                .succeeds()
                .stdout,
            b"staged B\n"
        );
        assert_eq!(
            s.git(["show", "refs/heads/main:notes/a.md"])
                .from(&pop_case.private_remote)
                .succeeds()
                .stdout,
            b"working C\n"
        );
    });
}

#[test]
fn stash_pop_index_conflict_keeps_stash_entry_intact() {
    under_each_release(|s| {
        // When `HEAD` moved on the same file, `git dupe stash pop --index` fails and Git
        // keeps the stash entry (with `stash@{0}^2` intact) so nothing is lost.
        let conflict_case = s.pushed_workspace("stash-pop-conflict");
        write(&conflict_case.root, "notes/a.md", b"staged B\n");
        private_add(s, &conflict_case.root, "notes/a.md");
        write(&conflict_case.root, "notes/a.md", b"working C\n");
        s.private(&conflict_case.root)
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
        write(&conflict_case.root, "notes/a.md", b"advanced main\n");
        private_add(s, &conflict_case.root, "notes/a.md");
        private_commit(s, &conflict_case.root);
        dupe_succeeds(s, &conflict_case.root, &["push", "-q"]);
        assert_unpushed_refusal_and_runs(s, &conflict_case.root, "trace-stash-conflict");
        let failed_pop = s
            .git(["dupe", "stash", "pop", "-q", "--index"])
            .from(&conflict_case.root)
            .run();
        assert_ne!(failed_pop.end, End::Code(0), "{failed_pop:?}");
        assert!(
            !dupe_succeeds(s, &conflict_case.root, &["stash", "list"])
                .stdout
                .is_empty()
        );
        assert_eq!(
            dupe_succeeds(s, &conflict_case.root, &["show", "stash@{0}^2:notes/a.md"]).stdout,
            b"staged B\n"
        );
    });
}

#[test]
fn no_remote_stash_refusal_names_pop_index_and_drop() {
    under_each_release(|s| {
        let no_remote_root = s.dir().join("stash-no-remote");
        s.attached_project(&no_remote_root);
        write(&no_remote_root, "notes/a.md", b"base\n");
        private_add(s, &no_remote_root, "notes/a.md");
        private_commit(s, &no_remote_root);
        stash_change(s, &no_remote_root, b"stashed\n");
        let no_remote = s.git(["dupe", "detach"]).from(&no_remote_root).run();
        let no_remote_line = refusal(
            &no_remote,
            &[
                b"no remote is configured",
                b"'git dupe stash pop --index'",
                b"stopping on conflict where Git keeps the entry",
                b"commit staged changes before working-tree edits",
                b"'git dupe stash drop'",
                b"'git dupe detach --force'",
            ],
        );
        assert!(
            !holds(no_remote_line, b"'git dupe stash pop'"),
            "no-remote refusal offered plain stash pop without --index: {}",
            String::from_utf8_lossy(no_remote_line)
        );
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
