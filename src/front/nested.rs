//! Refusing `hide` and `add` operands strictly below a nested repository (G11, G13).
//!
//! A nested repository is a directory holding a `.git` entry of any kind, as G12 and G16
//! count one, whether or not Git would open it. Proper ancestors of each operand below
//! the root are checked outermost first by `lstat`, stopping at any non-directory or
//! symbolic link so `<symlink>/.git` is never followed. When one is found, one public
//! `ls-files --stage` query over that outermost directory tells a `160000` public
//! submodule gitlink apart from a publicly tracked file or tree and from an untracked
//! nested repository, so git-dupe never offers attaching inside a submodule (G4, N10) or
//! a publicly tracked path.

use std::collections::HashMap;
use std::path::Path;

use super::outcome::{self, Outcome};
use crate::guards::operand;
use crate::guards::quoted::quoted;
use crate::keeper::{self, PublicStaged};
use crate::runner::locate::{self, Workspace};

/// What the public index and disk entry say of the outermost nested repository above an
/// operand.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// A `160000` gitlink entry in the public index: a public submodule checkout.
    Submodule,
    /// Not a `160000` gitlink, yet the public index tracks the path itself (for example a
    /// `100644` file replaced on disk by a nested repository) or a path below it.
    Tracked,
    /// Untracked in the public index. `attachable` is true only when `<nested>/.git` is a
    /// directory by `lstat`, since G4 refuses `git dupe init` in a main worktree whose
    /// `.git` entry is not a directory (such as `--separate-git-dir` or a broken `.git`).
    Untracked { attachable: bool },
}

/// What `lstat` found at a proper ancestor below the root.
#[derive(Clone, Copy)]
enum Ancestor {
    /// Absent, a file, or a symbolic link / junction: never descend past it.
    NotDirectory,
    /// A directory with no `.git` entry.
    Directory,
    /// A directory holding a `.git` entry of any kind.
    NestedRepository,
}

/// Refuses, exit 128, changing nothing, if any operand in `paths` lies strictly below a
/// directory holding a `.git` entry, naming the outermost such directory and
/// distinguishing a public submodule checkout from a publicly tracked path and from an
/// untracked nested repository.
pub fn check(workspace: &Workspace, paths: &[Vec<u8>]) -> Option<Outcome> {
    let (operand, nested) = first_inside(workspace.root(), paths)?;
    let staged = match keeper::publicly_tracked_staged(workspace, std::slice::from_ref(&nested)) {
        Ok(staged) => staged,
        Err(failed) => return Some(outcome::failed(failed)),
    };
    let git_dir = locate::directory_at(workspace.root(), &[&nested[..], b"/.git"].concat());
    let kind = classify(&nested, &staged, git_dir);
    Some(outcome::refuse(&line(operand, &nested, kind)))
}

/// Whether `check` refuses `path`: it lies strictly below a directory holding a `.git`
/// entry.
pub fn inside(root: &Path, path: &[u8]) -> bool {
    first_inside(root, &[path.to_vec()]).is_some()
}

/// The first operand in `paths` that lies strictly below a nested repository under `root`,
/// together with its outermost proper ancestor holding a `.git` entry.
fn first_inside<'p>(root: &Path, paths: &'p [Vec<u8>]) -> Option<(&'p [u8], Vec<u8>)> {
    let mut known: HashMap<Vec<u8>, Ancestor> = HashMap::new();
    for path in paths {
        for ancestor in operand::ancestors(path) {
            let kind = *known.entry(ancestor.to_vec()).or_insert_with(|| {
                if !locate::directory_at(root, ancestor) {
                    Ancestor::NotDirectory
                } else if locate::nested_repository_at(root, ancestor) {
                    Ancestor::NestedRepository
                } else {
                    Ancestor::Directory
                }
            });
            match kind {
                Ancestor::NotDirectory => break,
                Ancestor::Directory => {}
                Ancestor::NestedRepository => return Some((path.as_slice(), ancestor.to_vec())),
            }
        }
    }
    None
}

fn classify(nested: &[u8], staged: &PublicStaged, git_is_dir: bool) -> Kind {
    if staged.submodules.contains(nested) {
        Kind::Submodule
    } else if operand::any_at_or_below(&staged.paths, nested) {
        Kind::Tracked
    } else {
        Kind::Untracked {
            attachable: git_is_dir,
        }
    }
}

fn one_line(path: &[u8]) -> Vec<u8> {
    if path.contains(&b'\n') {
        quoted(path)
    } else {
        path.to_vec()
    }
}

