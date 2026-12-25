//! The hint after the refusal of a list that does not fit on one Git command line (G23,
//! G25): the directory it names, that its command, run as the line shows it, is the way out
//! of that refusal, and the refusals after which no directory is offered because hiding one
//! is none: `status` then names Git's own status, and the others nothing.

use std::fs;
use std::path::{Path, PathBuf};

use crate::harness::{
    Bulk, End, Output, Scenario, Tree, changed_since, command_line_limit, holds, long_named,
    name_accepted, names, offered, past_one_command_line, private_add, private_commit,
    privately_tracked, run_traced, runs_as_offered, under_each_release, write,
};

/// An attached project whose `.gitdupe` lists `paths`, most of them long and with nothing at
/// them.
fn listing(s: &Scenario, name: &str, paths: &[String]) -> PathBuf {
    let root = s.dir().join(name);
    s.attached_project(&root);
    list(&root, paths);
    root
}

fn list(root: &Path, paths: &[String]) {
    write(root, ".gitdupe", (paths.join("\n") + "\n").as_bytes());
}

fn owned(paths: &[&str]) -> Vec<String> {
    paths.iter().map(|path| (*path).to_owned()).collect()
}

/// The directory that holds each of `files`, which `long_named` gave.
fn deepest(files: &[String]) -> &str {
    files[0].rsplit_once('/').unwrap().0
}

/// `git <words>`, a command that runs an editor, if any, that changes nothing.
fn run(s: &Scenario, from: &Path, words: &[&str]) -> Output {
    s.git(words).from(from).variable("GIT_EDITOR", "true").run()
}

/// `git <words>` in the workspace at `root`, from `directory` below it, is refused for a list
/// of `count` paths, having printed and changed nothing: `fatal:` is the first line on
/// standard error, and the one `hint:`, where there is one, the next. The hint.
fn refused(
    s: &Scenario,
    root: &Path,
    directory: &str,
    words: &[&str],
    count: usize,
) -> Option<Vec<u8>> {
    let state = || [".git/index", ".git/dupe/index"].map(|index| fs::read(root.join(index)).ok());
    let (indexes, tree) = (state(), Tree::working(root));
    let output = run(s, &root.join(directory), words);
    assert_eq!(output.end, End::Code(128), "{words:?}: {output:?}");
    assert!(output.stdout.is_empty(), "{words:?}: {output:?}");
    assert!(indexes == state(), "{words:?}");
    let changed = changed_since(&tree, root);
    assert!(changed.is_empty(), "{words:?}: {changed:?}");

    let mut lines = output.stderr.split(|&byte| byte == b'\n');
    let refusal = lines.next().unwrap().strip_prefix(b"fatal: ");
    let refusal = refusal.unwrap_or_else(|| panic!("{words:?}: {output:?}"));
    assert!(
        holds(refusal, format!("a list of {count} paths ").as_bytes()),
        "{words:?}: {output:?}"
    );
    assert_eq!(output.lines("fatal").len(), 1, "{words:?}: {output:?}");
    let hints = output.lines("hint");
    assert!(hints.len() <= 1, "{words:?}: {output:?}");
    let next = lines.next().unwrap().strip_prefix(b"hint: ");
    assert_eq!(next, hints.first().copied(), "{words:?}: {output:?}");
    next.map(<[u8]>::to_vec)
}

/// Runs the command `hint` offers for `directory`, from `root`, where the hint says to.
fn taken(s: &Scenario, root: &Path, hint: Option<Vec<u8>>, directory: &str) {
    let hint = hint.unwrap_or_else(|| panic!("no hint names {directory}"));
    let opening = format!("{directory} holds hidden paths of that list; run from the root, '");
    assert!(
        hint.starts_with(opening.as_bytes()),
        "{} names no {directory}",
        hint.escape_ascii()
    );
    names(&hint, b"everything else there");
    runs_as_offered(s, root, offered(&hint, opening.as_bytes(), b"' hides it"));
    let listed = fs::read(root.join(".gitdupe")).unwrap();
    assert!(listed.ends_with(format!("\n{directory}\n").as_bytes()));
}

