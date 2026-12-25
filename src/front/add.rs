//! `add`: its table, the forms of its operands, its handler, and its lines (G13, G14,
//! G15, `Holds/G13, G14`).
//!
//! What the code below cannot show:
//!
//! - The order is the guard (`Holds/G13, G14`): the hidden paths and one public listing;
//!   the refusal of a publicly tracked file operand; every read-only question, `lstat`
//!   and the private `check-ignore`; then hide-first, the only write of git-dupe's own;
//!   then the runs. A question that fails ends the command with nothing written.
//! - The runs capture no stream: their output, prompts (`-p`, `-e`), and exit status are
//!   Git's. `staging` makes them, and gives Git a list that does not fit on one command
//!   line on standard input, but under `-p` and `-e` (G23). Every pathspec in them is
//!   git-dupe's, so they are marked as having their own paths and no pathspec setting
//!   before `dupe` reaches them (G10, G19). Their command word is the user's, so they carry
//!   `-c help.autocorrect=0` (`runner`).
//! - A directory to hide is hidden by `hide::hide_paths`, the one operation that hides a
//!   path, which decides its refusals and prints its `hint:`.
//! - With no operand and the all-flag clear the run is the user's words alone, and, where
//!   they name nothing Git acts on without a pathspec and it exits 0, one `hint:` follows,
//!   because Git's advice there names plain `git add .`, which would stage the whole
//!   project (`Holds/G13, G14`). The words decide, never Git's line (R5).
//! - A last word that lacks its value is Git's usage error, and the run is the user's
//!   words alone, after every refusal and before hide-first, so that no `--` of git-dupe's
//!   becomes the value and nothing is hidden for a run Git refuses.
//! - After the run that carries the literal operands exits 1, while the words spell
//!   neither `-f` nor `--force`, one more private `check-ignore` asks about those
//!   operands' paths, and a `hint:` names `git dupe add -f` when it reports any ignored,
//!   because Git's own advice there names plain `git add -f` and `git config` (G25). It
//!   comes after every run, the status Git's (F9); a question that fails gives no hint.
//!   The forms' paths are not asked: the ignored ones lost their pathspec before the run.

mod staging;

use std::collections::{BTreeSet, HashMap};
use std::path::Path;

use super::hide::{self, Hiding};
use super::lines::{self, Level};
use super::outcome::{self, Outcome};
use super::table::{Entry, Fault, Read, Value};
use super::way_out;
use crate::bytes;
pub use crate::guards::add::Operand;
use crate::guards::add::{self as decision, Found, Pathspecs, Scoped};
use crate::guards::hide::once_hidden;
use crate::guards::operand::{self, Cleaned};
use crate::keeper::{self, Failed, GITDUPE, Hidden};
use crate::runner::locate::{Workspace, directory_at, present};
use crate::runner::{End, Failure, Run, records};
use staging::{Asks, List, NotAdded};

const DRY_RUN: Entry = Entry::both(b'n', "dry-run", Value::None);
const PATCH: Entry = Entry::both(b'p', "patch", Value::None);
const EDIT: Entry = Entry::both(b'e', "edit", Value::None);
const FORCE: Entry = Entry::both(b'f', "force", Value::None);
const UPDATE: Entry = Entry::both(b'u', "update", Value::None);
const RENORMALIZE: Entry = Entry::long("renormalize", Value::None);
const ALL: Entry = Entry::both(b'A', "all", Value::None);
const NO_ALL: Entry = Entry::long("no-all", Value::None);
const IGNORE_REMOVAL: Entry = Entry::long("ignore-removal", Value::None);
const NO_IGNORE_REMOVAL: Entry = Entry::long("no-ignore-removal", Value::None);
const REFRESH: Entry = Entry::long("refresh", Value::None);

/// The hint after a refused add of a path the private repository ignores.
const IGNORED: &[u8] = b"a path the private repository ignores is added with \
    'git dupe add -f <path>', and 'git dupe config advice.addIgnoredFile false' turns \
    Git's advice about it off; plain 'git add' and 'git config' act on the project's \
    repository";

