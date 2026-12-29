//! The manual page the build renders from the help texts and from the page's own texts:
//! every text present is in it, under its section's heading and laid out as the renderer
//! says — each line that keeps its layout as written, as `git dupe help` prints it, prose
//! filled to the terminal's width with every word whole and in order — the page's own
//! texts between the description and the commands' sections, and this machine's `man`
//! shows no line of it wider than 80 columns on a terminal of 80, both for the page read
//! as a local file and for the page installed into a manual path, where `man git-dupe`
//! and `git dupe --help` find it. What the page's own texts say is run by
//! `manual_page_commands`, and what its explanations state is checked here by the words
//! that state it.

use std::fs;
use std::path::{Path, PathBuf};

use crate::harness::manpage::Kind;
use crate::harness::{
    End, FreshDirectory, TERMINAL, asking_for_the_page, every_text_shown,
    holds_a_line_of_the_general_text, lines_of, manpage, page_texts_present, report, shown_by_man,
    shown_under, text_present, texts_present, under_each_release, word,
};

/// The page as the build script wrote it for this build.
fn built_page() -> PathBuf {
    Path::new(env!("OUT_DIR")).join("git-dupe.1")
}

/// What `man` shows of `page` on a terminal `columns` wide.
fn shown(page: &str, columns: usize) -> Vec<String> {
    let directory = FreshDirectory::create();
    let file = directory.path().join("git-dupe.1");
    fs::write(&file, page).unwrap();
    shown_by_man(&file, columns)
}

/// Whether this machine has a `man` to show a page. Where it has none, `check` reports
/// itself, or the part of it that asks: what reads the renderer alone still runs.
fn man_here(check: &str) -> bool {
    let here = word() != "windows";
    if !here {
        report(&format!(
            "manual_page: {check} unavailable: what `man` shows"
        ));
    }
    here
}

/// The lines of `shown` wider than `columns`.
fn wider_than(shown: &[String], columns: usize) -> Vec<&str> {
    shown
        .iter()
        .map(String::as_str)
        .filter(|line| line.chars().count() > columns)
        .collect()
}

/// The page of one command `sample` with `text`, beside a general text of one line.
fn sample_page(text: &str) -> String {
    manpage::render(
        "usage: git dupe\n",
        &[],
        &[("sample".to_owned(), text.to_owned())],
    )
}

#[test]
fn the_built_page_shows_every_text_present_within_80_columns() {
    if !man_here("the built page within 80 columns") {
        return;
    }
    let narrow = shown_by_man(&built_page(), TERMINAL);
    every_text_shown(&narrow, "`man` given its path at 80 columns");
    assert_eq!(wider_than(&narrow, TERMINAL), Vec::<&str>::new());

    let wide = shown_by_man(&built_page(), 120);
    every_text_shown(&wide, "`man` given its path at 120 columns");
    // No line of a text is wider than 80 columns, nor than 87 with its indentation: a
    // wider line is prose that `man` filled to the wider terminal.
    assert!(
        !wider_than(&wide, 87).is_empty(),
        "no prose filled to 120 columns:\n{}",
        wide.join("\n")
    );
}

#[test]
fn the_page_s_own_texts_stand_between_the_description_and_the_commands() {
    let mut commands: Vec<String> = texts_present()
        .iter()
        .filter_map(|(path, _)| path.file_stem().and_then(|stem| stem.to_str()))
        .filter(|&stem| stem != "general")
        .map(manpage::heading)
        .collect();
    commands.sort();
    let mut expected = vec!["NAME".to_owned(), manpage::DESCRIPTION.to_owned()];
    expected.extend(
        page_texts_present()
            .into_iter()
            .map(|(_, heading, _)| heading),
    );
    expected.extend(commands);
    assert!(
        expected[2..4] == ["QUICK START", "EXAMPLES"],
        "the quick start and the examples come first: {expected:?}"
    );

    if !man_here("the headings as shown") {
        return;
    }
    // A heading is the one kind of line `man` shows at the left margin, beside the title
    // line above the page and the footer below it.
    let shown = shown_by_man(&built_page(), TERMINAL);
    let at_the_margin: Vec<&str> = shown
        .iter()
        .map(String::as_str)
        .filter(|line| !line.is_empty() && !line.starts_with(' '))
        .collect();
    let headings = &at_the_margin[1..];
    assert_eq!(headings, expected, "{}", shown.join("\n"));
}

