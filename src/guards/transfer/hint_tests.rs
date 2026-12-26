use super::*;

fn records<'a>(listing: &[(&'a str, Option<&'a str>)]) -> Vec<Record<'a>> {
    listing
        .iter()
        .map(|&(key, value)| (key.as_bytes(), value.map(str::as_bytes)))
        .collect()
}

fn words<'a>(typed: &[&'a str]) -> Vec<&'a [u8]> {
    typed.iter().map(|word| word.as_bytes()).collect()
}

#[test]
fn hand_back_source_carries_single_refspec_and_multi_ref_placeholders() {
    let empty = records(&[]);
    for typed in [
        &[][..],
        &["origin"],
        &["origin", "HEAD"],
        &["-u", "origin", "HEAD"],
        &["origin", "HEAD:main"],
        &["origin", "+HEAD:main"],
    ] {
        assert_eq!(
            hand_back_source(&empty, b"origin", &words(typed)),
            Some(HandBackSource::Head),
            "{typed:?}"
        );
    }
    for (typed, name) in [
        (&["origin", "main"][..], &b"main"[..]),
        (&["origin", "topic:main"], b"topic"),
        (&["origin", "+topic:main"], b"topic"),
        (
            &["--", "origin", "refs/heads/topic:refs/heads/main"],
            b"refs/heads/topic",
        ),
    ] {
        assert_eq!(
            hand_back_source(&empty, b"origin", &words(typed)),
            Some(HandBackSource::Named(name.to_vec())),
            "{typed:?}"
        );
    }
    for typed in [
        &["--all"][..],
        &["--all", "origin"],
        &["--branches", "origin"],
        &["--mirror", "origin"],
        &["origin", ":"],
        &["origin", "+:"],
        &["origin", ":/more:refs/heads/main"],
        &["origin", "topic", "main"],
    ] {
        assert_eq!(
            hand_back_source(&empty, b"origin", &words(typed)),
            Some(HandBackSource::Placeholder),
            "{typed:?}"
        );
    }
    let matching = records(&[("push.default", Some("matching"))]);
    for typed in [&[][..], &["origin"]] {
        assert_eq!(
            hand_back_source(&matching, b"origin", &words(typed)),
            Some(HandBackSource::Placeholder)
        );
    }
}

#[test]
fn hand_back_source_handles_configured_push_refspecs_and_withholds_non_branch_or_non_plain() {
    let empty = records(&[]);
    let configured_push = records(&[(
        "remote.origin.push",
        Some("refs/heads/topic:refs/heads/main"),
    )]);
    for typed in [&[][..], &["origin"]] {
        assert_eq!(
            hand_back_source(&configured_push, b"origin", &words(typed)),
            Some(HandBackSource::Placeholder)
        );
    }
    // An explicit single refspec overrides `remote.<r>.push`.
    assert_eq!(
        hand_back_source(
            &configured_push,
            b"origin",
            &words(&["origin", "HEAD:main"])
        ),
        Some(HandBackSource::Head)
    );
    // Configured branch-updating wildcards keep hand-back with `<branch>` (`Holds/G18` entry 4).
    for wildcard in [
        "refs/heads/*:refs/heads/*",
        "+refs/heads/*:refs/heads/*",
        "refs/heads/*",
        "refs/tags/v1:refs/heads/main",
        ":",
        "+:",
    ] {
        let cfg = records(&[("remote.origin.push", Some(wildcard))]);
        assert_eq!(
            hand_back_source(&cfg, b"origin", &words(&["origin"])),
            Some(HandBackSource::Placeholder),
            "configured wildcard {wildcard}"
        );
        assert_eq!(
            hand_back_source(&cfg, b"origin", &words(&[])),
            Some(HandBackSource::Placeholder),
            "bare push with configured {wildcard}"
        );
    }
    // Mixed negative + branch wildcard update still updates.
    let mixed = records(&[
        ("remote.origin.push", Some("^refs/heads/skip")),
        ("remote.origin.push", Some("refs/heads/*:refs/heads/*")),
    ]);
    assert_eq!(
        hand_back_source(&mixed, b"origin", &words(&["origin"])),
        Some(HandBackSource::Placeholder)
    );
    // Configured deletion-only, negative-only, or tag-only refspecs withhold hand-back.
    for withheld in [
        ":main",
        "+:main",
        ":refs/heads/*",
        "main:",
        "^refs/heads/skip",
        "refs/tags/*:refs/tags/*",
        "+refs/tags/*:refs/tags/*",
        "refs/tags/*",
        "refs/heads/*:refs/tags/*",
    ] {
        let cfg = records(&[("remote.origin.push", Some(withheld))]);
        assert_eq!(
            hand_back_source(&cfg, b"origin", &words(&["origin"])),
            None,
            "configured {withheld}"
        );
    }
    // Typed deletions, wildcards, negative specs, `--tags` alone, and non-plain options: withheld.
    for typed in [
        &["origin", ":main"][..],
        &["origin", "+:main"],
        &["origin", "main:"],
        &["-d", "origin", "main"],
        &["--delete", "origin", "main"],
        &["origin", "refs/heads/*:refs/heads/*"],
        &["origin", "^refs/heads/skip"],
        &["origin", "main", ":old"],
        &["--tags", "origin"],
        &["-uv", "origin", "main"],
        &["--repo=origin", "main"],
    ] {
        assert_eq!(
            hand_back_source(&empty, b"origin", &words(typed)),
            None,
            "{typed:?}"
        );
    }
}

