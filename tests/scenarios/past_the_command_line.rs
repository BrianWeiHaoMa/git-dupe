//! A directory of privately tracked files unhidden, so that each file is a hidden path of
//! its own, once so many that one item for each passes one Git command line: every command
//! ends as it does in a workspace of a few such files, in as many Git runs (G6, G9, G22,
//! R4), a second machine's `clone` writes its files (G2), and `detach` leaves nothing of
//! git-dupe's behind (G3). `status` alone refuses, and names the directory whose hiding is
//! the way out (G23, G25). A hint whose own command would not fit is not given (G23).

use std::fs;
use std::path::PathBuf;

use crate::harness::{
    End, Git, Output, Scenario, Tree, changed_since, committing, detached, holds, long_named,
    names_a_way_out, now_visible, offered, past_one_command_line, private_head, privately_staged,
    privately_tracked, region_rules, run_traced, runs_as_offered, text, under_each_release,
    warnings, write,
};

/// How many files are a few: each step of the walk has one of its own.
const FEW: usize = 6;

/// A workspace whose `notes/` was made private while it held `files`, committed there. The
/// project tracks the first of them too (G8), and beside `notes` two paths whose names
/// begin as it does, `notes-old/shared.md` and `notesX`; `loose.md` is untracked.
struct Notes {
    root: PathBuf,
    files: Vec<String>,
    /// The bare repository the private remote `origin` names.
    remote: PathBuf,
}

fn notes(s: &Scenario, name: &str, count: usize) -> Notes {
    let root = s.dir().join(name);
    s.attached_project(&root);
    committing(s, &root);
    let files = long_named("notes", count);
    for path in &files {
        write(&root, path, b"private\n");
    }
    for words in [
        &["dupe", "add", "notes/"][..],
        &["dupe", "commit", "-qm", "notes"],
    ] {
        s.git(words).from(&root).succeeds();
    }
    write(&root, "notes-old/shared.md", b"public\n");
    write(&root, "notesX", b"public\n");
    s.git(["add", "-f", "--", &files[0], "notes-old", "notesX"])
        .from(&root)
        .succeeds();
    s.commit_public(&root);
    write(&root, "loose.md", b"untracked\n");
    let remote = s.dir().join(format!("{name}-private.git"));
    s.bare_repository(&remote);
    s.git(["dupe", "remote", "add", "origin", text(&remote)])
        .from(&root)
        .succeeds();
    assert_eq!(region_rules(&root), [&b"/.gitdupe"[..], b"/notes"]);
    Notes {
        root,
        files,
        remote,
    }
}

/// What a command that exited 0 said, and the command words of the Git runs git-dupe made
/// for it.
#[derive(Debug, PartialEq, Eq)]
struct Said {
    command: String,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
    runs: Vec<Vec<u8>>,
}

fn said(s: &Scenario, command: &str, git: Git<'_>) -> (Output, Said) {
    let (output, runs) = run_traced(git, &s.dir().join("trace"));
    assert_eq!(output.end, End::Code(0), "{command}: {output:?}");
    let runs = runs.own();
    let said = Said {
        command: command.to_owned(),
        stdout: output.stdout.clone(),
        stderr: output.stderr.clone(),
        runs: runs.commands().into_iter().map(<[u8]>::to_vec).collect(),
    };
    (output, said)
}

/// The rules of a region that hides `.gitdupe` and each of `paths`, given in byte order.
fn a_rule_each<'p>(paths: impl IntoIterator<Item = &'p String>) -> Vec<Vec<u8>> {
    let rules = paths
        .into_iter()
        .map(|path| format!("/{path}").into_bytes());
    [b"/.gitdupe".to_vec()].into_iter().chain(rules).collect()
}

fn tracked_by_both(output: &Output, path: &str) -> bool {
    let named = format!("{path} is tracked by both the public and the private repository");
    let warnings = output.lines("warning");
    warnings
        .iter()
        .any(|line| line.starts_with(named.as_bytes()))
}

/// `add <form>`, a form that acts on every hidden path, after `hide scratch`; then the
/// three undone, in the index and on disk.
fn a_change_a_deletion_and_a_new_file_staged(
    s: &Scenario,
    notes: &Notes,
    form: &str,
    dupe: &mut impl FnMut(&[&str]) -> Output,
) {
    let Notes { root, files, .. } = notes;
    write(root, &files[2], b"edited\n");
    write(root, "scratch/new.md", b"new\n");
    fs::remove_file(root.join(&files[5])).unwrap();
    dupe(&["add", form]);
    let staged = format!(
        "M\0.gitdupe\0M\0{}\0D\0{}\0A\0scratch/new.md\0",
        files[2], files[5]
    );
    assert_eq!(privately_staged(s, root), staged.as_bytes(), "{form}");
    dupe(&["rm", "-qf", "--", "scratch/new.md"]);
    dupe(&["restore", "-SW", "--", &files[2], &files[5]]);
}