#[test]
fn a_page_text_has_no_usage_line_and_keeps_its_indented_lines_as_written() {
    if !man_here("a page text as shown") {
        return;
    }
    // A first line of prose long enough that `man` fills it over two lines, a command
    // line, and a line as wide as a line that keeps its layout may be.
    let text = format!(
        "A first line of prose, which a help text would keep as its usage line, filled.\n\
         \n\
         \x20   $ git dupe commit -m \"Private files\"\n\
         \x20 {}\n",
        "r".repeat(manpage::KEPT_WIDTH - 2)
    );
    let page = manpage::render(
        "usage: git dupe\n",
        &[("SAMPLE TEXT".to_owned(), text.clone())],
        &[("sample".to_owned(), "usage: git dupe sample\n".to_owned())],
    );
    let shown = shown(&page, TERMINAL);
    assert_eq!(
        shown_under(&shown, "SAMPLE TEXT", &text, Kind::Page),
        Ok(()),
        "{}",
        shown.join("\n")
    );
    assert!(shown_under(&shown, "SAMPLE TEXT", &text, Kind::Help).is_err());
    assert_eq!(wider_than(&shown, TERMINAL), Vec::<&str>::new());

    // Its first line is prose at any width; its indented lines are held to the width of
    // a line that keeps its layout.
    let wide = format!(
        "{}\n  {}\n",
        "p".repeat(90),
        "r".repeat(manpage::KEPT_WIDTH - 1)
    );
    assert_eq!(
        manpage::too_wide(&wide, Kind::Page),
        vec![(2, manpage::KEPT_WIDTH + 1)]
    );
    assert_eq!(
        manpage::too_wide(&wide, Kind::Help),
        vec![(1, 90), (2, manpage::KEPT_WIDTH + 1)]
    );
}

#[test]
fn a_page_text_takes_its_place_and_heading_from_its_file_name() {
    for (name, heading) in [
        ("10-quick-start", Some("QUICK START")),
        ("20-examples", Some("EXAMPLES")),
        (
            "05-why-a-second-repository",
            Some("WHY A SECOND REPOSITORY"),
        ),
        ("quick-start", None),
        ("1-quick-start", None),
        ("100-quick-start", None),
        ("10quick-start", None),
        ("10-", None),
        ("10-Quick-start", None),
        ("10-quick--start", None),
        ("10-quick-start-", None),
        ("10-quick_start", None),
        ("ab-quick-start", None),
    ] {
        assert_eq!(manpage::page_heading(name).as_deref(), heading, "{name}");
    }
}

#[test]
fn the_installed_page_is_what_man_git_dupe_and_git_dupe_help_show() {
    if !man_here("the installed page") {
        return;
    }
    let page = fs::read(built_page()).unwrap();
    under_each_release(|s| {
        // Two manual paths: one holding exactly the page this build rendered, and one
        // whose `man1` holds nothing. The second is what tells the installed page from a
        // page found anywhere else on this machine.
        let installed = s.dir().join("installed");
        let empty = s.dir().join("empty");
        fs::create_dir_all(installed.join("man1")).unwrap();
        fs::create_dir_all(empty.join("man1")).unwrap();
        fs::write(installed.join("man1/git-dupe.1"), &page).unwrap();

        let [man, help] = asking_for_the_page(s, &installed).map(|asked| asked.run());
        assert_eq!(man.end, End::Code(0), "{man:?}");
        let shown = lines_of(&man.stdout);
        every_text_shown(&shown, "`man git-dupe`");
        assert_eq!(wider_than(&shown, TERMINAL), Vec::<&str>::new());
        assert_eq!(help.end, End::Code(0), "{help:?}");
        assert_eq!(help.stdout, man.stdout, "`git dupe --help`: {help:?}");

        for absent in asking_for_the_page(s, &empty).map(|asked| asked.run()) {
            assert_ne!(absent.end, End::Code(0), "{absent:?}");
            assert!(
                !holds_a_line_of_the_general_text(&absent.stdout),
                "{absent:?}"
            );
        }
        // Neither of these needs the page, wherever the manual path points.
        for (words, text) in [
            (&["dupe", "help"][..], "general"),
            (&["dupe", "add", "-h"], "add"),
        ] {
            let answer = s.git(words).variable("MANPATH", &empty).run();
            assert_eq!(answer.end, End::Code(0), "{words:?}: {answer:?}");
            assert_eq!(answer.stdout, text_present(text).as_bytes(), "{words:?}");
        }
    });
}

#[test]
fn every_hyphen_of_the_built_page_is_escaped() {
    // `man` here shows an unescaped `-` intact, so only the page's source can tell: left
    // unescaped, an option's dashes are typographic hyphens to another `man`.
    let page = fs::read_to_string(built_page()).unwrap();
    let hyphens = page.matches('-').count();
    assert_eq!(page.matches("\\-").count(), hyphens);
    let in_the_texts: usize = texts_present()
        .into_iter()
        .map(|(_, text)| text)
        .chain(page_texts_present().into_iter().map(|(_, _, text)| text))
        .map(|text| text.matches('-').count())
        .sum();
    assert!(hyphens >= in_the_texts && in_the_texts > 0);
}

#[test]
fn lines_that_are_markup_to_man_are_shown_as_written() {
    if !man_here("lines that are markup to man") {
        return;
    }
    let text = "usage: git dupe sample [-n | --dry-run] <path>\n\
                \n\
                .gitdupe begins with a dot\n\
                'quoted' begins with a quote\n\
                \x20   -n, --dry-run    an indented option line\n\
                \x20   \\n and \\fB in a kept line, and a trailing \\\n\
                a backslash \\n and \\fB stay as typed\\\n\
                ... and an ellipsis\n";
    let general = "usage: git dupe <command>\n\n.first and 'second\n'third and .fourth\n";
    let page = manpage::render(general, &[], &[("sample".to_owned(), text.to_owned())]);
    let shown = shown(&page, TERMINAL);
    for (heading, text) in [
        (manpage::DESCRIPTION.to_owned(), general),
        (manpage::heading("sample"), text),
    ] {
        if let Err(why) = shown_under(&shown, &heading, text, Kind::Help) {
            panic!("{why}\n{page}\nis shown as\n{}", shown.join("\n"));
        }
    }
}

