//! `clean`'s refusals and the `-e` patterns that make Git's own `clean` spare the hidden
//! paths (G16, `Holds/G16`), decided over what the caller found: the symbolic links
//! `lstat` found among the hidden paths' ancestors, the region paths, the
//! ancestor directories `lstat` found holding a `.git` entry and, under `-X` without `-d`
//! or a pathspec, the region paths at which it found a directory or a symbolic link, the
//! tracked paths at or below either, in every spelling of their ASCII case, and, given a
//! non-literal pathspec, `-x` without `-X` and `-e`, or `-X`, below the outermost
//! ancestor of each region or spared path, in the index `clean` reads, and, under `-X`,
//! the ancestors public Git ignores, whether a tracked `.gitignore` has a readable
//! regular file on disk, and whether an ancestor directory differs in on-disk spelling.
//! This part runs nothing and reads no file; the rule of a path is the keeper's one rule
//! form, handed in by the caller, so that nothing here escapes a path a second way.
//!
//! What the code below cannot show:
//!
//! - The patterns are ignore rules of the highest precedence, read in order, the later
//!   deciding (S4). So the user's own `-e` patterns stand before these, and among these
//!   an ancestor's pair stands before every pair below it and before every spared path's.
//! - Git adds no pathspec of git-dupe's to the run: a pathspec makes `clean` delete
//!   untracked directories without `-d` (S4). Everything is said through `-e`.

mod sparse;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{self, Path};

pub use sparse::missing_gitignore;

use super::operand::{self, NotLiteral};

/// Whether the words are refused before any run of `clean`'s own: `-X`, whose candidates
/// are the ignored paths that git-dupe's patterns un-ignore, given together with a pattern
/// of the user's own, in any spelling (G16). Which words spell either is the front's
/// reading; a hidden path beyond a symbolic link refuses first (`refused_beyond_a_link`).
pub fn refused(only_ignored: bool, users_patterns: bool) -> bool {
    only_ignored && users_patterns
}

/// The refusal of every form while a hidden path has a symbolic link among its
/// ancestors (G16): the first of `hidden`, in their order, for which `link_above`, the
/// caller's `lstat`, finds one, with the outermost such link. Git never looks beyond the
/// link, and its `clean` can delete the link itself as one entry, without following it
/// (S5), which no pattern of a hidden path can spare: the hidden path's only way to what
/// stands at it.
pub fn refused_beyond_a_link<'p>(
    hidden: impl IntoIterator<Item = &'p [u8]>,
    mut link_above: impl FnMut(&'p [u8]) -> Option<&'p [u8]>,
) -> Option<(&'p [u8], &'p [u8])> {
    hidden
        .into_iter()
        .find_map(|path| link_above(path).map(|link| (path, link)))
}

/// Whether `word`, one of the user's pathspecs, is a non-literal pathspec (G16): one
/// holding `*`, `?`, `[`, or `\`, or beginning with `:` other than the word `:/` alone. It
/// is read by its bytes alone, as `operand::literal` reads a word, with `\` added, which
/// Git reads as an escape in a pathspec it does not take literally: such a word can match
/// a directory and fail, or leave out, a file below it, which a literal path cannot (S4).
/// Where `\` is a separator, on Windows, Git reads it as one (S23) and so does this test
/// (G29): it is no mark there, and the word still reaches Git as typed.
/// Unlike an operand of `status` or `add` (`operand::rooted_or_literal`), whose path
/// git-dupe writes itself, the word reaches Git as typed, and Git reads short magic after
/// `:/`, so that `:/!<path>` is an exclusion; `:/<path>`, `top` magic, is refused with it.
/// No magic is parsed and no setting before `dupe` is read, so that under
/// `--literal-pathspecs`, and for `top`, `literal`, or `icase` magic on a word holding
/// none of the four bytes, the answer is over-inclusive (`Holds/G16`).
pub fn non_literal(word: &[u8]) -> bool {
    (matches!(
        operand::literal(word),
        Err(NotLiteral::Pattern | NotLiteral::Magic)
    ) && word != b":/")
        || (word.contains(&b'\\') && !path::is_separator('\\'))
}

