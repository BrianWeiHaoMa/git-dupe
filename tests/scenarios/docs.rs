//! The `git dupe` command lines the pages under `docs/` show are lines the manual page
//! holds. Every `docs/*.md` is read as `shown_command_lines` reads a document
//! (`harness/documents.rs`), so that each keeps the fenced-block rules, and each `git dupe`
//! line among its command lines is held by one of the page's own texts: it is one of the
//! text's command lines, which `manual_page_commands` runs, or it stands whole in the
//! text's prose, read as the page fills it, each line break a space, and is followed there
//! by the end of the paragraph, whitespace, or a mark that ends a phrase, never by more of a
//! longer command. Unlike `README.md`'s lines (`readme`), the docs' are not typed in
//! order, so they may show any of the page's commands, in any order, and none the page
//! does not hold; a command the page does not spell is written in prose, which is not read
//! here. The pages are found by listing `docs/`, so a new page is held to this without a
//! line here.

use std::fs;
use std::path::Path;

use crate::harness::manpage::{self, Block, Kind};
use crate::harness::{LISTED, command_lines, is_git_dupe, page_texts_present, shown_command_lines};

/// What may follow a command where a text's prose names it: the paragraph's end,
/// whitespace, or one of these marks, so that a command is not read inside a longer one.
const ENDS_A_PHRASE: [char; 7] = ['.', ',', ';', ':', ')', '"', '\''];

/// Whether `line` is held by one of `texts`, the page's own texts: one of a text's command
/// lines, or a whole command in one of its paragraphs of prose.
fn held_by_the_page(line: &str, texts: &[&str]) -> bool {
    texts.iter().any(|text| {
        command_lines(text).contains(&line)
            || manpage::blocks(text, Kind::Page)
                .into_iter()
                .any(|block| match block {
                    Block::Prose(lines) => stands_whole_in(line, &lines.join(" ")),
                    Block::Kept(_) | Block::Gap => false,
                })
    })
}

/// Whether `command` occurs in `paragraph` followed by its end, whitespace, or a mark
/// that ends a phrase, at any of its occurrences.
fn stands_whole_in(command: &str, paragraph: &str) -> bool {
    paragraph.match_indices(command).any(|(at, _)| {
        paragraph[at + command.len()..]
            .chars()
            .next()
            .is_none_or(|next| next.is_whitespace() || ENDS_A_PHRASE.contains(&next))
    })
}

/// Every page under `docs/`, from the repository root, in order.
fn pages() -> Vec<String> {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("docs");
    let mut documents: Vec<String> = fs::read_dir(&directory)
        .unwrap_or_else(|cause| panic!("{}: {cause}", directory.display()))
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .filter(|name| name.ends_with(".md"))
        .map(|name| format!("docs/{name}"))
        .collect();
    documents.sort();
    assert!(
        documents
            .iter()
            .any(|document| document == "docs/install.md"),
        "docs/ lists no page: {documents:?}"
    );
    documents
}

#[test]
fn every_git_dupe_line_the_docs_show_is_held_by_the_page() {
    let documents = pages();
    let present = page_texts_present();
    let texts: Vec<&str> = present.iter().map(|(_, _, text)| text.as_str()).collect();
    for document in &documents {
        for line in shown_command_lines(document) {
            if is_git_dupe(&line) {
                assert!(
                    held_by_the_page(&line, &texts),
                    "{document} shows `{line}`, which no text of the manual page holds as a \
                     command line or a whole command in its prose: show a form the page \
                     spells, or write it in prose"
                );
            }
        }
    }
}

/// Windows 11 is the one Windows git-dupe runs on (N10, E1), whatever an older one the
/// toolchain's target can start: no public document names another by its number.
#[test]
fn no_document_names_a_windows_outside_the_envelope() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let others = [
        "README.md",
        "RELEASING.md",
        "CONTRIBUTING.md",
        "CHANGELOG.md",
        "INSTALL",
        "INSTALL-windows.txt",
    ];
    for document in pages().iter().map(String::as_str).chain(others) {
        let text = fs::read_to_string(root.join(document)).unwrap();
        for (at, word) in text.match_indices("Windows ") {
            // `Git for Windows 2.43` is a release of Git.
            let rest = &text[at + word.len()..];
            assert!(
                text[..at].ends_with("Git for ")
                    || rest.starts_with("11")
                    || !rest.starts_with(|c: char| c.is_ascii_digit()),
                "{document} names Windows {}",
                rest.lines().next().unwrap()
            );
        }
    }
}

#[test]
fn a_line_is_held_only_as_the_page_spells_it_whole() {
    let present = page_texts_present();
    let texts: Vec<&str> = present.iter().map(|(_, _, text)| text.as_str()).collect();
    for (line, held) in [
        // A command line of the quick start.
        ("git dupe add notes/ AGENTS.md", true),
        // Prose of the worktrees' text, followed by a comma.
        ("git dupe merge agent", true),
        // A command line of the examples, and prose split across a line break.
        ("git dupe pull", true),
        // The page spells it without the slash.
        ("git dupe unhide notes/", false),
        // A prefix of a command line, followed by more of it.
        ("git dupe add notes/ AGENTS.m", false),
        ("git dupe backup", false),
    ] {
        assert_eq!(held_by_the_page(line, &texts), held, "{line}");
    }
}

