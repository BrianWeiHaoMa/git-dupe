//! Which directories one pattern may stand for, decided over trees described here.

use super::super::{spared as collapse, wholly_spared};
use super::{paths, set};
use std::collections::BTreeSet;

/// `wholly_spared` over a tree described by the entries of each directory that can be read,
/// in which `held` are the entries that stand or may. The root, unless it is described, holds
/// what the spared paths lie in.
fn whole(spared: &[&str], tree: &[(&str, &[&str])], held: &[&str]) -> BTreeSet<Vec<u8>> {
    let names = |directory: &[u8]| {
        let found = tree.iter().find(|(path, _)| path.as_bytes() == directory);
        let first = |path: &&str| path.split('/').next().unwrap().as_bytes().to_vec();
        match found {
            None if directory.is_empty() => {
                let names: BTreeSet<_> = spared.iter().map(first).collect();
                Some(names.into_iter().collect())
            }
            found => Some(paths(found?.1)),
        }
    };
    let may_hold = |directory: &[u8], name: &[u8]| {
        let entry = [directory, b"/", name].concat();
        held.iter().any(|path| path.as_bytes() == entry)
    };
    wholly_spared(&paths(spared), names, may_hold)
}

#[test]
fn a_directory_is_wholly_spared_where_every_entry_is_a_spared_path_or_such_a_directory() {
    let spared = ["a/b/c.md", "a/b/d.md", "a/e", "f/g.md", "top.md"];
    let tree: &[(&str, &[&str])] = &[
        ("a", &["b", "e"]),
        ("a/b", &["c.md", "d.md"]),
        ("f", &["g.md", "stray.md"]),
    ];
    assert_eq!(whole(&spared, tree, &[]), set(&["a", "a/b"]));
    // What stands at a spared path is not asked: `a/e` may be a directory of anything.
    let collapsed = collapse(&paths(&spared), &whole(&spared, tree, &[]));
    assert_eq!(collapsed, paths(&["a", "f/g.md", "top.md"]));
}

#[test]
fn a_directory_with_an_entry_that_is_neither_keeps_itself_and_each_above_it_from_being_whole() {
    let spared = ["a/b/c.md", "a/e/f.md"];
    for (b, stands) in [
        // A stray file, the same name in another case, and a directory that no spared path
        // lies in, which may be empty.
        (&["c.md", "stray.md"][..], &["b", "e"][..]),
        (&["C.md"], &["b", "e"]),
        (&["c.md", "empty"], &["b", "e"]),
        // A name that begins as a spared path does.
        (&["c.md", "c"], &["b", "e"]),
        // Nothing at the spared path, and an empty directory above it.
        (&[], &["b", "e"]),
    ] {
        let tree: &[(&str, &[&str])] = &[("a", stands), ("a/b", b), ("a/e", &["f.md"])];
        assert_eq!(whole(&spared, tree, &[]), set(&["a/e"]), "{b:?}");
    }
    // `a/b` is no directory, a symbolic link included, or cannot be read.
    let tree: &[(&str, &[&str])] = &[("a", &["b", "e"]), ("a/e", &["f.md"])];
    assert_eq!(whole(&spared, tree, &[]), set(&["a/e"]));
    // Nothing stands at `a/b`.
    let tree: &[(&str, &[&str])] = &[("a", &["e"]), ("a/e", &["f.md"])];
    assert_eq!(whole(&spared, tree, &[]), set(&["a", "a/e"]));
}

#[test]
fn a_directory_of_which_git_would_say_something_is_not_wholly_spared_nor_any_above_it() {
    let spared = ["a/b/.gitignore", "a/b/c.md", "a/e/f", "a/g/h.md"];
    let tree: &[(&str, &[&str])] = &[
        ("a", &["b", "e", "g"]),
        ("a/b", &[".gitignore", "c.md"]),
        ("a/e", &["f"]),
        ("a/g", &["h.md"]),
    ];
    let every = set(&["a", "a/b", "a/e", "a/g"]);
    assert_eq!(whole(&spared, tree, &[]), every);
    assert_eq!(
        whole(&spared, tree, &["a/b/.gitignore"]),
        set(&["a/e", "a/g"])
    );
    // `a/g` can be listed and not searched, so its `.gitignore` is no name listed in it.
    assert_eq!(
        whole(&spared, tree, &["a/g/.gitignore"]),
        set(&["a/b", "a/e"])
    );
    // The spared directory `a/e/f` is a repository.
    assert_eq!(whole(&spared, tree, &["a/e/f/.git"]), set(&["a/b", "a/g"]));
}

#[test]
fn a_directory_beside_its_name_in_another_case_is_not_wholly_spared_nor_any_below_it() {
    let spared = ["a/b/c.md", "d/e.md"];
    let ab: &[(&str, &[&str])] = &[("a", &["b"]), ("a/b", &["c.md"]), ("d", &["e.md"])];
    let every = set(&["a", "a/b", "d"]);
    let with = |more: (&'static str, &'static [&'static str])| {
        let tree: Vec<_> = [more].into_iter().chain(ab.iter().copied()).collect();
        whole(&spared, &tree, &[])
    };
    assert_eq!(with(("", &["a", "d", "ab", "D.md"])), every);
    assert_eq!(with(("", &["a", "A", "d"])), set(&["d"]));
    assert_eq!(with(("a", &["b", "B"])), set(&["d"]));
    // On a volume that equates the two, the directory may stand in another case itself.
    assert_eq!(with(("", &["A", "d"])), every);
    // Git folds ASCII letters alone.
    assert_eq!(
        whole(
            &["\u{e9}/a.md"],
            &[("", &["\u{e9}", "\u{c9}"]), ("\u{e9}", &["a.md"])],
            &[]
        ),
        set(&["\u{e9}"])
    );
    // What stands beside `a` and `d` is not known.
    let unread = |directory: &[u8]| match directory {
        b"a" => Some(paths(&["b"])),
        b"a/b" => Some(paths(&["c.md"])),
        _ => None,
    };
    assert_eq!(
        wholly_spared(&paths(&spared), unread, |_, _| false),
        set(&[])
    );
}

#[test]
fn only_the_root_and_the_directories_above_a_spared_path_are_read_each_once() {
    let read = std::cell::RefCell::new(Vec::new());
    let names = |directory: &[u8]| {
        read.borrow_mut().push(directory.to_vec());
        Some(paths(&["c.md", "other"]))
    };
    let spared = paths(&["a/b/c.md", "a/b/d.md", "a/c.md", "e", "top.md"]);
    wholly_spared(&spared, names, |_, _| false);
    assert_eq!(read.into_inner(), paths(&["", "a", "a/b"]));
}
