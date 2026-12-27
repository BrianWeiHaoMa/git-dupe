//! The listings: the files the private index holds, the paths whose deletion it has
//! staged, and the paths the public index, or the index the user's own command reads,
//! holds under given query paths. Each is one run, `ls-files` or `diff --cached`, its
//! paths root-relative in the `-z` form, whatever directory the command was typed in.
//!
//! A query of the public index that does not fit on one command line is no refusal: its
//! run did not start, and the one made in its place lists the whole index, of which the
//! entries at or below a query path are kept by comparing bytes, the comparison Git makes
//! for `:(top,literal)` (R9). The failed start is the one sign of it, the same on every
//! platform; no size is computed. `clean`'s listing (`users_index`) and the one a hint is
//! decided by (`public_for_a_hint`) are `TooLong` instead.

use std::collections::BTreeSet;

use super::Failed;
use crate::guards::{operand, pathspec};
use crate::runner::locate::Workspace;
use crate::runner::records;
use crate::runner::{End, Failure, NO_SPARSE_ADVICE, Run, Word};

/// Every file the private index holds, from one private `ls-files` from the root.
pub fn private(workspace: &Workspace) -> Result<BTreeSet<Vec<u8>>, Failed> {
    let directory = workspace.private_directory();
    let run = Run::private(
        &directory,
        workspace.root(),
        ["ls-files", "-z", "--full-name"],
    )
    .from(workspace.root())
    .own_paths()
    .capture_output();
    listed(run, None)
}

/// The `160000` submodule entries the private index holds, from one private
/// `ls-files --stage -z --full-name` from the root (`Holds/G13, G14`).
pub fn private_submodules(workspace: &Workspace) -> Result<BTreeSet<Vec<u8>>, Failed> {
    let directory = workspace.private_directory();
    let run = Run::private(
        &directory,
        workspace.root(),
        ["ls-files", "--stage", "-z", "--full-name"],
    )
    .from(workspace.root())
    .own_paths()
    .capture_output();
    let stdout = run_listing(run, None)?;
    let entries = records::staged_entries(&stdout).ok_or(Failed::Unreadable)?;
    Ok(entries
        .into_iter()
        .filter(|entry| entry.mode == b"160000")
        .map(|entry| entry.path.to_vec())
        .collect())
}

/// The paths whose deletion the private index has staged, from one private
/// `diff --cached` from the root (S8): against the empty tree while `HEAD` is unborn, and
/// with no rename pairing a deletion with an addition.
pub fn staged_deletions(workspace: &Workspace) -> Result<BTreeSet<Vec<u8>>, Failed> {
    let directory = workspace.private_directory();
    let words = [
        "diff",
        "--cached",
        "--name-only",
        "-z",
        "--diff-filter=D",
        "--no-renames",
        "--no-relative",
    ];
    let run = Run::private(&directory, workspace.root(), words)
        .from(workspace.root())
        .capture_output();
    listed(run, None)
}

/// What one public `ls-files --stage -z --full-name` found under its query paths: every
/// tracked path and, among them, those whose index entry carries gitlink mode `160000`
/// (a submodule entry).
#[derive(Debug, Default, PartialEq, Eq)]
pub struct PublicStaged {
    pub paths: BTreeSet<Vec<u8>>,
    pub submodules: BTreeSet<Vec<u8>>,
}

/// Like `public`, adding `--stage` so callers that also need to tell a `160000` submodule
/// gitlink from an ordinary tracked file ask in one `ls-files` batch (G22).
pub fn public_staged(workspace: &Workspace, query: &[Vec<u8>]) -> Result<PublicStaged, Failed> {
    let (stdout, kept) = under(workspace, &["--stage"], query)?;
    let entries = records::staged_entries(&stdout).ok_or(Failed::Unreadable)?;
    let mut paths = BTreeSet::new();
    let mut submodules = BTreeSet::new();
    for entry in entries.iter().filter(|entry| kept.holds(entry.path)) {
        if entry.mode == b"160000" {
            submodules.insert(entry.path.to_vec());
        }
        paths.insert(entry.path.to_vec());
    }
    Ok(PublicStaged { paths, submodules })
}