/// `git <words>`, refused for `count` paths, names `directory`, and is no longer refused once
/// its command has run.
fn way_out(s: &Scenario, root: &Path, from: &str, words: &[&str], count: usize, directory: &str) {
    let hint = refused(s, root, from, words, count);
    taken(s, root, hint, directory);
    let output = run(s, &root.join(from), words);
    assert_eq!(output.end, End::Code(0), "{words:?}: {output:?}");
}

/// `git <words>`, a `status` refused for `count` paths, offers no directory to hide but Git's
/// own status of the private repository, and what that prints, run where the refusal was met.
fn gits_own_status(s: &Scenario, root: &Path, from: &str, words: &[&str], count: usize) -> Vec<u8> {
    let hint = refused(s, root, from, words, count);
    let hint = hint.unwrap_or_else(|| panic!("{words:?}: no hint"));
    let command = offered(&hint, b"'", b"' needs no such list");
    assert_eq!(command, b"git dupe git status", "{words:?}");
    names(&hint, b"no untracked file");
    runs_as_offered(s, &root.join(from), command).stdout
}

/// Hidden files past the command line in `bulk/`, beside `docs/notes.md`, privately tracked
/// and changed, and one file in `bulk/` that is not hidden.
fn bulk_beside_a_change(s: &Scenario) -> Bulk {
    let bulk = Bulk::past(s);
    let root = &bulk.root;
    write(root, "docs/notes.md", b"private\n");
    private_add(s, root, "docs/notes.md");
    private_commit(s, root);
    write(root, "docs/notes.md", b"edited\n");
    let stray = format!("{}/stray.md", bulk.deepest());
    write(root, &stray, b"not hidden\n");
    bulk
}

/// Each of `commands`, `git <words>` from a directory, is refused, with every hidden path in
/// its list or, where `below`, those of `bulk/` alone, and `bulk/` is the way out.
fn bulk_is_the_way_out(s: &Scenario, commands: &[(&str, &[&str], bool)]) {
    let bulk = bulk_beside_a_change(s);
    let root = &bulk.root;
    for (from, words, below) in commands {
        bulk.hide::<&str>(&[]);
        s.private(root).git(["reset", "-q"]).succeeds();
        s.git(["dupe", "log", "-1"]).from(root).succeeds();
        // `.gitdupe` and `docs/notes.md` are the others.
        let count = bulk.files.len() + if *below { 0 } else { 2 };
        way_out(s, root, from, words, count, bulk.deepest());
    }
}

#[test]
fn a_refused_status_or_add_names_the_directory_whose_hiding_ends_it() {
    under_each_release(|s| {
        bulk_is_the_way_out(
            s,
            &[
                ("", &["dupe", "status"], false),
                ("docs", &["dupe", "status", "--porcelain", "-z"], false),
                ("", &["dupe", "status", "bulk"], true),
                ("", &["dupe", "add", "-e", "."], false),
                ("bulk", &["dupe", "add", "-p", "."], true),
            ],
        );
    });
}

#[test]
fn a_refused_clean_names_the_directory_whose_hiding_ends_it() {
    under_each_release(|s| {
        bulk_is_the_way_out(
            s,
            &[
                ("docs", &["dupe", "clean", "-n"], false),
                ("", &["dupe", "clean", "-nd", "docs"], false),
                ("", &["dupe", "clean", "-nX"], false),
                ("", &["dupe", "clean", "-ndX"], false),
            ],
        );
    });
}