#[test]
fn prose_and_the_lines_that_keep_their_layout_each_start_a_line_of_their_own() {
    if !man_here("lines that start a line of their own") {
        return;
    }
    let text = "usage: git dupe sample <path>\n\
                Prose right below the usage line, long enough to fill more than one line of\n\
                the page on a terminal of 80 columns, which it does once it runs on a while.\n\
                Options, right above a table:\n\
                \x20 -a, --all      -b, --bee\n\
                \x20 -c, --sea\n\
                Prose right below the table.\n\
                \n\
                A second paragraph, after an empty line.\n";
    let heading = manpage::heading("sample");
    let page = sample_page(text);
    for columns in [TERMINAL, 120] {
        let shown = shown(&page, columns);
        if let Err(why) = shown_under(&shown, &heading, text, Kind::Help) {
            panic!("{why}\n{page}\nis shown as\n{}", shown.join("\n"));
        }
    }

    // A page that loses the layout keeps every word and still is not the text.
    for (lost, from, to) in [
        (
            "the usage line filled with the prose below it",
            ".nf\nusage: git dupe sample <path>\n.fi\n",
            "usage: git dupe sample <path>\n",
        ),
        (
            "the table filled with the prose around it",
            ".nf\n  \\-a, \\-\\-all      \\-b, \\-\\-bee\n  \\-c, \\-\\-sea\n.fi\n",
            "\\-a, \\-\\-all      \\-b, \\-\\-bee\n\\-c, \\-\\-sea\n",
        ),
        ("the two paragraphs run into one", ".PP\n", ""),
        (
            "a line of prose dropped",
            "Options, right above a table:\n",
            "",
        ),
    ] {
        let wrong = page.replacen(from, to, 1);
        assert_ne!(wrong, page, "{lost}: {from:?} is not in\n{page}");
        let shown = shown(&wrong, TERMINAL);
        assert!(
            shown_under(&shown, &heading, text, Kind::Help).is_err(),
            "{lost}, and the check still finds the text:\n{}",
            shown.join("\n")
        );
    }
}

#[test]
fn prose_is_filled_with_every_word_whole_and_single_spaces_between_words() {
    if !man_here("filled prose") {
        return;
    }
    // Words a terminal of 80 columns tempts `man` to break or space out: option names,
    // hyphenated words, paths, quoted commands, a long path, and a URL.
    let text = "usage: git dupe sample\n\
                git-dupe versions private files in .git/dupe, a second repository whose\n\
                working tree is the project's; Git's own commands run on it. A hidden path,\n\
                which the project's Git ignores, is .gitdupe, a path it lists, or a\n\
                privately tracked file. While a commit on a private branch, tag, or stash\n\
                entry is on no remote-tracking branch, detach refuses. The options\n\
                --no-ignore-removal and --untracked-files[=<mode>] and --pathspec-from-file\n\
                are words like any other; so is one-file-at-a-time. \"git dupe git add ...\"\n\
                runs any of them as Git's own add, unguarded. It reads .git/info/exclude,\n\
                a/very/long/path/with/many/slashes/that/could/tempt/a/break/here.txt and\n\
                https://mirrors.edge.kernel.org/pub/software/scm/git/git-2.56.0.tar.xz as\n\
                words.\n";
    let heading = manpage::heading("sample");
    let page = sample_page(text);
    for columns in [TERMINAL, 120] {
        let shown = shown(&page, columns);
        if let Err(why) = shown_under(&shown, &heading, text, Kind::Help) {
            panic!("{why}\n{page}\nis shown as\n{}", shown.join("\n"));
        }
        assert_eq!(wider_than(&shown, columns), Vec::<&str>::new());
        // Two spaces stand only after a sentence's end, where `man` puts them; no line
        // is padded between its words to reach the margin.
        let sentence_end = |before: &str| {
            before
                .trim_end_matches(['"', '\'', ')', ']', '*'])
                .ends_with(['.', '?', '!'])
        };
        let padded: Vec<&String> = shown
            .iter()
            .filter(|line| {
                let words = line.trim_start();
                line.len() - words.len() == 7
                    && (words.contains("   ")
                        || words
                            .match_indices("  ")
                            .any(|(at, _)| !sentence_end(&words[..at])))
            })
            .collect();
        assert!(padded.is_empty(), "{padded:#?}");
    }
}