/// The hint after a `git dupe add` that named nothing, which staged nothing.
const NOTHING_NAMED: &[u8] = b"'git dupe add .' adds what changed under the hidden paths here, \
    and 'git dupe config advice.addEmptyPathspec false' turns Git's advice about it off; \
    plain 'git add .' and 'git config' act on the project's repository";

/// P1's table for `add`.
pub const TABLE: [Entry; 17] = [
    DRY_RUN,
    Entry::both(b'v', "verbose", Value::None),
    PATCH,
    EDIT,
    FORCE,
    UPDATE,
    RENORMALIZE,
    Entry::both(b'N', "intent-to-add", Value::None),
    ALL,
    NO_ALL,
    IGNORE_REMOVAL,
    NO_IGNORE_REMOVAL,
    REFRESH,
    Entry::long("ignore-errors", Value::None),
    Entry::long("ignore-missing", Value::None),
    Entry::long("sparse", Value::None),
    Entry::long("chmod", Value::Next),
];

/// The words of the all-flag, last-wins: the first two set it, the others clear it.
const ALL_FLAG: [&Entry; 4] = [&ALL, &NO_IGNORE_REMOVAL, &NO_ALL, &IGNORE_REMOVAL];

/// Any of these, in either spelling, and the ignore question is not asked.
const NOT_ASKED: [&Entry; 8] = [
    &FORCE,
    &UPDATE,
    &PATCH,
    &EDIT,
    &REFRESH,
    &RENORMALIZE,
    &NO_ALL,
    &IGNORE_REMOVAL,
];

/// Options under which Git's `add` acts only on paths already in the index, never
/// staging an untracked file (S4): unhidden directory operands are not hidden first
/// (`G13`). `--chmod` is omitted because Git's `add --chmod` stages untracked files in
/// every listed release.
const TRACKED_ONLY: [&Entry; 5] = [&UPDATE, &PATCH, &EDIT, &REFRESH, &RENORMALIZE];

/// Whether the option words restrict `add` to already-tracked paths, so no unhidden
/// directory operand is hidden first.
fn tracked_only(read: &Read) -> bool {
    TRACKED_ONLY.iter().any(|entry| read.spells(entry))
}

/// Where Git's `add` asks the user, `-p` deciding where `-e` stands beside it (S4).
fn asks(read: &Read) -> Asks {
    if read.spells(&PATCH) {
        Asks::Patch
    } else if read.spells(&EDIT) {
        Asks::Editor
    } else {
        Asks::Nowhere
    }
}

/// Whether the all-flag is set: the last of its words sets it.
fn all_flag(read: &Read) -> bool {
    read.last_of(&ALL_FLAG)
        .is_some_and(|last| *last == ALL || *last == NO_IGNORE_REMOVAL)
}

/// The operands, each a form or a literal path: `.` and `./`, `.\` on Windows, the directory
/// form at the user's directory, one that resolves to the root the root form, any other the path it
/// resolves to. An operand that resolves outside the working tree is the fault.
pub fn resolve<'w>(
    workspace: &Workspace,
    operands: &[&'w [u8]],
) -> Result<Vec<Operand>, Fault<'w>> {
    operands
        .iter()
        .map(|&word| {
            let directory = matches!(&operand::with_slashes(word)[..], b"." | b"./");
            match operand::resolve_rooted(word, workspace.prefix(), workspace.root()) {
                Cleaned::Inside(path) if directory => Ok(Operand::Form(path)),
                Cleaned::Inside(path) => Ok(Operand::Literal(path)),
                Cleaned::Root => Ok(Operand::Form(Vec::new())),
                Cleaned::Outside(_) => Err(Fault::Outside(word)),
            }
        })
        .collect()
}