/// Hidden one by one beside a file the project tracks, for which `hide` refuses the directory.
#[test]
fn a_refused_status_with_no_directory_to_hide_names_git_s_own_status() {
    under_each_release(|s| {
        let bulk = bulk_beside_a_change(s);
        let root = &bulk.root;
        let public = format!("{}/public.rs", bulk.deepest());
        write(root, &public, b"public\n");
        s.git(["add", "--", &public]).from(root).succeeds();
        // `.gitdupe` and `docs/notes.md` are the others.
        let (below, all) = (bulk.files.len(), bulk.files.len() + 2);
        for (from, words, count) in [
            ("", &["dupe", "status"][..], all),
            ("docs", &["dupe", "status", "--porcelain", "-z"], all),
            ("bulk", &["dupe", "status", "--short", "."], below),
        ] {
            let status = gits_own_status(s, root, from, words, count);
            assert!(holds(&status, b"notes.md"), "{}", status.escape_ascii());
            assert!(
                !holds(&status, b"Untracked files:"),
                "{}",
                status.escape_ascii()
            );
        }
        // Git's own `add` and `clean`, unguarded, are no way to do what these refuse.
        for words in [&["dupe", "add", "-p", "."][..], &["dupe", "clean", "-nX"]] {
            assert_eq!(refused(s, root, "", words, all), None);
        }
    });
}

/// `hide` refuses `notes`, which holds a publicly tracked path: the two directories below it
/// are named, one after the other.
#[test]
fn a_list_still_too_long_names_the_next_directory_and_never_one_hide_refuses() {
    under_each_release(|s| {
        let [one, other] = ["notes/a", "notes/b"].map(|at| long_named(at, past_one_command_line()));
        let root = listing(s, "tracked", &[&one[..], &other].concat());
        write(&root, "notes/shared.md", b"public\n");
        s.git(["add", "--", "notes/shared.md"])
            .from(&root)
            .succeeds();
        let status = ["dupe", "status"];
        let hint = refused(s, &root, "", &status, one.len() + other.len() + 1);
        taken(s, &root, hint, deepest(&one));
        way_out(s, &root, "", &status, other.len() + 2, deepest(&other));

        // A path below a nested repository is refused too, the repository itself is not.
        let inside = long_named("lib/repository/notes", past_one_command_line());
        let root = listing(s, "nested", &inside);
        let repository = root.join("lib/repository");
        fs::create_dir_all(&repository).unwrap();
        s.git(["init", "-q"]).from(&repository).succeeds();
        way_out(s, &root, "", &status, inside.len() + 1, "lib/repository");
    });
}

/// The narrowest directory that holds most of the paths, and not a wider one for the sake of
/// the few beside it, where something not hidden stands.
#[test]
fn a_directory_wider_than_most_of_the_paths_is_not_named() {
    under_each_release(|s| {
        let private = long_named("work/private", past_one_command_line());
        let beside = owned(&["work/one.env", "work/other.env"]);
        let root = listing(s, "wide", &[&private[..], &beside].concat());
        write(&root, "work/draft.md", b"to be published\n");
        let count = private.len() + 3;
        let status = ["dupe", "status"];
        way_out(s, &root, "", &status, count, deepest(&private));
        let public = s.git(["status", "--porcelain"]).from(&root).succeeds();
        assert!(holds(&public.stdout, b"work/"), "{public:?}");
    });
}

#[test]
fn a_directory_is_offered_as_a_shell_and_hide_read_it() {
    under_each_release(|s| {
        for (at, name) in ["two $words", "it's x!!y", ":(top)x", "-x"]
            .iter()
            .enumerate()
        {
            let listed = long_named(name, past_one_command_line());
            let root = s.dir().join(format!("quoted-{at}"));
            s.attached_project(&root);
            if !name_accepted(&root, name.as_bytes(), "a directory so named is offered") {
                continue;
            }
            list(&root, &listed);
            let status = ["dupe", "status"];
            way_out(s, &root, "", &status, listed.len() + 1, deepest(&listed));
        }

        // `hide` reads `a[1]` as a pattern, and a path below it too: only what is above it is
        // offered.
        let below = long_named("above/a[1]", past_one_command_line());
        let root = listing(s, "pattern", &below);
        way_out(s, &root, "", &["dupe", "status"], below.len() + 1, "above");
        let alone = long_named("a[1]", past_one_command_line());
        let root = listing(s, "pattern-alone", &alone);
        gits_own_status(s, &root, "", &["dupe", "status"], alone.len() + 1);
    });
}

