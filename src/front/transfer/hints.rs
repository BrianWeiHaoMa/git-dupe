//! The lines of the hints after a `push` or `pull` the guard let through (`Holds/G18`,
//! G25): each one `hint:` line naming the `git dupe` commands and saying that the plain
//! ones act on the project's repository. Which line follows which run is `transfer`'s.
//!
//! What the code below cannot show:
//!
//! - A remote or a branch a line names as part of a command is written as a shell reads
//!   it back as one word (`shell_word`), or as a placeholder where none is to be named, so
//!   that the command, typed as the line shows it, runs as the line says and the line
//!   stays one line (F8, G25).

use crate::guards::places::Worktree;
use crate::guards::quoted::shell_word;
use crate::guards::transfer::HandBackSource;

/// How the rejected-push hint (`Holds/G18` entry 5) names the destination that rejected
/// the push.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Rejected {
    /// Plain words given no repository: bare `git dupe pull` and `git dupe fetch`.
    Default,
    /// Plain words given a repository word: names that destination.
    Named(Vec<u8>),
    /// Words not read plainly: uses placeholder `<remote>` rather than guessing a remote.
    Placeholder,
}

/// The hint after a failed `push` whose configuration chooses no remote: true whichever
/// remote Git took, the only one of another name included, so it never says that none
/// exists.
pub const NO_REMOTE_CHOSEN: &[u8] = b"to push private history, 'git dupe remote add <name> <url>' \
    adds a private remote and 'git dupe push -u <name> <branch>' pushes to it; plain \
    'git remote' and 'git push' act on the project's repository";

/// The hint after a rejected `push` given no repository: Git's advice for a rejected
/// update names plain `git pull`. Its condition names the upstream, which is what `pull`
/// and `fetch` given no repository reach: a hook's refusal, or a push to a remote other
/// than the upstream's or before the branch has one, leaves the condition false and the
/// line true; given a repository, `rejected` names it.
pub const REJECTED: &[u8] = b"where a private push is rejected because the branch's upstream \
    holds commits the branch lacks, 'git dupe pull', run on the branch the push sent \
    ('git dupe switch <branch>' first where HEAD is on another), or 'git dupe fetch' and \
    then a merge or rebase, brings them here before the next push, a pull of branches that \
    have diverged only once it is told how to reconcile them; plain 'git pull' and \
    'git fetch' act on the project's repository";

/// The hint after a `pull` that exited 1 on a branch with no upstream.
pub const NOT_TRACKING: &[u8] = b"the current private branch has no upstream to pull from: \
    'git dupe pull <remote> <branch>' pulls a branch this once, and \
    'git dupe branch --set-upstream-to=<remote>/<branch>' makes it the upstream; plain \
    'git pull' and 'git branch' act on the project's repository";

/// The hint after a `pull` given no refspec that exited 1 on a detached `HEAD`, where no
/// branch key names an upstream: both placeholders, as Git's advice writes them.
/// Conditioned on the cause: a pull exits 1 on a detached `HEAD` for causes the command
/// does not meet too, such as a fetch that fails.
pub const DETACHED_PULL: &[u8] = b"where a private pull fails because HEAD is detached, on \
    no branch, so that no upstream names a branch to pull, 'git dupe pull <remote> <branch>' \
    pulls a branch into it; plain 'git pull' acts on the project's repository";

/// The hint after a `pull` that exited 128 told to fast-forward only. Conditioned: exit 128
/// alone does not prove the branches diverged, nor from a common commit, without which the
/// merge refuses. Both commands name `FETCH_HEAD`, what the pull fetched, whatever the words
/// gave it: the bare forms Git's advice writes reach only the branch's upstream, and fail on
/// a detached `HEAD`. `merge` takes the entries `FETCH_HEAD` marks for merging, and `rebase`
/// its first line, which is that entry only where one fetch found one branch to merge:
/// `--append` keeps an earlier fetch's entries before the pull's, which `merge` would take
/// too, and a remote group, or `--all`, writes another remote's entries first.
pub const FAST_FORWARD_ONLY: &[u8] = b"where a private pull told to fast-forward only, and given \
    neither --append nor -a, cannot, because HEAD and what the pull fetched have diverged \
    from a common commit, 'git dupe merge --no-ff FETCH_HEAD' merges what it fetched to \
    merge, and, where it fetched from one remote alone, not from all or a group, and found \
    one branch to merge there, 'git dupe rebase FETCH_HEAD' replays the commits HEAD has of \
    its own onto that branch; plain 'git merge' and 'git rebase' act on the project's \
    repository";