/// The outermost proper ancestor below the root of each region path that has one: what
/// the caller's listing is also asked about when a non-literal pathspec is given, so that
/// it names every path the index holds below an ancestor of a region path (`loose`).
pub fn outermost_ancestors(region: &[Vec<u8>]) -> BTreeSet<Vec<u8>> {
    region
        .iter()
        .filter_map(|path| operand::ancestors(path).next())
        .map(<[u8]>::to_vec)
        .collect()
}

/// The refusal of a non-literal pathspec over a loose directory (G16): the first region
/// path, in the order of `region`, with a loose directory above it, and the outermost
/// such directory. A loose directory is a proper ancestor below the root of a region path
/// under which `publicly_tracked`, the caller's listing under `outermost_ancestors` in the
/// index the `clean` run reads, names no path: Git's `clean`, given a pathspec, reads it
/// whole, and deletes it whole unless its walk met inside it an entry a rule excludes
/// (S4). The test is lexical: nothing need stand at the directory, because where nothing
/// or a file does, Git can delete nothing below it and the refusal costs nothing. Only
/// the region paths are asked about, because every other hidden path lies below one of
/// them, inside what its pattern spares.
pub fn loose<'r>(
    region: &'r [Vec<u8>],
    publicly_tracked: &BTreeSet<Vec<u8>>,
) -> Option<(&'r [u8], &'r [u8])> {
    region.iter().find_map(|path| {
        operand::ancestors(path)
            .find(|ancestor| !operand::any_at_or_below(publicly_tracked, ancestor))
            .map(|directory| (path.as_slice(), directory))
    })
}

/// What the user's words ask of the patterns: Git's standard rules or `-x`, where a
/// spared path is excluded, or `-X`, where it is un-ignored.
pub enum Arrangement<'a> {
    /// Without `-X`: each spared path excluded, so neither it nor anything below it is a
    /// candidate.
    Excluded,
    /// With `-X`: the ancestors public Git ignores lifted for what lies directly below
    /// them, each spared path un-ignored, and, when `keep_directories_whole`, a directory
    /// at a spared path kept out as one ignored entry, unless `publicly_tracked` holds a
    /// path at or below it.
    Unignored {
        ignored_ancestors: &'a BTreeSet<Vec<u8>>,
        /// The words hold neither `-d` nor a pathspec, and the caller's listing named no
        /// entry through its case alone (`case_reached`).
        keep_directories_whole: bool,
        /// The paths the caller's listing found in the index the `clean` run reads. Git
        /// enters a directory under which that index holds a path whatever the patterns
        /// say, and everything below an excluded directory is ignored (S4), so such a
        /// directory at a spared path is never kept out: what lies in it would be taken.
        publicly_tracked: &'a BTreeSet<Vec<u8>>,
    },
}

