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

use std::path::Path;

use super::outcome::{self, Outcome};
use super::table::Read;
use crate::guards::clean::{self as patterns, Arrangement};
use crate::keeper;
use crate::runner::locate::{may_hold, names_in};
use crate::runner::{Failure, Finished, Run, Word};

/// `git clean` with the user's `words`, as `read`, and the patterns that spare `spared`
/// under `arrangement`.
pub fn run(
    root: &Path,
    read: &Read,
    words: &[Vec<u8>],
    spared: &[Vec<u8>],
    arrangement: &Arrangement,
) -> Outcome {
    // Before the `--` that ended the reading, else after every word.
    let at = read.end_of_options().unwrap_or(words.len());
    let sparing = |spared: &[Vec<u8>]| {
        let added = patterns::patterns(spared, arrangement, keeper::rule);
        start(with_patterns(words, at, added))
    };
    let (excluded, carried) = match arrangement {
        Arrangement::Excluded => (true, spared.len()),
        Arrangement::Unignored {
            ignored_ancestors, ..
        } => (false, spared.len() + ignored_ancestors.len()),
    };
    let ended = match sparing(spared) {
        Err(Failure::TooLong) if excluded && read.operands.is_empty() => {
            let whole = patterns::wholly_spared(
                spared,
                |path| names_in(root, path),
                |path, name| may_hold(root, path, name),
            );
            sparing(&patterns::spared(spared, &whole))
        }
        ended => ended,
    };
    outcome_of(ended, carried)
}

/// `git clean` with the user's `words` alone.
pub fn run_as_typed(words: &[Vec<u8>]) -> Outcome {
    outcome_of(start(words.iter().map(Word::from).collect()), 0)
}

fn start(words: Vec<Word>) -> Result<Finished, Failure> {
    let words = [Word::from("clean")].into_iter().chain(words);
    Run::public(words).users_command().start()
}

/// How a run ended whose `-e` patterns were written for `carried` paths: the count a refusal
/// names when the words do not fit (G23).
fn outcome_of(ended: Result<Finished, Failure>, carried: usize) -> Outcome {
    match ended {
        Ok(finished) => Outcome::Git(finished.end),
        Err(Failure::TooLong) => outcome::list_too_long(carried),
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
    fn a_spared_path_that_is_no_name_refuses_the_run_naming_the_path_and_not_its_pattern() {
        let rule = keeper::rule(b"notes/\xff");
        let added = vec![
            ([b"!", &rule[..]].concat(), b"notes/\xff".to_vec()),
            ([&rule[..], b"/**"].concat(), b"notes/\xff".to_vec()),
        ];
        let words = with_patterns(&[b"-n".to_vec(), b"-X".to_vec()], 2, added);
        let run = Run::public(words).capture_output().capture_errors().start();
        match run {
            Err(Failure::NotAName(path)) => assert_eq!(path, b"notes/\xff"),
            _ => assert!(crate::links_and_modes::names_every_byte_string()),
        }
    }
}
