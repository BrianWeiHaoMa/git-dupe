//! `hide`'s and `unhide`'s words, their handlers, and the lines they print.
//!
//! The words are read before anything else (`Composition/Front` step 2): a help request
//! anywhere before `--` is answered without locating. Every other fault is a usage error
//! reported after the locate run and the unattached refusal, and before anything else
//! runs: the faults of the words themselves, found here, then an operand that resolves
//! to the root or outside it, which only the prefix reveals. A line names a path as its
//! cleaned root-relative bytes, never a word as typed.

use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::io;
use std::path::Path;

use super::help;
use super::lines::{self, Level};
use super::outcome::{self, Outcome};
use crate::bytes;
use crate::guards::hide::{self as decision, Refusal};
use crate::guards::operand::{self, Cleaned, NotLiteral};
use crate::guards::pathspec;
use crate::keeper::{self, Edited, GITDUPE, Hidden, NotEdited};
use crate::runner::locate::Workspace;

mod target;

use target::{offered_target, usable_dir};

/// What `hide`'s or `unhide`'s words ask for.
#[derive(Debug, PartialEq, Eq)]
pub enum Asked<'w> {
    /// `-h` or `--help` before `--`.
    Help,
    /// The operands, in order, each a literal path as typed.
    Paths(Vec<&'w [u8]>),
    Misused(Fault<'w>),
}

/// Why `hide`'s or `unhide`'s words are a usage error, with the word it is about. A word
/// holding a newline is never named, because no one line can hold it.
#[derive(Debug, PartialEq, Eq)]
pub enum Fault<'w> {
    Option(&'w [u8]),
    NoPath,
    Empty,
    Pattern(&'w [u8]),
    Magic(&'w [u8]),
    Newline,
    Root(&'w [u8]),
    Outside(&'w [u8]),
}

impl Fault<'_> {
    /// The text of the `error:` line: the word as typed, then the fault.
    pub fn text(&self) -> Vec<u8> {
        let (word, fault): (Option<&[u8]>, &[u8]) = match self {
            Fault::Option(word) => (
                Some(word),
                b"is an option, and hide and unhide take none; a path beginning with '-' \
                  goes after '--'",
            ),
            Fault::NoPath => (None, b"hide and unhide need at least one path"),
            Fault::Empty => (
                Some(b""),
                b"is an empty path, and hide and unhide take non-empty literal paths",
            ),
            Fault::Pattern(word) => (
                Some(word),
                b"holds '*', '?', or '[', and hide and unhide take literal paths",
            ),
            Fault::Magic(word) => (
                Some(word),
                b"begins with ':', and hide and unhide take literal paths",
            ),
            Fault::Newline => (
                None,
                b".gitdupe holds one path per line: a path cannot hold a newline",
            ),
            Fault::Root(word) => (
                Some(word),
                b"names the root of the working tree, which cannot be hidden or unhidden",
            ),
            Fault::Outside(word) => (
                Some(word),
                b"lies outside the working tree, and cannot be hidden or unhidden",
            ),
        };
        match word {
            Some(word) => [b"'", word, b"' ", fault].concat(),
            None => fault.to_vec(),
        }
    }
}

/// Reads `hide PATH...` or `unhide PATH...`: no option, at least one path, each literal.
/// `--` ends the options, and every word after it is a path.
pub fn read(words: &[Vec<u8>]) -> Asked<'_> {
    if help::requested(words) {
        return Asked::Help;
    }
    let end_of_options = words
        .iter()
        .position(|word| word.as_slice() == b"--")
        .unwrap_or(words.len());
    let mut paths = Vec::new();
    for (index, word) in words.iter().enumerate() {
        let bytes = word.as_slice();
        if index == end_of_options {
            continue;
        }
        if bytes.contains(&b'\n') {
            return Asked::Misused(Fault::Newline);
        }
        if index < end_of_options && bytes.starts_with(b"-") {
            return Asked::Misused(Fault::Option(word));
        }
        match operand::literal(bytes) {
            Err(NotLiteral::Empty) => return Asked::Misused(Fault::Empty),
            Err(NotLiteral::Pattern) => return Asked::Misused(Fault::Pattern(word)),
            Err(NotLiteral::Magic) => return Asked::Misused(Fault::Magic(word)),
            Ok(()) => paths.push(word.as_slice()),
        }
    }
    if paths.is_empty() {
        return Asked::Misused(Fault::NoPath);
    }
    Asked::Paths(paths)
}

/// The root-relative paths the operands name, from the user's directory, or the fault of
/// the first that names the root or a path outside it.
pub fn resolve<'w>(workspace: &Workspace, words: &[&'w [u8]]) -> Result<Vec<Vec<u8>>, Fault<'w>> {
    words
        .iter()
        .map(
            |word| match operand::resolve(word, workspace.prefix(), workspace.root()) {
                Cleaned::Inside(path) => Ok(path),
                Cleaned::Root => Err(Fault::Root(word)),
                Cleaned::Outside(_) => Err(Fault::Outside(word)),
            },
        )
        .collect()
}

