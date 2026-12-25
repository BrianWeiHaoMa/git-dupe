//! `add -p` near the end of one Git command line. Git's `add` starts a `git diff-files` there
//! with every path it was given, each written longer, so that a list can fit the line of the
//! one and not of the other: up to the first list git-dupe refuses, with the count and the
//! directory to hide, Git stages from every one (G23, G25), and that costs one more Git run
//! (G22).

use std::path::PathBuf;

use crate::harness::{
    End, Output, Scenario, command_line_limit, holds, long_named, names_a_way_out, offered,
    past_one_command_line, private_add, private_commit, privately_staged, run_traced,
    runs_as_offered, under_each_release, write,
};

/// How many files are a few.
const FEW: usize = 6;

/// How long a path that fills up the last bytes of a list is.
const FILLER: usize = 100;

/// An attached project with files past one command line in one directory, none of them hidden
/// or tracked yet, beside `docs/notes.md`, privately tracked and changed.
struct Laid<'s> {
    s: &'s Scenario,
    root: PathBuf,
    files: Vec<String>,
}

/// How long a list is: how many of the files are hidden, each by itself, and how many bytes the
/// paths beside them have, which lie in no directory.
type Size = (usize, usize);

fn laid(s: &Scenario) -> Laid<'_> {
    let root = s.dir().join("project");
    s.attached_project(&root);
    write(&root, "docs/notes.md", b"private\n");
    private_add(s, &root, "docs/notes.md");
    private_commit(s, &root);
    write(&root, "docs/notes.md", b"changed\n");
    // Git for Windows quotes a word that holds a `'`: a path is longest there with one.
    let files = long_named("it's", past_one_command_line());
    for path in &files {
        write(&root, path, b"private\n");
    }
    // The longest words Git's `add` gives the Git it starts.
    for (name, value) in [
        ("diff.algorithm", "histogram"),
        ("diff.context", "100000000"),
        ("diff.interHunkContext", "100000000"),
    ] {
        let set = ["dupe", "config", name, value];
        s.git(set).from(&root).succeeds();
    }
    Laid { s, root, files }
}