/// The `add` handler. `words` are the words after `add` as typed, run unchanged when
/// there is no operand and the all-flag is clear.
pub fn add(workspace: &Workspace, read: &Read, words: &[Vec<u8>], operands: &[Operand]) -> Outcome {
    let hidden = match keeper::hidden(workspace) {
        Ok(hidden) => hidden,
        Err(failed) => return outcome::failed(failed),
    };
    let scope = match decision::scope(
        &hidden.paths.region,
        &hidden.paths.hidden,
        GITDUPE,
        operands,
        all_flag(read),
    ) {
        Scoped::Unchanged => {
            let ended = unchanged(workspace, words);
            if let Outcome::Git(End::Code(0)) = ended
                && nothing_acted_on(read)
            {
                lines::write(Level::Hint, NOTHING_NAMED);
            }
            return ended;
        }
        Scoped::NothingHidden => {
            let tracked = hidden.paths.privately_tracked.contains(GITDUPE);
            lines::write(Level::Hint, nothing_hidden_line(tracked));
            return Outcome::Answered;
        }
        Scoped::Scope(scope) => scope,
    };
    if let Some(ended) = super::nested::check(workspace, &scope.literals) {
        return ended;
    }
    // `.gitdupe` keeps the query from being empty, which would list the whole index.
    let mut query: Vec<Vec<u8>> = scope.paths().map(<[u8]>::to_vec).collect();
    if !query.iter().any(|path| path == GITDUPE) {
        query.push(GITDUPE.to_vec());
    }
    let publicly_tracked = match keeper::publicly_tracked(workspace, &query) {
        Ok(tracked) => tracked,
        Err(failed) => return outcome::failed(failed),
    };
    let privately_tracked = &hidden.paths.privately_tracked;
    let skipped = decision::skipped(&scope, &publicly_tracked, privately_tracked);
    if let Some(path) = decision::refused(&scope, &skipped) {
        return outcome::refuse(
            &[
                path,
                &b" is tracked by the project's Git, and git dupe add never stages such a \
                   path; "[..],
                &hide::route_to_private(Some(path)),
            ]
            .concat(),
        );
    }

    // The listing asked about the scope; a skipped path reaches a command line only at the
    // run after the hide-first write, which it must not get to (`Holds/G30`).
    if let Some(path) = unnamed(&skipped) {
        return outcome::not_started(Failure::NotAName(path.to_vec()));
    }

    let root = workspace.root();
    let to_hide: Vec<Vec<u8>> = if tracked_only(read) {
        Vec::new()
    } else {
        scope
            .literals
            .iter()
            .filter(|path| !hidden.paths.hides(path) && directory_at(root, path))
            .cloned()
            .collect()
    };
    if read.lacking_a_value().is_some() {
        if !to_hide.is_empty()
            && let Err(ended) = hide::hide_paths(
                workspace,
                &to_hide,
                hidden,
                &publicly_tracked,
                Hiding::RefusalsAlone,
            )
        {
            return ended;
        }
        return unchanged(workspace, words);
    }
    let found = found(root, &scope.forms, &skipped);
    let updating = read.spells(&UPDATE) || read.spells(&REFRESH);
    let mut pathspecs = Pathspecs::kept(&scope, &skipped, privately_tracked, &found, updating);
    let asking = !scope.forms.is_empty() || !skipped.is_empty();
    if asking && !NOT_ASKED.iter().any(|entry| read.spells(entry)) {
        let ignored = match ignored(workspace, &pathspecs.asked(&scope)) {
            Ok(ignored) => ignored,
            Err(ended) => return ended,
        };
        pathspecs = pathspecs.answered(&scope, &ignored, privately_tracked);
    }

    let as_read = if to_hide.is_empty() {
        Some(hidden)
    } else {
        let hiding = if read.spells(&DRY_RUN) {
            Hiding::DryRun
        } else {
            Hiding::Add
        };
        if let Err(ended) = hide::hide_paths(workspace, &to_hide, hidden, &publicly_tracked, hiding)
        {
            return ended;
        }
        None
    };

    let first: Vec<Vec<u8>> = read.options().map(<[u8]>::to_vec).collect();
    let second: Vec<Vec<u8>> = read
        .options_without(&ALL_FLAG)
        .into_iter()
        .chain([b"-u".to_vec()])
        .collect();
    let asks = asks(read);
    let mut status = End::Code(0);
    // The first run made carries every literal operand.
    let mut literal_run = None;
    for (options, paths) in [(first, &pathspecs.first), (second, &pathspecs.second)] {
        if paths.is_empty() {
            continue;
        }
        let list = List {
            paths,
            excluded: &pathspecs.exclusions,
        };
        match staging::run(workspace, &options, &list, asks) {
            Ok(End::Code(code)) => {
                literal_run.get_or_insert(code);
                if status == End::Code(0) {
                    status = End::Code(code);
                }
            }
            Ok(signal) => return Outcome::Git(signal),
            Err(NotAdded::TooLong) => {
                return match &as_read {
                    Some(hidden) => {
                        too_long(workspace, hidden, &scope.literals, &options, &list, asks)
                    }
                    None => outcome::list_too_long(list.count()),
                };
            }
            Err(NotAdded::Ended(ended)) => return ended,
        }
    }
    let literals: Vec<&[u8]> = scope.literals.iter().map(Vec::as_slice).collect();
    let forced = read.spells(&FORCE);
    if ignored_hint_owed(literal_run, &literals, forced, || {
        ignore_answer(workspace, &literals).is_ok_and(|ignored| !ignored.is_empty())
    }) {
        lines::write(Level::Hint, IGNORED);
    }
    if !skipped.is_empty() {
        lines::write(Level::Warning, &skipped_line(skipped.len()));
    }
    Outcome::Git(status)
}

