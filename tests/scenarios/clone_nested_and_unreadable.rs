//! `git dupe clone` warnings for nested Git checkouts and unreadable kept `.gitdupe` lists
//! (G2, `Holds/G2`, F5, G6, G22, G24, G25, F10).

use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};

use crate::harness::{
    End, Output, Scenario, equates_spellings, holds, names, offered, private_add, private_commit,
    run_as_offered, runs_as_offered, runs_as_offered_under, symlink, under_each_release, write,
};

const UTF16_LE_SCRATCH: &[u8] = b"\xff\xfes\0c\0r\0a\0t\0c\0h\0\n\0";
const UTF16_BE_SCRATCH: &[u8] = b"\xfe\xff\0s\0c\0r\0a\0t\0c\0h\0\n";

fn source_kit(
    s: &Scenario,
    label: &str,
    files: &[(&str, &[u8])],
    links: &[(&str, &str)],
) -> (PathBuf, PathBuf) {
    let origin = s.dir().join(format!("{label}-public"));
    s.repository(&origin);
    let first = cloned_in(s, &origin, &format!("{label}-first"));
    let remote = s.dir().join(format!("{label}-private.git"));
    fs::create_dir_all(&remote).unwrap();
    s.git(["init", "-q", "--bare", "-b", "main"])
        .from(&remote)
        .succeeds();
    s.git(["dupe", "init"]).from(&first).succeeds();
    for &(path, bytes) in files {
        write(&first, path, bytes);
        private_add(s, &first, path);
    }
    for &(path, target) in links {
        symlink(target, first.join(path)).unwrap();
        private_add(s, &first, path);
    }
    private_commit(s, &first);
    let add_origin = [
        "remote".as_ref(),
        "add".as_ref(),
        "origin".as_ref(),
        remote.as_os_str(),
    ];
    s.private(&first).git(add_origin).succeeds();
    s.private(&first)
        .git(["push", "-q", "-u", "origin", "main"])
        .succeeds();
    (remote, origin)
}

fn add_submodule(s: &Scenario, root: &Path, label: &str, subpath: &str) {
    let library = s.dir().join(format!("{label}-sub"));
    s.repository(&library);
    write(&library, "preferences", b"submodule-local\n");
    s.git(["add", "preferences"]).from(&library).succeeds();
    s.commit_public(&library);
    let allow = OsStr::new("protocol.file.allow=always");
    s.git([
        OsStr::new("-c"),
        allow,
        OsStr::new("submodule"),
        OsStr::new("add"),
        OsStr::new("-q"),
        library.as_os_str(),
        OsStr::new(subpath),
    ])
    .from(root)
    .succeeds();
    s.commit_public(root);
}

fn cloned_in(s: &Scenario, origin: &Path, name: &str) -> PathBuf {
    let root = s.dir().join(name);
    s.public_clone(origin, &root);
    root
}

fn clone_from(s: &Scenario, root: &Path, remote: &Path, icase: bool) -> Output {
    let args = [OsStr::new("dupe"), OsStr::new("clone"), remote.as_os_str()];
    let run = s.git(args).from(root);
    if icase {
        run.variable("GIT_ICASE_PATHSPECS", "1").succeeds()
    } else {
        run.succeeds()
    }
}

fn clone_sparse(s: &Scenario, root: &Path, remote: &Path, name: &str, patterns: &[u8]) -> Output {
    let template = s.dir().join(name);
    write(
        &template,
        "config",
        b"[core]\n\tsparseCheckout = true\n\tsparseCheckoutCone = false\n",
    );
    write(&template, "info/sparse-checkout", patterns);
    let setting = format!("init.templateDir={}", template.display());
    s.git([
        OsStr::new("-c"),
        OsStr::new(&setting),
        OsStr::new("dupe"),
        OsStr::new("clone"),
        remote.as_os_str(),
    ])
    .from(root)
    .succeeds()
}