impl Laid<'_> {
    /// `.gitdupe` lists a list of this size and `beside`; how many paths that hides, with
    /// `.gitdupe` and `docs/notes.md`.
    fn hide(&self, (files, bytes): Size, beside: &[&str]) -> usize {
        let whole = (0..bytes / FILLER).map(|at| format!("{at:05}{}", "x".repeat(FILLER - 5)));
        let last = format!("x{}", "x".repeat(bytes % FILLER));
        let beside = beside.iter().map(|path| (*path).to_owned());
        let beside: Vec<String> = whole.chain([last]).chain(beside).collect();
        for path in &beside {
            if !self.root.join(path).exists() {
                write(&self.root, path, b"private\n");
            }
        }
        let listed = [&self.files[..files], &beside].concat();
        write(
            &self.root,
            ".gitdupe",
            (listed.join("\n") + "\n").as_bytes(),
        );
        listed.len() + 2
    }

    /// `git <words>`, an `add -p` of every hidden path given `y`, from `directory`: None where
    /// it staged the one change, and what it said where it refused a list of `count` paths. It
    /// ends no other way.
    fn patched(&self, directory: &str, words: &[&str], count: usize) -> Option<Output> {
        let git = self.s.git(words).from(&self.root.join(directory));
        let output = git.input(b"y\n").run();
        let staged = privately_staged(self.s, &self.root);
        self.s.private(&self.root).git(["reset", "-q"]).succeeds();
        let lines = ["fatal", "error", "hint"].map(|level| output.lines(level));
        let said = || lines.concat().join(&b'\n').escape_ascii().to_string();
        if output.end == End::Code(0) {
            assert_eq!(staged, b"M\0docs/notes.md\0", "{count} paths: {}", said());
            assert!(lines.concat().is_empty(), "{count} paths: {}", said());
            return None;
        }
        assert_eq!(output.end, End::Code(128), "{count} paths: {}", said());
        assert!(staged.is_empty() && output.stdout.is_empty(), "{output:?}");
        let refusal = format!("a list of {count} paths does not fit ");
        assert_eq!(lines[0].len(), 1, "{count} paths: {}", said());
        assert!(lines[0][0].starts_with(refusal.as_bytes()), "{}", said());
        Some(output)
    }

    /// The longest list before the first refused, `beside` in it, of an `add -p <operand>` from
    /// `directory`, to the byte.
    fn longest(&self, directory: &str, operand: &str, beside: &[&str]) -> Size {
        let fits = |size: Size| {
            let count = self.hide(size, beside);
            let words = ["dupe", "add", "-p", operand];
            self.patched(directory, &words, count).is_none()
        };
        // On every platform three in four of the files leave room.
        let past = self.files.len();
        let files = last_that(past * 3 / 4, past, |files| fits((files, 0)));
        // More than one file more takes.
        let past = self.files[0].len() + FILLER;
        (files, last_that(0, past, |bytes| fits((files, bytes))))
    }

    /// The refusal of a list of this size with `beside` in it, once another command has said
    /// what the change of the list released, and how many paths it names.
    fn refused(
        &self,
        directory: &str,
        words: &[&str],
        size: Size,
        beside: &[&str],
    ) -> (Output, usize) {
        let count = self.hide(size, beside);
        let settled = self.s.git(["dupe", "log", "-1"]).from(&self.root);
        settled.succeeds();
        let refused = self.patched(directory, words, count);
        (refused.expect("a list refused"), count)
    }

    /// Runs the `git dupe hide` a refusal offers.
    fn takes_the_way_out(&self, refused: &Output) {
        let hint = refused.lines("hint")[0];
        let command = offered(hint, b"run from the root, '", b"' hides it");
        runs_as_offered(self.s, &self.root, command);
        self.s.private(&self.root).git(["reset", "-q"]).succeeds();
    }

    /// The directory the files stand in.
    fn deepest(&self) -> &str {
        self.files[0].rsplit_once('/').unwrap().0
    }
}

/// The last number that `holds`, which `last` does, `past` does not, and none after the first
/// that does not.
fn last_that(mut last: usize, mut past: usize, mut holds: impl FnMut(usize) -> bool) -> usize {
    assert!(holds(last) && !holds(past), "neither end holds, or both");
    while past - last > 1 {
        let between = last + (past - last) / 2;
        if holds(between) {
            last = between;
        } else {
            past = between;
        }
    }
    last
}

/// Git stages from every list of an `add -p <operand>` from `directory` up to the first one
/// refused, which is refused no sooner than Git needs, and names the way out; the longest list
/// Git staged from.
fn up_to_the_first_refused(laid: &Laid, directory: &str, operand: &str) -> Size {
    let (files, bytes) = laid.longest(directory, operand, &[]);
    let words = ["dupe", "add", "-p", operand];
    let (refused, count) = laid.refused(directory, &words, (files, bytes + 1), &[]);
    names_a_way_out(&refused, count, laid.deepest());

    // `-e`, whose list goes on one command line alone, is refused a little further on: for
    // each path the 9 bytes `-p` adds to it and two quotes, and what else Git adds.
    let further = 11 * count + command_line_limit() / 200;
    laid.hide((files, bytes + further), &[]);
    let edit = laid.s.git(["dupe", "add", "-e", operand]);
    let edit = edit.from(&laid.root.join(directory));
    let edit = edit.variable("GIT_EDITOR", "true").run();
    assert_eq!(edit.end, End::Code(128), "refused far too soon: {edit:?}");

    laid.hide((files, bytes + 1), &[]);
    laid.takes_the_way_out(&refused);
    assert!(laid.patched(directory, &words, count).is_none());
    (files, bytes)
}