/// The hint where a form finds nothing hidden but `.gitdupe`. The list itself is named only
/// where the private repository tracks it, the state a list emptied by hand leaves: of a
/// file absent, or one the project's rules ignore, `git dupe add .gitdupe` adds nothing.
fn nothing_hidden_line(gitdupe_tracked: bool) -> &'static [u8] {
    if gitdupe_tracked {
        b"no hidden path but .gitdupe lies there; 'git dupe add <path>' makes a path private, \
          and, run from the root, 'git dupe add .gitdupe' stages the list itself"
    } else {
        b"no hidden path but .gitdupe lies there; 'git dupe add <path>' makes a path private"
    }
}

/// Whether the words hold none of the spellings under which Git's `add` acts without a
/// pathspec or before it looks for one, the all-flag's never reaching this run (S4).
fn nothing_acted_on(read: &Read) -> bool {
    ![&UPDATE, &PATCH, &EDIT]
        .iter()
        .any(|entry| read.spells(entry))
}

/// The first of `paths` that is no name, on a platform where a name is valid UTF-8.
fn unnamed(paths: &[Vec<u8>]) -> Option<&[u8]> {
    paths
        .iter()
        .find(|path| bytes::name(path).is_none())
        .map(Vec::as_slice)
}

/// Whether the hint about an ignored path follows: the first run made, which carries every
/// one of `literals`, exited with `literal_run` 1, the words did not force it, and
/// `ignores_any`, asked only then, reports one of them ignored.
fn ignored_hint_owed(
    literal_run: Option<u8>,
    literals: &[&[u8]],
    forced: bool,
    ignores_any: impl FnOnce() -> bool,
) -> bool {
    literal_run == Some(1) && !literals.is_empty() && !forced && ignores_any()
}

/// The refusal of `list`, given with `options` under which Git `asks` the user, in which the
/// paths of the operands `literals` stay whatever is hidden above them, and a form's do not.
fn too_long(
    workspace: &Workspace,
    hidden: &Hidden,
    literals: &[Vec<u8>],
    options: &[Vec<u8>],
    list: &List,
    asks: Asks,
) -> Outcome {
    let literals: BTreeSet<&Vec<u8>> = literals.iter().collect();
    let paths = list.paths.iter().cloned();
    let (typed, brought_in): (Vec<_>, Vec<_>) = paths.partition(|path| literals.contains(path));
    let held: Vec<&[u8]> = brought_in.iter().map(Vec::as_slice).collect();
    way_out::refuse(workspace, hidden, list.count(), &held, |directories| {
        let mut paths = once_hidden(&brought_in, directories);
        paths.extend_from_slice(&typed);
        let once = List {
            paths: &paths,
            ..*list
        };
        staging::fits(workspace, options, &once, asks)
    })
}

/// The run of the user's words unchanged.
fn unchanged(workspace: &Workspace, words: &[Vec<u8>]) -> Outcome {
    let private = workspace.private_directory();
    let words = ["add".as_bytes()]
        .into_iter()
        .chain(words.iter().map(Vec::as_slice));
    match Run::private(&private, workspace.root(), words)
        .own_paths()
        .users_command()
        .start()
    {
        Ok(finished) => Outcome::Git(finished.end),
        Err(failure) => outcome::not_started(failure),
    }
}