/// The paths the public index holds at or below `query`, root-relative paths each
/// written as `:(top,literal)<path>`, from one public `ls-files` that reads the public
/// index and not a hook's, however many paths `query` holds.
pub fn public(workspace: &Workspace, query: &[Vec<u8>]) -> Result<BTreeSet<Vec<u8>>, Failed> {
    let (stdout, kept) = under(workspace, &[], query)?;
    Ok(records::each_path(&stdout)
        .filter(|path| kept.holds(path))
        .map(<[u8]>::to_vec)
        .collect())
}

/// The same listing for one read only to decide a `hint:`, which does not follow where the
/// list does not fit on the command line (G23): the command it would name, over the same
/// paths, could then not be typed either.
pub fn public_for_a_hint(
    workspace: &Workspace,
    query: &[Vec<u8>],
) -> Result<BTreeSet<Vec<u8>>, Failed> {
    let run = public_listing(workspace, &[], query, pathspec::top_literal).from(workspace.root());
    listed(run, Some(query.len()))
}

/// Which entries of a public listing's answer lie at or below its query.
enum Kept {
    /// Every one: Git matched them.
    Every,
    /// Those at or below one of these paths, the answer being the whole index.
    Under(BTreeSet<Vec<u8>>),
}

impl Kept {
    fn holds(&self, path: &[u8]) -> bool {
        match self {
            Kept::Every => true,
            Kept::Under(query) => operand::at_or_below_any(path, query),
        }
    }
}

/// The answer of the public listing under `query`, with `extra` options, and which of its
/// entries are the query's. Only a run whose list did not fit, and so ran nothing, is made
/// again without the list; `TooLong` with the query's count is then a command line that
/// holds not even that.
fn under(
    workspace: &Workspace,
    extra: &[&'static str],
    query: &[Vec<u8>],
) -> Result<(Vec<u8>, Kept), Failed> {
    let carried = Some(query.len());
    let listing =
        public_listing(workspace, extra, query, pathspec::top_literal).from(workspace.root());
    match run_listing(listing, carried) {
        Err(Failed::TooLong(_)) => {
            let whole = whole_listing(workspace, extra).from(workspace.root());
            let stdout = run_listing(whole, carried)?;
            Ok((stdout, Kept::Under(query.iter().cloned().collect())))
        }
        answered => Ok((answered?, Kept::Every)),
    }
}

/// The paths at or below `query` that the index the user's own command reads holds: the
/// one a received `GIT_INDEX_FILE` names, as a hook's does (S9), else the public index.
/// The same listing as `public`, run from the user's directory with that variable kept,
/// as the user's command runs, so that a relative value names the same index for both:
/// `clean` decides by it its nested repositories and which directory at a hidden path
/// Git enters (`Holds/G16`). Each query path is written `:(top,literal,icase)<path>`, so
/// that the listing also names what Git's `clean` enters under `core.ignoreCase` (S18). No
/// comparison of bytes reads what that magic does, so a list that does not fit on the
/// command line is `TooLong`, naming how many paths it carried (G23).
pub fn users_index(workspace: &Workspace, query: &[Vec<u8>]) -> Result<BTreeSet<Vec<u8>>, Failed> {
    listed(
        public_listing(workspace, &[], query, pathspec::top_literal_icase).in_the_users_index(),
        Some(query.len()),
    )
}

/// The exact paths in `query` that the index the user's own command reads holds at or
/// below them, each written `:(top,literal)<path>` without `icase` (`Holds/G16`). Used
/// for `:(top,literal).gitignore` at the root under `clean -X`.
pub fn users_index_literal(
    workspace: &Workspace,
    query: &[Vec<u8>],
) -> Result<BTreeSet<Vec<u8>>, Failed> {
    listed(
        public_listing(workspace, &[], query, pathspec::top_literal).in_the_users_index(),
        Some(query.len()),
    )
}

/// One public `ls-files` of the paths at or below `query`, each written by `pathspec`,
/// whose `top` magic names the same paths from any directory (S4).
fn public_listing<'r>(
    workspace: &'r Workspace,
    extra: &[&'static str],
    query: &[Vec<u8>],
    pathspec: fn(&[u8]) -> Vec<u8>,
) -> Run<'r> {
    let words = ["ls-files"]
        .into_iter()
        .chain(extra.iter().copied())
        .chain(["-z", "--full-name", "--"])
        .map(Word::from)
        .chain(query.iter().map(|path| Word::naming(pathspec(path), path)));
    listing_run(workspace, words)
}

