use super::target::{split_pattern_dir, usable_dir};
use super::*;

fn words(words: &[&[u8]]) -> Vec<Vec<u8>> {
    words.iter().map(|word| word.to_vec()).collect()
}

fn paths<'w>(words: &[&'w [u8]]) -> Asked<'w> {
    Asked::Paths(words.to_vec())
}

#[test]
fn every_word_is_a_path_and_after_the_end_of_options_a_dashed_one_too() {
    for (given, expected) in [
        (&[&b"notes/"[..]][..], &[&b"notes/"[..]][..]),
        (&[b"a", b"b", b"a"], &[b"a", b"b", b"a"]),
        (&[b"--", b"-x"], &[b"-x"]),
        // The first `--` ends the options; a later one is a path.
        (&[b"a", b"--", b"-h", b"--"], &[b"a", b"-h", b"--"]),
        (
            &[b"caf\xe9", b"a b\r", b"x!#\\"],
            &[b"caf\xe9", b"a b\r", b"x!#\\"],
        ),
        (&[b"../x", b"/abs", b"a:b"], &[b"../x", b"/abs", b"a:b"]),
    ] {
        assert_eq!(read(&words(given)), paths(expected), "{given:?}");
    }
}

#[test]
fn a_help_request_anywhere_before_the_end_of_options_decides() {
    for request in [
        &[&b"-h"[..]][..],
        &[b"--help"],
        &[b"x", b"-h"],
        &[b"-f", b"--help"],
        &[b"a*", b"-h"],
        &[b"", b"-h"],
        &[b"", b"--help"],
        &[b"x", b"-h", b"--", b"y"],
    ] {
        assert_eq!(read(&words(request)), Asked::Help, "{request:?}");
    }
}

#[test]
fn an_option_no_path_and_a_word_that_is_no_literal_path_are_misuses_naming_it() {
    let word = |word: &'static [u8]| word;
    for (misuse, fault) in [
        (&[][..], Fault::NoPath),
        (&[&b"--"[..]], Fault::NoPath),
        (&[b"-f", b"x"], Fault::Option(word(b"-f"))),
        (&[b"x", b"--force"], Fault::Option(word(b"--force"))),
        (&[b"-"], Fault::Option(word(b"-"))),
        (&[b""], Fault::Empty),
        (&[b"--", b""], Fault::Empty),
        (&[b"one", b""], Fault::Empty),
        (&[b"--", b"", b"-h"], Fault::Empty),
        (&[b"a*"], Fault::Pattern(word(b"a*"))),
        (&[b"a?"], Fault::Pattern(word(b"a?"))),
        (&[b"a[1]"], Fault::Pattern(word(b"a[1]"))),
        (&[b"--", b"x*"], Fault::Pattern(word(b"x*"))),
        (&[b":/x"], Fault::Magic(word(b":/x"))),
        (&[b":x"], Fault::Magic(word(b":x"))),
        (&[b"x", b"--", b":"], Fault::Magic(word(b":"))),
        // A newline is found before anything that would name the word.
        (&[b"a\nb"], Fault::Newline),
        (&[b"-\n"], Fault::Newline),
        (&[b"*\n"], Fault::Newline),
    ] {
        assert_eq!(read(&words(misuse)), Asked::Misused(fault), "{misuse:?}");
    }
}

#[test]
fn what_still_hides_a_path_given_to_unhide_is_what_its_lines_leave() {
    let paths = |paths: &[&[u8]]| -> Vec<Vec<u8>> { paths.iter().map(|p| p.to_vec()).collect() };
    let listed = paths(&[b"notes", b"notes/sub", b"a", b"a/b/c", b".env"]);
    let tracked: BTreeSet<Vec<u8>> = paths(&[b".env", b"docs/x.md", b"notes/sub/t.md"])
        .into_iter()
        .collect();
    let given = paths(&[b"notes/sub", b"a", b"a/b/c/d", b".env", b"docs", b"typo"]);
    for (path, expected) in [
        (&b".env"[..], Stays::Tracked),
        // A listed path above outranks the tracked files below.
        (b"notes/sub", Stays::Below(b"notes".to_vec())),
        // `a` goes with this `unhide`; `a/b/c` stays.
        (b"a/b/c/d", Stays::Below(b"a/b/c".to_vec())),
        (b"docs", Stays::TrackedBelow),
        (b"a", Stays::Nothing),
        (b"typo", Stays::Nothing),
        // Below means below a whole component.
        (b"doc", Stays::Nothing),
    ] {
        let found = stays(&listed, &tracked, &given, path);
        assert_eq!(found, expected, "{}", path.escape_ascii());
    }
}

