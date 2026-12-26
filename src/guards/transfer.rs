//! What `push`, `pull`, and `fetch` are compared by beyond their words (G18,
//! `Holds/G18`): whether the words give a repository, the URLs the private configuration
//! gives its remotes, the members of its remote groups, and the default remote of a
//! command given no repository. `places`
//! answers whether each names a public place; the front takes the configuration and the
//! branch, and writes the lines. The same words and records decide the front's hints
//! after a failed run (`Holds/G18`): whether `push` given no repository leaves the choice
//! of a remote to Git, which remote it takes, the one URL it sends to there, whether a
//! repository given with no refspec is the one Git's advice names a plain command for,
//! whether the words are read as Git reads them, whether a branch has an upstream,
//! whether that upstream has another name and `push.default` has Git refuse for it, and
//! whether `pull` is told how to reconcile divergent branches, or to fast-forward only.
//!
//! What the code below cannot show:
//!
//! - **Given no repository** is read from the words left to right, up to the first `--`
//!   that is not presumed a value. A word that follows a dashed word other than one
//!   `known` lists for the command, other than one holding `=`, and other than one
//!   beginning `--no-`, is presumed that word's value and is read as nothing else, a `--`
//!   and a `--repo` among them, because Git gives an option that requires a value the next
//!   word whatever it is, none to a word whose value is attached after its `=`, and none
//!   to an option negated, whatever it takes affirmed (S13). Whether a word is presumed a
//!   value is decided by the word before it alone: a dashed word that is itself presumed
//!   a value presumes the next one too, unless it holds `=` or begins `--no-`. A known
//!   word is the word exactly as written: a letter in a bundle, an abbreviation, and a
//!   word of another command's list are not known, so that the word after each is
//!   presumed its value, as it is after a word a later Git adds. The default remote is
//!   then compared where Git would not consult it: over-inclusive, which refuses and sends
//!   nothing.
//! - `pull` hands an unattached `-j` or `--jobs` to `fetch` ahead of its own repository
//!   word, wherever it stands among the words and whatever `pull` keeps for itself between
//!   them, so that `fetch` takes that word as its value, and as its repository the next
//!   word that would give one, or else the default remote (S13): given such a word, the
//!   first word that would give `pull` a repository gives it none, and the word itself
//!   presumes nothing. A word that may be such a `-j` is read as one, as a value of
//!   another option too: over-inclusive, which compares the default remote where Git may
//!   not take it. `pull` also hands the words after its `--` to `fetch` with no `--`, so
//!   that `fetch` reads a dashed one as its own option, `--jobs` and `--stdin` among them:
//!   given one, `pull` is read as given no repository.
//! - A repository is given by a word after that `--`; by a word before it that is not
//!   dashed and not presumed a value; or, for `push`, by a `--repo` with a value,
//!   attached or as the next word, that is not itself presumed a value, unless a later
//!   word is `--no-repo` or a prefix of it at least as long as `--no-r`, which Git reads,
//!   or may come to read, as clearing it. `fetch` and `pull` have no `--repo`.
//! - The **repository word** is the first word that gives a repository so, as Git takes
//!   the first word that is no option as the repository whatever a `--repo` says, and
//!   only where there is none the value of a `--repo` that stands; a **refspec** is any
//!   later word that would give one, so that an option and a word presumed a value after
//!   the repository word are not refspecs. The reading serves the hints alone: the
//!   comparison of destinations takes every word whatever it is.
//! - A branch has an upstream for `push` and `pull` only while both `branch.<name>.remote`
//!   and `branch.<name>.merge` are reported (S13). Git compares the raw value of the one
//!   `merge` with `refs/heads/<name>`, so a value without that prefix names a branch of
//!   another name even where it spells the branch's own.
//! - A configuration key is matched as Git reads one: its section and variable without
//!   regard to ASCII case, the name between them exactly. Every `url` and `pushurl`
//!   record of every remote is a URL, whichever command runs, because Git pushes to every
//!   `url` of a remote and `fetch` asks a remote whose only URL is a `pushurl`. Of the
//!   three keys that give a default, the last record is the value; a record without a
//!   value, which Git refuses to read, is the empty value, which names the root.

/// The commands that move private history, each with its own reading of its words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Transfer {
    Push,
    Pull,
    Fetch,
}

mod push_options;

use push_options::{PUSH, clears_repo};
pub use push_options::{push_words_read_plainly, pushes_delete, pushes_dry_run};