#[test]
fn a_line_that_keeps_its_layout_fits_80_columns_at_73_columns_and_not_at_74() {
    if !man_here("a line at 80 columns") {
        return;
    }
    let prose = "A line of prose as wide as a help text allows any of its lines; man fills it in.";
    assert_eq!(prose.len(), 80);
    for width in [73, 74] {
        let usage = format!("usage: git dupe sample {}", "u".repeat(width - 23));
        let row = format!("  {}", "r".repeat(width - 2));
        let text = format!("{usage}\n\n{prose}\n{row}\n");
        let wide = if width > manpage::KEPT_WIDTH {
            vec![(1, width), (4, width)]
        } else {
            vec![]
        };
        assert_eq!(manpage::too_wide(&text, Kind::Help), wide, "{text}");

        let shown = shown(&sample_page(&text), TERMINAL);
        if let Err(why) = shown_under(&shown, &manpage::heading("sample"), &text, Kind::Help) {
            panic!("{why}\n{}", shown.join("\n"));
        }
        let over: Vec<usize> = wider_than(&shown, TERMINAL)
            .iter()
            .map(|line| line.len())
            .collect();
        assert_eq!(over, vec![7 + width; wide.len()], "{}", shown.join("\n"));
    }
}

#[test]
fn a_word_broken_across_two_lines_is_not_the_text() {
    let text = "usage: git dupe sample\n--pathspec-from-file is one word\n";
    let as_shown = |lines: &[&str]| -> Vec<String> {
        ["GIT DUPE SAMPLE", "       usage: git dupe sample"]
            .iter()
            .chain(lines)
            .map(|line| (*line).to_owned())
            .collect()
    };
    let whole = as_shown(&["       --pathspec-from-file is one word"]);
    assert_eq!(
        shown_under(&whole, "GIT DUPE SAMPLE", text, Kind::Help),
        Ok(())
    );
    let broken = as_shown(&["       --pathspec-", "       from-file is one word"]);
    assert!(shown_under(&broken, "GIT DUPE SAMPLE", text, Kind::Help).is_err());
}

#[test]
fn the_page_is_the_same_bytes_for_the_same_texts() {
    let texts = [("help".to_owned(), "usage: git dupe help\n".to_owned())];
    let page_texts = [("SAMPLE".to_owned(), "Prose.\n".to_owned())];
    let once = manpage::render("usage: git dupe\n", &page_texts, &texts);
    assert_eq!(
        once,
        manpage::render("usage: git dupe\n", &page_texts, &texts)
    );
    assert!(once.starts_with(".TH "), "{once}");
}