#[test]
fn an_unhide_hint_says_what_became_of_the_line_and_never_that_a_path_is_visible() {
    let removed = |stays| unhidden_line(b"p", true, &stays);
    assert_eq!(
        removed(Stays::Nothing),
        b"p is no longer listed in .gitdupe"
    );
    assert_eq!(
        unhidden_line(b"p", false, &Stays::Nothing),
        b"p is not listed in .gitdupe; there is no line to remove"
    );
    let lines = [
        removed(Stays::Tracked),
        removed(Stays::Below(b"q".to_vec())),
        removed(Stays::TrackedBelow),
        unhidden_line(b"p", false, &Stays::Tracked),
    ];
    assert!(lines[0].ends_with(b"it stays hidden, because the private repository tracks it"));
    assert!(lines[1].ends_with(b"it stays hidden below q, which .gitdupe lists"));
    assert!(lines[2].ends_with(b"files below it that the private repository tracks stay hidden"));
    for line in &lines {
        assert!(
            !line.windows(7).any(|part| part == b"visible"),
            "{}",
            line.escape_ascii()
        );
    }
}

#[test]
fn only_hide_sends_the_developer_to_add_and_never_for_a_tracked_path() {
    let holds = |line: &[u8], part: &[u8]| line.windows(part.len()).any(|at| at == part);
    let hint = |hiding, tracked, standing: Standing| {
        newly_hidden(b"p", tracked, hiding, || standing.clone(), |_| false)
    };
    let present = hint(Hiding::Hide, false, Standing::Something);
    let absent = hint(Hiding::Hide, false, Standing::Nothing);
    let linked = hint(Hiding::Hide, false, Standing::BeyondALink(b"l".to_vec()));
    let by_add = hint(Hiding::Add, false, Standing::Something);
    let tracked = hint(Hiding::Hide, true, Standing::Something);
    for line in [&present, &absent, &linked, &by_add, &tracked] {
        assert!(line.starts_with(b"p "), "{}", line.escape_ascii());
        assert!(
            holds(line, b"'git dupe unhide -- p'"),
            "{}",
            line.escape_ascii()
        );
    }
    assert!(holds(
        &present,
        b"run from the root, 'git dupe add -- p' versions it"
    ));
    assert!(!holds(&present, b"nothing stands"));
    assert!(holds(&absent, b"nothing stands there yet"));
    assert!(holds(
        &absent,
        b"run 'git dupe status' from the root before public staging"
    ));
    assert!(holds(
        &absent,
        b"exposure warnings, such as a .gitignore '!' rule"
    ));
    assert!(!holds(&present, b"before public staging"));
    assert!(holds(
        &absent,
        b"run from the root, 'git dupe add -- p' versions it"
    ));
    // Git's `add` refuses an ignored path without `-f` (G15): both offers say so.
    for line in [&present, &absent] {
        assert!(
            holds(
                line,
                b"or 'git dupe add -f -- p' where Git refuses that as ignored"
            ),
            "{}",
            line.escape_ascii()
        );
    }
    // Git's `add` refuses a path beyond a symbolic link whatever its options (S4).
    assert!(holds(&linked, b"beyond the symbolic link l,"));
    assert!(!holds(&linked, b"git dupe add"));
    assert!(!holds(&by_add, b"git dupe add"));
    assert!(!holds(&tracked, b"git dupe add"));
    assert!(!holds(&tracked, b"now hidden"));
}

