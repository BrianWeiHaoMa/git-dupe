//! Edge cases of `git dupe clean -X` with sparse-excluded and non-regular/unreadable
//! `.gitignore` files: ancestors holding pathspec characters (`*`, `?`, `[`, `\`), live or
//! dangling symbolic links, directories, or unreadable files at tracked `.gitignore` paths,
//! case-variant tracked `.gitignore` files on case-sensitive volumes, unreadable parent
//! directories, and non-overlapping second `clean -X` listings (G16, G22, R3, S4, S5).

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::harness::{
    End, Output, Scenario, Tree, changed_since, equates_spellings, holds, name_accepted, names,
    region_rules, run_traced, set_mode, symlink, under_each_release, write,
};

const MODES: &str = "clean_sparse_gitignore";

/// Restores `0o700` on a directory or `0o600` on a file on drop so temporary scenario trees
/// always clean up even when an assertion fails.
struct RestoreMode<'s> {
    s: &'s Scenario,
    path: PathBuf,
    bits: u32,
}

impl<'s> RestoreMode<'s> {
    fn set(s: &'s Scenario, path: PathBuf, temporary: u32, restore: u32) -> RestoreMode<'s> {
        set_mode(s, &path, temporary, MODES);
        RestoreMode {
            s,
            path,
            bits: restore,
        }
    }
}

impl Drop for RestoreMode<'_> {
    fn drop(&mut self) {
        set_mode(self.s, &self.path, self.bits, MODES);
    }
}

/// Asserts `output` is `clean -X`'s tracked-`.gitignore` refusal: exit 128, empty stdout,
/// one `fatal:` line naming `ancestor` and `ignore`, and never mentioning
/// `sparse-checkout` or `reapply` (G16, `Holds/G16`). Settle's inherited-stderr
/// `check-ignore` may also emit Git's own `warning: unable to access` line when a symbolic
/// link stands at `.gitignore`, so this checks `fatal:` lines specifically.
fn refused_gitignore(output: &Output, ancestor: &[u8], ignore: &[u8], context: &str) {
    assert_eq!(output.end, End::Code(128), "{context}: {output:?}");
    assert!(output.stdout.is_empty(), "{context}: {output:?}");
    let fatals = output.lines("fatal");
    assert_eq!(fatals.len(), 1, "{context}: {output:?}");
    let line = fatals[0];
    names(line, ancestor);
    names(line, ignore);
    assert!(
        !holds(line, b"reapply") && !holds(line, b"sparse-checkout"),
        "{context}: refusal must not suggest sparse-checkout reapply: {output:?}"
    );
}

fn enable_cone_sparse_src(s: &Scenario, dir: &Path) {
    s.commit_public(dir);
    s.git(["sparse-checkout", "init", "--cone"])
        .from(dir)
        .succeeds();
    s.git(["sparse-checkout", "set", "src"])
        .from(dir)
        .succeeds();
}

/// Cone-mode sparse checkout (`src`) holding `pkg/.gitignore` (`build/`) and force-added
/// `pkg/build/kept.txt`, leaving `pkg/.gitignore` marked `skip-worktree` and off disk.
fn sparse_pkg_workspace(s: &Scenario, dir: &Path) {
    s.attached_repository(dir);
    write(dir, "src/app.txt", b"app\n");
    write(dir, "pkg/.gitignore", b"build/\n");
    write(dir, "pkg/code.txt", b"code\n");
    write(dir, "pkg/build/kept.txt", b"public\n");
    s.git(["add", "--", "src/app.txt", "pkg/.gitignore", "pkg/code.txt"])
        .from(dir)
        .succeeds();
    s.git(["add", "-f", "--", "pkg/build/kept.txt"])
        .from(dir)
        .succeeds();
    enable_cone_sparse_src(s, dir);
    assert!(!dir.join("pkg/.gitignore").exists());
}

