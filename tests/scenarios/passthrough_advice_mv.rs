//! The hint after a private `mv` of a directory `.gitdupe` lists (`Holds/G19`, G25, G11): Git
//! moves the directory and prints nothing, and `.gitdupe` goes on listing the old name, so
//! that a new file under the new name would be visible to public Git. One `hint:` follows
//! Git's output, naming `git dupe hide -- <new>` and then `git dupe unhide -- <old>`, run
//! from the root; run as written, in that order, they leave a new file there hidden and
//! untracked, and the old name unlisted. Where the destination stood as a directory, the
//! new name is the one Git moved the source to inside it. None follows a `mv` of a file no
//! line lists, a `mv` inside a listed directory, a dry run, a failed run, or a help request,
//! and none a `git dupe git mv`. A path `hide` would refuse as a pattern gets the edit of
//! `.gitdupe` instead of a command, and every command a hint names is one `hide` and
//! `unhide` accept. The list is read through the keeper alone, with no Git run while
//! `.gitdupe` stands on disk (G22).

use std::fs;
use std::path::{Path, PathBuf};

use crate::harness::{
    End, Output, PUBLIC_LISTING, Scenario, asked_after, dupe_succeeds, hinted, name_accepted,
    private_add, private_alias, private_commit, under_each_release, unhinted, write,
};

/// The attached workspace `name` whose `.gitdupe` lists `notes`, holding a committed `notes/saved.md`
/// and an untracked `notes/draft.md`, and whose private repository also tracks a
/// `todo.txt` no line lists.
fn fixture(s: &Scenario, name: &str) -> PathBuf {
    for (key, value) in [
        ("user.name", "Scenario"),
        ("user.email", "scenario@example.invalid"),
        ("maintenance.auto", "false"),
    ] {
        s.git(["config", "--global", key, value]).succeeds();
    }
    let root = s.dir().join(name);
    s.repository(&root);
    s.init(&root);
    write(&root, "notes/saved.md", b"saved\n");
    dupe_succeeds(s, &root, &["add", "notes/"]);
    write(&root, "todo.txt", b"todo\n");
    private_add(s, &root, "todo.txt");
    private_commit(s, &root);
    write(&root, "notes/draft.md", b"draft\n");
    root
}

/// The commands the hint names, each between single quotes, in order.
fn named_commands(hint: &[u8]) -> Vec<String> {
    let text = String::from_utf8(hint.to_vec()).unwrap();
    text.split('\'')
        .skip(1)
        .step_by(2)
        .filter(|quoted| quoted.starts_with("git dupe "))
        .map(str::to_string)
        .collect()
}

/// Runs each of `commands` through the scenario's shell from `root`, as the hint shows
/// it: each must exit 0.
fn run_as_written(s: &Scenario, root: &Path, commands: &[String]) {
    for command in commands {
        let ran = s.program(s.shell(), ["-c", command]).from(root).run();
        assert_eq!(ran.end, End::Code(0), "{command}: {ran:?}");
    }
}

/// The lines of `.gitdupe` at `root`.
fn gitdupe_lines(root: &Path) -> Vec<String> {
    let read = fs::read(root.join(".gitdupe")).unwrap();
    String::from_utf8(read)
        .unwrap()
        .lines()
        .map(str::to_string)
        .collect()
}

/// The hint line of `output`, its last line of standard error.
fn hint_line(output: &Output) -> Vec<u8> {
    let stderr = output.stderr.strip_suffix(b"\n").unwrap_or(&output.stderr);
    let line = stderr.rsplit(|byte| *byte == b'\n').next().unwrap();
    line.strip_prefix(b"hint: ").unwrap_or(line).to_vec()
}

/// Whether public `git status` names anything under `path`.
fn publicly_seen(s: &Scenario, root: &Path, path: &str) -> bool {
    let status = s
        .git(["status", "--porcelain", "-uall"])
        .from(root)
        .succeeds();
    String::from_utf8(status.stdout)
        .unwrap()
        .lines()
        .any(|line| line[3..].starts_with(path))
}