fn line(operand: &[u8], nested: &[u8], kind: Kind) -> Vec<u8> {
    let operand = one_line(operand);
    let nested = one_line(nested);
    match kind {
        Kind::Submodule => [
            &operand[..],
            b" lies inside the submodule ",
            &nested,
            b"; git-dupe cannot hide or version paths inside a submodule checkout, \
              and does not attach inside one",
        ]
        .concat(),
        Kind::Tracked => [
            &operand[..],
            b" lies inside the nested repository ",
            &nested,
            b", which the project's Git tracks; git-dupe cannot hide or version paths \
              inside a nested repository",
        ]
        .concat(),
        Kind::Untracked { attachable: true } => [
            &operand[..],
            b" lies inside the nested repository ",
            &nested,
            b"; git-dupe cannot hide or version paths inside it from this workspace; \
              attach git-dupe inside ",
            &nested,
            b" with 'git dupe init' there, or hide ",
            &nested,
            b" itself",
        ]
        .concat(),
        Kind::Untracked { attachable: false } => [
            &operand[..],
            b" lies inside the nested repository ",
            &nested,
            b"; git-dupe cannot hide or version paths inside it from this workspace; \
              hide ",
            &nested,
            b" itself, or manage files inside ",
            &nested,
            b" from that repository",
        ]
        .concat(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;
    use std::fs;
    use std::path::PathBuf;

    struct Scratch(PathBuf);

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn set(paths: &[&[u8]]) -> BTreeSet<Vec<u8>> {
        paths.iter().map(|path| path.to_vec()).collect()
    }

    #[test]
    fn first_inside_picks_outermost_and_never_follows_symlinks_or_blocks_the_repo_itself() {
        let scratch =
            Scratch(std::env::temp_dir().join(format!("git-dupe-nested-{}", std::process::id())));
        let _ = fs::remove_dir_all(&scratch.0);
        let root = scratch.0.join("root");
        fs::create_dir_all(root.join("vendor/sub/inner")).unwrap();
        fs::write(
            root.join("vendor/sub/.git"),
            b"gitdir: ../../.git/modules/sub\n",
        )
        .unwrap();
        fs::create_dir(root.join("vendor/sub/inner/.git")).unwrap();
        fs::create_dir_all(root.join("ok_dir")).unwrap();
        fs::write(root.join("file"), b"x").unwrap();

        let target = scratch.0.join("elsewhere");
        fs::create_dir_all(target.join(".git")).unwrap();
        crate::links_and_modes::symlink(&target, root.join("link")).unwrap();

        // Outermost nested repository wins, even for a missing path below an inner one.
        assert_eq!(
            first_inside(
                &root,
                &[b"ok_dir".to_vec(), b"vendor/sub/inner/missing".to_vec()]
            ),
            Some((&b"vendor/sub/inner/missing"[..], b"vendor/sub".to_vec()))
        );
        // The nested repository directory itself is not strictly below one.
        assert_eq!(first_inside(&root, &[b"vendor/sub".to_vec()]), None);
        // A symlink pointing to a directory holding `.git` is never followed.
        assert_eq!(first_inside(&root, &[b"link/drafts".to_vec()]), None);
        // A regular file ancestor stops traversal cleanly.
        assert_eq!(first_inside(&root, &[b"file/child".to_vec()]), None);
    }

    #[test]
    fn classify_distinguishes_submodule_tracked_and_untracked() {
        let submodule = PublicStaged {
            paths: set(&[b"vendor/sub"]),
            submodules: set(&[b"vendor/sub"]),
        };
        assert_eq!(classify(b"vendor/sub", &submodule, false), Kind::Submodule);

        let replaced_file = PublicStaged {
            paths: set(&[b"vendor/sub"]),
            submodules: BTreeSet::new(),
        };
        assert_eq!(classify(b"vendor/sub", &replaced_file, true), Kind::Tracked);

        let tracked_child = PublicStaged {
            paths: set(&[b"vendor/sub/a.txt"]),
            submodules: BTreeSet::new(),
        };
        assert_eq!(classify(b"vendor/sub", &tracked_child, true), Kind::Tracked);

        let untracked = PublicStaged::default();
        assert_eq!(
            classify(b"vendor/sub", &untracked, true),
            Kind::Untracked { attachable: true }
        );
        assert_eq!(
            classify(b"vendor/sub", &untracked, false),
            Kind::Untracked { attachable: false }
        );
    }

    #[test]
    fn wording_offers_attachment_only_for_untracked_nested_repositories() {
        let holds = |haystack: &[u8], needle: &[u8]| {
            haystack
                .windows(needle.len())
                .any(|window| window == needle)
        };
        let sub = line(b"vendor/sub/drafts", b"vendor/sub", Kind::Submodule);
        assert!(holds(&sub, b"submodule vendor/sub"));
        assert!(!holds(&sub, b"git dupe init"));
        assert!(!sub.contains(&b'\n'));

        let tracked = line(b"vendor/sub/drafts", b"vendor/sub", Kind::Tracked);
        assert!(!holds(&tracked, b"submodule"));
        assert!(holds(&tracked, b"project's Git tracks"));
        assert!(!holds(&tracked, b"git dupe init"));
        assert!(!tracked.contains(&b'\n'));

        let untracked = line(
            b"vendor/sub/drafts",
            b"vendor/sub",
            Kind::Untracked { attachable: true },
        );
        assert!(!holds(&untracked, b"submodule"));
        assert!(holds(&untracked, b"git dupe init"));
        assert!(holds(&untracked, b"hide vendor/sub itself"));
        assert!(!untracked.contains(&b'\n'));

        let separate = line(
            b"vendor/sub/drafts",
            b"vendor/sub",
            Kind::Untracked { attachable: false },
        );
        assert!(!holds(&separate, b"submodule"));
        assert!(!holds(&separate, b"git dupe init"));
        assert!(holds(&separate, b"hide vendor/sub itself"));
        assert!(!separate.contains(&b'\n'));

        let newline = line(
            b"vendor/sub/a\nb",
            b"vendor/sub",
            Kind::Untracked { attachable: true },
        );
        assert!(!newline.contains(&b'\n'));
        assert!(holds(&newline, b"\"vendor/sub/a\\nb\""));
    }
}
