//! Unit checks for paused autostash merges, completing autostash commits, and detaching
//! `checkout -m` / `switch -m` conflict hint precedence (`Holds/G19` entries 2, 6, 8).

use std::fs;
use std::path::PathBuf;

use super::*;

fn words(words: &[&str]) -> Vec<Vec<u8>> {
    words.iter().map(|word| word.as_bytes().to_vec()).collect()
}

fn decide_for(
    families: &[&'static Family],
    end: &End,
    answers: &[(Question, Answer)],
) -> (Option<&'static [u8]>, Vec<Question>) {
    let mut asked = Vec::new();
    let line = decided(families, end, |question| {
        asked.push(question);
        answers
            .iter()
            .find(|(answered, _)| *answered == question)
            .map(|(_, answer)| *answer)
            .unwrap_or_else(|| panic!("asked {question:?}"))
    });
    (line, asked)
}

#[test]
fn paused_merge_autostash_conditions_abort_on_merge_head_and_respects_quit_and_failures() {
    let merge = admitted(&words(&["merge", "--no-commit", "--autostash", "side"]));
    // Unmerged entries decide first (`AUTOSTASH`), without asking `MERGE_AUTOSTASH`.
    assert_eq!(
        decide_for(&merge, &End::Code(0), &[(Question::Unmerged, Answer::Yes)]),
        (Some(AUTOSTASH), vec![Question::Unmerged])
    );
    // Clean index + pending `MERGE_AUTOSTASH` + `MERGE_HEAD` standing: names `commit`,
    // `merge --abort`, `merge --quit`, and plain `git stash pop`.
    assert_eq!(
        decide_for(
            &merge,
            &End::Code(0),
            &[
                (Question::Unmerged, Answer::No),
                (Question::MergeAutostash, Answer::Yes),
                (Question::MergeHeadOnDisk, Answer::Yes),
            ],
        ),
        (
            Some(MERGE_AUTOSTASH_PENDING),
            vec![
                Question::Unmerged,
                Question::MergeAutostash,
                Question::MergeHeadOnDisk,
            ]
        )
    );
    // Clean index + pending `MERGE_AUTOSTASH` + no `MERGE_HEAD` (`--squash`): omits
    // `merge --abort`.
    let (line, _) = decide_for(
        &merge,
        &End::Code(0),
        &[
            (Question::Unmerged, Answer::No),
            (Question::MergeAutostash, Answer::Yes),
            (Question::MergeHeadOnDisk, Answer::No),
        ],
    );
    assert_eq!(line, Some(SQUASH_AUTOSTASH_PENDING));
    assert!(
        !str::from_utf8(SQUASH_AUTOSTASH_PENDING)
            .unwrap()
            .contains("merge --abort")
    );
    // Failed post-run state queries give no hint.
    for answers in [
        vec![(Question::Unmerged, Answer::Unanswered)],
        vec![
            (Question::Unmerged, Answer::No),
            (Question::MergeAutostash, Answer::Unanswered),
        ],
        vec![
            (Question::Unmerged, Answer::No),
            (Question::MergeAutostash, Answer::Yes),
            (Question::MergeHeadOnDisk, Answer::Unanswered),
        ],
    ] {
        assert_eq!(decide_for(&merge, &End::Code(0), &answers).0, None);
    }
    // `merge --quit` excludes both `Unmerged` and `MergeAutostashPending`.
    let quit = admitted(&words(&["merge", "--quit"]));
    assert_eq!(decide_for(&quit, &End::Code(0), &[]), (None, vec![]));
}

#[test]
fn completing_commit_autostash_gates_before_and_fires_only_when_consumed_with_conflicts() {
    let commit = words(&["commit", "--no-edit"]);
    // When no merge/squash autostash stood before the run, `CommitAutostash` is dropped
    // and exit 0 asks nothing.
    let without = before_asking(&commit, |_| panic!("read HEAD"), || false);
    assert!(
        !without
            .families
            .iter()
            .any(|family| family.trigger == Trigger::CommitAutostash)
    );
    assert_eq!(
        decide_for(&without.families, &End::Code(0), &[]),
        (None, vec![])
    );

    // When `MERGE_HEAD`/`MERGE_MSG`/`SQUASH_MSG` and `MERGE_AUTOSTASH` stood before:
    let with = before_asking(&commit, |_| panic!("read HEAD"), || true);
    assert!(
        with.families
            .iter()
            .any(|family| family.trigger == Trigger::CommitAutostash)
    );
    let rebase = Question::Stopped(A_REBASE_STOPPED);
    // Exit 0, no rebase stopped, `MERGE_AUTOSTASH` gone, unmerged entries present -> AUTOSTASH.
    assert_eq!(
        decide_for(
            &with.families,
            &End::Code(0),
            &[
                (rebase, Answer::No),
                (Question::MergeAutostash, Answer::No),
                (Question::Unmerged, Answer::Yes),
            ],
        ),
        (
            Some(AUTOSTASH),
            vec![rebase, Question::MergeAutostash, Question::Unmerged]
        )
    );
    // Clean completing commit (no unmerged entries) stays quiet.
    assert_eq!(
        decide_for(
            &with.families,
            &End::Code(0),
            &[
                (rebase, Answer::No),
                (Question::MergeAutostash, Answer::No),
                (Question::Unmerged, Answer::No),
            ],
        )
        .0,
        None
    );
    // `commit --dry-run` leaves `MERGE_AUTOSTASH` standing -> does not ask `ls-files`.
    assert_eq!(
        decide_for(
            &with.families,
            &End::Code(0),
            &[
                (rebase, Answer::No),
                (Question::MergeAutostash, Answer::Yes),
            ],
        ),
        (None, vec![rebase, Question::MergeAutostash])
    );
    // Rebase directory standing -> does not fire.
    assert_eq!(
        decide_for(&with.families, &End::Code(0), &[(rebase, Answer::Yes)]),
        (None, vec![rebase])
    );
    // Failed post-run state query -> no hint.
    for answers in [
        vec![(rebase, Answer::Unanswered)],
        vec![
            (rebase, Answer::No),
            (Question::MergeAutostash, Answer::Unanswered),
        ],
        vec![
            (rebase, Answer::No),
            (Question::MergeAutostash, Answer::No),
            (Question::Unmerged, Answer::Unanswered),
        ],
    ] {
        assert_eq!(decide_for(&with.families, &End::Code(0), &answers).0, None);
    }
    // Non-zero exits do not trigger `CommitAutostash`, leaving exit-1 and exit-128 hints intact.
    assert_eq!(
        decide_for(
            &with.families,
            &End::Code(128),
            &[(Question::Unmerged, Answer::Yes)]
        ),
        (Some(UNMERGED_CONFLICTS), vec![Question::Unmerged])
    );
}

#[test]
fn detaching_checkout_merge_prefers_conflict_hint_and_never_offers_switch_dash() {
    let line = str::from_utf8(MERGED_CHANGES_DETACHED).unwrap();
    let conditioned = line.find("where Git also kept them").unwrap();
    assert!(line.find("'git dupe add <path>'").unwrap() < conditioned);
    for later in [
        "'git dupe stash drop'",
        "'git dupe reset --hard'",
        "'git dupe stash pop --index'",
        "'git dupe stash pop --no-index'",
        "'git dupe stash apply --no-index'",
    ] {
        assert!(line.find(later).unwrap() > conditioned, "{later}");
    }
    assert!(line.contains("HEAD is now detached"));
    assert!(line.contains("'git dupe switch -c <new-branch-name>'"));
    assert!(!line.contains("'git dupe switch -'"));

    // Entry 8 precedes entry 6 even on abbreviated `--m`..`--merg`, and a failed post-run
    // `ls-files -u -z` stops the decision instead of falling through to `DETACHED`.
    for typed in [
        &["checkout", "-m", "side^0"][..],
        &["checkout", "--m", "side^0"],
        &["checkout", "--me", "side^0"],
        &["checkout", "--mer", "side^0"],
        &["checkout", "--merg", "side^0"],
        &["checkout", "--merge", "side^0"],
        &["switch", "--merg", "--detach", "side"],
    ] {
        let families = admitted(&words(typed));
        let (hint, _) = decide_for(
            &families,
            &End::Code(0),
            &[
                (Question::Moved, Answer::Yes),
                (Question::Unmerged, Answer::Yes),
                (Question::OnABranch, Answer::No),
            ],
        );
        assert_eq!(hint, Some(MERGED_CHANGES_DETACHED), "{typed:?}");

        // Failed `ls-files` must NOT fall through to `DETACHED` (`switch -`).
        let (hint, asked) = decide_for(
            &families,
            &End::Code(0),
            &[
                (Question::Moved, Answer::Yes),
                (Question::Unmerged, Answer::Unanswered),
            ],
        );
        assert_eq!(hint, None, "{typed:?}");
        assert_eq!(asked, [Question::Moved, Question::Unmerged], "{typed:?}");
    }
}

#[test]
fn new_hint_lines_name_git_dupe_commands_and_plain_git_project_effect() {
    for (line, commands) in [
        (
            SQUASH_AUTOSTASH_PENDING,
            &[
                "'git dupe merge --quit'",
                "'git dupe stash list'",
                "'git dupe commit'",
                "--allow-empty",
                "plain 'git stash pop'",
            ][..],
        ),
        (
            MERGED_CHANGES_DETACHED,
            &[
                "'git dupe add <path>'",
                "'git dupe stash drop'",
                "'git dupe reset --hard'",
                "'git dupe stash pop --index'",
                "'git dupe stash pop --no-index'",
                "'git dupe stash apply --no-index'",
                "'git dupe switch -c <new-branch-name>'",
            ],
        ),
    ] {
        let line = str::from_utf8(line).unwrap();
        for command in commands {
            assert!(line.contains(command), "{line} names no {command}");
        }
        assert!(line.contains("act"), "{line}");
        assert!(line.ends_with("on the project's repository"), "{line}");
        assert!(!line.contains('\n') && !line.contains("  "), "{line}");
    }
}

#[test]
fn has_merge_message_or_head_finds_any_lstat_entry_of_the_three_names() {
    struct Scratch(PathBuf);
    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    let scratch = Scratch(std::env::temp_dir().join(format!(
        "git-dupe-advice-merge-files-{}",
        std::process::id()
    )));
    fs::create_dir_all(&scratch.0).unwrap();
    let target = scratch.0.join("target");
    fs::write(&target, b"msg\n").unwrap();
    assert!(!has_merge_message_or_head(&scratch.0));
    for name in ["MERGE_HEAD", "MERGE_MSG", "SQUASH_MSG"] {
        let path = scratch.0.join(name);
        fs::write(&path, b"x\n").unwrap();
        assert!(has_merge_message_or_head(&scratch.0), "file {name}");
        fs::remove_file(&path).unwrap();
        if crate::links_and_modes::symlink(&target, &path).is_ok() {
            assert!(has_merge_message_or_head(&scratch.0), "symlink {name}");
            crate::links_and_modes::remove_link(&path).unwrap();
        }
    }
}

#[test]
fn paused_merge_autostash_hints_lead_with_quit_to_preserve_staged_version() {
    for (bytes, has_abort) in [
        (MERGE_AUTOSTASH_PENDING, true),
        (SQUASH_AUTOSTASH_PENDING, false),
    ] {
        let line = str::from_utf8(bytes).unwrap();
        let quit = line.find("'git dupe merge --quit'").unwrap();
        let stash_list = line.find("'git dupe stash list'").unwrap();
        let qualified = line.find("when none needs keeping").unwrap();
        let commit = line.find("'git dupe commit'").unwrap();
        assert!(
            line.contains("preserving any distinct staged version"),
            "{line}"
        );
        assert!(line.contains("attempts to reapply them"), "{line}");
        assert!(line.contains("if reapplication fails"), "{line}");
        assert!(quit < stash_list, "stash list follows quit: {line}");
        assert!(
            quit < qualified && qualified < commit,
            "quit before qualified commit: {line}"
        );
        if has_abort {
            let abort = line.find("'git dupe merge --abort'").unwrap();
            assert!(line.contains("clearing MERGE_HEAD"), "{line}");
            assert!(
                qualified < abort,
                "abort qualified by none needs keeping: {line}"
            );
        } else {
            assert!(
                !line.contains("merge --abort") && !line.contains("MERGE_HEAD"),
                "squash omits merge --abort and MERGE_HEAD: {line}"
            );
        }
    }
}

#[test]
fn autostash_and_carried_conflict_hints_offer_stash_pop_index_and_fallbacks() {
    for (bytes, conditioned) in [
        (AUTOSTASH, false),
        (MERGED_CHANGES, true),
        (MERGED_CHANGES_DETACHED, true),
    ] {
        let line = str::from_utf8(bytes).unwrap();
        assert!(
            !line.contains("'git dupe stash pop'"),
            "offered plain stash pop without --index: {line}"
        );
        for part in [
            "'stash@{0}^2' is recovered or unneeded",
            "'git dupe stash pop --index'",
            "keeps the entry on conflict",
            "clearing any partial application",
            "'git dupe stash pop --no-index'",
            "no distinct staged version",
            "'git dupe stash apply --no-index'",
            "keep the entry",
        ] {
            assert!(line.contains(part), "missing {part}: {line}");
        }
        if conditioned {
            let guard = line.find("where Git also kept them").unwrap();
            for cmd in [
                "'git dupe stash drop'",
                "'stash@{0}^2'",
                "'git dupe reset --hard'",
                "'git dupe stash pop --index'",
                "'git dupe stash pop --no-index'",
                "'git dupe stash apply --no-index'",
            ] {
                assert!(
                    line.find(cmd).unwrap() > guard,
                    "{cmd} unconditioned: {line}"
                );
            }
        }
    }
}