#[test]
fn a_listed_directory_moved_ends_with_one_hint_whose_commands_hide_the_new_name() {
    under_each_release(|s| {
        let root = fixture(s, "workspace-1");
        let moved = hinted(
            s,
            &root,
            &["mv", "notes", "journal"],
            &[
                b"'git dupe hide -- journal'",
                b"'git dupe unhide -- notes'",
                b"run from the root",
            ],
        );
        assert_eq!(moved.end, End::Code(0), "{moved:?}");
        let commands = named_commands(&hint_line(&moved));
        assert_eq!(
            commands,
            ["git dupe hide -- journal", "git dupe unhide -- notes"]
        );
        assert!(publicly_seen(s, &root, "journal/draft.md"));
        run_as_written(s, &root, &commands);
        write(&root, "journal/new.md", b"new\n");
        assert!(!publicly_seen(s, &root, "journal/"));
        let private = dupe_succeeds(s, &root, &["status", "--porcelain"]);
        let private = String::from_utf8(private.stdout).unwrap();
        assert!(private.contains("?? journal/"), "{private}");
        assert_eq!(gitdupe_lines(&root), ["journal"]);
    });
}

#[test]
fn moved_into_a_directory_that_stood_the_hint_names_where_it_now_stands() {
    under_each_release(|s| {
        let root = fixture(s, "workspace-2");
        write(&root, "box/kept.md", b"kept\n");
        private_alias(s, &root, "rename", "mv -v");
        let moved = hinted(
            s,
            &root,
            &["rename", "notes", "box"],
            &[
                b"'git dupe hide -- box/notes'",
                b"'git dupe unhide -- notes'",
            ],
        );
        assert_eq!(moved.end, End::Code(0), "{moved:?}");
        run_as_written(s, &root, &named_commands(&hint_line(&moved)));
        write(&root, "box/notes/new.md", b"new\n");
        assert!(!publicly_seen(s, &root, "box/notes/"));
        assert_eq!(gitdupe_lines(&root), ["box/notes"]);
    });
}

#[test]
fn every_command_a_hint_names_is_one_hide_and_unhide_accept() {
    under_each_release(|s| {
        // Two listed sources into one directory, one of them beginning with `:`, a name
        // Windows cannot hold.
        let root = fixture(s, "workspace-3");
        let colon = "passthrough_advice_mv: a listed directory named :plans";
        if name_accepted(&root, b":plans", colon) {
            write(&root, ":plans/p.md", b"p\n");
            dupe_succeeds(s, &root, &["add", "--", "./:plans/"]);
            write(&root, "box/kept.md", b"kept\n");
            let moved = hinted(
                s,
                &root,
                &["mv", "notes", ":plans", "box"],
                &[
                    b"'git dupe hide -- box/notes box/:plans'",
                    b"'git dupe unhide -- notes ./:plans'",
                ],
            );
            run_as_written(s, &root, &named_commands(&hint_line(&moved)));
            assert_eq!(gitdupe_lines(&root), ["box/notes", "box/:plans"]);
        }

        // A `mv -k` that skipped a source it could not move: only what moved is named.
        let root = fixture(s, "workspace-4");
        write(&root, "plans/p.md", b"p\n");
        dupe_succeeds(s, &root, &["add", "plans/"]);
        write(&root, "box/kept.md", b"kept\n");
        let moved = hinted(
            s,
            &root,
            &["mv", "-k", "notes", "missing", "box"],
            &[
                b"'git dupe hide -- box/notes'",
                b"'git dupe unhide -- notes'",
            ],
        );
        run_as_written(s, &root, &named_commands(&hint_line(&moved)));

        // A destination holding `[`: the edit of `.gitdupe`, and no command `hide` refuses.
        let root = fixture(s, "workspace-5");
        let moved = hinted(
            s,
            &root,
            &["mv", "notes", "journal[1]"],
            &[b"edit .gitdupe so that it lists journal[1] in place of notes"],
        );
        let commands = named_commands(&hint_line(&moved));
        assert_eq!(commands, ["git dupe add -- .gitdupe"]);
    });
}