impl<'a> Arrangement<'a> {
    /// The same, `ancestors` lifted under `-X` in place of its own.
    pub fn lifting(&self, ancestors: &'a BTreeSet<Vec<u8>>) -> Arrangement<'a> {
        match *self {
            Arrangement::Excluded => Arrangement::Excluded,
            Arrangement::Unignored {
                keep_directories_whole,
                publicly_tracked,
                ..
            } => Arrangement::Unignored {
                ignored_ancestors: ancestors,
                keep_directories_whole,
                publicly_tracked,
            },
        }
    }
}

#[derive(Clone, Copy)]
enum Spelling<'a> {
    One(&'a [u8]),
    Multiple,
}

/// Whether `publicly_tracked`, the caller's listing, names a case-reached entry
/// (`Holds/G16`, R9): one at or below none of `entered` by bytes, or at or below one of
/// `entered` or `nested` without regard to ASCII case and not by bytes. Git enters a
/// directory under which the index holds a path, in any spelling under `core.ignoreCase`,
/// and everything below a directory kept out is ignored (S4, S18). An ancestor holding a
/// `.git` entry covers nothing in the first check, though the listing is asked about it:
/// what the index holds under it can reach a directory below it in another spelling.
pub fn case_reached(
    entered: &BTreeSet<Vec<u8>>,
    nested: &BTreeSet<Vec<u8>>,
    publicly_tracked: &BTreeSet<Vec<u8>>,
) -> bool {
    if publicly_tracked.is_empty() {
        return false;
    }
    let mut targets: HashMap<Vec<u8>, Spelling<'_>> = HashMap::new();
    for path in entered.iter().chain(nested.iter()) {
        targets
            .entry(path.to_ascii_lowercase())
            .and_modify(|seen| {
                if let Spelling::One(existing) = *seen
                    && existing != path.as_slice()
                {
                    *seen = Spelling::Multiple;
                }
            })
            .or_insert(Spelling::One(path.as_slice()));
    }
    publicly_tracked.iter().any(|entry| {
        if !operand::at_or_below_any(entry, entered) {
            return true;
        }
        let lower = entry.to_ascii_lowercase();
        std::iter::once(lower.as_slice())
            .chain(operand::ancestors(&lower))
            .any(|prefix_lower| match targets.get(prefix_lower) {
                Some(Spelling::Multiple) => true,
                Some(Spelling::One(orig)) => *orig != &entry[..prefix_lower.len()],
                None => false,
            })
    })
}

/// The nested repositories as G16 counts them: each directory of `holding_git`, the
/// ancestors of the region paths found holding a `.git` entry, whether or not Git would
/// open it, at or below which `publicly_tracked`, the paths under them in the index the
/// `clean` run reads, holds none. Git enters a directory under which that index tracks a
/// path like any other, whatever stands in it (S4), so the region paths in it are spared
/// one by one.
pub fn nested(
    holding_git: &BTreeSet<Vec<u8>>,
    publicly_tracked: &BTreeSet<Vec<u8>>,
) -> BTreeSet<Vec<u8>> {
    holding_git
        .iter()
        .filter(|directory| !operand::any_at_or_below(publicly_tracked, directory))
        .cloned()
        .collect()
}

/// The spared paths: each region path that no directory in `nested` lies above, and, in
/// place of the others, the outermost directory in `nested` above each, once. `nested`
/// holds the nested repositories as G16 counts them (`nested`). In the order of
/// `region`, the first place each is reached.
pub fn spared(region: &[Vec<u8>], nested: &BTreeSet<Vec<u8>>) -> Vec<Vec<u8>> {
    let mut spared: Vec<Vec<u8>> = Vec::new();
    for path in region {
        let outermost = operand::ancestors(path).find(|ancestor| nested.contains(*ancestor));
        let path = outermost.unwrap_or(path);
        if !spared.iter().any(|kept| kept == path) {
            spared.push(path.to_vec());
        }
    }
    spared
}

/// The wholly spared directories: each ancestor below the root of a spared path that holds
/// at least one entry, and none but spared paths and wholly spared directories, compared by
/// their bytes. One pattern for such a directory, `spared` given these in place of the
/// nested repositories, says what the patterns of everything below it say, for a run whose
/// patterns do not fit on one command line (G23, `Holds/G16`).
///
/// `names` gives the names in the directory at a path, the root at no bytes, and none where
/// no directory stands or it cannot be read; `may_hold` says whether an entry of a name
/// stands in what is at a path, or may. Only the root and the ancestors are read, each once:
/// what stands at a spared path is not, and an entry that is neither has something in it to
/// clean, or is empty and so an entry to clean itself.
///
/// Two things keep a directory, and with it each above it, from being wholly spared here:
///
/// - Git does not enter an excluded directory, and so prints nothing of what it meets in
///   one: that it skips a repository, and that it cannot read a `.gitignore`. So one that may
///   hold a `.gitignore` is not, nor one with a spared path in it that may hold a `.git`
///   entry.
/// - Under `core.ignoreCase` Git matches a pattern in every spelling of its ASCII letters, so
///   that on a case-sensitive volume the pattern of `notes` would spare everything in `Notes`.
///   So one beside an entry spelled as it but for case is not, nor is any directory below it.
pub fn wholly_spared(
    spared: &[Vec<u8>],
    names: impl Fn(&[u8]) -> Option<Vec<Vec<u8>>>,
    may_hold: impl Fn(&[u8], &[u8]) -> bool,
) -> BTreeSet<Vec<u8>> {
    let paths: BTreeSet<&[u8]> = spared.iter().map(Vec::as_slice).collect();
    let directories = ancestors(spared);
    let read: BTreeMap<&[u8], Vec<Vec<u8>>> = [&b""[..]]
        .into_iter()
        .chain(directories.iter().map(Vec::as_slice))
        .filter_map(|directory| Some((directory, names(directory)?)))
        .collect();
    let alone = without_a_twin(&directories, &read);
    let mut whole = BTreeSet::new();
    // Byte order puts each directory before every path below it: in reverse, the
    // directories in one are decided before it.
    for directory in directories.iter().rev() {
        let held = |name: &Vec<u8>| {
            let entry = [directory, &b"/"[..], name].concat();
            whole.contains(&entry) || (paths.contains(&entry[..]) && !may_hold(&entry, b".git"))
        };
        let entries = read.get(&directory[..]);
        let wholly = alone.contains(&directory[..])
            && !may_hold(directory, b".gitignore")
            && entries.is_some_and(|names| !names.is_empty() && names.iter().all(held));
        if wholly {
            whole.insert(directory.clone());
        }
    }
    whole
}

/// Those of `directories` that no entry stands beside spelled as they are but for the case
/// of ASCII letters, and none beside any directory above them, by `read`, the names in each
/// directory; one whose neighbors could not be read is not among them.
fn without_a_twin<'d>(
    directories: &'d BTreeSet<Vec<u8>>,
    read: &BTreeMap<&[u8], Vec<Vec<u8>>>,
) -> BTreeSet<&'d [u8]> {
    let mut spellings = BTreeMap::new();
    for (above, names) in read {
        for name in names {
            *spellings
                .entry((*above, name.to_ascii_lowercase()))
                .or_insert(0) += 1;
        }
    }
    let mut alone = BTreeSet::new();
    // In byte order each directory comes after those above it.
    for directory in directories {
        let at = directory.iter().rposition(|&byte| byte == b'/');
        let (above, name) = match at {
            Some(at) => (&directory[..at], &directory[at + 1..]),
            None => (&b""[..], &directory[..]),
        };
        let spelled = spellings.get(&(above, name.to_ascii_lowercase()));
        if read.contains_key(above)
            && spelled.is_none_or(|&count: &usize| count == 1)
            && (above.is_empty() || alone.contains(above))
        {
            alone.insert(&directory[..]);
        }
    }
    alone
}

