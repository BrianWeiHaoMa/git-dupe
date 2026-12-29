# Questions

What people ask once git-dupe is in a project of theirs. The [README](../README.md) has
the quick start, [How it works](how-it-works.md) what git-dupe runs, writes, and leaves
alone, and [What it is for](use-cases.md) the uses it was made for.

- **Agents working several branches at once, in linked worktrees?** Each worktree is a
  workspace of its own, and your work moves between worktrees as between machines. In
  one that `git worktree add` made, run
  `git dupe clone "$(git rev-parse --git-common-dir)/dupe"` to attach it from the main
  worktree's dupe; then `git dupe push origin HEAD:refs/heads/agent` there (each
  worktree choosing a fresh name no branch or tag there has) puts its branch in the
  main worktree's dupe, and `git dupe merge agent` in the main worktree takes it (or
  `git dupe merge refs/heads/agent` if a tag shares the name).
  Attached instead by `git dupe clone <url>` of your remote, it moves its work through
  that remote with `git dupe push` and `git dupe pull`. After `git worktree move`, run
  `git dupe init` in the new place so that plain Git finds it again.
- **Is everything in a worktree saved, before `git worktree remove`?** A push alone does
  not say. `git worktree remove` deletes the worktree's dupe, and for working-tree files
  refuses only when public `git status` reports a path (which omits ignored files, and
  also omits untracked files when public `status.showUntrackedFiles=no` is set): your
  private files are ignored files to the project's Git, which removes them without asking.
  In that worktree, in this order, as the manual page's WORKTREES section gives it:
  First handle any paused private merge or rebase (a pending autostash does not appear in
  `git dupe stash list`). When no distinct staged autostash version needs preserving,
  resolve any conflicts and finish (`git dupe commit`, with `--allow-empty` for an empty
  squash holding a pending autostash, or `git dupe rebase --continue`, or `--skip` for an
  empty patch you want to omit) or abort (`git dupe merge --abort` while a merge stands,
  or `git dupe rebase --abort`); check for and resolve conflicts if reapplying the
  autostash conflicts. To keep a pending autostash's distinct staged version intact in
  `git dupe stash list` (finishing or aborting reapplies an autostash without `--index`,
  dropping it), run `git dupe merge --quit` or `git dupe rebase --quit` instead — note
  that `--quit` removes the merge or rebase state (so `--abort` no longer works), leaves
  the index and working tree as they stand (including any `UU` conflicts, which must be
  resolved with `git dupe add`/`rm` before committing or popping stashes; if abandoning
  the index result with `git dupe reset --merge`, save wanted edits and staged resolutions
  from the pause first, and resolve remaining conflicts if `reset --merge` refuses over
  unstaged edits), and for rebase leaves `HEAD` detached (keep wanted replayed commits by
  staying on detached `HEAD` to push below or running `git dupe branch <name> HEAD` before
  `git dupe switch <branch>`).
  Then `git dupe status --short -uall` lists what no commit holds under the hidden paths,
  `??` an untracked file and `!!` one the project ignores: commit any wanted staged index
  version first (`git dupe commit`) before staging working-tree edits (so an `MM` entry
  keeps both versions as separate commits), then stage remaining edits, `??` files, and
  wanted `!!` files with `git dupe add <path>` (`-f` for a `!!` one; for a confirmed
  private file holding `*`, `?`, `[`, or leading `:`, use the `--literal-pathspecs` form
  below with `GIT_ICASE_PATHSPECS`, `GIT_GLOB_PATHSPECS`, and `GIT_NOGLOB_PATHSPECS`
  unset, with `-f` for `!!` and without `-f` for `??`) and run
  `git dupe commit`. A nested repository at or below a hidden path is committed as only a
  link to its commit: once that link is current, this status is clean whatever commits,
  branches, or stash entries exist in that repository alone, and `git worktree remove`
  deletes them. From the root, `git dupe ls-files --stage` lists each link with mode
  `160000`: save what each one alone holds from inside it, by a push for instance.
  A warning that a path stands here and is hidden by another worktree
  alone names a path that status does not list: run `git dupe add <path>` (with `-f` where
  Git says the project ignores it), and after adopting a directory repeat
  `git dupe status --short -uall` (since `git dupe add <dir>` exits 0 without naming
  ignored children beside non-ignored files, as plain `git add` does), inspect any `!!`
  entries, force-add wanted ignored files by name with `git dupe add -f -- <path>` (or,
  with `GIT_ICASE_PATHSPECS`, `GIT_GLOB_PATHSPECS`, and `GIT_NOGLOB_PATHSPECS` unset,
  `git --literal-pathspecs dupe git add -f -- <path>` for a confirmed private file holding
  `*`, `?`, `[`, or leading `:`), and commit. `git dupe stash list` shows the stash
  entries, which ordinary branch pushes omit (an explicit refspec such as
  `stash@{0}:refs/heads/<name>` backs up the whole entry, or save them here). Before each
  pop, record any untracked or ignored paths from `-u` or `-a` with
  `git dupe stash show --only-untracked --name-only 'stash@{0}'`. Repeat
  `git dupe stash pop --index` (which restores what was staged; if `pop` fails, Git keeps
  the entry: stop, inspect for any partial application, and back up the whole entry or
  recover all its snapshots — `stash@{0}^2` for staged, `stash@{0}` for working, and
  `stash@{0}^3` when present for untracked/ignored files — before `git dupe stash drop`;
  to retry after an index-restore failure, save wanted edits, clear any partial
  application, and run `git dupe stash pop --no-index` only after confirming the retained
  stash holds no distinct staged version because either
  `git dupe diff --name-only --exit-code 'stash@{0}^1' 'stash@{0}^2' --` or
  `git dupe diff --name-only --exit-code 'stash@{0}^2' 'stash@{0}' --` prints nothing and
  exits 0). After each pop, commit any staged changes first, check
  `git dupe status --short -uall` and the path list recorded before popping (since
  `git dupe status` is confined to hidden paths) for any restored untracked (`??`) or
  ignored (`!!`) files, stage wanted ones with `git dupe add -- <path>` (`-f` for `!!`, or
  the `--literal-pathspecs` form above with those three pathspec variables unset for
  metacharacter names) and commit them, and run
  `git dupe commit -a` where unstaged tracked changes remain, until `git dupe stash list`
  is empty.
  `git dupe fetch --all --prune`, then
  `git dupe log HEAD --branches --tags --not --remotes` (without `HEAD` while the current
  private branch has no commit, because Git refuses it then), lists the commits no
  remote-tracking branch holds: `git dupe push origin <branch>` sends a branch, and
  `git dupe push origin HEAD:refs/heads/<name>`, or `<tag>~0:refs/heads/<name>`, the commit
  `HEAD` or a tag names, to a branch of a name no branch or tag there has; attached from
  another worktree's dupe, that is how this branch goes back, and `git dupe merge <name>`
  in that worktree takes it, as the hint after a refused push there says. Also run public
  `git status --short -uall` to catch any non-ignored untracked file that public
  `status.showUntrackedFiles=no` would otherwise hide from `git worktree remove`.
  `git dupe detach` without `--force` refuses while a change is staged, a tracked file is
  modified, a private merge or rebase holds an unapplied autostash, or a commit or a stash
  entry is on no remote, but it sees no untracked file, nor one the project ignores.