#[test]
fn no_hint_follows_a_move_that_left_nothing_listed_unhidden() {
    under_each_release(|s| {
        let root = fixture(s, "workspace-6");
        // A privately tracked file no line lists stays hidden by being tracked.
        let file = unhinted(s, &root, &["mv", "todo.txt", "done.txt"]);
        assert_eq!(file.end, End::Code(0), "{file:?}");
        // Inside a listed directory, the listing still hides both files and subdirectories.
        let inside = unhinted(s, &root, &["mv", "notes/saved.md", "notes/kept.md"]);
        assert_eq!(inside.end, End::Code(0), "{inside:?}");
        // Moving a single tracked file out of a listed directory leaves it privately tracked.
        write(&root, "notes/one.md", b"one\n");
        private_add(s, &root, "notes/one.md");
        let single_file = unhinted(s, &root, &["mv", "notes/one.md", "done.md"]);
        assert_eq!(single_file.end, End::Code(0), "{single_file:?}");
        write(&root, "notes/nested/n.md", b"n\n");
        dupe_succeeds(s, &root, &["add", "notes/nested/n.md"]);
        let moved_inside = unhinted(s, &root, &["mv", "notes/nested", "notes/relocated"]);
        assert_eq!(moved_inside.end, End::Code(0), "{moved_inside:?}");
        // Moving a subdirectory out of a listed directory into another remaining listed
        // directory stays covered and silent.
        write(&root, "archive/old.md", b"old\n");
        dupe_succeeds(s, &root, &["hide", "archive/"]);
        let into_listed = unhinted(s, &root, &["mv", "notes/relocated", "archive"]);
        assert_eq!(into_listed.end, End::Code(0), "{into_listed:?}");
        // Moving a parent of listed paths into a remaining listed directory stays silent.
        write(&root, "local/sub/s.md", b"s\n");
        dupe_succeeds(s, &root, &["add", "local/sub/"]);
        let parent_into_listed = unhinted(s, &root, &["mv", "local", "archive"]);
        assert_eq!(
            parent_into_listed.end,
            End::Code(0),
            "{parent_into_listed:?}"
        );
        // A dry run moves nothing.
        for words in [
            &["mv", "-n", "notes", "journal"][..],
            &["mv", "--dry-run", "notes", "journal"],
            &["mv", "-vn", "notes", "journal"],
        ] {
            let dry = unhinted(s, &root, words);
            assert_eq!(dry.end, End::Code(0), "{dry:?}");
        }
        // A failed run, and a help request.
        let failed = unhinted(s, &root, &["mv", "nosuch", "journal"]);
        assert_ne!(failed.end, End::Code(0), "{failed:?}");
        unhinted(s, &root, &["mv", "-h"]);
        // Into a directory another line hides, a listed directory itself stays hidden.
        let hidden = unhinted(s, &root, &["mv", "notes", "archive"]);
        assert_eq!(hidden.end, End::Code(0), "{hidden:?}");
    });
}

#[test]
fn a_dry_run_undone_by_no_dry_run_moves_and_gets_the_hint() {
    under_each_release(|s| {
        let root = fixture(s, "workspace-8");
        let moved = hinted(
            s,
            &root,
            &["mv", "-n", "--no-dry-run", "notes", "journal"],
            &[b"'git dupe hide -- journal'", b"'git dupe unhide -- notes'"],
        );
        assert_eq!(moved.end, End::Code(0), "{moved:?}");
    });
}

#[test]
fn a_source_mv_k_skipped_is_not_named_beside_a_place_that_stood_already() {
    under_each_release(|s| {
        let root = fixture(s, "workspace-9");
        // `notes` moved aside by hand, `.gitdupe` still listing it, and a `box/notes` of
        // its own already standing: Git skips the absent source and moves nothing.
        fs::rename(root.join("notes"), root.join("aside")).unwrap();
        write(&root, "box/notes/own.md", b"own\n");
        let skipped = unhinted(s, &root, &["mv", "-k", "notes", "box"]);
        assert_eq!(skipped.end, End::Code(0), "{skipped:?}");
    });
}

