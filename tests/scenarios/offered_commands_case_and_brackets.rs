//! Offered commands stay exact under `GIT_ICASE_PATHSPECS=1` and runnable from `-C`
//! directories holding `*`, `?`, or `[` (F5, G2, G8, G9, G11, G13, G14, G19, G25, `Product`
//! seventh limit):
//! - With `GIT_ICASE_PATHSPECS=1` exported (or via `git --icase-pathspecs dupe …`), offered
//!   commands from `clone` (`restore`/`commit`, including digits-only `123` beside
//!   `GIT_LITERAL_PATHSPECS=1`), `settle`'s tracked-by-both warnings (`git dupe rm --cached`
//!   and `git rm --cached`), `add`'s publicly-tracked refusal, `hide`, and the publicly-tracked
//!   `.gitdupe` refusal select only the exact named spelling without touching a sibling
//!   differing only in ASCII case.
//! - User-typed passthrough commands keep honoring `GIT_ICASE_PATHSPECS` per G19.
//! - After `git -C '<dir>' dupe hide <operand>` or `add` inside a directory holding `[`, `*`,
//!   or `?` (including spaces, single quotes, `!`, nonexistent subdirectories, ignored files,
//!   and `.` itself — using `./.` for `add`), executing the offered commands from the root
//!   through a POSIX shell acts on only the exact path; nested worktrees and bare repositories
//!   with bracketed names get safe `.gitdupe` edit prose instead of `git -C`.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use crate::harness::{
    End, Scenario, committing, equates_spellings, holds, name_accepted, names, offered,
    private_add, private_commit, privately_tracked, publicly_tracked, run_as_offered,
    runs_as_offered, runs_as_offered_under, runs_as_offered_with, under_each_release, write,
};

const BRACKET_OFFERED: &str = "a bracketed or wildcard directory offered by hide";

fn tracked(paths: &[Vec<u8>], path: &str) -> bool {
    paths.contains(&path.as_bytes().to_vec())
}

fn hidden_decoy(s: &Scenario, root: &Path) {
    write(root, "decoy/d.md", b"untouched\n");
    s.git(["dupe", "hide", "decoy"]).from(root).succeeds();
}

#[test]
fn clone_offers_touch_only_exact_spelling_under_git_icase_pathspecs() {
    under_each_release(|s| {
        let case_insensitive = equates_spellings(s.dir());
        let m = s.second_machine("clone-icase");
        let (first, second) = (&m.first.root, &m.root);
        let remote = m.first.private_remote.to_str().unwrap();

        write(first, "draft", b"private-lower\n");
        private_add(s, first, "draft");
        write(first, "123", b"private-digits\n");
        private_add(s, first, "123");
        if !case_insensitive {
            write(first, "Draft", b"private-upper\n");
            private_add(s, first, "Draft");
        }
        private_commit(s, first);
        s.private(first)
            .git(["push", "-q", "origin", "main"])
            .succeeds();

        if !case_insensitive {
            write(second, "Draft", b"public-upper\n");
            s.git(["add", "Draft"]).from(second).succeeds();
            s.commit_public(second);
            write(second, "Draft", b"edited-public-upper\n");
        }
        write(second, "draft", b"local-lower\n");
        write(second, "123", b"local-digits\n");

        let cloned = s
            .git(["dupe", "clone", remote])
            .from(second)
            .variable("GIT_ICASE_PATHSPECS", "1")
            .succeeds();
        let warnings = cloned.lines("warning");
        let line_for = |prefix: &str| {
            *warnings
                .iter()
                .find(|line| line.starts_with(prefix.as_bytes()))
                .unwrap_or_else(|| panic!("no warning for {prefix}: {cloned:?}"))
        };

        let restore_draft = offered(
            line_for("draft was kept as it was and differs"),
            b"keeps it, '",
            b"' run from the root replaces it",
        );
        runs_as_offered_under(s, second, restore_draft, Some("GIT_ICASE_PATHSPECS"));
        assert_eq!(fs::read(second.join("draft")).unwrap(), b"private-lower\n");
        if !case_insensitive {
            assert_eq!(
                fs::read(second.join("Draft")).unwrap(),
                b"edited-public-upper\n"
            );
        }

        let restore_digits = offered(
            line_for("123 was kept as it was and differs"),
            b"keeps it, '",
            b"' run from the root replaces it",
        );
        runs_as_offered_with(
            s,
            second,
            restore_digits,
            &[("GIT_ICASE_PATHSPECS", "1"), ("GIT_LITERAL_PATHSPECS", "1")],
        );
        assert_eq!(fs::read(second.join("123")).unwrap(), b"private-digits\n");

        let m2 = s.second_machine("clone-commit-icase");
        let (first2, second2) = (&m2.first.root, &m2.root);
        write(first2, "draft", b"private-lower\n");
        private_add(s, first2, "draft");
        if !case_insensitive {
            write(first2, "Draft", b"private-upper\n");
            private_add(s, first2, "Draft");
        }
        private_commit(s, first2);
        s.private(first2)
            .git(["push", "-q", "origin", "main"])
            .succeeds();
        write(second2, "draft", b"local-lower\n");
        if !case_insensitive {
            write(second2, "Draft", b"local-upper\n");
        }
        let cloned2 = s
            .git([
                "--icase-pathspecs",
                "dupe",
                "clone",
                m2.first.private_remote.to_str().unwrap(),
            ])
            .from(second2)
            .succeeds();
        committing(s, second2);
        let commit_draft = offered(
            cloned2
                .lines("warning")
                .into_iter()
                .find(|line| line.starts_with(b"draft was kept as it was and differs"))
                .unwrap(),
            b"version; '",
            b"' run from the root keeps it",
        );
        runs_as_offered_with(
            s,
            second2,
            commit_draft,
            &[
                ("GIT_ICASE_PATHSPECS", "1"),
                ("GIT_EDITOR", "printf 'Keep lower\\n' >"),
            ],
        );
        assert_eq!(
            s.private(second2)
                .git(["show", "--name-only", "--format=", "HEAD"])
                .succeeds()
                .stdout,
            b"draft\n"
        );
        if !case_insensitive {
            assert_eq!(
                s.private(second2)
                    .git(["diff", "--name-only", "-z"])
                    .succeeds()
                    .stdout,
                b"Draft\0"
            );
        }
    });
}