/// The hint after a `pull` that exited 128 with no way to reconcile chosen.
pub const UNRECONCILED: &[u8] = b"where a private pull finds divergent branches, \
    'git dupe config pull.rebase false' has it merge, 'git dupe config pull.rebase true' \
    rebase, and 'git dupe config pull.ff only' take only a fast-forward; plain \
    'git config' acts on the project's repository";

fn push_upstream_clause(remote: Option<&[u8]>, dry_run: bool) -> Vec<u8> {
    let (flag, effect): (&[u8], &[u8]) = if dry_run {
        (b"--dry-run ", b" previews pushing it and setting one")
    } else {
        (b"", b" pushes it and sets one")
    };
    [
        &b"'git dupe push "[..],
        flag,
        b"-u ",
        &offered_remote_or_placeholder(remote),
        b" HEAD'",
        effect,
    ]
    .concat()
}

/// The hint after a `push` that exited 128 on a branch with no upstream, naming the
/// remote Git takes (or `<remote>` when options were not read plainly) and `HEAD` for the
/// branch, whose own name a tag or another ref may share. Preserves `--dry-run` on preview
/// pushes and describes it as a preview.
pub fn no_upstream(remote: Option<&[u8]>, dry_run: bool) -> Vec<u8> {
    [
        &b"the current private branch has no upstream: "[..],
        &push_upstream_clause(remote, dry_run),
        b"; plain 'git push' acts on the project's repository",
    ]
    .concat()
}

/// The hint after a `push` that exited 128 on a branch with no commit and no upstream:
/// the push of `no_upstream` once a commit gives it something to push, which `commit`
/// makes only of something staged.
pub fn unborn(remote: Option<&[u8]>, dry_run: bool) -> Vec<u8> {
    [
        &b"the current private branch has no commit yet and no upstream: once something is \
            staged, 'git dupe commit' makes its first commit, and then "[..],
        &push_upstream_clause(remote, dry_run),
        b"; plain 'git commit' and 'git push' act on the project's repository",
    ]
    .concat()
}

/// The hint after a `push` that exited 128 on a branch whose upstream has another name,
/// naming the upstream by the raw value of `merge`, `refs/heads/` kept: the short name
/// Git's advice writes is ambiguous where the remote has a tag of that name. Neither push
/// has a source on a branch with no commit, which the line's condition leaves out. When
/// options were not read plainly (`remote` is `None`), the upstream claim is conditioned on
/// the push having targeted the branch's upstream remote.
pub fn other_name(remote: Option<&[u8]>, merge: &[u8]) -> Vec<u8> {
    let condition: &[u8] = if remote.is_some() {
        b"where the branch has a commit, 'git dupe push "
    } else {
        b"where the push targeted the branch's upstream remote and the branch has a commit, \
          'git dupe push "
    };
    let remote = offered_remote_or_placeholder(remote);
    let to_the_upstream = if merge.is_empty() || merge.iter().any(u8::is_ascii_control) {
        b"HEAD:<upstream>".to_vec()
    } else {
        shell_word(&[&b"HEAD:"[..], merge].concat())
    };
    [
        &b"the upstream of the current private branch has another name than the branch: "[..],
        condition,
        &remote,
        b" ",
        &to_the_upstream,
        b"' pushes it to that upstream, and 'git dupe push ",
        &remote,
        b" HEAD' to a branch of the branch's own name there; plain 'git push' acts on the \
            project's repository",
    ]
    .concat()
}

/// The hint after a `push` that exited 128 on a detached `HEAD`. It names a branch the
/// remote has, as Git's advice does, written in full, so that a tag of its name there does
/// not make the destination ambiguous (S13).
pub fn detached(remote: Option<&[u8]>) -> Vec<u8> {
    [
        &b"the private HEAD is detached, on no branch: 'git dupe push "[..],
        &offered_remote_or_placeholder(remote),
        b" HEAD:refs/heads/<branch>' pushes the history leading to it to the branch <branch> the \
            remote has; plain 'git push' acts on the project's repository",
    ]
    .concat()
}

