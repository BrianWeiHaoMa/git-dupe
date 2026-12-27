use super::*;

fn words(words: &[&str]) -> Vec<Vec<u8>> {
    words.iter().map(|word| word.as_bytes().to_vec()).collect()
}

fn cloned<'w>(url: &'w str, branch: Option<&'w str>) -> Asked<'w> {
    Asked::Clone {
        url: url.as_bytes(),
        branch: branch.map(str::as_bytes),
    }
}

#[test]
fn clone_reads_one_url_and_one_branch() {
    assert_eq!(read(&words(&["u"])), cloned("u", None));
    assert_eq!(read(&words(&["u", "-b", "x"])), cloned("u", Some("x")));
    assert_eq!(read(&words(&["-b", "x", "u"])), cloned("u", Some("x")));
    assert_eq!(read(&words(&["--", "u"])), cloned("u", None));
    assert_eq!(read(&words(&["u", "--"])), cloned("u", None));
    assert_eq!(
        read(&words(&["-b", "x", "--", "u"])),
        cloned("u", Some("x"))
    );
    assert_eq!(read(&words(&["./-x"])), cloned("./-x", None));
    assert_eq!(read(&words(&["x=y"])), cloned("x=y", None));
    assert_eq!(read(&words(&[""])), cloned("", None));
    // The last branch given stands.
    assert_eq!(
        read(&words(&["-b", "x", "u", "-b", "feature/y"])),
        cloned("u", Some("feature/y"))
    );
    let not_utf8 = [b"caf\xe9".to_vec(), b"-b".to_vec(), b"\xff".to_vec()];
    assert_eq!(
        read(&not_utf8),
        Asked::Clone {
            url: &b"caf\xe9"[..],
            branch: Some(&b"\xff"[..]),
        }
    );
}

#[test]
fn any_other_word_is_a_misuse() {
    for (misuse, fault) in [
        (&[][..], NO_URL),
        (&["--"], NO_URL),
        (&["-b", "x"], NO_URL),
        (&["u", "extra"], AN_OPERAND),
        (&["u", "--", "extra"], AN_OPERAND),
        (&["--", "u", "extra"], AN_OPERAND),
        (&["--depth", "1", "u"], AN_OPTION),
        (&["u", "--depth=1"], AN_OPTION),
        (&["--branch", "x", "u"], AN_OPTION),
        (&["--branch=x", "u"], AN_OPTION),
        (&["-bx", "u"], AN_OPTION),
        (&["-q", "u"], AN_OPTION),
        (&["-", "u"], AN_OPTION),
        (&["u", "-b"], NO_BRANCH),
        (&["-b"], NO_BRANCH),
        // A word Git would read as an option of its own.
        (&["--", "-x"], DASHED_URL),
        (&["--", "--upload-pack=x"], DASHED_URL),
        (&["u", "-b", "--list"], DASHED_BRANCH),
        (&["-b", "--", "u"], DASHED_BRANCH),
        (&["-b", "-", "u"], DASHED_BRANCH),
    ] {
        assert_eq!(read(&words(misuse)), Asked::Misused(fault), "{misuse:?}");
    }
}

#[test]
fn a_help_request_anywhere_before_the_end_of_options_decides() {
    for request in [
        &["-h"][..],
        &["--help"],
        &["u", "-h"],
        &["-b", "-h"],
        &["--depth", "1", "--help"],
        &["u", "extra", "-h", "--", "y"],
    ] {
        assert_eq!(read(&words(request)), Asked::Help, "{request:?}");
    }
    assert_eq!(read(&words(&["--", "-h"])), Asked::Misused(DASHED_URL));
}