#[test]
fn no_directory_is_offered_while_hide_refuses_for_the_list_of_hidden_paths_itself() {
    under_each_release(|s| {
        let listed = long_named("notes", past_one_command_line());
        let root = listing(s, "tracked", &listed);
        s.git(["add", "-f", "--", ".gitdupe"])
            .from(&root)
            .succeeds();
        let status = ["dupe", "status"];
        // `.gitdupe` twice: as a hidden path, and as one the project tracks.
        gits_own_status(s, &root, "", &status, listed.len() + 2);

        let root = s.dir().join("unreadable");
        s.attached_project(&root);
        for path in &listed {
            write(&root, path, b"private\n");
        }
        private_add(s, &root, "notes");
        write(&root, ".gitdupe", b"\xff\xfen\0\n\0");
        gits_own_status(s, &root, "", &status, listed.len() + 1);
    });
}

#[test]
fn no_directory_is_offered_where_the_list_is_long_for_what_hiding_leaves_in_it() {
    under_each_release(|s| {
        let status = ["dupe", "status"];
        let two = ["notes/a.md", "notes/b.md"];
        let past = past_one_command_line();

        // Released and not yet committed: hiding the directory would hide them again.
        let root = s.dir().join("released");
        s.attached_project(&root);
        let released = long_named("notes/released", past);
        for path in released.iter().map(String::as_str).chain(two) {
            write(&root, path, b"private\n");
        }
        private_add(s, &root, "notes");
        private_commit(s, &root);
        let directory = deepest(&released);
        s.git(["dupe", "rm", "-rq", "--cached", "--", directory])
            .from(&root)
            .succeeds();
        assert_eq!(privately_tracked(s, &root).len(), two.len());
        let count = released.len() + two.len() + 1;
        gits_own_status(s, &root, "", &status, count);

        // The project's own files below a directory already hidden.
        let root = listing(
            s,
            "excluded",
            &[&owned(&["vendor"])[..], &owned(&two)].concat(),
        );
        let shared = long_named("vendor", past);
        for path in &shared {
            write(&root, path, b"public\n");
        }
        s.git(["add", "-f", "--", "vendor"]).from(&root).succeeds();
        let count = shared.len() + two.len() + 2;
        gits_own_status(s, &root, "", &status, count);

        // Hidden one by one in a directory of the project's, which `hide` refuses: the two in
        // another are not the way out.
        let among = long_named("src", past);
        let root = listing(s, "among", &[&among[..], &owned(&two)].concat());
        let public = format!("{}/public.rs", deepest(&among));
        write(&root, &public, b"public\n");
        s.git(["add", "--", &public]).from(&root).succeeds();
        let count = among.len() + two.len() + 1;
        gits_own_status(s, &root, "", &status, count);

        // As many as fit where each is named once, and `-X` names each three times.
        let among = &among[..past / 2];
        list(&root, &[among, &owned(&two)].concat());
        let output = run(s, &root, &status);
        assert_eq!(output.end, End::Code(0), "{output:?}");
        let count = among.len() + two.len() + 1;
        let clean = ["dupe", "clean", "-nX"];
        assert_eq!(refused(s, &root, "", &clean, count), None);

        // Nor does it take away the words typed, which are most of the command line.
        let typed = long_named("build", past * 3 / 4);
        let typed = typed.iter().map(String::as_str);
        let clean: Vec<&str> = ["dupe", "clean", "-nd", "--"]
            .into_iter()
            .chain(typed)
            .collect();
        assert_eq!(refused(s, &root, "", &clean, count), None);
    });
}