#[test]
fn metacharacter_directory_hints_use_dash_c_when_usable_and_prose_otherwise() {
    let holds = |line: &[u8], part: &[u8]| line.windows(part.len()).any(|at| at == part);
    // Splits at the deepest component holding `*`, `?`, or `[`, so nonexistent subdirs
    // under `app/[slug]` still enter the existing `app/[slug]`.
    assert_eq!(
        split_pattern_dir(b"app/[slug]/draft"),
        Some((b"app/[slug]".to_vec(), b"draft".to_vec(), false))
    );
    assert_eq!(
        split_pattern_dir(b"app/[slug]/sub/draft"),
        Some((b"app/[slug]".to_vec(), b"sub/draft".to_vec(), false))
    );
    assert_eq!(
        split_pattern_dir(b"app/*route*/?x/draft"),
        Some((b"app/*route*/?x".to_vec(), b"draft".to_vec(), false))
    );
    assert_eq!(
        split_pattern_dir(b"app/[slug]"),
        Some((b"app/[slug]".to_vec(), b".".to_vec(), true))
    );
    assert_eq!(split_pattern_dir(b"plain/path"), None);

    // Usable directory: offers `-C <quoted dir> dupe <cmd> -- <rel>`.
    let line = newly_hidden(
        b"app/[slug]/draft",
        false,
        Hiding::Hide,
        || Standing::Something,
        |dir| dir == b"app/[slug]",
    );
    assert!(
        holds(
            &line,
            b"run from the root, 'git -C \"app/[slug]\" dupe add -- draft' versions it"
        ),
        "{}",
        line.escape_ascii()
    );
    assert!(
        holds(
            &line,
            b", or 'git -C \"app/[slug]\" dupe add -f -- draft' where Git refuses that as ignored, \
              and 'git -C \"app/[slug]\" dupe unhide -- draft' stops hiding it"
        ),
        "{}",
        line.escape_ascii()
    );

    // Leading `:` in relative tail becomes `./:colon`, and quotes/bangs in dir are shell-quoted.
    let colon = newly_hidden(
        b"app/[slug] it's!/:colon",
        false,
        Hiding::Hide,
        || Standing::Something,
        |dir| dir == b"app/[slug] it's!",
    );
    assert!(
        holds(
            &colon,
            b"'git -C 'app/[slug] it'\\''s!' dupe add -- ./:colon'"
        ),
        "{}",
        colon.escape_ascii()
    );
    assert!(
        holds(
            &colon,
            b"'git -C 'app/[slug] it'\\''s!' dupe unhide -- ./:colon'"
        ),
        "{}",
        colon.escape_ascii()
    );

    // Last component holding `[` (from `hide .`): `add` uses `./.` (G13 literal operand,
    // refusing ignored paths as any other literal operand does), while `unhide` uses `.`.
    let dot = newly_hidden(
        b"app/[slug]",
        false,
        Hiding::Hide,
        || Standing::Something,
        |dir| dir == b"app/[slug]",
    );
    assert!(
        holds(
            &dot,
            b"'git -C \"app/[slug]\" dupe add -- ./.' versions it, or 'git -C \"app/[slug]\" \
              dupe add -f -- ./.' where Git refuses that as ignored, and 'git -C \"app/[slug]\" \
              dupe unhide -- .' stops hiding it"
        ),
        "{}",
        dot.escape_ascii()
    );

    // Unusable directory (e.g. nested repo, symlink, or missing dir): non-command prose,
    // never an unrunnable `git dupe add/unhide -- "app/[slug]..."`.
    for (tracked, hiding, standing) in [
        (false, Hiding::Hide, Standing::Something),
        (false, Hiding::Hide, Standing::Nothing),
        (
            false,
            Hiding::Hide,
            Standing::BeyondALink(b"app/[slug]".to_vec()),
        ),
        (false, Hiding::Add, Standing::Something),
        (true, Hiding::Hide, Standing::Something),
    ] {
        let prose = newly_hidden(
            b"app/[slug]/draft",
            tracked,
            hiding,
            || standing.clone(),
            |_| false,
        );
        assert!(
            !holds(&prose, b"git dupe unhide"),
            "{}",
            prose.escape_ascii()
        );
        assert!(!holds(&prose, b"git -C "), "{}", prose.escape_ascii());
        assert!(
            holds(&prose, b"'git dupe add -- .gitdupe'"),
            "{}",
            prose.escape_ascii()
        );
        let is_absent =
            !tracked && matches!(hiding, Hiding::Hide) && matches!(standing, Standing::Nothing);
        assert_eq!(
            holds(
                &prose,
                b"run 'git dupe status' from the root before public staging"
            ),
            is_absent,
            "{}",
            prose.escape_ascii()
        );
        assert_eq!(
            holds(&prose, b"exposure warnings, such as a .gitignore '!' rule"),
            is_absent,
            "{}",
            prose.escape_ascii()
        );
    }

    // `route_to_private_with` neutralizes `GIT_ICASE_PATHSPECS` and uses `-C` for bracketed dirs.
    let icase_route = route_to_private_with(Some(b"notes"), true, |_| false);
    assert!(
        holds(
            &icase_route,
            b"run from the root, 'GIT_ICASE_PATHSPECS=0 git rm --cached -- notes' first, "
        ),
        "{}",
        icase_route.escape_ascii()
    );
    let bracket_route = route_to_private_with(Some(b"app/[slug]/pub.txt"), true, |dir| {
        dir == b"app/[slug]"
    });
    assert!(
        holds(
            &bracket_route,
            b"'GIT_ICASE_PATHSPECS=0 git --no-literal-pathspecs rm --cached -- \":(literal)app/[slug]/pub.txt\"'"
        ),
        "{}",
        bracket_route.escape_ascii()
    );
    assert!(
        holds(
            &bracket_route,
            b"then 'git -C \"app/[slug]\" dupe add -- pub.txt' makes it private, or 'git -C \"app/[slug]\" dupe add -f -- pub.txt' where the project ignores it"
        ),
        "{}",
        bracket_route.escape_ascii()
    );
    // When the bracketed directory itself is the refused path (e.g. a publicly tracked file
    // replaced on disk by a directory), `route_to_private_with` offers `add -- ./.` (G13's
    // literal operand) so it hides and stages the directory instead of printing an empty-scope
    // hint.
    let dot_route = route_to_private_with(Some(b"box[1]"), false, |dir| dir == b"box[1]");
    assert!(
        holds(
            &dot_route,
            b"then 'git -C \"box[1]\" dupe add -- ./.' makes it private, or 'git -C \"box[1]\" dupe add -f -- ./.' where the project ignores it"
        ),
        "{}",
        dot_route.escape_ascii()
    );

    // Publicly tracked `.gitdupe` refusal neutralizes `GIT_ICASE_PATHSPECS` when active.
    let empty = BTreeSet::new();
    assert!(holds(
        &refusal_line(Refusal::TracksGitdupe, false, &empty),
        b"run 'git rm --cached .gitdupe' from the root first"
    ));
    assert!(holds(
        &refusal_line(Refusal::TracksGitdupe, true, &empty),
        b"run 'GIT_ICASE_PATHSPECS=0 git rm --cached -- .gitdupe' from the root first"
    ));
}