/// The dashed words S13 records, for each command, as options that take no value or only
/// an attached one in every listed release, and so never the next word; `PUSH` lives in
/// `push_options`, and `PULL` says why it leaves out two.
const FETCH: [&[u8]; 43] = [
    b"-v",
    b"--verbose",
    b"-q",
    b"--quiet",
    b"--all",
    b"--set-upstream",
    b"-a",
    b"--append",
    b"--atomic",
    b"-f",
    b"--force",
    b"-m",
    b"--multiple",
    b"-t",
    b"--tags",
    b"-n",
    b"--prefetch",
    b"-p",
    b"--prune",
    b"-P",
    b"--prune-tags",
    b"--recurse-submodules",
    b"--dry-run",
    b"--porcelain",
    b"--write-fetch-head",
    b"-k",
    b"--keep",
    b"-u",
    b"--update-head-ok",
    b"--progress",
    b"--unshallow",
    b"--refetch",
    b"--update-shallow",
    b"-4",
    b"--ipv4",
    b"-6",
    b"--ipv6",
    b"--negotiate-only",
    b"--auto-maintenance",
    b"--auto-gc",
    b"--show-forced-updates",
    b"--write-commit-graph",
    b"--stdin",
];

/// `pull` without `-j` and `--jobs`, which it hands to `fetch` (`hands_on_jobs`).
const PULL: [&[u8]; 43] = [
    b"-v",
    b"--verbose",
    b"-q",
    b"--quiet",
    b"--progress",
    b"--recurse-submodules",
    b"-r",
    b"--rebase",
    b"-n",
    b"--stat",
    b"--log",
    b"--signoff",
    b"--squash",
    b"--commit",
    b"--edit",
    b"--ff",
    b"--ff-only",
    b"--verify",
    b"--verify-signatures",
    b"--autostash",
    b"-S",
    b"--gpg-sign",
    b"--allow-unrelated-histories",
    b"--all",
    b"-a",
    b"--append",
    b"-f",
    b"--force",
    b"-t",
    b"--tags",
    b"-p",
    b"--prune",
    b"--dry-run",
    b"-k",
    b"--keep",
    b"--unshallow",
    b"--update-shallow",
    b"-4",
    b"--ipv4",
    b"-6",
    b"--ipv6",
    b"--show-forced-updates",
    b"--set-upstream",
];

impl Transfer {
    /// The dashed words this command is known to give no separate word.
    fn known(self) -> &'static [&'static [u8]] {
        match self {
            Transfer::Push => &PUSH,
            Transfer::Pull => &PULL,
            Transfer::Fetch => &FETCH,
        }
    }
}

/// What the words after a transfer command give it in place of the default remote.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Repository<'a> {
    /// No repository: Git takes the default remote in its place.
    Default,
    /// The repository word, with no refspec after it.
    Alone(&'a [u8]),
    /// The repository word, with a refspec after it.
    WithRefspec(&'a [u8]),
}

impl<'a> Repository<'a> {
    /// The repository word given, with a refspec or without; `None` given no repository.
    pub fn word(self) -> Option<&'a [u8]> {
        match self {
            Repository::Default => None,
            Repository::Alone(word) | Repository::WithRefspec(word) => Some(word),
        }
    }
}

/// What `words`, those after the command, give `transfer` in place of the default remote.
pub fn repository<'a>(transfer: Transfer, words: &[&'a [u8]]) -> Repository<'a> {
    let known = transfer.known();
    let jobs = |word: &[u8]| transfer == Transfer::Pull && hands_on_jobs(word);
    // The first word that would give a repository is `fetch`'s `--jobs` value instead.
    let mut taken_by_jobs = words.iter().any(|word| jobs(word));
    let mut by_repo = None;
    let mut first = None;
    let mut presumes_the_next = false;
    for (at, &word) in words.iter().enumerate() {
        let presumed = presumes_the_next;
        let dashed = word.starts_with(b"-");
        presumes_the_next = dashed
            && !word.contains(&b'=')
            && !word.starts_with(b"--no-")
            && !jobs(word)
            && !known.contains(&word);
        if transfer == Transfer::Push && clears_repo(word) {
            by_repo = None;
        }
        if presumed {
            continue;
        }
        if word == b"--" {
            let mut after = &words[at + 1..];
            if transfer == Transfer::Pull && after.iter().any(|word| word.starts_with(b"-")) {
                return Repository::Default;
            }
            if taken_by_jobs && first.is_none() {
                after = after.get(1..).unwrap_or_default();
            }
            return match (first, after) {
                (Some(word), &[]) | (None, &[word]) => Repository::Alone(word),
                (None, &[]) => by_repo.map_or(Repository::Default, Repository::Alone),
                (Some(word), _) | (None, &[word, ..]) => Repository::WithRefspec(word),
            };
        }
        if !dashed {
            if taken_by_jobs {
                taken_by_jobs = false;
                continue;
            }
            if let Some(first) = first {
                return Repository::WithRefspec(first);
            }
            first = Some(word);
        } else if transfer == Transfer::Push {
            if let Some(value) = word.strip_prefix(b"--repo=") {
                by_repo = Some(value);
            } else if word == b"--repo"
                && let Some(&value) = words.get(at + 1)
            {
                by_repo = Some(value);
            }
        }
    }
    first
        .or(by_repo)
        .map_or(Repository::Default, Repository::Alone)
}