/// The `hide` handler: the hidden paths and one public listing under the paths and
/// `.gitdupe`, then the hide.
pub fn hide(workspace: &Workspace, paths: &[Vec<u8>]) -> Outcome {
    let hidden = match keeper::hidden(workspace) {
        Ok(hidden) => hidden,
        Err(failed) => return outcome::failed(failed),
    };
    if let Some(ended) = super::nested::check(workspace, paths) {
        return ended;
    }
    let query: Vec<Vec<u8>> = paths.iter().cloned().chain([GITDUPE.to_vec()]).collect();
    let publicly_tracked = match keeper::publicly_tracked(workspace, &query) {
        Ok(tracked) => tracked,
        Err(failed) => return outcome::failed(failed),
    };
    match hide_paths(workspace, paths, hidden, &publicly_tracked, Hiding::Hide) {
        Ok(()) => Outcome::Answered,
        Err(ended) => ended,
    }
}

/// The command that hides, which decides what is written and what the lines say.
#[derive(Clone, Copy)]
pub enum Hiding {
    /// `hide`, whose hint also names `git dupe add` as what versions the path.
    Hide,
    /// `add`, which itself versions what it hides: its hint names `git dupe unhide` alone.
    Add,
    /// `add -n`: nothing is written, and each path that would be hidden is named.
    DryRun,
    /// `add` whose words Git will refuse: nothing is written, and nothing is named, but
    /// the refusals stand, as `hide` would refuse the path (F5, G13).
    RefusalsAlone,
}

/// Hides `paths`: the one operation of every command that hides a path, given the hidden
/// paths and a public listing under `paths` and `.gitdupe` that its caller took. The
/// refusals are decided first, whether or not it writes; then, writing, the keeper adds
/// and stages the lines, and one `hint:` names each newly hidden path; not writing,
/// nothing is written or staged and one `hint:` names each path that would be hidden.
/// `Err` is the outcome the command ends with.
pub fn hide_paths(
    workspace: &Workspace,
    paths: &[Vec<u8>],
    hidden: Hidden,
    publicly_tracked: &BTreeSet<Vec<u8>>,
    hiding: Hiding,
) -> Result<(), Outcome> {
    let privately_tracked = &hidden.paths.privately_tracked;
    if let Some(refusal) = decision::refusal(paths, GITDUPE, privately_tracked, publicly_tracked) {
        let icase = pathspec::icase_active(workspace.icase_pathspecs());
        return Err(refuse(refusal, icase, publicly_tracked));
    }
    if let Hiding::RefusalsAlone = hiding {
        return hidden
            .gitdupe
            .unreadable()
            .map_or(Ok(()), |cause| Err(unreadable(cause)));
    }
    if let Hiding::DryRun = hiding {
        for path in keeper::hiding(&hidden, paths) {
            lines::write(
                Level::Hint,
                &[&path[..], b" would be hidden from the project's Git"].concat(),
            );
        }
        return Ok(());
    }
    // Read before the keeper takes the hidden paths: a path the private repository tracks
    // was hidden before it was listed.
    let tracked: BTreeSet<Vec<u8>> = paths
        .iter()
        .filter(|path| privately_tracked.contains(*path))
        .cloned()
        .collect();
    let root = workspace.root();
    edited(keeper::hide(workspace, hidden, paths), |changed| {
        changed
            .iter()
            .map(|path| {
                newly_hidden(
                    path,
                    tracked.contains(path),
                    hiding,
                    || stands(root, path),
                    |dir| usable_dir(root, dir),
                )
            })
            .collect()
    })
}

