//! The one public `git clean`, and how what it spares reaches it (`Holds/G16`, G23).
//!
//! What the code below cannot show:
//!
//! - Each spared path has an `-e` pattern on the command line. Only where that run did not
//!   start, its patterns not fitting, are the directories above those paths read, the root
//!   among them, and one pattern for each wholly spared directory given in place of those of
//!   everything below it: no size is computed, and where the patterns fit no directory is
//!   read.
//! - That second form exists only where Git deletes and prints under it what it would under
//!   the first. Under `-X` the patterns un-ignore the hidden paths, each by itself; and in a
//!   directory excluded whole Git does not say which of the user's pathspecs it cannot
//!   open. There, and where the second form does not fit either, the patterns not fitting is
//!   G23's refusal, with the count of the paths.

use std::borrow::Cow;
use std::collections::BTreeSet;

use super::outcome::{self, Outcome};
use super::table::Read;
use crate::front::way_out;
use crate::guards::clean::{self as patterns, Arrangement};
use crate::guards::{hide, operand};
use crate::keeper::{self, Hidden};
use crate::runner::locate::{Workspace, may_hold, names_in};
use crate::runner::{Failure, Finished, NO_SPARSE_ADVICE, Run, Word};

/// `git clean` with the user's `words`, as `read`, and the patterns that spare `spared`
/// under `arrangement`. `hidden` is what `spared` was decided from.
pub fn run(
    workspace: &Workspace,
    hidden: &Hidden,
    read: &Read,
    words: &[Vec<u8>],
    spared: &[Vec<u8>],
    arrangement: &Arrangement,
) -> Outcome {
    // Before the `--` that ended the reading, else after every word.
    let at = read.end_of_options().unwrap_or(words.len());
    let sparing = |spared: &[Vec<u8>], arrangement: &Arrangement| {
        let added = patterns::patterns(spared, arrangement, keeper::rule);
        cleaning(workspace, with_patterns(words, at, added))
    };
    let no_ancestors = BTreeSet::new();
    let (excluded, ancestors) = match arrangement {
        Arrangement::Excluded => (true, &no_ancestors),
        Arrangement::Unignored {
            ignored_ancestors, ..
        } => (false, *ignored_ancestors),
    };
    let mut given = Cow::Borrowed(spared);
    let mut ended = sparing(&given, arrangement).start();
    if excluded && read.operands.is_empty() && matches!(ended, Err(Failure::TooLong)) {
        let root = workspace.root();
        let whole = patterns::wholly_spared(
            spared,
            |path| names_in(root, path),
            |path, name| may_hold(root, path, name),
        );
        given = Cow::Owned(patterns::spared(spared, &whole));
        ended = sparing(&given, arrangement).start();
    }
    if !matches!(ended, Err(Failure::TooLong)) {
        return outcome_of(ended);
    }
    let held: Vec<&[u8]> = given.iter().map(Vec::as_slice).collect();
    let count = spared.len() + ancestors.len();
    way_out::refuse(workspace, hidden, count, &held, |directories| {
        let spared = hide::once_hidden(&given, directories);
        let mut above = ancestors.clone();
        above.retain(|path| !operand::at_or_below_any(path, directories));
        sparing(&spared, &arrangement.lifting(&above)).fits()
    })
}

/// `git clean` with the user's `words` alone.
pub fn run_as_typed(workspace: &Workspace, words: &[Vec<u8>]) -> Outcome {
    outcome_of(cleaning(workspace, words.iter().map(Word::from).collect()).start())
}

fn cleaning<'r>(workspace: &'r Workspace, words: Vec<Word>) -> Run<'r> {
    let words = [Word::from("clean")].into_iter().chain(words);
    Run::public(workspace, words)
        .prefixed(NO_SPARSE_ADVICE)
        .users_command()
}

fn outcome_of(ended: Result<Finished, Failure>) -> Outcome {
    match ended {
        Ok(finished) => Outcome::Git(finished.end),
        Err(failure) => outcome::not_started(failure),
    }
}

/// `words` with an `-e` and a pattern, each naming the path its rule is written from, for
/// each of `added`, at `at`.
fn with_patterns(words: &[Vec<u8>], at: usize, added: Vec<(Vec<u8>, Vec<u8>)>) -> Vec<Word> {
    let options = added
        .into_iter()
        .flat_map(|(pattern, path)| [Word::from("-e"), Word::naming(pattern, &path)]);
    words[..at]
        .iter()
        .map(Word::from)
        .chain(options)
        .chain(words[at..].iter().map(Word::from))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn public_clean_carries_sparse_index_advice_and_autocorrect_off_before_clean() {
        let root = std::env::temp_dir().join("git-dupe-sparing");
        let workspace = Workspace::at_root(&root);
        let words = [Word::from("-ndx"), Word::from("--"), Word::from("cache")];
        assert_eq!(
            cleaning(&workspace, words.into()).assembled_words(),
            [
                "-c",
                "advice.sparseIndexExpanded=false",
                "-c",
                "help.autocorrect=0",
                "clean",
                "-ndx",
                "--",
                "cache",
            ]
            .map(Word::from)
        );
    }

    #[test]
    fn a_spared_path_that_is_no_name_refuses_the_run_naming_the_path_and_not_its_pattern() {
        let rule = keeper::rule(b"notes/\xff");
        let added = vec![
            ([b"!", &rule[..]].concat(), b"notes/\xff".to_vec()),
            ([&rule[..], b"/**"].concat(), b"notes/\xff".to_vec()),
        ];
        let words = with_patterns(&[b"-n".to_vec(), b"-X".to_vec()], 2, added);
        let run = Run::public_unlocated(words)
            .capture_output()
            .capture_errors()
            .start();
        match run {
            Err(Failure::NotAName(path)) => assert_eq!(path, b"notes/\xff"),
            _ => assert!(crate::links_and_modes::names_every_byte_string()),
        }
    }
}
