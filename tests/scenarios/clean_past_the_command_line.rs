//! `clean` where the hidden paths it spares, one `-e` pattern each, pass one Git command line:
//! each outermost directory that holds nothing but them is spared by one pattern, and what the
//! command deletes, prints, and runs is what it is where the patterns fit (G16, G22). A
//! directory whose one pattern would keep what is not hidden, or a line of Git's back, has
//! none, and patterns that do not fit even so are refused, deleting nothing (G23).

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::harness::{
    Bulk, End, FewAndPast, Output, Scenario, Tree, changed_since, equates_spellings, global_alias,
    holds, junction, names_a_way_out, private_alias, public_git, region_rules, remove_link,
    run_traced, set_mode, symlink, under_each_release, word, write,
};

/// `git <words>`, a `clean`, from `directory` of both workspaces, which past the command line
/// spares `bulk/` by one pattern and the rest by `patterns`.
fn spared_by(both: &FewAndPast, directory: &str, words: &[&str], patterns: &[&str]) -> Output {
    let alike = both.clean(directory, words);
    assert_eq!(alike.past, patterns, "{words:?}");
    alike.output
}

/// Whether `output` names `path` on standard output.
fn named(output: &Output, path: &str) -> bool {
    holds(&output.stdout, path.as_bytes())
}

/// The paths of a workspace with something hidden in every way beside `bulk/`: `notes` holds
/// nothing else, two directories deep; `mixed` holds an untracked file too, `kept` is hidden
/// as one directory, `build` is ignored, and nothing stands at `absent/one.md`.
const HIDDEN: [&str; 7] = [
    "absent/one.md",
    "build/local.cfg",
    "kept",
    "mixed/a.md",
    "mixed/deep/b.md",
    "notes/a b.md",
    "notes/deep/b.md",
];

/// What is untracked there, or ignored, and not hidden.
const LOOSE: [&str; 5] = [
    "build/out.js",
    "docs/draft.md",
    "loose.md",
    "mixed/stray.md",
    "untracked/one.md",
];

/// The patterns `HIDDEN` has past the command line: one for `mixed/deep`, and one for `notes`.
const SPARED: [&str; 7] = [
    "/.gitdupe",
    "/absent/one.md",
    "/build/local.cfg",
    "/kept",
    "/mixed/a.md",
    "/mixed/deep",
    "/notes",
];

fn hidden_in_every_way(root: &Path) -> Vec<&'static str> {
    for path in HIDDEN.iter().chain(&LOOSE).chain(&["kept/in/c.md"]) {
        if !["absent/one.md", "kept"].contains(path) {
            write(root, path, format!("{path}\n").as_bytes());
        }
    }
    HIDDEN.to_vec()
}

#[test]
fn a_clean_names_and_deletes_what_it_does_where_its_patterns_fit() {
    under_each_release(|s| {
        let both = FewAndPast::laid(s, hidden_in_every_way);
        let past = &both.past.root;
        let (files, git) = (Tree::working(past), public_git(past));
        for (flags, loose) in [
            ("-n", &["docs/draft.md", "loose.md"][..]),
            ("-nx", &["docs/draft.md", "loose.md"]),
            (
                "-nd",
                &["docs/draft.md", "loose.md", "mixed/stray.md", "untracked"],
            ),
            (
                "-ndx",
                &[
                    "build/out.js",
                    "docs/draft.md",
                    "loose.md",
                    "mixed/stray.md",
                    "untracked",
                ],
            ),
        ] {
            let output = spared_by(&both, "", &["dupe", "clean", flags], &SPARED);
            for path in loose {
                assert!(named(&output, path), "{flags}: {output:?}");
            }
            for path in [
                "bulk",
                "notes",
                ".gitdupe",
                "kept",
                "deep",
                "local.cfg",
                "a.md",
            ] {
                assert!(!named(&output, path), "{flags}: {output:?}");
            }
            spared_by(&both, "mixed", &["dupe", "clean", flags], &SPARED);
        }
        assert!(changed_since(&files, past).is_empty());
        assert!(git.changed_in(&public_git(past)).is_empty());

        let before = [&both.few, &both.past].map(|bulk| (bulk, Tree::working(&bulk.root)));
        spared_by(&both, "", &["dupe", "clean", "-fdx"], &SPARED);
        // Each loose path, and the one directory that held nothing else.
        let mut gone = [&LOOSE[..], &["untracked"]].concat();
        gone.sort_unstable();
        for (bulk, before) in before {
            assert_eq!(changed_since(&before, &bulk.root), gone);
        }
    });
}