fn check_pathspec_char_case(
    s: &Scenario,
    log: &Path,
    label: &str,
    special: &str,
    sibling: &str,
    ignore_rule: &str,
) {
    let ancestor = format!("work/{special}");
    let private = format!("{ancestor}/private.md");
    let junk = format!("{ancestor}/out.tmp");
    let tracked_sibling = format!("work/{sibling}/public.txt");

    // Part 1: On-disk `work/.gitignore` ignores `special/` while `work/<sibling>/public.txt`
    // is tracked (indexed `check-ignore` matches the sibling and returns empty); `--no-index`
    // lifts `work/<special>`, sparing `private.md` and deleting `out.tmp`.
    let on_disk = s.dir().join(format!("on-disk-{label}"));
    s.attached_repository(&on_disk);
    write(&on_disk, "work/.gitignore", ignore_rule.as_bytes());
    write(&on_disk, &tracked_sibling, b"public\n");
    s.git(["add", "--", "work/.gitignore"])
        .from(&on_disk)
        .succeeds();
    s.git(["add", "-f", "--", &tracked_sibling])
        .from(&on_disk)
        .succeeds();
    s.commit_public(&on_disk);
    write(&on_disk, &private, b"private\n");
    write(&on_disk, &junk, b"ignored\n");
    write(&on_disk, ".gitdupe", format!("{private}\n").as_bytes());
    s.git(["dupe", "status"]).from(&on_disk).succeeds();
    let cleaned = s.git(["dupe", "clean", "-fdX"]).from(&on_disk).run();
    assert_eq!(cleaned.end, End::Code(0), "{label} on-disk: {cleaned:?}");
    assert_eq!(fs::read(on_disk.join(&private)).unwrap(), b"private\n");
    assert!(!on_disk.join(&junk).exists(), "{label}: junk not deleted");

    // Part 2: Off-disk `work/.gitignore` in a cone sparse checkout with no tracked entry
    // under `work/<special>` itself refuses exit 128 deleting nothing.
    let nested_off = s.dir().join(format!("nested-off-{label}"));
    s.attached_repository(&nested_off);
    write(&nested_off, "src/app.txt", b"app\n");
    write(&nested_off, "work/.gitignore", ignore_rule.as_bytes());
    write(&nested_off, &tracked_sibling, b"public\n");
    s.git(["add", "--", "src/app.txt", "work/.gitignore"])
        .from(&nested_off)
        .succeeds();
    s.git(["add", "-f", "--", &tracked_sibling])
        .from(&nested_off)
        .succeeds();
    enable_cone_sparse_src(s, &nested_off);
    assert!(!nested_off.join("work/.gitignore").exists());
    write(&nested_off, &private, b"private\n");
    write(&nested_off, &junk, b"ignored\n");
    write(&nested_off, ".gitdupe", format!("{private}\n").as_bytes());
    s.git(["dupe", "status"]).from(&nested_off).succeeds();
    let before = Tree::working(&nested_off);
    for flags in ["-ndX", "-fdX"] {
        let (output, runs) = run_traced(s.git(["dupe", "clean", flags]).from(&nested_off), log);
        refused_gitignore(
            &output,
            ancestor.as_bytes(),
            b"work/.gitignore",
            &format!("{label} nested-off {flags}"),
        );
        assert_eq!(runs.of("clean"), 0, "{label} {flags}: {runs:?}");
        assert!(changed_since(&before, &nested_off).is_empty(), "{label}");
    }

    // Part 3: Off-disk root `.gitignore` in a non-cone sparse checkout with top-level
    // `<special>/private.md` refuses naming `<special>` and `.gitignore`.
    let root_off = s.dir().join(format!("root-off-{label}"));
    s.attached_repository(&root_off);
    write(&root_off, ".gitignore", ignore_rule.as_bytes());
    write(&root_off, "public.txt", b"public\n");
    s.git(["add", "--", ".gitignore", "public.txt"])
        .from(&root_off)
        .succeeds();
    s.commit_public(&root_off);
    s.git(["sparse-checkout", "set", "--no-cone", "/public.txt"])
        .from(&root_off)
        .succeeds();
    assert!(!root_off.join(".gitignore").exists());
    let top_private = format!("{special}/private.md");
    write(&root_off, &top_private, b"private\n");
    write(&root_off, &format!("{special}/out.tmp"), b"ignored\n");
    write(&root_off, ".gitdupe", format!("{top_private}\n").as_bytes());
    s.git(["dupe", "status"]).from(&root_off).succeeds();
    let before_root = Tree::working(&root_off);
    let output = s.git(["dupe", "clean", "-fdX"]).from(&root_off).run();
    refused_gitignore(
        &output,
        special.as_bytes(),
        b".gitignore",
        &format!("{label} root-off"),
    );
    assert!(changed_since(&before_root, &root_off).is_empty(), "{label}");
}