const PAGE_EXPLANATIONS: [(&str, &[&str]); 7] = [
    (
        "QUICK START",
        &[
            "Where a privately tracked file written, obstructed, or present on disk lies inside another Git repository's working tree (such as a submodule or an untracked nested repository), git dupe clone warns once for the outermost such directory that its own Git does not read .git/info/exclude and can stage those files, and offers read-only git dupe show HEAD:<path> (or git dupe ls-files and show for an obstruction) instead of git dupe restore on overlaps strictly below it.",
            "Where an unreadable .gitdupe stands on disk after clone (such as a UTF-16 file, a directory, or a broken link), git dupe clone withholds commit advice for it, warns that public Git can stage returned files until .gitdupe is readable UTF-8, and leads with saving it as UTF-8 followed by git dupe status (or, when HEAD tracks .gitdupe, inspecting git dupe show HEAD:.gitdupe and, if it is a readable UTF-8 file, replacing it with git dupe restore -- .gitdupe after moving any directory or link aside).",
        ],
    ),
    (
        "EXAMPLES",
        &[
            "Whatever is written in scratch/ later is hidden too, unless an exposure condition applies (such as a .gitignore ! rule): once files or a directory stand there, run git dupe status before public staging to check for warnings, and resolve any winning ! rule before git add.",
            "git dupe status --porcelain lists changes, and untracked and ignored entries, confined to the hidden paths and paths whose deletion is staged",
            "an ignored directory holding a hidden path and no privately tracked file (such as build/ holding hidden build/local beside build/code) collapses to one !! build/ entry, and passing build/ to git dupe add -f hides build and stages build/code too",
            "a path with a staged deletion (such as after git dupe rm --cached) can still appear outside or released from hidden coverage, alongside what stands on disk at or below it, even under -uall.",
            "Use git dupe status --porcelain -uall to expand ordinary ignored directories (showing !! build/local alone here; an ignored nested repository can still appear as one directory entry) and select intended hidden paths explicitly (for example git dupe add -f -- build/local) rather than force-adding a parent directory.",
        ],
    ),
    (
        "HIDDEN AND PRIVATE",
        &[
            "A hidden path is one the project's Git ignores",
            "A private file is one the private repository tracks.",
            "Every private file is hidden, but being hidden versions nothing.",
            "git dupe hide scratch/ lists scratch in .gitdupe and stages .gitdupe",
            "nothing at it is staged",
            "When nothing stands at a pre-hidden path yet, a .gitignore ! rule for directories or files (such as !notes/ or * with !*/ and !*.md) may not match until files or a directory stand there (created or moved): once they do, run git dupe status before public staging to check for a warning naming the deciding rule, and resolve any winning ! rule or path before public git add (git dupe status diagnoses exposure without stopping public git add -A from selecting exposed files).",
            "Prefer git dupe hide over editing .gitdupe by hand: a hand-edit leaves .git/info/exclude unchanged until a git dupe command that updates the region runs (such as git dupe status, not git dupe help, -h, --version, a usage error, or detach); until then public git add -A can stage newly listed paths, and once a child tracked only by the project's Git under a listed directory is publicly tracked, a later git dupe status prints no warning for that child. After a hand-edit, run git dupe status, resolve any warnings, and preview public staging with git add -A -n (plain git status omits untracked files when status.showUntrackedFiles=no) before running public git add.",
            "never a file only the project's Git tracks, and a file the project ignores only with -f",
            "the files under it that the private repository tracks stay hidden",
            "When git dupe unhide names a path .gitdupe does not list, no line is removed, yet an existing regular .gitdupe file on disk is still passed to private git add, staging it in full (including any unstaged edits, and marking an unmerged .gitdupe resolved, so retrying an interrupted run finishes staging) unless Git assumes .gitdupe unchanged (in which case git dupe update-index --no-assume-unchanged .gitdupe followed by git dupe add -- .gitdupe stages it).",
            "names git dupe hide, run from the root, where that command would hide it again",
            "A path is tracked by one repository or the other.",
            "git dupe add never stages a file only the project's Git tracks",
            "Under the tracked-only options (-u, -p, -e, --refresh, --renormalize), git dupe add does not hide an unhidden directory operand first",
            "git dupe hide and git dupe add also refuse, changing nothing, any path strictly below a directory holding a .git entry",
            "hiding an untracked nested repository directory itself continues to work.",
            "git rm --cached README.md, which stages its deletion from the project, a deletion every other clone receives once it is committed and pushed, and then git dupe add README.md, with -f where the project ignores it, which tracks it privately.",
            // The rename's order, which checks public tracking before hiding and moving.
            "Before renaming a hidden directory, run git ls-files -- notes from the root: if the project tracks any path there, stop before moving, leave those files at their public paths, and move the private files separately. Otherwise choose a new name where nothing stands on disk (no file, directory, or symbolic link), hide it first, then move, then unhide the old name only after the move succeeds, each run from the root: git dupe hide journal/, then git dupe mv notes journal (or plain mv notes journal when nothing in the directory is privately tracked), then, once the move succeeds, git dupe unhide notes.",
            "where git dupe hide refuses the new name, stop there: nothing has moved.",
            "No step lets the project's Git see a file of yours, unless a rule of the project's re-includes the new name, which a warning then names with its file and line",
            "because a .gitignore ! rule for directories or files may only match once the directory stands there after the move, run git dupe status after a plain mv, check any warning from git dupe mv or git dupe unhide, and resolve any winning ! rule before public staging; where git dupe hide refuses the new name, stop there: nothing has moved.",
            "git dupe mv alone leaves .gitdupe as it was, so moving a listed directory, a parent above listed paths, or a subdirectory out of a listed directory to a place nothing remaining in .gitdupe hides leaves untracked files under the new place visible to the project's Git unless another ignore rule covers them; a hint then names git dupe hide for each new place (advising to check what stands there first when moving a subdirectory out of a listed ancestor) and, where listed paths moved, then git dupe unhide for those old paths (leaving any still-needed ancestor listed), or editing .gitdupe and running git dupe add -- .gitdupe when a path holds *, ?, or [, or, where the project tracks a path under a moved listed path, a partial source, or a new place to hide, the git dupe mv back.",
            "A public git mv of a directory that holds private files moves them too, to paths nothing hides, and needs the same care: hide each one's new path before the move; git dupe add -A then records it, with git dupe add -f for a moved file the project ignores.",
        ],
    ),
    (
        "WORKTREES",
        &[
            "Each worktree of a project is a workspace of its own.",
            "its own private repository, dupe in its own Git directory, .git/worktrees/<name>/dupe",
            "It is unattached, whatever the main worktree holds, until git dupe init or git dupe clone is run in it",
            "git dupe clone \"$(git rev-parse --git-common-dir)/dupe\" attaches it from the main worktree's private repository",
            "git dupe push origin HEAD:refs/heads/agent puts the branch agent in the main worktree's private repository (each worktree choosing a fresh name no branch or tag there has), where git dupe merge agent, run in the main worktree, takes it (or git dupe merge refs/heads/agent if a tag shares the name)",
            "finds the working tree again once git dupe init is run in the new place",
            "a path one worktree hides is ignored in the others too",
            "Each git dupe command there that keeps its region up to date, every command but help, -h, --version, a usage error, and detach, names such a path in a warning, with the worktree that hides it",
            "Where the region cannot be maintained, a symbolic link standing at .git/info for instance, no such path is named.",
            "git-dupe does nothing further with it",
            "git dupe detach likewise names each formerly hidden path that another worktree still hides",
            "git worktree remove and git worktree prune delete a linked worktree's Git directory and its private repository with it",
            "private work not pushed first is gone",
            // The order before git worktree remove, the one home of the recipe that
            // `worktree_teardown` follows, and why Git's own guard is silent.
            "Git's own guard is silent, because to the project's Git a private file is an ignored file: for working-tree files, git worktree remove refuses only when public git status reports a path (which omits ignored files, and also omits untracked files when public status.showUntrackedFiles=no is set), and deletes ignored files without a word.",
            "So before removing a linked worktree, in that worktree:",
            "1. Handle any paused private merge or rebase first (a pending autostash does not appear in git dupe stash list). When no distinct staged autostash version needs preserving, resolve any conflicts and finish (git dupe commit, with --allow-empty for an empty squash holding a pending autostash, or git dupe rebase --continue, or --skip for an empty patch you want to omit) or abort (git dupe merge --abort while a merge stands, or git dupe rebase --abort); check for and resolve conflicts if reapplying the autostash conflicts. To keep a pending autostash's distinct staged version intact in git dupe stash list (finishing or aborting reapplies an autostash without --index, dropping it), run git dupe merge --quit or git dupe rebase --quit instead -- note that --quit removes the merge/rebase state (so --abort no longer works), leaves the index and working tree as they stand (including any UU conflicts, which must be resolved with git dupe add/rm before step 2's commit or step 4's stash pop --index; if abandoning the index result with git dupe reset --merge, save wanted edits and staged resolutions from the pause first, and resolve remaining conflicts if reset --merge refuses over unstaged edits), and for rebase leaves HEAD detached (keep wanted replayed commits by staying on detached HEAD for step 5 or running git dupe branch <name> HEAD before git dupe switch <branch>).",
            "2. git dupe status --short -uall lists what no commit holds under the hidden paths: ?? marks an untracked file, !! one the project ignores. First commit any wanted staged index version with git dupe commit before staging working-tree edits (so an MM entry keeps both versions as separate commits); then stage remaining edits, ?? files, and wanted !! files with git dupe add <path> (-f for a !! one; for a confirmed private file holding *, ?, [, or leading :, use step 3's --literal-pathspecs form with those three pathspec variables unset, with -f for !! and without -f for ??), and run git dupe commit.",
            "3. A warning that a path stands here and is hidden by another worktree alone names a path that git dupe status does not list, because this worktree does not hide it: run git dupe add <path> (with -f where Git says the project ignores it). After adopting a directory, repeat git dupe status --short -uall (git dupe add <dir> exits 0 without naming ignored children beside non-ignored files, as plain git add does), inspect any !! entries, force-add wanted ignored files by name with git dupe add -f -- <path> (or, with GIT_ICASE_PATHSPECS, GIT_GLOB_PATHSPECS, and GIT_NOGLOB_PATHSPECS unset, git --literal-pathspecs dupe git add -f -- <path> for a confirmed private file holding *, ?, [, or leading :), and run git dupe commit.",
            "4. git dupe stash list lists the stash entries, which ordinary branch pushes omit (an explicit refspec such as stash@{0}:refs/heads/<name> backs up the whole entry, or save them here). Before each pop, record any untracked or ignored paths from -u or -a with git dupe stash show --only-untracked --name-only 'stash@{0}'. Repeat git dupe stash pop --index (which restores what was staged; if pop fails, Git keeps the entry: stop, inspect for any partial application, and back up the whole entry or recover all its snapshots -- stash@{0}^2 for staged, stash@{0} for working, and stash@{0}^3 when present for untracked/ignored files -- before git dupe stash drop; to retry after an index-restore failure, save wanted edits, clear any partial application, and run git dupe stash pop --no-index only after confirming the retained stash holds no distinct staged version because either git dupe diff --name-only --exit-code 'stash@{0}^1' 'stash@{0}^2' -- or git dupe diff --name-only --exit-code 'stash@{0}^2' 'stash@{0}' -- prints nothing and exits 0). After each pop, commit any staged changes first, check git dupe status --short -uall and the path list recorded before popping (since git dupe status is confined to hidden paths) for any restored untracked (??) or ignored (!!) files, stage wanted ones with git dupe add -- <path> (-f for !!, or the --literal-pathspecs form in step 3 with those three pathspec variables unset for metacharacter names) and commit them, and run git dupe commit -a where unstaged tracked changes remain, until git dupe stash list is empty.",
            "A nested repository at or below a hidden path is committed as only a link to its commit: once that link is current, this status is clean whatever commits, branches, or stash entries exist in that repository alone, and git worktree remove deletes them. From the root, git dupe ls-files --stage lists each link with mode 160000: save what each one alone holds from inside it, by a push for instance.",
            "5. git dupe fetch --all --prune, then git dupe log HEAD --branches --tags --not --remotes, lists the commits no remote-tracking branch holds, on HEAD, a branch, or a tag. While the current private branch has no commit, Git refuses HEAD there: leave it out.",
            "git dupe push origin HEAD:refs/heads/<name>, or <tag>~0:refs/heads/<name>, sends the commit HEAD or a tag names to a branch of a name no branch or tag there has",
            "which git dupe merge <name>, run in that worktree, takes.",
            "Also run public git status --short -uall to catch any non-ignored untracked file that public status.showUntrackedFiles=no would otherwise hide from git worktree remove.",
            "git dupe detach without --force refuses while a change is staged, a tracked file is modified, a private merge or rebase holds an unapplied autostash, or a commit or a stash entry is on no remote, but it sees no untracked file, nor one the project ignores, which steps 2 through 4 find.",
            "is refused naming git dupe clone and git dupe init.",
            "The same steps answer whether everything private in a worktree is saved.",
            "until the next git dupe command in any of them that keeps its region up to date, or detaches it, which leaves out the region of every worktree whose private repository is gone",
        ],
    ),
    (
        "FILES THE PROJECT IGNORES",
        &[
            "is added only with -f",
            "The -f is needed once per file.",
            "git dupe add ., git dupe add -A, git dupe add -u, and git dupe commit -a take its changes without -f",
            "A new file the project ignores needs -f again",
        ],
    ),
    (
        "PLAIN GIT",
        &[
            "Plain git is not guarded",
            "git clean -x deletes them",
            "git stash -a stashes them, and removes them from disk",
            "git add -f stages them in the project",
            "a pull or checkout overwrites one",
            "overwrites the private file without a word",
            "Both repositories then track the path, and every git dupe command warns of it",
            "After a partial clean (such as git clean -fx without -d, or a path-limited clean), surviving unstaged edits can still stand on disk: run git dupe status --short first, check for tracked-by-both warnings, check public git ls-files and git status --short -uall --ignored from the root for any project path at, above (a project file standing where a private parent directory goes draws no git-dupe warning), or below a missing path, and confirm on disk that nothing stands at the missing path and each existing parent is a directory. Then restore only confirmed missing paths by name, shell-quoting each actual filename (git dupe status --short uses display quoting) with GIT_ICASE_PATHSPECS, GIT_GLOB_PATHSPECS, and GIT_NOGLOB_PATHSPECS unset: use git dupe restore -- <paths> from the root (or git --literal-pathspecs dupe restore -- <paths> if any name holds *, ?, [, \\ on Linux/macOS, or starts with :, so Git does not match surviving siblings or read pathspec magic), or git --no-literal-pathspecs dupe restore -- ':(top,literal)<path>' from any directory (not unguarded :/<path>, where Git also parses leading ! or ^ as exclude magic and matches wildcards).",
            "Reserve git dupe restore :/ (from the root or any subdirectory) for intentionally resetting every privately tracked file (within any private sparse-checkout set) as last staged, because it overwrites surviving unstaged edits too.",
            "git dupe restore :/ writes the private version over it too",
            "git dupe show HEAD:<path> prints the committed private version and git dupe show :<path> prints the staged private version instead",
            "An edit never staged is gone after git clean -x or an overwriting checkout (after git stash -a, the project's stash still holds the files it removed).",
            "Commit private work before a public pull or checkout, and before git clean -x.",
            "a push into another worktree's private repository that exits 1",
            "names the private repository of another worktree of the project, gets in place of the hint that names git dupe pull the one that names git dupe push <remote> <source>:refs/heads/<name>",
            "a branch of a name no branch or tag there has, and git dupe merge <name>, run in that worktree, which takes it",
            "On a bare push, the upstream-mismatch hint requires Git's effective push remote to equal branch.<name>.remote",
            "the no-upstream push hint preserves --dry-run whenever the last of -n, --dry-run, and --no-dry-run before -- is -n or --dry-run.",
            "the no-upstream, upstream-mismatch, detached-HEAD, and rejected-push hints use the placeholder <remote> (and omit --dry-run) instead of naming a concrete remote or bare git dupe pull.",
            "a configured branch-updating wildcard remote.<name>.push such as refs/heads/*:refs/heads/* keeps the hand-back hint with <branch>",
            "a push naming <remote>/<refspec> instead of <remote> <refspec>",
            "a commit, cherry-pick, revert, merge, or pull refused over conflicts",
            "a merge, rebase, pull, or completing commit whose autostash conflicts",
            "a merge paused with a pending autostash (--no-commit or --squash)",
            "a merge, or a pull, that fails and leaves a merge in progress",
            "a checkout -m or switch -m to another branch whose changes conflict",
            "get the hint that names git dupe add <path>, git dupe merge --continue, and git dupe merge --abort",
            "A merge paused by --no-commit or --squash with a pending autostash (exiting 0 with nothing unmerged) gets a hint leading with git dupe merge --quit to save it in git dupe stash list preserving any distinct staged version (ending the merge and clearing MERGE_HEAD while a merge stands, leaving the index and working tree as they stand), or, when none needs keeping, git dupe commit (with staged changes or --allow-empty) and git dupe merge --abort while a merge stands to attempt to reapply it (saving it in git dupe stash list if reapplication fails), cautioning that plain git stash pop acts on the project's repository.",
            "When a completing git dupe commit reapplies that autostash with conflicts (exiting 0 leaving unmerged entries), it gets the same autostash conflict hint as merge, rebase, and pull.",
            "That hint, like the carried-conflict hint below where Git keeps a stash entry, cautions to recover or confirm unneeded any distinct staged version in stash@{0}^2 before git dupe stash drop and recommends git dupe stash pop --index (where Git keeps the entry on conflict; on a clean index or after clearing any partial application, git dupe stash pop --no-index when restoring the staged state conflicts and no distinct staged version needs keeping, or git dupe stash apply --no-index to keep the entry).",
            "gets a hint naming git dupe add <path> and git dupe rm <path> for an ordinary filename, and git --literal-pathspecs dupe git add -- <path> or git --literal-pathspecs dupe rm -- <path>",
            "A checkout -m or switch -m (including prefixes of --merge) that moves HEAD with carried conflicts gets the conflict recovery hint ahead of the detached-HEAD hint; when HEAD is detached it notes detachment and names git dupe switch -c <new-branch-name> once conflicts are resolved rather than an immediate git dupe switch -.",
            "A checkout -m given paths re-creates their conflicts and switches no branch: it gets no hint.",
            "after a git dupe mv that relocates one or more paths .gitdupe lists (moving a listed directory or a parent above them) or moves a subdirectory out of a listed directory, leaving at least one new place that nothing remaining in .gitdupe hides, it names git dupe hide of each new place to hide (advising to check what stands there first when moving a subdirectory out of a listed ancestor) and, where listed paths moved, then git dupe unhide of those old paths, run from the root (leaving any still-needed ancestor listed)",
            "where the project tracks a path under a moved listed path or partial source (so hiding the new place could hide a publicly tracked file) or under a new place to hide (which git dupe hide refuses), it names the git dupe mv that moves each affected source back.",
        ],
    ),
    (
        "REFUSED COMMANDS",
        &[
            "-u, --include-untracked, -a, or --all",
            "with git dupe add, then run git dupe stash",
            "git dupe push, pull, fetch, remote, and clone are refused",
            "names the project's repository",
            "a URL the project's repository gives one of its remotes",
            "a working tree of the project",
            "a URL that the private repository's configuration gives any of its remotes",
            "naming that remote and git dupe remote remove",
            "the default remote",
            "says what Git would do there if it took it as the destination",
            "push would send private history there",
            "fetch and pull would bring the project's history into the private repository",
            "remote would configure it as a remote of the private repository",
            "it names git dupe remote -v, which lists the private remotes",
            "it takes the URL of the private repository, never the project's",
            "git dupe git for a destination you mean, which runs in an attached worktree",
            "This is a comparison of names, not a proof that a destination is private",
            "give literal pathspecs instead, and (without -X) -e <pattern> for what to keep.",
            "git dupe clean -X (without -x) is also refused, deleting nothing, when a .gitignore tracked in the index clean reads lacks a readable regular file on disk (missing, a symbolic link, a directory, or unreadable) for a proper ancestor of a hidden path",
            "whose root-relative path holds *, ?, [, or \\",
            "parent directory entries differing from its spelling byte for byte",
            "git dupe clean silences Git's advice on expanding a sparse index for the same reason",
            "git dupe hide and git dupe add are refused, changing nothing, for any path strictly below a directory holding a .git entry",
            "distinguishes a public submodule checkout (where git-dupe does not attach) from an untracked nested repository.",
            "name literal paths or a directory first and state that git dupe git runs unguarded (and for add, can stage matching project files).",
            "An explicit empty path operand (\"\") to git dupe add (or stage), status, hide, or unhide is a usage error, exit 129, before anything changes",
        ],
    ),
];