#[test]
fn each_warning_names_its_path_and_the_command_that_writes_the_private_version() {
    let lines = [
        obstructed(b"notes", Standing::File, false, None, false),
        obstructed(b"lnk", Standing::SymbolicLink, false, None, false),
        kept(b".env.local", &Kept::Differs, false, None, false),
        kept(b"conf", &Kept::Directory, false, None, false),
        kept(
            b"lnk/a",
            &Kept::BeyondALink(b"lnk".to_vec()),
            false,
            None,
            false,
        ),
    ];
    let named = [&b"notes"[..], b"lnk", b".env.local", b"conf", b"lnk"];
    for (line, path) in lines.iter().zip(named) {
        let restore = [&b"'git dupe restore -- "[..], path, b"'"].concat();
        assert!(holds(line, &restore), "{line:?}");
    }
    for (index, line) in lines.iter().enumerate() {
        assert!(lines[..index].iter().all(|earlier| earlier != line));
    }
    // The file kept as it was is kept by committing that one path.
    assert!(holds(
        &lines[2],
        b"'git dupe commit -- .env.local' run from the root"
    ));
    // With `GIT_ICASE_PATHSPECS` active, pathspec commands neutralize it while `show`
    // needs no override.
    let icase = kept(b"notes", &Kept::Differs, false, None, true);
    assert!(holds(
        &icase,
        b"'GIT_ICASE_PATHSPECS=0 git dupe commit -- notes' run from the root"
    ));
    assert!(holds(
        &icase,
        b"'GIT_ICASE_PATHSPECS=0 git dupe restore -- notes' run from the root"
    ));
}

#[test]
fn no_warning_offers_a_restore_where_the_project_tracks_a_path_at_or_below_it() {
    let lines = [
        obstructed(b"notes", Standing::File, true, None, false),
        obstructed(b"lnk", Standing::SymbolicLink, true, None, false),
        kept(b"AGENTS.md", &Kept::Differs, true, None, false),
        kept(b"conf", &Kept::Directory, true, None, false),
        kept(
            b"lnk/a",
            &Kept::BeyondALink(b"lnk".to_vec()),
            true,
            None,
            false,
        ),
        unwritten(b"README.md"),
    ];
    for line in &lines {
        assert!(!holds(line, b"restore"), "{line:?}");
        assert!(!holds(line, b"commit"), "{line:?}");
        assert!(holds(line, b"'git dupe show HEAD:"), "{line:?}");
        assert!(holds(line, b"the project tracks"), "{line:?}");
    }
    assert!(holds(&lines[2], b"'git dupe show HEAD:AGENTS.md'"));
    assert!(holds(&lines[5], b"'git dupe show HEAD:README.md'"));
}

#[test]
fn the_shown_version_is_one_shell_word_and_no_pathspec() {
    assert_eq!(show_command(b"AGENTS.md"), b"git dupe show HEAD:AGENTS.md");
    assert_eq!(
        show_command(b"two $words/a b"),
        b"git dupe show \"HEAD:two \\$words/a b\""
    );
    assert_eq!(
        show_command(b"star*.txt"),
        b"git dupe show \"HEAD:star*.txt\""
    );
    // An obstruction above a path the project tracks names how to list what it holds.
    assert!(holds(
        &obstructed(b"two $words", Standing::File, true, None, false),
        b"'git dupe ls-files -- \"two \\$words\"' run from the root lists them"
    ));
    assert!(holds(
        &obstructed(b"notes", Standing::File, true, None, true),
        b"'GIT_ICASE_PATHSPECS=0 git dupe ls-files -- notes' run from the root lists them"
    ));
}

