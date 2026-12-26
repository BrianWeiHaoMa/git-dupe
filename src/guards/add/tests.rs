use super::*;

fn paths(paths: &[&[u8]]) -> Vec<Vec<u8>> {
    paths.iter().map(|path| path.to_vec()).collect()
}

fn set(paths: &[&[u8]]) -> BTreeSet<Vec<u8>> {
    paths.iter().map(|path| path.to_vec()).collect()
}

fn form(path: &[u8]) -> Operand {
    Operand::Form(path.to_vec())
}

fn literal(path: &[u8]) -> Operand {
    Operand::Literal(path.to_vec())
}

const GITDUPE: &[u8] = b".gitdupe";

const REGION: [&[u8]; 5] = [
    b".env.local",
    b".gitdupe",
    b".vscode",
    b"docs/notes.md",
    b"notes",
];

fn scoped(operands: &[Operand], all: bool) -> Scoped {
    scope(&paths(&REGION), &set(&REGION), GITDUPE, operands, all)
}

/// The region `.gitdupe` alone, with `hidden` the hidden paths.
fn bare(hidden: &[&[u8]], operands: &[Operand], all: bool) -> Scoped {
    scope(&paths(&[GITDUPE]), &set(hidden), GITDUPE, operands, all)
}

fn of(forms: &[&[u8]], literals: &[&[u8]]) -> Scoped {
    Scoped::Scope(Scope {
        literals: paths(literals),
        forms: paths(forms),
    })
}

#[test]
fn a_form_acts_on_the_hidden_paths_under_its_path_and_the_root_on_all_of_them() {
    // The root form, `.` at the root, and the all-flag without an operand.
    assert_eq!(scoped(&[form(b"")], false), of(&REGION, &[]));
    assert_eq!(scoped(&[], true), of(&REGION, &[]));
    // `.` from a directory holding hidden paths, below a hidden path, and beside one.
    assert_eq!(
        scoped(&[form(b"docs")], false),
        of(&[b"docs/notes.md"], &[])
    );
    assert_eq!(
        scoped(&[form(b"notes/sub")], false),
        of(&[b"notes/sub"], &[])
    );
    assert_eq!(scoped(&[form(b"notes")], false), of(&[b"notes"], &[]));
    // Each path once over several forms.
    assert_eq!(
        scoped(&[form(b"notes"), form(b""), form(b"notes")], false),
        of(&REGION, &[])
    );
}

#[test]
fn with_an_operand_the_all_flag_brings_nothing_in() {
    assert_eq!(scoped(&[literal(b"scratch")], true), of(&[], &[b"scratch"]));
    assert_eq!(scoped(&[form(b"src")], true), Scoped::NothingHidden);
    assert_eq!(scoped(&[form(b"notes")], true), of(&[b"notes"], &[]));
}

#[test]
fn without_an_operand_or_the_all_flag_the_words_are_unchanged() {
    assert_eq!(scoped(&[], false), Scoped::Unchanged);
    assert_eq!(bare(&[GITDUPE], &[], false), Scoped::Unchanged);
}

#[test]
fn forms_with_nothing_hidden_but_gitdupe_under_them_run_nothing() {
    // An empty scope, from a directory with nothing hidden.
    assert_eq!(scoped(&[form(b"src")], false), Scoped::NothingHidden);
    // `.gitdupe` alone.
    for operands in [&[form(b"")][..], &[], &[form(b""), form(b"src")]] {
        assert_eq!(bare(&[GITDUPE], operands, true), Scoped::NothingHidden);
    }
    // A literal operand beside a form is always a run.
    assert_eq!(
        bare(&[GITDUPE], &[form(b""), literal(b"x")], false),
        Scoped::Scope(Scope {
            literals: paths(&[b"x"]),
            forms: paths(&[GITDUPE]),
        })
    );
    // A file privately tracked below a directory standing at `.gitdupe` is hidden,
    // and the forms that reach `.gitdupe` stage it; one that does not finds nothing.
    let below: &[&[u8]] = &[GITDUPE, b".gitdupe/x"];
    assert_eq!(
        bare(below, &[form(b"")], false),
        Scoped::Scope(Scope {
            literals: Vec::new(),
            forms: paths(&[GITDUPE]),
        })
    );
    assert_eq!(bare(below, &[], true), bare(below, &[form(b"")], false));
    assert_eq!(bare(below, &[form(b"src")], false), Scoped::NothingHidden);
}

#[test]
fn a_path_both_brought_in_by_a_form_and_named_is_a_literal_operand() {
    assert_eq!(
        scoped(
            &[
                form(b""),
                literal(b"notes"),
                literal(b"x"),
                literal(b"notes")
            ],
            false
        ),
        of(
            &[b".env.local", b".gitdupe", b".vscode", b"docs/notes.md"],
            &[b"notes", b"x"]
        )
    );
}

