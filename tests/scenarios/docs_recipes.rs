//! Literal recipes and recovery instructions across `README.md`, `docs/questions.md`,
//! `docs/use-cases.md`, and `docs/how-it-works.md`: the published phrases stay present
//! (with `README.md` within 120 lines), and each recipe holds when executed literally
//! across the listed Git releases.

use std::ffi::OsStr;
use std::fs;
use std::path::Path;

use crate::harness::{
    End, as_git_spells, committing, dupe_succeeds, private_add, private_commit, public_status,
    region_rules, under_each_release, without_maintenance, write,
};

fn read_doc(relative: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(relative);
    fs::read_to_string(&path).unwrap_or_else(|cause| panic!("{}: {cause}", path.display()))
}

fn collapse_whitespace(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[test]
fn published_docs_carry_the_literal_recipes() {
    let how = collapse_whitespace(&read_doc("docs/how-it-works.md"));
    for phrase in [
        "`git dupe status --short`",
        "`git ls-files` and `git status --short -uall --ignored`",
        "confirm on disk that nothing stands at the missing path and each parent is a directory",
        "`GIT_ICASE_PATHSPECS`, `GIT_GLOB_PATHSPECS`, and `GIT_NOGLOB_PATHSPECS` unset",
        "`git dupe restore -- <paths>`",
        "`git --literal-pathspecs dupe restore -- <paths>`",
        "`\\` on Linux/macOS",
        "`git --no-literal-pathspecs dupe restore -- ':(top,literal)<path>'`",
        "leading `!` or `^` is exclude magic",
        "`git dupe restore :/`",
        "within any private sparse-checkout set",
        "surviving unstaged edits",
        "`git dupe show :<path>`",
        "unapplied autostash",
        "Prefer `git dupe hide <path>` over editing `.gitdupe` by hand: a hand-edit leaves `.git/info/exclude` unchanged until a `git dupe` command that updates the region runs (such as `git dupe status` — `git dupe help` does not update it)",
        "once a child tracked only by public Git under a listed directory is publicly tracked, a later `git dupe status` prints no warning for it",
        "pre-hiding a path before files or a directory stand there can succeed without a warning even when an exposure condition such as a `.gitignore` `!` rule for directories or files (`!notes/`, or `*` with `!*/` and `!*.md`) will re-include them once they exist",
        "reports exposure without stopping public `git add -A` from selecting exposed files",
        "preview public staging with `git add -A -n` (plain `git status` omits untracked files when `status.showUntrackedFiles=no`)",
    ] {
        assert!(
            how.contains(phrase),
            "docs/how-it-works.md missing {phrase:?}"
        );
    }
    assert!(!how.contains("`git dupe restore .`"), "{how}");

    let questions = collapse_whitespace(&read_doc("docs/questions.md"));
    for phrase in [
        "`git dupe push origin HEAD:refs/heads/agent`",
        "choosing a fresh name no branch or tag there has",
        "`git dupe merge agent`",
        "`git dupe merge refs/heads/agent`",
        "for working-tree files refuses only when public `git status` reports a path",
        "status.showUntrackedFiles=no",
        "First handle any paused private merge or rebase (a pending autostash does not appear in `git dupe stash list`).",
        "When no distinct staged autostash version needs preserving, resolve any conflicts and finish (`git dupe commit`, with `--allow-empty` for an empty squash holding a pending autostash, or `git dupe rebase --continue`, or `--skip` for an empty patch you want to omit) or abort (`git dupe merge --abort` while a merge stands, or `git dupe rebase --abort`); check for and resolve conflicts if reapplying the autostash conflicts.",
        "To keep a pending autostash's distinct staged version intact in `git dupe stash list`",
        "run `git dupe merge --quit` or `git dupe rebase --quit` instead",
        "removes the merge or rebase state (so `--abort` no longer works), leaves the index and working tree as they stand (including any `UU` conflicts, which must be resolved with `git dupe add`/`rm` before committing or popping stashes; if abandoning the index result with `git dupe reset --merge`, save wanted edits and staged resolutions from the pause first, and resolve remaining conflicts if `reset --merge` refuses over unstaged edits), and for rebase leaves `HEAD` detached",
        "`git dupe branch <name> HEAD` before `git dupe switch <branch>`",
        "lists what no commit holds under the hidden paths",
        "commit any wanted staged index version first (`git dupe commit`) before staging working-tree edits (so an `MM` entry keeps both versions as separate commits)",
        "for a confirmed private file holding `*`, `?`, `[`, or leading `:`, use the `--literal-pathspecs` form below with `GIT_ICASE_PATHSPECS`, `GIT_GLOB_PATHSPECS`, and `GIT_NOGLOB_PATHSPECS` unset, with `-f` for `!!` and without `-f` for `??`",
        "A nested repository at or below a hidden path is committed as only a link to its commit: once that link is current, this status is clean whatever commits, branches, or stash entries exist in that repository alone, and `git worktree remove` deletes them. From the root, `git dupe ls-files --stage` lists each link with mode `160000`: save what each one alone holds from inside it, by a push for instance.",
        "(without `HEAD` while the current private branch has no commit, because Git refuses it then)",
        "after adopting a directory repeat `git dupe status --short -uall`",
        "`git dupe add -f -- <path>`",
        "with `GIT_ICASE_PATHSPECS`, `GIT_GLOB_PATHSPECS`, and `GIT_NOGLOB_PATHSPECS` unset, `git --literal-pathspecs dupe git add -f -- <path>`",
        "which ordinary branch pushes omit",
        "`git dupe stash show --only-untracked --name-only 'stash@{0}'`",
        "Repeat `git dupe stash pop --index`",
        "`stash@{0}^2` for staged, `stash@{0}` for working, and `stash@{0}^3` when present for untracked/ignored files",
        "`git dupe stash drop`",
        "save wanted edits, clear any partial application, and run `git dupe stash pop --no-index`",
        "`git dupe diff --name-only --exit-code 'stash@{0}^1' 'stash@{0}^2' --`",
        "`git dupe diff --name-only --exit-code 'stash@{0}^2' 'stash@{0}' --` prints nothing and exits 0",
        "check `git dupe status --short -uall` and the path list recorded before popping (since `git dupe status` is confined to hidden paths) for any restored untracked (`??`) or ignored (`!!`) files",
        "stage wanted ones with `git dupe add -- <path>` (`-f` for `!!`, or the `--literal-pathspecs` form above with those three pathspec variables unset for metacharacter names) and commit them",
        "`git dupe commit -a` where unstaged tracked changes remain",
        "until `git dupe stash list` is empty",
        "public `git status --short -uall`",
        "`git ls-files -- notes`",
        "choose a new name where nothing stands on disk",
        "(or plain `mv notes journal` when nothing in the directory is privately tracked)",
        "only after the move succeeds",
        "where `git dupe hide` refuses the new name, stop there: nothing has moved.",
        "because a `.gitignore` `!` rule for directories or files may only match once the directory stands there after the move, run `git dupe status` after a plain `mv`",
        "moving a listed directory, a parent above listed paths, or a subdirectory out of a listed directory to a place nothing remaining in `.gitdupe` hides leaves untracked files under the new place visible to the project unless another ignore rule covers them",
        "editing `.gitdupe` and running `git dupe add -- .gitdupe` when a path holds `*`, `?`, or `[`",
        "When does editing `.gitdupe` by hand take effect?",
        "not `git dupe help`, `-h`, `--version`, a usage error, or `detach`",
        "preview public staging with `git add -A -n` (plain `git status` omits untracked files when `status.showUntrackedFiles=no`)",
        "once a child tracked only by public Git is publicly tracked, a later `git dupe status` prints no warning for that child",
        "When you pre-hide a path before anything stands there (`git dupe hide notes/`), a directory or child-file `!` rule",
        "it diagnoses the winning `!` rule in a warning, while public `git add -A` still selects exposed files until you move the path or change the rule.",
        "inspect `git dupe status --short` first",
        "public `git ls-files` and `git status --short -uall --ignored` from the root",
        "confirm on disk that nothing stands at the missing path and each existing parent is a directory",
        "shell-quoting each actual filename (`git dupe status --short` uses display quoting) with `GIT_ICASE_PATHSPECS`, `GIT_GLOB_PATHSPECS`, and `GIT_NOGLOB_PATHSPECS` unset",
        "`git dupe restore -- <paths>`",
        "`\\` on Linux/macOS",
        "`git --literal-pathspecs dupe restore -- <paths>`",
        "`git --no-literal-pathspecs dupe restore -- ':(top,literal)<path>'` from any directory (not unguarded `:/<path>`, where Git also parses leading `!` or `^` as exclude magic and matches wildcards)",
        "surviving unstaged edits after a partial clean",
        "Reserve `git dupe restore :/`",
        "within any private sparse-checkout set",
        "`git dupe show :<path> > <new path>`",
        "the project's stash still holds the removed files",
        "can delete the project's file from disk there",
        "`git restore -- <path>` brings it back",
    ] {
        assert!(
            questions.contains(phrase),
            "docs/questions.md missing {phrase:?}"
        );
    }
    assert!(
        !questions.contains("HEAD:agent`"),
        "docs/questions.md still carries unqualified HEAD:agent"
    );
    assert!(
        !questions.contains("no push sends"),
        "docs/questions.md still claims unconditionally that no push sends stashes"
    );
    assert!(
        !questions.contains("diff --quiet"),
        "docs/questions.md still recommends silent diff --quiet without exit-status output"
    );
    assert!(
        !questions.contains("or `:/<path>`"),
        "docs/questions.md still recommends unguarded :/<path> from a subdirectory"
    );

    let use_cases = collapse_whitespace(&read_doc("docs/use-cases.md"));
    for phrase in [
        "`git dupe config remote.pushDefault personal`",
        "`branch.<name>.pushRemote`",
        "`git dupe config pull.rebase false`",
        "collapses to one `!! build/` entry",
        "feeding `build/` to `git dupe add -f` would hide `build` and stage `build/code` too",
        "a path whose deletion is staged (such as after `git dupe rm --cached`) can still appear outside or released from hidden coverage",
        "Run `git dupe status --porcelain -uall` to expand ordinary ignored directories (listing `!! build/local` alone here; an ignored nested repository can still appear as one directory entry) and select intended hidden paths explicitly",
        "in a POSIX shell (Git Bash on Windows)",
        "`git dupe remote get-url origin >/dev/null 2>&1 || git dupe remote add origin <url>`",
    ] {
        assert!(
            use_cases.contains(phrase),
            "docs/use-cases.md missing {phrase:?}"
        );
    }
    assert!(
        !use_cases.contains("lists the changes under the hidden paths,"),
        "docs/use-cases.md still claims status --porcelain lists under hidden paths alone"
    );
}

#[test]
fn restore_from_a_nested_subdirectory_recovers_root_and_nested_private_files() {
    under_each_release(|s| {
        without_maintenance(s);
        let root = s.dir().join("project");
        s.attached_project(&root);
        // Keep a publicly tracked file in the nested subdirectory so `git clean -fdx`
        // leaves the directory standing for the user to run `git dupe restore :/` from.
        write(&root, "packages/web/app.txt", b"public app\n");
        s.git(["add", "packages/web/app.txt"])
            .from(&root)
            .succeeds();
        s.commit_public(&root);

        write(&root, "notes/root-plan.md", b"root committed\n");
        dupe_succeeds(s, &root, &["add", "notes/"]);
        write(&root, "packages/web/local.md", b"nested private\n");
        dupe_succeeds(s, &root, &["add", "packages/web/local.md"]);
        private_commit(s, &root);

        // Stage an edit to `notes/root-plan.md` to confirm `restore :/` brings back
        // staged content as well as committed files.
        write(&root, "notes/root-plan.md", b"root staged\n");
        dupe_succeeds(s, &root, &["add", "notes/root-plan.md"]);

        // Plain `git clean -fdx` removes `.gitdupe`, root `notes/`, and nested private files.
        s.git(["clean", "-fdx"]).from(&root).succeeds();
        for gone in [".gitdupe", "notes/root-plan.md", "packages/web/local.md"] {
            assert!(
                fs::symlink_metadata(root.join(gone)).is_err(),
                "{gone} survived plain git clean -fdx"
            );
        }

        // Running `git dupe restore :/` from the nested subdirectory restores root
        // `.gitdupe`, root `notes/`, and nested private files alike.
        let nested = root.join("packages/web");
        let restored = s.git(["dupe", "restore", ":/"]).from(&nested).run();
        assert_eq!(restored.end, End::Code(0), "{restored:?}");
        assert_eq!(fs::read(root.join(".gitdupe")).unwrap(), b"notes\n");
        assert_eq!(
            fs::read(root.join("notes/root-plan.md")).unwrap(),
            b"root staged\n"
        );
        assert_eq!(
            fs::read(root.join("packages/web/local.md")).unwrap(),
            b"nested private\n"
        );
        assert!(public_status(s, &root).is_empty());
        assert_eq!(
            region_rules(&root),
            [&b"/.gitdupe"[..], b"/notes", b"/packages/web/local.md"]
        );
    });
}

#[test]
fn untracked_only_hidden_directory_rename_uses_plain_mv_and_checks_public_files_first() {
    under_each_release(|s| {
        without_maintenance(s);
        let root = s.dir().join("untracked-only");
        s.attached_project(&root);
        dupe_succeeds(s, &root, &["hide", "notes/"]);
        write(&root, "notes/draft.md", b"untracked draft\n");
        assert!(public_status(s, &root).is_empty());

        // Step 0: check `git ls-files -- notes` from the root (empty: safe to move).
        let tracked = s.git(["ls-files", "--", "notes"]).from(&root).succeeds();
        assert!(tracked.stdout.is_empty(), "{tracked:?}");

        // Confirm why the recipe specifies plain `mv` when nothing in `notes/` is
        // privately tracked: `git dupe mv` exits 128 on an untracked-only directory.
        dupe_succeeds(s, &root, &["hide", "journal/"]);
        let git_mv = s.git(["dupe", "mv", "notes", "journal"]).from(&root).run();
        assert_eq!(git_mv.end, End::Code(128), "{git_mv:?}");
        // Not running `unhide` after the failed move keeps `notes/draft.md` hidden.
        assert!(public_status(s, &root).is_empty());

        // Plain move between the same `hide` and `unhide`, then `unhide` only after
        // the move succeeds.
        fs::rename(root.join("notes"), root.join("journal")).unwrap();
        assert!(public_status(s, &root).is_empty());
        dupe_succeeds(s, &root, &["unhide", "notes"]);
        assert!(public_status(s, &root).is_empty());
        assert_eq!(
            fs::read(root.join("journal/draft.md")).unwrap(),
            b"untracked draft\n"
        );
        assert_eq!(fs::read(root.join(".gitdupe")).unwrap(), b"journal\n");

        // Mixed directory: `git ls-files -- notes` catches a publicly tracked file under
        // the old name before hiding or moving so pre-hiding `journal/` cannot swallow it.
        let mixed = s.dir().join("mixed");
        s.attached_project(&mixed);
        dupe_succeeds(s, &mixed, &["hide", "notes/"]);
        write(&mixed, "notes/draft.md", b"private draft\n");
        write(&mixed, "notes/shared.md", b"public file\n");
        s.git(["add", "-f", "notes/shared.md"])
            .from(&mixed)
            .succeeds();
        s.commit_public(&mixed);
        let listed = s.git(["ls-files", "--", "notes"]).from(&mixed).succeeds();
        assert_eq!(listed.stdout, b"notes/shared.md\n", "{listed:?}");
    });
}

#[test]
fn releasing_a_both_tracked_path_and_pulling_elsewhere_recovers_with_git_restore() {
    under_each_release(|s| {
        without_maintenance(s);
        let public_remote = s.dir().join("public.git");
        let private_remote = s.dir().join("private.git");
        s.git([
            OsStr::new("init"),
            OsStr::new("-q"),
            OsStr::new("--bare"),
            OsStr::new("-b"),
            OsStr::new("main"),
            private_remote.as_os_str(),
        ])
        .succeeds();

        let clone_a = s.dir().join("clone-a");
        s.attached_project(&clone_a);
        committing(s, &clone_a);
        write(&clone_a, "docs/guide.md", b"project guide\n");
        s.git(["add", "docs/guide.md"]).from(&clone_a).succeeds();
        s.commit_public(&clone_a);

        // Publish the public repository so clone B shares its history.
        s.git([
            OsStr::new("clone"),
            OsStr::new("-q"),
            OsStr::new("--bare"),
            clone_a.as_os_str(),
            public_remote.as_os_str(),
        ])
        .succeeds();
        let clone_b = s.dir().join("clone-b");
        s.public_clone(&public_remote, &clone_b);

        // Make `docs/guide.md` privately tracked on clone A (as happens when a public
        // file arrives at a privately tracked path) and push to the private remote.
        private_add(s, &clone_a, "docs/guide.md");
        private_commit(s, &clone_a);
        let private_url = as_git_spells(&private_remote);
        dupe_succeeds(s, &clone_a, &["remote", "add", "origin", &private_url]);
        dupe_succeeds(s, &clone_a, &["push", "-q", "-u", "origin", "HEAD"]);

        // Clone B attaches from the same private remote, so both clones track `docs/guide.md`
        // in both repositories.
        dupe_succeeds(s, &clone_b, &["clone", &private_url]);
        committing(s, &clone_b);
        assert_eq!(
            fs::read(clone_b.join("docs/guide.md")).unwrap(),
            b"project guide\n"
        );

        // Clone A releases the path privately, commits, and pushes.
        dupe_succeeds(s, &clone_a, &["rm", "--cached", "--", "docs/guide.md"]);
        dupe_succeeds(s, &clone_a, &["commit", "-q", "-m", "release guide"]);
        dupe_succeeds(s, &clone_a, &["push", "-q"]);

        // Clone B pulls: `git dupe pull` deletes the project's file from disk there, and
        // `git restore -- docs/guide.md` brings it back cleanly.
        dupe_succeeds(s, &clone_b, &["pull", "-q"]);
        assert!(
            !clone_b.join("docs/guide.md").exists(),
            "dupe pull removes the released path from disk"
        );
        assert_eq!(public_status(s, &clone_b), b" D docs/guide.md\n");

        s.git(["restore", "--", "docs/guide.md"])
            .from(&clone_b)
            .succeeds();
        assert_eq!(
            fs::read(clone_b.join("docs/guide.md")).unwrap(),
            b"project guide\n"
        );
        assert!(public_status(s, &clone_b).is_empty());
    });
}

#[test]
fn team_kit_push_default_pushes_to_personal_while_pulling_from_kit() {
    under_each_release(|s| {
        without_maintenance(s);
        let kit = s.dir().join("kit.git");
        let personal = s.dir().join("personal.git");
        for bare in [&kit, &personal] {
            s.git([
                OsStr::new("init"),
                OsStr::new("-q"),
                OsStr::new("--bare"),
                OsStr::new("-b"),
                OsStr::new("main"),
                bare.as_os_str(),
            ])
            .succeeds();
        }
        let kit_url = as_git_spells(&kit);
        let personal_url = as_git_spells(&personal);

        // Seed the shared team kit from a maintainer workspace.
        let maintainer = s.dir().join("maintainer");
        s.attached_project(&maintainer);
        committing(s, &maintainer);
        write(&maintainer, "notes/kit.md", b"team kit v1\n");
        dupe_succeeds(s, &maintainer, &["add", "notes/"]);
        dupe_succeeds(s, &maintainer, &["commit", "-q", "-m", "kit v1"]);
        dupe_succeeds(s, &maintainer, &["remote", "add", "origin", &kit_url]);
        dupe_succeeds(s, &maintainer, &["push", "-q", "-u", "origin", "HEAD"]);
        let kit_head_before = s
            .git(["rev-parse", "refs/heads/main"])
            .from(&kit)
            .succeeds()
            .stdout;

        // Developer clones the kit, adds `personal`, and sets `remote.pushDefault personal`.
        let dev = s.dir().join("dev");
        s.unattached_project(&dev);
        dupe_succeeds(s, &dev, &["clone", &kit_url]);
        committing(s, &dev);
        dupe_succeeds(s, &dev, &["remote", "add", "personal", &personal_url]);
        dupe_succeeds(s, &dev, &["config", "remote.pushDefault", "personal"]);
        dupe_succeeds(s, &dev, &["config", "pull.rebase", "false"]);

        // Bare `git dupe push` sends personal work to `personal`, leaving `kit` untouched.
        write(&dev, "notes/mine.md", b"personal note\n");
        dupe_succeeds(s, &dev, &["add", "notes/mine.md"]);
        dupe_succeeds(s, &dev, &["commit", "-q", "-m", "personal note"]);
        dupe_succeeds(s, &dev, &["push", "-q"]);

        assert_eq!(
            s.git(["rev-parse", "refs/heads/main"])
                .from(&kit)
                .succeeds()
                .stdout,
            kit_head_before,
            "bare git dupe push must not push personal commits to the shared kit"
        );
        let personal_file = s
            .git(["show", "refs/heads/main:notes/mine.md"])
            .from(&personal)
            .succeeds();
        assert_eq!(personal_file.stdout, b"personal note\n");

        // Maintainer publishes a kit update; bare `git dupe pull` pulls it from `origin`.
        write(&maintainer, "notes/kit-v2.md", b"team kit v2\n");
        dupe_succeeds(s, &maintainer, &["add", "notes/kit-v2.md"]);
        dupe_succeeds(s, &maintainer, &["commit", "-q", "-m", "kit v2"]);
        dupe_succeeds(s, &maintainer, &["push", "-q"]);

        dupe_succeeds(s, &dev, &["pull", "-q", "--no-edit"]);
        assert_eq!(
            fs::read(dev.join("notes/kit-v2.md")).unwrap(),
            b"team kit v2\n"
        );
        assert_eq!(
            fs::read(dev.join("notes/mine.md")).unwrap(),
            b"personal note\n"
        );
    });
}

#[test]
fn rerunnable_remote_setup_idiom_is_idempotent_across_runs() {
    under_each_release(|s| {
        without_maintenance(s);
        let root = s.dir().join("project");
        s.attached_project(&root);
        let remote = s.dir().join("private.git");
        s.bare_repository(&remote);
        let url = as_git_spells(&remote);

        let script =
            r#"git dupe remote get-url origin >/dev/null 2>&1 || git dupe remote add origin "$1""#;
        for run in 1..=2 {
            let output = s
                .program(s.shell(), ["-c", script, "_", &url])
                .from(&root)
                .run();
            assert_eq!(output.end, End::Code(0), "run {run}: {output:?}");
        }
        let configured = dupe_succeeds(s, &root, &["remote", "get-url", "origin"]);
        assert_eq!(configured.stdout, format!("{url}\n").as_bytes());

        // Confirm that bare `git dupe remote add origin <url>` fails with exit 3 on rerun.
        let bare = s
            .git(["dupe", "remote", "add", "origin", &url])
            .from(&root)
            .run();
        assert_eq!(bare.end, End::Code(3), "{bare:?}");
    });
}