#[test]
fn no_branch_hint_adapts_for_another_worktree_and_keeps_bare_flow() {
    let bare = no_branch_hint(None);
    assert!(holds(&bare, b"no branch yet"));
    assert!(holds(&bare, b"'git dupe push -u origin HEAD'"));
    assert!(!holds(&bare, b"merge <name>"));

    let main = no_branch_hint(Some(&Worktree::Main));
    assert!(holds(&main, b"the main worktree"));
    assert!(holds(&main, b"no branch yet"));
    assert!(holds(
        &main,
        b"'git dupe push origin HEAD:refs/heads/<name>'"
    ));
    assert!(holds(
        &main,
        b"neither checked out nor already a branch or tag there"
    ));
    assert!(holds(
        &main,
        b"'git dupe merge <name>' (with --allow-unrelated-histories if the main worktree also committed), run in the main worktree"
    ));
    assert!(!holds(&main, b"push -u origin HEAD"));

    let linked = no_branch_hint(Some(&Worktree::Linked(b"agent".to_vec())));
    assert!(holds(&linked, b"worktree agent"));
    assert!(holds(
        &linked,
        b"'git dupe merge <name>' (with --allow-unrelated-histories if worktree agent also committed), run in worktree agent"
    ));
}

#[test]
fn nested_checkout_warnings_offer_read_only_show_and_never_restore_or_commit() {
    let dir = nested_checkout(b"vendor");
    assert!(holds(&dir, b"vendor"));
    assert!(holds(&dir, b"another Git repository's working tree"));
    assert!(holds(&dir, b".git/info/exclude"));
    assert!(holds(&dir, b"stage"));
    assert!(!holds(&dir, b"restore") && !holds(&dir, b"commit"));

    let lines = [
        obstructed(b"vendor/sub", Standing::File, false, Some(b"vendor"), false),
        obstructed(
            b"vendor/lnk",
            Standing::SymbolicLink,
            false,
            Some(b"vendor"),
            false,
        ),
        kept(
            b"vendor/preferences",
            &Kept::Differs,
            false,
            Some(b"vendor"),
            false,
        ),
        kept(
            b"vendor/conf",
            &Kept::Directory,
            false,
            Some(b"vendor"),
            false,
        ),
        kept(
            b"vendor/lnk/a",
            &Kept::BeyondALink(b"vendor/lnk".to_vec()),
            false,
            Some(b"vendor"),
            false,
        ),
    ];
    for line in &lines {
        assert!(!holds(line, b"restore"), "{line:?}");
        assert!(!holds(line, b"commit"), "{line:?}");
        assert!(holds(line, b"vendor"), "{line:?}");
        assert!(holds(line, b"'git dupe show HEAD:"), "{line:?}");
    }
    assert!(holds(
        &lines[0],
        b"'git dupe ls-files -- vendor/sub' run from the root lists them"
    ));
    assert!(holds(&lines[2], b"'git dupe show HEAD:vendor/preferences'"));
    assert!(holds(&lines[3], b"'git dupe show HEAD:vendor/conf'"));
    assert!(holds(&lines[4], b"'git dupe show HEAD:vendor/lnk/a'"));

    let icase_obs = obstructed(b"vendor/sub", Standing::File, false, Some(b"vendor"), true);
    assert!(holds(
        &icase_obs,
        b"'GIT_ICASE_PATHSPECS=0 git dupe ls-files -- vendor/sub'"
    ));
}

