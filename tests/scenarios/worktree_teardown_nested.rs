//! What a clean status leaves out of the order before `git worktree remove` that the manual
//! page's WORKTREES section gives (F10): a nested repository below a hidden path, held by
//! the private repository as a link alone, and the commit listing of a private branch that
//! has no commit.

use crate::harness::{
    End, Worktree, committing, dupe_succeeds, holds, linked_on_branch, under_each_release,
    without_maintenance, write,
};

#[test]
fn a_nested_repository_is_named_by_its_link_alone_and_an_unborn_head_is_left_out() {
    under_each_release(|s| {
        without_maintenance(s);
        let root = s.dir().join("project");
        s.attached_project(&root);
        let main = Worktree::read(s, &root);
        let wt = linked_on_branch(s, &main.root, &s.dir().join("project-agent"), "agent");
        dupe_succeeds(s, &wt.root, &["init"]);
        committing(s, &wt.root);

        // Step 5 on a private branch with no commit.
        let with_head = s
            .git("dupe log HEAD --branches --tags --not --remotes".split(' '))
            .from(&wt.root)
            .run();
        assert_eq!(with_head.end, End::Code(128), "{with_head:?}");
        let listing = ["log", "--branches", "--tags", "--not", "--remotes"];
        let without_head = dupe_succeeds(s, &wt.root, &listing);
        assert!(without_head.stdout.is_empty(), "{without_head:?}");

        let nested = wt.root.join("notes/tool");
        write(&nested, "work.md", b"in the nested repository alone\n");
        s.git(["init", "-q"]).from(&nested).succeeds();
        s.git(["add", "work.md"]).from(&nested).succeeds();
        s.commit_public(&nested);
        dupe_succeeds(s, &wt.root, &["add", "notes"]);
        dupe_succeeds(s, &wt.root, &["commit", "-q", "-m", "notes"]);

        // Step 2: the status is clean, and the link's mode is what names the repository.
        let status = dupe_succeeds(s, &wt.root, &["status", "--short", "-uall"]);
        assert!(status.stdout.is_empty(), "{status:?}");
        let staged = dupe_succeeds(s, &wt.root, &["ls-files", "--stage"]);
        let link = staged
            .stdout
            .split(|&byte| byte == b'\n')
            .find(|entry| entry.starts_with(b"160000 "))
            .unwrap_or_else(|| panic!("no link listed: {staged:?}"));
        assert!(link.ends_with(b"\tnotes/tool"), "{staged:?}");
        let committed = dupe_succeeds(s, &wt.root, &listing);
        assert!(holds(&committed.stdout, b"    notes\n"), "{committed:?}");

        // Why the step names it: the removal needs no `--force` and takes it.
        s.git(["worktree", "remove", wt.root.to_str().unwrap()])
            .from(&main.root)
            .succeeds();
        assert!(!nested.exists());
    });
}
