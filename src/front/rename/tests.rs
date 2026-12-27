use super::*;

fn words(words: &[&str]) -> Vec<Vec<u8>> {
    words.iter().map(|word| word.as_bytes().to_vec()).collect()
}

fn root() -> &'static Path {
    Path::new("/w")
}

/// The moves of `typed` from the root, where `directories` stand.
fn moved(typed: &[&str], directories: &[&str]) -> Vec<(String, String)> {
    let found = moves(&words(typed), b"", root(), |path| {
        directories
            .iter()
            .any(|directory| directory.as_bytes() == path)
    });
    found
        .into_iter()
        .map(|moved| {
            (
                String::from_utf8(moved.from).unwrap(),
                String::from_utf8(moved.to).unwrap(),
            )
        })
        .collect()
}

fn pairs(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    pairs
        .iter()
        .map(|(from, to)| (from.to_string(), to.to_string()))
        .collect()
}

fn set(items: &[&str]) -> BTreeSet<Vec<u8>> {
    items.iter().map(|item| item.as_bytes().to_vec()).collect()
}

fn mv(from: &str, to: &str) -> Move {
    Move {
        from: from.as_bytes().to_vec(),
        to: to.as_bytes().to_vec(),
    }
}

#[test]
fn a_source_moves_to_the_destination_or_into_it_where_a_directory_stands() {
    assert_eq!(
        moved(&["mv", "notes", "journal"], &[]),
        pairs(&[("notes", "journal")])
    );
    assert_eq!(
        moved(&["mv", "notes/", "journal"], &["journal"]),
        pairs(&[("notes", "journal/notes")])
    );
    assert_eq!(
        moved(&["mv", "a/notes", "plans", "box"], &[]),
        pairs(&[("a/notes", "box/notes"), ("plans", "box/plans")])
    );
    assert_eq!(
        moved(&["mv", "a/notes", "."], &[]),
        pairs(&[("a/notes", "notes")])
    );
    // Options anywhere before `--` or `--end-of-options`, and everything after an operand.
    assert_eq!(
        moved(&["mv", "-v", "notes", "-f", "-k", "--", "-x"], &[]),
        pairs(&[("notes", "-x")])
    );
    assert_eq!(
        moved(&["mv", "--end-of-options", "-old", "new"], &[]),
        pairs(&[("-old", "new")])
    );
    assert_eq!(
        moved(&["mv", "-v", "--end-of-options", "-n", "-h", "box"], &[]),
        pairs(&[("-n", "box/-n"), ("-h", "box/-h")])
    );
    assert_eq!(
        moved(&["mv", "--end-of-options", "--", "new"], &[]),
        pairs(&[("--", "new")])
    );
    // From a subdirectory, the paths are the root's.
    let found = moves(
        &words(&["mv", "notes", "../journal"]),
        b"sub/",
        root(),
        |_| false,
    );
    assert_eq!(found, [mv("sub/notes", "journal")]);
}

#[test]
fn another_command_a_dry_run_a_help_request_or_one_operand_moves_nothing() {
    for typed in [
        &["mv", "-n", "notes", "journal"][..],
        &["mv", "--dry-run", "notes", "journal"],
        &["mv", "--dry", "notes", "journal"],
        &["mv", "--d", "notes", "journal"],
        &["mv", "-vn", "notes", "journal"],
        &["mv", "notes", "journal", "-n"],
        &["mv", "-n", "--end-of-options", "-old", "new"],
        &["mv", "-h"],
        &["mv", "-h", "--end-of-options", "-old", "new"],
        &["mv", "notes", "journal", "--help"],
        &["mv", "notes"],
        &["mv"],
        &["move", "notes", "journal"],
        &["mv", "notes", "../outside"],
        &[],
    ] {
        assert_eq!(moved(typed, &[]), pairs(&[]), "{typed:?}");
    }
    // After `--` or `--end-of-options`, `-n` is a path; a later `--no-dry-run` undoes a
    // dry run, and an earlier one does not.
    assert_eq!(moved(&["mv", "--", "-n", "x"], &[]), pairs(&[("-n", "x")]));
    for typed in [
        &["mv", "-n", "--no-dry-run", "notes", "journal"][..],
        &["mv", "--dry-run", "--no-d", "notes", "journal"],
    ] {
        assert_eq!(
            moved(typed, &[]),
            pairs(&[("notes", "journal")]),
            "{typed:?}"
        );
    }
    assert_eq!(
        moved(
            &[
                "mv",
                "-n",
                "--no-dry-run",
                "--end-of-options",
                "-old",
                "new",
            ],
            &[],
        ),
        pairs(&[("-old", "new")])
    );
    assert_eq!(
        moved(&["mv", "--no-dry-run", "-n", "notes", "journal"], &[]),
        pairs(&[])
    );
}