#[test]
fn a_new_place_under_which_the_project_tracks_a_path_is_offered_the_move_back() {
    under_each_release(|s| {
        let root = fixture(s, "workspace-10");
        // The project tracks `journal/draft.md`, gone from disk, so that `hide` refuses
        // `journal` once the private draft stands there.
        write(&root, "journal/draft.md", b"the project's\n");
        s.git(["add", "journal/draft.md"]).from(&root).succeeds();
        s.commit_public(&root);
        fs::remove_dir_all(root.join("journal")).unwrap();
        let moved = hinted(
            s,
            &root,
            &["mv", "notes", "journal"],
            &[b"'git dupe mv -- journal notes'", b"run from the root"],
        );
        assert_eq!(moved.end, End::Code(0), "{moved:?}");
        let commands = named_commands(&hint_line(&moved));
        assert_eq!(commands, ["git dupe mv -- journal notes"]);
        run_as_written(s, &root, &commands);
        assert_eq!(fs::read(root.join("notes/draft.md")).unwrap(), b"draft\n");
        assert!(!publicly_seen(s, &root, "notes/"));
    });
}

#[test]
fn an_old_place_holding_a_publicly_tracked_file_is_offered_the_move_back() {
    under_each_release(|s| {
        let root = fixture(s, "workspace-11");
        // Publicly tracked `notes/shared.md` stands inside the hidden `notes/` directory.
        write(&root, "notes/shared.md", b"shared public\n");
        s.git(["add", "-f", "notes/shared.md"])
            .from(&root)
            .succeeds();
        s.commit_public(&root);

        let moved = hinted(
            s,
            &root,
            &["mv", "notes", "journal"],
            &[
                b"'git dupe mv -- journal notes'",
                b"run from the root",
                b"where it stood",
                b"could hide a publicly tracked file",
            ],
        );
        assert_eq!(moved.end, End::Code(0), "{moved:?}");
        let hint = hint_line(&moved);
        let text = String::from_utf8(hint.clone()).unwrap();
        assert!(!text.contains("git dupe hide -- journal"), "{text}");
        assert!(!text.contains("git dupe hide refuses it"), "{text}");
        assert!(!text.contains("which moved with it"), "{text}");
        let commands = named_commands(&hint);
        assert_eq!(commands, ["git dupe mv -- journal notes"]);

        // Following the move-back command restores the public file where public Git expects it.
        run_as_written(s, &root, &commands);
        assert_eq!(
            fs::read(root.join("notes/shared.md")).unwrap(),
            b"shared public\n"
        );
        assert_eq!(fs::read(root.join("notes/draft.md")).unwrap(), b"draft\n");
        assert!(!publicly_seen(s, &root, "notes/"));
        assert!(!publicly_seen(s, &root, "journal/"));
    });
}

#[test]
fn the_list_costs_no_git_run_while_gitdupe_stands_on_disk() {
    under_each_release(|s| {
        let root = fixture(s, "workspace-7");
        // The list costs none; both the old and the new places are asked of the public index
        // in one `ls-files` run (G22).
        let places = [":(top,literal)notes", ":(top,literal)journal"];
        let listing = [PUBLIC_LISTING, &places].concat();
        asked_after(
            s,
            &root,
            &["mv", "notes", "journal"],
            End::Code(0),
            &[&listing],
        );

        // Moving a parent of listed descendants queries only the moved listed descendants
        // and mapped destinations, never the parent itself (G22, Holds/G19 entry 10).
        let root = fixture(s, "workspace-7b");
        write(&root, "local/notes/a.md", b"a\n");
        dupe_succeeds(s, &root, &["add", "local/notes/"]);
        write(&root, "local/public.txt", b"pub\n");
        s.git(["add", "local/public.txt"]).from(&root).succeeds();
        s.commit_public(&root);
        let parent_places = [":(top,literal)local/notes", ":(top,literal)mine/notes"];
        let parent_listing = [PUBLIC_LISTING, &parent_places].concat();
        asked_after(
            s,
            &root,
            &["mv", "local", "mine"],
            End::Code(0),
            &[&parent_listing],
        );

        // Moving a partial subdirectory queries only the partial source and new place.
        let root = fixture(s, "workspace-7c");
        write(&root, "notes/design/spec.md", b"spec\n");
        dupe_succeeds(s, &root, &["add", "notes/design/spec.md"]);
        let partial_places = [":(top,literal)notes/design", ":(top,literal)journal"];
        let partial_listing = [PUBLIC_LISTING, &partial_places].concat();
        asked_after(
            s,
            &root,
            &["mv", "notes/design", "journal"],
            End::Code(0),
            &[&partial_listing],
        );
    });
}

