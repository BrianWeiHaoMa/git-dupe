//! `git dupe detach` and the list of what public Git tracks, which it takes before it
//! deletes anything (G3, G21, `Composition/Keeper` **Remove**): a detach that list stops
//! has changed nothing, and while Git answers it, another worktree's commands go on.

use std::fs;

use crate::harness::{
    End, ForwardEffect, SIGTERM, Tree, Worktree, daily_warnings, detached, holds, lived_in,
    now_visible, signalled_git, unchanged, under_each_release, warnings, write,
};

/// The public listing's words, up to its paths; the private listing has no `--`.
const PUBLIC_LISTING: [&str; 4] = ["ls-files", "-z", "--full-name", "--"];

#[test]
fn a_listing_killed_by_a_signal_leaves_the_rules_and_the_repository_and_force_completes_it() {
    under_each_release(|s| {
        if !s.child_signals("detach_listing") {
            return;
        }
        let control = signalled_git(s, &PUBLIC_LISTING.join(" "));
        let commands: [(&str, &[&str]); 2] = [
            ("signalled", &["dupe", "detach"]),
            ("signalled-force", &["dupe", "detach", "--force"]),
        ];
        for (name, words) in commands {
            let root = s.pushed_workspace(name).root;
            lived_in(&root);
            let exclude = fs::read(root.join(".git/info/exclude")).unwrap();
            let private = Tree::of(&root.join(".git/dupe"));
            let files = Tree::working(&root);
            let signalled = s
                .git(words)
                .from(&root)
                .variable("GIT_EXEC_PATH", &control)
                .run();
            assert_eq!(signalled.end, End::Code(128 + SIGTERM), "{signalled:?}");
            assert!(signalled.stdout.is_empty(), "{signalled:?}");
            assert!(signalled.stderr.is_empty(), "{signalled:?}");
            assert_eq!(fs::read(root.join(".git/info/exclude")).unwrap(), exclude);
            unchanged(&private, &root.join(".git/dupe"));

            let output = s.git(["dupe", "detach", "--force"]).from(&root).succeeds();
            warnings(&output, daily_warnings());
            detached(&root);
            assert!(files.changed_in(&Tree::working(&root)).is_empty());
        }
    });
}

#[test]
fn another_worktree_hides_a_path_while_the_listing_runs_and_detach_reads_the_file_after_it() {
    under_each_release(|s| {
        let main = s.dir().join("main");
        s.attached_project(&main);
        let linked = s.dir().join("linked");
        s.linked_worktree(&main, &linked);
        s.init(&linked);
        write(&linked, "personal/todo.md", b"only here\n");
        write(&linked, "scratch", b"only here\n");
        s.git(["dupe", "hide", "personal", "scratch"])
            .from(&linked)
            .succeeds();
        let (main, linked) = (Worktree::read(s, &main), Worktree::read(s, &linked));
        let exclude = main.common_directory.join("info/exclude");
        let own = linked.region_bytes();
        let files = Tree::of(&linked.root);

        let forwarded = s.forwarded(
            "listing-control",
            &["detach", "--force"],
            false,
            &PUBLIC_LISTING,
            ForwardEffect::Pause,
        );
        let mut detaching = forwarded.start(&linked.root);
        detaching.selected();
        assert!(holds(&fs::read(&exclude).unwrap(), &own));
        // `hide` takes the lock on the file, so this one ends only while `detach` has not.
        s.git(["dupe", "hide", "personal"])
            .from(&main.root)
            .succeeds();
        let hidden_meanwhile = main.region_bytes();
        assert!(holds(&hidden_meanwhile, b"/personal\n"));
        assert!(holds(&fs::read(&exclude).unwrap(), &own));
        let around = linked.region().unwrap();
        let expected = [around.before, around.after].concat();

        let output = detaching.release();
        assert_eq!(output.end, End::Code(0), "{output:?}");
        assert!(output.stdout.is_empty(), "{output:?}");
        let hidden_by_main = |path: &str| {
            format!(
                "{path} stands here and is hidden by the main worktree alone: public Git \
                 ignores it here, and this worktree does not hide it"
            )
            .into_bytes()
        };
        warnings(
            &output,
            vec![
                hidden_by_main(".gitdupe"),
                hidden_by_main("personal"),
                now_visible("scratch"),
            ],
        );
        assert_eq!(fs::read(&exclude).unwrap(), expected);
        assert_eq!(main.region_bytes(), hidden_meanwhile);
        assert!(!linked.private_directory().exists());
        unchanged(&files, &linked.root);
    });
}
