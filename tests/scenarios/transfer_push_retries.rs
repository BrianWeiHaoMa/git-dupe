//! Push retry hints keep the destination exact and preserve preview mode (`Holds/G18`
//! entries 1–3 and 5, G18, G25, S13):
//! - Non-plain options before `--` (bundles such as `-vv` or `-nv`, single-dash `=` bundles
//!   other than `-o`, abbreviations such as `--rep=`, `--dry-r`, or `--no-dry-r`, unknown
//!   options) use placeholder `<remote>` rather than naming a wrong remote or bare `pull`.
//! - Explicit deletions (`--delete`/`-d`) suppress entries 1–3 even beside a bundle.
//! - Entry 2 (upstream mismatch) fires on bare `git dupe push` only when Git's effective
//!   push remote equals `branch.<name>.remote` and conditions its placeholder wording.
//! - Entry 1 (no upstream, including unborn branch) preserves `--dry-run` on plain previews
//!   (including `-oci.skip=value -n origin` and `--repo -n -n origin`) and clears it after
//!   `--no-dry-run`.
//! - Bare rejected-push hints include `git dupe switch <branch>` guidance for pushes whose
//!   configured refspec sends another branch.
//! - G18's conservative public-place refusal scan stays intact under bundled/abbreviated
//!   options.

use std::path::Path;

use crate::harness::{
    End, Scenario, commit_here, committing, diverged, dupe_succeeds, hinted, holds, names, offered,
    runs_as_offered, text, under_each_release, unhinted, without_maintenance,
};

fn refs_in(s: &Scenario, bare: &Path) -> Vec<u8> {
    s.git(["for-each-ref", "--format=%(refname)"])
        .from(bare)
        .succeeds()
        .stdout
}

fn setup_origin_and_backup(
    s: &Scenario,
) -> (std::path::PathBuf, std::path::PathBuf, std::path::PathBuf) {
    without_maintenance(s);
    let t = s.transfer_workspace("workspace");
    let backup = s.dir().join("backup.git");
    s.bare_repository(&backup);
    s.git(["config", "maintenance.auto", "false"])
        .from(&backup)
        .succeeds();
    dupe_succeeds(
        s,
        &t.root,
        &["remote", "add", "origin", text(&t.private_remote)],
    );
    dupe_succeeds(s, &t.root, &["remote", "add", "backup", text(&backup)]);
    (t.root, t.private_remote, backup)
}

#[test]
fn non_plain_push_options_use_placeholder_remote_and_never_misdirect_to_origin() {
    under_each_release(|s| {
        let (root, private_remote, backup) = setup_origin_and_backup(s);
        dupe_succeeds(s, &root, &["config", "push.default", "upstream"]);

        let bundled = hinted(
            s,
            &root,
            &["push", "-vv", "backup"],
            &[b"'git dupe push -u <remote> HEAD'"],
        );
        assert_eq!(bundled.end, End::Code(128), "{bundled:?}");
        let hints = bundled.lines("hint");
        assert_eq!(hints.len(), 1, "{bundled:?}");
        assert!(!holds(hints[0], b"origin"), "{bundled:?}");
        assert!(refs_in(s, &private_remote).is_empty());
        assert!(refs_in(s, &backup).is_empty());

        let separate = unhinted(s, &root, &["push", "-v", "-v", "backup"]);
        assert_eq!(separate.end, End::Code(128), "{separate:?}");

        for words in [
            &["push", "-nv", "origin"][..],
            &["push", "--dry-r"],
            &["push", "-n", "--no-dry-r"],
            &["push", "-nooption=value", "origin"],
            &["push", "-dooption=value", "origin"],
        ] {
            let out = hinted(s, &root, words, &[b"'git dupe push -u <remote> HEAD'"]);
            assert_eq!(out.end, End::Code(128), "{words:?}: {out:?}");
            let hints = out.lines("hint");
            assert_eq!(hints.len(), 1, "{words:?}: {out:?}");
            assert!(!holds(hints[0], b"origin"), "{words:?}: {out:?}");
            assert!(!holds(hints[0], b"--dry-run"), "{words:?}: {out:?}");
        }

        // `-d`/`--delete` given as the separate value of an option is not `--delete`:
        // Git still refuses over no upstream, so entry 1 gives `<remote>`.
        for words in [
            &["push", "-o", "-d", "origin"][..],
            &["push", "-vo", "-d", "origin"],
            &["push", "--push-option", "-d", "origin"],
            &["push", "--push-opt", "--delete", "origin"],
            &["push", "--receive-pack", "-d", "origin"],
            &["push", "--exec", "-d", "origin"],
        ] {
            let out = hinted(s, &root, words, &[b"'git dupe push -u <remote> HEAD'"]);
            assert_eq!(out.end, End::Code(128), "{words:?}: {out:?}");
            let hints = out.lines("hint");
            assert_eq!(hints.len(), 1, "{words:?}: {out:?}");
            assert!(!holds(hints[0], b"origin"), "{words:?}: {out:?}");
        }

        // Explicit deletion suppresses branch-publishing hints even beside a bundle or
        // after an already-consumed `-o` value.
        for words in [
            &["push", "--delete", "-vv"][..],
            &["push", "-d", "-vv"],
            &["push", "-vo", "-o", "-d", "origin"],
            &["push", "--push-opt", "-o", "--delete", "origin"],
        ] {
            let out = unhinted(s, &root, words);
            assert_eq!(out.end, End::Code(128), "{words:?}: {out:?}");
        }
    });
}