/// The same `ls-files` of the whole index.
fn whole_listing<'r>(workspace: &'r Workspace, extra: &[&'static str]) -> Run<'r> {
    let words = ["ls-files"]
        .into_iter()
        .chain(extra.iter().copied())
        .chain(["-z", "--full-name"]);
    listing_run(workspace, words)
}

/// A public listing's run of `words`, its answer captured. Git expands a sparse index for
/// one under a few paths too, so that every one carries the setting.
fn listing_run<'r>(
    workspace: &'r Workspace,
    words: impl IntoIterator<Item = impl Into<Word>>,
) -> Run<'r> {
    Run::public(workspace, words)
        .prefixed(NO_SPARSE_ADVICE)
        .own_paths()
        .capture_output()
}

/// Runs a listing and returns its standard output once Git exits 0. `carried` is the
/// count of paths on its command line, when it carries a list.
fn run_listing(run: Run, carried: Option<usize>) -> Result<Vec<u8>, Failed> {
    let finished = run.start().map_err(|failure| match (failure, carried) {
        (Failure::TooLong, Some(count)) => Failed::TooLong(count),
        (failure, _) => Failed::NotStarted(failure),
    })?;
    if finished.end != End::Code(0) {
        return Err(Failed::Exited(finished.end));
    }
    Ok(finished.stdout)
}