/// Every proper ancestor below the root of each spared path, each once: what the `-X`
/// question asks public Git about, once the caller has left out each at which something
/// other than a directory stands, a symbolic link included, and each beyond a link.
pub fn ancestors(spared: &[Vec<u8>]) -> BTreeSet<Vec<u8>> {
    spared
        .iter()
        .flat_map(|path| operand::ancestors(path))
        .map(<[u8]>::to_vec)
        .collect()
}

/// Whether `path` (root-relative, `/` separating components) holds a byte that indexed
/// `git check-ignore` matches as a pathspec pattern or escape (`*`, `?`, `[`, or `\`)
/// against index entries before consulting ignore rules (`Holds/G16`, S5).
fn has_pathspec_byte(path: &[u8]) -> bool {
    operand::holds_a_pattern_byte(path) || path.contains(&b'\\')
}

/// Splits `askable` ancestors into `(indexed, no_index)` against `publicly_tracked`
/// (paths in the user's index, compared by exact bytes as Git's `check-ignore` looks up
/// index entries). Ancestors holding `*`, `?`, `[`, or `\` or lying at, above, or below an
/// index entry are asked via `check-ignore --no-index`; every other ancestor is asked via
/// indexed `check-ignore` so sparse-excluded `.gitignore` rules apply (`Holds/G16`, S5).
pub fn split_ancestors<'a>(
    askable: &'a [Vec<u8>],
    publicly_tracked: &BTreeSet<Vec<u8>>,
) -> (Vec<&'a [u8]>, Vec<&'a [u8]>) {
    let mut indexed = Vec::new();
    let mut no_index = Vec::new();
    for ancestor in askable {
        let use_no_index = has_pathspec_byte(ancestor)
            || operand::any_at_or_below(publicly_tracked, ancestor)
            || operand::ancestors(ancestor).any(|above| publicly_tracked.contains(above));
        if use_no_index {
            no_index.push(ancestor.as_slice());
        } else {
            indexed.push(ancestor.as_slice());
        }
    }
    (indexed, no_index)
}

