use super::*;

/// A directory of the test's own below the system's temporary one, removed after.
struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn leaving(private_directory: PathBuf, refused: Option<usize>) -> Leaving {
    Leaving {
        unlisted: None,
        removed: Answered {
            warnings: Vec::new(),
            visible: 0,
            refused,
            killed: None,
        },
        private_directory,
    }
}

#[test]
fn nothing_is_removed_while_what_public_git_sees_is_unknown() {
    let scratch =
        Scratch(std::env::temp_dir().join(format!("git-dupe-detach-{}", std::process::id())));
    let private = scratch.0.join("dupe");
    fs::create_dir_all(private.join("objects")).unwrap();
    assert!(matches!(
        leaving(private.clone(), Some(3)).remove(),
        Err(NotRemoved::TooLong(3))
    ));
    assert!(private.join("objects").is_dir());
    let mut killed = leaving(private.clone(), None);
    killed.removed.killed = Some(Failed::Exited(End::Signal(15)));
    assert!(matches!(
        killed.remove(),
        Err(NotRemoved::Killed(Failed::Exited(End::Signal(15))))
    ));
    assert!(private.join("objects").is_dir());

    assert!(leaving(private.clone(), None).remove().is_ok());
    assert!(!private.exists());
    // A removal that fails names the path it was asked to remove.
    match leaving(private.clone(), None).remove() {
        Err(NotRemoved::Failed(path, _)) => assert_eq!(path, private),
        _ => panic!("removing nothing succeeded"),
    }
    assert!(scratch.0.is_dir());
}

#[test]
fn valid_stash_hashes_accepts_empty_sha1_and_sha256_and_rejects_malformed() {
    let sha1 = "0123456789abcdef0123456789abcdef01234567";
    let sha256 = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
    assert!(valid_stash_hashes(b""));
    assert!(valid_stash_hashes(format!("{sha1}\n").as_bytes()));
    assert!(valid_stash_hashes(format!("{sha256}\n").as_bytes()));
    assert!(valid_stash_hashes(format!("{sha1}\n{sha256}\n").as_bytes()));
    // UTF-16LE encoded hash (interleaved NUL bytes), uppercase, wrong length, missing
    // trailing newline, blank lines, and signature lines are all rejected.
    let mut utf16le = Vec::new();
    for &byte in sha1.as_bytes() {
        utf16le.push(byte);
        utf16le.push(0);
    }
    utf16le.extend_from_slice(b"\n\0");
    assert!(!valid_stash_hashes(&utf16le));
    for bad in [
        sha1.as_bytes(),
        b"\n",
        format!("{sha1}\n\n").as_bytes(),
        format!("\n{sha1}\n").as_bytes(),
        format!("{}\n", sha1.to_uppercase()).as_bytes(),
        format!("{}0\n", &sha1[..38]).as_bytes(),
        format!("{sha1}0\n").as_bytes(),
        format!("{sha256}0\n").as_bytes(),
        format!("{}g\n", &sha1[..39]).as_bytes(),
        format!("{sha1}\r\n").as_bytes(),
        b"gpg: Good signature\n",
        format!("gpg: Good signature\n{sha1}\n").as_bytes(),
    ] {
        assert!(!valid_stash_hashes(bad), "{}", bad.escape_ascii());
    }
}

#[test]
fn rebase_autostash_stands_distinguishes_merge_apply_am_and_corrupt_entries() {
    let scratch = Scratch(
        std::env::temp_dir().join(format!("git-dupe-rebase-autostash-{}", std::process::id())),
    );
    let private = scratch.0.join("dupe");
    fs::create_dir_all(&private).unwrap();

    // Clean repo: no rebase autostash.
    assert!(matches!(rebase_autostash_stands(&private), Ok(false)));

    // `rebase-merge` without `autostash` (paused rebase without autostash): not refused.
    fs::create_dir(private.join("rebase-merge")).unwrap();
    assert!(matches!(rebase_autostash_stands(&private), Ok(false)));

    // `rebase-merge/autostash` regular file: pending!
    fs::write(private.join("rebase-merge/autostash"), b"0123456789\n").unwrap();
    assert!(matches!(rebase_autostash_stands(&private), Ok(true)));

    // Non-regular entry at `rebase-merge/autostash` (directory): unreadable error!
    fs::remove_file(private.join("rebase-merge/autostash")).unwrap();
    fs::create_dir(private.join("rebase-merge/autostash")).unwrap();
    assert!(rebase_autostash_stands(&private).is_err());
    fs::remove_dir_all(private.join("rebase-merge")).unwrap();

    // `rebase-apply` for `am` (`applying`, no `rebasing`), even with an `autostash`
    // file present: not a rebase, not refused.
    fs::create_dir(private.join("rebase-apply")).unwrap();
    fs::write(private.join("rebase-apply/applying"), b"").unwrap();
    fs::write(private.join("rebase-apply/autostash"), b"0123456789\n").unwrap();
    assert!(matches!(rebase_autostash_stands(&private), Ok(false)));

    // `rebase-apply` for `--apply` rebase (`rebasing` + `autostash`): pending!
    fs::remove_file(private.join("rebase-apply/applying")).unwrap();
    fs::write(private.join("rebase-apply/rebasing"), b"").unwrap();
    assert!(matches!(rebase_autostash_stands(&private), Ok(true)));

    // `rebase-apply` for `--apply` rebase without `autostash`: not refused.
    fs::remove_file(private.join("rebase-apply/autostash")).unwrap();
    assert!(matches!(rebase_autostash_stands(&private), Ok(false)));

    // Non-regular `rebase-apply/autostash` while `rebasing` stands: unreadable error!
    fs::create_dir(private.join("rebase-apply/autostash")).unwrap();
    assert!(rebase_autostash_stands(&private).is_err());
    fs::remove_dir_all(private.join("rebase-apply")).unwrap();
}

#[test]
fn merge_autostash_recognizes_disk_file_and_rejects_non_regular_entry() {
    let scratch = Scratch(
        std::env::temp_dir().join(format!("git-dupe-merge-autostash-{}", std::process::id())),
    );
    let root = scratch.0.join("root");
    let private = root.join(".git/dupe");
    fs::create_dir_all(&private).unwrap();
    let against = Against::Private {
        git_directory: &private,
        root: &root,
    };

    // Regular file on disk: Present without needing Git.
    fs::write(private.join("MERGE_AUTOSTASH"), b"0123456789\n").unwrap();
    assert!(matches!(merge_autostash(against), MergeAutostash::Present));

    // Directory at `MERGE_AUTOSTASH`: Failed(Path(..)) rather than Absent.
    fs::remove_file(private.join("MERGE_AUTOSTASH")).unwrap();
    fs::create_dir(private.join("MERGE_AUTOSTASH")).unwrap();
    assert!(matches!(
        merge_autostash(against),
        MergeAutostash::Failed(AutostashProbeError::Path(_, _))
    ));
    fs::remove_dir_all(private.join("MERGE_AUTOSTASH")).unwrap();

    // `merge_head_stands`: false when absent, true for regular file, false for directory.
    assert!(!merge_head_stands(&private).unwrap());
    fs::write(private.join("MERGE_HEAD"), b"0123456789\n").unwrap();
    assert!(merge_head_stands(&private).unwrap());
    fs::remove_file(private.join("MERGE_HEAD")).unwrap();
    fs::create_dir(private.join("MERGE_HEAD")).unwrap();
    assert!(!merge_head_stands(&private).unwrap());
}