fn nested_warnings(output: &Output) -> Vec<&[u8]> {
    output
        .lines("warning")
        .into_iter()
        .filter(|l| holds(l, b"another Git repository's working tree"))
        .collect()
}

fn assert_one_nested(output: &Output, dir: &[u8]) {
    let nested = nested_warnings(output);
    assert_eq!(nested.len(), 1, "{output:?}");
    names(nested[0], &[&b"inside "[..], dir, b" "].concat());
    names(nested[0], b".git/info/exclude");
    names(nested[0], b"stage");
}

fn warning_starting<'o>(output: &'o Output, prefix: &[u8]) -> &'o [u8] {
    output
        .lines("warning")
        .into_iter()
        .find(|l| l.starts_with(prefix))
        .unwrap_or_else(|| panic!("no warning starting with {prefix:?}: {output:?}"))
}

fn public_add_dry_run(s: &Scenario, root: &Path) -> Vec<u8> {
    s.git(["add", "-A", "-n"]).from(root).succeeds().stdout
}

fn assert_public_hides(s: &Scenario, root: &Path, paths: &[&str]) {
    let dry = public_add_dry_run(s, root);
    for path in paths {
        assert!(
            !holds(&dry, format!("add '{path}'\n").as_bytes()),
            "{path}: {dry:?}"
        );
    }
}

fn assert_unreadable_warning<'o>(output: &'o Output, prefix: &[u8]) -> &'o [u8] {
    assert!(
        !output.lines("warning").iter().any(|l| holds(l, b"commit")),
        "{output:?}"
    );
    let gd = warning_starting(output, prefix);
    names(gd, b"public Git can stage returned files");
    names(gd, b"'git dupe show HEAD:.gitdupe'");
    names(gd, b"'git dupe status'");
    gd
}

fn read(path: PathBuf) -> Vec<u8> {
    fs::read(path).unwrap()
}

#[test]
fn nested_checkout_warnings_cover_written_and_present_and_skip_ordinary_and_symlink() {
    under_each_release(|s| {
        let (remote, origin) = source_kit(
            s,
            "nested-scope",
            &[
                (".gitdupe", b"notes\n"),
                ("notes/a", b"private-note\n"),
                ("vendor/notes", b"private-vendor-note\n"),
                ("vendor/other", b"private-vendor-other\n"),
                ("vendor/inner/deep", b"private-deep\n"),
            ],
            &[],
        );

        // (a) Ordinary directory `vendor`: no nested-checkout warning, files written.
        let ordinary = cloned_in(s, &origin, "ordinary");
        write(&ordinary, "vendor/existing", b"ok\n");
        let out = clone_from(s, &ordinary, &remote, false);
        assert!(nested_warnings(&out).is_empty(), "{out:?}");
        assert_eq!(
            read(ordinary.join("vendor/notes")),
            b"private-vendor-note\n"
        );

        // (b) Symbolic link `vendor` pointing to a Git repo: no nested warning (`Holds/G2`).
        let symlinked = cloned_in(s, &origin, "symlinked");
        let ext_repo = s.dir().join("external-git-repo");
        s.repository(&ext_repo);
        write(&ext_repo, "notes", b"external-copy\n");
        symlink(&ext_repo, symlinked.join("vendor")).unwrap();
        let out = clone_from(s, &symlinked, &remote, false);
        assert!(nested_warnings(&out).is_empty(), "{out:?}");
        names(
            warning_starting(&out, b"vendor was kept: it is a symbolic link"),
            b"'git dupe restore -- vendor'",
        );

        // (c) Untracked nested repo (holding inner repo too) and committed submodule:
        // write set unchanged, ONE outermost warning for `vendor`, inner Git sees `notes`.
        for is_submodule in [false, true] {
            let root = cloned_in(s, &origin, &format!("nested-sub-{is_submodule}"));
            if is_submodule {
                add_submodule(s, &root, "nested-scope", "vendor");
            } else {
                s.repository(&root.join("vendor"));
                s.repository(&root.join("vendor/inner"));
            }
            let out = clone_from(s, &root, &remote, false);
            assert_one_nested(&out, b"vendor");
            assert_eq!(read(root.join("vendor/notes")), b"private-vendor-note\n");
            assert_eq!(read(root.join("vendor/other")), b"private-vendor-other\n");
            assert!(holds(
                &public_add_dry_run(s, &root.join("vendor")),
                b"notes"
            ));
        }

        // (d) Already-present identical `vendor/notes` alone still warns once for `vendor`.
        let (ident_remote, ident_origin) =
            source_kit(s, "ident", &[("vendor/notes", b"identical\n")], &[]);
        let ident = cloned_in(s, &ident_origin, "identical-checkout");
        s.repository(&ident.join("vendor"));
        write(&ident, "vendor/notes", b"identical\n");
        let out = clone_from(s, &ident, &ident_remote, false);
        assert_one_nested(&out, b"vendor");
        assert!(
            !out.lines("warning")
                .iter()
                .any(|l| l.starts_with(b"vendor/notes was kept"))
        );

        // (g) Private sparse-checkout template excluding `vendor/`: absent silent, present warns.
        for present in [false, true] {
            let root = cloned_in(s, &origin, &format!("sparse-{present}"));
            s.repository(&root.join("vendor"));
            if present {
                write(&root, "vendor/notes", b"already-on-disk\n");
            }
            let out = clone_sparse(
                s,
                &root,
                &remote,
                &format!("sp-{present}"),
                b"/.gitdupe\n/notes/\n",
            );
            if present {
                assert_one_nested(&out, b"vendor");
            } else {
                assert!(nested_warnings(&out).is_empty(), "{out:?}");
                assert!(!root.join("vendor/notes").exists());
            }
        }
    });
}