/// What `lstat` finds for the forms' paths and the skipped paths.
fn found(root: &Path, forms: &[Vec<u8>], skipped: &[Vec<u8>]) -> Found {
    let mut known = HashMap::new();
    let mut found = Found::default();
    for path in forms.iter().chain(skipped) {
        if keeper::beyond_a_link(root, path, &mut known) {
            found.beyond_a_link.insert(path.clone());
        }
    }
    for path in forms {
        if !present(root, path) {
            found.absent.insert(path.clone());
        }
    }
    found
}

/// The paths among `paths` that the private repository's ignore rules ignore, asked
/// before the runs: a question that fails ends the command.
fn ignored(workspace: &Workspace, paths: &[&[u8]]) -> Result<BTreeSet<Vec<u8>>, Outcome> {
    ignore_answer(workspace, paths).map_err(|failed| match failed {
        Failed::Unreadable => outcome::refuse(
            b"cannot read Git's answer about which paths the private repository ignores",
        ),
        failed => outcome::failed(failed),
    })
}

/// The paths among `paths` that the private repository's ignore rules ignore, from one
/// private `git check-ignore --no-index -v -n -z --stdin` from the root (S5). Exit 1
/// means none is; any other end, a run that did not start, and an answer that cannot be
/// read answer nothing.
fn ignore_answer(workspace: &Workspace, paths: &[&[u8]]) -> Result<BTreeSet<Vec<u8>>, Failed> {
    if paths.is_empty() {
        return Ok(BTreeSet::new());
    }
    let private = workspace.private_directory();
    let words = ["check-ignore", "--no-index", "-v", "-n", "-z", "--stdin"];
    let run = Run::private(&private, workspace.root(), words)
        .from(workspace.root())
        .own_paths()
        .feed(records::ignore_question(paths))
        .capture_output()
        .start()
        .map_err(|failure| match failure {
            Failure::TooLong => Failed::TooLong(paths.len()),
            failure => Failed::NotStarted(failure),
        })?;
    if run.end != End::Code(0) && run.end != End::Code(1) {
        return Err(Failed::Exited(run.end));
    }
    let records = records::ignore_records(&run.stdout, paths).ok_or(Failed::Unreadable)?;
    Ok(paths
        .iter()
        .zip(records)
        .filter(|(_, record)| record.ignored())
        .map(|(path, _)| path.to_vec())
        .collect())
}