#[test]
fn affected_moves_classifies_exact_descendants_and_covered_cases() {
    // Exact listed source.
    let exact = mv("notes", "journal");
    assert_eq!(
        affected_moves(&[&exact], &set(&["notes"])),
        vec![Affected {
            source: &exact,
            kind: AffectedKind::Listed {
                moved: vec![b"notes".to_vec()],
                pairs: vec![(b"notes".to_vec(), b"journal".to_vec())],
            },
        }]
    );

    // Parent of multiple listed descendants, with one mapped path already covered by a
    // remaining unmoved listing: only uncovered pairs need hiding, while all moved `[L_i]`
    // remain in `query_paths` and `collision_of`.
    let parent = mv("local", "mine");
    let affected = affected_moves(
        &[&parent],
        &set(&["local/notes", "local/plans", "local/kept", "mine/kept"]),
    );
    assert_eq!(
        affected,
        vec![Affected {
            source: &parent,
            kind: AffectedKind::Listed {
                moved: vec![
                    b"local/kept".to_vec(),
                    b"local/notes".to_vec(),
                    b"local/plans".to_vec(),
                ],
                pairs: vec![
                    (b"local/notes".to_vec(), b"mine/notes".to_vec()),
                    (b"local/plans".to_vec(), b"mine/plans".to_vec()),
                ],
            },
        }]
    );
    assert_eq!(
        query_paths(&affected),
        vec![
            b"local/kept".to_vec(),
            b"local/notes".to_vec(),
            b"local/plans".to_vec(),
            b"mine/notes".to_vec(),
            b"mine/plans".to_vec(),
        ]
    );
    assert_eq!(
        collision_of(&affected, &set(&["local/kept/public.md"])),
        PublicCollision::AtOld
    );

    // Parent moved into a remaining listed directory is completely covered (silent).
    let into_archive = mv("local", "archive/local");
    assert!(affected_moves(&[&into_archive], &set(&["local/notes", "archive"])).is_empty());
}

#[test]
fn affected_moves_classifies_partial_mixed_and_nested_cases() {
    // Partial subdirectory moved out of a listed ancestor -> case (b).
    let partial = mv("notes/design", "journal");
    let affected = affected_moves(&[&partial], &set(&["notes"]));
    assert_eq!(
        affected,
        vec![Affected {
            source: &partial,
            kind: AffectedKind::Partial,
        }]
    );
    assert_eq!(
        query_paths(&affected),
        vec![b"notes/design".to_vec(), b"journal".to_vec()]
    );

    // Partial subdirectory moved inside the same listed ancestor or into another remaining
    // listed directory stays silent.
    let inside = mv("notes/design", "notes/other");
    assert!(affected_moves(&[&inside], &set(&["notes"])).is_empty());
    let to_archive = mv("notes/design", "archive/design");
    assert!(affected_moves(&[&to_archive], &set(&["notes", "archive"])).is_empty());

    // Mixed multi-source move: partial (b) + listed (a).
    let m_partial = mv("notes/design", "box/design");
    let m_listed = mv("plans", "box/plans");
    let mixed = affected_moves(&[&m_partial, &m_listed], &set(&["notes", "plans"]));
    assert_eq!(
        mixed,
        vec![
            Affected {
                source: &m_partial,
                kind: AffectedKind::Partial,
            },
            Affected {
                source: &m_listed,
                kind: AffectedKind::Listed {
                    moved: vec![b"plans".to_vec()],
                    pairs: vec![(b"plans".to_vec(), b"box/plans".to_vec())],
                },
            },
        ]
    );

    // Nested multi-source move `mv a/b a dst` assigns `a/b` to `a/b -> dst/b`, not `a`.
    let inner = mv("a/b", "dst/b");
    let outer = mv("a", "dst/a");
    assert_eq!(
        affected_moves(&[&inner, &outer], &set(&["a/b"])),
        vec![Affected {
            source: &inner,
            kind: AffectedKind::Listed {
                moved: vec![b"a/b".to_vec()],
                pairs: vec![(b"a/b".to_vec(), b"dst/b".to_vec())],
            },
        }]
    );
    // When only `a` is listed, `mv a/b a dst` covers both `dst/b` (partial) and `dst/a` (listed).
    assert_eq!(
        affected_moves(&[&inner, &outer], &set(&["a"])),
        vec![
            Affected {
                source: &inner,
                kind: AffectedKind::Partial,
            },
            Affected {
                source: &outer,
                kind: AffectedKind::Listed {
                    moved: vec![b"a".to_vec()],
                    pairs: vec![(b"a".to_vec(), b"dst/a".to_vec())],
                },
            },
        ]
    );
}

