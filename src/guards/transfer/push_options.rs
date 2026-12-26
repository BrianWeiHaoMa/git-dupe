//! `push` option-table and push-retry option-certainty rules (`Holds/G18`, S13).
//!
//! Keeps `PUSH`'s value-free option table, `--no-repo` clearing, and the push-hint option
//! scans (`push_words_read_plainly`, `pushes_dry_run`, `pushes_delete`) in one place with
//! one-way dependency from `guards::transfer`.

/// The dashed words S13 records for `push` as options that take no value or only an
/// attached one in every listed release, and so never the next word.
pub(super) const PUSH: [&[u8]; 30] = [
    b"-v",
    b"--verbose",
    b"-q",
    b"--quiet",
    b"--all",
    b"--branches",
    b"--mirror",
    b"-d",
    b"--delete",
    b"--tags",
    b"-n",
    b"--dry-run",
    b"--porcelain",
    b"-f",
    b"--force",
    b"--force-with-lease",
    b"--force-if-includes",
    b"--thin",
    b"-u",
    b"--set-upstream",
    b"--progress",
    b"--prune",
    b"--no-verify",
    b"--follow-tags",
    b"--signed",
    b"--atomic",
    b"-4",
    b"--ipv4",
    b"-6",
    b"--ipv6",
];

/// Whether `push` reads `word` as `--no-repo`, or may come to: the word or a prefix of it
/// at least as long as `--no-r`.
pub(super) fn clears_repo(word: &[u8]) -> bool {
    word.len() >= b"--no-r".len() && b"--no-repo".starts_with(word)
}

/// Whether `word` is an abbreviation of `--repo=<value>` (`--r=…`, `--re=…`, `--rep=…`),
/// which Git reads as `--repo=` or refuses as ambiguous while `repository` leaves it unread
/// (S13).
fn abbreviates_repo_assignment(word: &[u8]) -> bool {
    let Some(eq) = word.iter().position(|&byte| byte == b'=') else {
        return false;
    };
    let option = &word[..eq];
    option.len() >= b"--r".len() && option != b"--repo" && b"--repo".starts_with(option)
}

/// Whether `word` is an abbreviation of `--no-dry-run` shorter than `--no-dry-run` (from
/// `--no-d` through `--no-dry-ru`). Git accepts unambiguous prefixes like `--no-dry-r` to
/// cancel `-n`, so treating them as non-plain avoids carrying forward a cancelled preview.
fn abbreviates_no_dry_run(word: &[u8]) -> bool {
    word.len() >= b"--no-d".len()
        && word.len() < b"--no-dry-run".len()
        && b"--no-dry-run".starts_with(word)
}

/// Whether `value`, immediately following `--repo`, stays consistent between Git and
/// `repository()`: `repository()` clears `--repo` on `clears_repo(value)` and presumes
/// another value after unknown dashed words without `=` or `--no-`.
fn repo_value_stays_plain(value: &[u8]) -> bool {
    !clears_repo(value)
        && (!value.starts_with(b"-")
            || value.contains(&b'=')
            || value.starts_with(b"--no-")
            || PUSH.contains(&value))
}

/// Visits every word of `push` before the first `--`, passing `--repo`'s next word as its
/// attached `Option<&[u8]>` and skipping that value from the option stream. Stops early
/// when `visit` returns `false`.
fn scan_push_options(words: &[&[u8]], mut visit: impl FnMut(&[u8], Option<&[u8]>) -> bool) -> bool {
    let mut index = 0;
    while index < words.len() {
        let word = words[index];
        if word == b"--" {
            break;
        }
        if word == b"--repo" {
            let value = words.get(index + 1).copied();
            if !visit(word, value) {
                return false;
            }
            index += if value.is_some() { 2 } else { 1 };
            continue;
        }
        if !visit(word, None) {
            return false;
        }
        index += 1;
    }
    true
}

/// Whether `words`, those after `push`'s command word, are read plainly for push retry
/// hints (`Holds/G18` entries 1–3 and 5): every dashed word before the first `--` is one
/// `PUSH` knows to take no separate value, a long option holding `=` other than a prefix
/// of `--repo=`, an attached `-o<option>=<value>`, a `--no-` negation other than an
/// abbreviation of `--no-dry-run`, or `--repo` followed by a value `repository()` reads
/// without clearing or presuming the next word. Single-dash bundles holding `=`
/// (`-nooption=value`), abbreviations (`--rep=backup`, `--dry-r`, `--no-dry-r`), and
/// ambiguous `--repo` values (`--repo --`, `--repo --no-repo`, `--repo -o`) return `false`
/// so hints fall back to `<remote>`.
pub fn push_words_read_plainly(words: &[&[u8]]) -> bool {
    scan_push_options(words, |word, repo_value| {
        if word == b"--repo" {
            return repo_value.is_some_and(repo_value_stays_plain);
        }
        if !word.starts_with(b"-") {
            return true;
        }
        let known = PUSH.contains(&word);
        let negated = word.starts_with(b"--no-") && !abbreviates_no_dry_run(word);
        let attached_long =
            word.starts_with(b"--") && word.contains(&b'=') && !abbreviates_repo_assignment(word);
        let attached_push_option = word.starts_with(b"-o") && word.contains(&b'=');
        known || negated || attached_long || attached_push_option
    })
}

/// Whether `words` (those after `push`) leave dry-run active before the first `--`: the
/// last of `-n`, `--dry-run`, and `--no-dry-run` before `--` (skipping `--repo`'s value)
/// is `-n` or `--dry-run` (`Holds/G18` entry 1).
pub fn pushes_dry_run(words: &[&[u8]]) -> bool {
    let mut dry_run = false;
    scan_push_options(words, |word, _| {
        match word {
            b"-n" | b"--dry-run" => dry_run = true,
            b"--no-dry-run" => dry_run = false,
            _ => {}
        }
        true
    });
    dry_run
}

/// Whether `words` (those after `push`) contain `-d` or `--delete` before the first `--`,
/// skipping any word immediately following an unknown dashed option (a dashed word not in
/// `PUSH`, without `=`, and not beginning `--no-`, such as `--repo`, `-o`, `-vo`,
/// `--push-option`, `--receive-pack`, `--exec`, or `--recurse-submodules`) without
/// cascading onto the word after that value (`Holds/G18`, S13).
pub fn pushes_delete(words: &[&[u8]]) -> bool {
    let mut skip_next = false;
    for &word in words {
        if skip_next {
            skip_next = false;
            continue;
        }
        if word == b"--" {
            break;
        }
        if matches!(word, b"-d" | b"--delete") {
            return true;
        }
        if word.starts_with(b"-")
            && !word.contains(&b'=')
            && !word.starts_with(b"--no-")
            && !PUSH.contains(&word)
        {
            skip_next = true;
        }
    }
    false
}