/// The project's files below a hidden directory, as many as there would be room for if a
/// pathspec that leaves a path out were no longer than one that names it, with the shortest
/// names, so that what is written around each is most of it: one of the counts lies there on
/// each platform.
#[test]
fn no_directory_is_offered_where_only_what_is_written_around_the_paths_leaves_no_room() {
    under_each_release(|s| {
        let root = listing(s, "short", &owned(&["notes/a", "notes/b", "v"]));
        for path in ["notes/a", "notes/b", "v/private"] {
            write(&root, path, b"private\n");
        }
        let public = || s.git(["hash-object", "-w", "--stdin"]).from(&root);
        let blob = public().input(b"public\n").succeeds().stdout;
        let blob = blob.trim_ascii().escape_ascii().to_string();
        for room in [34, 26] {
            let count = command_line_limit() / room;
            let entry = |at: usize| format!("100644 {blob} 0\tv/{at:05}\0");
            let entries: String = (0..count).map(entry).collect();
            s.git(["update-index", "-z", "--index-info"])
                .from(&root)
                .input(entries.as_bytes())
                .succeeds();
            for words in [&["dupe", "status"][..], &["dupe", "add", "-p", "."]] {
                let output = run(s, &root, words);
                let status = words[1] == "status" && output.end == End::Code(128);
                let hints = output.lines("hint");
                assert_eq!(hints.len(), usize::from(status), "{words:?}: {output:?}");
                for hint in hints {
                    names(hint, b"'git dupe git status'");
                }
                if room == 26 {
                    assert_eq!(output.end, End::Code(128), "{words:?}: {output:?}");
                }
            }
        }
    });
}

/// Every path typed is in the list whatever is hidden above it: the words typed in the
/// directory that holds them fit, and the paths from the root do not.
#[test]
fn no_directory_is_offered_for_a_list_of_the_paths_typed() {
    under_each_release(|s| {
        let hidden = long_named("notes", past_one_command_line());
        let root = listing(s, "typed", &hidden);
        let directory = deepest(&hidden);
        fs::create_dir_all(root.join(directory)).unwrap();
        let names = hidden.iter().map(|path| path.rsplit_once('/').unwrap().1);
        let words: Vec<&str> = ["dupe", "status"].into_iter().chain(names).collect();
        gits_own_status(s, &root, directory, &words, hidden.len());
        // Brought in by the directory, they are gone from it once that is hidden.
        let status = ["dupe", "status", "notes"];
        way_out(s, &root, "", &status, hidden.len(), directory);

        // Typed beside it, paths at which nothing hidden lies are never in the list.
        list(&root, &hidden);
        let scratch = long_named("scratch", past_one_command_line());
        let from = deepest(&scratch);
        fs::create_dir_all(root.join(from)).unwrap();
        let notes = "../".repeat(from.split('/').count()) + "notes";
        let names = scratch.iter().map(|path| path.rsplit_once('/').unwrap().1);
        let words: Vec<&str> = ["dupe", "status", &notes]
            .into_iter()
            .chain(names)
            .collect();
        way_out(s, &root, from, &words, hidden.len(), directory);
    });
}

/// `clean` spares `whole`, which holds nothing but hidden paths, by one pattern: hiding it
/// would leave the list as it is.
#[test]
fn a_clean_names_a_directory_it_could_not_spare_by_one_pattern() {
    under_each_release(|s| {
        let past = past_one_command_line();
        let whole = long_named("whole", past + 1);
        let beside = long_named("beside", past);
        let hidden = [&whole[..], &beside].concat();
        let root = listing(s, "collapsed", &hidden);
        for path in &hidden {
            write(&root, path, b"private\n");
        }
        write(&root, "beside/stray.md", b"not hidden\n");
        let stray = format!("{}/stray.md", deepest(&beside));
        write(&root, &stray, b"not hidden\n");
        let count = hidden.len() + 1;
        let clean = ["dupe", "clean", "-n"];
        way_out(s, &root, "", &clean, count, deepest(&beside));
    });
}