/// The hint after a rejected `push`, naming the destination `target`: bare `REJECTED` for
/// a plain default push, the named remote for a plain push given a repository word, or
/// placeholder `<remote>` when options were not read plainly (`Holds/G18` entry 5).
pub fn rejected(target: &Rejected) -> Vec<u8> {
    let remote = match target {
        Rejected::Default => return REJECTED.to_vec(),
        Rejected::Named(given) => offered_remote(given),
        Rejected::Placeholder => b"<remote>".to_vec(),
    };
    [
        &b"where a private push to "[..],
        &remote,
        b" is rejected because the remote's <branch> holds commits the push lacks, and \
            'git dupe fetch ",
        &remote,
        b"' fetches from that remote alone, 'git dupe pull ",
        &remote,
        b" <branch>', run on the local branch the push sent ('git dupe switch \
            <local-branch>' first where HEAD is on another), brings them here before the next \
            push, a pull of branches that have diverged only once it is told how to reconcile \
            them, and, where that fetch updates ",
        &remote,
        b"/<branch>, so does it followed by a merge or rebase of ",
        &remote,
        b"/<branch>; plain 'git pull' and 'git fetch' act on the project's repository",
    ]
    .concat()
}

/// The hint after a `push` that exited 1, sent to `remote`, whose one push URL names the
/// private repository of `worktree`: such a repository refuses, by default, a push to the
/// branch it has checked out, the one a worktree attached from it tracks, so the line names
/// pushing `source` to a branch of another name there, written in full so that no tag of
/// that name makes it ambiguous, and the merge run in that worktree. Conditioned on that
/// cause, which exit 1 alone does not prove, a hook's refusal or a branch that moved on
/// exiting 1 too; and on a name no branch or tag there has, which the push creates and the
/// merge reads as that branch, where a tag of the name would be merged instead.
pub fn handed_back(remote: &[u8], worktree: &Worktree, source: &HandBackSource) -> Vec<u8> {
    let remote = offered_remote(remote);
    let source = offered_source(source);
    let worktree = worktree.named();
    [
        &b"where a private push to "[..],
        &remote,
        b", the private repository of ",
        &worktree,
        b", is refused because ",
        &worktree,
        b" has the branch checked out, 'git dupe push ",
        &remote,
        b" ",
        &source,
        b":refs/heads/<name>' pushes it to a branch of a name no branch or tag there \
            has, and 'git dupe merge <name>', run in ",
        &worktree,
        b", takes it; plain 'git push' and 'git merge' act on the project's repository",
    ]
    .concat()
}

/// The hint after a `push` given `<remote>/<refspec>` alone that exited 128, where
/// `<remote>` is a configured private remote and `<remote>/<refspec>` is neither a
/// configured remote nor an existing local path: Git 2.56.0's advice names plain
/// `git push <remote> <refspec>`, which acts on the project's repository (`Holds/G18`,
/// G25). Preserves `--dry-run` when the failed invocation was a dry run.
pub fn looks_like_ref(remote: &[u8], refspec: &[u8], dry_run: bool) -> Vec<u8> {
    let remote = offered_remote(remote);
    let refspec = offered_refspec(refspec);
    let flag: &[u8] = if dry_run { b"--dry-run " } else { b"" };
    [
        &b"where a private push meant the remote "[..],
        &remote,
        b" and the refspec ",
        &refspec,
        b", 'git dupe push ",
        flag,
        &remote,
        b" ",
        &refspec,
        b"' pushes to that remote; plain 'git push' acts on the project's repository",
    ]
    .concat()
}

/// The refspec source in a hand-back hint as a shell reads it back, or `<branch>` where none
/// can be named safely.
fn offered_source(source: &HandBackSource) -> Vec<u8> {
    match source {
        HandBackSource::Head => b"HEAD".to_vec(),
        HandBackSource::Placeholder => b"<branch>".to_vec(),
        HandBackSource::Named(name) => {
            let named = name.first().is_some_and(|&first| first != b'-')
                && !name.iter().any(u8::is_ascii_control)
                && !name.contains(&b':');
            if named {
                shell_word(name)
            } else {
                b"<branch>".to_vec()
            }
        }
    }
}

/// A refspec in an offered command as a shell reads it back, or `<refspec>` where none can
/// be named safely.
fn offered_refspec(name: &[u8]) -> Vec<u8> {
    let named =
        name.first().is_some_and(|&first| first != b'-') && !name.iter().any(u8::is_ascii_control);
    if named {
        shell_word(name)
    } else {
        b"<refspec>".to_vec()
    }
}

/// `offered_remote` when a remote is named, or `<remote>` when none is to be named.
fn offered_remote_or_placeholder(name: Option<&[u8]>) -> Vec<u8> {
    match name {
        Some(name) => offered_remote(name),
        None => b"<remote>".to_vec(),
    }
}