#[test]
fn the_line_names_hide_of_the_new_place_then_unhide_of_the_old() {
    let one = mv("notes", "my journal");
    let affected = affected_moves(&[&one], &set(&["notes"]));
    let text = String::from_utf8(line(&affected, PublicCollision::None)).unwrap();
    let hide = text.find("'git dupe hide -- \"my journal\"'").unwrap();
    let unhide = text.find("'git dupe unhide -- notes'").unwrap();
    assert!(hide < unhide, "{text}");
    assert!(text.contains("run from the root"), "{text}");
    assert!(text.ends_with("move the listing with it"), "{text}");

    let two = mv(":plans", "box/:plans");
    let affected = affected_moves(&[&one, &two], &set(&["notes", ":plans"]));
    let text = String::from_utf8(line(&affected, PublicCollision::None)).unwrap();
    assert!(
        text.contains("'git dupe hide -- \"my journal\" box/:plans'"),
        "{text}"
    );
    assert!(
        text.contains("'git dupe unhide -- notes ./:plans'"),
        "{text}"
    );
    assert!(text.ends_with("move the listing with them"), "{text}");

    // Partial subtree move: advises checking new place first, hides new place, never unhides.
    let partial = mv("notes/design", "journal");
    let affected = affected_moves(&[&partial], &set(&["notes"]));
    let text = String::from_utf8(line(&affected, PublicCollision::None)).unwrap();
    assert!(
        text.contains("check what stands at journal first"),
        "{text}"
    );
    assert!(text.contains("'git dupe hide -- journal'"), "{text}");
    assert!(!text.contains("unhide"), "{text}");

    // Mixed partial + listed: checks partial new place first, hides both, unhides only listed.
    let m_partial = mv("notes/design", "box/design");
    let m_listed = mv("plans", "box/plans");
    let mixed = affected_moves(&[&m_partial, &m_listed], &set(&["notes", "plans"]));
    let text = String::from_utf8(line(&mixed, PublicCollision::None)).unwrap();
    assert!(
        text.contains("check what stands at box/design first"),
        "{text}"
    );
    assert!(
        text.contains("'git dupe hide -- box/design box/plans'"),
        "{text}"
    );
    assert!(text.contains("'git dupe unhide -- plans'"), "{text}");
    assert!(!text.contains("unhide -- notes"), "{text}");
}

#[test]
fn a_path_hide_would_refuse_as_a_pattern_gets_the_edit_of_gitdupe() {
    let starred = mv("notes", "journal[1]");
    let affected = affected_moves(&[&starred], &set(&["notes"]));
    let text = String::from_utf8(line(&affected, PublicCollision::None)).unwrap();
    assert!(!text.contains("git dupe hide"), "{text}");
    assert!(!text.contains("git dupe unhide"), "{text}");
    assert!(
        text.contains("edit .gitdupe so that it lists journal[1] in place of notes"),
        "{text}"
    );
    assert!(text.contains("'git dupe add -- .gitdupe'"), "{text}");

    // Partial (b) destination holding `[` advises checking first and adding only (no removal).
    let partial_starred = mv("notes/design", "journal[1]");
    let affected = affected_moves(&[&partial_starred], &set(&["notes"]));
    let text = String::from_utf8(line(&affected, PublicCollision::None)).unwrap();
    assert!(!text.contains("git dupe hide"), "{text}");
    assert!(!text.contains("unhide"), "{text}");
    assert!(
        text.contains("check what stands at journal[1] first"),
        "{text}"
    );
    assert!(text.contains("edit .gitdupe to add journal[1]"), "{text}");
    assert!(text.contains("'git dupe add -- .gitdupe'"), "{text}");

    // Partial (b) whose *source* held `[` but whose destination is plain still offers `hide`.
    let partial_source_starred = mv("notes/des[1]", "journal");
    let affected = affected_moves(&[&partial_source_starred], &set(&["notes"]));
    let text = String::from_utf8(line(&affected, PublicCollision::None)).unwrap();
    assert!(text.contains("'git dupe hide -- journal'"), "{text}");

    // Mixed (a) + (b) with pattern destination edits `.gitdupe` to add both and remove only (a).
    let m_partial = mv("notes/design", "box[1]/design");
    let m_listed = mv("plans", "box[1]/plans");
    let mixed = affected_moves(&[&m_partial, &m_listed], &set(&["notes", "plans"]));
    let text = String::from_utf8(line(&mixed, PublicCollision::None)).unwrap();
    assert!(
        text.contains("check what stands at box[1]/design first"),
        "{text}"
    );
    assert!(
        text.contains("edit .gitdupe to add box[1]/design and box[1]/plans and remove plans"),
        "{text}"
    );
    assert!(text.contains("'git dupe add -- .gitdupe'"), "{text}");
}