/// `unhide notes`, then a day's commands, each held to what it does; what each said.
fn walk(s: &Scenario, notes: &Notes) -> Vec<Said> {
    let Notes { root, files, .. } = notes;
    let mut walked = Vec::new();
    let mut dupe = |words: &[&str]| {
        let git = s.git(["dupe"].iter().chain(words)).from(root);
        let (output, said) = said(s, &words.join(" "), git);
        assert!(tracked_by_both(&output, &files[0]), "{words:?}: {output:?}");
        walked.push(said);
        output
    };

    let unhidden = dupe(&["unhide", "notes"]);
    let released = b"notes is no longer hidden and is visible to public Git";
    assert!(
        unhidden.lines("warning").contains(&&released[..]),
        "{unhidden:?}"
    );
    assert_eq!(region_rules(root), a_rule_each(files));

    for words in [&["clean", "-n"][..], &["clean", "-n", "-x"]] {
        let named = dupe(words).stdout;
        assert!(holds(&named, b"loose.md"), "{words:?}: {named:?}");
        for hidden in [&b"notes/"[..], b".gitdupe"] {
            assert!(!holds(&named, hidden), "{words:?}: {named:?}");
        }
    }

    assert_eq!(dupe(&["log", "-1", "--format=%s"]).stdout, b"notes\n");
    write(root, &files[1], b"edited\n");
    let changed = format!("{}\0", files[1]).into_bytes();
    assert_eq!(dupe(&["diff", "--name-only", "-z"]).stdout, changed);
    let head = private_head(s, root);
    dupe(&["commit", "-qam", "edited"]);
    assert_ne!(private_head(s, root), head);

    write(root, &files[2], b"edited\n");
    dupe(&["add", &files[2]]);
    let staged = format!("M\0{}\0", files[2]).into_bytes();
    assert_eq!(privately_staged(s, root), staged);
    dupe(&["restore", "--staged", "--worktree", "--", &files[2]]);
    assert_eq!(fs::read(root.join(&files[2])).unwrap(), b"private\n");

    dupe(&["hide", "scratch"]);
    assert_eq!(fs::read(root.join(".gitdupe")).unwrap(), b"scratch\n");
    for form in [".", "-A"] {
        a_change_a_deletion_and_a_new_file_staged(s, notes, form, &mut dupe);
    }
    let released = dupe(&["rm", "-q", "--cached", "--", &files[3]]);
    let named = format!(
        "{} is no longer hidden and is visible to public Git",
        files[3]
    );
    let warnings = released.lines("warning");
    assert!(
        warnings
            .iter()
            .any(|line| line.starts_with(named.as_bytes())),
        "{released:?}"
    );
    dupe(&["mv", &files[4], "notes/moved.md"]);
    dupe(&["init"]);
    assert_eq!(
        dupe(&["git", "log", "-1", "--format=%s"]).stdout,
        b"edited\n"
    );
    dupe(&["push", "-q", "origin", "main"]);
    let kept = files
        .iter()
        .enumerate()
        .filter(|(at, _)| ![3, 4].contains(at));
    let last = ["notes/moved.md".to_owned(), "scratch".to_owned()];
    assert_eq!(
        region_rules(root),
        a_rule_each(kept.map(|(_, path)| path).chain(&last))
    );

    // As from a hook of the project's, and from a directory that holds none of the paths:
    // the listing reads the public index all the same, and from the root (S9).
    let hooked = s
        .git(["dupe", "log", "-1", "--format=%s"])
        .from(&root.join("notes-old"))
        .variable("GIT_INDEX_FILE", root.join(".git/a-hook-s-index"));
    let (output, hooked) = said(s, "log from a hook", hooked);
    assert!(tracked_by_both(&output, &files[0]), "{output:?}");
    walked.push(hooked);
    walked
}

/// Whether settle's listing of the public index, the last `ls-files` of a `log`, asks under
/// paths (G22), and not for the whole index.
fn settle_lists_under_paths(s: &Scenario, notes: &Notes) -> bool {
    let git = s.git(["dupe", "log", "-1"]).from(&notes.root);
    let (_, runs) = run_traced(git, &s.dir().join("trace"));
    let own = runs.own();
    let listing = own.commands().iter().rposition(|word| *word == b"ls-files");
    let words = &own.words()[listing.unwrap()];
    words.iter().any(|word| word.starts_with(b":(top,literal)"))
}

#[test]
fn every_command_ends_as_where_the_list_fits_and_detach_leaves_nothing() {
    under_each_release(|s| {
        let few = notes(s, "few", FEW);
        let past = notes(s, "past", past_one_command_line());
        let fitting = walk(s, &few);
        let past_it = walk(s, &past);
        assert_eq!(fitting.len(), past_it.len());
        for (fits, past) in fitting.iter().zip(&past_it) {
            // Not `assert_eq!`: the two hold paths by the kilobyte.
            assert!(fits == past, "{}: {fits:?}\n{past:?}", fits.command);
        }
        assert!(settle_lists_under_paths(s, &few));
        assert!(!settle_lists_under_paths(s, &past));

        let mut runs = Vec::new();
        for notes in [&few, &past] {
            let files = Tree::working(&notes.root);
            let git = s.git(["dupe", "detach", "--force"]).from(&notes.root);
            let (output, said) = said(s, "detach --force", git);
            let gone = [&notes.files[3], &notes.files[4]];
            let hidden = notes.files.iter().filter(|path| !gone.contains(path));
            let mut expected: Vec<Vec<u8>> = hidden.map(|path| now_visible(path)).collect();
            expected.extend([".gitdupe", "notes/moved.md"].map(now_visible));
            warnings(&output, expected);
            detached(&notes.root);
            assert!(changed_since(&files, &notes.root).is_empty());
            runs.push(said.runs);
        }
        assert_eq!(runs[0], runs[1]);
    });
}