#[test]
fn settle_add_hide_and_gitdupe_offers_touch_only_exact_spelling_under_icase() {
    under_each_release(|s| {
        let case_insensitive = equates_spellings(s.dir());

        // 1. Tracked-by-both private and public `rm --cached` offers touch only `notes`.
        for remove_public in [false, true] {
            let root = s.dir().join(format!("both-icase-{remove_public}"));
            s.attached_project(&root);
            write(&root, "notes", b"lower\n");
            private_add(s, &root, "notes");
            if !case_insensitive {
                write(&root, "Notes", b"upper\n");
                private_add(s, &root, "Notes");
            }
            private_commit(s, &root);
            s.git(["add", "-f", "notes"]).from(&root).succeeds();
            if !case_insensitive {
                s.git(["add", "-f", "Notes"]).from(&root).succeeds();
            }
            s.commit_public(&root);

            let status = s
                .git(["dupe", "status"])
                .from(&root)
                .variable("GIT_ICASE_PATHSPECS", "1")
                .succeeds();
            let line = status
                .lines("warning")
                .into_iter()
                .find(|line| line.starts_with(b"notes is tracked by both"))
                .unwrap();
            if !remove_public {
                let cmd = offered(line, b"from the root, '", b"' stops the private repository");
                runs_as_offered_under(s, &root, cmd, Some("GIT_ICASE_PATHSPECS"));
                assert!(!tracked(&privately_tracked(s, &root), "notes"));
                if !case_insensitive {
                    assert!(tracked(&privately_tracked(s, &root), "Notes"));
                }
            } else {
                let cmd = offered(line, b"tracking it and '", b"' stops the public one");
                runs_as_offered_under(s, &root, cmd, Some("GIT_ICASE_PATHSPECS"));
                assert!(!tracked(&publicly_tracked(s, &root), "notes"));
                if !case_insensitive {
                    assert!(tracked(&publicly_tracked(s, &root), "Notes"));
                }
            }
        }

        // 2. `add` publicly-tracked refusal, `hide` offers under icase, and G19 passthrough.
        let root = s.dir().join("add-hide-icase");
        s.attached_project(&root);
        write(&root, "notes", b"pub-lower\n");
        s.git(["add", "notes"]).from(&root).succeeds();
        if !case_insensitive {
            write(&root, "Notes", b"pub-upper\n");
            s.git(["add", "Notes"]).from(&root).succeeds();
        }
        s.commit_public(&root);

        let refused = s
            .git(["dupe", "add", "notes"])
            .from(&root)
            .variable("GIT_ICASE_PATHSPECS", "1")
            .run();
        assert_eq!(refused.end, End::Code(128), "{refused:?}");
        let fatal = refused.only_line("fatal");
        let removal = offered(fatal, b"run from the root, '", b"' first, ");
        let addition = offered(fatal, b", then '", b"' makes it private");
        runs_as_offered_under(s, &root, removal, Some("GIT_ICASE_PATHSPECS"));
        assert!(!tracked(&publicly_tracked(s, &root), "notes"));
        if !case_insensitive {
            assert!(tracked(&publicly_tracked(s, &root), "Notes"));
        }
        runs_as_offered_under(s, &root, addition, Some("GIT_ICASE_PATHSPECS"));
        assert!(tracked(&privately_tracked(s, &root), "notes"));
        if !case_insensitive {
            assert!(!tracked(&privately_tracked(s, &root), "Notes"));
        }

        // `hide` under `GIT_ICASE_PATHSPECS=1`: offered `add` and `unhide` act only on `memo`.
        write(&root, "memo", b"lower\n");
        if !case_insensitive {
            write(&root, "Memo", b"upper\n");
        }
        let hidden = s
            .git(["dupe", "hide", "memo"])
            .from(&root)
            .variable("GIT_ICASE_PATHSPECS", "1")
            .succeeds();
        let hint = hidden.only_line("hint");
        runs_as_offered_under(
            s,
            &root,
            offered(hint, b"run from the root, '", b"' versions it"),
            Some("GIT_ICASE_PATHSPECS"),
        );
        assert!(tracked(&privately_tracked(s, &root), "memo"));
        if !case_insensitive {
            assert!(!tracked(&privately_tracked(s, &root), "Memo"));
        }

        // Publicly tracked `.gitdupe` refusal under `GIT_ICASE_PATHSPECS=1` removes only
        // `.gitdupe` and leaves `.GITDUPE` tracked.
        let gd_root = s.dir().join("gitdupe-icase");
        s.attached_project(&gd_root);
        write(&gd_root, ".gitdupe", b"");
        s.git(["add", "-f", ".gitdupe"]).from(&gd_root).succeeds();
        if !case_insensitive {
            write(&gd_root, ".GITDUPE", b"project-file\n");
            s.git(["add", "-f", ".GITDUPE"]).from(&gd_root).succeeds();
        }
        let gd_refused = s
            .git(["dupe", "hide", "draft"])
            .from(&gd_root)
            .variable("GIT_ICASE_PATHSPECS", "1")
            .run();
        assert_eq!(gd_refused.end, End::Code(128), "{gd_refused:?}");
        let gd_fatals = gd_refused.lines("fatal");
        assert_eq!(gd_fatals.len(), 1, "{gd_refused:?}");
        let gd_rm = offered(gd_fatals[0], b"run '", b"' from the root first");
        runs_as_offered_under(s, &gd_root, gd_rm, Some("GIT_ICASE_PATHSPECS"));
        assert!(!tracked(&publicly_tracked(s, &gd_root), ".gitdupe"));
        if !case_insensitive {
            assert!(tracked(&publicly_tracked(s, &gd_root), ".GITDUPE"));
        }

        // G19 preservation: user-typed passthrough commands still honor `GIT_ICASE_PATHSPECS`.
        if !case_insensitive {
            private_add(s, &root, "Memo");
            let icase_env = s
                .git(["dupe", "ls-files", "--", "memo"])
                .from(&root)
                .variable("GIT_ICASE_PATHSPECS", "1")
                .succeeds();
            let icase_flag = s
                .git(["--icase-pathspecs", "dupe", "ls-files", "--", "memo"])
                .from(&root)
                .succeeds();
            assert_eq!(icase_env.stdout, b"Memo\nmemo\n");
            assert_eq!(icase_flag.stdout, b"Memo\nmemo\n");
        }
    });
}