#[test]
fn unreadable_gitdupe_warnings_withhold_commit_warn_of_public_staging_and_preserve_move_aside() {
    let utf16 = b"it begins with a UTF-16 byte order mark; save it as UTF-8".to_vec();

    // Differing UTF-16 file on disk: no commit, exposure warning, UTF-8 + show + qualified restore.
    let differing = unreadable_gitdupe(
        &UnreadableGitdupe {
            cause: utf16.clone(),
            kept_on_disk: Some(GitdupeKind::File),
            after_checkout: GitdupeKind::File,
            in_head: true,
        },
        Some(&Kept::Differs),
        false,
    );
    assert!(!holds(&differing, b"commit"), "{differing:?}");
    assert!(holds(&differing, b"public Git can stage returned files"));
    assert!(holds(&differing, b"'git dupe status'"));
    assert!(holds(&differing, b"save .gitdupe as UTF-8"));
    assert!(holds(&differing, b"'git dupe show HEAD:.gitdupe'"));
    assert!(holds(&differing, b"if it is a readable UTF-8 file"));
    assert!(holds(
        &differing,
        b"'git dupe restore -- .gitdupe' run from the root"
    ));

    // Active GIT_ICASE_PATHSPECS is neutralized on the offered restore, not on show.
    let differing_icase = unreadable_gitdupe(
        &UnreadableGitdupe {
            cause: utf16.clone(),
            kept_on_disk: Some(GitdupeKind::File),
            after_checkout: GitdupeKind::File,
            in_head: true,
        },
        Some(&Kept::Differs),
        true,
    );
    assert!(holds(
        &differing_icase,
        b"'GIT_ICASE_PATHSPECS=0 git dupe restore -- .gitdupe'"
    ));
    assert!(holds(&differing_icase, b"'git dupe show HEAD:.gitdupe'"));

    // Identical UTF-16 file matching HEAD:.gitdupe (not in `kept`): still warns without commit.
    let identical = unreadable_gitdupe(
        &UnreadableGitdupe {
            cause: utf16.clone(),
            kept_on_disk: Some(GitdupeKind::File),
            after_checkout: GitdupeKind::File,
            in_head: true,
        },
        None,
        false,
    );
    assert!(!holds(&identical, b"commit"), "{identical:?}");
    assert!(!holds(&identical, b"restore"), "{identical:?}");
    assert!(holds(&identical, b"public Git can stage returned files"));
    assert!(holds(&identical, b"save .gitdupe as UTF-8"));
    assert!(holds(&identical, b"'git dupe show HEAD:.gitdupe'"));
    assert!(holds(&identical, b"'git dupe status'"));

    // Populated directory at `.gitdupe`: preserves "move it aside" before qualified restore.
    let dir = unreadable_gitdupe(
        &UnreadableGitdupe {
            cause: b"Is a directory".to_vec(),
            kept_on_disk: Some(GitdupeKind::Directory),
            after_checkout: GitdupeKind::Directory,
            in_head: true,
        },
        Some(&Kept::Directory),
        true,
    );
    assert!(!holds(&dir, b"commit"), "{dir:?}");
    assert!(holds(&dir, b"public Git can stage returned files"));
    assert!(holds(&dir, b"'git dupe show HEAD:.gitdupe'"));
    assert!(holds(&dir, b"if it is a readable UTF-8 file"));
    assert!(holds(
        &dir,
        b"move it aside, then 'GIT_ICASE_PATHSPECS=0 git dupe restore -- .gitdupe'"
    ));

    // Unreadable symlink at `.gitdupe`: preserves "move the link aside" before restore.
    let link = unreadable_gitdupe(
        &UnreadableGitdupe {
            cause: b"No such file or directory".to_vec(),
            kept_on_disk: Some(GitdupeKind::SymbolicLink),
            after_checkout: GitdupeKind::SymbolicLink,
            in_head: true,
        },
        Some(&Kept::Differs),
        false,
    );
    assert!(!holds(&link, b"commit"), "{link:?}");
    assert!(holds(&link, b"public Git can stage returned files"));
    assert!(holds(
        &link,
        b"move the link aside, then 'git dupe restore -- .gitdupe'"
    ));

    // Newly checked-out symlink pointing to an unreadable target guides saving its target.
    let written_link = unreadable_gitdupe(
        &UnreadableGitdupe {
            cause: utf16,
            kept_on_disk: None,
            after_checkout: GitdupeKind::SymbolicLink,
            in_head: true,
        },
        None,
        false,
    );
    assert!(!holds(&written_link, b"commit"), "{written_link:?}");
    assert!(holds(&written_link, b"save its target as UTF-8"));
    assert!(holds(&written_link, b"'git dupe show HEAD:.gitdupe'"));
}

fn holds(line: &[u8], part: &[u8]) -> bool {
    line.windows(part.len()).any(|window| window == part)
}