/// Whether `pull` may read `word` as `-j` or `--jobs` with no value attached: the long
/// option or a prefix of it, or a word of short options ending in `j`.
fn hands_on_jobs(word: &[u8]) -> bool {
    match word.strip_prefix(b"--") {
        Some(long) => !long.is_empty() && b"jobs".starts_with(long),
        None => word.len() > 1 && word.starts_with(b"-") && word.ends_with(b"j"),
    }
}

/// One record of the configuration: its key, and its value when it has one.
pub type Record<'a> = (&'a [u8], Option<&'a [u8]>);

/// Every URL the configuration's `records` give a remote, under `remote.<name>.url` or
/// `remote.<name>.pushurl`, each with the remote's name, in the records' order. A key
/// without a value gives no URL: Git refuses to read it as one.
pub fn remote_urls<'a>(records: &[Record<'a>]) -> Vec<(&'a [u8], &'a [u8])> {
    records
        .iter()
        .filter_map(|&(key, value)| {
            let key = Key::of(key)?;
            let url = key.variable.eq_ignore_ascii_case(b"url")
                || key.variable.eq_ignore_ascii_case(b"pushurl");
            if !key.section.eq_ignore_ascii_case(b"remote") || !url {
                return None;
            }
            Some((key.name?, value?))
        })
        .collect()
}

/// Every member of a remote group the configuration's `records` give, each with its key
/// as the configuration printed it, in the records' order: the words of the value of a
/// key whose section is `remotes`, split at spaces, tabs, and newlines as Git splits it
/// (S13). Git reads what follows `remotes.` as the group's name, a subsection's dot
/// included, so every such key is a group here. A key without a value has no member.
pub fn group_members<'a>(records: &[Record<'a>]) -> Vec<(&'a [u8], &'a [u8])> {
    records
        .iter()
        .filter(|&&(key, _)| {
            Key::of(key).is_some_and(|key| key.section.eq_ignore_ascii_case(b"remotes"))
        })
        .filter_map(|&(key, value)| Some((key, value?)))
        .flat_map(|(key, value)| {
            value
                .split(|byte| matches!(byte, b' ' | b'\t' | b'\n'))
                .filter(|member| !member.is_empty())
                .map(move |member| (key, member))
        })
        .collect()
}

/// The remote a command given no repository takes in its place, as a value to compare.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DefaultRemote<'a> {
    /// The key that gave it, as the configuration printed it.
    pub key: &'a [u8],
    pub value: &'a [u8],
}

/// The default remote of `transfer` given no repository, on `branch` or on a detached
/// `HEAD` when `None`: the first set of `branch.<branch>.pushRemote`,
/// `remote.pushDefault`, and `branch.<branch>.remote` for `push`, and
/// `branch.<branch>.remote` for `pull` and `fetch`. `None` when none is set, or when its
/// value is a remote with a `url`, whose URLs `remote_urls` gave already.
pub fn default_remote<'a>(
    transfer: Transfer,
    records: &[Record<'a>],
    branch: Option<&[u8]>,
) -> Option<DefaultRemote<'a>> {
    let found = first_set(transfer, records, branch)?;
    let a_remote = records
        .iter()
        .any(|&(key, value)| value.is_some() && is(key, b"remote", Some(found.value), b"url"));
    (!a_remote).then_some(found)
}

/// The first of `transfer`'s default keys on `branch` that the configuration's `records`
/// report, with its last record's value, the empty value for a record without one.
fn first_set<'a>(
    transfer: Transfer,
    records: &[Record<'a>],
    branch: Option<&[u8]>,
) -> Option<DefaultRemote<'a>> {
    default_keys(transfer, branch)
        .into_iter()
        .find_map(|(section, name, variable)| last(records, section, name, variable))
}

