# How git-dupe works

What git-dupe runs, where your files' history lives, what it writes, and what it does
not do: more than the [README](../README.md) says, less than the specifications.
[What it is for](use-cases.md) has the uses, [Questions](questions.md) the usual
doubts, and [Installing](install.md) the ways to install it.

"Dupe" as in a duplicate of your checkout that only you see: a second repository laid
over the same working tree, each path belonging to one repository or the other. It has
nothing to do with duplicate files.

## If you know Git, you know git-dupe

git-dupe is Git, run against the dupe. `git dupe commit`, `diff`, `log`, `blame`,
`branch`, `switch`, `merge`, `rebase`, `stash`, `tag`, `remote`, `push`, `pull`,
`restore`, `rm`, `config`, `bisect`: each, the few refused forms below aside, is Git's
own command with Git's own options, output, pager, editor, hooks, aliases, and exit
status, on the paths of the working tree and the revisions of your own history, and a
branch switch in one repository never moves the other. Git's global options go before
`dupe`, as in `git -C project dupe status` and `git --no-pager dupe log`, and plain Git
reads the dupe too: `git --git-dir=.git/dupe log`. What there is to learn fits the one
screen of `git dupe help`:

- **Seven commands added.** `init` and `clone` attach the dupe and `detach` removes it;
  `hide` and `unhide` edit the list of hidden paths; `git` runs Git against the dupe with
  your words and no guard; `help` prints the texts.
- **Three commands changed** to fit a shared working tree. `status` and `add` act on the
  hidden paths instead of every file of the project, and `clean` cleans the project while
  sparing them.
- **A few forms refused.** `stash -u` and `-a`, which would stash the whole project, and
  a `push`, `pull`, `fetch`, `remote`, or `clone` naming the project's repository or any
  of its remotes. `git dupe git <words>` is the route to any of them when you mean it.

A day's work, from the root, is the commands you already type, after `git dupe`: see
what changed under the hidden paths, stage it as `git add -A` does, under them alone,
commit, take what your other machines pushed, and send what this one committed:

```sh
git dupe status
git dupe add -A
git dupe commit -m "Notes of the day"
git dupe pull
git dupe push
```

## The dupe and the hidden paths