fn verify_nested_overlaps(s: &Scenario, root: &Path, remote: &Path) {
    let before_prefs = read(root.join("vendor/preferences"));
    let inner_status = || {
        s.git(["-C", "vendor", "status", "--porcelain"])
            .from(root)
            .succeeds()
            .stdout
    };
    let before_inner = inner_status();
    let out = clone_from(s, root, remote, true);
    assert_one_nested(&out, b"vendor");

    let prefs = warning_starting(&out, b"vendor/preferences was kept");
    assert!(!holds(prefs, b"restore") && !holds(prefs, b"commit"));
    let show = offered(prefs, b"written there; '", b"' prints the private version");
    assert_eq!(show, b"git dupe show HEAD:vendor/preferences");
    let shown = run_as_offered(s, root, show);
    assert_eq!(
        (shown.end, shown.stdout.as_slice()),
        (End::Code(0), b"private-prefs\n".as_slice())
    );
    assert_eq!(read(root.join("vendor/preferences")), before_prefs);
    assert_eq!(inner_status(), before_inner);

    let conf = warning_starting(&out, b"vendor/conf was kept");
    assert!(!holds(conf, b"restore") && !holds(conf, b"commit"));
    assert_eq!(
        run_as_offered(s, root, offered(conf, b"written there; '", b"' prints it")).stdout,
        b"private-conf\n"
    );

    let obs = warning_starting(&out, b"vendor/sub was kept: it is a file");
    assert!(!holds(obs, b"restore"), "{out:?}");
    names(obs, b"'git dupe show HEAD:<file>'");
    let ls_cmd = offered(obs, b"written there: '", b"' run from the root lists them");
    assert_eq!(
        ls_cmd,
        b"GIT_ICASE_PATHSPECS=0 git dupe ls-files -- vendor/sub"
    );
    let listed = s
        .program(s.shell(), ["-c", std::str::from_utf8(ls_cmd).unwrap()])
        .from(root)
        .variable("GIT_ICASE_PATHSPECS", "1")
        .succeeds();
    assert_eq!(listed.stdout, b"vendor/sub/a\n");
    assert_eq!(
        run_as_offered(s, root, b"git dupe show HEAD:vendor/sub/a").stdout,
        b"private-sub-a\n"
    );
}