#[test]
fn status_names_the_directory_to_hide_and_runs_once_it_is() {
    under_each_release(|s| {
        let notes = notes(s, "past", past_one_command_line());
        let root = &notes.root;
        let dupe = |words: &[&str]| s.git(["dupe"].iter().chain(words)).from(root).run();
        // The project tracks the first file, so that `hide` would refuse its directory.
        s.git(["rm", "-q", "--cached", "--", &notes.files[0]])
            .from(root)
            .succeeds();
        assert_eq!(dupe(&["unhide", "notes"]).end, End::Code(0));

        let refused = dupe(&["status"]);
        assert_eq!(refused.end, End::Code(128), "{refused:?}");
        assert!(refused.stdout.is_empty(), "{refused:?}");
        let directory = notes.files[0].rsplit_once('/').unwrap().0;
        names_a_way_out(&refused, notes.files.len() + 1, directory);
        let hint = refused.lines("hint")[0];
        runs_as_offered(
            s,
            root,
            offered(hint, b"run from the root, '", b"' hides it"),
        );
        let status = dupe(&["status"]);
        assert_eq!(status.end, End::Code(0), "{status:?}");

        assert_eq!(dupe(&["unhide", directory]).end, End::Code(0));
        assert_eq!(dupe(&["detach", "--force"]).end, End::Code(0));
        detached(root);
    });
}

#[test]
fn a_second_machine_s_clone_writes_every_absent_file_but_one_the_project_tracks() {
    under_each_release(|s| {
        let mut runs = Vec::new();
        for (name, count) in [("few", FEW), ("past", past_one_command_line())] {
            let first = notes(s, name, count);
            for words in [
                &["unhide", "notes"][..],
                &["commit", "-qam", "unhidden"],
                &["push", "-q", "origin", "main"],
            ] {
                s.git(["dupe"].iter().chain(words))
                    .from(&first.root)
                    .succeeds();
            }
            let root = s.dir().join(format!("{name}-second"));
            s.public_clone(&first.root, &root);
            fs::remove_file(root.join(&first.files[0])).unwrap();

            let words = ["dupe", "clone", text(&first.remote), "-b", "main"];
            let (output, said) = said(s, "clone", s.git(words).from(&root));
            let unwritten: Vec<_> = output
                .lines("warning")
                .into_iter()
                .filter(|line| line.starts_with(first.files[0].as_bytes()))
                .collect();
            assert_eq!(unwritten.len(), 2, "{output:?}");
            assert_eq!(output.lines("warning").len(), 2, "{output:?}");
            assert!(!root.join(&first.files[0]).exists());
            for path in &first.files[1..] {
                assert_eq!(fs::read(root.join(path)).unwrap(), b"private\n");
            }
            assert_eq!(region_rules(&root), a_rule_each(&first.files));
            assert_eq!(privately_tracked(s, &root).len(), count + 1);
            runs.push(said.runs);
        }
        assert_eq!(runs[0], runs[1]);
    });
}

#[test]
fn a_mv_of_more_directories_than_one_command_line_names_ends_without_its_hint() {
    under_each_release(|s| {
        for (name, count, hints) in [("few", 2, 1), ("past", past_one_command_line(), 0)] {
            let root = s.dir().join(name);
            s.attached_project(&root);
            let directories: Vec<String> = (0..count).map(|at| format!("d{at:05}")).collect();
            write(
                &root,
                ".gitdupe",
                (directories.join("\n") + "\n").as_bytes(),
            );
            for directory in &directories {
                write(&root, &format!("{directory}/saved"), b"private\n");
            }
            s.git(["dupe", "add", "-A"]).from(&root).succeeds();

            // The new places alone pass the command line, where the words typed fit.
            let into = &long_named("moved", 1)[0];
            fs::create_dir_all(root.join(into)).unwrap();
            let words = ["dupe", "mv"].into_iter();
            let words = words.chain(directories.iter().map(String::as_str));
            let output = s.git(words.chain([into.as_str()])).from(&root).succeeds();
            assert_eq!(output.lines("hint").len(), hints, "{name}: {output:?}");
            assert!(output.lines("warning").is_empty(), "{name}: {output:?}");
            let last = root.join(into).join(&directories[count - 1]);
            assert_eq!(fs::read(last.join("saved")).unwrap(), b"private\n");
        }
    });
}