#[test]
fn where_hide_would_refuse_the_new_place_the_line_names_each_move_back() {
    let one = mv("notes", "journal");
    let affected_one = affected_moves(&[&one], &set(&["notes"]));
    let text = String::from_utf8(line(&affected_one, PublicCollision::AtNew)).unwrap();
    assert!(!text.contains("'git dupe hide"), "{text}");
    assert!(text.contains("git dupe hide refuses it"), "{text}");
    assert!(
        text.ends_with("run from the root, 'git dupe mv -- journal notes' moves it back"),
        "{text}"
    );

    let two = mv("a b", "box/a b");
    let affected_two = affected_moves(&[&one, &two], &set(&["notes", "a b"]));
    let text = String::from_utf8(line(&affected_two, PublicCollision::AtNew)).unwrap();
    assert!(
        text.ends_with(
            "'git dupe mv -- journal notes' and 'git dupe mv -- \"box/a b\" \"a b\"' move them back"
        ),
        "{text}"
    );

    // Moving a parent of multiple listed descendants offers moving the source operand back
    // once (`mine` -> `local`), never descendant paths, and ignores unrelated sibling hits.
    let parent = mv("local", "mine");
    let affected_parent = affected_moves(&[&parent], &set(&["local/notes", "local/plans"]));
    assert_eq!(
        collision_of(&affected_parent, &set(&["local/public.txt"])),
        PublicCollision::None
    );
    assert_eq!(
        collision_of(&affected_parent, &set(&["local/notes/shared.md"])),
        PublicCollision::AtOld
    );
    let text = String::from_utf8(line(&affected_parent, PublicCollision::AtOld)).unwrap();
    assert!(!text.contains("mine/notes local/notes"), "{text}");
    assert!(
        text.ends_with("run from the root, 'git dupe mv -- mine local' moves them back"),
        "{text}"
    );

    // When public Git tracks a path only under the old name, `hide` would not refuse
    // the new name; the line explains the tracked old path without claiming disk
    // movement and offers move-back.
    let old = String::from_utf8(line(&affected_one, PublicCollision::AtOld)).unwrap();
    assert!(!old.contains("'git dupe hide"), "{old}");
    assert!(!old.contains("git dupe hide refuses it"), "{old}");
    assert!(!old.contains("which moved with it"), "{old}");
    assert!(old.contains("where it stood"), "{old}");
    assert!(old.contains("could hide a publicly tracked file"), "{old}");
    assert!(
        old.ends_with("run from the root, 'git dupe mv -- journal notes' moves it back"),
        "{old}"
    );
    let both = String::from_utf8(line(&affected_one, PublicCollision::Both)).unwrap();
    assert!(!both.contains("'git dupe hide"), "{both}");
    assert!(!both.contains("which moved with it"), "{both}");
    assert!(both.contains("where it stood"), "{both}");
    assert!(both.contains("git dupe hide refuses it"), "{both}");
    assert!(
        both.ends_with("run from the root, 'git dupe mv -- journal notes' moves it back"),
        "{both}"
    );
}

#[test]
fn several_paths_are_listed_with_commas_and_a_final_and() {
    assert_eq!(listing(&[b"a"]), b"a");
    assert_eq!(listing(&[b"a", b"b"]), b"a and b");
    assert_eq!(listing(&[b"a", b"b", b"c"]), b"a, b, and c");
}