#[test]
fn pushes_dry_run_is_last_wins_and_pushes_delete_skips_repo_value() {
    assert!(pushes_dry_run(&words(&["--dry-run", "origin/main"])));
    assert!(pushes_dry_run(&words(&["-n", "origin/main"])));
    assert!(pushes_dry_run(&words(&["--no-dry-run", "-n", "origin"])));
    assert!(pushes_dry_run(&words(&[
        "-n",
        "--no-dry-run",
        "--dry-run",
        "origin"
    ])));
    assert!(pushes_dry_run(&words(&["-n", "--", "--no-dry-run"])));
    assert!(pushes_dry_run(&words(&["--repo", "origin", "-n"])));
    assert!(pushes_dry_run(&words(&["--repo", "-n", "-n", "origin"])));
    assert!(!pushes_dry_run(&words(&["origin/main"])));
    assert!(!pushes_dry_run(&words(&["--", "-n"])));
    assert!(!pushes_dry_run(&words(&["-n", "--no-dry-run", "origin"])));
    assert!(!pushes_dry_run(&words(&[
        "--dry-run",
        "--no-dry-run",
        "origin"
    ])));
    assert!(!pushes_dry_run(&words(&["--repo", "-n"])));
    assert!(pushes_delete(&words(&["--delete", "origin/main"])));
    assert!(pushes_delete(&words(&["-d", "origin/main"])));
    assert!(pushes_delete(&words(&["--delete", "-vv"])));
    assert!(pushes_delete(&words(&["-o", "--", "-d", "origin"])));
    assert!(pushes_delete(&words(&["-vo", "-o", "-d", "origin"])));
    assert!(pushes_delete(&words(&[
        "--push-opt",
        "-o",
        "--delete",
        "origin"
    ])));
    assert!(!pushes_delete(&words(&["origin/main"])));
    assert!(!pushes_delete(&words(&["--", "-d"])));
    assert!(!pushes_delete(&words(&["--repo", "-d"])));
    assert!(!pushes_delete(&words(&["-o", "-d", "origin"])));
    assert!(!pushes_delete(&words(&["-vo", "-d", "origin"])));
    assert!(!pushes_delete(&words(&["--push-option", "-d", "origin"])));
    assert!(!pushes_delete(&words(&[
        "--push-opt",
        "--delete",
        "origin"
    ])));
    assert!(!pushes_delete(&words(&["--receive-pack", "-d", "origin"])));
    assert!(!pushes_delete(&words(&["--exec", "-d", "origin"])));
    assert!(!pushes_delete(&words(&[
        "--recurse-submodules",
        "--delete",
        "origin"
    ])));
}

#[test]
fn push_looks_like_ref_splits_configured_remote_and_excludes_configured_slash_remotes() {
    let origin = records(&[("remote.origin.url", Some("/srv/private.git"))]);
    assert_eq!(
        push_looks_like_ref(&origin, b"origin/main"),
        Some((&b"origin"[..], &b"main"[..]))
    );
    assert_eq!(
        push_looks_like_ref(&origin, b"origin/feature/x"),
        Some((&b"origin"[..], &b"feature/x"[..]))
    );
    let pushurl = records(&[("remote.up.pushurl", Some("/srv/private.git"))]);
    assert_eq!(
        push_looks_like_ref(&pushurl, b"up/main"),
        Some((&b"up"[..], &b"main"[..]))
    );
    for word in [
        &b"other/main"[..],
        b"origin/",
        b"/main",
        b"origin",
        b"",
        b"/",
    ] {
        assert_eq!(push_looks_like_ref(&origin, word), None, "{word:?}");
    }
    let literal_remote = records(&[
        ("remote.origin.url", Some("/srv/a.git")),
        ("remote.origin/main.url", Some("/srv/b.git")),
    ]);
    assert_eq!(push_looks_like_ref(&literal_remote, b"origin/main"), None);
    let literal_group = records(&[
        ("remote.origin.url", Some("/srv/a.git")),
        ("remotes.origin/main", Some("origin")),
    ]);
    assert_eq!(push_looks_like_ref(&literal_group, b"origin/main"), None);
    let no_url = records(&[(
        "remote.origin.fetch",
        Some("+refs/heads/*:refs/remotes/origin/*"),
    )]);
    assert_eq!(push_looks_like_ref(&no_url, b"origin/main"), None);
}

#[test]
fn push_words_read_plainly_accepts_known_long_attached_negated_and_plain_repo_alone() {
    for plain in [
        &[][..],
        &["origin"],
        &["-v", "-n", "origin"],
        &["--dry-run", "--no-dry-run", "origin"],
        &["--no-verify", "origin"],
        &["--repo=origin"],
        &["--repo", "origin"],
        &["--repo", "-n", "-n", "origin"],
        &["--repo=origin", "--no-repo"],
        &["--recurse-submodules=check", "origin", "main"],
        &["--force-with-lease=main", "origin"],
        &["--push-option=ci.skip", "origin"],
        &["-oci.skip=value", "-n", "origin"],
        &["--", "-vv", "backup"],
    ] {
        assert!(
            push_words_read_plainly(&words(plain)),
            "expected plain: {plain:?}"
        );
    }
    for not_plain in [
        &["-vv", "backup"][..],
        &["-nv", "origin", "main"],
        &["-qv", "backup"],
        &["--dry-r"],
        &["-n", "--no-dry-r"],
        &["-n", "--no-d"],
        &["--rep=backup"],
        &["--re=backup"],
        &["--r=backup"],
        &["--repo"],
        &["--repo", "--", "origin"],
        &["--repo", "--no-repo"],
        &["--repo", "-o", "origin"],
        &["-o", "ci.skip", "origin"],
        &["-nooption=value", "origin"],
        &["-dooption=value", "origin"],
        &["--unknown-option", "origin"],
    ] {
        assert!(
            !push_words_read_plainly(&words(not_plain)),
            "expected non-plain: {not_plain:?}"
        );
    }
}
