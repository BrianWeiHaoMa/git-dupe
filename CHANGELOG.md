# Changelog

Every change a user of git-dupe would notice, newest first, in the form of
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/). Versions follow
[semantic versioning](https://semver.org/spec/v2.0.0.html) with
[`PRODUCT_SPECIFICATION.md`](PRODUCT_SPECIFICATION.md) as the contract;
[`RELEASING.md`](RELEASING.md) says which change raises which number.

## [Unreleased]

## [0.8.0] - 2026-12-29

### Fixed

- The published Unix pasted install command in `README.md`, `docs/install.md`, and
  `install.sh` now downloads `install.sh` inside a subshell before running it
  (`(script=$(curl -fsSL https://raw.githubusercontent.com/BrianWeiHaoMa/git-dupe/main/install.sh) && test -n "$script" && sh -c "$script")`),
  so a failed, interrupted, or empty download exits non-zero without running anything or
  leaving `script` set in the caller's shell (while a truncated script cut before its
  final `main` call still installs nothing), keeping `install.ps1` and archive SHA-256
  verification unchanged; `CONTRIBUTING.md` now scopes Windows `cmd`
  `GIT_DUPE_CHECK_RELEASES` focused runs to a child `cmd /c` shell, and `RELEASING.md`
  step 5 now instructs unsetting any inherited `GIT_DUPE_CHECK_RELEASES` cleanly per
  shell and verifying the `scenarios: under Git …` startup line lists every release.
- Help texts (`general`, `hide`, `unhide`), `git dupe hide`'s absent-path hint,
  `git-dupe(1)` (`EXAMPLES`, `HIDDEN AND PRIVATE`, `WORKTREES`), and human documentation
  (`docs/how-it-works.md`, `docs/questions.md`, `docs/use-cases.md`) now clarify hiding
  timing (hand-edits to `.gitdupe` update `.git/info/exclude` only after a settling
  command such as `git dupe status`, not `git dupe help`, and pre-hidden absent paths or
  directories moved into them may encounter exposure conditions such as `.gitignore` `!`
  rules only once content exists, where `git dupe status` from the root diagnoses exposure
  without stopping public `git add -A` until the rule or path changes), explain
  `git dupe status --porcelain` collapsed ignored directories (`!! <dir>/`) and
  staged-deletion entries alongside `git dupe status --porcelain -uall` (expanding
  ordinary ignored directories while an ignored nested repository may still appear as one
  entry) and explicit hidden-path selection for automation, disclose that `git dupe unhide`
  (and already-listed `git dupe hide`) still runs private `git add` on an existing regular
  `.gitdupe` file on disk in full (including unstaged edits or conflict resolution,
  preserving retry staging, unless assumed unchanged), harmonize `HIDDEN AND PRIVATE` and
  `docs/questions.md` rename prose with partial-tree, listed-descendant, and
  metacharacter `.gitdupe`-edit `git dupe mv` hints, and note unsetting
  `GIT_ICASE_PATHSPECS`, `GIT_GLOB_PATHSPECS`, and `GIT_NOGLOB_PATHSPECS` on the
  linked-worktree teardown `--literal-pathspecs` `add` forms (including step 2).
- The steps before `git worktree remove` in `git-dupe(1)` (`WORKTREES`) and
  `docs/questions.md` now say that a nested repository at or below a hidden path is
  committed as only a link, so that `git dupe status` can be clean while the removal deletes
  commits, branches, or stash entries that exist in that repository alone, and name
  `git dupe ls-files --stage` to find each one; and they say to leave `HEAD` out of
  `git dupe log HEAD --branches --tags --not --remotes` while the current private branch
  has no commit.