#[test]
fn nested_checkout_overlaps_and_obstructions_offer_read_only_show_and_never_restore() {
    under_each_release(|s| {
        let (remote, origin) = source_kit(
            s,
            "nested-overlaps",
            &[
                (".gitdupe", b"notes\n"),
                ("vendor/preferences", b"private-prefs\n"),
                ("vendor/conf", b"private-conf\n"),
                ("vendor/sub/a", b"private-sub-a\n"),
            ],
            &[],
        );

        for is_submodule in [false, true] {
            let root = cloned_in(s, &origin, &format!("overlap-sub-{is_submodule}"));
            if is_submodule {
                add_submodule(s, &root, &format!("ov-{is_submodule}"), "vendor");
                write(&root, "vendor/preferences", b"edited-submodule-prefs\n");
            } else {
                s.repository(&root.join("vendor"));
                write(&root, "vendor/preferences", b"local-nested-prefs\n");
            }
            write(&root, "vendor/conf/child", b"keep-dir\n");
            write(&root, "vendor/sub", b"blocker-file\n");
            verify_nested_overlaps(s, &root, &remote);
        }

        // Control: ordinary `vendor` keeps commit+restore; file at `vendor` keeps restore.
        let ordinary = cloned_in(s, &origin, "overlap-ordinary");
        write(&ordinary, "vendor/preferences", b"local-ordinary\n");
        let out = clone_from(s, &ordinary, &remote, false);
        assert!(nested_warnings(&out).is_empty(), "{out:?}");
        let prefs = warning_starting(&out, b"vendor/preferences was kept");
        names(prefs, b"'git dupe commit -- vendor/preferences'");
        names(prefs, b"'git dupe restore -- vendor/preferences'");

        let at_vendor = cloned_in(s, &origin, "obstruction-at-vendor");
        write(&at_vendor, "vendor", b"file-at-vendor\n");
        let out = clone_from(s, &at_vendor, &remote, false);
        assert!(nested_warnings(&out).is_empty(), "{out:?}");
        names(
            warning_starting(&out, b"vendor was kept: it is a file"),
            b"move it aside, then 'git dupe restore -- vendor'",
        );

        // Publicly tracked obstruction strictly below nested checkout still warns for `vendor`.
        let both_obs = cloned_in(s, &origin, "overlap-both-obs");
        write(&both_obs, "vendor/sub/a", b"public-sub-a\n");
        s.git(["add", "vendor/sub/a"]).from(&both_obs).succeeds();
        s.commit_public(&both_obs);
        s.repository(&both_obs.join("vendor"));
        fs::remove_dir_all(both_obs.join("vendor/sub")).unwrap();
        write(&both_obs, "vendor/sub", b"blocker-file\n");
        let (obs_remote, _) = source_kit(s, "both-obs", &[("vendor/sub/a", b"priv\n")], &[]);
        assert_one_nested(&clone_from(s, &both_obs, &obs_remote, false), b"vendor");
    });
}