#[test]
fn detached_push_uses_placeholder_for_non_plain_and_names_plain_repo() {
    under_each_release(|s| {
        let (root, private_remote, backup) = setup_origin_and_backup(s);
        dupe_succeeds(s, &root, &["checkout", "-q", "--detach"]);
        for words in [&["push", "-nv", "backup"][..], &["push", "--rep=backup"]] {
            let out = hinted(
                s,
                &root,
                words,
                &[b"'git dupe push <remote> HEAD:refs/heads/<branch>'"],
            );
            assert_eq!(out.end, End::Code(128), "{words:?}: {out:?}");
            let hints = out.lines("hint");
            assert_eq!(hints.len(), 1, "{words:?}: {out:?}");
            assert!(!holds(hints[0], b"origin"), "{words:?}: {out:?}");
        }
        let repo_eq = hinted(
            s,
            &root,
            &["push", "--repo=backup"],
            &[b"'git dupe push backup HEAD:refs/heads/<branch>'"],
        );
        assert_eq!(repo_eq.end, End::Code(128), "{repo_eq:?}");

        dupe_succeeds(s, &root, &["switch", "-q", "main"]);
        runs_as_offered(s, &root, b"git dupe push -u backup HEAD");
        assert!(refs_in(s, &private_remote).is_empty());
        assert_eq!(refs_in(s, &backup), b"refs/heads/main\n");
    });
}

#[test]
fn rejected_push_with_non_plain_options_and_bare_other_branch_guides_safely() {
    under_each_release(|s| {
        without_maintenance(s);
        let t = s.pushed_workspace("workspace");
        let root = &t.root;
        committing(s, root);
        diverged(s, &t, "first");

        for words in [&["push", "-nv", "origin", "main"][..], &["push", "-vv"]] {
            let out = hinted(
                s,
                root,
                words,
                &[
                    b"'git dupe pull <remote> <branch>'",
                    b"'git dupe fetch <remote>'",
                ],
            );
            assert_eq!(out.end, End::Code(1), "{words:?}: {out:?}");
            assert!(!holds(&out.stderr, b"fetch main"), "{words:?}: {out:?}");
            assert!(!holds(&out.stderr, b"pull main"), "{words:?}: {out:?}");
            assert!(
                !holds(&out.stderr, b"'git dupe pull'"),
                "{words:?}: {out:?}"
            );
        }

        // Bare push with `remote.origin.push` sending another branch still reminds the user
        // to switch before pulling.
        dupe_succeeds(s, root, &["branch", "topic", "HEAD"]);
        dupe_succeeds(
            s,
            root,
            &[
                "config",
                "remote.origin.push",
                "refs/heads/topic:refs/heads/main",
            ],
        );
        let bare = hinted(
            s,
            root,
            &["push"],
            &[b"'git dupe pull'", b"'git dupe switch <branch>'"],
        );
        assert_eq!(bare.end, End::Code(1), "{bare:?}");
    });
}