#[test]
fn moving_a_parent_of_listed_descendants_hints_descendants_without_spurious_sibling_collision() {
    under_each_release(|s| {
        let root = fixture(s, "workspace-12");
        write(&root, "local/notes/a.md", b"a\n");
        write(&root, "local/plans/p.md", b"p\n");
        dupe_succeeds(s, &root, &["add", "local/notes/", "local/plans/"]);
        private_commit(s, &root);
        write(&root, "local/notes/loose.md", b"loose\n");
        // An unrelated publicly tracked sibling outside the listed descendants must not
        // trigger a move-back.
        write(&root, "local/public.txt", b"public\n");
        s.git(["add", "local/public.txt"]).from(&root).succeeds();
        s.commit_public(&root);

        let moved = hinted(
            s,
            &root,
            &["mv", "local", "mine"],
            &[
                b"'git dupe hide -- mine/notes mine/plans'",
                b"'git dupe unhide -- local/notes local/plans'",
            ],
        );
        assert_eq!(moved.end, End::Code(0), "{moved:?}");
        let commands = named_commands(&hint_line(&moved));
        assert_eq!(
            commands,
            [
                "git dupe hide -- mine/notes mine/plans",
                "git dupe unhide -- local/notes local/plans",
            ]
        );
        assert!(publicly_seen(s, &root, "mine/notes/loose.md"));
        run_as_written(s, &root, &commands);
        assert!(!publicly_seen(s, &root, "mine/notes/"));
        assert_eq!(gitdupe_lines(&root), ["notes", "mine/notes", "mine/plans"]);

        // When a publicly tracked file lies inside a moved listed descendant, the move-back
        // names the source operand (`mine` -> `local`), never the descendant path.
        let root = fixture(s, "workspace-13");
        write(&root, "local/notes/a.md", b"a\n");
        dupe_succeeds(s, &root, &["add", "local/notes/"]);
        private_commit(s, &root);
        write(&root, "local/notes/shared.md", b"shared\n");
        s.git(["add", "-f", "local/notes/shared.md"])
            .from(&root)
            .succeeds();
        s.commit_public(&root);

        let moved = hinted(
            s,
            &root,
            &["mv", "local", "mine"],
            &[b"'git dupe mv -- mine local'", b"run from the root"],
        );
        assert_eq!(moved.end, End::Code(0), "{moved:?}");
        let commands = named_commands(&hint_line(&moved));
        assert_eq!(commands, ["git dupe mv -- mine local"]);
        run_as_written(s, &root, &commands);
        assert_eq!(
            fs::read(root.join("local/notes/shared.md")).unwrap(),
            b"shared\n"
        );

        // Even when one moved listed descendant's destination is already covered by another
        // listing, a publicly tracked file under that moved `[L_i]` still triggers move-back.
        let root = fixture(s, "workspace-13b");
        write(&root, "a/keep/k.md", b"k\n");
        write(&root, "a/sub/s.md", b"s\n");
        dupe_succeeds(s, &root, &["add", "a/keep/", "a/sub/"]);
        dupe_succeeds(s, &root, &["hide", "dest/a/keep"]);
        private_commit(s, &root);
        write(&root, "dest/placeholder.txt", b"p\n");
        write(&root, "a/keep/public.md", b"pub\n");
        s.git(["add", "-f", "a/keep/public.md"])
            .from(&root)
            .succeeds();
        s.commit_public(&root);

        let moved = hinted(
            s,
            &root,
            &["mv", "a", "dest"],
            &[b"'git dupe mv -- dest/a a'", b"run from the root"],
        );
        assert_eq!(moved.end, End::Code(0), "{moved:?}");
        run_as_written(s, &root, &named_commands(&hint_line(&moved)));
        assert_eq!(fs::read(root.join("a/keep/public.md")).unwrap(), b"pub\n");
    });
}