/// The `warning:` giving the count of the skipped paths (G14).
fn skipped_line(count: usize) -> Vec<u8> {
    let paths = match count {
        1 => b"1 path the project's Git tracks was".to_vec(),
        _ => format!("{count} paths the project's Git tracks were").into_bytes(),
    };
    [
        &paths[..],
        b" left unstaged; ",
        &hide::route_to_private(None),
    ]
    .concat()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::front::table::{self, Reading};
    use crate::links_and_modes::names_every_byte_string;

    fn read_add(words: &[&str]) -> Vec<Vec<u8>> {
        words.iter().map(|word| word.as_bytes().to_vec()).collect()
    }

    fn all(words: &[&str]) -> bool {
        let words = read_add(words);
        match table::read(&TABLE, &words) {
            Reading::Read(read) => all_flag(&read),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn git_acts_without_a_pathspec_under_these_words_alone() {
        let acts_on_nothing = |words: &[&str]| {
            let words = read_add(words);
            match table::read(&TABLE, &words) {
                Reading::Read(read) => nothing_acted_on(&read),
                other => panic!("{other:?}"),
            }
        };
        for words in [
            &["-u"][..],
            &["--update"],
            &["-p"],
            &["--patch"],
            &["-e"],
            &["--edit"],
        ] {
            assert!(!acts_on_nothing(words), "{words:?}");
        }
        for words in [
            &[][..],
            &["--refresh"],
            &["--renormalize"],
            &["--no-all"],
            &["--ignore-removal"],
            &["-n"],
            &["-v"],
            &["-f"],
            &["--chmod=+x"],
        ] {
            assert!(acts_on_nothing(words), "{words:?}");
        }
    }

    #[test]
    fn a_skipped_path_that_is_no_name_is_found_before_anything_is_written() {
        let skipped = [b"notes/a".to_vec(), b"notes/\xff".to_vec()];
        let found = unnamed(&skipped);
        if names_every_byte_string() {
            assert_eq!(found, None);
        } else {
            assert_eq!(found, Some(&b"notes/\xff"[..]));
        }
        assert_eq!(unnamed(&skipped[..1]), None);
    }

    #[test]
    fn the_all_flag_is_its_last_word_alone_or_bundled() {
        assert!(all(&["-A"]));
        assert!(all(&["--all"]));
        assert!(all(&["--no-ignore-removal"]));
        assert!(all(&["-nA"]));
        assert!(all(&["--no-all", "-A"]));
        assert!(all(&["--ignore-removal", "-A"]));
        assert!(all(&["-A", "--no-all", "-vA"]));
        assert!(!all(&["-A", "--no-all"]));
        assert!(!all(&["-A", "--ignore-removal"]));
        assert!(!all(&["-nv"]));
        // A value taken as the next word spells nothing.
        assert!(!all(&["--chmod", "-A"]));
        assert!(all(&["--chmod", "+x", "-A"]));
    }

    #[test]
    fn the_second_run_has_the_words_without_the_all_flag() {
        let words = read_add(&["-Av", "--chmod", "+x", "--no-ignore-removal", "-n", "--all"]);
        let Reading::Read(read) = table::read(&TABLE, &words) else {
            panic!()
        };
        assert_eq!(
            read.options_without(&ALL_FLAG),
            read_add(&["-v", "--chmod", "+x", "-n"])
        );
    }

    #[test]
    fn the_ignored_hint_follows_exit_1_of_the_literal_run_when_one_is_ignored() {
        let literal: &[&[u8]] = &[b".env.local"];
        assert!(ignored_hint_owed(Some(1), literal, false, || true));
        // The question decides, and is asked only once the rest holds.
        assert!(!ignored_hint_owed(Some(1), literal, false, || false));
        for (end, literals, forced) in [
            (Some(0), literal, false),
            (Some(128), literal, false),
            (None, literal, false),
            (Some(1), &[][..], false),
            (Some(1), literal, true),
        ] {
            let owed = ignored_hint_owed(end, literals, forced, || {
                panic!("asked after {end:?} {literals:?} {forced}")
            });
            assert!(!owed);
        }
    }

    #[test]
    fn the_ignored_hint_is_one_line_naming_the_git_dupe_commands() {
        let hint = String::from_utf8(IGNORED.to_vec()).unwrap();
        for part in [
            "'git dupe add -f <path>'",
            "'git dupe config advice.addIgnoredFile false'",
            "plain 'git add' and 'git config' act on the project's repository",
        ] {
            assert!(hint.contains(part), "{hint}: {part}");
        }
        assert!(!hint.contains('\n'), "{hint}");
    }

    #[test]
    fn tracked_only_gates_hide_first_for_those_five_options_alone() {
        let is_tracked_only = |words: &[&str]| {
            let words = read_add(words);
            match table::read(&TABLE, &words) {
                Reading::Read(read) => tracked_only(&read),
                other => panic!("{other:?}"),
            }
        };
        for words in [
            &["-u"][..],
            &["--update"],
            &["-p"],
            &["--patch"],
            &["-e"],
            &["--edit"],
            &["--refresh"],
            &["--renormalize"],
            &["-nu"],
            &["-vp"],
        ] {
            assert!(is_tracked_only(words), "{words:?}");
        }
        for words in [
            &[][..],
            &["--chmod=+x"],
            &["--chmod", "+x"],
            &["--chmod", "-u"],
            &["-n"],
            &["-v"],
            &["-f"],
            &["-N"],
            &["-A"],
            &["--all"],
            &["--no-all"],
            &["--ignore-removal"],
            &["--no-ignore-removal"],
            &["--ignore-errors"],
            &["--ignore-missing"],
            &["--sparse"],
        ] {
            assert!(!is_tracked_only(words), "{words:?}");
        }
    }

    #[test]
    fn a_count_names_one_path_or_several() {
        assert!(skipped_line(1).starts_with(b"1 path the project's Git tracks was left"));
        assert!(skipped_line(3).starts_with(b"3 paths the project's Git tracks were left"));
    }
}
