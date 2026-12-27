//! Runner: locating the workspace and running Git.
//!
//! `Run::start` below is the one place in the executable that starts a process, and
//! `git`, found on `PATH` as the caller's, is the only program it starts. A run is
//! described before it starts: the repository it is made against, its directory, its
//! words as bytes, whether its command word is the user's, which streams it captures, the
//! bytes it is fed or the file it reads, whether its paths are git-dupe's own, and whether
//! it reads the index the user's own command reads. Its environment is built by
//! `environment` alone, never by a caller (G10), but for what two runs set over it for
//! themselves, by `variable`: `GIT_GRAFT_FILE` on the `rev-list` that `detach` decides by
//! (`Composition/Runner`, `Holds/G3`), and what Git's `add -p` adds for the Git it starts,
//! on the `git version` asked before that `add` (`Holds/G13, G14`).
//!
//! A run whose command word is the user's carries `-c help.autocorrect=0` before that
//! word, written by `arguments` and nowhere else, so that a word Git does not know is
//! never run as another command, whatever the configuration or a `-c` before `dupe`
//! sets (G19, S10). Nothing about its environment is decided from that word.
//!
//! A command an alias chain reached carries the chain's **prefix**, the global options
//! its expansions began with, before the command word of every run (`Holds/G19`). The
//! front hands it over once, by `carry_prefix`, when it dispatches the command, and every
//! run started after that carries it, the keeper's and settle's included: no run site
//! names it, so none can leave it out, and a command no chain reached has none. A lookup
//! of the chain itself carries the prefix gathered so far, by `prefixed`. The prefix
//! stands apart from a run's words, because `environment` reads a run's first word.
//!
//! A run's words are bytes until the run starts (`Word`): `start` turns each into a name
//! through `bytes::name` before it builds the `Command`, so that this is the one way a word
//! reaches a command line, and the first that is no name is the run's distinct outcome,
//! `Failure::NotAName`, for which nothing is spawned (`Holds/G30`).
//!
//! What a run answers is read in one of Git's machine forms (R5). `records` is the home
//! of a reader of such a form, below every part that asks; a form that one caller alone
//! reads, with checks of its own, may stay with that caller.
//!
//! `locate` is, for every part, the one spelling of a private Git directory's path
//! (`private_directory`, F2) and the one reading of what stands at a root-relative path
//! by `lstat`: `present`, `directory_at`, and `nested_repository_at`, a directory holding
//! a `.git` entry. A site that asks `lstat` another question — the kind of what stands, a
//! link, a file, `NotFound` alone — reads it itself.

pub mod environment;
pub mod locate;
pub mod records;

use std::ffi::{OsStr, OsString};
use std::fs::File;
use std::io::{self, Write};
use std::path::Path;
use std::process::{Command, ExitStatus, Stdio};
use std::sync::OnceLock;
use std::thread;

use crate::bytes;

pub use environment::Against;

/// Silences `advice.sparseIndexExpanded` on `clean` and index queries (G16, G19, S5).
pub const NO_SPARSE_ADVICE: [&str; 2] = ["-c", "advice.sparseIndexExpanded=false"];

/// How a Git child ended.
#[derive(Debug, PartialEq, Eq)]
pub enum End {
    Code(u8),
    Signal(i32),
}

/// A run that started and ended, with what was captured of it. A stream that was not
/// captured is empty here.
pub struct Finished {
    pub end: End,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
}

/// A run that did not start, or whose fed input could not be written whole to a child
/// that then ended other than by a signal.
#[derive(Debug)]
pub enum Failure {
    /// The argument list did not fit, and nothing ran. Distinct, because a list of paths
    /// is never shortened to make it fit.
    TooLong,
    /// A word that is no name here, on a platform where a name is valid UTF-8, and nothing
    /// ran: what a line names for that word (G30).
    NotAName(Vec<u8>),
    Other(io::Error),
}

/// One word of a run, as bytes until the run starts: Git's options and the paths git-dupe
/// or the user gives it alike.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Word {
    bytes: Vec<u8>,
    /// The root-relative path a pathspec or a pattern was built for, which a refusal names
    /// instead of the word (G30).
    names: Option<Vec<u8>>,
}

impl Word {
    /// A pathspec or a pattern, `bytes`, built for the root-relative `path`.
    pub fn naming(bytes: impl Into<Vec<u8>>, path: &[u8]) -> Word {
        Word {
            bytes: bytes.into(),
            names: Some(path.to_vec()),
        }
    }