/// Runs a listing and reads its NUL-terminated paths, each once. `carried` is the count
/// of paths on its command line, when it carries a list.
fn listed(run: Run, carried: Option<usize>) -> Result<BTreeSet<Vec<u8>>, Failed> {
    Ok(records::paths(&run_listing(run, carried)?))
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;

    use super::*;

    /// A repository of the test's own below the system's temporary directory, removed after.
    struct Scratch(PathBuf);

    impl Drop for Scratch {
        fn drop(&mut self) {
            let removed = fs::remove_dir_all(&self.0);
            // A second panic while a check fails would hide the first.
            if !std::thread::panicking() {
                removed.unwrap_or_else(|cause| panic!("{} remains: {cause}", self.0.display()));
            }
        }
    }

    impl Scratch {
        /// The repository `name`, whose index holds `entries` alone, each `<mode> <stage>`
        /// and its path.
        fn holding(name: &str, entries: &[(&str, &[u8])]) -> Scratch {
            let root = std::env::temp_dir()
                .join(format!("git-dupe-listing-{name}-{}", std::process::id()));
            // Refused where another run's stands, which is not this one's to remove.
            fs::create_dir(&root).unwrap();
            let scratch = Scratch(root);
            let mut index = Vec::new();
            for (at, path) in entries {
                let (mode, stage) = at.split_once(' ').unwrap();
                index.extend(format!("{mode} {} {stage}\t", "1".repeat(40)).into_bytes());
                index.extend_from_slice(path);
                index.push(0);
            }
            scratch.git(&["init", "-q", "--object-format=sha1"], Vec::new());
            scratch.git(&["update-index", "-z", "--index-info"], index);
            scratch
        }

        /// A run that names the repository itself, so that no variable received here can
        /// have it write another's index.
        fn git(&self, words: &[&str], input: Vec<u8>) {
            let git_directory = self.0.join(".git");
            let run = Run::private(&git_directory, &self.0, words)
                .from(&self.0)
                .feed(input);
            assert_eq!(run.start().unwrap().end, End::Code(0), "{words:?}");
        }

        fn workspace(&self) -> Workspace {
            Workspace::at_root(&self.0)
        }
    }

    fn paths(paths: &[&[u8]]) -> Vec<Vec<u8>> {
        paths.iter().map(|path| path.to_vec()).collect()
    }

    /// `query` and one path more, which nothing matches and no command line carries on any
    /// platform (S2, S20).
    fn past_the_command_line(query: &[Vec<u8>]) -> Vec<Vec<u8>> {
        [query, &[vec![b'x'; 2 * 1024 * 1024]]].concat()
    }

    /// An index holding every kind of entry a query path can meet: files, one of them below
    /// a name a pattern reads as another's, and one below another's name in another case; an
    /// unmerged file; a submodule entry; and a
    /// directory where a file stands on disk.
    fn every_kind(name: &str) -> Scratch {
        let scratch = Scratch::holding(
            name,
            &[
                ("100644 0", b"Notes/public"),
                ("100644 0", b"a1/file"),
                ("100644 0", b"a[1]/file"),
                ("100644 0", b"directory/below/x"),
                ("100644 0", b"directory/y"),
                ("160000 0", b"module"),
                ("160000 0", b"nested/module"),
                ("100644 0", b"notes-old/shared.md"),
                ("100644 0", b"notes/caf\xe9"),
                ("100755 0", b"notes/deep/er"),
                ("120000 0", b"notes/link"),
                ("100644 0", b"notes.d"),
                ("100644 0", b"notesX"),
                ("100644 1", b"unmerged/file"),
                ("100644 2", b"unmerged/file"),
                ("100644 3", b"unmerged/file"),
            ],
        );
        fs::write(scratch.0.join("directory"), b"a file\n").unwrap();
        fs::create_dir_all(scratch.0.join("module/.git")).unwrap();
        scratch
    }

    #[test]
    fn past_the_command_line_the_listing_names_the_same_entries() {
        let scratch = every_kind("same");
        let workspace = scratch.workspace();
        let queried = paths(&[
            b".gitdupe",
            b"a",
            b"a[1]",
            b"directory",
            b"directory/below",
            b"directory/y",
            b"directory/y/z",
            b"module",
            b"module/inside",
            b"nested",
            b"notes",
            b"notes/deep/er",
            b"unmerged",
            b"unmerged/file",
        ]);
        let each = queried.iter().map(|path| vec![path.clone()]);
        for query in each.chain([queried.clone()]) {
            let past = past_the_command_line(&query);
            let shown = String::from_utf8_lossy(&query.concat()).into_owned();
            let fitting = public(&workspace, &query).ok().expect(&shown);
            assert_eq!(public(&workspace, &past).ok(), Some(fitting), "{shown}");
            let fitting = public_staged(&workspace, &query).ok().expect(&shown);
            let past = public_staged(&workspace, &past).ok();
            assert_eq!(past, Some(fitting), "{shown}");
        }
    }

    #[test]
    fn past_the_command_line_only_what_lies_at_or_below_a_query_path_is_named() {
        let scratch = every_kind("only");
        let query = past_the_command_line(&paths(&[b"module", b"notes", b"unmerged"]));
        let named: BTreeSet<Vec<u8>> = paths(&[
            b"module",
            b"notes/caf\xe9",
            b"notes/deep/er",
            b"notes/link",
            b"unmerged/file",
        ])
        .into_iter()
        .collect();
        let workspace = scratch.workspace();
        assert_eq!(public(&workspace, &query).ok(), Some(named.clone()));
        let staged = public_staged(&workspace, &query).ok().unwrap();
        assert_eq!(staged.paths, named);
        assert_eq!(staged.submodules, BTreeSet::from([b"module".to_vec()]));
    }

    #[test]
    fn the_listings_of_clean_and_of_a_hint_are_too_long_with_their_count() {
        // No filter by bytes reads what the `icase` magic of `clean`'s does (S4).
        let scratch = every_kind("hint");
        let workspace = scratch.workspace();
        let query = past_the_command_line(&paths(&[b"notes"]));
        assert!(matches!(
            users_index(&workspace, &query),
            Err(Failed::TooLong(2))
        ));
        let hint = public_for_a_hint(&workspace, &query);
        assert!(matches!(hint, Err(Failed::TooLong(2))));
    }

    #[test]
    fn private_submodules_names_only_gitlink_entries_of_the_private_index() {
        let scratch = every_kind("private-submodules");
        // Stand the same repository at `.git/dupe` so `private_submodules` reads it.
        let dupe = scratch.0.join(".git/dupe");
        let run = Run::private(&dupe, &scratch.0, ["init", "-q", "--object-format=sha1"])
            .from(&scratch.0);
        assert_eq!(run.start().unwrap().end, End::Code(0));
        let mut index = Vec::new();
        for (mode, path) in [
            ("100644", &b"notes/a.md"[..]),
            ("120000", b"notes/link"),
            ("160000", b"sub"),
            ("160000", b"nested/sub"),
        ] {
            index.extend(format!("{mode} {} 0\t", "1".repeat(40)).into_bytes());
            index.extend_from_slice(path);
            index.push(0);
        }
        let load = Run::private(&dupe, &scratch.0, ["update-index", "-z", "--index-info"])
            .from(&scratch.0)
            .feed(index);
        assert_eq!(load.start().unwrap().end, End::Code(0));
        assert_eq!(
            private_submodules(&scratch.workspace()).ok(),
            Some(BTreeSet::from([b"nested/sub".to_vec(), b"sub".to_vec()]))
        );
    }
}