- Post-`locate` public Git runs now replace caller-relative `GIT_DIR` and `GIT_WORK_TREE`
  values with the absolute public Git directory and workspace root discovered at startup
  (keeping pre-`locate` resolution, absolute/empty values, relative `GIT_INDEX_FILE` on
  user-index runs, and `clean`'s working directory intact), so commands such as `git -C
  notes --work-tree=.. dupe mv ../notes ../journal` that move the occupied working
  directory still settle against the real workspace and emit immediate exposure warnings.
- `git dupe mv` now also prints its update hint when moving a parent directory above one
  or more listed `.gitdupe` paths (offering `git dupe hide` and `git dupe unhide` for the
  relocated listed descendants, querying only those descendants and destinations so
  unrelated publicly tracked siblings cause no false move-back, and moving back each
  affected source operand on a public collision) or moving a subdirectory out of a listed
  ancestor to an unlisted destination (advising to check what stands at the new place
  first before `git dupe hide`, leaving the listed ancestor in `.gitdupe`), and now honors
  `--end-of-options` so listed sources beginning with `-` receive hints.
- `git dupe clone` now warns once per outermost nested Git checkout directory (untracked
  nested repository or submodule) whenever any written, obstructed, or present privately
  tracked path lies inside it (keeping G2's write set unchanged and staying silent on
  ordinary directories, symbolic links, and absent private-sparse exclusions), offering
  read-only `git dupe show HEAD:<path>` (or `git dupe ls-files` and `show` on
  obstructions) instead of `git dupe restore` or `commit` strictly below it; and when an
  unreadable `.gitdupe` stands on disk after `clone` (such as UTF-16, a directory, or a
  broken link), `clone` withholds commit advice for it, warns that public Git can stage
  returned files until `.gitdupe` is readable UTF-8, leads with saving it as UTF-8 followed
  by `git dupe status` (or, when `HEAD` tracks `.gitdupe`, inspecting `git dupe show
  HEAD:.gitdupe` and, if it is a readable UTF-8 file, replacing it via `git dupe restore
  -- .gitdupe` after moving any directory or link aside).
- `git dupe clean -X` (without `-x`) now refuses, exit 128, deleting nothing, when a
  `.gitignore` tracked in the index `clean` reads lacks a readable regular file on disk
  (absent, a symbolic link, a directory, or unreadable) at the root or above a protected
  ancestor at, above, or below a tracked path or holding `*`, `?`, `[`, or `\` — or in a
  tracked directory matching an ancestor directory in ASCII case whose on-disk parent
  directory entries differ from its spelling byte for byte (or cannot be read) — naming
  that ancestor and `.gitignore`; routes askable ancestors holding `*`, `?`, `[`, or `\`
  to `--no-index`; and treats index entries at or below a hidden directory or untracked
  nested repository by ASCII case and not by bytes as `case-reached`, keeping
  multi-spelling hidden directories un-ignored under `-X` without `-d` or pathspecs.
- `git dupe clean -x` (without `-X`, `-e`, or a non-literal pathspec) now spares a directory
  standing on disk at a publicly tracked file's path whole whenever no pathspec or starting
  directory reaches strictly below it, matching plain `git clean -x` instead of deleting
  untracked siblings inside that directory.
- `git dupe clean` now silences Git's `advice.sparseIndexExpanded` advice on the public
  `clean` run as well, so it no longer prints `git sparse-checkout reapply` (which deletes
  hidden files outside a sparse checkout) under `--sparse-index`.
- `git dupe detach` now reads private stash hashes with `--encoding=UTF-8` and validates
  each hash line, so `i18n.logOutputEncoding` (such as `UTF-16LE`) cannot truncate hashes
  and let `detach` delete an unpushed stash, while user-facing `git dupe log` and `git
  dupe stash list` keep the configured encoding.
- `git dupe detach` without `--force` now refuses, exit 128, changing nothing, while a
  stopped private rebase or a paused private merge or squash holds an unapplied autostash
  (under both `files` and `reftable` reference storage), naming the commands that finish,
  abort (while a merge or rebase stands), or quit it, and refusing as unreadable when the
  autostash state cannot be read.
- Passthrough hints now cover a paused merge with a pending autostash (`--no-commit` or
  `--squash`, leading with `git dupe merge --quit` to save it in `git dupe stash list`
  preserving any distinct staged version — noting cleared `MERGE_HEAD` while a merge
  stands — before qualifying `git dupe commit` and `git dupe merge --abort` to when none
  needs keeping), a completing `git dupe commit` whose reapplied autostash conflicts, and a
  `git dupe checkout -m` or `git dupe switch -m` (including prefixes of `--merge`) that
  detaches `HEAD` with carried conflicts (preferring conflict recovery and `git dupe
  switch -c <new-branch-name>` once resolved over an immediate `git dupe switch -`);
  autostash and carried-change conflict hints now caution to recover or confirm unneeded
  any distinct staged version in `stash@{0}^2` before `git dupe stash drop` and recommend
  `git dupe stash pop --index` (with `git dupe stash pop --no-index` on a clean index or
  after clearing any partial application when restoring the staged state conflicts and no
  distinct staged version needs keeping, or `git dupe stash apply --no-index` to keep the
  entry) instead of plain `git dupe stash pop`.
- `git dupe add` (and `stage`) now confirms `--no-index`-ignored skipped-path exclusions
  and untracked form paths against one batched index-aware private `check-ignore` (with
  `advice.sparseIndexExpanded=false`) before dropping them, and drops skipped-path
  exclusions strictly below `160000` private submodule entries before the `-f` split, so a
  private sparse checkout omitting a negating `.gitignore` never stages a skipped publicly
  tracked file into the private index.
- Explicit empty path operands (`""`) to `git dupe add` (or `stage`), `status`, `hide`,
  and `unhide` are now rejected as usage errors, exit 129, before any change or settle,
  instead of expanding to the current directory or workspace root; `-h`/`--help` before
  `--`, option values, `clean`'s operands, operand-free forms, and explicit `.`/`./` keep
  their existing behavior.
- Failed `git dupe push` retry hints now name a concrete remote only when push options
  before `--` are read plainly (falling back to the `<remote>` placeholder for bundled
  options such as `-vv` or `-nv`, abbreviations such as `--rep=`, `--dry-r`, or
  `--no-dry-r`, or unknown options), suppress branch-publishing hints whenever `-d` or
  `--delete` is present, require bare pushes' effective push remote to match
  `branch.<name>.remote` before offering the upstream-mismatch hint (honoring
  `remote.pushDefault` and `branch.<name>.pushRemote`), preserve `--dry-run` on plain
  preview first pushes (last-wins over `-n`, `--dry-run`, and `--no-dry-run`), include
  branch-switch guidance on bare rejected-push hints, and keep the linked-worktree
  hand-back hint with `<branch>` when `remote.<name>.push` holds branch-updating wildcard
  refspecs such as `refs/heads/*:refs/heads/*` (while withholding it for tag-only ones).
- POSIX-shell pathspec commands offered by `clone`, settle's tracked-by-both warning,
  `add`'s publicly-tracked refusal, and the publicly-tracked `.gitdupe` refusal now
  neutralize `GIT_ICASE_PATHSPECS` for that command when it is active in the caller's
  environment (`GIT_ICASE_PATHSPECS=0 git ...`), so executing an offered command touches
  only the exact named spelling while user-typed passthrough commands continue honoring
  `GIT_ICASE_PATHSPECS`.
- `git dupe hide` (and `add` when hiding a new directory or refusing a publicly tracked
  path) inside a `-C` directory whose path holds `*`, `?`, or `[` now offers runnable
  `git -C <dir> dupe ...` commands from the root (using `./.` for `add` on the directory
  itself, or `.gitdupe` edit prose when `-C` would cross a symlink or enter a nested or
  bare repository) instead of unrunnable root-relative paths that exit 129.
- Recovery instructions after plain `git clean -x` / `-fx` (`README.md`, `docs/questions.md`,
  `docs/how-it-works.md`, and `git-dupe(1)`) now lead with inspecting
  `git dupe status --short` (or `-s`), checking public overlaps (`git ls-files` and
  `git status --short -uall --ignored`, plus on-disk checks of targets and parent
  directories), and restoring only confirmed missing paths by name with shell-quoted
  actual filenames and `GIT_ICASE_PATHSPECS`/`GIT_GLOB_PATHSPECS`/`GIT_NOGLOB_PATHSPECS`
  unset (`git dupe restore -- <paths>` from the root, using `--literal-pathspecs` when a
  name holds `*`, `?`, `[`, `\` on Linux/macOS, or starts with `:`, or
  `git --no-literal-pathspecs dupe restore -- ':(top,literal)<path>'` from any directory
  instead of unguarded `:/<path>` where leading `!` or `^` is exclude magic), reserving
  `git dupe restore :/` for intentionally resetting privately tracked paths (within any
  sparse-checkout set) as last staged and naming both `git dupe show HEAD:<path>`
  (committed) and `git dupe show :<path>` (staged) for overlaps; `git dupe help` qualifies
  its one-screen recovery line to restore missing files first while keeping
  `git dupe restore :/` as full reset to staged.
- `git dupe detach`'s unpushed-commit refusal and `git dupe help detach` now recommend
  `git dupe stash pop --index` (stopping on conflict where Git keeps the entry) and
  committing staged changes before working-tree edits, and `detach`'s pending merge and
  rebase autostash refusals now lead with `--quit` to preserve any distinct staged version
  in `git dupe stash list` (noting leftover working-tree/conflict state and detached
  `HEAD`) beside finish/abort when none needs keeping.
- The linked-worktree teardown checklist (`git-dupe(1)` `WORKTREES` and `docs/questions.md`)
  now handles paused private merges and rebases first (`--quit` to preserve a pending
  autostash's distinct staged version while resolving or carefully clearing leftover `UU`
  conflicts and keeping wanted replayed commits before switching off detached `HEAD`, or
  finishing/aborting—including `--allow-empty` / `--skip` and autostash-reapply
  conflicts—when none needs keeping), commits staged `MM` index versions before working
  edits, repeats `git dupe status --short -uall` after adopting a foreign-hidden directory
  to catch `!!` ignored children (`git dupe add -f -- <path>`, or `--literal-pathspecs
  dupe git add -f` for metacharacter filenames), records stash `-u`/`-a` paths before
  popping (`git dupe stash show --only-untracked --name-only 'stash@{0}'`), inspects all
  retained stash snapshots (`^2`, `stash@{0}`, and `^3` when present) before dropping or
  retrying with `git dupe stash pop --no-index` (only when `git dupe diff --name-only
  --exit-code` with trailing `--` prints nothing and exits 0 after clearing any partial
  application), stages and commits restored `??`/`!!` files alongside `git dupe commit -a`,
  checks public `git status --short -uall` for repositories with
  `status.showUntrackedFiles=no`, and clarifies that ordinary branch pushes omit stashes
  without implying an explicit refspec cannot back one up.

## [0.7.0] - 2026-12-25

### Fixed

- A command whose own work is done no longer exits 128 because the hidden paths do not
  fit on one Git command line, as after `git dupe unhide <dir>` where the directory holds
  thousands of privately tracked files (a few hundred on Windows): `unhide`, `hide`,
  `commit`, `log`, `diff`, `push`, `mv`, `restore`, `rm`, `add <file>`, `init`,
  `git dupe git …` and the rest end with their own status and warnings, `clone` writes
  its files, and `detach` completes. `status` gives Git a list of its own, and still
  refuses one that does not fit.
- The refusal of a list that does not fit on one Git command line now names the way out
  where hiding a directory is one: a `hint:` with the `git dupe hide -- <dir>` command that
  makes the directory one hidden path in place of the many in it, and hides everything else
  there too. `status`, `add -p`, `add -e`, and `clean` print it. Where no directory is a
  way out, `status` names `git dupe git status` instead, which needs no such list and shows
  the changes to the files the private repository tracks and, by default, no untracked
  file.
- The warnings that a path is no longer hidden, and that another worktree alone hides a
  path standing here, no longer offer a `git dupe hide` that refuses, exit 128: the one
  for a path below a nested repository, a directory that holds a `.git` entry.
- `git dupe add .`, `git dupe add -A`, and `git dupe add <dir>` stage what they should
  when their paths do not fit on one Git command line, where they used to refuse, exit
  128: Git then reads the list from standard input. `git dupe add -p` and
  `git dupe add -e`, which use the terminal or the editor, still refuse such a list.
- `git dupe add -p` now refuses, exit 128, a list that Git could start with but not pass on,
  naming the way out as above. Git itself used to end there, exit 1, over a list a little
  shorter than one refused, with `cannot exec 'diff-files': Argument list too long`, or on
  Windows `cannot spawn git: Filename too long`, at some 620 to 730 hidden paths of 30
  bytes. Nothing was staged then either.
- `git dupe clean` no longer refuses, exit 128, after such an `unhide`: where one exclude
  pattern for each hidden path does not fit on one command line, it spares a directory
  that holds nothing but hidden paths by one pattern, and deletes and prints what it would
  with one for each. It still refuses with `-X`, with a pathspec, and where the shorter
  list does not fit either, as when the directory that holds thousands of hidden paths
  also holds a file that is not hidden, a `.gitignore`, or a nested repository.
- `git dupe detach` now asks what the project's Git tracks before it deletes the exclude
  rules, so that a `detach` stopped there leaves the rules and the private repository as
  they were, where it used to leave private files visible to `git add -A`.
- In a project with a sparse index (`git sparse-checkout set --sparse-index`), what
  git-dupe asks of the project's index no longer prints Git's advice, from Git 2.46.0 on,
  to clean the sparse checkout, which nearly every `git dupe` command printed once or
  twice. Followed, that advice can delete private files outside the sparse checkout.

## [0.6.1] - 2026-12-12

### Added

- Every release archive now holds `LICENSE` and `THIRD-PARTY-NOTICES` (`LICENSE.txt` and
  `THIRD-PARTY-NOTICES.txt` in the Windows zip): git-dupe's license, and the copyright and
  permission notices of the Rust standard library, the crates it builds from, and, in the
  Linux builds, the musl C library.

## [0.6.0] - 2026-11-28

### Added

- Releases now ship a static ARM64 Linux archive,
  `git-dupe-<version>-linux-aarch64.tar` (built for `aarch64-unknown-linux-musl` on
  `ubuntu-24.04-arm`), and `install.sh` selects it on `Linux aarch64` and `Linux arm64`.

### Changed

- `install.sh` and `install.ps1` now warn on stderr (keeping exit status 0 and changing
  no user setting) when another `git-dupe` on `PATH` shadows the installed executable,
  naming both paths.
- `install.sh` run under Windows Git Bash, MSYS, or Cygwin (`MINGW*`, `MSYS*`,
  `CYGWIN*`) now exits 1 before contacting the release server, naming the PowerShell
  `install.ps1` one-liner and `docs/install.md#on-windows` instead of saying no release
  is built for the machine.
- The worktree hand-back hint after a `git dupe push` that exits 1 into another
  worktree's private repository now covers pushes with refspecs (`origin main`, `origin
  HEAD`, `-u origin HEAD`, `origin HEAD:main`, `origin topic:main`) and multi-ref or
  matching pushes (`--all`, `--branches`, `--mirror`, `:`, `push.default=matching`, or
  `remote.<name>.push`), carrying the single refspec's source or `<branch>` instead of
  hardcoding `HEAD`, while withholding hand-back on deletions and wildcards.
  `git dupe clone` of an empty worktree private repository now guides pushing to a new
  branch and merging in that worktree (noting `--allow-unrelated-histories` if both
  worktrees committed) instead of `git dupe push -u origin HEAD`.
- After a `git dupe push <remote>/<refspec>` given alone without `-d`/`--delete` that
  exits 128 where `<remote>` is a configured private remote, `<remote>/<refspec>` is
  neither a configured remote or remote group nor an existing local path, and push
  options are read plainly, git-dupe appends a hint naming
  `git dupe push <remote> <refspec>` (preserving `--dry-run` when typed).
- Private `commit`, `cherry-pick`, `revert`, `merge`, and `pull` commands exiting 128
  while unmerged entries stand in the private index (and no stopped rebase or
  in-progress merge, cherry-pick, or revert hint decides first) now end with a hint
  naming `git dupe add <path>` and `git dupe rm <path>` (plus the
  `git --literal-pathspecs` forms for names starting with `-` or `:` or holding pathspec
  metacharacters). A failed `git dupe pull` while a private rebase is stopped now prints
  the stopped-rebase hint ahead of divergence, fast-forward-only, and unmerged-index
  hints.
- After `git dupe mv` of a `.gitdupe`-listed directory, git-dupe now checks both the old
  and the new paths for publicly tracked files: when public Git tracks a path under the
  old directory, the hint explains that hiding the new path could hide a publicly tracked
  file and offers moving the directory back instead of `git dupe hide -- <new>`.
- `git dupe hide` and `git dupe add` now refuse (exit 128, changing nothing, still running
  settle) any literal operand strictly below a directory holding a `.git` entry (without
  traversing symbolic links), naming that outermost directory and distinguishing a public
  submodule checkout (which git-dupe does not attach inside) and a publicly tracked path
  from an untracked nested repository; hiding an untracked nested repository directory
  itself continues to work.
- `git dupe add` under the tracked-only options (`-u`/`--update`, `-p`/`--patch`,
  `-e`/`--edit`, `--refresh`, `--renormalize`) no longer hides an unhidden directory
  operand first, while keeping exclusions for publicly tracked files; `--chmod` still hides
  unhidden directory operands first because Git's `add --chmod` stages untracked files.
- Pattern and pathspec-magic usage errors in `git dupe status` and `git dupe add` now name
  literal paths or a directory first and state that `git dupe git` runs unguarded (and for
  `add`, can stage matching project files).
- `git dupe detach` without `--force`, when refusing over commits on no remote-tracking
  branch, now names stash entries (`git dupe stash pop`/`drop`), tags
  (`git dupe push <remote> <tag>~0:refs/heads/<name>` and `refs/tags/<tag>`), and detached
  `HEAD` (`git dupe push <remote> HEAD:refs/heads/<name>`) alongside branches when a
  private remote is configured (otherwise naming `git dupe stash drop` alongside adding a
  remote).
- Updated literal recipes across `git dupe help`, `git-dupe(1)`, `README.md`,
  `docs/questions.md`, `docs/use-cases.md`, and `docs/how-it-works.md`: recovery from
  plain `git clean -x` or an overwriting checkout now teaches `git dupe restore :/` (so it
  works from any subdirectory as well as the root) and notes recovering private files
  removed by plain `git stash -a` from the public stash; linked-worktree hand-back uses
  full `HEAD:refs/heads/<name>` with a fresh unused name per worktree; worktree teardown
  repeats `git dupe stash pop --index` until `git dupe stash list` is empty (handling
  pop failures and staged-only stashes) and keeps `"under the hidden paths"` in step 1;
  hidden-directory rename notes checking `git ls-files -- <old>` first, using plain `mv`
  when nothing in the directory is privately tracked, and running `git dupe unhide` only
  after the move succeeds; both-tracked path release notes restoring the project's file
  with `git restore -- <path>` after `git dupe pull` on another machine; `docs/use-cases.md`
  adds `git dupe config remote.pushDefault personal` and `git dupe config pull.rebase`
  for team agent kits and the rerunnable
  `git dupe remote get-url origin >/dev/null 2>&1 || git dupe remote add origin <url>`
  idiom; and `git dupe help clone` restores the `"that differs"` qualification for
  kept-path warnings, scopes `git dupe commit -- <path>` and `git dupe restore <path>` to
  a differing file at a private file's path, and clarifies `"at or below it"` for where
  `clone`'s warning withholds `restore` and offers `show HEAD:<file>`.

### Fixed

- `git dupe clean -X` now consults indexed `git check-ignore` (reading the same public
  index `git clean` reads, including a relative or absolute `GIT_INDEX_FILE`) for
  ancestors with no publicly tracked entry at, below, or above them while keeping
  `check-ignore --no-index` for ancestors that have one (such as an ignored directory
  holding a force-added public file or a submodule), so hidden paths under a directory
  ignored (or re-included with `!`) by a sparse-excluded `.gitignore` in cone or non-cone
  public sparse checkouts are spared without deleting unignored files or weakening
  `settle`'s `--no-index` exposure check (a sparse-excluded `.gitignore` ignoring a
  directory that also holds a publicly tracked file remains uncovered because those
  ancestors keep `--no-index`).

## [0.5.0] - 2026-11-22

### Changed

- A dashed word `git dupe clean` does not read, such as an abbreviation of one of its
  options, gets a usage error that also points at `git dupe help clean` for the spellings
  it reads and says what `git dupe git clean`, which it names, deletes: the project's
  files and private files never staged, which the private repository does not track, as
  Git's clean options and ignore rules say. `git dupe help git` and `git dupe help clean`
  say the same. `status` and `add` keep their line.
- The refusal of a `push`, `pull`, `fetch`, or `remote` whose word, or whose default
  remote, names the project's repository or a remote of it says what Git would do there
  if it took it as the destination: `push` would send private history there, `fetch` and
  `pull` would bring the project's history into the private repository, `remote` would
  configure it as a private remote. In an attached worktree it names `git dupe remote -v`
  to find the private remote, which both repositories often call `origin`, before
  `git dupe git`; where no private repository is attached, it says that `git dupe git`
  runs in an attached worktree. `clone`'s refusal says that `clone` takes the URL of the
  private repository, never the project's.
- In a worktree no private repository is attached to, a command is refused naming both
  ways to attach: `git dupe clone <url>` to bring private files kept elsewhere, with
  `git dupe help clone` for the URL a linked worktree gives, and `git dupe init` to start
  empty, where it named `git dupe init` alone.
- After a `git dupe push` given no refspec that fails where the one URL it sends to names
  another worktree's private repository, as in a linked worktree attached from the main
  one's, the hint names `git dupe push <remote> HEAD:refs/heads/<name>` and then
  `git dupe merge <name>` in that worktree, in place of `git dupe pull`, which could not
  help there. `git dupe help clone` shows that route beside the URL.
- The manual page, the README, and the documents give the order that saves a linked
  worktree's private work before `git worktree remove`: the files in no commit, the
  ignored ones included, a file another worktree alone hides, the stash entries, and the
  commits no remote-tracking branch holds, which a push alone does not cover. The general
  help gives it in brief: commit each file `git dupe status -s -uall` lists or a warning
  names, with `git dupe add -f` for an ignored one, then each stash entry, then push.
- The README's quick start can be pasted into an interactive zsh, macOS's default shell:
  its command lines carry no comment, and a second machine's `git dupe clone` has a block
  of its own. It says before its commands that the private repository is created empty,
  with no README, license, or ignore file, and how `-b` names the project's branch.
- `git dupe clone` writes no private file at a path the project tracks: one missing from
  disk stays missing and is named in a warning, and the warning for a kept file the
  project tracks names `git dupe show HEAD:<path>` to read the private version, where it
  offered `git dupe restore`, which wrote it over the project's file. A kept file the
  project does not track is offered `git dupe commit -- <path>`, which commits that file
  alone, in place of `git dupe commit -a`, and no restore is offered through a file,
  directory, or link at or below which the project tracks a path.
- The warning for a path both repositories track names the path in the command that
  releases it from each, says which repository each releases it from, and that a public
  `git add` stages whatever stands there.
- When the fetch of a `git dupe clone` fails, a hint after Git's message says that the
  worktree is attached with nothing checked out and no private file written, and names
  `git dupe detach`, or `git dupe detach --force` where it refuses, and then
  `git dupe clone <url>` to start over. The manual page's examples give a setup script
  that acts on `clone`'s exit status and asks for a private commit.
- A `git dupe merge`, or a `git dupe pull` that merges, that stops on a conflict ends
  with a hint naming `git dupe add <path>`, `git dupe merge --continue`, and
  `git dupe merge --abort`, and saying that plain `git add` acts on the project's
  repository; so does a merge or pull Git refuses while that merge stands, where a pull
  named `git dupe config pull.rebase` or the fast-forward-only commands.
- `git dupe checkout -m` given paths, which re-creates their conflicts and switches no
  branch, no longer gets the hint for changes carried across a switch, whose
  `git dupe stash drop` would drop a stash entry it did not make.
- After a `git dupe mv` of a directory `.gitdupe` lists, a hint names
  `git dupe hide -- <new>` and then `git dupe unhide -- <old>`, which list the new name in
  its place: until then, what the private repository does not track there is visible to
  the project's Git. The manual page and the questions give the order that exposes
  nothing, hide the new name, move, unhide the old, and say that a public `git mv` of a
  directory holding private files needs the same care.
- `git dupe init` and `git dupe clone` leave the line `/.gitdupe -text merge=union` in
  the private repository's own `info/attributes`, after any lines a template put there.
  Git then converts no line ending in `.gitdupe` and warns of none under
  `core.autocrlf=true`, the setting Git for Windows's installer ships, so `add` and `hide`
  no longer fail under `core.safecrlf=true` and a `clone` leaves the list as committed;
  and two private branches that each hid a path merge, or rebase, without a conflict in
  `.gitdupe`, Git's own `union` driver keeping each side's lines. A workspace attached by
  an earlier release gets the line when `git dupe init` is run there again, which names it
  in its hint.
- `git dupe init` and `git dupe clone`, run with a Git on `PATH` older than 2.43.0 and
  not older than 2.31.0, first print a warning naming that Git and the supported range,
  Git 2.43.0 or newer, below 3.0.0, where until now the first sign was a Git message about
  an option the user never typed.
- The Linux archive's executable is linked statically, built for
  `x86_64-unknown-linux-musl`, and needs no C library on the machine: it starts on
  distributions older than the build machine, as Debian 12, Ubuntu 22.04, and RHEL 9, and
  in the container images built on them, where the one built on Ubuntu 24.04 needed the
  GNU C library 2.39 or newer. The archive keeps its name.
- The manual page's daily example says that `git dupe add -A` leaves out a new file the
  project ignores, which `git dupe status` lists as ignored and `git dupe add -f <path>`
  stages. The documents say that `npm pack` and a Docker build can take private files
  while `git status` is clean; how to search private files, how to take out a repository of
  its own that `git dupe add` staged as a link under a hidden directory, and what Git LFS
  does with a private file; that deleting the executable leaves every file hidden, and
  that `git dupe detach` is run in each attached worktree; that on Windows a path is
  added with `git dupe hide`, not PowerShell 5.1's `Add-Content`; and when hiding a
  directory of files tracked one by one makes `git dupe status` faster.

## [0.4.1] - 2026-11-03

### Fixed

- `git dupe detach` counts a private remote configured with `pushurl` and no `url` as
  configured, so that commits pushed there no longer refuse it as if no remote were set.
- `git dupe clean -X` without `-d` no longer deletes untracked files under a hidden
  directory spelled in another case than `.gitdupe` spells it, on macOS and on Windows,
  while the project tracks a file there, nor through a Windows junction standing at a
  hidden path into which the project tracks a file. While the project tracks such a path,
  the ignored files beside a hidden directory, in a directory no rule names, are deleted
  where plain `git clean -X` keeps them with it.
- While `.gitdupe` cannot be read, as a file Windows PowerShell 5.1's `>` wrote cannot,
  every command leaves the exclude rules as they stood, so that what they hid stays
  hidden, and `git dupe clean` is refused, naming the file, where it used to delete what
  the file listed.
- `git dupe init` and `git dupe clone` under a template whose `config` includes another
  file leave that file's `user.name`, `user.email`, `status.showUntrackedFiles`, and
  `advice.statusHints` in force, where the keys written after the include outranked them.
- The `clone` help and the page say `git dupe restore <path>`, which replaces a kept file,
  where they said `git dupe restore`, which restores nothing.
- `git dupe add notes/` stages the private changes under `notes` and exits 0 when a public
  file there matches an ignore rule, where it exited 1 and staged nothing over it.
- `git dupe add notes/ --chmod`, its value missing, is Git's usage error and hides nothing.
- After a `git dupe add` that names nothing, a hint names `git dupe add .`, where Git's
  advice names plain `git add .`, which stages the whole project. Where nothing but a
  privately tracked `.gitdupe` is hidden, the hint also names `git dupe add .gitdupe`.
- The refusal while the project tracks `.gitdupe` says to run `git rm --cached .gitdupe`
  from the root.
- After a private `pull --rebase` stopped at a conflict, `git dupe` names the private
  `rebase --continue`, `--skip`, and `--abort`, where Git's advice names plain commands
  that act on a rebase paused in the project's repository.
- After `git dupe switch -m` or `checkout -m` that leaves conflicts, a hint names the
  private `add`, `stash drop`, `reset --hard`, and `stash pop`, where Git from 2.55.0 keeps
  the local change as a stash entry and names plain commands.
- The hint after an amend that would leave the commit empty names `--allow-empty` added to
  the command as typed, so that `--only <path>` stands, it follows `--am`, `--ame`, and
  `--amen`, which Git reads as `--amend`, and it no longer follows `--dry-run`.
- The hint after a rejected `git dupe push <remote> <branch>` says the pull runs on the
  local branch pushed, switching to it first, where it used to bring the commits into
  whichever branch was checked out, and the hint after any rejected push says a pull of
  branches that have diverged brings the commits in only once told how to reconcile them.
- The hint after a `push` from a detached `HEAD` writes `HEAD:refs/heads/<branch>`, which a
  tag of the branch's name on the remote does not make ambiguous.
- The hint at a stopped rebase names `git dupe commit --allow-empty` for a commit the replay
  left empty.
- The refusal of a private remote group names `git dupe config --unset-all`, because
  `--unset` fails on a key with several values.
- The lines about a hidden path beyond a symbolic link say that public Git was not asked
  about it, and no longer what Git does there, which was false of a Windows junction.

## [0.4.0] - 2026-11-01

### Added

- A release now ships `git-dupe-<version>-windows-x86_64.zip`, holding `git-dupe.exe`,
  which needs no C runtime installed, and the install note `INSTALL-windows.txt`, beside
  the three tars, and `install.ps1` installs it with one line pasted into PowerShell,
  `irm https://raw.githubusercontent.com/BrianWeiHaoMa/git-dupe/main/install.ps1 | iex`:
  it checks the zip against its published SHA-256 digest, puts the executable in
  `~\.local\bin`, prints the line that puts that directory on `PATH`, and changes no
  setting of yours. `docs/install.md` and the limits in `docs/how-it-works.md` say what
  Windows users do and what Windows differs in.

### Changed

- The scenarios now run on Windows too, under Git for Windows's `MinGit` builds of the
  listed releases, each part Windows cannot hold reporting itself unavailable and naming
  why, so that git-dupe's behavior there is pinned by the same checks as on Linux and
  macOS, on every push on a `windows-2025` runner, which also makes the Windows archive.
- The repository's `.gitattributes` keeps every checkout's bytes as committed, so that a
  build from a clone under `core.autocrlf=true`, which Git for Windows ships, embeds the
  help texts with LF line endings.
- Commands in different worktrees now wait for each other on one empty lock file,
  `.git/git-dupe.lock`, where they waited on the `.git` directory itself. The first
  command that needs it makes it, nothing removes it, `git dupe detach` leaves it, and
  Git never reads it.
- `.gitdupe` is now read with a UTF-8 byte order mark at the start of the file and one
  carriage return at the end of a line dropped, so that a file Git checks out with CRLF
  line endings under `core.autocrlf=true`, or an editor saves so, hides what it listed,
  and `hide` and `unhide` keep the rest of it byte for byte. A file that begins with a
  UTF-16 byte order mark, as Windows PowerShell 5.1's `>` writes one, lists nothing and
  is named in a `warning:`, and `hide`, `unhide`, and a hiding `add` refuse to write it
  until it is saved as UTF-8.
- A destination whose host is one letter, such as `c:proj`, is now also compared as a
  local path, and a `file:///C:/proj` destination as the path `C:/proj`, because Git for
  Windows opens them as paths: `push`, `pull`, `fetch`, `remote`, and `clone` refuse one
  that names the project, naming `git dupe git`.
- `git dupe init` run again after a killed `init` now copies the template files the kill
  left missing, where a repository that had a `HEAD` was completed without them. A file
  the kill left partly copied stays as it is.
- `git dupe clone` now fetches with the refspec `git remote add` records, so that a
  `remotes.origin` group in the developer's configuration ends it with Git's own
  refusal, status 128, the workspace attached, where it fetched into no tracking ref and
  reported a remote with no branch.

### Fixed

- `git dupe pull --rebase=interactive` that stops with nothing unmerged, at an `edit` for
  one, where Git's own advice names plain `git commit --amend`, now ends with the same
  `hint:` as `git dupe rebase` stopped there, naming the `git dupe` commands.

## [0.3.3] - 2026-10-30

### Added

- An install script: `curl -fsSL https://raw.githubusercontent.com/BrianWeiHaoMa/git-dupe/main/install.sh | sh`
  installs the latest release on x86-64 Linux and on macOS, putting the executable in
  `~/.local/bin` and the manual page in `~/.local/share/man/man1` as the archive's
  `INSTALL` note does, once the archive matches its published SHA-256 digest; it
  installs nothing when a step before the copies fails, and says what to add to `PATH`
  when `~/.local/bin` is not on it. `docs/install.md` describes it beside the archives,
  installing from source, the Git git-dupe needs, and uninstalling, which the README's
  Install section now points to.

### Changed

- The README is now a short page for a reader who knows what git-dupe is: what it is,
  the demo, the install line, the quick start, the few things to know, and where to read
  more. What it said beyond that is in `docs/how-it-works.md` (what git-dupe runs and
  writes, its limits, the specification it is built to), `docs/use-cases.md` (what it is
  for, and how it compares with other tools), and `docs/questions.md`. The demo image
  names beside each command the repository it acts on, the public or the private one.

## [0.3.2] - 2026-10-18

### Added

- After a private `merge`, `rebase`, or `pull` whose autostash, asked for by
  `--autostash` or an `autoStash` setting such as `merge.autoStash`, came back with
  conflicts, which Git ends with status 0 and keeps as a stash entry, `git dupe` now
  ends with a `hint:` naming `git dupe add <path>` and `git dupe stash drop` to keep the
  changes, or `git dupe reset --hard` and later `git dupe stash pop` to set them aside,
  because Git's own advice there names plain `git stash drop` and `git stash pop`, and in
  recent releases `git reset --hard`, which act on the project's repository. Git's
  output and exit status are unchanged, and the manual page says so under PLAIN GIT.
- After a private `commit --amend` without `--allow-empty` that exits 1, as one that
  would leave the commit empty does, `git dupe` now ends with a `hint:` naming
  `git dupe commit --amend --allow-empty` and `git dupe reset HEAD^`, and after a
  private `commit` that exits 1 while a `cherry-pick` is stopped, as one does once the
  pick has become empty, with the hint of the stopped `cherry-pick`, naming
  `git dupe commit --allow-empty` and `git dupe cherry-pick --skip`, or, where a rebase
  stands stopped there too, as at a pick that became empty, with the hint of the stopped
  rebase, naming `git dupe rebase --skip`, because Git's own advice after the amend
  names plain `git reset HEAD^`, and after a commit during an empty pick plain
  `git commit --allow-empty` and `git cherry-pick --skip` or `git rebase --skip`, which
  act on the project's repository. Git's output and exit status are unchanged.
- After a private `push` given no refspec that Git refuses on a branch whose upstream
  has another name than the branch, under `push.default` unset or `simple`, `git dupe`
  now ends with a `hint:` naming `git dupe push <remote> HEAD:<upstream>` and
  `git dupe push <remote> HEAD`, and after one that Git refuses on a detached `HEAD`,
  with a hint naming `git dupe push <remote> HEAD:<branch>`, because Git's own advice
  there names plain `git push`, which acts on the project's repository. Git's output and
  exit status are unchanged.
- After a private `pull` given no refspec that exits 1 on a detached `HEAD`, `git dupe`
  now ends with a `hint:` naming `git dupe pull <remote> <branch>`, and after one told
  to fast-forward only, by `--ff-only` or `pull.ff=only`, that Git refuses, as it does
  where the branches have diverged, with a hint naming
  `git dupe merge --no-ff FETCH_HEAD`, which merges what the pull fetched where it was
  given no `--append`, and `git dupe rebase FETCH_HEAD`, which rebases onto it where the
  pull also fetched one branch from one remote alone, because Git's own advice there
  names plain `git pull`, or `git merge --no-ff` and `git rebase`, which act on the
  project's repository. Git's output and exit status are unchanged.

### Fixed

- `git dupe clean` given a pathspec that is not a literal path, one holding `*`, `?`,
  `[`, or `\`, or beginning with `:` other than `:/` alone, such as `:(exclude)notes/x`,
  `:/!notes/x`, or `cache?`, is now refused, deleting nothing, while a hidden path lies in a directory
  that is not hidden and under which the project tracks nothing, where Git's clean could
  delete that directory whole, the never-committed private files in it included. The
  refusal names the pathspec, the directory, and the hidden path; literal pathspecs and
  `-e` patterns run as before, and the manual page explains the refusal under REFUSED
  COMMANDS.
- `git dupe detach` without `--force` now decides whether a private commit is on a
  remote-tracking branch over the history as stored, replace refs (`git replace`) and a
  grafts file (`info/grafts`) set aside, as a remote holds it: a commit that only a
  replace ref or a grafts line grafts under pushed history is refused as unpushed, where
  it was removed with the private repository, and pushed history that a replace ref or a
  grafts line cuts away from its descendants no longer refuses.
- `git dupe push`, `pull`, and `fetch` are now refused, sending and fetching nothing,
  while a member of a private remote group, a word of the value of any `remotes.<group>`
  key, names the project's repository or a remote of it, whatever the command's own
  words name, the refusal naming the key and `git dupe config --unset remotes.<group>`:
  `git dupe fetch <group>` and `pull <group>` with two or more members, and from Git
  2.55.0 `git dupe push <group>`, ran against each member unguarded.
- `git dupe pull` given `-j` or `--jobs` with no value attached, which Git hands to
  `fetch` ahead of the repository word, so that `fetch` takes that word as its number of
  jobs and fetches from the default remote, as for `git dupe pull --jobs --ff 4`, is now
  refused, fetching nothing, where that default remote names the project's repository
  or a remote of it; it ran unguarded where `pull` kept a word of its own between the
  two. So is a `git dupe pull` given a word beginning with `-` after `--`, as
  `git dupe pull -- -q`, which `pull` hands to `fetch` without the `--`, so that `fetch`
  reads it as an option of its own and takes the default remote where no later word
  names one: it is refused where that default remote names the project's repository or
  a remote of it, whatever the later words name; it ran unguarded.
- On a branch with no upstream, a `git dupe push <remote>` with no refspec that Git
  refuses, where `<remote>` is the branch's `branch.<name>.remote`, or, where that is
  unset, the only remote the private configuration defines, `<remote>` counted among
  them, and `origin` where it defines several, now ends with the `hint:` naming
  `git dupe push -u <remote> HEAD` that `git dupe push` already gets, and a failed
  `git dupe pull <remote>` with no refspec, where `<remote>` is the branch's
  `branch.<name>.remote`, with the hint naming `git dupe pull <remote> <branch>` and
  `git dupe branch --set-upstream-to`, because Git's own advice there names plain
  `git push --set-upstream` or `git pull`, which act on the project's repository. On a
  branch with no commit yet, the hint naming `git dupe push -u <remote> HEAD` now names
  `git dupe commit` first, because that push has nothing to push before it, and it now
  also follows on a branch with `branch.<name>.merge` set and no
  `branch.<name>.remote`, which Git's push counts as having no upstream. The hint after
  a `git dupe pull` on a branch with no upstream now follows there too, which Git's pull
  counts so as well, and only where Git exits 1: given a URL or a path as the branch's
  remote, Git has the remote's `HEAD` to merge and, where it cannot, exits 128, and the
  hint of a pull that cannot reconcile divergent branches follows instead. Git's output
  and exit status are unchanged.
- A private `rebase -i` that stops at an `edit` or a `break`, which Git ends with status
  0, now ends with the `hint:` a stopped rebase gets, and that hint now also names
  `git dupe commit --amend` and `git dupe rebase --edit-todo`, because Git's own advice
  at an `edit` stop, a reword whose editor failed, or a todo list Git cannot read names
  plain `git commit --amend` or `git rebase --edit-todo`, which act on the project's
  repository. The hint of a stopped `rebase` or `am` now also follows any run of that
  command that leaves its stop standing, whatever its exit, as
  `git dupe rebase --show-current-patch` or `git dupe am --show-current-patch` does with
  status 0. A private `am` run while a rebase is stopped, and a `rebase` run while an
  `am` is stopped, no longer end with the hint of the other, whose commands fail there,
  and a `cherry-pick` or `revert` run while a rebase is stopped no longer ends with the
  hint of a stopped `cherry-pick` or `revert`, whose commands leave a rebase stopped at
  a pick that became empty as it was. Git's output and exit status are unchanged.
- A `git dupe revert` given `-n`, alone or in a bundle of short options such as `-sn`,
  or `--no-commit`, that stops on a conflict no longer ends with the `hint:` naming
  `git dupe revert --continue`, which commits what `--no-commit` was given to leave
  uncommitted; Git's own advice there names only `git add` and `git rm`. The hint after
  a stopped `revert` now also names `git dupe commit --allow-empty`, as the one after a
  stopped `cherry-pick` does.
- The `hint:` after a rejected `git dupe push` given a repository now names that
  repository, as `git dupe pull <remote> <branch>` and `git dupe fetch <remote>`, where
  it named the plain `git dupe pull` and `git dupe fetch`, which take the branch's
  upstream. A word holding `=`, as `--recurse-submodules=check`, and a negated option,
  as `--no-rebase`, are no longer read as taking the next word as their value, so that
  `git dupe push --recurse-submodules=check origin main` and
  `git dupe pull --no-rebase origin main` are read as Git reads them, given the
  repository `origin`.
- The `hint:` after a `git dupe checkout` or `switch` that leaves a branch for a detached
  `HEAD` now says that `git dupe switch -` goes back to the branch left only where that
  branch has a commit: from a branch with none yet, it has nothing to go back to.
- The `hint:` naming `git dupe branch -D` after a `git dupe branch -d` that refuses now
  also follows an abbreviation of `--delete` that Git reads as it, as `--del` before Git
  2.56.0, whose `branch` also has `--delete-merged` and refuses the abbreviation as
  ambiguous, exit 129, hinting nothing, and `d` in a bundle of short options, as `-vd`,
  where Git's own advice names plain `git branch -D`, which acts on the project's
  repository.

## [0.3.1] - 2026-10-16

### Added

- After a private `rebase` or `am` that stopped, a `cherry-pick` or `revert` that
  stopped, a `checkout` or `switch` that left a branch for a detached `HEAD`, a
  `branch -d` that refused, a `push` from a branch with no upstream, a rejected `push`,
  a `pull` on a branch with no upstream, a `pull` that finds divergent branches with no
  way to reconcile them configured, and an `add` of a path the private repository
  ignores, `git dupe` now ends with a `hint:` naming the `git dupe` commands to go on
  with, such as `git dupe rebase --continue`, `git dupe push -u origin HEAD`, or
  `git dupe add -f <path>`, because Git's own advice there names plain `git` commands,
  which act on the project's repository. Git's output and exit status are unchanged,
  and the hint also follows such a command reached through an alias. The manual page
  says so under PLAIN GIT.

### Fixed

- `git dupe hide` of a path an ignore rule ignores, such as `.env.local` under the
  project's `.gitignore`, now also offers `git dupe add -f` for it, where its hint
  offered only the plain `git dupe add`, which Git refuses for an ignored path; for a
  path beyond a symbolic link, which Git's add does not follow, the hint names the link
  and offers no `git dupe add`.
- `git dupe status`, while nothing but `.gitdupe` is hidden, says so in its hint, where
  it said that nothing was private yet even after private files had been committed and
  then released.
- `git dupe clean`, refusing while a hidden path lies beyond a symbolic link, says that
  Git's clean does not follow the link and can delete it, the hidden path's only way to
  what stands at it, where it said that Git would delete the link and what it leads to.
- `git dupe detach` without `--force` now refuses while the commit `HEAD` names, such as
  one made on a detached `HEAD`, is on no remote-tracking branch, as it already refused
  for a commit on a branch, tag, or stash entry, where it removed the private repository
  and that commit with it.
- `git dupe init` in an attached workspace whose private repository has a sparse
  checkout (`git dupe sparse-checkout set`) now reads and records the work tree in
  `config.worktree`, where the sparse checkout moved it and where Git reads it first:
  after `git worktree move` it records the linked worktree's new place there, so that
  plain Git reads the private repository again, where it wrote the local file that
  `config.worktree` outranks; and on an attachment that was already complete it changes
  nothing, where it took the attachment for unfinished and set the identity,
  `status.showUntrackedFiles`, and `advice.statusHints` again over the developer's own
  values.
- `git dupe status` now shows the untracked and ignored files under a directory that
  stands, below a hidden path, where the project's Git tracks a file, as when a draft
  directory replaces a teammate's file, where it left out the directory and everything
  in it; the project's file itself is still not listed, and a directory holding a
  `.git` entry that stands at such a path, as a submodule's checkout does, is not
  listed as untracked unless the deletion of a private file at that same path is
  staged.
- `git dupe push`, `pull`, `fetch`, `remote`, and `clone` now refuse a URL of the
  project's remote whose credentials hold an encoded `/`, as
  `https://reader:p%2Fss@example.com/team/project.git` does, and every other spelling
  of the project's remote when its own configured URL is spelled so, where they read
  the host from the credentials, before the `%2F`, and let the URL through. A `file://`
  URL so spelled is compared by the path after its host as well as by the path Git
  opens, which the encoded `/` moves.
- `git dupe push`, `pull`, `fetch`, `remote`, and `clone` now refuse a `file://` URL of
  the project's repository whose path holds `%00`, which Git keeps as written and
  opens, where they read it as a zero byte and let the URL through.

## [0.3.0] - 2026-10-12

### Added

- macOS support, on Apple silicon and on Intel, the default case-insensitive volume
  included. A release has an archive for each kind of Mac,
  `git-dupe-<version>-macos-arm64.tar` for macOS 11.0 or newer on Apple silicon and
  `git-dupe-<version>-macos-x86_64.tar` for macOS 10.12 or newer on Intel, each built
  and checked on a Mac of its kind, with the same manual page and install note as the
  Linux archive. On a case-insensitive volume git-dupe compares paths as spelled, so a
  path spelled in another case is another path to it, while the project's Git ignores
  a hidden path in every spelling of its ASCII case.

### Changed

- The release archive is named for the platform and the architecture it is built for,
  `git-dupe-<version>-linux-x86_64.tar` for x86-64 Linux, where its name held the
  version alone; what it holds and its install note are unchanged.
- The Linux executable is built on Ubuntu 24.04 and needs the GNU C library 2.39 or
  newer, where it needed 2.34; on an older system, install from source.

### Fixed

- `git dupe status` shows Git's status when thousands of private files below a hidden
  directory have their deletion staged, where it was refused once their paths together
  no longer fit on one command line; an untracked directory standing where they were is
  shown as one entry, as Git shows one.
- `git dupe detach` removes the private repository when a hidden directory holds
  thousands of private files whose paths together do not fit on one command line,
  where it was refused, `--force` included, after removing the region, so that the
  project's Git saw the private files until the next `git dupe` command.
- `git dupe clone` of a shallow private repository, such as one made shallow by
  `git dupe fetch --depth=1`, checks out its branch and writes the private files, the
  new private repository shallow as `git clone` of it would be, where it checked out
  nothing and said that the remote had no branch.

## [0.2.0] - 2026-10-09

### Added

- Linked worktrees as workspaces of their own: `git dupe init` and `git dupe clone`
  attach a worktree that `git worktree add` made, of an ordinary or a bare repository,
  with its own private repository in its Git directory (`.git/worktrees/<name>/dupe`),
  its own hidden paths and history, and its own region of `.git/info/exclude`, where
  `git dupe` in a linked worktree was refused before. Private work moves between
  worktrees as between machines, and `git dupe init` run after `git worktree move`
  records the new place for plain Git. Commands in different worktrees may run at the
  same time: each waits for another's write of `.git/info/exclude` to finish, so that
  no worktree's region update is lost, and one killed while it writes the file holds
  up none. Every command that keeps its region up to date warns about a path that
  another worktree hides, while it stands in this one, is not hidden here, and the
  project's Git ignores it, naming that worktree, and `git dupe detach` names each
  formerly hidden path another worktree still hides. The region of a worktree whose
  private repository is gone, after `git worktree remove` or `prune`, is dropped by
  the next such command, or `detach`, in any worktree.

### Changed

- The first line of `git dupe help` and the manual page's quick start and examples
  present git-dupe as versioning the files of a checkout that are yours and not the
  project's, notes and an instruction file for a coding agent among them: the quick
  start runs `git dupe add notes/ AGENTS.md`, and the `-f` that a file the project
  ignores takes is shown in the examples, with `.vscode/`, and explained under FILES
  THE PROJECT IGNORES. No command changes.

### Fixed

- Where a symbolic link or a file stands at `.git/dupe`, or at a linked worktree's
  `dupe`, git-dupe no longer runs Git through it: `git dupe init`, `git dupe clone`,
  and a help request such as `git dupe commit -m -h` are refused naming it, where they
  could write into whatever repository it led to, the project's own included.
- A command that a line of git-dupe offers to run, such as `git dupe restore` after
  `clone` kept a file, or `git rm --cached` before a file becomes private, now acts on
  the path it names alone when typed as shown. A path holding a space, a quote, `$`, or
  `!` is quoted for the shell, where it was split or expanded; one beginning with `:`, or
  holding `*`, `?`, `[`, or `\`, is written so that neither Git nor git-dupe reads it as
  a pattern or pathspec magic, where `git dupe restore` could overwrite other files, and
  a Git command offered for such a path works with `GIT_LITERAL_PATHSPECS` exported.
  The alias name in the `git dupe git` command offered for an alias Git releases read
  differently is quoted the same way.

## [0.1.0] - 2026-10-03

### Added

- git-dupe, invoked as `git dupe`: a developer's private files of a project versioned
  in a second Git repository at `.git/dupe`, and kept out of the project's Git through
  rules it maintains in `.git/info/exclude`.
- Its own commands `init`, `clone`, `detach`, `hide`, `unhide`, `git`, and `help`;
  `status` and `add` acting on the hidden paths, and `clean` cleaning the project while
  sparing them; `stash` refusing the forms that would stash the whole project, and
  `push`, `pull`, `fetch`, `remote`, and `clone` refusing the project's own repository.
  Every other Git command runs against the private repository unchanged.
- Support for Git 2.43.0 or newer, below 3.0.0, checked under every minor release from
  2.43.0 to 2.56.0.
- The manual page `git-dupe(1)`: the commands, a quick start, examples, and
  explanations.
- The release archive `git-dupe-<version>.tar`: the executable, for x86-64 Linux with
  the GNU C library 2.34 or newer, the manual page, and an install note.
