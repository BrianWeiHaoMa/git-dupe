//! One run of Git's `add` over git-dupe's own pathspecs, and how the list reaches Git
//! (`Holds/G13, G14`, G23).
//!
//! What the code below cannot show:
//!
//! - The list goes on the command line. Only where that run did not start, its list not
//!   fitting, is the same list given on standard input, whole and in the same order: no
//!   size is computed, and a list that fits is given as it always was.
//! - That standard input is a file written whole before Git starts, never a pipe. Git
//!   takes the end of its input for the end of the list, so that a git-dupe killed while it
//!   fed a pipe would leave Git a list cut short: one with no exclusion yet stages what the
//!   project's Git tracks, one cut inside a path stages another path, and one with nothing
//!   whole yet is every file to `-A` and `-u` (G14, G21).
//! - Under `-p` and `-e` the list has no second way: Git asks the user there, and refuses
//!   the option beside them, so that a list that does not fit is G23's refusal.
//! - Under `-p` Git's `add` starts a `git diff-files` over the same list, each pathspec
//!   written longer (S4). Where that one does not start, Git exits 1 with lines that name no
//!   way out, so whether it would is asked before `add` is run.

use std::io;
use std::path::Path;

use super::outcome::{self, Outcome};
use crate::bytes;
use crate::guards::pathspec;
use crate::keeper;
use crate::runner::locate::Workspace;
use crate::runner::{End, Failure, Run, Word};

/// The options by which Git's `add` reads its pathspecs from standard input, each ended by
/// a NUL and none quoted.
const FROM_INPUT: [&str; 2] = ["--pathspec-from-file=-", "--pathspec-file-nul"];

/// Where Git's `add` asks the user under a run's options, and so takes no list on standard
/// input.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Asks {
    Nowhere,
    /// In their editor, `-e`.
    Editor,
    /// Change by change, `-p`, `-e` beside it or not.
    Patch,
}

/// The words Git's `add` gives the `git diff-files` it starts, before the pathspecs, each the
/// longest it can be (S4).
const PASSED_ON: [&str; 8] = [
    "diff-files",
    "--unified=2147483647",
    "--inter-hunk-context=2147483647",
    "--diff-algorithm=histogram",
    "--no-color",
    "--ignore-submodules=dirty",
    "-p",
    "--",
];

/// Room in the environment for what else Git's `add` adds to it: Git's own directory, before
/// `PATH`, in `GIT_EXEC_PATH`, and in the name of the program started, and the settings of
/// its command line, written out in `GIT_CONFIG_PARAMETERS`. Windows counts none of it.
const ROOM: usize = 2048;

/// The root-relative paths of one run: those it stages, never none, because Git takes a list
/// without them for every file, and those it leaves out.
pub struct List<'p> {
    pub paths: &'p [Vec<u8>],
    pub excluded: &'p [Vec<u8>],
}

/// Why a run was not made.
pub enum NotAdded {
    /// Its list does not fit on the command line, and Git takes it no other way.
    TooLong,
    /// The command ends with this, its line written.
    Ended(Outcome),
}

impl From<Failure> for NotAdded {
    fn from(failure: Failure) -> NotAdded {
        match failure {
            Failure::TooLong => NotAdded::TooLong,
            failure => NotAdded::Ended(outcome::not_started(failure)),
        }
    }
}

impl List<'_> {
    pub fn count(&self) -> usize {
        self.paths.len() + self.excluded.len()
    }

    /// Each path's pathspec beside the path, in the order Git is given them.
    fn pathspecs(&self) -> impl Iterator<Item = (Vec<u8>, &[u8])> {
        let staged = self.paths.iter();
        let staged = staged.map(|path| (pathspec::top_literal(path), &path[..]));
        let excluded = self.excluded.iter();
        staged.chain(excluded.map(|path| (pathspec::top_literal_exclude(path), &path[..])))
    }
}

/// `git add` with `options` over `list`, from the user's directory, its output and errors
/// inherited, and its standard input too but where the list takes it, which it never does
/// where Git `asks` the user.
pub fn run(
    workspace: &Workspace,
    options: &[Vec<u8>],
    list: &List,
    asks: Asks,
) -> Result<End, NotAdded> {
    let private = workspace.private_directory();
    let add = |words| add(&private, workspace, words);
    if asks == Asks::Patch {
        passed_on(&private, workspace, list).would_start()?;
    }
    let ended = match add(on_the_command_line(options, list)).start() {
        Err(Failure::TooLong) if asks == Asks::Nowhere => {
            let input = keeper::unnamed_file(&private, &on_standard_input(list))
                .map_err(|cause| NotAdded::Ended(not_written(workspace, list, &cause)))?;
            add(from_standard_input(options)).reading(input).start()
        }
        ended => ended,
    };
    Ok(ended?.end)
}

/// Whether the run that carries `list` would fit on one command line, and the one Git's `add`
/// makes of it where it does.
pub fn fits(workspace: &Workspace, options: &[Vec<u8>], list: &List, asks: Asks) -> bool {
    let private = workspace.private_directory();
    add(&private, workspace, on_the_command_line(options, list)).fits()
        && (asks != Asks::Patch || passed_on(&private, workspace, list).fits())
}

/// A run no shorter than the `git diff-files` that Git's `add` starts over `list`, to be asked
/// whether it would start and never made. The user's options are not among its words, nor
/// among Git's.
fn passed_on<'r>(private: &'r Path, workspace: &'r Workspace, list: &List) -> Run<'r> {
    let index = private.join("index");
    let index = [bytes::of(index.as_os_str()), &[b'x'; ROOM]].concat();
    Run::private(private, workspace.root(), as_passed_on(list))
        .own_paths()
        .variable("GIT_INDEX_FILE", index)
        .variable("GIT_PREFIX", workspace.prefix())
}

