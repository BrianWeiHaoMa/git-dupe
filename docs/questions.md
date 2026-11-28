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
  not say. `git worktree remove` deletes the worktree's dupe, and your files there are
  ignored files to the project's Git, which removes them without asking. In that worktree,
  in this order, as the manual page's WORKTREES section gives it:
  `git dupe status --short -uall` lists what no commit holds under the hidden paths, `??`
  an untracked file and `!!` one the project ignores: `git dupe add <path>`, with `-f`
  for a `!!` one, then `git dupe commit`, keeps each. A warning that a path stands here
  and is hidden by another worktree alone names a file that status does not list:
  `git dupe add <path>`, with `-f` where Git says the project ignores it, and a commit
  keep it. `git dupe stash list` shows the stash entries, which no push sends: repeat
  `git dupe stash pop --index` (which restores what was staged; if `pop` fails, Git keeps
  the entry: stop to resolve, commit, and run `git dupe stash drop`, or retry without
  `--index` only if nothing staged differs from the working tree), running
  `git dupe commit` where something is staged and `git dupe commit -a` where unstaged
  tracked changes remain, until `git dupe stash list` is empty.
  `git dupe fetch --all --prune`, then
  `git dupe log HEAD --branches --tags --not --remotes`, lists the commits no
  remote-tracking branch holds: `git dupe push origin <branch>` sends a branch, and
  `git dupe push origin HEAD:refs/heads/<name>`, or `<tag>~0:refs/heads/<name>`, the commit
  `HEAD` or a tag names, to a branch of a name no branch or tag there has; attached from
  another worktree's dupe, that is how this branch goes back, and `git dupe merge <name>`
  in that worktree takes it, as the hint after a refused push there says.
  `git dupe detach` without `--force` refuses while a change is staged or a commit or a
  stash entry is on no remote, but it sees no untracked file, nor one the project ignores.
- **How do I rename a hidden directory?** First check `git ls-files -- notes` from the
  root: if the project tracks any path under `notes`, stop before moving, leave those
  files at their public paths, and move the private files separately. Otherwise choose a
  new name where nothing stands on disk (no file, directory, or symbolic link), hide it
  first, then move, then unhide the old one only after the move succeeds, each from the
  root: `git dupe hide journal/`, then `git dupe mv notes journal` (or plain
  `mv notes journal` when nothing in the directory is privately tracked), then, once the
  move succeeds, `git dupe unhide notes`. No step lets the project's Git see a file of
  yours, unless a rule of the project's re-includes the new name, which a warning then
  names; where `git dupe hide` refuses the new name, stop there: nothing has moved.
  `git dupe mv` alone leaves `.gitdupe` listing `notes`, and what the dupe does not track
  under `journal` is then visible to the project; its hint names the two commands that
  list `journal` instead, or, where the project tracks a path under the old or new name,
  the move back.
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
- **What if the team's `.gitignore` has a `!` rule for my path?** `.gitignore` outranks
  `info/exclude`, so the path is exposed. git-dupe names it, and the deciding rule with
  its file and line, after every command until the rule or the path changes, unless a
  sparse checkout keeps that `.gitignore` out of the working tree, where git-dupe does
  not read it. Nothing is lost, but until then a public `git add -A` would stage it, so
  move the path or change the rule.
- **I ran plain `git clean -x` or `git stash -a` by habit?** Plain `git` is not guarded,
  so it removes private files as ignored files. After `git clean -x`, from the root or any
  subdirectory, `git dupe restore :/` brings back every privately tracked file as last
  staged (edits never staged are gone); if the project also tracks any of those paths,
  restore only the unaffected paths by name so you do not overwrite the project's file
  (see the next question). After `git stash -a`, the project's stash still holds the
  removed files, including edits never staged (`git stash list`, and
  `git show "stash@{<n>}^3:<path>"` or `git stash apply` while those paths are absent).
- **What if the project later adds a file at my path?** A public pull or checkout
  overwrites yours, and both repositories then track the path: `git dupe status` and the
  other commands warn of it, naming the command that releases it from each. The file
  there is now the project's, and a public `git add` stages whatever stands there, so
  `git dupe restore :/` would put yours where the project's next commit takes it. Commit
  first. Then, from the root, `git dupe show HEAD:<path> > <new path>` saves yours under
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
  `--force` it refuses while a change is uncommitted or a commit of a branch, a tag, a
  stash entry, or `HEAD` is on no remote; history removed by `detach --force` is gone,
  since git-dupe keeps no copy. [Installing](install.md#uninstalling) says how to remove
  git-dupe itself.