/// An askable ancestor holding `*`, `?`, `[`, or `\` is routed to `check-ignore --no-index`
/// because indexed `check-ignore` matches it as a pathspec against index entries first and
/// returns an empty pattern (G16, S5).
#[test]
fn pathspec_char_ancestor_routes_to_no_index_and_guards_off_disk_gitignore() {
    under_each_release(|s| {
        let cases = [
            ("bracket", "d[a]", "da", "d\\[a\\]/\n"),
            ("star", "d*", "dots", "d\\*/\n"),
            ("question", "d?", "d1", "d\\?/\n"),
            ("backslash", "d\\x", "dx", "d\\\\x/\n"),
        ];
        let log = s.dir().join("trace");
        for (label, special, sibling, ignore_rule) in cases {
            if !name_accepted(
                s.dir(),
                special.as_bytes(),
                &format!("clean_sparse_gitignore: ancestor {special}"),
            ) {
                continue;
            }
            check_pathspec_char_case(s, &log, label, special, sibling, ignore_rule);
        }
    });
}

fn check_nested_non_regular_gitignore(s: &Scenario, log: &Path, kind: &str) {
    let dir = s.dir().join(format!("nested-{kind}"));
    sparse_pkg_workspace(s, &dir);
    write(&dir, "pkg/build/draft.md", b"private draft\n");
    write(&dir, "pkg/build/out.js", b"ignored\n");
    s.git(["dupe", "hide", "pkg/build/draft.md"])
        .from(&dir)
        .succeeds();

    let mut _guard = None;
    match kind {
        "live-symlink" => {
            write(&dir, "pkg/target-rules", b"*.unrelated\n");
            symlink("target-rules", dir.join("pkg/.gitignore")).unwrap();
        }
        "dangling-symlink" => symlink("nowhere", dir.join("pkg/.gitignore")).unwrap(),
        "directory" => fs::create_dir(dir.join("pkg/.gitignore")).unwrap(),
        "unreadable" => {
            write(&dir, "pkg/.gitignore", b"*.unrelated\n");
            _guard = Some(RestoreMode::set(
                s,
                dir.join("pkg/.gitignore"),
                0o000,
                0o600,
            ));
            if fs::File::open(dir.join("pkg/.gitignore")).is_ok() {
                s.unavailable(
                    "clean_sparse_gitignore: unreadable tracked .gitignore",
                    "permission bits do not hold this user",
                );
                return;
            }
        }
        _ => unreachable!(),
    }

    let listed = fs::read(dir.join(".gitdupe")).unwrap();
    write(&dir, ".gitdupe", &[&listed[..], b"hand-added\n"].concat());
    let before = (kind != "unreadable").then(|| Tree::working(&dir));
    let (output, runs) = run_traced(s.git(["dupe", "clean", "-fdX"]).from(&dir), log);
    refused_gitignore(&output, b"pkg/build", b"pkg/.gitignore", kind);
    assert_eq!(runs.of("clean"), 0, "{kind}: {runs:?}");
    if let Some(before) = before {
        assert!(changed_since(&before, &dir).is_empty(), "{kind}");
    }
    assert!(
        region_rules(&dir).contains(&b"/hand-added".to_vec()),
        "{kind}: settle did not update region on refusal"
    );
    assert_eq!(
        fs::read(dir.join("pkg/build/draft.md")).unwrap(),
        b"private draft\n"
    );
    assert_eq!(
        fs::read(dir.join("pkg/build/out.js")).unwrap(),
        b"ignored\n"
    );
}

