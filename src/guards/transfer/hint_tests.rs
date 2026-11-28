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
fn hand_back_source_carries_single_refspec_and_withholds_deletions_or_wildcards() {
    let empty = records(&[]);
    // No refspec: HEAD by default.
    assert_eq!(
        hand_back_source(&empty, b"origin", &words(&[])),
        Some(HandBackSource::Head)
    );
    assert_eq!(
        hand_back_source(&empty, b"origin", &words(&["origin"])),
        Some(HandBackSource::Head)
    );
    // Single non-wildcard refspec carries its non-empty source (with leading `+` stripped).
    assert_eq!(
        hand_back_source(&empty, b"origin", &words(&["origin", "HEAD"])),
        Some(HandBackSource::Head)
    );
    assert_eq!(
        hand_back_source(&empty, b"origin", &words(&["-u", "origin", "HEAD"])),
        Some(HandBackSource::Head)
    );
    assert_eq!(
        hand_back_source(&empty, b"origin", &words(&["origin", "HEAD:main"])),
        Some(HandBackSource::Head)
    );
    assert_eq!(
        hand_back_source(&empty, b"origin", &words(&["origin", "+HEAD:main"])),
        Some(HandBackSource::Head)
    );
    assert_eq!(
        hand_back_source(&empty, b"origin", &words(&["origin", "main"])),
        Some(HandBackSource::Named(b"main".to_vec()))
    );
    assert_eq!(
        hand_back_source(&empty, b"origin", &words(&["origin", "topic:main"])),
        Some(HandBackSource::Named(b"topic".to_vec()))
    );
    assert_eq!(
        hand_back_source(&empty, b"origin", &words(&["origin", "+topic:main"])),
        Some(HandBackSource::Named(b"topic".to_vec()))
    );
    assert_eq!(
        hand_back_source(
            &empty,
            b"origin",
            &words(&["--", "origin", "refs/heads/topic:refs/heads/main"])
        ),
        Some(HandBackSource::Named(b"refs/heads/topic".to_vec()))
    );

    // Multi-ref flags, matching `:`, colon-bearing rev `:/msg:dst`, multiple refspecs,
    // `remote.<r>.push`, or `push.default=matching`: `<branch>` placeholder.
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
    assert_eq!(
        hand_back_source(&matching, b"origin", &words(&[])),
        Some(HandBackSource::Placeholder)
    );
    assert_eq!(
        hand_back_source(&matching, b"origin", &words(&["origin"])),
        Some(HandBackSource::Placeholder)
    );
    let configured_push = records(&[(
        "remote.origin.push",
        Some("refs/heads/topic:refs/heads/main"),
    )]);
    assert_eq!(
        hand_back_source(&configured_push, b"origin", &words(&["origin"])),
        Some(HandBackSource::Placeholder)
    );
    assert_eq!(
        hand_back_source(&configured_push, b"origin", &words(&[])),
        Some(HandBackSource::Placeholder)
    );
    // Configured deletion-only `remote.<r>.push` withholds hand-back.
    let configured_delete = records(&[("remote.origin.push", Some(":main"))]);
    assert_eq!(
        hand_back_source(&configured_delete, b"origin", &words(&["origin"])),
        None
    );
    // An explicit single refspec overrides `remote.<r>.push`.
    assert_eq!(
        hand_back_source(
            &configured_push,
            b"origin",
            &words(&["origin", "HEAD:main"])
        ),
        Some(HandBackSource::Head)
    );
    // Dry-run and delete flag detection stop at `--`.
    assert!(pushes_dry_run(&words(&["--dry-run", "origin/main"])));
    assert!(pushes_dry_run(&words(&["-n", "origin/main"])));
    assert!(!pushes_dry_run(&words(&["origin/main"])));
    assert!(!pushes_dry_run(&words(&["--", "-n"])));
    assert!(pushes_delete(&words(&["--delete", "origin/main"])));
    assert!(pushes_delete(&words(&["-d", "origin/main"])));
    assert!(!pushes_delete(&words(&["origin/main"])));
    assert!(!pushes_delete(&words(&["--", "-d"])));

    // Deletions, wildcards, negative refspecs, `--tags` alone, and non-plain options: withheld.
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
    // Pushurl alone still configures the remote.
    let pushurl = records(&[("remote.up.pushurl", Some("/srv/private.git"))]);
    assert_eq!(
        push_looks_like_ref(&pushurl, b"up/main"),
        Some((&b"up"[..], &b"main"[..]))
    );
    // Unconfigured prefix, empty prefix, empty suffix, or no slash: None.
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
    // A literal configured remote or group named `origin/main` suppresses the hint.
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
    // A remote key without a URL/pushurl does not trigger.
    let no_url = records(&[(
        "remote.origin.fetch",
        Some("+refs/heads/*:refs/remotes/origin/*"),
    )]);
    assert_eq!(push_looks_like_ref(&no_url, b"origin/main"), None);
}