/// A directory that can be listed and not searched until this is dropped, so that the
/// scenario's directory can be removed whatever fails.
struct Unsearchable<'s> {
    s: &'s Scenario,
    directory: PathBuf,
}

const MODES: &str = "clean_past_the_command_line";

impl Unsearchable<'_> {
    fn made(s: &Scenario, directory: PathBuf) -> Unsearchable<'_> {
        set_mode(s, &directory, 0o400, MODES);
        Unsearchable { s, directory }
    }
}

impl Drop for Unsearchable<'_> {
    fn drop(&mut self) {
        set_mode(self.s, &self.directory, 0o700, MODES);
    }
}

/// Whether permission bits hold this user: they hold back neither the superuser nor anyone
/// on Windows.
fn permissions_bind(s: &Scenario, unsearchable: &Path) -> bool {
    let denied = |cause: io::Error| cause.kind() == io::ErrorKind::PermissionDenied;
    let binds = fs::symlink_metadata(unsearchable.join("absent")).is_err_and(denied);
    if !binds {
        s.unavailable(
            "clean_past_the_command_line: a file kept from being read",
            "permission bits do not hold this user",
        );
    }
    binds
}

/// Git says that it skips a repository, and that it cannot read a `.gitignore`, only of what
/// it meets inside a directory it enters: the directory that holds either, and each above
/// it, keeps a pattern for each hidden path.
#[test]
fn gits_lines_about_a_repository_and_a_gitignore_are_those_where_the_patterns_fit() {
    under_each_release(|s| {
        let hidden = [
            "denied/.gitignore",
            "link/.gitignore",
            "link/rules",
            "linked/repository",
            "listed/a.md",
            "outer/beside/a.md",
            "outer/in/.gitignore",
            "outer/in/rules",
            "repository/hidden",
            "within/deep/repository",
        ];
        let elsewhere = s.dir().join("elsewhere");
        s.repository(&elsewhere);
        let both = FewAndPast::laid(s, |root| {
            // Git walks a junction, and no symbolic link.
            fs::create_dir(root.join("linked")).unwrap();
            let linked = root.join("linked/repository");
            if word() == "windows" {
                junction(&elsewhere, &linked);
            } else {
                symlink(&elsewhere, &linked).unwrap();
            }
            for directory in ["repository/hidden", "within/deep/repository"] {
                write(root, &format!("{directory}/saved.md"), b"private\n");
                let repository = root.join(directory);
                s.git(["init", "-q"]).from(&repository).succeeds();
            }
            for path in [
                "denied/.gitignore",
                "link/rules",
                "listed/a.md",
                "outer/beside/a.md",
                "outer/in/rules",
            ] {
                write(root, path, b"*.tmp\n");
            }
            for directory in ["link", "outer/in"] {
                symlink("rules", root.join(directory).join(".gitignore")).unwrap();
            }
            set_mode(s, &root.join("denied/.gitignore"), 0, MODES);
            hidden.to_vec()
        });
        let listed = [&both.few, &both.past].map(|bulk| bulk.root.join("listed"));
        let listed = listed.map(|directory| Unsearchable::made(s, directory));
        let bind = permissions_bind(s, &listed[1].directory);

        let mut spared: Vec<String> = hidden.iter().map(|path| format!("/{path}")).collect();
        spared[5] = "/outer/beside".to_owned();
        if !bind {
            // All that is known of it, and all there is to know, is that it holds `a.md`.
            spared[4] = "/listed".to_owned();
        }
        spared.insert(0, "/.gitdupe".to_owned());
        let spared: Vec<&str> = spared.iter().map(String::as_str).collect();
        let said = ["-n", "-nd", "-nx", "-ndx"]
            .map(|flags| spared_by(&both, "", &["dupe", "clean", flags], &spared));
        let [_, read, _, unread] = &said;
        for repository in ["repository/hidden", "within/deep/repository"] {
            assert!(named(read, repository), "{read:?}");
            assert!(named(unread, repository), "{unread:?}");
        }
        assert_eq!(
            named(read, "linked/repository"),
            word() == "windows",
            "{read:?}"
        );
        for (file, warned) in [
            ("link/.gitignore", true),
            ("outer/in/.gitignore", true),
            ("denied/.gitignore", bind),
            ("listed/.gitignore", bind),
        ] {
            // The questions git-dupe asks after the run warn of each too, in every form; the
            // `clean` itself only where it reads ignore rules, which it does not under `-x`.
            let warnings = |output: &Output| {
                let lines = output.lines("warning");
                let of_it = lines.iter().filter(|line| holds(line, file.as_bytes()));
                of_it.count()
            };
            let own = warnings(read) - warnings(unread);
            assert_eq!(own > 0, warned, "{file}: {read:?}, {unread:?}");
        }
        spared_by(&both, "", &["dupe", "clean", "-fdx"], &spared);
    });
}