#[test]
fn hide_from_metacharacter_directories_offers_runnable_dash_c_commands() {
    under_each_release(|s| {
        let root = s.dir().join("brackets");
        s.attached_project(&root);
        hidden_decoy(s, &root);

        let app = root.join("app");
        fs::create_dir_all(&app).unwrap();
        let mut cases: Vec<(&str, &str, &str, &str, &str)> = vec![
            ("[slug]", "app/[slug]", "draft", "draft", "app/[slug]/draft"),
            (
                "[slug]",
                "app/[slug]",
                "sub/draft",
                "draft",
                "app/[slug]/sub/draft",
            ),
            (
                "*route*",
                "app/*route*",
                "draft",
                "draft",
                "app/*route*/draft",
            ),
            ("?x", "app/?x", "draft", "draft", "app/?x/draft"),
            (
                "[slug] it's",
                "app/[slug] it's",
                "draft",
                "draft",
                "app/[slug] it's/draft",
            ),
            (
                "[slug]!",
                "app/[slug]!",
                "draft",
                "draft",
                "app/[slug]!/draft",
            ),
            (
                "[slug]",
                "app/[slug]",
                "./:colon",
                ":colon",
                "app/[slug]/:colon",
            ),
        ];
        cases.retain(|&(dir_part, _, _, leaf_part, _)| {
            name_accepted(&app, dir_part.as_bytes(), BRACKET_OFFERED)
                && name_accepted(&app, leaf_part.as_bytes(), BRACKET_OFFERED)
        });

        for &(_, dir, typed, _, full) in &cases {
            fs::create_dir_all(root.join(dir)).unwrap();
            let present = typed != "sub/draft";
            if present {
                write(&root, full, b"note\n");
            }
            let hidden = s
                .git(["-C", dir, "dupe", "hide", "--", typed])
                .from(&root)
                .succeeds();
            let hint = hidden.only_line("hint");
            assert_eq!(holds(hint, b"nothing stands there yet"), !present, "{full}");
            let add = offered(hint, b"run from the root, '", b"' versions it");
            let unhide = offered(hint, b"as ignored, and '", b"' stops hiding it");

            if !present {
                write(&root, full, b"created later\n");
            }
            let before: BTreeSet<Vec<u8>> = privately_tracked(s, &root).into_iter().collect();
            runs_as_offered(s, &root, add);
            let mut expected = before;
            expected.insert(full.as_bytes().to_vec());
            let after: BTreeSet<Vec<u8>> = privately_tracked(s, &root).into_iter().collect();
            assert_eq!(after, expected, "{full}");

            runs_as_offered(s, &root, unhide);
            assert_eq!(fs::read(root.join(".gitdupe")).unwrap(), b"decoy\n");
        }

        // Ignored file inside `ignored-box/[slug]`: plain `add` exits 1, `-f` stages it alone.
        write(&root, ".gitignore", b"ignored-box/\n");
        let ign_dir = "ignored-box/[slug]";
        let ign_file = "ignored-box/[slug]/secret";
        write(&root, ign_file, b"secret\n");
        let hidden = s
            .git(["-C", ign_dir, "dupe", "hide", "secret"])
            .from(&root)
            .succeeds();
        let hint = hidden.only_line("hint");
        let plain = offered(hint, b"run from the root, '", b"' versions it");
        let forced = offered(hint, b", or '", b"' where Git refuses that as ignored");
        let unhide = offered(hint, b"as ignored, and '", b"' stops hiding it");
        let before = privately_tracked(s, &root);
        assert_eq!(run_as_offered(s, &root, plain).end, End::Code(1));
        assert_eq!(privately_tracked(s, &root), before);
        runs_as_offered(s, &root, forced);
        assert!(tracked(&privately_tracked(s, &root), ign_file));
        runs_as_offered(s, &root, unhide);
        assert_eq!(fs::read(root.join(".gitdupe")).unwrap(), b"decoy\n");
    });
}