fn scope_of(literals: &[&[u8]], forms: &[&[u8]]) -> Scope {
    Scope {
        literals: paths(literals),
        forms: paths(forms),
    }
}

#[test]
fn the_skipped_set_is_what_the_project_tracks_under_the_scope_and_the_private_one_does_not() {
    let scope = scope_of(&[b"README.md", b"conf"], &[b".gitdupe", b"notes"]);
    let publicly_tracked = set(&[
        b".gitdupe",
        b"README.md",
        b"conf/local.ini",
        b"docs/design.md",
        b"notes/both.md",
        b"notes/shared.md",
        b"notes-old/x",
    ]);
    let privately_tracked = set(&[b"notes/both.md", b"notes/a.md"]);
    let skipped = skipped(&scope, &publicly_tracked, &privately_tracked);
    assert_eq!(
        skipped,
        paths(&[
            b".gitdupe",
            b"README.md",
            b"conf/local.ini",
            b"notes/shared.md"
        ])
    );
    // Only a literal operand that is itself a skipped path is refused.
    assert_eq!(refused(&scope, &skipped), Some(&b"README.md"[..]));
    let directory = scope_of(&[b"conf", b"notes/shared.md"], &[]);
    assert_eq!(refused(&directory, &skipped), Some(&b"notes/shared.md"[..]));
    assert_eq!(refused(&scope_of(&[b"conf"], &[b"notes"]), &skipped), None);
    // A form's path is skipped, not refused.
    assert_eq!(refused(&scope_of(&[], &[b".gitdupe"]), &skipped), None);
}

#[test]
fn a_forms_path_loses_its_pathspec_beyond_a_link_or_where_nothing_private_is_left_to_add() {
    let scope = scope_of(
        &[b"lit", b"link/lit", b"gone-literal"],
        &[b"gone", b"held", b"link/x", b"new", b"notes", b"scratch"],
    );
    let privately_tracked = set(&[b"gone/a.md", b"held/a.md", b"link/x/a.md"]);
    let found = Found {
        beyond_a_link: set(&[b"link/x", b"link/lit", b"link/skipped"]),
        absent: set(&[b"gone", b"new", b"gone-literal"]),
    };
    let skipped = paths(&[b"link/skipped", b"notes/shared.md"]);
    let kept = Pathspecs::kept(
        &scope,
        &skipped,
        &privately_tracked,
        &BTreeSet::new(),
        &found,
        false,
    );
    // `new` has nothing at it and nothing private below; `gone` still holds a
    // privately tracked file whose deletion Git stages; a literal operand is kept
    // whatever `lstat` found.
    assert_eq!(
        kept.first,
        paths(&[
            b"lit",
            b"link/lit",
            b"gone-literal",
            b"gone",
            b"held",
            b"notes",
            b"scratch"
        ])
    );
    assert_eq!(kept.exclusions, paths(&[b"notes/shared.md"]));
    // Under `-u`, `--update`, or `--refresh`, a path with nothing private at or below
    // it is dropped even where something stands.
    let updating = Pathspecs::kept(
        &scope,
        &skipped,
        &privately_tracked,
        &BTreeSet::new(),
        &found,
        true,
    );
    assert_eq!(
        updating.first,
        paths(&[b"lit", b"link/lit", b"gone-literal", b"gone", b"held"])
    );
}

#[test]
fn skipped_exclusions_strictly_below_private_submodules_are_dropped_before_ignore_checks() {
    let scope = scope_of(&[], &[b"file_entry", b"notes", b"sub", b"sub-other"]);
    let privately_tracked = set(&[b"file_entry", b"sub", b"notes/a.md"]);
    let skipped = paths(&[
        b"file_entry/public.txt",
        b"notes/shared.md",
        b"sub-other/public.txt",
        b"sub/public.txt",
        b"sub/deep/public.txt",
    ]);
    assert!(needs_private_submodules(&skipped, &privately_tracked));
    assert!(!needs_private_submodules(
        &paths(&[b"notes/shared.md", b"sub-other/public.txt"]),
        &privately_tracked
    ));
    let submodules = set(&[b"sub"]);
    let kept = Pathspecs::kept(
        &scope,
        &skipped,
        &privately_tracked,
        &submodules,
        &Found::default(),
        false,
    );
    // Paths strictly below a `160000` entry are dropped; sibling names (`sub-other/...`)
    // and paths below a non-submodule index entry (`file_entry/...`) stay.
    assert_eq!(
        kept.exclusions,
        paths(&[
            b"file_entry/public.txt",
            b"notes/shared.md",
            b"sub-other/public.txt",
        ])
    );
}