#[test]
fn the_route_to_private_names_the_deletion_and_then_add() {
    let holds = |line: &[u8], part: &[u8]| line.windows(part.len()).any(|at| at == part);
    let general = route_to_private(None);
    let whole = route_to_private(Some(b"-p"));
    for line in [&general, &whole] {
        let at = |part: &[u8]| line.windows(part.len()).position(|at| at == part);
        let (Some(rm), Some(add)) = (at(b"'git rm --cached"), at(b"'git dupe add")) else {
            panic!("{}", line.escape_ascii());
        };
        assert!(rm < add, "{}", line.escape_ascii());
        assert!(holds(line, b"a deletion from the project"));
        assert!(holds(line, b"every other clone"));
        assert!(!holds(line, b"--cached' first makes"));
    }
    assert!(general.starts_with(b"such a path becomes private one file at a time: "));
    assert!(whole.starts_with(b"run from the root, 'git rm --cached -- -p' first, "));
    assert!(whole.ends_with(
        b"then 'git dupe add -- -p' makes it private, \
          or 'git dupe add -f -- -p' where the project ignores it"
    ));
    assert!(general.ends_with(b"then 'git dupe add' of it, with -f where the project ignores it"));
}

#[test]
fn a_fault_names_the_word_as_typed_on_one_line() {
    let word = &b"caf\xe9 *"[..];
    for fault in [
        Fault::Option(word),
        Fault::Pattern(word),
        Fault::Magic(word),
        Fault::Root(word),
        Fault::Outside(word),
    ] {
        assert!(fault.text().starts_with(b"'caf\xe9 *' "), "{fault:?}");
        assert!(!fault.text().contains(&b'\n'), "{fault:?}");
    }
    for fault in [Fault::NoPath, Fault::Newline] {
        assert!(!fault.text().contains(&b'\n'), "{fault:?}");
    }
    assert!(Fault::Empty.text().starts_with(b"'' "));
    assert!(!Fault::Empty.text().contains(&b'\n'));
}