fn check_root_symlink_gitignore(s: &Scenario, log: &Path, kind: &str, live: bool) {
    let dir = s.dir().join(kind);
    s.attached_repository(&dir);
    write(&dir, ".gitignore", b"build/\n");
    write(&dir, "public.txt", b"public\n");
    write(&dir, "build/kept.txt", b"public\n");
    s.git(["add", "--", ".gitignore", "public.txt"])
        .from(&dir)
        .succeeds();
    s.git(["add", "-f", "--", "build/kept.txt"])
        .from(&dir)
        .succeeds();
    s.commit_public(&dir);
    s.git(["sparse-checkout", "set", "--no-cone", "/public.txt"])
        .from(&dir)
        .succeeds();
    assert!(!dir.join(".gitignore").exists());
    write(&dir, "build/draft.md", b"private draft\n");
    write(&dir, "build/out.js", b"ignored\n");
    s.git(["dupe", "hide", "build/draft.md"])
        .from(&dir)
        .succeeds();
    if live {
        write(&dir, "rules.txt", b"*.unrelated\n");
        symlink("rules.txt", dir.join(".gitignore")).unwrap();
    } else {
        symlink("nowhere", dir.join(".gitignore")).unwrap();
    }
    let before = Tree::working(&dir);
    let (output, runs) = run_traced(s.git(["dupe", "clean", "-fdX"]).from(&dir), log);
    refused_gitignore(&output, b"build", b".gitignore", kind);
    assert_eq!(runs.of("clean"), 0, "{kind}: {runs:?}");
    assert!(changed_since(&before, &dir).is_empty(), "{kind}");
}

/// Under `clean -X` (without `-x`), a tracked `.gitignore` at which a live symbolic link,
/// a dangling symbolic link, a directory, or an unreadable regular file stands on disk
/// counts as lacking a readable regular file and refuses exit 128 deleting nothing and
/// settling (G16, R3, S4).
#[test]
fn non_regular_or_unreadable_tracked_gitignore_refuses_clean_x() {
    under_each_release(|s| {
        let log = s.dir().join("trace");
        for kind in [
            "live-symlink",
            "dangling-symlink",
            "directory",
            "unreadable",
        ] {
            check_nested_non_regular_gitignore(s, &log, kind);
        }
        check_root_symlink_gitignore(s, &log, "root-live-symlink", true);
        check_root_symlink_gitignore(s, &log, "root-dangling-symlink", false);

        // Control: readable regular file on disk succeeds selectively.
        let ctrl = s.dir().join("readable-control");
        sparse_pkg_workspace(s, &ctrl);
        write(&ctrl, "pkg/.gitignore", b"build/\n");
        write(&ctrl, "pkg/build/draft.md", b"private draft\n");
        write(&ctrl, "pkg/build/out.js", b"ignored\n");
        s.git(["dupe", "hide", "pkg/build/draft.md"])
            .from(&ctrl)
            .succeeds();
        let output = s.git(["dupe", "clean", "-fdX"]).from(&ctrl).run();
        assert_eq!(output.end, End::Code(0), "control: {output:?}");
        assert_eq!(
            fs::read(ctrl.join("pkg/build/draft.md")).unwrap(),
            b"private draft\n"
        );
        assert!(!ctrl.join("pkg/build/out.js").exists());
    });
}

fn check_case_sensitive_non_over_refusal(s: &Scenario, label: &str, create_box_on_disk: bool) {
    let dir = s.dir().join(label);
    s.attached_repository(&dir);
    write(&dir, ".gitignore", b"*.tmp\n");
    write(&dir, "src/app.txt", b"app\n");
    write(&dir, "Box/.gitignore", b"sub/\n");
    write(&dir, "box/sub/kept.txt", b"public\n");
    s.git([
        "add",
        "--",
        ".gitignore",
        "src/app.txt",
        "Box/.gitignore",
        "box/sub/kept.txt",
    ])
    .from(&dir)
    .succeeds();
    enable_cone_sparse_src(s, &dir);
    assert!(!dir.join("Box/.gitignore").exists());
    assert!(!dir.join("box").exists());
    if create_box_on_disk {
        write(&dir, "box/sub/draft.md", b"private\n");
    }
    write(&dir, "out.tmp", b"ignored\n");
    s.git(["dupe", "hide", "box/sub/draft.md"])
        .from(&dir)
        .succeeds();
    let cleaned = s.git(["dupe", "clean", "-fdX"]).from(&dir).run();
    assert_eq!(
        cleaned.end,
        End::Code(0),
        "{label}: must not falsely refuse over Box/.gitignore: {cleaned:?}"
    );
    assert!(!dir.join("out.tmp").exists(), "{label}: out.tmp kept");
    if create_box_on_disk {
        assert_eq!(
            fs::read(dir.join("box/sub/draft.md")).unwrap(),
            b"private\n"
        );
    }
}