#[test]
fn the_question_asks_about_kept_forms_and_exclusions_and_moves_private_ones_to_a_second_run() {
    let scope = scope_of(
        &[b".vscode", b"x"],
        &[b".env.local", b".gitdupe", b"build", b"notes"],
    );
    let privately_tracked = set(&[b".env.local", b".gitdupe", b".vscode/settings.json"]);
    let skipped = paths(&[b"notes/shared.log", b"notes/shared.md"]);
    let found = Found::default();
    let kept = Pathspecs::kept(
        &scope,
        &skipped,
        &privately_tracked,
        &BTreeSet::new(),
        &found,
        false,
    );
    // A literal operand is never asked about, ignored or not.
    assert_eq!(
        kept.asked(&scope),
        [
            &b".env.local"[..],
            b".gitdupe",
            b"build",
            b"notes",
            b"notes/shared.log",
            b"notes/shared.md",
        ]
    );
    let no_index = set(&[b".env.local", b".vscode", b"build", b"notes/shared.log"]);
    // Only untracked `--no-index`-ignored form paths and skipped exclusions without a
    // privately tracked descendant need index-aware confirmation.
    assert_eq!(
        kept.to_confirm(&scope, &no_index, &privately_tracked),
        [&b"build"[..], b"notes/shared.log"]
    );
    let in_index = set(&[b"build", b"notes/shared.log"]);
    let answered = kept.answered(&scope, &no_index, &in_index, &privately_tracked);
    assert_eq!(
        answered,
        Pathspecs {
            // The literal `.vscode` stays, ignored or not: Git decides.
            first: paths(&[b".vscode", b"x", b".gitdupe", b"notes"]),
            // An ignored form's path holding private files goes to the second run;
            // one holding none, `build`, to neither.
            second: paths(&[b".env.local"]),
            exclusions: paths(&[b"notes/shared.md"]),
        }
    );
}

#[test]
fn index_confirmation_retains_negated_exclusions_and_untracked_forms_and_keeps_tracked_below_exclusions()
 {
    let scope = scope_of(
        &[],
        &[
            b".gitdupe",
            b"build",
            b"ignored_tracked",
            b"notes",
            b"re_included_dir",
        ],
    );
    let privately_tracked = set(&[
        b".gitdupe",
        b"ignored_tracked/a.md",
        b"notes/a.md",
        b"notes/over_tracked/priv.md",
    ]);
    let skipped = paths(&[
        b"notes/keep.dat",
        b"notes/over_tracked",
        b"notes/truly_ignored.log",
    ]);
    let kept = Pathspecs::kept(
        &scope,
        &skipped,
        &privately_tracked,
        &BTreeSet::new(),
        &Found::default(),
        false,
    );
    let no_index = set(&[
        b"build",
        b"ignored_tracked",
        b"re_included_dir",
        b"notes/keep.dat",
        b"notes/over_tracked",
        b"notes/truly_ignored.log",
    ]);
    // `ignored_tracked` has a tracked descendant (goes straight to `-u`), and
    // `notes/over_tracked` has a tracked descendant (keeps its exclusion); neither is
    // sent to indexed `check-ignore`.
    assert_eq!(
        kept.to_confirm(&scope, &no_index, &privately_tracked),
        [
            &b"build"[..],
            b"re_included_dir",
            b"notes/keep.dat",
            b"notes/truly_ignored.log",
        ]
    );
    // Indexed `check-ignore` confirms only `build` and `notes/truly_ignored.log`;
    // `re_included_dir` and `notes/keep.dat` were negated by an off-disk `.gitignore`.
    let in_index = set(&[b"build", b"notes/truly_ignored.log"]);
    let answered = kept.answered(&scope, &no_index, &in_index, &privately_tracked);
    assert_eq!(
        answered,
        Pathspecs {
            first: paths(&[b".gitdupe", b"notes", b"re_included_dir"]),
            second: paths(&[b"ignored_tracked"]),
            exclusions: paths(&[b"notes/keep.dat", b"notes/over_tracked"]),
        }
    );
}

#[test]
fn a_path_in_both_forms_and_exclusions_is_confirmed_once() {
    let scope = scope_of(&[], &[b".gitdupe", b"notes/shared.dat"]);
    let privately_tracked = set(&[b".gitdupe"]);
    let skipped = paths(&[b"notes/shared.dat"]);
    let kept = Pathspecs::kept(
        &scope,
        &skipped,
        &privately_tracked,
        &BTreeSet::new(),
        &Found::default(),
        false,
    );
    let no_index = set(&[b"notes/shared.dat"]);
    assert_eq!(
        kept.to_confirm(&scope, &no_index, &privately_tracked),
        [&b"notes/shared.dat"[..]]
    );
    let answered = kept.answered(&scope, &no_index, &BTreeSet::new(), &privately_tracked);
    assert_eq!(answered.first, paths(&[b".gitdupe", b"notes/shared.dat"]));
    assert_eq!(answered.exclusions, paths(&[b"notes/shared.dat"]));
}