    /// The word as a name, or the outcome of a word that is none.
    fn name(&self) -> Result<&OsStr, Failure> {
        bytes::name(&self.bytes).ok_or_else(|| {
            Failure::NotAName(self.names.clone().unwrap_or_else(|| self.bytes.clone()))
        })
    }
}

impl From<Vec<u8>> for Word {
    fn from(bytes: Vec<u8>) -> Word {
        Word { bytes, names: None }
    }
}

impl From<&Vec<u8>> for Word {
    fn from(bytes: &Vec<u8>) -> Word {
        bytes.clone().into()
    }
}

impl From<&[u8]> for Word {
    fn from(bytes: &[u8]) -> Word {
        bytes.to_vec().into()
    }
}

impl From<&&[u8]> for Word {
    fn from(bytes: &&[u8]) -> Word {
        bytes.to_vec().into()
    }
}

impl From<&str> for Word {
    fn from(word: &str) -> Word {
        word.as_bytes().into()
    }
}

impl From<&&str> for Word {
    fn from(word: &&str) -> Word {
        word.as_bytes().into()
    }
}

impl From<String> for Word {
    fn from(word: String) -> Word {
        word.into_bytes().into()
    }
}

impl From<&OsStr> for Word {
    fn from(word: &OsStr) -> Word {
        bytes::of(word).into()
    }
}

impl From<OsString> for Word {
    fn from(word: OsString) -> Word {
        word.as_os_str().into()
    }
}

/// The prefix of the command an alias chain was dispatched as, once it is.
static CARRIED: OnceLock<Vec<Word>> = OnceLock::new();

/// Makes `prefix` the prefix of every run started from now on: the global options an
/// alias chain set before the command it was dispatched as (`Holds/G19`). A command is
/// dispatched once, so a second prefix is a fault of the caller.
pub fn carry_prefix<W: Into<Word>>(prefix: impl IntoIterator<Item = W>) {
    let prefix = prefix.into_iter().map(Into::into).collect();
    assert!(
        CARRIED.set(prefix).is_ok(),
        "a command is dispatched once, with one prefix"
    );
}

/// What a run reads on standard input in place of the user's.
enum Input {
    Fed(Vec<u8>),
    File(File),
}

/// One run of `git`, not yet started.
pub struct Run<'r> {
    against: Against<'r>,
    prefix: Vec<Word>,
    words: Vec<Word>,
    directory: Option<&'r Path>,
    capture_output: bool,
    capture_errors: bool,
    input: Option<Input>,
    own_paths: bool,
    users_command: bool,
    users_index: bool,
    variables: Vec<(Word, Word)>,
}

