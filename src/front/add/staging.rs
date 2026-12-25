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
/// where Git `asks_the_user`.
pub fn run(
    workspace: &Workspace,
    options: &[Vec<u8>],
    list: &List,
    asks_the_user: bool,
) -> Result<End, NotAdded> {
    let private = workspace.private_directory();
    let add = |words| add(&private, workspace, words);
    let ended = match add(on_the_command_line(options, list)).start() {
        Err(Failure::TooLong) if !asks_the_user => {
            let input = keeper::unnamed_file(&private, &on_standard_input(list))
                .map_err(|cause| NotAdded::Ended(not_written(workspace, list, &cause)))?;
            add(from_standard_input(options)).reading(input).start()
        }
        ended => ended,
    };
    match ended {
        Ok(finished) => Ok(finished.end),
        Err(Failure::TooLong) => Err(NotAdded::TooLong),
        Err(failure) => Err(NotAdded::Ended(outcome::not_started(failure))),
    }
}

/// Whether the run that carries `list` would fit on one command line.
pub fn fits(workspace: &Workspace, options: &[Vec<u8>], list: &List) -> bool {
    let private = workspace.private_directory();
    add(&private, workspace, on_the_command_line(options, list)).fits()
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
}