#[test]
fn usable_dir_requires_a_real_directory_beyond_no_link_and_outside_any_nested_repo() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static COUNTER: AtomicUsize = AtomicUsize::new(0);

    struct Scratch(std::path::PathBuf);
    impl Scratch {
        fn new() -> Self {
            let base = std::env::temp_dir();
            let pid = std::process::id();
            loop {
                let n = COUNTER.fetch_add(1, Ordering::Relaxed);
                let path = base.join(format!("git-dupe-hide-dir-{pid}-{n}"));
                match fs::create_dir(&path) {
                    Ok(()) => return Self(path),
                    Err(err) if err.kind() == io::ErrorKind::AlreadyExists => continue,
                    Err(err) => panic!("{}: {err}", path.display()),
                }
            }
        }
    }
    impl Drop for Scratch {
        fn drop(&mut self) {
            if let Err(err) = fs::remove_dir_all(&self.0)
                && !std::thread::panicking()
            {
                panic!("cleanup failed for {}: {err}", self.0.display());
            }
        }
    }

    let scratch = Scratch::new();
    let root = scratch.0.join("root");
    fs::create_dir_all(root.join("app/[slug]")).unwrap();
    fs::write(root.join("file"), b"").unwrap();
    fs::create_dir_all(root.join("nested[/.git")).unwrap();
    fs::create_dir_all(root.join("nested[/sub")).unwrap();
    // Bare nested Git directory (`HEAD`, `objects/`, `refs/`) and reftable variant.
    fs::create_dir_all(root.join("cache[1]/objects")).unwrap();
    fs::create_dir_all(root.join("cache[1]/refs")).unwrap();
    fs::create_dir_all(root.join("cache[1]/sub")).unwrap();
    fs::write(root.join("cache[1]/HEAD"), b"ref: refs/heads/main\n").unwrap();
    fs::create_dir_all(root.join("reftable[1]/objects")).unwrap();
    fs::create_dir_all(root.join("reftable[1]/reftable")).unwrap();
    fs::write(root.join("reftable[1]/HEAD"), b"ref: refs/heads/.invalid\n").unwrap();
    fs::create_dir_all(scratch.0.join("elsewhere/[slug]")).unwrap();
    let _ = crate::links_and_modes::symlink(scratch.0.join("elsewhere"), root.join("link"));

    assert!(usable_dir(&root, b"app/[slug]"));
    assert!(!usable_dir(&root, b"missing/[slug]"));
    assert!(!usable_dir(&root, b"file"));
    assert!(!usable_dir(&root, b"nested["));
    assert!(!usable_dir(&root, b"nested[/sub"));
    assert!(!usable_dir(&root, b"cache[1]"));
    assert!(!usable_dir(&root, b"cache[1]/sub"));
    assert!(!usable_dir(&root, b"reftable[1]"));
    if root
        .join("link")
        .symlink_metadata()
        .is_ok_and(|meta| meta.file_type().is_symlink())
    {
        assert!(!usable_dir(&root, b"link"));
        assert!(!usable_dir(&root, b"link/[slug]"));
    }
}