After the [quick start](../README.md#quick-start), the project holds:

```text
project/
├── .git/dupe/     the dupe: the second repository
├── .gitdupe       yours: lists notes, the directory you hid
├── AGENTS.md      yours
├── notes/         yours
├── README.md      the project's
└── src/           the project's
```

`git status` lists none of your files, `git log` shows none of your commits, and
`git dupe status` lists none of the project's.

- The **dupe** is an ordinary Git repository inside the project's own `.git`, one per
  worktree: `.git/dupe` in the main worktree, and `.git/worktrees/<name>/dupe` in a
  linked one, whose working tree is that worktree's. The help texts and the manual page
  call it the private repository: private to you, as a repository of your own is, and
  not encrypted. Plain Git can read it, and clone, fetch, or push from it. It has its own
  object store, which the project's Git never opens, so the project's `git gc` and
  `git prune` leave it alone; and every Git process git-dupe runs against the dupe has
  the object-directory variables cleared, so a hook or alias of the project cannot
  redirect your objects into the project's store. Being inside `.git`, it is never
  committed and never cloned with the project; `git dupe clone` is the deliberate way
  back.
- A **hidden path** is one the project's Git ignores through rules git-dupe maintains in
  `.git/info/exclude`, so that `git status`, `git add -A`, and a public commit never see
  it. The hidden paths are `.gitdupe`, a file of yours at the root that lists the paths
  you hide, one per line; every path it lists, or, while it is missing from disk and
  staged, its staged version lists; and every file the dupe tracks, as a file you add
  is. Nothing versioned is added to the project. Prefer `git dupe hide <path>` over
  editing `.gitdupe` by hand: a hand-edit leaves `.git/info/exclude` unchanged until a
  `git dupe` command that updates the region runs (such as `git dupe status` —
  `git dupe help` does not update it), so public `git add -A` can stage newly listed
  paths in the meantime (and once a child tracked only by public Git under a listed
  directory is publicly tracked, a later `git dupe status` prints no warning for it).
  Separately, pre-hiding a path before files or a directory stand there can succeed
  without a warning even when an exposure condition such as a `.gitignore` `!` rule for
  directories or files (`!notes/`, or `*` with `!*/` and `!*.md`) will re-include them
  once they exist: after a hand-edit, file creation, or move, run `git dupe status`,
  resolve any exposure warning (since `git dupe status` reports exposure without stopping
  public `git add -A` from selecting exposed files), and preview public staging with
  `git add -A -n` (plain `git status` omits untracked files when
  `status.showUntrackedFiles=no`) before running public `git add`.
- **`.gitdupe`'s attributes.** `git dupe init` and `git dupe clone` put the line
  `/.gitdupe -text merge=union` in the dupe's own `info/attributes`, after any lines a
  template put there, and `git dupe init` run again adds it to a dupe an earlier release
  attached. `-text` tells Git to convert no line ending in `.gitdupe`, whatever
  `core.autocrlf` says, and `merge=union` to merge two branches' changes to it with Git's
  own union driver, which keeps both sides' lines where both changed the same place: two
  branches that each hid a path merge, or rebase, with both paths listed. A path one
  branch alone unhid is unhidden by the merge, as any change made on one side alone is,
  and the command warns of what that leaves visible to the project's Git.
- Three commands are changed to fit a shared working tree: `git dupe status` and
  `git dupe add` act on the hidden paths instead of every file of the project, and
  `git dupe clean` cleans the project while sparing them. `git dupe stash -u` and `-a`,
  which would stash the whole project, are refused, and so are a `push`, `pull`,
  `fetch`, `remote`, or `clone` naming the project's repository or any of its remotes.
  Every other Git command, `commit`, `diff`, `log`, `restore`, `switch`, `merge`, runs
  against the dupe unchanged.
- **What it writes.** Of its own accord, git-dupe writes the worktree's dupe, its own
  marked region of `.git/info/exclude` (and `.git/info` when it is missing, and the
  removal of a region whose worktree's dupe is gone), the empty lock file
  `.git/git-dupe.lock`, which it never removes and under which the worktrees of a
  project take turns at that file, and `.gitdupe`; `git dupe clone`
  also writes the files it checks out, and `git dupe clean` runs your `git clean`,
  never deleting a hidden path, or refuses the few forms that could take one. Beyond
  that, a Git command writes where your words tell Git to. No hook, no daemon, no edit
  to `.gitignore` or to the project's configuration, no dependency beyond Rust's
  standard library, and the only program it runs is `git`.

Your history lives in `.git/dupe`, or, in a linked worktree, in that worktree's own Git
directory under `.git/worktrees/`. Delete the clone, or remove the worktree, and
unpushed history goes with it, and so does a file in no commit: before removing a
worktree, save its work in the order [Questions](questions.md) gives. `git dupe detach`
is the way out: it leaves every file on disk, and refuses, without `--force`, while a
change is uncommitted, a private merge or rebase holds an unapplied autostash, or a commit
of a branch, a tag, a stash entry, or `HEAD` is on no remote.

## Limits

- **Paths are compared as spelled, on a case-insensitive volume too.** Such a volume,
  macOS's default and NTFS, makes one difference: git-dupe compares paths as spelled, so
  a path spelled in another case is another path to it, while the project's Git ignores
  a hidden path in every spelling of its ASCII case.
- **Git 2.43.0 or newer, below 3.0.0.** No single feature needs it; it is the floor the
  suite covers, and Ubuntu 24.04's stock Git. [Installing](install.md#git) says what
  older distributions ship. `git dupe init` and `git dupe clone` name an older Git, from
  2.31.0 on, in a warning before they go on.
- **Nothing is encrypted.** The dupe's remote is an ordinary Git remote: what you push
  is stored there as you pushed it, for whoever can read that repository. Push to one
  you would trust with the files, and keep out what you would not push to any Git
  repository, credentials and keys above all, or encrypt them before you add them.
- **Plain `git` is not guarded.** To the project's Git a file of yours is an ignored
  file: `git clean -x` deletes it, `git stash -a` stashes it, `git add -f` makes it
  public, and a public pull or checkout that brings a file to its path overwrites it.
  Commit first. After a clean, inspect `git dupe status --short`, check public
  `git ls-files` and `git status --short -uall --ignored` for any project file at, above,
  or below a missing path, and confirm on disk that nothing stands at the missing path and
  each parent is a directory. Then restore only confirmed missing paths by name,
  shell-quoting each actual filename (with `GIT_ICASE_PATHSPECS`, `GIT_GLOB_PATHSPECS`,
  and `GIT_NOGLOB_PATHSPECS` unset): use `git dupe restore -- <paths>` from the root (or
  `git --literal-pathspecs dupe restore -- <paths>` if a name holds `*`, `?`, `[`, `\` on
  Linux/macOS, or starts with `:`), or
  `git --no-literal-pathspecs dupe restore -- ':(top,literal)<path>'` from any directory
  (avoiding unguarded `:/<path>`, where leading `!` or `^` is exclude magic); reserve
  `git dupe restore :/` (from the root or any subdirectory) for intentionally resetting
  every file the dupe tracks (within any private sparse-checkout set) as last staged,
  because it overwrites surviving unstaged edits and overlapping project files (which a
  public `git add` then stages; there `git dupe show HEAD:<path>` reads the committed
  version and `git dupe show :<path>` the staged one). `git dupe clean` cleans the project
  while sparing them.
  Public `git stash -u`, `git add -A`, and `git add .` leave them alone, as they leave
  any ignored file.
- **Tools that pack the checkout can take your files.** `npm pack` and a Docker build
  context made from the checkout read their own ignore files and never
  `.git/info/exclude`, so a tarball or an image can hold your files, an untracked draft
  and `.gitdupe` included, while `git status` is clean. See what goes in first, as
  `npm pack --dry-run` lists it, or pack from a fresh clone of the project.
- **A private pull can overwrite a file the project ignores.** A file the project
  ignores that the dupe does not track yet on this machine is overwritten without a
  word, as Git overwrites any ignored file, when a private `pull`, `switch`,
  `checkout`, `merge`, or `rebase` brings a file to its path from another machine.
  `git dupe clone` keeps such files, and Git's own `switch`, and `checkout` of a
  branch, refuse to overwrite them under `--no-overwrite-ignore`.
- **The remote guard compares names.** `push`, `pull`, `fetch`, `remote`, and `clone`
  are refused when a word names the project's repository, one of its remotes, or one of
  its worktrees, and `push`, `pull`, and `fetch` also when a remote of the dupe's
  configuration does. A URL Git rewrites through `url.<base>.insteadOf`, a path
  beginning with `~` and a user's name, a remote defined by a file in a `remotes` or
  `branches` directory, and an `ssh://` URL whose user part holds an encoded `/`, which
  Git decodes before it finds the host, are not seen through; nor, on Windows, are a UNC
  path to a local drive, a `/<path>` that Git for Windows's shell reads below Git's own
  installation, and a public remote reached through that shell's `/proc`.
- **One command at a time in a worktree.** git-dupe commands in one worktree must not
  overlap each other or a public Git command that writes to that worktree, and one
  person or agent works in a worktree at a time; nothing is promised when they do.
  Commands in different worktrees may run at the same time.
- **Each worktree on its own.** A linked worktree is attached by its own `git dupe init`
  or `git dupe clone`, and has its own dupe, hidden paths, and history. Its exclude rules
  apply in every worktree, since `.git/info/exclude` is shared: a path one worktree hides
  is ignored by the project's Git in the others too. `git worktree remove` and
  `git worktree prune` delete a linked worktree's dupe with it, whatever files of yours
  stand on disk, which are ignored files to the project's Git: save its work first, in
  the order [Questions](questions.md) gives.
- **Several thousand private files, not any number.** Files below a hidden directory do
  not count one by one: `notes/` is one hidden path. A file tracked by itself is one, so
  `git dupe unhide notes/` leaves one for each file tracked there. Several thousand of
  those are covered, and Git's own work grows with them. With hundreds of them in a
  directory that is wholly yours, `git dupe hide <dir>` makes `git dupe status` several
  times faster, Git then given the one directory. Status then also lists what the dupe
  does not track there, and thousands of such files make it slower instead.
- **Four commands need the hidden paths they act on to fit on one Git command line.** They
  are `git dupe status`; `git dupe add -p`; `git dupe add -e`; and `git dupe clean`, which
  gives Git a directory that holds nothing but hidden paths in place of all of them, but
  not with `-X`, with a pathspec, or where the directory also holds a `.gitignore` or a
  nested repository. They refuse a list that does not fit, naming the count, and never act
  on part of it. Most often a `hint:` then names the way out: `git dupe hide <dir>` makes
  a directory that holds many of the paths one path, and hides everything else there too,
  now or later. It names no directory in which the project tracks a file. Where hiding
  one directory is not enough, the next refusal names another. Where hiding directories is
  no way out, the hint after `git dupe status` names `git dupe git status` instead: Git's
  own status of the dupe, which shows the changes to the files tracked there and, by
  default, no untracked file. The other three then give no hint. Every other command does
  its work whether or not the paths fit.

- **An end forced on git-dupe alone leaves Git running.** A terminal's Ctrl-C reaches
  git-dupe and its Git child together and ends both. A signal sent to the git-dupe
  process alone by its process number, or `TerminateProcess` on Windows, ends git-dupe at
  once with that end's status, and the Git command it was waiting on runs on to its own
  end, as the child of any launcher not told to stop does, so that a caller who ended it
  that way cannot take its end for Git's.

### On Windows

The commands of a day's work hold in PowerShell, `cmd`, and Git Bash. Windows differs in
these, where keeping Linux's and macOS's behavior is impossible or out of proportion:

- Its command line is shorter, 32,767 UTF-16 code units, which a few hundred hidden
  paths can fill: in `git dupe status` each takes its own length and 15 more, and 2 more
  when it holds a space. The commands that refuse a longer list, named above, then refuse
  sooner than on Linux and macOS, and the others do their work as they do there.
- `.gitdupe` is read as UTF-8, its byte order mark and CRLF line endings dropped. What
  Windows PowerShell 5.1's `>` writes is UTF-16: that file cannot be read, every command
  says so in a warning and leaves the exclude rules as they stood, so that what they hid
  stays hidden, and `git dupe hide`, `unhide`, and `clean` refuse until it is saved as
  UTF-8. Add a path with `git dupe hide <path>`, which writes it as UTF-8, not with
  PowerShell 5.1's `Add-Content`, which, to a `.gitdupe` with no byte order mark, as
  git-dupe writes it, writes `?` for each character outside the system's ANSI code page:
  the path it meant is then not hidden, and `git dupe clean -fdx` deletes what stands
  there.
- A name stored in an index or in `.gitdupe` that is not valid UTF-8 cannot stand on a
  command line: a command that would need one there is refused, naming the path, and
  otherwise it is named in a warning.
- There is no `man` and no page: `git dupe help` and `-h` are the documentation, and
  `git dupe --help` is Git's own failure for a page it lacks.
- A Ctrl-C ends a command with no particular exit status.
- An NTFS junction counts as a symbolic link: a hidden path below one is warned about
  and `git dupe clean` refuses, though Git walks a junction as a directory. A path of
  another worktree's hidden paths that lies below one is not warned about.
- Where `core.symlinks` is false, a private symbolic link is checked out as a file
  holding its target, as Git does for any repository.
- A path past 260 characters fails in Git unless `core.longpaths` is set, which
  git-dupe does not do of its own accord, and every file in the dupe stands five
  characters deeper than its counterpart in `.git`.
- `cmd` and PowerShell do not expand `*`, so `git dupe add notes/*.md`, which Git Bash
  expands, is a usage error in them. `cmd` does not read the `"$(…)"` of the command
  that attaches a linked worktree. A command a git-dupe line offers is quoted for a
  POSIX shell, as Git Bash reads it.
- Under Git for Windows 2.43 through 2.47, a Git command in another worktree that opens
  `.git/info/exclude` at the moment git-dupe replaces it can fail with Git's own
  message that it cannot use that file, exit 128, and succeeds when run again; so can
  git-dupe's own question of which hidden paths are exposed, which then says in a
  warning that it could not be checked and is asked again by the next command. From
  2.48 on Git reads the old file or the new.
- Through a dangling symbolic link at `.git/info/exclude`, every Git for Windows command
  that reads the file fails, so that a git-dupe command warns that exposure could not
  be checked, where Linux's and macOS's Git answer.
- In `git dupe status`, a path the project tracks under the hidden paths whose spelling
  holds no ASCII byte other than `/` is left out with everything below it, where on
  Linux and macOS a staged deletion or an untracked file below it stays shown.

## Built to a specification

git-dupe is new, and a tool that writes inside `.git` has to earn trust, so it is held to
a specification. [`PRODUCT_SPECIFICATION.md`](../PRODUCT_SPECIFICATION.md) says, in
numbered lines, what git-dupe does, the guarantees it keeps, and what it never does;
[`TECHNICAL_SPECIFICATION.md`](../TECHNICAL_SPECIFICATION.md) says how each guarantee
holds. The code follows both, and a change of behavior amends the specification first.
The scenario suite, the specification's own `Done when` among it, runs on pushes to `main`
and on pull requests on x86-64 and ARM64 Linux, on an Apple silicon Mac, on an Intel Mac,
and on Windows Server, under Git 2.43.0
and 2.56.0, the oldest and the newest release it lists
([CI](https://github.com/BrianWeiHaoMa/git-dupe/actions/workflows/ci.yml)), all but
its timing of six commands among 100,000 files, which a shared runner decides as much
as git-dupe does, and in full before each release, on Linux, on macOS, and on Windows 11,
under every minor release between them, fourteen at this writing, each built from source
on Linux and macOS, and on Windows the `MinGit` build of Git for Windows unpacked in
place of one, a part of a check Windows cannot hold reporting itself unavailable and
naming why.

**How it was built.** I wrote the product specification and own every decision in it:
the command surface, what is refused, what is left to plain Git, and the tradeoffs
behind each. Coding agents wrote most of the Rust and the scenarios, to those two
documents and under my direction, and I reviewed each change against them before it
landed. The rules they worked under are the ones in [`CONTRIBUTING.md`](../CONTRIBUTING.md):
one directory of code per part of the technical specification's `Composition`; code,
checks, and documents citing the lines they serve by label; a change of behavior
amending the specification before it touches the code; and no check weakened or skipped
to get to green. The first commit is a squash of the history before the tag.

Read the specification beside the code and judge for yourself whether git-dupe keeps
what it promises inside its `Operating envelope`. When something you ran does not go as
a line says, [`CONTRIBUTING.md`](../CONTRIBUTING.md) says how to report it, and the issue
form asks for exactly that.