/// Under `-X` without `-d` the listing asked first names each hidden directory: it is what
/// does not fit.
#[test]
fn a_clean_whose_question_does_not_fit_names_the_directory() {
    under_each_release(|s| {
        let hidden = long_named("cache", past_one_command_line());
        let root = listing(s, "directories", &hidden);
        for path in &hidden {
            fs::create_dir_all(root.join(path)).unwrap();
        }
        let clean = ["dupe", "clean", "-nX"];
        way_out(s, &root, "", &clean, hidden.len(), deepest(&hidden));

        // Hiding `notes` leaves the question too long for those in the project's directory.
        list(
            &root,
            &[&hidden[..], &owned(&["notes/a", "notes/b"])].concat(),
        );
        for notes in ["notes/a", "notes/b"] {
            fs::create_dir_all(root.join(notes)).unwrap();
        }
        let public = format!("{}/public.rs", deepest(&hidden));
        write(&root, &public, b"public\n");
        s.git(["add", "-f", "--", &public]).from(&root).succeeds();
        let count = hidden.len() + 2;
        assert_eq!(refused(s, &root, "", &clean, count), None);
    });
}

/// The runs of git-dupe's own that `git <words>` makes, refused at `root`.
fn runs(s: &Scenario, root: &Path, words: &[&str]) -> Vec<Vec<u8>> {
    let (output, runs) = run_traced(s.git(words).from(root), &s.dir().join("trace"));
    assert_eq!(output.end, End::Code(128), "{words:?}: {output:?}");
    let runs = runs.own();
    runs.commands().into_iter().map(<[u8]>::to_vec).collect()
}

#[test]
fn a_hint_asks_two_questions_however_many_directories_there_are_and_none_where_none_is_shared() {
    under_each_release(|s| {
        let past = past_one_command_line();
        let status = ["dupe", "status"];
        let one = listing(s, "one", &long_named("notes", past));
        let asked = runs(s, &one, &status);
        let each = |at: usize| long_named(&format!("n/{at:03}"), 2);
        let many: Vec<String> = (0..past / 2 + 1).flat_map(each).collect();
        let many = listing(s, "many", &many);
        assert_eq!(runs(s, &many, &status), asked);

        let alone = |at: usize| long_named(&format!("{at:05}"), 1);
        let apart: Vec<String> = (0..past).flat_map(alone).collect();
        let apart = listing(s, "apart", &apart);
        let unasked = runs(s, &apart, &status);
        assert_eq!(asked.len(), unasked.len() + 2, "{asked:?}\n{unasked:?}");
        for question in ["ls-files", "version"] {
            let made = |runs: &[Vec<u8>]| {
                runs.iter()
                    .filter(|run| *run == question.as_bytes())
                    .count()
            };
            assert_eq!(made(&asked), made(&unasked) + 1, "{question}: {asked:?}");
        }
    });
}

/// Two hidden paths in each of so many directories at the root that the directories alone
/// pass the command line: the hint's question does not fit either.
#[test]
fn a_question_for_the_hint_that_does_not_fit_names_no_directory() {
    under_each_release(|s| {
        // As long as a name can be, and beside each other.
        let count = command_line_limit() / 200 + 1;
        let directory = |at: usize| format!("{at:05}{}", "d".repeat(195));
        let two = |at: usize| ["a", "b"].map(|file| format!("{}/{file}", directory(at)));
        let paths: Vec<String> = (0..count).flat_map(two).collect();
        let root = listing(s, "wide", &paths);
        let status = ["dupe", "status"];
        gits_own_status(s, &root, "", &status, paths.len() + 1);
    });
}