#[test]
fn upstream_mismatch_hint_requires_effective_push_remote_to_match_branch_remote() {
    under_each_release(|s| {
        without_maintenance(s);
        let t = s.pushed_workspace("workspace");
        let root = &t.root;
        committing(s, root);
        dupe_succeeds(s, root, &["branch", "-m", "notebook"]);
        commit_here(s, root, "on-notebook");

        let missing = s.dir().join("missing-backup.git");
        dupe_succeeds(s, root, &["remote", "add", "backup", text(&missing)]);

        for key in ["remote.pushDefault", "branch.notebook.pushRemote"] {
            dupe_succeeds(s, root, &["config", key, "backup"]);
            let bare = unhinted(s, root, &["push"]);
            assert_eq!(bare.end, End::Code(128), "{key}: {bare:?}");
            assert!(
                !holds(&bare.stderr, b"HEAD:refs/heads/main"),
                "{key}: {bare:?}"
            );

            let explicit = hinted(
                s,
                root,
                &["push", "origin"],
                &[
                    b"'git dupe push origin HEAD:refs/heads/main'",
                    b"'git dupe push origin HEAD'",
                ],
            );
            assert_eq!(explicit.end, End::Code(128), "{key}: {explicit:?}");
            dupe_succeeds(s, root, &["config", "--unset", key]);
        }

        dupe_succeeds(s, root, &["config", "remote.pushDefault", "origin"]);
        let matched = hinted(
            s,
            root,
            &["push"],
            &[
                b"'git dupe push origin HEAD:refs/heads/main'",
                b"'git dupe push origin HEAD'",
            ],
        );
        assert_eq!(matched.end, End::Code(128), "{matched:?}");
        let non_plain = hinted(
            s,
            root,
            &["push", "-vv", "backup"],
            &[
                b"where the push targeted the branch's upstream remote",
                b"'git dupe push <remote> HEAD:refs/heads/main'",
                b"'git dupe push <remote> HEAD'",
            ],
        );
        assert_eq!(non_plain.end, End::Code(128), "{non_plain:?}");
        let hints = non_plain.lines("hint");
        assert_eq!(hints.len(), 1, "{non_plain:?}");
        assert!(!holds(hints[0], b"origin"), "{non_plain:?}");
    });
}

#[test]
fn first_push_dry_run_preserves_preview_mode_and_respects_no_dry_run_last_wins() {
    under_each_release(|s| {
        without_maintenance(s);
        let t = s.transfer_workspace("workspace");
        let root = &t.root;
        dupe_succeeds(
            s,
            root,
            &["remote", "add", "origin", text(&t.private_remote)],
        );

        for words in [
            &["push", "--dry-run"][..],
            &["push", "-n"],
            &["push", "--no-dry-run", "-n"],
            &["push", "--dry-run", "origin"],
            &["push", "--no-dry-run", "--dry-run", "--repo=origin"],
            &["push", "-oci.skip=value", "-n", "origin"],
            &["push", "--repo", "-n", "-n", "origin"],
        ] {
            let out = hinted(
                s,
                root,
                words,
                &[b"'git dupe push --dry-run -u origin HEAD' previews pushing it and setting one"],
            );
            assert_eq!(out.end, End::Code(128), "{words:?}: {out:?}");
            let hints = out.lines("hint");
            assert_eq!(hints.len(), 1, "{words:?}: {out:?}");
            let cmd = offered(hints[0], b"no upstream: '", b"' previews pushing");
            runs_as_offered(s, root, cmd);
            assert!(refs_in(s, &t.private_remote).is_empty(), "{words:?}");
            assert_ne!(
                s.private(root)
                    .git(["config", "branch.main.merge"])
                    .run()
                    .end,
                End::Code(0),
                "{words:?}"
            );
        }

        for words in [
            &["push", "-n", "--no-dry-run"][..],
            &["push", "--dry-run", "--no-dry-run", "origin"],
        ] {
            let out = hinted(
                s,
                root,
                words,
                &[b"'git dupe push -u origin HEAD' pushes it and sets one"],
            );
            assert_eq!(out.end, End::Code(128), "{words:?}: {out:?}");
            assert!(!holds(&out.stderr, b"--dry-run"), "{words:?}: {out:?}");
        }

        dupe_succeeds(s, root, &["checkout", "-q", "--orphan", "fresh"]);
        let unborn = hinted(
            s,
            root,
            &["push", "--dry-run"],
            &[
                b"'git dupe commit'",
                b"'git dupe push --dry-run -u origin HEAD' previews pushing it and setting one",
            ],
        );
        assert_eq!(unborn.end, End::Code(128), "{unborn:?}");
    });
}

#[test]
fn g18_public_place_refusal_stays_intact_under_bundled_and_abbreviated_options() {
    under_each_release(|s| {
        without_maintenance(s);
        let t = s.transfer_workspace("workspace");
        let root = &t.root;
        dupe_succeeds(s, root, &["config", "remote.pushDefault", "."]);
        for words in [
            &["push", "-vv", "elsewhere"][..],
            &["push", "-nv", "elsewhere"],
            &["push", "--rep=elsewhere"],
        ] {
            let out = s
                .git(["dupe"].into_iter().chain(words.iter().copied()))
                .from(root)
                .run();
            assert_eq!(out.end, End::Code(128), "{words:?}: {out:?}");
            let fatal = out.only_line("fatal");
            names(fatal, b"remote.pushdefault");
            names(fatal, b"git dupe git");
        }
    });
}