impl<'r> Run<'r> {
    /// A public run once `workspace` is located, from the user's directory, with every
    /// stream inherited: relative `GIT_DIR`/`GIT_WORK_TREE` take the located paths.
    pub fn public<W: Into<Word>>(
        workspace: &'r locate::Workspace,
        words: impl IntoIterator<Item = W>,
    ) -> Run<'r> {
        Run::against(
            Against::PublicLocated {
                git_directory: workspace.git_directory(),
                root: workspace.root(),
            },
            words,
        )
    }

    /// A public run before locating (or outside any repository), from the user's directory.
    pub fn public_unlocated<W: Into<Word>>(words: impl IntoIterator<Item = W>) -> Run<'r> {
        Run::against(Against::Public, words)
    }

    /// A run against the private repository at `git_directory`, whose working tree is
    /// `root`, both absolute, from the user's directory, with every stream inherited.
    pub fn private<W: Into<Word>>(
        git_directory: &'r Path,
        root: &'r Path,
        words: impl IntoIterator<Item = W>,
    ) -> Run<'r> {
        Run::against(
            Against::Private {
                git_directory,
                root,
            },
            words,
        )
    }

    /// A run against the repository `against` names, from the user's directory, with
    /// every stream inherited.
    pub fn against<W: Into<Word>>(
        against: Against<'r>,
        words: impl IntoIterator<Item = W>,
    ) -> Self {
        Run {
            against,
            prefix: Vec::new(),
            words: words.into_iter().map(Into::into).collect(),
            directory: None,
            capture_output: false,
            capture_errors: false,
            input: None,
            own_paths: false,
            users_command: false,
            users_index: false,
            variables: Vec::new(),
        }
    }

    /// Global options before the words, after any carried prefix: for a lookup of an
    /// alias chain, the options its expansions have set so far (`Holds/G19`); for the
    /// status `detach` reads, `--no-optional-locks`, and for its `rev-list`,
    /// `--no-replace-objects` and the `-c` that turns Git's advice on grafts off
    /// (`Holds/G3`).
    pub fn prefixed<W: Into<Word>>(mut self, prefix: impl IntoIterator<Item = W>) -> Self {
        self.prefix = prefix.into_iter().map(Into::into).collect();
        self
    }

    /// Runs from `directory`, the root, instead of the user's directory.
    pub fn from(mut self, directory: &'r Path) -> Self {
        self.directory = Some(directory);
        self
    }

    /// Standard output to the caller, as bytes: for a run whose answer is read.
    pub fn capture_output(mut self) -> Self {
        self.capture_output = true;
        self
    }

    /// Standard error to the caller, as bytes: for a run whose failure is an answer
    /// rather than an error.
    pub fn capture_errors(mut self) -> Self {
        self.capture_errors = true;
        self
    }

    /// Bytes for standard input, written while the output is read, so that a list larger
    /// than a pipe's buffer cannot stall the run. Without them standard input is
    /// inherited. Where git-dupe is killed alone, Git takes what was written so far for the
    /// whole, so that a run to which a shorter list may mean more reads a file instead
    /// (`reading`).
    pub fn feed(mut self, input: Vec<u8>) -> Self {
        self.input = Some(Input::Fed(input));
        self
    }

    /// `file` for standard input, from where it stands: an input that is whole before Git
    /// starts, however git-dupe ends.
    pub fn reading(mut self, file: File) -> Self {
        self.input = Some(Input::File(file));
        self
    }

    /// The run's pathspecs or paths are git-dupe's own, so the pathspec variables of a
    /// global option before `dupe` do not apply to them.
    pub fn own_paths(mut self) -> Self {
        self.own_paths = true;
        self
    }

    /// The run's first word is a command the user typed: a word passed through, `stash`,
    /// `push`, `pull`, `fetch`, `remote`, the first word of `git dupe git`, or the `status`,
    /// `add`, or `clean` git-dupe runs for the user's word. It gets `-c help.autocorrect=0`
    /// before its words, and no environment rule reads its first word: the user's own
    /// `config` keeps `GIT_CONFIG`, as plain `git config` does.
    pub fn users_command(mut self) -> Self {
        self.users_command = true;
        self
    }

    /// The run, a public query of git-dupe's own, reads the index the user's own command
    /// reads: the one a received `GIT_INDEX_FILE` names, as a hook's does (S9), kept
    /// verbatim because Git resolves a relative value against the worktree root after
    /// repository setup, else the public index. For `clean`'s listing and its indexed
    /// `check-ignore` ancestor query, so that all of them decide by one index
    /// (`Holds/G16`). A private run never reads it (G10).
    pub fn in_the_users_index(mut self) -> Self {
        self.users_index = true;
        self
    }

    /// `name` set to `value` for this run alone, over what the environment rules give it,
    /// a value received under that name included.
    pub fn variable(mut self, name: impl Into<Word>, value: impl Into<Word>) -> Self {
        self.variables.push((name.into(), value.into()));
        self
    }

    /// The `Command` of this run: every word and variable turned into a name, the first
    /// that is none ending it here, before anything is spawned (`Holds/G30`), and the
    /// environment's changes made on the one this process inherits, so that a name is
    /// folded where the platform folds it: a received `Git_Dir` is `GIT_DIR` on Windows
    /// and another variable on Linux and macOS (`Holds/G10`).
    fn command(&self) -> Result<Command, Failure> {
        let own_command = if self.users_command {
            None
        } else {
            self.words.first().map(|word| &word.bytes[..])
        };
        let words = self.assembled_words();
        let words = words
            .iter()
            .map(Word::name)
            .collect::<Result<Vec<&OsStr>, Failure>>()?;
        let variables = self
            .variables
            .iter()
            .map(|(name, value)| Ok((name.name()?, value.name()?)))
            .collect::<Result<Vec<(&OsStr, &OsStr)>, Failure>>()?;
        let changes = environment::of(
            &self.against,
            own_command,
            self.own_paths,
            self.users_index,
            |name| std::env::var_os(name),
            std::env::current_dir,
        )
        .map_err(Failure::Other)?;
        let piped = |captured: bool| {
            if captured {
                Stdio::piped()
            } else {
                Stdio::inherit()
            }
        };
        let mut command = Command::new("git");
        command.args(words);
        for name in changes.removed {
            command.env_remove(name);
        }
        command
            .envs(changes.set)
            .envs(variables)
            .stdin(piped(matches!(self.input, Some(Input::Fed(_)))))
            .stdout(piped(self.capture_output))
            .stderr(piped(self.capture_errors));
        if let Some(directory) = self.directory {
            command.current_dir(directory);
        }
        Ok(command)
    }

    /// Words passed to `git`: carried prefix, run prefix, optional `help.autocorrect=0`, words.
    pub(crate) fn assembled_words(&self) -> Vec<Word> {
        let carried = CARRIED.get().map_or(&[][..], Vec::as_slice);
        arguments(
            [carried, &self.prefix].concat(),
            self.users_command,
            self.words.clone(),
        )
    }

    /// Whether it would start, no size being computed: whether `git version` starts with
    /// everything after the run's command word, in the environment the run would have. It reads
    /// no repository, and of those words it reads its own options alone: whether it refuses one
    /// says nothing here, and its line is not shown.
    pub fn would_start(mut self) -> Result<(), Failure> {
        self.words[0] = "version".into();
        self.capture_output().capture_errors().start().map(|_| ())
    }

    /// Whether its words fit on one command line, as `would_start` finds.
    pub fn fits(self) -> bool {
        self.would_start().is_ok()
    }

    /// Runs it to its end.
    pub fn start(self) -> Result<Finished, Failure> {
        let mut command = self.command()?;
        let fed = match self.input {
            Some(Input::Fed(bytes)) => Some(bytes),
            Some(Input::File(file)) => {
                command.stdin(file);
                None
            }
            None => None,
        };
        let mut child = command.spawn().map_err(spawn_failure)?;
        let feeder = match (fed, child.stdin.take()) {
            (Some(bytes), Some(mut stdin)) => Some(thread::spawn(move || stdin.write_all(&bytes))),
            _ => None,
        };
        let output = child.wait_with_output().map_err(Failure::Other)?;
        let end = end(output.status)?;
        if let Some(feeder) = feeder {
            let fed = feeder
                .join()
                .map_err(|_| Failure::Other(io::Error::other("feeding git's input failed")))?;
            // An answer to part of the input is no answer: the run failed. A child killed
            // by a signal ended by it, whatever it had read, and the command ends as it
            // did (`Composition/Front`, "Lines").
            if !matches!(end, End::Signal(_)) {
                fed.map_err(Failure::Other)?;
            }
        }
        Ok(Finished {
            end,
            stdout: output.stdout,
            stderr: output.stderr,
        })
    }
}