/// The last of the configuration's `records` for the key `<section>.<name>.<variable>`,
/// whose value is the key's, the empty value for a record without one.
fn last<'a>(
    records: &[Record<'a>],
    section: &[u8],
    name: Option<&[u8]>,
    variable: &[u8],
) -> Option<DefaultRemote<'a>> {
    records
        .iter()
        .rev()
        .find(|&&(key, _)| is(key, section, name, variable))
        .map(|&(key, value)| DefaultRemote {
            key,
            value: value.unwrap_or_default(),
        })
}

/// Whether the configuration's `records` leave `push`, given no repository, on `branch`
/// or on a detached `HEAD` when `None`, to the remote Git takes of itself: none of its
/// three keys is reported, with a value or without, and `origin` has neither a `url` nor a
/// `pushurl`. Git then takes the only remote the configuration defines, when it defines
/// exactly one, and otherwise `origin`, which has no destination unless a file in
/// `remotes` or `branches` defines one (S13).
pub fn push_chooses_no_remote(records: &[Record<'_>], branch: Option<&[u8]>) -> bool {
    let reported = |section: &[u8], name: Option<&[u8]>, variable: &[u8]| {
        records
            .iter()
            .any(|&(key, _)| is(key, section, name, variable))
    };
    let origin = Some(b"origin".as_slice());
    !default_keys(Transfer::Push, branch)
        .into_iter()
        .any(|(section, name, variable)| reported(section, name, variable))
        && !reported(b"remote", origin, b"url")
        && !reported(b"remote", origin, b"pushurl")
}

/// The remote `push`, given no repository, takes on `branch`, or on a detached `HEAD` when
/// `None`, where the configuration's `records` choose one (`push_chooses_no_remote` false):
/// the value of the first of its three keys reported, a remote's name or a URL, and
/// otherwise `origin`, which then has a URL (S13).
pub fn push_remote<'a>(records: &[Record<'a>], branch: Option<&[u8]>) -> &'a [u8] {
    first_set(Transfer::Push, records, branch).map_or(b"origin", |found| found.value)
}

/// Whether `key` is a `remotes.<name>` group key matching `name` (case-insensitive in both
/// `remotes.` and `<name>`, as Git compares remote groups).
fn is_remote_group(key: &[u8], name: &[u8]) -> bool {
    key.split_at_checked(b"remotes.".len())
        .is_some_and(|(section, group)| {
            section.eq_ignore_ascii_case(b"remotes.") && group.eq_ignore_ascii_case(name)
        })
}

/// Whether `key` is any `remote.<name>.<variable>` key defining `name` (exact subsection).
fn is_named_remote(key: &[u8], name: &[u8]) -> bool {
    Key::of(key)
        .is_some_and(|key| key.section.eq_ignore_ascii_case(b"remote") && key.name == Some(name))
}

/// Whether `word` is a multi-ref push switch (`--all`, `--branches`, or `--mirror`).
fn is_multi_ref_flag(word: &[u8]) -> bool {
    matches!(word, b"--all" | b"--branches" | b"--mirror")
}