#[test]
fn moving_a_partial_subtree_out_of_a_listed_ancestor_hides_new_place_and_keeps_ancestor() {
    under_each_release(|s| {
        let root = fixture(s, "workspace-14");
        write(&root, "notes/design/spec.md", b"spec\n");
        dupe_succeeds(s, &root, &["add", "notes/design/spec.md"]);
        private_commit(s, &root);
        write(&root, "notes/design/rough.md", b"rough\n");

        let moved = hinted(
            s,
            &root,
            &["mv", "notes/design", "journal"],
            &[
                b"check what stands at journal first",
                b"'git dupe hide -- journal'",
                b"run from the root",
            ],
        );
        assert_eq!(moved.end, End::Code(0), "{moved:?}");
        let hint = hint_line(&moved);
        let text = String::from_utf8(hint.clone()).unwrap();
        assert!(!text.contains("unhide"), "{text}");
        let commands = named_commands(&hint);
        assert_eq!(commands, ["git dupe hide -- journal"]);
        assert!(publicly_seen(s, &root, "journal/rough.md"));
        run_as_written(s, &root, &commands);
        assert!(!publicly_seen(s, &root, "journal/"));
        assert_eq!(gitdupe_lines(&root), ["notes", "journal"]);
        write(&root, "notes/still-hidden.md", b"ok\n");
        assert!(!publicly_seen(s, &root, "notes/"));

        // A public collision under a partial source or new place offers move-back.
        let root = fixture(s, "workspace-15");
        write(&root, "notes/design/spec.md", b"spec\n");
        dupe_succeeds(s, &root, &["add", "notes/design/spec.md"]);
        private_commit(s, &root);
        write(&root, "journal/pub.md", b"pub\n");
        s.git(["add", "journal/pub.md"]).from(&root).succeeds();
        s.commit_public(&root);
        fs::remove_dir_all(root.join("journal")).unwrap();

        let moved = hinted(
            s,
            &root,
            &["mv", "notes/design", "journal"],
            &[b"'git dupe mv -- journal notes/design'"],
        );
        let commands = named_commands(&hint_line(&moved));
        assert_eq!(commands, ["git dupe mv -- journal notes/design"]);
        run_as_written(s, &root, &commands);
        assert!(root.join("notes/design/spec.md").exists());
    });
}

#[test]
fn mv_end_of_options_and_mixed_multi_source_moves_hint_accurately() {
    under_each_release(|s| {
        // `--end-of-options` ends option parsing so `-old` and `-n` are source operands.
        let root = fixture(s, "workspace-16");
        write(&root, "-old/a.md", b"a\n");
        dupe_succeeds(s, &root, &["add", "--", "-old/"]);
        private_commit(s, &root);
        write(&root, "-old/loose.md", b"loose\n");

        let dry = unhinted(s, &root, &["mv", "-n", "--end-of-options", "-old", "new"]);
        assert_eq!(dry.end, End::Code(0), "{dry:?}");

        let moved = hinted(
            s,
            &root,
            &["mv", "--end-of-options", "-old", "new"],
            &[b"'git dupe hide -- new'", b"'git dupe unhide -- -old'"],
        );
        assert_eq!(moved.end, End::Code(0), "{moved:?}");
        run_as_written(s, &root, &named_commands(&hint_line(&moved)));
        assert!(!publicly_seen(s, &root, "new/"));
        assert_eq!(gitdupe_lines(&root), ["notes", "new"]);

        // Mixed partial (b) + listed (a) multi-source move hides both new places, unhides
        // only the moved listed path, and keeps the partial source's ancestor listed.
        let root = fixture(s, "workspace-17");
        write(&root, "notes/design/spec.md", b"spec\n");
        dupe_succeeds(s, &root, &["add", "notes/design/spec.md"]);
        write(&root, "plans/p.md", b"p\n");
        dupe_succeeds(s, &root, &["add", "plans/"]);
        private_commit(s, &root);
        write(&root, "box/kept.md", b"kept\n");

        let moved = hinted(
            s,
            &root,
            &["mv", "notes/design", "plans", "box"],
            &[
                b"check what stands at box/design first",
                b"'git dupe hide -- box/design box/plans'",
                b"'git dupe unhide -- plans'",
            ],
        );
        assert_eq!(moved.end, End::Code(0), "{moved:?}");
        run_as_written(s, &root, &named_commands(&hint_line(&moved)));
        assert_eq!(gitdupe_lines(&root), ["notes", "box/design", "box/plans"]);
    });
}