#[test]
fn prose_holds_a_command_across_a_line_break_and_before_the_end_of_a_phrase() {
    let text = "Run git dupe statuses first, then git\n\
                dupe add notes/ (or git dupe hide x/) and git dupe status.\n\
                \n\
                Last, git dupe log -1\tand git dupe log -2\n\
                \n    \
                $ git dupe push -u origin HEAD\n";
    for (line, held) in [
        // Across a line break.
        ("git dupe add notes/", true),
        ("git dupe hide x/", true),
        // After an occurrence inside a longer word.
        ("git dupe status", true),
        // Before a tab, and at the end of a paragraph.
        ("git dupe log -1", true),
        ("git dupe log -2", true),
        // A command line of the text, whole.
        ("git dupe push -u origin HEAD", true),
        // Followed by more of a longer word or path.
        ("git dupe add notes", false),
        ("git dupe hide x", false),
        // Inside a command line, which is not prose.
        ("git dupe push -u origin", false),
        // Across two paragraphs.
        ("git dupe status. Last", false),
    ] {
        assert_eq!(held_by_the_page(line, &[text]), held, "{line}");
    }
}

/// `CONTRIBUTING.md` scopes Windows `cmd` `GIT_DUPE_CHECK_RELEASES` runs to a child `cmd /c`
/// shell (with no trailing space before `&&`) so a later `cargo test` in the same console is
/// not narrowed, and `RELEASING.md` step 5 instructs unsetting any inherited selector cleanly
/// per shell and checking the startup `scenarios: under Git` line (F4).
#[test]
fn contributor_and_release_docs_isolate_the_release_selector() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let contributing = fs::read_to_string(root.join("CONTRIBUTING.md")).unwrap();
    for forbidden in [
        "`set GIT_DUPE_CHECK_RELEASES=",
        r#"`set "GIT_DUPE_CHECK_RELEASES="#,
    ] {
        assert!(
            !contributing.contains(forbidden),
            "CONTRIBUTING.md shows an unscoped `{forbidden}` command in `cmd`"
        );
    }
    let scoped = contributing
        .lines()
        .find(|line| line.contains("`cmd /c \"set GIT_DUPE_CHECK_RELEASES="))
        .expect("CONTRIBUTING.md does not scope the Windows cmd release selector via `cmd /c`");
    let command = scoped
        .split_once("`cmd /c \"")
        .and_then(|(_, rest)| rest.split_once("\"`"))
        .expect("CONTRIBUTING.md Windows cmd selector is not a backticked `cmd /c \"...\"`")
        .0;
    let (assignment, cargo_command) = command
        .split_once("&&")
        .expect("Windows cmd scoped selector line lacks `&&` after `set`");
    let value = assignment
        .strip_prefix("set GIT_DUPE_CHECK_RELEASES=")
        .expect("Windows cmd scoped selector does not start with `set GIT_DUPE_CHECK_RELEASES=`");
    assert!(
        !value.is_empty() && !value.chars().any(char::is_whitespace),
        "CONTRIBUTING.md has an empty or whitespace-bearing selector before `&&`: {scoped}"
    );
    let releases: Vec<&str> = value.split(',').collect();
    assert_eq!(
        releases,
        [LISTED[0], LISTED[LISTED.len() - 1]],
        "CONTRIBUTING.md Windows cmd selector does not match the oldest and newest LISTED releases"
    );
    assert_eq!(
        cargo_command.trim(),
        "cargo test --test scenarios -- --skip scale",
        "CONTRIBUTING.md Windows cmd scoped command does not run the workflows' cargo test form"
    );

    let releasing = fs::read_to_string(root.join("RELEASING.md")).unwrap();
    let step5 = releasing
        .split_once("\n### 5. Run the checks\n")
        .and_then(|(_, after)| after.split("\n### ").next())
        .expect("RELEASING.md has a step 5 section");
    let flat_step5 = step5.split_whitespace().collect::<Vec<_>>().join(" ");
    for required in [
        "`unset GIT_DUPE_CHECK_RELEASES`",
        "`Remove-Item Env:GIT_DUPE_CHECK_RELEASES -ErrorAction SilentlyContinue`",
        "`set GIT_DUPE_CHECK_RELEASES=`",
        r#"`set "GIT_DUPE_CHECK_RELEASES="`"#,
    ] {
        assert!(
            flat_step5.contains(required),
            "RELEASING.md step 5 is missing `{required}`:\n{step5}"
        );
    }
    let startup_sentence = flat_step5
        .split('.')
        .find(|sentence| sentence.contains("`scenarios: under Git"))
        .expect("RELEASING.md step 5 does not mention the `scenarios: under Git` startup line");
    assert!(
        startup_sentence.contains("every release in `LISTED`"),
        "RELEASING.md step 5 startup-line sentence does not require every release in `LISTED`: \
         {startup_sentence}"
    );
}