#[test]
fn git_stages_from_every_list_up_to_the_first_refused_which_names_the_way_out() {
    under_each_release(|s| {
        let laid = laid(s);
        let (files, bytes) = up_to_the_first_refused(&laid, "", ".");

        // What an alias or the options before `dupe` set is on the line of the one Git, and in
        // the environment of the other.
        let set = "-c color.ui=always -c core.quotePath=false -c user.name=\"it's\"";
        let alias = ["config", "alias.each", &format!("{set} add -p")];
        s.private(&laid.root).git(alias).succeeds();
        let before = ["-c", "color.ui=always", "-c", "user.name=it's", "dupe"];
        for less in [0, 50, 100, 150] {
            let count = laid.hide((files, bytes.saturating_sub(less)), &[]);
            laid.patched("", &["dupe", "each", "."], count);
            let words = before.iter().copied().chain(["add", "-p", "."]);
            laid.patched("", &words.collect::<Vec<_>>(), count);
        }
    });
}

/// Git hands the directory it was started in on, in the environment.
#[test]
fn from_a_directory_far_below_the_root_git_stages_up_to_the_first_refused_too() {
    under_each_release(|s| {
        let laid = laid(s);
        up_to_the_first_refused(&laid, laid.deepest(), ":/");
    });
}

/// The files stand beside one the project tracks, for which `hide` refuses their directory.
#[test]
fn a_directory_is_named_only_where_git_stages_once_it_is_hidden() {
    under_each_release(|s| {
        let laid = laid(s);
        let public = format!("{}/public.rs", laid.deepest());
        write(&laid.root, &public, b"public\n");
        s.git(["add", "--", &public]).from(&laid.root).succeeds();
        let two = ["a", "b"].map(|name| format!("notes/{}", name.repeat(FILLER)));
        for path in &two {
            write(&laid.root, path, b"private\n");
        }
        let two = [&two[0][..], &two[1]];
        let (files, bytes) = laid.longest("", ".", &["notes"]);

        let words = ["dupe", "add", "-p", "."];
        let (refused, _) = laid.refused("", &words, (files, bytes + 1), &two);
        assert!(refused.lines("hint").is_empty(), "{refused:?}");

        let (refused, count) = laid.refused("", &words, (files, bytes), &two);
        names_a_way_out(&refused, count, "notes");
        laid.takes_the_way_out(&refused);
        assert!(laid.patched("", &words, count - 1).is_none());
    });
}

#[test]
fn whether_git_can_pass_the_list_on_is_one_question_however_long_it_is() {
    under_each_release(|s| {
        let laid = laid(s);
        let runs = |words: &[&str]| {
            let git = s.git(["dupe", "add"].iter().chain(words)).from(&laid.root);
            let git = git.variable("GIT_EDITOR", "true").input(b"y\n");
            let (output, runs) = run_traced(git, &s.dir().join("trace"));
            assert_eq!(output.end, End::Code(0), "{words:?}: {output:?}");
            assert!(!holds(&output.stderr, b"version"), "{words:?}: {output:?}");
            s.private(&laid.root).git(["reset", "-q"]).succeeds();
            let own = runs.own();
            let own = own.commands().into_iter().map(<[u8]>::to_vec);
            own.collect::<Vec<_>>()
        };
        let asked = |runs: &[Vec<u8>]| runs.iter().filter(|run| *run == b"version").count();
        let mut made = Vec::new();
        for files in [FEW, laid.files.len() / 2] {
            laid.hide((files, 0), &[]);
            let edit = runs(&["-e", "."]);
            for words in [
                &["-p", "."][..],
                &["--patch", "docs/notes.md"],
                &["-pe", "."],
            ] {
                let patch = runs(words);
                assert_eq!(asked(&patch), asked(&edit) + 1, "{words:?}: {patch:?}");
                assert_eq!(patch.len(), edit.len() + 1, "{words:?}: {patch:?}");
            }
            assert_eq!(asked(&runs(&["."])), asked(&edit));
            // With no operand Git is given no list.
            assert_eq!(asked(&runs(&["-p"])), asked(&edit));
            made.push(runs(&["-p", "."]));
        }
        assert_eq!(made[0], made[1]);
    });
}