/// The user's `-e` patterns stay before git-dupe's, which decide; and an alias's prefix, the
/// user's directory, and Git's global options are the run's in either form (G16, G19).
#[test]
fn the_users_words_reach_git_as_where_the_patterns_fit() {
    under_each_release(|s| {
        let both = FewAndPast::laid(s, hidden_in_every_way);
        for bulk in [&both.few, &both.past] {
            private_alias(s, &bulk.root, "tidy", "-c core.quotePath=false clean -d");
        }
        global_alias(s, "swept", "clean -d");
        for (directory, words, loose) in [
            ("", &["dupe", "clean", "-nd", "-e", "!*"][..], true),
            ("", &["dupe", "clean", "-nd", "-e", "!/notes"], true),
            ("", &["dupe", "clean", "-nd", "--exclude=!/bulk"], true),
            ("", &["dupe", "clean", "-nd", "-e", "*.md"], false),
            ("docs", &["dupe", "tidy", "-n"], false),
            ("notes/deep", &["dupe", "clean", "-nd"], false),
            ("", &["dupe", "swept", "-n"], true),
            (
                "",
                &["-c", "core.ignoreCase=true", "dupe", "clean", "-nd"],
                true,
            ),
        ] {
            let output = spared_by(&both, directory, words, &SPARED);
            assert_eq!(named(&output, "loose.md"), loose, "{words:?}: {output:?}");
            assert!(!named(&output, "notes"), "{words:?}: {output:?}");
        }
    });
}

/// `git dupe clean <words>` past the command line is refused with the count of the paths it
/// spares, and names the directory of `bulk/` to hide: no `clean` run is made, nothing is deleted, and the region is settled (G23).
fn refused(s: &Scenario, bulk: &Bulk, words: &[&str], spared: usize, case: &str) {
    let before = Tree::working(&bulk.root);
    let all: Vec<&str> = ["dupe", "clean"].iter().chain(words).copied().collect();
    let git = s.git(&all).from(&bulk.root);
    let (output, runs) = run_traced(git, &s.dir().join("trace"));
    assert_eq!(output.end, End::Code(128), "{case}, {words:?}: {output:?}");
    assert!(output.stdout.is_empty(), "{case}, {words:?}: {output:?}");
    names_a_way_out(&output, spared, bulk.deepest());
    assert_eq!(runs.of("clean"), 0, "{case}, {words:?}");
    let changed = changed_since(&before, &bulk.root);
    assert!(changed.is_empty(), "{case}, {words:?}: {changed:?}");
}

/// One pattern for the directory would keep the file, and nothing would name it.
#[test]
fn a_directory_that_holds_a_file_that_is_not_hidden_has_no_pattern_of_its_own() {
    under_each_release(|s| {
        let bulk = Bulk::past(s);
        let root = &bulk.root;
        // `whole` has one pattern: the refusal counts the paths, not the patterns that did
        // not fit.
        let whole = ["whole/a.md", "whole/b.md"];
        for path in whole {
            write(root, path, b"private\n");
        }
        bulk.hide(&whole);
        // `.gitdupe` too is hidden.
        let spared = bulk.files.len() + whole.len() + 1;
        let entry = format!("{}/entry", bulk.deepest());
        for (stray, forms) in [
            (entry.clone(), &["-n", "-nx", "-ndx", "-fdx"][..]),
            (format!("{entry}/stray.md"), &["-ndx"]),
        ] {
            write(root, &stray, b"not hidden\n");
            for form in forms {
                refused(s, &bulk, &[form], spared, "a stray file");
            }
            fs::remove_file(root.join(&stray)).unwrap();
        }
        assert_eq!(region_rules(root).len(), spared);
    });
}