/// The explanations the screen of `git dupe help` has no room for (F10), each a section of
/// the page, by the words that state them read across their line breaks: the detail the
/// general text sheds, of the refusals of G17 and G18 above all, stands here.
#[test]
fn the_page_explains_what_the_general_text_has_no_room_for() {
    let texts = page_texts_present();
    for (heading, phrases) in PAGE_EXPLANATIONS {
        let Some((_, _, text)) = texts.iter().find(|(_, found, _)| found == heading) else {
            panic!("no page text {heading}");
        };
        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        for phrase in phrases {
            assert!(text.contains(phrase), "{heading}: missing {phrase}: {text}");
        }
        if heading == "EXAMPLES" {
            assert!(
                !text.contains("under the hidden paths alone"),
                "{heading}: still claims status --porcelain lists entries under the hidden paths alone"
            );
        }
        if heading == "WORKTREES" {
            assert!(
                !text.contains("a push sends none"),
                "{heading}: still claims unconditionally that a push sends no stashes"
            );
            assert!(
                !text.contains("diff --quiet"),
                "{heading}: still recommends silent diff --quiet"
            );
        }
        if heading == "PLAIN GIT" {
            assert!(
                !text.contains("or with :/<path>"),
                "{heading}: still recommends unguarded :/<path> from a subdirectory"
            );
            assert!(
                !text.contains("naming git dupe commit (with staged changes or --allow-empty), git dupe merge --abort while a merge stands, and git dupe merge --quit"),
                "{heading}: still leads paused-autostash guidance with commit before merge --quit"
            );
        }
    }
}
