use super::tests::records;
use super::*;

fn ws<'a>(typed: &[&'a str]) -> Vec<&'a [u8]> {
    typed.iter().map(|word| word.as_bytes()).collect()
}

fn empty_places() -> Places {
    Places::new(
        [],
        [],
        [],
        crate::guards::destination::ReadFrom {
            root: std::path::Path::new("/nonexistent-root"),
            outside: None,
            home: None,
        },
    )
}

#[test]
fn refused_no_upstream_uses_placeholder_for_non_plain_and_preserves_plain_dry_run() {
    let places = empty_places();
    let origin_and_backup = records(&[
        ("remote.origin.url", Some("/srv/origin.git")),
        ("remote.backup.url", Some("/srv/backup.git")),
    ]);

    for (typed, expected) in [
        (
            &["-vv", "backup"][..],
            Some(Refused::NoUpstream {
                remote: None,
                dry_run: false,
            }),
        ),
        (
            &["--dry-run"],
            Some(Refused::NoUpstream {
                remote: Some(b"origin".to_vec()),
                dry_run: true,
            }),
        ),
        (
            &["origin", "-n"],
            Some(Refused::NoUpstream {
                remote: Some(b"origin".to_vec()),
                dry_run: true,
            }),
        ),
        (
            &["-oci.skip=value", "-n", "origin"],
            Some(Refused::NoUpstream {
                remote: Some(b"origin".to_vec()),
                dry_run: true,
            }),
        ),
        (
            &["--repo", "-n", "-n", "origin"],
            Some(Refused::NoUpstream {
                remote: Some(b"origin".to_vec()),
                dry_run: true,
            }),
        ),
        (
            &["-n", "--no-dry-run", "origin"],
            Some(Refused::NoUpstream {
                remote: Some(b"origin".to_vec()),
                dry_run: false,
            }),
        ),
        (
            &["--no-dry-run", "--dry-run", "--repo=origin"],
            Some(Refused::NoUpstream {
                remote: Some(b"origin".to_vec()),
                dry_run: true,
            }),
        ),
        (
            &["-n", "--no-dry-r"],
            Some(Refused::NoUpstream {
                remote: None,
                dry_run: false,
            }),
        ),
        (
            &["-nv", "origin"],
            Some(Refused::NoUpstream {
                remote: None,
                dry_run: false,
            }),
        ),
        (
            &["--dry-r"],
            Some(Refused::NoUpstream {
                remote: None,
                dry_run: false,
            }),
        ),
        (
            &["-nooption=value", "origin"],
            Some(Refused::NoUpstream {
                remote: None,
                dry_run: false,
            }),
        ),
        // `-d`/`--delete` passed as a separate option's value is not a deletion push.
        (
            &["-o", "-d", "origin"],
            Some(Refused::NoUpstream {
                remote: None,
                dry_run: false,
            }),
        ),
        (
            &["-vo", "-d", "origin"],
            Some(Refused::NoUpstream {
                remote: None,
                dry_run: false,
            }),
        ),
        (
            &["--push-option", "-d", "origin"],
            Some(Refused::NoUpstream {
                remote: None,
                dry_run: false,
            }),
        ),
        (
            &["--push-opt", "--delete", "origin"],
            Some(Refused::NoUpstream {
                remote: None,
                dry_run: false,
            }),
        ),
        // Explicit deletion suppresses branch-publishing hints even beside a bundle or
        // after an already-consumed `-o` value.
        (&["--delete", "-vv"], None),
        (&["-d", "-vv"], None),
        (&["-vo", "-o", "-d", "origin"], None),
        (&["--push-opt", "-o", "--delete", "origin"], None),
    ] {
        let after = ws(typed);
        let given = transfer::repository(Transfer::Push, &after);
        assert_eq!(
            refused(
                &origin_and_backup,
                given,
                Current::Branch(b"main"),
                &after,
                &places
            ),
            expected,
            "{typed:?}"
        );
    }
}

#[test]
fn refused_upstream_mismatch_requires_effective_push_remote_to_match_branch_remote() {
    let places = empty_places();
    for key in ["remote.pushDefault", "branch.topic.pushRemote"] {
        let mismatch_elsewhere = records(&[
            ("remote.origin.url", Some("/srv/origin.git")),
            ("remote.backup.url", Some("/srv/backup.git")),
            ("branch.topic.remote", Some("origin")),
            ("branch.topic.merge", Some("refs/heads/main")),
            (key, Some("backup")),
        ]);
        assert_eq!(
            refused(
                &mismatch_elsewhere,
                Repository::Default,
                Current::Branch(b"topic"),
                &[],
                &places
            ),
            None,
            "{key}=backup must not emit origin mismatch hint"
        );
        let after = ws(&["origin"]);
        assert_eq!(
            refused(
                &mismatch_elsewhere,
                Repository::Alone(b"origin"),
                Current::Branch(b"topic"),
                &after,
                &places
            ),
            Some(Refused::OtherName {
                remote: Some(b"origin".to_vec()),
                merge: b"refs/heads/main".to_vec(),
            }),
            "{key}=backup with explicit origin"
        );
    }

    let mismatch_same = records(&[
        ("remote.origin.url", Some("/srv/origin.git")),
        ("remote.backup.url", Some("/srv/backup.git")),
        ("branch.topic.remote", Some("origin")),
        ("branch.topic.merge", Some("refs/heads/main")),
        ("remote.pushDefault", Some("origin")),
    ]);
    assert_eq!(
        refused(
            &mismatch_same,
            Repository::Default,
            Current::Branch(b"topic"),
            &[],
            &places
        ),
        Some(Refused::OtherName {
            remote: Some(b"origin".to_vec()),
            merge: b"refs/heads/main".to_vec(),
        })
    );
    let non_plain = ws(&["-vv", "backup"]);
    assert_eq!(
        refused(
            &mismatch_same,
            transfer::repository(Transfer::Push, &non_plain),
            Current::Branch(b"topic"),
            &non_plain,
            &places
        ),
        Some(Refused::OtherName {
            remote: None,
            merge: b"refs/heads/main".to_vec(),
        })
    );
    // Placeholder mismatch hint ties its upstream claim to targeting the upstream remote.
    let line = hints::other_name(None, b"refs/heads/main");
    assert!(
        line.windows(b"where the push targeted the branch's upstream remote".len())
            .any(|w| w == b"where the push targeted the branch's upstream remote"),
        "{}",
        line.escape_ascii()
    );
}

#[test]
fn refused_detached_uses_placeholder_for_non_plain_and_names_plain_repo() {
    let places = empty_places();
    let origin_and_backup = records(&[
        ("remote.origin.url", Some("/srv/origin.git")),
        ("remote.backup.url", Some("/srv/backup.git")),
    ]);
    for typed in [&["-vv", "backup"][..], &["--rep=backup"]] {
        let after = ws(typed);
        let given = transfer::repository(Transfer::Push, &after);
        assert_eq!(
            refused(
                &origin_and_backup,
                given,
                Current::Detached,
                &after,
                &places
            ),
            Some(Refused::Detached { remote: None }),
            "{typed:?}"
        );
    }
    let repo_eq = ws(&["--repo=backup"]);
    assert_eq!(
        refused(
            &origin_and_backup,
            transfer::repository(Transfer::Push, &repo_eq),
            Current::Detached,
            &repo_eq,
            &places
        ),
        Some(Refused::Detached {
            remote: Some(b"backup".to_vec()),
        })
    );
}