/// Its words: a command word, then as many bytes as Git's, quoted where Git quotes them.
fn as_passed_on(list: &List) -> Vec<Word> {
    let pathspecs = list.pathspecs().map(|(mut pathspec, path)| {
        // Git writes these 9 bytes into the magic; where they stand says nothing here.
        pathspec.extend(b",prefix:0");
        // On Windows Git quotes a word that holds one of these, as Rust does one that holds a
        // space (`quote_arg_msvc`, `compat/mingw.c`).
        for byte in &mut pathspec {
            if matches!(byte, b'\'' | b'{' | b'*' | b'?' | b'\r') {
                *byte = b' ';
            }
        }
        Word::naming(pathspec, path)
    });
    ["add"]
        .into_iter()
        .chain(PASSED_ON)
        .map(Word::from)
        .chain(pathspecs)
        .collect()
}

fn add<'r>(private: &'r Path, workspace: &'r Workspace, words: Vec<Word>) -> Run<'r> {
    Run::private(private, workspace.root(), words)
        .own_paths()
        .users_command()
}

/// The words of the run that carries its list: `options`, `--`, the pathspecs.
fn on_the_command_line(options: &[Vec<u8>], list: &List) -> Vec<Word> {
    let pathspecs = list
        .pathspecs()
        .map(|(pathspec, path)| Word::naming(pathspec, path));
    add_with(options)
        .chain(["--".into()])
        .chain(pathspecs)
        .collect()
}

/// The words of the run that reads its list.
fn from_standard_input(options: &[Vec<u8>]) -> Vec<Word> {
    add_with(options)
        .chain(FROM_INPUT.map(Word::from))
        .collect()
}

fn add_with(options: &[Vec<u8>]) -> impl Iterator<Item = Word> {
    ["add".into()]
        .into_iter()
        .chain(options.iter().map(Word::from))
}

/// The bytes of the list that run reads.
fn on_standard_input(list: &List) -> Vec<u8> {
    let mut input = Vec::new();
    for (pathspec, _) in list.pathspecs() {
        input.extend(pathspec);
        input.push(0);
    }
    input
}

/// A list no file could be made for: a refusal, and its run is not made.
fn not_written(workspace: &Workspace, list: &List, cause: &io::Error) -> Outcome {
    let line = [
        format!("cannot write a list of {} paths for Git in ", list.count()).as_bytes(),
        bytes::of(workspace.private_directory().as_os_str()),
        format!(": {cause}").as_bytes(),
    ]
    .concat();
    outcome::refuse(&line)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths(paths: &[&[u8]]) -> Vec<Vec<u8>> {
        paths.iter().map(|path| path.to_vec()).collect()
    }

    #[test]
    fn both_forms_carry_every_pathspec_in_one_order_after_the_options() {
        let staged = paths(&[b"\"quoted\"", b"a b\\c", b"notes", b"\xff"]);
        let excluded = paths(&[b"notes/shared.md"]);
        let list = List {
            paths: &staged,
            excluded: &excluded,
        };
        let options = paths(&[b"-v", b"--chmod", b"+x"]);

        let pathspecs: [&[u8]; 5] = [
            b":(top,literal)\"quoted\"",
            b":(top,literal)a b\\c",
            b":(top,literal)notes",
            b":(top,literal)\xff",
            b":(top,literal,exclude)notes/shared.md",
        ];
        let named = staged.iter().chain(&excluded);
        let carried = pathspecs.iter().zip(named);
        let mut words: Vec<Word> = ["add", "-v", "--chmod", "+x", "--"].map(Word::from).into();
        words.extend(carried.map(|(pathspec, path)| Word::naming(*pathspec, path)));
        assert_eq!(on_the_command_line(&options, &list), words);

        let reading = [
            "add",
            "-v",
            "--chmod",
            "+x",
            "--pathspec-from-file=-",
            "--pathspec-file-nul",
        ];
        assert_eq!(from_standard_input(&options), reading.map(Word::from));
        let mut input = pathspecs.join(&b'\0');
        input.push(0);
        assert_eq!(on_standard_input(&list), input);
        assert_eq!(list.count(), 5);
    }

    #[test]
    fn what_git_passes_on_is_asked_about_at_its_length_and_quoted_where_git_quotes_it() {
        let staged = paths(&[b"notes", b"it's", b"{a}/*?\r.md", b"a b\xff"]);
        let excluded = paths(&[b"notes/shared.md"]);
        let list = List {
            paths: &staged,
            excluded: &excluded,
        };
        let words = as_passed_on(&list);
        let (before, pathspecs) = words.split_at(1 + PASSED_ON.len());
        assert_eq!(before[1..], PASSED_ON.map(Word::from));
        let expected: [&[u8]; 5] = [
            b":(top,literal)notes,prefix:0",
            b":(top,literal)it s,prefix:0",
            b":(top,literal) a}/   .md,prefix:0",
            b":(top,literal)a b\xff,prefix:0",
            b":(top,literal,exclude)notes/shared.md,prefix:0",
        ];
        let named = staged.iter().chain(&excluded);
        let expected = expected.iter().zip(named);
        let expected = expected.map(|(word, path)| Word::naming(*word, path));
        assert_eq!(pathspecs, expected.collect::<Vec<_>>());
    }
}