/// Whether `records` leave `push.default` set to `matching` (last record, exact value).
fn push_default_is_matching(records: &[Record<'_>]) -> bool {
    records
        .iter()
        .rev()
        .find(|&&(key, _)| is(key, b"push", None, b"default"))
        .is_some_and(|&(_, value)| value == Some(b"matching"))
}

/// The one URL `push` sends to for `remote`, the remote Git takes or the word typed, as the
/// configuration's `records` give it: the remote's one `pushurl` where it has any, else its
/// one `url` (`remote.c`'s `push_url_of_remote`, at 2.43.0 and 2.56.0); and the word itself
/// where no key of the configuration names a remote of that name, which Git then reads as a
/// URL (S13). None where Git would send to two or more; where a record of either key is
/// empty or has no value, which Git refuses or, from 2.46.0 only, reads as clearing the
/// list; where the value of any `url.<base>.insteadOf` or `pushInsteadOf` begins the URL,
/// so that Git may send to another; where a `remotes.<remote>` group shares the name, whose
/// members `push` given that name sends to from 2.55.0 (S13); and where the remote has
/// `mirror` set, under which Git refuses a push given a refspec.
pub fn push_url<'a>(records: &[Record<'a>], remote: &'a [u8]) -> Option<&'a [u8]> {
    let grouped_or_mirrored = records.iter().any(|&(key, _)| {
        is_remote_group(key, remote) || is(key, b"remote", Some(remote), b"mirror")
    });
    if grouped_or_mirrored {
        return None;
    }
    let values = |variable: &[u8]| -> Vec<Option<&'a [u8]>> {
        records
            .iter()
            .filter(|&&(key, _)| is(key, b"remote", Some(remote), variable))
            .map(|&(_, value)| value)
            .collect()
    };
    let (pushurls, urls) = (values(b"pushurl"), values(b"url"));
    if pushurls
        .iter()
        .chain(&urls)
        .any(|value| value.is_none_or(<[u8]>::is_empty))
    {
        return None;
    }
    let named = records.iter().any(|&(key, _)| is_named_remote(key, remote));
    let url = match (pushurls.as_slice(), urls.as_slice()) {
        ([one], _) | ([], [one]) => (*one)?,
        ([], []) if !named && !remote.is_empty() => remote,
        _ => return None,
    };
    let rewritten = records.iter().any(|&(key, value)| {
        Key::of(key).is_some_and(|key| {
            key.section.eq_ignore_ascii_case(b"url")
                && (key.variable.eq_ignore_ascii_case(b"insteadof")
                    || key.variable.eq_ignore_ascii_case(b"pushinsteadof"))
        }) && value.is_some_and(|value| url.starts_with(value))
    });
    (!rewritten).then_some(url)
}

/// Whether `words`, those after `transfer`'s command word, are read here as Git reads them,
/// with nothing presumed: every dashed word before the first `--` is one the command's list
/// of options that take no separate value holds, exactly as written. A bundle, an
/// abbreviation, `--repo`, or an option a later Git adds may move the repository Git takes
/// from the one `repository` reads (S13), which a refusal may presume but a hint naming a
/// remote may not.
pub fn read_plainly(transfer: Transfer, words: &[&[u8]]) -> bool {
    let known = transfer.known();
    words
        .iter()
        .take_while(|&&word| word != b"--")
        .filter(|word| word.starts_with(b"-"))
        .all(|word| known.contains(word))
}

/// Which source a hand-back push command names when a push to another worktree's private
/// repository is refused (`Holds/G18`): `Head` for a plain push with no refspec or a single
/// `HEAD` refspec, `Named` for the non-empty source of a single non-wildcard refspec, or
/// `Placeholder` (`<branch>`) where multi-ref options (`--all`, `--branches`, `--mirror`),
/// multiple refspecs, or `remote.<name>.push` may have sent a branch other than `HEAD`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HandBackSource {
    Head,
    Named(Vec<u8>),
    Placeholder,
}

/// Parsed updating push refspec shared by typed and configured hand-back classification.
enum ParsedRefspec<'a> {
    Matching,
    Multi {
        dst: &'a [u8],
    },
    Single {
        source: &'a [u8],
        dst: &'a [u8],
        wildcard: bool,
    },
}

/// Parses an updating push refspec, rejecting deletions (`:dst`), negative specs (`^…`),
/// and malformed empty destinations (`src:`).
fn parse_push_refspec(spec: &[u8]) -> Option<ParsedRefspec<'_>> {
    let raw = spec.strip_prefix(b"+").unwrap_or(spec);
    if raw == b":" {
        return Some(ParsedRefspec::Matching);
    }
    if raw.starts_with(b"^") {
        return None;
    }
    if let Some(after_slash) = raw.strip_prefix(b":/") {
        let colon = after_slash.iter().position(|&byte| byte == b':')?;
        let dst = &after_slash[colon + 1..];
        return (!dst.is_empty()).then_some(ParsedRefspec::Multi { dst });
    }
    let (source, dst) = match raw.iter().position(|&byte| byte == b':') {
        Some(at) => (&raw[..at], &raw[at + 1..]),
        None => (raw, raw),
    };
    if source.is_empty() || dst.is_empty() {
        return None;
    }
    Some(ParsedRefspec::Single {
        source,
        dst,
        wildcard: raw.contains(&b'*'),
    })
}

/// How one typed push refspec classifies for hand-back: `Single(source)` for a single
/// non-wildcard update whose source holds no colon, `Multi` for `:` or `:/msg:dst`, or
/// `None` for a deletion, negative, or wildcard refspec.
enum RefspecKind<'a> {
    Single(&'a [u8]),
    Multi,
}