/// Under `-x` without `-X`, `-e`, or a non-literal pathspec, the cleaned root-relative
/// paths targeted by the command: each non-empty operand resolved as `status` or `add`
/// resolves one (when it resolves inside the root), or the cleaned user prefix when no
/// operand was given (`Holds/G16`).
pub fn resolved_targets(operands: &[&[u8]], prefix: &[u8], root: &Path) -> Vec<Vec<u8>> {
    if operands.is_empty() {
        match operand::clean(prefix) {
            operand::Cleaned::Inside(path) => vec![path],
            operand::Cleaned::Root | operand::Cleaned::Outside(_) => Vec::new(),
        }
    } else {
        operands
            .iter()
            .filter(|word| !word.is_empty())
            .filter_map(|word| match operand::resolve_rooted(word, prefix, root) {
                operand::Cleaned::Inside(path) => Some(path),
                operand::Cleaned::Root | operand::Cleaned::Outside(_) => None,
            })
            .collect()
    }
}

/// Under `-x` without `-X`, `-e`, or a non-literal pathspec, replaces each path in
/// `spared` that has a proper ancestor `A` in `publicly_tracked` (by exact bytes) with
/// the outermost such `A` whenever none of `targets` lies strictly below `A`, keeping
/// order and deduplicating (`Holds/G16`, S4). A directory standing on disk at an exact
/// index entry is then excluded whole as plain `git clean -x` skips it, while an explicit
/// child pathspec or deeper starting directory keeps the spared path's own pattern.
pub fn spare_indexed_ancestors(
    spared: &[Vec<u8>],
    publicly_tracked: &BTreeSet<Vec<u8>>,
    targets: &[Vec<u8>],
) -> Vec<Vec<u8>> {
    let mut collapsed: Vec<Vec<u8>> = Vec::new();
    for path in spared {
        let replacement = operand::ancestors(path)
            .find(|ancestor| {
                publicly_tracked.contains(*ancestor)
                    && !operand::any_below(publicly_tracked, ancestor)
            })
            .filter(|ancestor| {
                !targets
                    .iter()
                    .any(|target| operand::strictly_below(target, ancestor))
            });
        let chosen = replacement.unwrap_or(path.as_slice());
        if !collapsed.iter().any(|kept| kept == chosen) {
            collapsed.push(chosen.to_vec());
        }
    }
    collapsed
}

/// The `-e` patterns for `spared`, in order, each with the root-relative path its rule is
/// written from, a spared path or an ancestor of one, which a refusal names (G30); `rule`
/// gives the region rule of a path (`Composition/Keeper`).
pub fn patterns(
    spared: &[Vec<u8>],
    arrangement: &Arrangement,
    rule: impl Fn(&[u8]) -> Vec<u8>,
) -> Vec<(Vec<u8>, Vec<u8>)> {
    let mut patterns = Vec::new();
    match arrangement {
        Arrangement::Excluded => {
            for path in spared {
                patterns.push((rule(path), path.clone()));
            }
        }
        Arrangement::Unignored {
            ignored_ancestors,
            keep_directories_whole,
            publicly_tracked,
        } => {
            // Byte order puts each ancestor before every path below it: outermost first.
            for ancestor in ignored_ancestors.iter() {
                let rule = rule(ancestor);
                patterns.push(([b"!", &rule[..]].concat(), ancestor.clone()));
                patterns.push(([&rule[..], b"/*"].concat(), ancestor.clone()));
            }
            for path in spared {
                let rule = rule(path);
                patterns.push(([b"!", &rule[..]].concat(), path.clone()));
                patterns.push(([b"!", &rule[..], b"/**"].concat(), path.clone()));
                if *keep_directories_whole && !operand::any_at_or_below(publicly_tracked, path) {
                    patterns.push(([&rule[..], b"/"].concat(), path.clone()));
                }
            }
        }
    }
    patterns
}

#[cfg(test)]
mod tests;