#[test]
fn unreadable_utf16_gitdupe_withholds_commit_warns_of_public_staging_and_recovers() {
    under_each_release(|s| {
        let case_insensitive = equates_spellings(s.dir());
        let (utf8_remote, origin) = source_kit(
            s,
            "utf8-kit",
            &[(".gitdupe", b"notes\n"), ("notes/a", b"priv\n")],
            &[],
        );

        // (a) Pre-existing differing UTF-16LE and UTF-16BE BOM `.gitdupe`.
        for (tag, bom_bytes) in [("le", UTF16_LE_SCRATCH), ("be", UTF16_BE_SCRATCH)] {
            let root = cloned_in(s, &origin, &format!("unreadable-diff-{tag}"));
            write(&root, ".gitdupe", bom_bytes);
            if !case_insensitive {
                write(&root, ".GITDUPE", b"sibling-upper\n");
            }
            let out = clone_from(s, &root, &utf8_remote, true);
            assert_eq!(read(root.join(".gitdupe")), bom_bytes);
            assert_eq!(read(root.join("notes/a")), b"priv\n");
            let gd = assert_unreadable_warning(&out, b".gitdupe was kept");
            names(gd, b"save .gitdupe as UTF-8");
            names(gd, b"if it is a readable UTF-8 file");
            let restore = offered(gd, b"replace it with '", b"' run from the root");
            assert_eq!(
                restore,
                b"GIT_ICASE_PATHSPECS=0 git dupe restore -- .gitdupe"
            );

            let exposed = public_add_dry_run(s, &root);
            assert!(holds(&exposed, b"add '.gitdupe'") && holds(&exposed, b"add 'notes/a'"));
            assert_eq!(
                run_as_offered(s, &root, b"git dupe show HEAD:.gitdupe").stdout,
                b"notes\n"
            );

            if tag == "le" {
                write(&root, ".gitdupe", b"notes\n");
                s.git(["dupe", "status"]).from(&root).succeeds();
                write(&root, "notes/b", b"new-note\n");
                assert_public_hides(s, &root, &[".gitdupe", "notes/a", "notes/b"]);
            } else {
                runs_as_offered_under(s, &root, restore, Some("GIT_ICASE_PATHSPECS"));
                assert_eq!(read(root.join(".gitdupe")), b"notes\n");
                if !case_insensitive {
                    assert_eq!(read(root.join(".GITDUPE")), b"sibling-upper\n");
                }
                assert_public_hides(s, &root, &[".gitdupe", "notes/a"]);
            }
        }

        // (b) Identical UTF-16LE, differing UTF-16LE/BE (qualified restore), and sparse-absent.
        let (utf16_remote, utf16_origin) = source_kit(
            s,
            "utf16-kit",
            &[(".gitdupe", UTF16_LE_SCRATCH), ("notes/a", b"priv\n")],
            &[],
        );
        let identical = cloned_in(s, &utf16_origin, "unreadable-identical");
        write(&identical, ".gitdupe", UTF16_LE_SCRATCH);
        let out = clone_from(s, &identical, &utf16_remote, false);
        assert_eq!(read(identical.join(".gitdupe")), UTF16_LE_SCRATCH);
        let gd = assert_unreadable_warning(&out, b".gitdupe was kept");
        names(gd, b"save .gitdupe as UTF-8");
        assert!(!out.lines("warning").iter().any(|l| holds(l, b"restore")));
        write(&identical, ".gitdupe", b"notes\n");
        s.git(["dupe", "status"]).from(&identical).succeeds();
        assert_public_hides(s, &identical, &[".gitdupe", "notes/a"]);

        let both_utf16 = cloned_in(s, &utf16_origin, "unreadable-both-utf16");
        write(&both_utf16, ".gitdupe", UTF16_BE_SCRATCH);
        let out = clone_from(s, &both_utf16, &utf16_remote, false);
        names(
            assert_unreadable_warning(&out, b".gitdupe was kept"),
            b"if it is a readable UTF-8 file",
        );

        let sparse_gd = cloned_in(s, &utf16_origin, "unreadable-sparse-absent");
        let out = clone_sparse(s, &sparse_gd, &utf16_remote, "sp-gd", b"/notes/\n");
        assert!(!sparse_gd.join(".gitdupe").exists());
        assert!(
            !out.lines("warning")
                .iter()
                .any(|l| holds(l, b"no managed region is written"))
        );
        assert!(
            out.lines("warning")
                .iter()
                .any(|l| holds(l, b"the managed region is left as it is"))
        );
    });
}