/// Nor has one that holds a directory that is empty or no directory, nor one in which Git
/// has something to say of what is hidden.
#[test]
fn a_directory_that_holds_an_entry_git_would_name_has_no_pattern_of_its_own() {
    under_each_release(|s| {
        let bulk = Bulk::past(s);
        let root = &bulk.root;
        let spared = bulk.files.len() + 1;
        let entry = format!("{}/entry", bulk.deepest());
        let at = root.join(&entry);
        fs::create_dir(&at).unwrap();
        refused(s, &bulk, &["-fdx"], spared, "an empty directory");
        fs::remove_dir(&at).unwrap();

        // To a directory that holds hidden paths alone, and to one that holds nothing.
        write(root, "whole/a.md", b"private\n");
        fs::create_dir(root.join("empty")).unwrap();
        bulk.hide(&["whole/a.md"]);
        for target in ["whole", "empty"] {
            symlink(root.join(target), &at).unwrap();
            refused(s, &bulk, &["-fdx"], spared + 1, "a symbolic link");
            remove_link(&at).unwrap();
            if word() == "windows" {
                junction(&root.join(target), &at);
                refused(s, &bulk, &["-fdx"], spared + 1, "a junction");
                fs::remove_dir(&at).unwrap();
            }
        }

        // Hidden, and what Git says of them would be lost.
        let ignoring = format!("{entry}/.gitignore");
        write(root, &ignoring, b"*.tmp\n");
        bulk.hide(&["whole/a.md", &ignoring]);
        refused(s, &bulk, &["-n"], spared + 2, "a hidden .gitignore");
        fs::remove_dir_all(&at).unwrap();
        write(root, &format!("{entry}/saved.md"), b"private\n");
        s.git(["init", "-q"]).from(&at).succeeds();
        bulk.hide(&["whole/a.md", &entry]);
        refused(s, &bulk, &["-n"], spared + 2, "a hidden repository");
    });
}

/// A name spelled otherwise than its hidden path is another path to git-dupe, on a volume
/// that equates the two as on one that does not.
#[test]
fn a_directory_that_holds_another_spelling_of_a_hidden_path_has_no_pattern_of_its_own() {
    under_each_release(|s| {
        let bulk = Bulk::past(s);
        let spared = bulk.files.len() + 2;
        for (stands, hidden) in [("spelled", "Spelled"), ("below/a.md", "Below/a.md")] {
            let [stands, hidden] =
                [stands, hidden].map(|name| format!("{}/{name}", bulk.deepest()));
            write(&bulk.root, &stands, b"private\n");
            bulk.hide(&[&hidden]);
            refused(s, &bulk, &["-n"], spared, &hidden);
            fs::remove_file(bulk.root.join(&stands)).unwrap();
        }
        if !equates_spellings(s.dir()) {
            s.unavailable(
                "clean_past_the_command_line: one file by two names",
                "the volume tells them apart",
            );
        }
    });
}

/// Under `core.ignoreCase` one pattern for `notes` would spare `Notes`, which a volume that
/// tells the two apart can hold beside it.
#[test]
fn a_directory_beside_its_name_in_another_case_has_no_pattern_of_its_own() {
    under_each_release(|s| {
        if equates_spellings(s.dir()) {
            s.unavailable(
                "clean_past_the_command_line: two names alike but for case",
                "the volume equates them",
            );
            return;
        }
        let hidden = ["above/notes/a.md", "notes/a.md", "notes/b.md"];
        let loose = ["Above/notes/draft.md", "Notes/draft.md"];
        let both = FewAndPast::laid(s, |root| {
            for path in hidden.iter().chain(&loose) {
                write(root, path, b"notes\n");
            }
            hidden.to_vec()
        });
        let spared = [
            "/.gitdupe",
            "/above/notes/a.md",
            "/notes/a.md",
            "/notes/b.md",
        ];
        for flags in ["-ndx", "-fdx"] {
            let words = ["-c", "core.ignoreCase=true", "dupe", "clean", flags];
            let output = spared_by(&both, "", &words, &spared);
            for directory in ["Above", "Notes"] {
                assert!(named(&output, directory), "{output:?}");
            }
        }
    });
}

/// Under a pathspec Git names a directory it cannot open, which it does not where that lies
/// in a directory excluded whole; and under `-X` the patterns un-ignore each hidden path by
/// itself. Neither has a second form.
#[test]
fn a_pathspec_and_x_have_no_second_form() {
    under_each_release(|s| {
        let both = FewAndPast::laid(s, hidden_in_every_way);
        let spared = HIDDEN.len() + 1;
        for words in [
            &["-n", "notes/no/x"][..],
            &["-n", "."],
            &["-nd", "--", "docs"],
        ] {
            let all: Vec<&str> = ["dupe", "clean"].iter().chain(words).copied().collect();
            let fits = both.few.clean(s, "", &all);
            assert_eq!(
                fits.output.end,
                End::Code(0),
                "{words:?}: {:?}",
                fits.output
            );
            let count = both.past.files.len() + spared;
            refused(s, &both.past, words, count, "a pathspec");
        }
        // And the one ignored directory above a hidden path, `build`.
        let count = both.past.files.len() + spared + 1;
        for words in [["-nX"], ["-ndX"], ["-fdX"]] {
            refused(s, &both.past, &words, count, "-X");
        }
    });
}
