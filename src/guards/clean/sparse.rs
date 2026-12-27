//! Sparse-checkout and on-disk `.gitignore` checks for `clean -X` (`Holds/G16`, G22, S4,
//! S5, R9).

use std::collections::{BTreeSet, HashMap};

use crate::guards::operand;

/// Under `-X` without `-x`, checks each `askable` ancestor in byte order for a tracked
/// `.gitignore` lacking a readable regular file on disk (`Holds/G16`, G22, S4, S5, R9):
/// - for an ancestor in `no_index`, root `.gitignore` first (when `root_gitignore_missing`),
///   then each proper ancestor `<dir>`, outermost first: `<dir>/.gitignore` by exact bytes
///   when `<dir>` does not differ on disk, or the first `<tracked_dir>/.gitignore` in byte
///   order matching `<dir>` without regard to ASCII case when `<dir>` differs on disk;
/// - for any other askable ancestor, each proper ancestor `<dir>`, outermost first, only
///   when `<dir>` differs on disk.
///
/// `<dir>` differs on disk when `directory_at(<dir>)` holds and, reading `<root>` and each
/// proper ancestor of `<dir>` via `names_in` at most once across the run (only when a
/// matching tracked `.gitignore` lacks a readable regular file on disk), some parent
/// directory cannot be read whole or lacks `<dir>`'s component byte for byte.
pub fn missing_gitignore<'a>(
    askable: &'a [Vec<u8>],
    no_index: &[&[u8]],
    publicly_tracked: &BTreeSet<Vec<u8>>,
    root_gitignore_missing: bool,
    mut readable_regular: impl FnMut(&[u8]) -> bool,
    mut directory_at: impl FnMut(&[u8]) -> bool,
    mut names_in: impl FnMut(&[u8]) -> Option<Vec<Vec<u8>>>,
) -> Option<(&'a [u8], Vec<u8>)> {
    let no_index: BTreeSet<&[u8]> = no_index.iter().copied().collect();
    let mut by_lower: HashMap<Vec<u8>, Vec<&[u8]>> = HashMap::new();
    for path in publicly_tracked {
        if let Some(dir) = path.strip_suffix(b"/.gitignore")
            && !dir.is_empty()
        {
            by_lower
                .entry(dir.to_ascii_lowercase())
                .or_default()
                .push(path.as_slice());
        }
    }
    let mut readable: HashMap<&[u8], bool> = HashMap::new();
    let mut differs_cache: HashMap<Vec<u8>, bool> = HashMap::new();
    let mut read_parents: HashMap<Vec<u8>, Option<BTreeSet<Vec<u8>>>> = HashMap::new();

    for ancestor in askable {
        let is_no_index = no_index.contains(ancestor.as_slice());
        if is_no_index && root_gitignore_missing {
            return Some((ancestor.as_slice(), b".gitignore".to_vec()));
        }
        for directory in operand::ancestors(ancestor) {
            let Some(candidates) = by_lower.get(&directory.to_ascii_lowercase()) else {
                continue;
            };
            let Some(first_missing) = candidates.iter().copied().find(|&ignore| {
                !*readable
                    .entry(ignore)
                    .or_insert_with(|| readable_regular(ignore))
            }) else {
                continue;
            };
            let exact = [directory, b"/.gitignore"].concat();
            if is_no_index && first_missing == exact.as_slice() {
                return Some((ancestor.as_slice(), exact));
            }
            let differs = *differs_cache.entry(directory.to_vec()).or_insert_with(|| {
                differs_on_disk(
                    directory,
                    &mut directory_at,
                    &mut names_in,
                    &mut read_parents,
                )
            });
            if differs {
                return Some((ancestor.as_slice(), first_missing.to_vec()));
            }
            if is_no_index
                && let Some(&entry) = candidates.iter().find(|&&p| p == exact.as_slice())
                && !*readable
                    .entry(entry)
                    .or_insert_with(|| readable_regular(entry))
            {
                return Some((ancestor.as_slice(), exact));
            }
        }
    }
    None
}

fn differs_on_disk(
    directory: &[u8],
    directory_at: &mut impl FnMut(&[u8]) -> bool,
    names_in: &mut impl FnMut(&[u8]) -> Option<Vec<Vec<u8>>>,
    read_parents: &mut HashMap<Vec<u8>, Option<BTreeSet<Vec<u8>>>>,
) -> bool {
    if !directory_at(directory) {
        return false;
    }
    let mut parent_end = 0;
    loop {
        let parent = if parent_end == 0 {
            &b""[..]
        } else {
            &directory[..parent_end - 1]
        };
        let rest = &directory[parent_end..];
        let next_slash = rest.iter().position(|&b| b == b'/');
        let component = next_slash.map_or(rest, |at| &rest[..at]);
        let entries = read_parents
            .entry(parent.to_vec())
            .or_insert_with(|| names_in(parent).map(|names| names.into_iter().collect()));
        if !entries
            .as_ref()
            .is_some_and(|names| names.contains(component))
        {
            return true;
        }
        match next_slash {
            Some(at) => parent_end += at + 1,
            None => return false,
        }
    }
}