#[test]
fn unreadable_directory_or_link_at_gitdupe_preserves_move_aside_and_clone_help_matches() {
    under_each_release(|s| {
        let (utf8_remote, origin) = source_kit(
            s,
            "dir-link-kit",
            &[(".gitdupe", b"notes\n"), ("notes/a", b"priv\n")],
            &[],
        );

        // (c) Populated directory at `.gitdupe`: preserves "move it aside" before restore.
        let dir_root = cloned_in(s, &origin, "unreadable-dir");
        write(&dir_root, ".gitdupe/keep.txt", b"precious\n");
        let out = clone_from(s, &dir_root, &utf8_remote, true);
        assert_eq!(read(dir_root.join(".gitdupe/keep.txt")), b"precious\n");
        let gd = assert_unreadable_warning(&out, b".gitdupe was kept: it is a directory");
        names(gd, b"if it is a readable UTF-8 file");
        let restore = offered(gd, b"move it aside, then '", b"' run from the root writes");
        assert_eq!(
            restore,
            b"GIT_ICASE_PATHSPECS=0 git dupe restore -- .gitdupe"
        );
        fs::rename(dir_root.join(".gitdupe"), dir_root.join("aside-dir")).unwrap();
        runs_as_offered_under(s, &dir_root, restore, Some("GIT_ICASE_PATHSPECS"));
        assert_eq!(read(dir_root.join("aside-dir/keep.txt")), b"precious\n");
        assert_eq!(read(dir_root.join(".gitdupe")), b"notes\n");
        assert_public_hides(s, &dir_root, &[".gitdupe", "notes/a"]);

        // (d) Unreadable dangling symbolic link at `.gitdupe`: preserves "move the link aside".
        let link_root = cloned_in(s, &origin, "unreadable-link");
        symlink("missing-target", link_root.join(".gitdupe")).unwrap();
        let out = clone_from(s, &link_root, &utf8_remote, false);
        assert!(
            fs::symlink_metadata(link_root.join(".gitdupe"))
                .unwrap()
                .file_type()
                .is_symlink()
        );
        let gd = assert_unreadable_warning(&out, b".gitdupe was kept");
        let restore = offered(
            gd,
            b"move the link aside, then '",
            b"' run from the root writes",
        );
        assert_eq!(restore, b"git dupe restore -- .gitdupe");
        fs::rename(link_root.join(".gitdupe"), link_root.join("aside-link")).unwrap();
        runs_as_offered(s, &link_root, restore);
        assert_eq!(read(link_root.join(".gitdupe")), b"notes\n");
        assert_public_hides(s, &link_root, &[".gitdupe", "notes/a"]);

        // (e) Post-checkout link readability: kept link healed by checkout stays silent;
        // newly written link to UTF-16 warns of exposure.
        let (target_remote, target_origin) = source_kit(
            s,
            "link-target",
            &[
                (".gitdupe", b"notes\n"),
                ("listing", b"notes\n"),
                ("notes/a", b"priv\n"),
            ],
            &[],
        );
        let healed = cloned_in(s, &target_origin, "link-healed");
        symlink("listing", healed.join(".gitdupe")).unwrap();
        let out = clone_from(s, &healed, &target_remote, false);
        assert!(
            !out.lines("warning")
                .iter()
                .any(|l| holds(l, b"cannot be read"))
        );
        assert_public_hides(s, &healed, &[".gitdupe", "notes/a"]);

        let (link_remote, link_origin) = source_kit(
            s,
            "symlink-utf16",
            &[("listing", UTF16_LE_SCRATCH), ("notes/a", b"priv\n")],
            &[(".gitdupe", "listing")],
        );
        let written_link = cloned_in(s, &link_origin, "link-written-utf16");
        let out = clone_from(s, &written_link, &link_remote, false);
        names(
            assert_unreadable_warning(&out, b".gitdupe cannot be read as a file"),
            b"save its target as UTF-8",
        );

        // `git dupe help clone` parity check (`F10`, `G24`, `R7`).
        let flat = String::from_utf8_lossy(&s.git(["dupe", "help", "clone"]).succeeds().stdout)
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        for phrase in [
            "Nested Git checkouts warn; overlaps inside offer \"show\", not \"restore\"",
            "unreadable .gitdupe omits commit advice",
            "public Git can stage files until UTF-8 and \"git dupe status\"",
        ] {
            assert!(flat.contains(phrase), "missing {phrase}: {flat}");
        }
    });
}