fn classify_push_refspec(spec: &[u8]) -> Option<RefspecKind<'_>> {
    if spec.contains(&b'*') {
        return None;
    }
    match parse_push_refspec(spec)? {
        ParsedRefspec::Matching | ParsedRefspec::Multi { .. } => Some(RefspecKind::Multi),
        ParsedRefspec::Single {
            source,
            wildcard: false,
            ..
        } => Some(RefspecKind::Single(source)),
        ParsedRefspec::Single { wildcard: true, .. } => None,
    }
}

/// Whether a configured `remote.<name>.push` value can update a branch (not a deletion
/// `:dst`, negative `^…`, malformed `src:`, or tag-only `refs/tags/…` destination),
/// including branch wildcard refspecs such as `refs/heads/*:refs/heads/*` (`Holds/G18`
/// entry 4).
fn is_configured_push_update(spec: &[u8]) -> bool {
    match parse_push_refspec(spec) {
        Some(ParsedRefspec::Matching) => true,
        Some(ParsedRefspec::Multi { dst } | ParsedRefspec::Single { dst, .. }) => {
            !dst.starts_with(b"refs/tags/")
        }
        None => false,
    }
}

/// The source a hand-back hint names for a `push` with `words` (those after `push`) to
/// `remote`, given the configuration's `records`. `None` when `words` are not read plainly,
/// when `-d`/`--delete` or a typed deletion (`:dst`), negative (`^…`), or wildcard (`*`)
/// refspec is present, when configured `remote.<remote>.push` holds only deletions or
/// non-updating specs, or when `--tags` alone sends no branch.
pub fn hand_back_source(
    records: &[Record<'_>],
    remote: &[u8],
    words: &[&[u8]],
) -> Option<HandBackSource> {
    if !read_plainly(Transfer::Push, words) {
        return None;
    }
    let (before_dd, after_dd) = match words.iter().position(|&word| word == b"--") {
        Some(at) => (&words[..at], &words[at + 1..]),
        None => (words, &[][..]),
    };
    let mut delete = false;
    let mut multi_ref = false;
    let mut tags = false;
    let mut positionals: Vec<&[u8]> = Vec::new();
    for &word in before_dd {
        if matches!(word, b"-d" | b"--delete") {
            delete = true;
        } else if is_multi_ref_flag(word) {
            multi_ref = true;
        } else if word == b"--tags" {
            tags = true;
        } else if !word.starts_with(b"-") {
            positionals.push(word);
        }
    }
    if delete {
        return None;
    }
    positionals.extend_from_slice(after_dd);
    let refspecs = positionals.get(1..).unwrap_or_default();
    if !refspecs.is_empty() {
        let mut single = None;
        for &spec in refspecs {
            match classify_push_refspec(spec)? {
                RefspecKind::Multi => multi_ref = true,
                RefspecKind::Single(source) => {
                    if single.is_none() {
                        single = Some(source);
                    }
                }
            }
        }
        return if refspecs.len() == 1 && !multi_ref {
            let source = single?;
            if source == b"HEAD" {
                Some(HandBackSource::Head)
            } else {
                Some(HandBackSource::Named(source.to_vec()))
            }
        } else {
            Some(HandBackSource::Placeholder)
        };
    }
    if multi_ref {
        return Some(HandBackSource::Placeholder);
    }
    if tags {
        return None;
    }
    let configured_specs: Vec<&[u8]> = records
        .iter()
        .filter_map(|&(key, value)| {
            is(key, b"remote", Some(remote), b"push")
                .then_some(value)
                .flatten()
                .filter(|v| !v.is_empty())
        })
        .collect();
    if !configured_specs.is_empty() {
        let any_update = configured_specs
            .iter()
            .any(|spec| is_configured_push_update(spec));
        return any_update.then_some(HandBackSource::Placeholder);
    }
    if push_default_is_matching(records) {
        Some(HandBackSource::Placeholder)
    } else {
        Some(HandBackSource::Head)
    }
}

/// Whether `word`, given alone to `push`, looks like `<remote>/<refspec>` where `<remote>`
/// is a configured remote with a URL or push URL, `<refspec>` is non-empty, and `word` is
/// not itself a configured remote or remote group (`Holds/G18`, S13).
pub fn push_looks_like_ref<'a>(
    records: &[Record<'_>],
    word: &'a [u8],
) -> Option<(&'a [u8], &'a [u8])> {
    let slash = word.iter().position(|&byte| byte == b'/')?;
    let (remote, refspec) = (&word[..slash], &word[slash + 1..]);
    if remote.is_empty() || refspec.is_empty() {
        return None;
    }
    let word_is_configured = records
        .iter()
        .any(|&(key, _)| is_remote_group(key, word) || is_named_remote(key, word));
    if word_is_configured {
        return None;
    }
    let remote_has_url = records.iter().any(|&(key, value)| {
        (is(key, b"remote", Some(remote), b"url") || is(key, b"remote", Some(remote), b"pushurl"))
            && value.is_some_and(|v| !v.is_empty())
    });
    remote_has_url.then_some((remote, refspec))
}

/// Whether `word`, the repository `transfer` is given with no refspec on `branch`, is the
/// remote Git compares it with before its advice for a branch with no upstream names a
/// plain command (S13): the value of `branch.<branch>.remote` in the configuration's
/// `records`, and, for `push` where that key is unset, the one remote the records define,
/// the word counted as one, when they then define exactly one, and `origin` otherwise,
/// whatever `branch.<branch>.pushRemote` and `remote.pushDefault` hold. Both compare
/// bytes, as Git compares a remote's name.
pub fn is_the_branch_remote(
    transfer: Transfer,
    records: &[Record<'_>],
    branch: &[u8],
    word: &[u8],
) -> bool {
    match last(records, b"branch", Some(branch), b"remote") {
        Some(found) => found.value == word,
        None => {
            transfer == Transfer::Push
                && (word == b"origin" || records.iter().all(|&(key, _)| !defines(key, word)))
        }
    }
}

/// Whether `key` defines a remote other than `word`. Git defines one for every
/// `remote.<name>.<variable>` key, whatever the variable and with a value or without,
/// except where the name begins with `/`, which it warns of and skips; an empty name
/// defines the remote `.<variable>` (`remote.c`'s `handle_config` and `make_remote`, at
/// 2.43.0 and 2.56.0).
fn defines(key: &[u8], word: &[u8]) -> bool {
    Key::of(key).is_some_and(|key| {
        key.section.eq_ignore_ascii_case(b"remote")
            && match key.name {
                None => false,
                Some(b"") => word.strip_prefix(b".") != Some(key.variable),
                Some(name) => !name.starts_with(b"/") && name != word,
            }
    })
}

/// Whether the configuration's `records` give `branch` an upstream for `push` and `pull`:
/// a `branch.<branch>.merge` and a `branch.<branch>.remote` reported, each with a value or
/// without, either of which unset both count as none (S13).
pub fn has_upstream(records: &[Record<'_>], branch: &[u8]) -> bool {
    let reported = |variable: &[u8]| {
        records
            .iter()
            .any(|&(key, _)| is(key, b"branch", Some(branch), variable))
    };
    reported(b"merge") && reported(b"remote")
}

/// The upstream of `branch` for `push`, from the configuration's `records`, where its name
/// is not the branch's own: the value of `branch.<branch>.remote`, and the one value of
/// `branch.<branch>.merge`, other than `refs/heads/<branch>`, as Git compares them (S13).
/// `None` where `push` counts no upstream, and where `merge` has several records, for
/// which Git refuses naming no command, or one without a value, which it cannot read.
pub fn upstream_of_another_name<'a>(records: &[Record<'a>], branch: &[u8]) -> Option<Upstream<'a>> {
    if !has_upstream(records, branch) {
        return None;
    }
    let mut merges = records
        .iter()
        .filter(|&&(key, _)| is(key, b"branch", Some(branch), b"merge"));
    let (Some(&(_, Some(merge))), None) = (merges.next(), merges.next()) else {
        return None;
    };
    let own = [&b"refs/heads/"[..], branch].concat();
    let remote = last(records, b"branch", Some(branch), b"remote")?.value;
    (merge != own).then_some(Upstream { remote, merge })
}