/// Absent-path qualification shared by `newly_hidden` and `newly_hidden_prose`: names the
/// root for `git dupe status` and covers any exposure warning (such as a `.gitignore` `!`
/// rule or an unmaintained region).
const ABSENT_EXPOSURE_NOTE: &[u8] = b", though nothing stands there yet (once files or a \
    directory stand there, run 'git dupe status' from the root before public staging to \
    check for exposure warnings, such as a .gitignore '!' rule)";

/// The `hint:` naming a newly hidden path and `git dupe unhide`. Under `hide` it also
/// names `git dupe add`, which versions the path, and its `-f` form, which Git's `add`
/// needs where an ignore rule of the private repository's ignores the path (G15):
/// nothing asks Git about those rules before the hint, so it offers both and says when
/// the second is the one. It says when nothing stands there yet, and names instead of
/// any `add` a symbolic link above the path, where Git's `add` refuses it (S4), which
/// only `stands` asks; a path the private repository tracks is listed, not newly
/// hidden. Each command is runnable from the root: directly when `path` holds no pattern
/// byte, via `-C <dir>` when an ancestor (or the directory itself) holds `*`, `?`, or `[`
/// and `-C` stays in this workspace, or non-command prose otherwise.
fn newly_hidden(
    path: &[u8],
    tracked: bool,
    hiding: Hiding,
    at: impl Fn() -> Standing,
    is_usable_dir: impl Fn(&[u8]) -> bool,
) -> Vec<u8> {
    let target = offered_target(path, is_usable_dir);
    let Some(unhide) = target.command(b"unhide") else {
        return newly_hidden_prose(path, tracked, hiding, at);
    };
    if tracked {
        return [
            path,
            b" is now listed in .gitdupe; it was already hidden, because the private \
              repository tracks it, and ",
            &unhide,
            b" run from the root takes it off the list",
        ]
        .concat();
    }
    let add = target.command(b"add").expect("target has a command");
    let add_forced = target.command(b"add -f").expect("target has a command");
    let forced = [
        &b", or "[..],
        &add_forced[..],
        b" where Git refuses that as ignored, and ",
    ]
    .concat();
    let and: Vec<u8> = match (hiding, at()) {
        (Hiding::Hide, Standing::BeyondALink(link)) => [
            b", though it lies beyond the symbolic link ",
            &link[..],
            b", and public Git was not asked about it; run from the root, ",
            &unhide,
            b" stops hiding it",
        ]
        .concat(),
        (Hiding::Hide, Standing::Nothing) => [
            ABSENT_EXPOSURE_NOTE,
            b"; run from the root, ",
            &add[..],
            b" versions it once something does",
            &forced,
            &unhide,
            b" stops hiding it",
        ]
        .concat(),
        (Hiding::Hide, Standing::Something) => [
            b"; run from the root, ",
            &add[..],
            b" versions it",
            &forced,
            &unhide,
            b" stops hiding it",
        ]
        .concat(),
        (Hiding::Add | Hiding::DryRun | Hiding::RefusalsAlone, _) => {
            [b"; run from the root, ", &unhide[..], b" stops hiding it"].concat()
        }
    };
    [path, b" is now hidden from the project's Git", &and].concat()
}