- **How do I rename a hidden directory?** First check `git ls-files -- notes` from the
  root: if the project tracks any path under `notes`, stop before moving, leave those
  files at their public paths, and move the private files separately. Otherwise choose a
  new name where nothing stands on disk (no file, directory, or symbolic link), hide it
  first, then move, then unhide the old one only after the move succeeds, each from the
  root: `git dupe hide journal/`, then `git dupe mv notes journal` (or plain
  `mv notes journal` when nothing in the directory is privately tracked), then, once the
  move succeeds, `git dupe unhide notes`. No step lets the project's Git see a file of
  yours, unless a rule of the project's re-includes the new name, which a warning then
  names — because a `.gitignore` `!` rule for directories or files may only match once the
  directory stands there after the move, run `git dupe status` after a plain `mv` (or
  check any warning from `git dupe mv` or `git dupe unhide`) and resolve any winning `!`
  rule before public staging; where `git dupe hide` refuses the new name, stop there:
  nothing has moved. `git dupe mv` alone leaves `.gitdupe` as it was, so moving a listed
  directory, a parent above listed paths, or a subdirectory out of a listed directory to a
  place nothing remaining in `.gitdupe` hides leaves untracked files under the new place
  visible to the project unless another ignore rule covers them; its hint names
  `git dupe hide` for each new place (advising to check what stands there first when
  moving a subdirectory out of a listed ancestor) and, where listed paths moved, then
  `git dupe unhide` for those old paths (leaving any still-needed ancestor listed), or
  editing `.gitdupe` and running `git dupe add -- .gitdupe` when a path holds `*`, `?`, or
  `[`, or, where the project tracks a path under a moved listed path, a partial source, or
  a new place to hide, the `git dupe mv` back.
  A public `git mv` of a directory that holds private files moves them too, to paths
  nothing hides: hide each one's new path first; `git dupe add -A` then records the move,
  with `git dupe add -f` for a moved file the project ignores.