/// A branch's upstream as `push` reads it: the remote, and the raw value of `merge`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Upstream<'a> {
    pub remote: &'a [u8],
    pub merge: &'a [u8],
}

/// Whether the configuration's `records` leave `push.default` unset or `simple`, under
/// which `push` refuses to push a branch to an upstream of another name (S13): its last
/// record, whose value Git reads exactly; a record without a value is neither.
pub fn push_default_is_simple(records: &[Record<'_>]) -> bool {
    match records
        .iter()
        .rev()
        .find(|&&(key, _)| is(key, b"push", None, b"default"))
    {
        None => true,
        Some(&(_, value)) => value == Some(b"simple"),
    }
}

/// Where `HEAD` stands for `pull`, whose `branch.<name>.rebase` is that of the branch it
/// names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Current<'a> {
    /// On this branch.
    Branch(&'a [u8]),
    /// Detached: no branch key is read.
    Detached,
    /// Any branch: for a `pull` given a repository, whether or not `HEAD` was read for
    /// its tracking hint (`Holds/G18`), and wherever `HEAD` was not read.
    AnyBranch,
}

/// Whether the configuration's `records` tell `pull` on `current` how to reconcile
/// divergent branches: `pull.rebase`, `branch.<name>.rebase` of the branch `HEAD` names,
/// or `pull.ff` reported, with a value or without, which Git reads as true. On any
/// branch, a `branch.<name>.rebase` of any branch counts, so that the hint is withheld
/// rather than given where that key may decide.
pub fn reconciliation_configured(records: &[Record<'_>], current: Current<'_>) -> bool {
    records.iter().any(|&(key, _)| {
        let rebase_of = |branch: Option<&[u8]>| {
            Key::of(key).is_some_and(|key| {
                key.section.eq_ignore_ascii_case(b"branch")
                    && key.variable.eq_ignore_ascii_case(b"rebase")
                    && key.name.is_some()
                    && (branch.is_none() || key.name == branch)
            })
        };
        is(key, b"pull", None, b"rebase")
            || is(key, b"pull", None, b"ff")
            || match current {
                Current::Branch(branch) => rebase_of(Some(branch)),
                Current::Detached => false,
                Current::AnyBranch => rebase_of(None),
            }
    })
}

/// Whether the configuration's `records` set `pull.ff` to `only`, under which a `pull`
/// typed none of the six reconciling words refuses, exit 128, to merge branches it cannot
/// fast-forward (S13): its last record, whose value Git compares exactly; a record without
/// a value is true, which is `--ff`.
pub fn pull_ff_is_only(records: &[Record<'_>]) -> bool {
    records
        .iter()
        .rev()
        .find(|&&(key, _)| is(key, b"pull", None, b"ff"))
        .is_some_and(|&(_, value)| value == Some(b"only"))
}

/// The keys that give `transfer`, given no repository, its default remote, in the order
/// Git reads them, on `branch` or on a detached `HEAD` when `None`:
/// `branch.<branch>.pushRemote`, `remote.pushDefault`, and `branch.<branch>.remote` for
/// `push`, and `branch.<branch>.remote` for `pull` and `fetch`. A branch key names a
/// branch: on a detached `HEAD` there is none to read.
fn default_keys(transfer: Transfer, branch: Option<&[u8]>) -> Vec<KeyName<'_>> {
    let push_remote = (b"branch".as_slice(), branch, b"pushremote".as_slice());
    let push_default = (b"remote".as_slice(), None, b"pushdefault".as_slice());
    let remote = (b"branch".as_slice(), branch, b"remote".as_slice());
    let keys = match transfer {
        Transfer::Push => vec![push_remote, push_default, remote],
        Transfer::Pull | Transfer::Fetch => vec![remote],
    };
    keys.into_iter()
        .filter(|&(section, name, _)| name.is_some() || section == b"remote")
        .collect()
}

/// A key as `is` compares it: section, name, and variable.
type KeyName<'a> = (&'static [u8], Option<&'a [u8]>, &'static [u8]);

/// Whether `key` is `<section>.<name>.<variable>`, or `<section>.<variable>` when `name`
/// is `None`, as Git reads a key.
fn is(key: &[u8], section: &[u8], name: Option<&[u8]>, variable: &[u8]) -> bool {
    Key::of(key).is_some_and(|key| {
        key.section.eq_ignore_ascii_case(section)
            && key.variable.eq_ignore_ascii_case(variable)
            && key.name == name
    })
}

/// A configuration key's parts: the name is what lies between the first and the last
/// dot, and a key with one dot has none.
struct Key<'a> {
    section: &'a [u8],
    name: Option<&'a [u8]>,
    variable: &'a [u8],
}

impl<'a> Key<'a> {
    fn of(key: &'a [u8]) -> Option<Key<'a>> {
        let first = key.iter().position(|&byte| byte == b'.')?;
        let last = key.iter().rposition(|&byte| byte == b'.')?;
        Some(Key {
            section: &key[..first],
            name: (first != last).then(|| &key[first + 1..last]),
            variable: &key[last + 1..],
        })
    }
}

#[cfg(test)]
mod hint_tests;
#[cfg(test)]
mod tests;