/// Non-command `.gitdupe` edit prose when no runnable literal-operand form exists.
fn newly_hidden_prose(
    path: &[u8],
    tracked: bool,
    hiding: Hiding,
    at: impl Fn() -> Standing,
) -> Vec<u8> {
    if tracked {
        return [
            path,
            b" is now listed in .gitdupe; it was already hidden, because the private \
              repository tracks it, and removing its line from .gitdupe and running \
              'git dupe add -- .gitdupe' from the root takes it off the list",
        ]
        .concat();
    }
    let and: Vec<u8> = match (hiding, at()) {
        (Hiding::Hide, Standing::BeyondALink(link)) => [
            b", though it lies beyond the symbolic link ",
            &link[..],
            b", and public Git was not asked about it; removing its line from .gitdupe \
              and running 'git dupe add -- .gitdupe' from the root stops hiding it",
        ]
        .concat(),
        (Hiding::Hide, Standing::Nothing) => [
            ABSENT_EXPOSURE_NOTE,
            b"; because the path holds '*', '?', or '[' and cannot be named with a literal \
              operand from the root, remove its line from .gitdupe and run 'git dupe add -- \
              .gitdupe' from the root to stop hiding it",
        ]
        .concat(),
        (Hiding::Hide, Standing::Something) => b"; because the path holds '*', '?', or '[' \
            and cannot be named with a literal operand from the root, remove its line \
            from .gitdupe and run 'git dupe add -- .gitdupe' from the root to stop \
            hiding it"
            .to_vec(),
        (Hiding::Add | Hiding::DryRun | Hiding::RefusalsAlone, _) => b"; removing its line \
            from .gitdupe and running 'git dupe add -- .gitdupe' from the root stops \
            hiding it"
            .to_vec(),
    };
    [path, b" is now hidden from the project's Git", &and].concat()
}

/// What stands at a newly hidden path, by `lstat`, as `hide`'s hint says it.
#[derive(Clone)]
enum Standing {
    Something,
    Nothing,
    /// The outermost symbolic link among the path's ancestors.
    BeyondALink(Vec<u8>),
}

fn stands(root: &Path, path: &[u8]) -> Standing {
    match keeper::link_above(root, path, &mut HashMap::new()) {
        Some(link) => Standing::BeyondALink(link.to_vec()),
        None if absent(root, path) => Standing::Nothing,
        None => Standing::Something,
    }
}

/// Whether nothing stands at `path`, by `lstat`: not found, or a file where a directory
/// above it would be. Any other failure is not taken to mean nothing stands there.
fn absent(root: &Path, path: &[u8]) -> bool {
    let Some(path) = bytes::under(root, path) else {
        return true;
    };
    fs::symlink_metadata(path).is_err_and(|failed| {
        matches!(
            failed.kind(),
            io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
        )
    })
}

/// The `unhide` handler: the hidden paths and one public listing for `.gitdupe` alone,
/// then the lines removed, and one `hint:` per distinct path given, in the order first
/// given, whether or not a line named it.
pub fn unhide(workspace: &Workspace, paths: &[Vec<u8>]) -> Outcome {
    let hidden = match keeper::hidden(workspace) {
        Ok(hidden) => hidden,
        Err(failed) => return outcome::failed(failed),
    };
    let publicly_tracked = match keeper::publicly_tracked(workspace, &[GITDUPE.to_vec()]) {
        Ok(tracked) => tracked,
        Err(failed) => return outcome::failed(failed),
    };
    let privately_tracked = &hidden.paths.privately_tracked;
    if let Some(refusal) = decision::gitdupe_refusal(GITDUPE, privately_tracked, &publicly_tracked)
    {
        let icase = pathspec::icase_active(workspace.icase_pathspecs());
        return refuse(refusal, icase, &publicly_tracked);
    }
    // Read before the keeper takes the hidden paths.
    let mut given: Vec<(&[u8], Stays)> = Vec::new();
    for path in paths {
        if !given.iter().any(|(seen, _)| seen == path) {
            let listed = &hidden.gitdupe.paths;
            given.push((path, stays(listed, privately_tracked, paths, path)));
        }
    }
    let unhidden = edited(keeper::unhide(workspace, hidden, paths), |changed| {
        given
            .iter()
            .map(|(path, stays)| {
                let removed = changed.iter().any(|gone| gone == path);
                unhidden_line(path, removed, stays)
            })
            .collect()
    });
    match unhidden {
        Ok(()) => Outcome::Answered,
        Err(ended) => ended,
    }
}

