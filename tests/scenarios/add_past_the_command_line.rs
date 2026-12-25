//! `add` where the hidden paths it stages, one pathspec each, pass one Git command line: Git
//! is given the same list on standard input, whole, and stages what it stages where the list
//! fits (G13, G14, G15, G22), however git-dupe itself ends (G21). `-p` and `-e`, under which
//! Git asks the user, are refused with the count and the directory to hide (G23, G25).

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use crate::harness::{
    End, ForwardEffect, Output, Scenario, entry_names, holds, long_named, name_accepted, names,
    names_a_way_out, past_one_command_line, private_add, private_alias, private_commit, records,
    run_traced, under_each_release, write,
};

/// How many files are a few: their pathspecs fit on one command line.
const FEW: usize = 6;

/// The words by which Git's `add` reads its list from standard input.
const FROM_INPUT: [&[u8]; 2] = [b"--pathspec-from-file=-", b"--pathspec-file-nul"];

/// Names a list ended by newlines, or read as Git quotes one or as a pattern, would lose.
const ODD_NAMES: [&str; 5] = [
    "a b.md",
    "\"quoted\".md",
    "back\\slash.md",
    ":(top)magic.md",
    "s*r.md",
];

/// A project attached, its hidden paths `notes`, `vendor`, and each privately tracked file:
/// `count` files below `bulk/`, which is itself not hidden, and one or more of every kind
/// `add` tells apart.
struct Laid {
    root: PathBuf,
    bulk: Vec<String>,
    /// The files outside `bulk/` with a private change: each `git status` letter and path, in
    /// byte order.
    changed: Vec<(&'static str, String)>,
}

fn laid(s: &Scenario, name: &str, count: usize) -> Laid {
    let root = s.dir().join(name);
    s.attached_project(&root);
    let bulk = long_named("bulk", count);
    let odd = ODD_NAMES
        .into_iter()
        .filter(|name| name_accepted(&root, name.as_bytes(), "a file so named is staged"));
    let edited: Vec<&str> = [
        ".env.local",
        "docs/notes.md",
        "notes/changed.md",
        "vendor/mine.md",
    ]
    .into_iter()
    .chain(odd)
    .collect();
    let tracked = edited.iter().copied().chain(["notes/gone.md"]);
    let tracked: Vec<&str> = tracked.chain(bulk.iter().map(String::as_str)).collect();
    for path in &tracked {
        write(&root, path, b"private\n");
    }
    write(&root, ".gitdupe", b"notes\nvendor\n");
    for directory in ["bulk", "notes", "vendor", ".gitdupe"] {
        private_add(s, &root, directory);
    }
    s.private(&root)
        .git(["add", "-f", "--"].iter().chain(&edited))
        .variable("GIT_LITERAL_PATHSPECS", "1")
        .succeeds();
    private_commit(s, &root);

    let ignore = [&fs::read(root.join(".gitignore")).unwrap()[..], b"*.tmp\n"].concat();
    write(&root, ".gitignore", &ignore);
    write(&root, "vendor/shared.md", b"public\n");
    s.git(["add", "-f", "--", ".gitignore", "vendor/shared.md"])
        .from(&root)
        .succeeds();
    s.commit_public(&root);

    for path in &tracked {
        write(&root, path, b"changed\n");
    }
    fs::remove_file(root.join("notes/gone.md")).unwrap();
    write(&root, "notes/new.md", b"new\n");
    write(&root, "notes/cache.tmp", b"ignored\n");
    write(&root, "loose.md", b"the project's, untracked\n");
    write(&root, "docs/design.md", b"the project's, changed\n");
    write(&root, "fresh/one.md", b"not hidden yet\n");
    s.git(["dupe", "log", "-1"]).from(&root).succeeds();

    let modified = edited.iter().map(|path| ("M", (*path).to_owned()));
    let others = [("D", "notes/gone.md"), ("A", "notes/new.md")];
    let others = others.map(|(letter, path)| (letter, path.to_owned()));
    let mut changed: Vec<_> = modified.chain(others).collect();
    changed.sort_by(|one, other| one.1.cmp(&other.1));
    Laid {
        root,
        bulk,
        changed,
    }
}

/// What the private index stages against `HEAD`: outside `bulk/`, each letter and path, and
/// how many paths below it.
fn staged(s: &Scenario, root: &Path) -> (Vec<(String, String)>, usize) {
    let words = ["diff", "--cached", "--name-status", "--no-renames", "-z"];
    let output = s.private(root).git(words).succeeds();
    let fields = records(&output.stdout, 0);
    let text = |field: &[u8]| String::from_utf8(field.to_vec()).unwrap();
    let pairs = fields.chunks(2).map(|pair| (text(pair[0]), text(pair[1])));
    let (bulk, named): (Vec<_>, Vec<_>) = pairs.partition(|(_, path)| path.starts_with("bulk/"));
    (named, bulk.len())
}

fn private_index(s: &Scenario, root: &Path) -> BTreeSet<Vec<u8>> {
    let output = s.private(root).git(["ls-files", "-z"]).succeeds();
    let paths = records(&output.stdout, 0);
    paths.into_iter().map(<[u8]>::to_vec).collect()
}

/// No file of git-dupe's own is left in the private repository.
fn nothing_left_behind(root: &Path) {
    let names = entry_names(&root.join(".git/dupe"));
    let own = |name: &&std::ffi::OsString| name.to_string_lossy().starts_with("git-dupe-");
    assert_eq!(names.iter().find(own), None, "{names:?}");
}

/// What a form of `add` did in a workspace, `bulk/` counted as all of it or none.
#[derive(Debug, PartialEq, Eq)]
struct Did {
    end: End,
    own_lines: Vec<Vec<u8>>,
    printed: Vec<Vec<u8>>,
    staged: Vec<(String, String)>,
    bulk_staged: bool,
    commands: Vec<Vec<u8>>,
}

/// Runs `git <words>` in the workspace, the list of its first `add` read from standard input
/// or not, and takes the private index back to `HEAD`.
fn did(s: &Scenario, laid: &Laid, words: &[&str], from_input: bool) -> Did {
    let root = &laid.root;
    let git_directory = entry_names(&root.join(".git"));
    let (output, runs) = run_traced(s.git(words).from(root), &s.dir().join("trace"));
    let own = runs.own();
    let adds: Vec<&Vec<Vec<u8>>> = own
        .words()
        .iter()
        .zip(own.commands())
        .filter(|(_, command)| *command == b"add")
        .map(|(words, _)| words)
        .collect();
    // A hiding `add` first stages `.gitdupe`, by a run of its own.
    let lists: Vec<_> = adds.iter().filter(|words| words[0] == b"-c").collect();
    assert!((1..=2).contains(&lists.len()), "{words:?}: {adds:?}");
    let reads = |run: &[Vec<u8>]| FROM_INPUT.iter().all(|word| run.iter().any(|w| w == word));
    assert_eq!(reads(lists[0]), from_input, "{words:?}");
    let carries = lists[0].iter().any(|word| word.starts_with(b":("));
    assert_eq!(carries, !from_input, "{words:?}");

    nothing_left_behind(root);
    assert_eq!(entry_names(&root.join(".git")), git_directory, "{words:?}");
    let (staged, bulk) = staged(s, root);
    assert!(bulk == 0 || bulk == laid.bulk.len(), "{words:?}: {bulk}");
    s.private(root).git(["reset", "-q"]).succeeds();
    let levels = ["fatal", "error", "warning", "hint"].into_iter();
    let lines = levels.flat_map(|level| output.lines(level));
    let printed = records(&output.stdout, b'\n').into_iter();
    Did {
        end: output.end,
        own_lines: lines.map(<[u8]>::to_vec).collect(),
        printed: printed
            .filter(|line| !holds(line, b"bulk/"))
            .map(<[u8]>::to_vec)
            .collect(),
        staged,
        bulk_staged: bulk > 0,
        commands: own.commands().into_iter().map(<[u8]>::to_vec).collect(),
    }
}

/// The words of a form of `add`, its exit status, and what it stages outside `bulk/`.
type Form<'f> = (&'f [&'f str], i32, Vec<(String, String)>);

/// Every private change of a workspace, but the one at `without`, and beside `with`.
fn changes(laid: &Laid, without: &[&str], with: &[(&str, &str)]) -> Vec<(String, String)> {
    let kept = laid.changed.iter();
    let kept = kept.filter(|(_, path)| !without.contains(&path.as_str()));
    let kept = kept.map(|(letter, path)| ((*letter).to_owned(), path.clone()));
    let with = with.iter();
    let with = with.map(|(letter, path)| ((*letter).to_owned(), (*path).to_owned()));
    let mut changes: Vec<_> = kept.chain(with).collect();
    changes.sort_by(|one, other| one.1.cmp(&other.1));
    changes
}

/// Runs each form in turn where its list fits and where it does not: it does what `forms`
/// says in the first, and in the second the same, in as many Git runs.
fn the_same_past_the_line(s: &Scenario, forms: impl Fn(&Laid) -> Vec<Form<'static>>) {
    let few = laid(s, "few", FEW);
    let past = laid(s, "past", past_one_command_line());
    for laid in [&few, &past] {
        private_alias(s, &laid.root, "all", "-c core.quotePath=false add -A");
    }
    for (words, code, expected) in forms(&few) {
        let fits = did(s, &few, words, false);
        assert_eq!(fits.end, End::Code(code), "{words:?}: {fits:?}");
        assert_eq!(fits.staged, expected, "{words:?}");
        assert_eq!(fits.bulk_staged, !words.contains(&"-n"), "{words:?}");
        let skipped = |line: &&Vec<u8>| holds(line, b"1 path the project's Git tracks was");
        assert_eq!(fits.own_lines.iter().filter(skipped).count(), 1, "{fits:?}");
        assert_eq!(did(s, &past, words, true), fits, "{words:?}");
    }
}

#[test]
fn every_change_is_staged_as_where_the_list_fits() {
    under_each_release(|s| {
        the_same_past_the_line(s, |laid| {
            let every = changes(laid, &[], &[]);
            vec![
                (&["dupe", "add", "."], 0, every.clone()),
                (&["dupe", "add", "-A"], 0, every.clone()),
                (&["dupe", "all"], 0, every.clone()),
                (&["--literal-pathspecs", "dupe", "add", "."], 0, every),
            ]
        });
    });
}

#[test]
fn options_and_operands_beside_the_list_do_what_they_do_where_it_fits() {
    under_each_release(|s| {
        the_same_past_the_line(s, |laid| {
            let ignored = [("A", "notes/cache.tmp")];
            let hidden = [("M", ".gitdupe"), ("A", "fresh/one.md")];
            vec![
                (&["dupe", "add", "-f", "."], 0, changes(laid, &[], &ignored)),
                (
                    &["dupe", "add", "-u", "."],
                    0,
                    changes(laid, &["notes/new.md"], &[]),
                ),
                (&["dupe", "add", "-n", "."], 0, Vec::new()),
                // Git's own refusal of an ignored path, after the rest is staged.
                (
                    &["dupe", "add", ".", "notes/cache.tmp"],
                    1,
                    changes(laid, &[], &[]),
                ),
                // Last, because it hides a directory and so changes `.gitdupe`.
                (
                    &["dupe", "add", ".", "fresh"],
                    0,
                    changes(laid, &[], &hidden),
                ),
            ]
        });
    });
}

#[test]
fn from_a_subdirectory_only_what_lies_at_or_below_it_is_staged() {
    under_each_release(|s| {
        let laid = laid(s, "past", past_one_command_line());
        let below = laid.root.join("bulk");
        s.git(["dupe", "add", "."]).from(&below).succeeds();
        assert_eq!(staged(s, &laid.root), (Vec::new(), laid.bulk.len()));
    });
}

/// To Git's `add -A` and `add -u` a list that names nothing to stage means every file.
#[test]
fn a_run_left_with_nothing_to_stage_is_not_made() {
    under_each_release(|s| {
        // Every hidden path is one the project ignores, staged by the second run alone.
        let root = s.dir().join("ignored");
        s.attached_project(&root);
        let bulk = long_named("build", past_one_command_line());
        for path in &bulk {
            write(&root, path, b"private\n");
        }
        private_add(s, &root, "build");
        private_commit(s, &root);
        for path in &bulk {
            write(&root, path, b"changed\n");
        }
        write(&root, "loose.md", b"the project's\n");
        let held = private_index(s, &root);
        let (output, runs) = run_traced(
            s.git(["dupe", "add", "-A"]).from(&root),
            &s.dir().join("trace"),
        );
        assert_eq!(output.end, End::Code(0), "{output:?}");
        assert_eq!(runs.of("add"), 1, "{runs:?}");
        assert!(private_index(s, &root) == held);
        let left = s.private(&root).git(["diff", "--name-only"]).succeeds();
        assert!(left.stdout.is_empty(), "{left:?}");

        // The one hidden path there stands no more, and what is left out passes the line.
        let root = s.dir().join("gone");
        s.attached_project(&root);
        write(&root, ".gitdupe", b"sub/vendor\n");
        write(&root, "sub/loose.md", b"the project's\n");
        for path in long_named("sub/vendor", past_one_command_line()) {
            write(&root, &path, b"public\n");
        }
        s.git(["add", "-f", "--", "sub/vendor"])
            .from(&root)
            .succeeds();
        s.commit_public(&root);
        fs::remove_dir_all(root.join("sub/vendor")).unwrap();
        let (output, runs) = run_traced(
            s.git(["dupe", "add", "."]).from(&root.join("sub")),
            &s.dir().join("trace"),
        );
        assert_eq!(output.end, End::Code(0), "{output:?}");
        assert_eq!(runs.of("add"), 0, "{runs:?}");
        assert!(private_index(s, &root).is_empty());
    });
}

#[test]
fn patch_and_edit_refuse_with_the_count_and_change_nothing() {
    under_each_release(|s| {
        let laid = laid(s, "past", past_one_command_line());
        let root = &laid.root;
        // `.gitdupe`, `notes`, `vendor`, and every changed file outside them, then the one
        // skipped path.
        let below = |path: &str| path.starts_with("notes/") || path.starts_with("vendor/");
        let alone = laid.changed.iter().filter(|(_, path)| !below(path)).count();
        let count = 3 + alone + laid.bulk.len() + 1;
        let directory = laid.bulk[0].rsplit_once('/').unwrap().0;
        let index = fs::read(root.join(".git/dupe/index")).unwrap();
        for (words, count) in [
            (&["-p", "."][..], count),
            (&["-vp", "."], count),
            (&["--patch", "."], count),
            (&["-e", "."], count),
            (&["--edit", "."], count),
            (&["-p", ".", "fresh"], count + 1),
        ] {
            let git = s.git(["dupe", "add"].iter().chain(words)).from(root);
            let (output, runs) = run_traced(git.input(b"y\ny\n"), &s.dir().join("trace"));
            assert_eq!(output.end, End::Code(128), "{words:?}: {output:?}");
            assert!(output.stdout.is_empty(), "{words:?}: {output:?}");
            names_a_way_out(&output, count, directory);
            assert_eq!(runs.of("add"), 0, "{words:?}: {runs:?}");
            assert_eq!(fs::read(root.join(".git/dupe/index")).unwrap(), index);
            assert_eq!(fs::read(root.join(".gitdupe")).unwrap(), b"notes\nvendor\n");
        }
    });
}

/// Git takes the index's lock before it reads its list, so that it ends having read none.
#[test]
fn an_index_another_git_has_locked_ends_add_as_git_ends() {
    under_each_release(|s| {
        let laid = laid(s, "past", past_one_command_line());
        let private = laid.root.join(".git/dupe");
        let index = fs::read(private.join("index")).unwrap();
        fs::write(private.join("index.lock"), b"").unwrap();
        let (output, runs) = run_traced(
            s.git(["dupe", "add", "."]).from(&laid.root.join("bulk")),
            &s.dir().join("trace"),
        );
        assert_eq!(output.end, End::Code(128), "{output:?}");
        let fatal = output.lines("fatal");
        assert_eq!(fatal.len(), 1, "{output:?}");
        names(fatal[0], b"index.lock");
        assert_eq!(runs.of("add"), 1, "{runs:?}");
        assert_eq!(fs::read(private.join("index")).unwrap(), index);
        nothing_left_behind(&laid.root);
    });
}

/// git-dupe alone is killed while Git's `add` has read nothing yet: that Git runs on to its end
/// over the whole list, where a list cut short would stage the project's files.
#[test]
fn a_git_dupe_killed_while_git_reads_the_list_leaves_a_whole_one() {
    under_each_release(|s| {
        let laid = laid(s, "past", past_one_command_line());
        let words = ["-c", "help.autocorrect=0", "add"];
        let orphan = ForwardEffect::Orphan;
        let killed = s.forwarded("orphan", &["add", "-A"], true, &words, orphan);
        let output: Output = killed.run(&laid.root);
        assert_eq!(output.end, End::Code(128 + 9), "{output:?}");
        nothing_left_behind(&laid.root);
        // The second run, which stages the change to an ignored file, was never made.
        let expected = changes(&laid, &[".env.local"], &[]);
        assert_eq!(staged(s, &laid.root), (expected, laid.bulk.len()));
    });
}
