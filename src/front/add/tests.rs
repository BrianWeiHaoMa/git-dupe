use super::*;
use crate::front::table::{self, Reading};
use crate::links_and_modes::names_every_byte_string;

fn read_add(words: &[&str]) -> Vec<Vec<u8>> {
    words.iter().map(|word| word.as_bytes().to_vec()).collect()
}

fn all(words: &[&str]) -> bool {
    let words = read_add(words);
    match table::read(&TABLE, &words) {
        Reading::Read(read) => all_flag(&read),
        other => panic!("{other:?}"),
    }
}

#[test]
fn git_acts_without_a_pathspec_under_these_words_alone() {
    let acts_on_nothing = |words: &[&str]| {
        let words = read_add(words);
        match table::read(&TABLE, &words) {
            Reading::Read(read) => nothing_acted_on(&read),
            other => panic!("{other:?}"),
        }
    };
    for words in [
        &["-u"][..],
        &["--update"],
        &["-p"],
        &["--patch"],
        &["-e"],
        &["--edit"],
    ] {
        assert!(!acts_on_nothing(words), "{words:?}");
    }
    for words in [
        &[][..],
        &["--refresh"],
        &["--renormalize"],
        &["--no-all"],
        &["--ignore-removal"],
        &["-n"],
        &["-v"],
        &["-f"],
        &["--chmod=+x"],
    ] {
        assert!(acts_on_nothing(words), "{words:?}");
    }
}

#[test]
fn a_skipped_path_that_is_no_name_is_found_before_anything_is_written() {
    let skipped = [b"notes/a".to_vec(), b"notes/\xff".to_vec()];
    let found = unnamed(&skipped);
    if names_every_byte_string() {
        assert_eq!(found, None);
    } else {
        assert_eq!(found, Some(&b"notes/\xff"[..]));
    }
    assert_eq!(unnamed(&skipped[..1]), None);
}

#[test]
fn the_all_flag_is_its_last_word_alone_or_bundled() {
    assert!(all(&["-A"]));
    assert!(all(&["--all"]));
    assert!(all(&["--no-ignore-removal"]));
    assert!(all(&["-nA"]));
    assert!(all(&["--no-all", "-A"]));
    assert!(all(&["--ignore-removal", "-A"]));
    assert!(all(&["-A", "--no-all", "-vA"]));
    assert!(!all(&["-A", "--no-all"]));
    assert!(!all(&["-A", "--ignore-removal"]));
    assert!(!all(&["-nv"]));
    // A value taken as the next word spells nothing.
    assert!(!all(&["--chmod", "-A"]));
    assert!(all(&["--chmod", "+x", "-A"]));
}

#[test]
fn the_second_run_has_the_words_without_the_all_flag() {
    let words = read_add(&["-Av", "--chmod", "+x", "--no-ignore-removal", "-n", "--all"]);
    let Reading::Read(read) = table::read(&TABLE, &words) else {
        panic!()
    };
    assert_eq!(
        read.options_without(&ALL_FLAG),
        read_add(&["-v", "--chmod", "+x", "-n"])
    );
}

#[test]
fn the_ignored_hint_follows_exit_1_of_the_literal_run_when_one_is_ignored() {
    let literal: &[&[u8]] = &[b".env.local"];
    assert!(ignored_hint_owed(Some(1), literal, false, || true));
    // The question decides, and is asked only once the rest holds.
    assert!(!ignored_hint_owed(Some(1), literal, false, || false));
    for (end, literals, forced) in [
        (Some(0), literal, false),
        (Some(128), literal, false),
        (None, literal, false),
        (Some(1), &[][..], false),
        (Some(1), literal, true),
    ] {
        let owed = ignored_hint_owed(end, literals, forced, || {
            panic!("asked after {end:?} {literals:?} {forced}")
        });
        assert!(!owed);
    }
}

#[test]
fn the_ignored_hint_is_one_line_naming_the_git_dupe_commands() {
    let hint = String::from_utf8(IGNORED.to_vec()).unwrap();
    for part in [
        "'git dupe add -f <path>'",
        "'git dupe config advice.addIgnoredFile false'",
        "plain 'git add' and 'git config' act on the project's repository",
    ] {
        assert!(hint.contains(part), "{hint}: {part}");
    }
    assert!(!hint.contains('\n'), "{hint}");
}

#[test]
fn tracked_only_gates_hide_first_for_those_five_options_alone() {
    let is_tracked_only = |words: &[&str]| {
        let words = read_add(words);
        match table::read(&TABLE, &words) {
            Reading::Read(read) => tracked_only(&read),
            other => panic!("{other:?}"),
        }
    };
    for words in [
        &["-u"][..],
        &["--update"],
        &["-p"],
        &["--patch"],
        &["-e"],
        &["--edit"],
        &["--refresh"],
        &["--renormalize"],
        &["-nu"],
        &["-vp"],
    ] {
        assert!(is_tracked_only(words), "{words:?}");
    }
    for words in [
        &[][..],
        &["--chmod=+x"],
        &["--chmod", "+x"],
        &["--chmod", "-u"],
        &["-n"],
        &["-v"],
        &["-f"],
        &["-N"],
        &["-A"],
        &["--all"],
        &["--no-all"],
        &["--ignore-removal"],
        &["--no-ignore-removal"],
        &["--ignore-errors"],
        &["--ignore-missing"],
        &["--sparse"],
    ] {
        assert!(!is_tracked_only(words), "{words:?}");
    }
}

#[test]
fn a_count_names_one_path_or_several() {
    assert!(skipped_line(1).starts_with(b"1 path the project's Git tracks was left"));
    assert!(skipped_line(3).starts_with(b"3 paths the project's Git tracks were left"));
}

#[test]
fn indexed_private_check_ignore_silences_sparse_index_advice_and_omits_no_index() {
    use crate::runner::Word;
    let private = Path::new("/tmp/private");
    let root = Path::new("/tmp/root");
    let no_index = check_ignore_run(private, root, &[b"notes/a"], false).assembled_words();
    assert_eq!(
        no_index,
        ["check-ignore", "--no-index", "-v", "-n", "-z", "--stdin"].map(Word::from)
    );
    let indexed = check_ignore_run(private, root, &[b"notes/a"], true).assembled_words();
    assert_eq!(
        indexed,
        [
            "-c",
            "advice.sparseIndexExpanded=false",
            "check-ignore",
            "-v",
            "-n",
            "-z",
            "--stdin",
        ]
        .map(Word::from)
    );
}