/// What still hides a path given to `unhide` once the lines naming the given paths are
/// gone, as far as the hidden paths say.
#[derive(Debug, PartialEq, Eq)]
enum Stays {
    /// The private repository tracks the path itself.
    Tracked,
    /// A listed path above it that no given path removes: the outermost.
    Below(Vec<u8>),
    /// The private repository tracks files below it.
    TrackedBelow,
    /// Nothing: whether public Git now sees it is settle's warning to say (G9).
    Nothing,
}

/// What still hides `path`, given the paths `.gitdupe` lists, the privately tracked files,
/// and every path given, whose lines go.
fn stays(
    listed: &[Vec<u8>],
    privately_tracked: &BTreeSet<Vec<u8>>,
    given: &[Vec<u8>],
    path: &[u8],
) -> Stays {
    if privately_tracked.contains(path) {
        return Stays::Tracked;
    }
    let kept_above = operand::ancestors(path).find(|above| {
        listed.iter().any(|line| line == above) && !given.iter().any(|gone| gone == above)
    });
    if let Some(above) = kept_above {
        return Stays::Below(above.to_vec());
    }
    if operand::any_below(privately_tracked, path) {
        return Stays::TrackedBelow;
    }
    Stays::Nothing
}

/// The `hint:` for one path given to `unhide`: whether a line named it, and what keeps it
/// hidden. It never says the path is visible: settle's `warning:` does, where it is.
fn unhidden_line(path: &[u8], removed: bool, stays: &Stays) -> Vec<u8> {
    let head: &[u8] = if removed {
        b" is no longer listed in .gitdupe"
    } else {
        b" is not listed in .gitdupe; there is no line to remove"
    };
    let tail = match stays {
        Stays::Tracked => b"; it stays hidden, because the private repository tracks it".to_vec(),
        Stays::Below(above) => [
            b"; it stays hidden below ",
            &above[..],
            b", which .gitdupe lists",
        ]
        .concat(),
        Stays::TrackedBelow => {
            b"; the files below it that the private repository tracks stay hidden".to_vec()
        }
        Stays::Nothing => Vec::new(),
    };
    [path, head, &tail].concat()
}

/// The refusal while `.gitdupe` cannot be read, naming `cause` (F5).
fn unreadable(cause: &io::Error) -> Outcome {
    outcome::refuse(
        format!(".gitdupe cannot be read as a file ({cause}); nothing was changed").as_bytes(),
    )
}

/// The lines of an edit: the `hint:` lines `hints` words from the changed paths, a
/// `warning:` when a symbolic link became a regular file, and the end of a staging run
/// that failed, the file written.
fn edited(
    edit: Result<Edited, NotEdited>,
    hints: impl FnOnce(&[Vec<u8>]) -> Vec<Vec<u8>>,
) -> Result<(), Outcome> {
    let edited = match edit {
        Ok(edited) => edited,
        Err(NotEdited::Unreadable(cause)) => return Err(unreadable(&cause)),
        Err(NotEdited::NotWritten(cause)) => {
            return Err(outcome::refuse(
                format!("cannot write .gitdupe ({cause}); nothing was changed").as_bytes(),
            ));
        }
    };
    for hint in hints(&edited.changed) {
        lines::write(Level::Hint, &hint);
    }
    if edited.link_replaced {
        lines::write(
            Level::Warning,
            b".gitdupe was a symbolic link; it is now a regular file holding what its \
              target held and the change, and its target is untouched",
        );
    }
    match edited.not_staged {
        Some(failed) => Err(outcome::failed(failed)),
        None => Ok(()),
    }
}