#[test]
fn hide_and_add_on_bracketed_directory_itself_offer_literal_add_and_unhide() {
    under_each_release(|s| {
        let root = s.dir().join("brackets-dot");
        s.attached_project(&root);
        hidden_decoy(s, &root);

        // Hiding the bracketed directory itself: `add -- ./.` versions it, `unhide -- .` stops.
        let dot_dir = "dot/[slug]";
        let dot_file = "dot/[slug]/item";
        write(&root, dot_file, b"dot-item\n");
        let hidden_dot = s
            .git(["-C", dot_dir, "dupe", "hide", "."])
            .from(&root)
            .succeeds();
        let dot_hint = hidden_dot.only_line("hint");
        runs_as_offered(
            s,
            &root,
            offered(dot_hint, b"run from the root, '", b"' versions it"),
        );
        assert!(tracked(&privately_tracked(s, &root), dot_file));
        assert!(!tracked(&privately_tracked(s, &root), "decoy/d.md"));
        runs_as_offered(
            s,
            &root,
            offered(dot_hint, b"as ignored, and '", b"' stops hiding it"),
        );
        assert_eq!(fs::read(root.join(".gitdupe")).unwrap(), b"decoy\n");

        // Ignored bracketed directory: plain `add -- ./.` exits 1, `-f -- ./.` stages it.
        write(&root, ".gitignore", b"ignored-box/\n");
        let ign_dir = "ignored-box/[dot]";
        let ign_file = "ignored-box/[dot]/item";
        write(&root, ign_file, b"ign-dot\n");
        let hidden_ign = s
            .git(["-C", ign_dir, "dupe", "hide", "."])
            .from(&root)
            .succeeds();
        let ign_hint = hidden_ign.only_line("hint");
        let ign_plain = offered(ign_hint, b"run from the root, '", b"' versions it");
        let ign_forced = offered(ign_hint, b", or '", b"' where Git refuses that as ignored");
        let ign_unhide = offered(ign_hint, b"as ignored, and '", b"' stops hiding it");
        assert_eq!(run_as_offered(s, &root, ign_plain).end, End::Code(1));
        assert!(!tracked(&privately_tracked(s, &root), ign_file));
        runs_as_offered(s, &root, ign_forced);
        assert!(tracked(&privately_tracked(s, &root), ign_file));
        runs_as_offered(s, &root, ign_unhide);
        assert_eq!(fs::read(root.join(".gitdupe")).unwrap(), b"decoy\n");

        // `add` hiding a new directory and refusing a publicly tracked file inside `app/[slug]`.
        write(&root, "app/[slug]/newdir/a.md", b"in-dir\n");
        let added = s
            .git(["-C", "app/[slug]", "dupe", "add", "newdir/"])
            .from(&root)
            .succeeds();
        runs_as_offered(
            s,
            &root,
            offered(
                added.only_line("hint"),
                b"run from the root, '",
                b"' stops hiding it",
            ),
        );
        assert_eq!(fs::read(root.join(".gitdupe")).unwrap(), b"decoy\n");

        write(&root, "app/[slug]/pub.txt", b"shared\n");
        s.git(["add", "--", ":(literal)app/[slug]/pub.txt"])
            .from(&root)
            .succeeds();
        // Publicly tracked regular file `box[1]` replaced on disk by a directory.
        write(&root, "box[1]", b"old-file\n");
        s.git(["add", "--", ":(literal)box[1]"])
            .from(&root)
            .succeeds();
        s.commit_public(&root);
        fs::remove_file(root.join("box[1]")).unwrap();
        write(&root, "box[1]/draft", b"new-dir-file\n");

        for (dir, operand, expected_priv) in [
            ("app/[slug]", "pub.txt", "app/[slug]/pub.txt"),
            ("box[1]", "./.", "box[1]/draft"),
        ] {
            let refused = s
                .git(["-C", dir, "dupe", "add", "--", operand])
                .from(&root)
                .run();
            assert_eq!(refused.end, End::Code(128), "{dir} {operand}: {refused:?}");
            let fatal = refused.only_line("fatal");
            runs_as_offered(
                s,
                &root,
                offered(fatal, b"run from the root, '", b"' first, "),
            );
            runs_as_offered(s, &root, offered(fatal, b", then '", b"' makes it private"));
            assert!(
                tracked(&privately_tracked(s, &root), expected_priv),
                "{dir} {operand}"
            );
        }
    });
}

#[test]
fn hide_inside_bracketed_nested_or_bare_repository_uses_gitdupe_edit_prose() {
    under_each_release(|s| {
        let root = s.dir().join("brackets-nested");
        s.attached_project(&root);

        let nested = root.join("nested[");
        fs::create_dir_all(&nested).unwrap();
        s.git(["init", "-q", "-b", "main"]).from(&nested).succeeds();

        let bare = root.join("cache[1]");
        fs::create_dir_all(&bare).unwrap();
        s.git(["init", "--bare", "-q"]).from(&bare).succeeds();

        for dir in ["nested[", "cache[1]"] {
            let hidden = s
                .git([
                    "-C",
                    dir,
                    "--git-dir=../.git",
                    "--work-tree=..",
                    "dupe",
                    "hide",
                    ".",
                ])
                .from(&root)
                .succeeds();
            let hint = hidden.only_line("hint");
            assert!(!holds(hint, b"git -C "), "{dir}: {hidden:?}");
            assert!(!holds(hint, b"git dupe unhide"), "{dir}: {hidden:?}");
            names(hint, b"'git dupe add -- .gitdupe'");
        }
    });
}