/// What a spawn's failure is: too long where the command line did not fit, which on
/// Windows is raw error 206, `ERROR_FILENAME_EXCED_RANGE`, that the standard library reports
/// as a bad file name (G23, S20); on Linux and macOS that number is no outcome of a spawn.
fn spawn_failure(cause: io::Error) -> Failure {
    if cause.kind() == io::ErrorKind::ArgumentListTooLong || cause.raw_os_error() == Some(206) {
        Failure::TooLong
    } else {
        Failure::Other(cause)
    }
}

/// The arguments of a run: the prefix, then, when the command word is the user's,
/// `-c help.autocorrect=0`, then the words. A `-c` on the command line outranks the
/// configuration and every earlier `-c`, a `-c` before `dupe` and one of the prefix
/// included (S10). This is the one place `help.autocorrect` is written.
fn arguments(prefix: Vec<Word>, users_command: bool, words: Vec<Word>) -> Vec<Word> {
    let autocorrect = ["-c", "help.autocorrect=0"].map(Word::from);
    let autocorrect = if users_command { &autocorrect[..] } else { &[] };
    prefix
        .into_iter()
        .chain(autocorrect.iter().cloned())
        .chain(words)
        .collect()
}

/// How a child ended: its signal where it has one, else the low byte of its code, as Git
/// itself reads a child's status on Windows, where a code runs past 255 (F9, S21).
fn end(status: ExitStatus) -> Result<End, Failure> {
    if let Some(signal) = signal(&status) {
        return Ok(End::Signal(signal));
    }
    status
        .code()
        .map(low_byte)
        .map(End::Code)
        .ok_or_else(|| Failure::Other(io::Error::other(format!("git ended as {status}"))))
}

fn low_byte(code: i32) -> u8 {
    (code & 0xff) as u8
}

/// R11's second site, on Linux and macOS: a signalled child's signal.
#[cfg(unix)]
fn signal(status: &ExitStatus) -> Option<i32> {
    std::os::unix::process::ExitStatusExt::signal(status)
}

/// R11's second site, on Windows, which has no signals: `End::Signal` is never reached.
#[cfg(windows)]
fn signal(_: &ExitStatus) -> Option<i32> {
    None
}

#[cfg(test)]
mod tests;