/// On a case-sensitive filesystem, an off-disk case-variant `Box/.gitignore` does not
/// falsely refuse `clean -X` when `<root>/box` stands on disk in exact spelling or is
/// absent from disk; when a parent directory cannot be read whole (`0o111`, searchable but
/// unreadable), the directory counts as differing on disk and refuses `clean -X` even for
/// an indexed ancestor (G16, G22).
#[test]
fn case_variant_tracked_gitignore_on_case_sensitive_or_unreadable_parent() {
    under_each_release(|s| {
        if !equates_spellings(s.dir()) {
            check_case_sensitive_non_over_refusal(s, "exact-dir", true);
            check_case_sensitive_non_over_refusal(s, "absent-dir", false);
        }

        let dir = s.dir().join("unreadable-parent");
        s.attached_repository(&dir);
        write(&dir, "src/app.txt", b"app\n");
        write(&dir, "box/sub/.gitignore", b"inner/\n");
        s.git(["add", "--", "src/app.txt", "box/sub/.gitignore"])
            .from(&dir)
            .succeeds();
        enable_cone_sparse_src(s, &dir);
        assert!(!dir.join("box/sub/.gitignore").exists());
        write(&dir, "box/sub/inner/draft.md", b"private\n");
        write(&dir, "box/sub/inner/out.js", b"ignored\n");
        s.git(["dupe", "hide", "box/sub/inner/draft.md"])
            .from(&dir)
            .succeeds();

        let _guard = RestoreMode::set(s, dir.join("box"), 0o111, 0o700);
        let denied = fs::read_dir(dir.join("box"))
            .is_err_and(|err| err.kind() == io::ErrorKind::PermissionDenied);
        if !denied {
            s.unavailable(
                "clean_sparse_gitignore: unreadable parent directory",
                "permission bits do not hold this user",
            );
            return;
        }
        let output = s.git(["dupe", "clean", "-fdX"]).from(&dir).run();
        refused_gitignore(
            &output,
            b"box/sub/inner",
            b"box/sub/.gitignore",
            "unreadable parent",
        );
        assert_eq!(
            fs::read(dir.join("box/sub/inner/draft.md")).unwrap(),
            b"private\n"
        );
        assert_eq!(
            fs::read(dir.join("box/sub/inner/out.js")).unwrap(),
            b"ignored\n"
        );
    });
}

/// Under `clean -X` without `-d` or a pathspec, when the first public listing already
/// asked under an ancestor holding a `.git` entry (`a`), the second listing asks only
/// under the outermost ancestors of spared paths not already queried (`b`) and combines
/// both answers (`Composition/Keeper`, `Holds/G16`, `Holds/G22`).
#[test]
fn second_clean_x_listing_omits_outermost_ancestors_already_queried() {
    under_each_release(|s| {
        let dir = s.dir().join("second-listing");
        s.attached_repository(&dir);
        fs::create_dir_all(dir.join("a/.git")).unwrap();
        write(&dir, "a/public.txt", b"public\n");
        s.git(["add", "--", "a/public.txt"]).from(&dir).succeeds();
        s.commit_public(&dir);
        write(&dir, "a/note.md", b"a-private\n");
        write(&dir, "b/note.md", b"b-private\n");
        write(&dir, ".gitdupe", b"a/note.md\nb/note.md\n");
        s.git(["dupe", "status"]).from(&dir).succeeds();

        let (output, runs) = run_traced(
            s.git(["dupe", "clean", "-nX"]).from(&dir),
            &s.dir().join("trace"),
        );
        assert_eq!(output.end, End::Code(0), "{output:?}");
        let own = runs.own();
        let icase_listings: Vec<&Vec<Vec<u8>>> = own
            .words()
            .iter()
            .filter(|words| words.iter().any(|w| w.starts_with(b":(top,literal,icase)")))
            .collect();
        assert_eq!(icase_listings.len(), 2, "{runs:?}");
        assert!(
            icase_listings[0]
                .iter()
                .any(|w| w == b":(top,literal,icase)a"),
            "{icase_listings:?}"
        );
        assert!(
            !icase_listings[1]
                .iter()
                .any(|w| w == b":(top,literal,icase)a"),
            "second listing repeated already-queried `a`: {icase_listings:?}"
        );
        assert!(
            icase_listings[1]
                .iter()
                .any(|w| w == b":(top,literal,icase)b"),
            "second listing missed `b`: {icase_listings:?}"
        );
    });
}