/// The remote's name or URL `name` as a shell reads it back as one word, or the
/// placeholder `<remote>` where none is to be named: a value from the configuration may
/// be empty, begin with `-`, which `push` reads as an option, or hold a control byte,
/// which would break the line (F8).
fn offered_remote(name: &[u8]) -> Vec<u8> {
    let named =
        name.first().is_some_and(|&first| first != b'-') && !name.iter().any(u8::is_ascii_control);
    if named {
        shell_word(name)
    } else {
        b"<remote>".to_vec()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_upstream_hint_names_the_remote_as_a_shell_reads_it_back_and_head() {
        for (remote, command) in [
            (&b"origin"[..], &b"'git dupe push -u origin HEAD'"[..]),
            (
                b"/srv/private.git",
                b"'git dupe push -u /srv/private.git HEAD'",
            ),
            (
                b"git@host:me/p.git",
                b"'git dupe push -u git@host:me/p.git HEAD'",
            ),
            // `push` reads a first word that is no option as the repository, `+` and all.
            (b"+backup", b"'git dupe push -u +backup HEAD'"),
            // A byte above ASCII is no shell's concern.
            (
                "caf\u{e9}".as_bytes(),
                "'git dupe push -u caf\u{e9} HEAD'".as_bytes(),
            ),
            // Quoted where a shell would read a byte otherwise.
            (b"my remote", b"'git dupe push -u \"my remote\" HEAD'"),
            (b"it's", b"'git dupe push -u \"it's\" HEAD'"),
            (b"$HOME", b"'git dupe push -u \"\\$HOME\" HEAD'"),
            // Empty, read as an option, or breaking the line: the placeholder.
            (b"", b"'git dupe push -u <remote> HEAD'"),
            (b"-x", b"'git dupe push -u <remote> HEAD'"),
            (b"a\nb", b"'git dupe push -u <remote> HEAD'"),
        ] {
            for line in [
                no_upstream(Some(remote), false),
                unborn(Some(remote), false),
            ] {
                assert!(
                    holds(&line, command),
                    "{}: {}",
                    line.escape_ascii(),
                    command.escape_ascii()
                );
            }
            // Every hint that names a remote names it so.
            let offered = &command[b"'git dupe push -u ".len()..command.len() - b" HEAD'".len()];
            let named_in = |line: Vec<u8>, before: &[u8], after: &[u8]| {
                let expected = [before, offered, after].concat();
                assert!(
                    holds(&line, &expected),
                    "{}: {}",
                    line.escape_ascii(),
                    expected.escape_ascii()
                );
            };
            named_in(
                detached(Some(remote)),
                b"'git dupe push ",
                b" HEAD:refs/heads/<branch>'",
            );
            named_in(
                other_name(Some(remote), b"refs/heads/main"),
                b"'git dupe push ",
                b" HEAD:refs/heads/main'",
            );
            named_in(
                other_name(Some(remote), b"refs/heads/main"),
                b"'git dupe push ",
                b" HEAD'",
            );
            named_in(
                rejected(&Rejected::Named(remote.to_vec())),
                b"'git dupe pull ",
                b" <branch>'",
            );
            named_in(
                rejected(&Rejected::Named(remote.to_vec())),
                b"'git dupe fetch ",
                b"'",
            );
        }
        // Uncertain options (`None` / `Rejected::Placeholder`) always use `<remote>`, and
        // dry-run preview pushes preserve `--dry-run` with preview wording.
        assert!(holds(
            &no_upstream(None, false),
            b"'git dupe push -u <remote> HEAD' pushes it and sets one"
        ));
        assert!(holds(
            &no_upstream(Some(b"origin"), true),
            b"'git dupe push --dry-run -u origin HEAD' previews pushing it and setting one"
        ));
        assert!(holds(
            &unborn(Some(b"origin"), true),
            b"'git dupe push --dry-run -u origin HEAD' previews pushing it and setting one"
        ));
        assert!(holds(
            &other_name(None, b"refs/heads/main"),
            b"'git dupe push <remote> HEAD:refs/heads/main'"
        ));
        assert!(holds(
            &detached(None),
            b"'git dupe push <remote> HEAD:refs/heads/<branch>'"
        ));
        let placeholder_rejected = rejected(&Rejected::Placeholder);
        assert!(holds(
            &placeholder_rejected,
            b"'git dupe pull <remote> <branch>'"
        ));
        assert!(holds(&placeholder_rejected, b"'git dupe fetch <remote>'"));
    }

    fn holds(line: &[u8], part: &[u8]) -> bool {
        line.windows(part.len()).any(|window| window == part)
    }

    /// The upstream is the raw value of `merge`, `refs/heads/` kept, because the short name
    /// Git's advice writes is ambiguous beside a tag of that name on the remote.
    #[test]
    fn the_other_name_hint_writes_the_upstream_by_its_raw_value_as_a_shell_reads_it_back() {
        for (merge, command) in [
            (
                &b"refs/heads/main"[..],
                &b"'git dupe push origin HEAD:refs/heads/main'"[..],
            ),
            // Without the prefix, the value as Git's advice writes it.
            (b"topic", b"'git dupe push origin HEAD:topic'"),
            (b"refs/tags/v1", b"'git dupe push origin HEAD:refs/tags/v1'"),
            (
                b"refs/heads/feature/x",
                b"'git dupe push origin HEAD:refs/heads/feature/x'",
            ),
            (
                b"refs/heads/it's",
                b"'git dupe push origin \"HEAD:refs/heads/it's\"'",
            ),
            // Nothing to name, or a byte that would break the line: the placeholder.
            (b"", b"'git dupe push origin HEAD:<upstream>'"),
            (
                b"refs/heads/a\nb",
                b"'git dupe push origin HEAD:<upstream>'",
            ),
        ] {
            let line = other_name(Some(b"origin"), merge);
            assert!(
                holds(&line, command),
                "{}: {}",
                line.escape_ascii(),
                command.escape_ascii()
            );
            assert!(holds(&line, b"'git dupe push origin HEAD'"));
        }
    }

    #[test]
    fn each_hint_is_one_line_naming_the_git_dupe_commands_and_the_plain_ones() {
        let upstream = no_upstream(Some(b"origin"), false);
        let unborn = unborn(Some(b"origin"), false);
        let other_name = other_name(Some(b"origin"), b"refs/heads/main");
        let detached = detached(Some(b"origin"));
        let rejected_by = rejected(&Rejected::Named(b"origin".to_vec()));
        let ref_typo = looks_like_ref(b"origin", b"main", false);
        let ref_typo_dry = looks_like_ref(b"origin", b"main:publish", true);
        let hand_back_named = handed_back(
            b"origin",
            &Worktree::Main,
            &HandBackSource::Named(b"topic".to_vec()),
        );
        let hand_back_placeholder =
            handed_back(b"origin", &Worktree::Main, &HandBackSource::Placeholder);
        for (hint, parts) in [
            (
                &upstream[..],
                &["'git dupe push -u origin HEAD'", "plain 'git push'"][..],
            ),
            (
                &unborn,
                &[
                    "'git dupe commit'",
                    "'git dupe push -u origin HEAD'",
                    "plain 'git commit' and 'git push'",
                ],
            ),
            (
                &other_name,
                &[
                    "'git dupe push origin HEAD:refs/heads/main'",
                    "'git dupe push origin HEAD'",
                    "plain 'git push'",
                ],
            ),
            (
                &detached,
                &[
                    "'git dupe push origin HEAD:refs/heads/<branch>'",
                    "plain 'git push'",
                ],
            ),
            (
                REJECTED,
                &["'git dupe pull'", "'git dupe fetch'", "plain 'git pull'"],
            ),
            (
                &rejected_by,
                &[
                    "'git dupe pull origin <branch>'",
                    "run on the local branch the push sent",
                    "'git dupe switch <local-branch>' first where HEAD is on another",
                    "'git dupe fetch origin'",
                    "plain 'git pull' and 'git fetch'",
                ],
            ),
            (
                NOT_TRACKING,
                &[
                    "'git dupe pull <remote> <branch>'",
                    "'git dupe branch --set-upstream-to=<remote>/<branch>'",
                    "plain 'git pull' and 'git branch'",
                ],
            ),
            (
                UNRECONCILED,
                &[
                    "'git dupe config pull.rebase false'",
                    "'git dupe config pull.rebase true'",
                    "'git dupe config pull.ff only'",
                    "plain 'git config'",
                ],
            ),
            (
                DETACHED_PULL,
                &[
                    "detached",
                    "'git dupe pull <remote> <branch>' pulls",
                    "plain 'git pull'",
                ],
            ),
            (
                FAST_FORWARD_ONLY,
                &[
                    "'git dupe merge --no-ff FETCH_HEAD' merges",
                    "'git dupe rebase FETCH_HEAD' replays",
                    "plain 'git merge' and 'git rebase'",
                ],
            ),
            (
                &ref_typo,
                &[
                    "and the refspec main",
                    "'git dupe push origin main'",
                    "plain 'git push'",
                ],
            ),
            (
                &ref_typo_dry,
                &[
                    "and the refspec main:publish",
                    "'git dupe push --dry-run origin main:publish'",
                    "plain 'git push'",
                ],
            ),
            (
                &hand_back_named,
                &[
                    "'git dupe push origin topic:refs/heads/<name>'",
                    "'git dupe merge <name>'",
                    "plain 'git push' and 'git merge'",
                ],
            ),
            (
                &hand_back_placeholder,
                &[
                    "'git dupe push origin <branch>:refs/heads/<name>'",
                    "'git dupe merge <name>'",
                    "plain 'git push' and 'git merge'",
                ],
            ),
        ] {
            let hint = String::from_utf8(hint.to_vec()).unwrap();
            for part in parts {
                assert!(hint.contains(part), "{hint}: {part}");
            }
            assert!(hint.contains("the project's repository"), "{hint}");
            assert!(!hint.contains('\n'), "{hint}");
            assert!(!hint.contains("  "), "{hint}");
        }
        // The commit comes first: the push alone has no source to push on an unborn branch.
        let unborn = String::from_utf8(unborn).unwrap();
        assert!(
            unborn.find("'git dupe commit'") < unborn.find("'git dupe push -u"),
            "{unborn}"
        );
    }

    /// A line whose commands do what it says in only part of the state that draws it says
    /// in which part, before it names them.
    #[test]
    fn a_line_says_where_its_commands_do_what_it_says() {
        for (line, condition, command) in [
            (
                unborn(Some(b"origin"), false),
                &b"once something is staged"[..],
                &b"'git dupe commit'"[..],
            ),
            (
                other_name(Some(b"origin"), b"refs/heads/main"),
                b"where the branch has a commit",
                b"'git dupe push origin HEAD:refs/heads/main'",
            ),
            (
                REJECTED.to_vec(),
                b"because the branch's upstream holds commits",
                b"'git dupe pull'",
            ),
            (
                rejected(&Rejected::Named(b"origin".to_vec())),
                b"and 'git dupe fetch origin' fetches from that remote alone",
                b"'git dupe pull origin <branch>'",
            ),
            // A fetch given a URL or a path updates no remote-tracking branch.
            (
                rejected(&Rejected::Named(b"origin".to_vec())),
                b"where that fetch updates origin/<branch>",
                b"followed by a merge or rebase of origin/<branch>",
            ),
            (
                FAST_FORWARD_ONLY.to_vec(),
                b"because HEAD and what the pull fetched have diverged from a common commit",
                b"'git dupe merge --no-ff FETCH_HEAD'",
            ),
            // `--append` keeps an earlier fetch's entries in `FETCH_HEAD`, before the pull's.
            (
                FAST_FORWARD_ONLY.to_vec(),
                b"given neither --append nor -a",
                b"'git dupe merge --no-ff FETCH_HEAD'",
            ),
            // `--all`, or a remote group, writes another remote's entries first.
            (
                FAST_FORWARD_ONLY.to_vec(),
                b"where it fetched from one remote alone, not from all or a group, and found one \
                    branch to merge there",
                b"'git dupe rebase FETCH_HEAD'",
            ),
            (
                DETACHED_PULL.to_vec(),
                b"where a private pull fails because HEAD is detached",
                b"'git dupe pull <remote> <branch>'",
            ),
        ] {
            let at = |part: &[u8]| line.windows(part.len()).position(|window| window == part);
            assert!(
                at(condition).is_some() && at(condition) < at(command),
                "{}",
                line.escape_ascii()
            );
        }
    }

    #[test]
    fn the_hint_names_the_git_dupe_commands_and_never_says_no_remote_exists() {
        let hint = String::from_utf8(NO_REMOTE_CHOSEN.to_vec()).unwrap();
        assert!(
            hint.contains("'git dupe remote add <name> <url>'"),
            "{hint}"
        );
        assert!(
            hint.contains("'git dupe push -u <name> <branch>'"),
            "{hint}"
        );
        assert!(
            hint.find("git dupe remote add") < hint.find("git dupe push -u"),
            "{hint}"
        );
        assert!(!hint.contains("no remote"), "{hint}");
        assert!(!hint.contains('\n'), "{hint}");
    }
}