/// How a path the project's Git tracks becomes private, which `hide`'s refusal and `add`'s
/// refusal and count of skipped paths say (G11, G14): one file at a time, `git rm
/// --cached` first, and then `git dupe add`. The first makes nothing private: it stages
/// the file's deletion from the project, which every other clone receives once it is
/// pushed, and only the second tracks the file privately, because a path is tracked by
/// one repository or the other (N9); a file the project's ignore rules name, which the
/// project's Git can track all the same, then needs `-f` (G15). git-dupe runs neither
/// for the developer (G5). Given a path, root-relative, the commands are written whole,
/// to be run from the root, the path as each command takes it alone, written as a shell
/// reads it back as one word.
pub fn route_to_private_for(workspace: &Workspace, path: &[u8]) -> Vec<u8> {
    let root = workspace.root();
    let icase = pathspec::icase_active(workspace.icase_pathspecs());
    route_to_private_with(Some(path), icase, |dir| usable_dir(root, dir))
}

pub fn route_to_private(path: Option<&[u8]>) -> Vec<u8> {
    route_to_private_with(path, false, |_| false)
}

fn route_to_private_with(
    path: Option<&[u8]>,
    icase: bool,
    is_usable_dir: impl Fn(&[u8]) -> bool,
) -> Vec<u8> {
    const DELETION: &[u8] = b"a deletion from the project that every other clone \
        receives once it is committed and pushed";
    match path {
        Some(path) => {
            let removal = pathspec::offered_command(b"rm --cached", path, icase);
            let target = offered_target(path, is_usable_dir);
            match (target.command(b"add"), target.command(b"add -f")) {
                (Some(add), Some(add_forced)) => [
                    &b"run from the root, '"[..],
                    &removal,
                    b"' first, ",
                    DELETION,
                    b", then ",
                    &add,
                    b" makes it private, or ",
                    &add_forced,
                    b" where the project ignores it",
                ]
                .concat(),
                _ => [
                    &b"run from the root, '"[..],
                    &removal,
                    b"' first, ",
                    DELETION,
                    b", then 'git dupe add' of it makes it private, with -f where the \
                      project ignores it",
                ]
                .concat(),
            }
        }
        None => [
            &b"such a path becomes private one file at a time: 'git rm --cached' of it \
               first, "[..],
            DELETION,
            b", then 'git dupe add' of it, with -f where the project ignores it",
        ]
        .concat(),
    }
}

/// The refusal's `fatal:` line. A path given alone that the project's Git tracks itself
/// is named as the file it is, as `add` names one.
fn refuse(refusal: Refusal, icase: bool, publicly_tracked: &BTreeSet<Vec<u8>>) -> Outcome {
    outcome::refuse(&refusal_line(refusal, icase, publicly_tracked))
}

fn refusal_line(refusal: Refusal, icase: bool, publicly_tracked: &BTreeSet<Vec<u8>>) -> Vec<u8> {
    match refusal {
        Refusal::TracksGitdupe => {
            let removal = if icase {
                pathspec::offered_command(b"rm --cached", GITDUPE, true)
            } else {
                b"git rm --cached .gitdupe".to_vec()
            };
            [
                &b"the project's repository tracks .gitdupe and the private repository does not; \
                  run '"[..],
                &removal,
                b"' from the root first",
            ]
            .concat()
        }
        Refusal::PubliclyTracked { count, under } => match &under[..] {
            [file] if count == 1 && publicly_tracked.contains(file) => [
                file,
                &b" is tracked by the project's Git (1 path); "[..],
                &route_to_private(None),
            ]
            .concat(),
            _ => {
                let paths = match count {
                    1 => b"1 path the project's Git tracks lies".to_vec(),
                    _ => format!("{count} paths the project's Git tracks lie").into_bytes(),
                };
                [
                    &paths[..],
                    b" at or below ",
                    &under.join(&b", "[..]),
                    b"; ",
                    &route_to_private(None),
                ]
                .concat()
            }
        },
    }
}

#[cfg(test)]
mod tests;
