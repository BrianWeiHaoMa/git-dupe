//! The hint after `git dupe push <remote>/<branch>` exiting 128 (`Holds/G18`, G25, R5):
//! where `<remote>` is a configured private remote, `<branch>` is non-empty, and
//! `<remote>/<branch>` is neither a configured remote nor an existing local repository path
//! (`X`, `X/.git`, `X.git`, `X.git/.git`, S13), git-dupe follows Git's output with one
//! `hint:` naming `git dupe push <remote> <branch>` and noting that plain `git push` acts
//! on the project's repository, without parsing Git's stderr.

use std::fs;
use std::path::Path;

use crate::harness::{
    End, Scenario, dupe_succeeds, hinted, holds, succeeded_without_a_hint, text,
    under_each_release, unhinted, without_maintenance,
};

const REF_TYPO: [&[u8]; 2] = [
    b"'git dupe push origin main'",
    b"plain 'git push' acts on the project's repository",
];

fn dupe(s: &Scenario, root: &Path, words: &[&str]) {
    dupe_succeeds(s, root, words);
}

#[test]
fn push_remote_slash_branch_exiting_128_names_git_dupe_push_remote_branch() {
    under_each_release(|s| {
        without_maintenance(s);
        let t = s.transfer_workspace("workspace");
        let root = &t.root;
        dupe(
            s,
            root,
            &["remote", "add", "origin", text(&t.private_remote)],
        );

        // No upstream yet: exits 128 with `<remote>/<branch>` hint.
        let ours = hinted(s, root, &["push", "origin/main"], &REF_TYPO);
        assert_eq!(ours.end, End::Code(128), "{ours:?}");

        // Nested refspec splits at the first `/` and describes it as a refspec.
        let nested = hinted(
            s,
            root,
            &["push", "origin/feature/x"],
            &[
                b"and the refspec feature/x",
                b"'git dupe push origin feature/x'",
            ],
        );
        assert_eq!(nested.end, End::Code(128), "{nested:?}");

        // `--dry-run` / `-n` is preserved in the suggested command so following it does not
        // perform a real push.
        for words in [
            &["push", "--dry-run", "origin/main"][..],
            &["push", "-n", "origin/main"],
        ] {
            let dry = hinted(
                s,
                root,
                words,
                &[
                    b"'git dupe push --dry-run origin main'",
                    b"plain 'git push' acts on the project's repository",
                ],
            );
            assert_eq!(dry.end, End::Code(128), "{words:?}: {dry:?}");
        }
        succeeded_without_a_hint(
            &s.git(["dupe", "push", "--dry-run", "origin", "main"])
                .from(root)
                .run(),
        );
        let refs = s
            .git(["for-each-ref", "--format=%(refname)"])
            .from(&t.private_remote)
            .succeeds();
        assert_eq!(refs.stdout, b"", "dry-run must not push to remote");

        // A bundled option that `read_plainly` does not read cannot redirect a push for
        // another remote (`backup`) to `origin`.
        let stale = s.dir().join("missing-backup.git");
        dupe(s, root, &["remote", "add", "backup", text(&stale)]);
        dupe(s, root, &["branch", "origin/routing-check"]);
        let bundled = unhinted(s, root, &["push", "-qv", "backup", "origin/routing-check"]);
        assert_eq!(bundled.end, End::Code(128), "{bundled:?}");
        dupe(s, root, &["branch", "-D", "origin/routing-check"]);
        dupe(s, root, &["remote", "remove", "backup"]);

        // Help requests and `git dupe git` get no hint.
        for words in [
            &["push", "origin/main", "-h"][..],
            &["push", "origin/main", "--help"],
        ] {
            unhinted(s, root, words);
        }

        // Following the hint command pushes cleanly, and the hint still fires once an
        // upstream is configured or on a detached `HEAD`.
        succeeded_without_a_hint(&s.git(["dupe", "push", "origin", "main"]).from(root).run());
        dupe(s, root, &["branch", "--set-upstream-to=origin/main"]);
        let with_upstream = hinted(s, root, &["push", "origin/main"], &REF_TYPO);
        assert_eq!(with_upstream.end, End::Code(128), "{with_upstream:?}");

        dupe(s, root, &["checkout", "-q", "--detach"]);
        let detached = hinted(s, root, &["push", "origin/main"], &REF_TYPO);
        assert_eq!(detached.end, End::Code(128), "{detached:?}");
        assert!(
            !holds(&detached.stderr, b"HEAD:refs/heads/<branch>"),
            "{detached:?}"
        );
    });
}

#[test]
fn literal_slash_remote_unconfigured_prefix_empty_branch_or_local_path_gets_no_ref_typo_hint() {
    under_each_release(|s| {
        without_maintenance(s);
        let t = s.transfer_workspace("workspace");
        let root = &t.root;
        dupe(
            s,
            root,
            &["remote", "add", "origin", text(&t.private_remote)],
        );
        dupe(s, root, &["push", "-q", "-u", "origin", "main"]);

        // Unconfigured prefix, empty branch suffix, deletion flags, or a refspec present: no hint.
        for words in [
            &["push", "bogus/main"][..],
            &["push", "origin/"],
            &["push", "origin/main", "main"],
            &["push", "-d", "origin/main"],
            &["push", "--delete", "origin/main"],
        ] {
            let out = unhinted(s, root, words);
            assert_eq!(out.end, End::Code(128), "{words:?}: {out:?}");
        }

        // A configured remote literally named `origin/main` (configured via `config` so
        // Git 2.56's `remote add` subset check does not reject it, pointing to a missing
        // path so it still exits 128): must not get the `<remote>/<branch>` typo hint.
        let missing = s.dir().join("missing-slash-remote.git");
        dupe(
            s,
            root,
            &["config", "remote.origin/main.url", text(&missing)],
        );
        let configured = unhinted(s, root, &["push", "origin/main"]);
        assert_eq!(configured.end, End::Code(128), "{configured:?}");
        dupe(s, root, &["config", "--unset", "remote.origin/main.url"]);

        // An existing local path at `origin/main` or `origin/other.git`: no typo hint.
        fs::create_dir_all(root.join("origin/main")).unwrap();
        let local_dir = unhinted(s, root, &["push", "origin/main"]);
        assert_eq!(local_dir.end, End::Code(128), "{local_dir:?}");
        fs::remove_dir_all(root.join("origin")).unwrap();

        fs::create_dir_all(root.join("origin/other.git")).unwrap();
        let local_dot_git = unhinted(s, root, &["push", "origin/other"]);
        assert_eq!(local_dot_git.end, End::Code(128), "{local_dot_git:?}");
        fs::remove_dir_all(root.join("origin")).unwrap();

        // Deletion flags on a detached HEAD also suppress unrelated detached-HEAD advice.
        dupe(s, root, &["checkout", "-q", "--detach"]);
        for words in [
            &["push", "-d", "origin/main"][..],
            &["push", "--delete", "origin/main"],
            &["push", "-n", "-d", "origin/main"],
        ] {
            let out = unhinted(s, root, words);
            assert_eq!(out.end, End::Code(128), "{words:?}: {out:?}");
        }
    });
}