- **Does the dupe come along when someone clones the project?** No. `.git` is not part
  of a clone, so nothing of yours is in the project. In a fresh clone,
  `git dupe clone <url>` writes the files that are missing, but none at a path the
  project tracks, keeps any already there, and names the ones that differ.
- **Two people on the same project?** Each clone has its own `.git/dupe`, its own
  `.gitdupe`, and its own remote, one person per clone; nothing shows in the project for
  anyone else. What a team shares, it shares through a remote, as the kit under
  [What it is for](use-cases.md#what-it-is-for) does.
- **My agent runs `git add -A` all day.** Anything that finds files through the ignore
  rules, `add -A`, `add .`, `commit -a`, `status`, never picks up a hidden path. What
  writes the index from an explicit tree or patch can: `add -f`, or a merge, rebase, or
  patch that brings a file to that path. The path is then tracked by both repositories,
  stays hidden, and every git-dupe command warns until one side lets go.
- **When does editing `.gitdupe` by hand take effect?** Only after a `git dupe` command
  that updates `.git/info/exclude` finishes — such as `git dupe status` (not
  `git dupe help`, `-h`, `--version`, a usage error, or `detach`). Prefer
  `git dupe hide <path>`; if you edit `.gitdupe` by hand, run `git dupe status`, resolve
  any warnings, and preview public staging with `git add -A -n` (plain `git status` omits
  untracked files when `status.showUntrackedFiles=no`) before running public `git add`.
  Otherwise `git add -A` can stage files under the newly listed directory, and once a
  child tracked only by public Git is publicly tracked, a later `git dupe status` prints
  no warning for that child.
- **What if the team's `.gitignore` has a `!` rule for my path?** `.gitignore` outranks
  `info/exclude`, so the path is exposed. git-dupe names it, and the deciding rule with
  its file and line, after every command until the rule or the path changes, unless a
  sparse checkout keeps that `.gitignore` out of the working tree, where git-dupe does
  not read it. Nothing is lost, but until then a public `git add -A` would stage it, so
  move the path or change the rule. When you pre-hide a path before anything stands there
  (`git dupe hide notes/`), a directory or child-file `!` rule (such as `!notes/` or `*`
  with `!*/` and `!*.md`) may not match yet, so `hide` succeeds with no warning. Once
  files or a directory stand there (created or moved), run `git dupe status` before public
  staging: it diagnoses the winning `!` rule in a warning, while public `git add -A` still
  selects exposed files until you move the path or change the rule.
- **I ran plain `git clean -x` or `git stash -a` by habit?** Plain `git` is not guarded,
  so it removes private files as ignored files. After `git clean -x`, inspect
  `git dupe status --short` first, check for tracked-by-both warnings, check public
  `git ls-files` and `git status --short -uall --ignored` from the root for any project
  path at, above (a project file standing where a private parent directory goes draws no
  git-dupe warning), or below a missing path, and confirm on disk that nothing stands at
  the missing path and each existing parent is a directory. Then restore only confirmed
  missing paths by name, shell-quoting each actual filename (`git dupe status --short`
  uses display quoting) with `GIT_ICASE_PATHSPECS`, `GIT_GLOB_PATHSPECS`, and
  `GIT_NOGLOB_PATHSPECS` unset: use `git dupe restore -- <paths>` from the root (or
  `git --literal-pathspecs dupe restore -- <paths>` if any name holds `*`, `?`, `[`, `\`
  on Linux/macOS, or starts with `:`, so Git does not match surviving siblings or read
  pathspec magic), or `git --no-literal-pathspecs dupe restore -- ':(top,literal)<path>'`
  from any directory (not unguarded `:/<path>`, where Git also parses leading `!` or `^`
  as exclude magic and matches wildcards), so you do not overwrite surviving unstaged edits after a partial clean (such
  as `git clean -fx` without `-d` or a path-limited clean) or any project file (see the
  next question). Reserve `git dupe restore :/` (from the root or any subdirectory) for intentionally resetting every privately tracked file
  (within any private sparse-checkout set) as last staged (edits never staged are gone).
  After `git stash -a`, the project's stash still holds the removed files, including edits
  never staged (`git stash list`, and `git show "stash@{<n>}^3:<path>"` or
  `git stash apply` while those paths are absent).
- **What if the project later adds a file at my path?** A public pull or checkout
  overwrites yours, and both repositories then track the path: `git dupe status` and the
  other commands warn of it, naming the command that releases it from each. The file
  there is now the project's, and a public `git add` stages whatever stands there, so
  `git dupe restore :/` would put yours where the project's next commit takes it. Commit
  first. Then, from the root, `git dupe show HEAD:<path> > <new path>` (or
  `git dupe show :<path> > <new path>` for a newer staged version) saves yours under
  another path, `git dupe add -f -- <new path>` makes that one private, and
  `git dupe rm --cached -- <path>` gives the project's path up; the warning spells the
  two `rm --cached` commands for the path it names. Once that `git dupe rm --cached` is
  committed and pushed, `git dupe pull` on another machine that already tracked the path
  can delete the project's file from disk there (when it matches what the private
  repository had), and `git restore -- <path>` brings it back.
  `git dupe clone` on another machine keeps the project's file and names it the same way.
- **A search from the root misses my notes?** ripgrep, and the search tools of coding
  agents built on it, skip what `.git/info/exclude` ignores, as they skip whatever Git
  ignores, so `rg <text>` from the root finds nothing in a hidden path.
  `git dupe grep <text>` searches the files the dupe tracks, and a search scoped to a
  hidden directory, `rg --no-ignore --hidden <text> notes/`, finds an untracked draft
  too, one whose name begins with a dot included.
- **Git warns of an embedded repository after `git dupe add`?** A hidden directory that
  holds a repository of its own, a linked worktree an agent harness makes under
  `.claude/worktrees/` or a skill cloned from its repository, is staged as one link to
  its commit and not as its files, so another machine's `git dupe clone` writes none of
  them. The `git rm --cached` Git's warning offers acts on the project and fails;
  `git dupe rm --cached -f -- <path>` takes the link out of the dupe, leaving the files on
  disk, and a line naming the path in the dupe's own `info/exclude`,
  `.git/dupe/info/exclude` in the main worktree, keeps the next `git dupe add` from
  staging it again.
- **The project uses Git LFS?** Your files share its working tree, so its
  `.gitattributes` applies to them. With Git LFS's filters in your global configuration,
  where `git lfs install` puts them, a private file that matches one of its LFS patterns
  is committed as a pointer, and `git dupe push` sends its content to the LFS store the
  project's `.lfsconfig` names, which can be the team's; `git dupe lfs env` shows that
  store before the first push. Filters set in the project's `.git/config` alone, as
  `git lfs install --local` sets them, do not reach the dupe, which has a configuration
  of its own, and the file is committed whole. On another machine without Git LFS,
  `git dupe clone` writes the pointer and `git dupe status` is clean; once Git LFS is
  installed there, `git dupe lfs pull` brings the content.
- **How do I get out?** `git dupe detach` removes the worktree's dupe and its own region
  of `.git/info/exclude`, leaving the rest of that file but the region of a worktree
  whose dupe is gone, leaves every file on disk, `.gitdupe` included, and warns which
  paths the project can now see and which another worktree still hides. Without
  `--force` it refuses while a change is uncommitted, a private merge or rebase holds an
  unapplied autostash, or a commit of a branch, a tag, a stash entry, or `HEAD` is on no
  remote; history removed by `detach --force` is gone, since git-dupe keeps no copy. [Installing](install.md#uninstalling) says how to remove
  git-dupe itself.
