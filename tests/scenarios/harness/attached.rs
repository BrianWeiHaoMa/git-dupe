//! Attached workspaces: a private repository made as `init` makes one, `init` and any
//! other `git dupe` command that must succeed for scenarios about something else, private
//! runs for building fixtures and reading the private index, `HEAD`, and configuration,
//! `.gitdupe` as staged there, and a worktree's region read back.

use std::ffi::{OsStr, OsString};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use super::files::name;
use super::output::{End, Output, holds, names};
use super::platform::as_git_spells_bytes;
use super::scenario::{Git, Scenario};

impl Scenario {
    /// Makes `directory` an ordinary repository with one commit on `main`, attached to a
    /// private repository at `.git/dupe` as `init` makes one: Git's `init` with the
    /// private Git directory and the root in the environment, then `core.worktree` set
    /// to `../..`. Nothing else: no key of F2's, no region, no `.gitdupe`.
    pub fn attached_repository(&self, directory: &Path) {
        self.repository(directory);
        let private = directory.join(".git/dupe");
        for words in [&["init", "-q"][..], &["config", "core.worktree", "../.."]] {
            let made = self
                .git(words)
                .from(directory)
                .variable("GIT_DIR", &private)
                .variable("GIT_WORK_TREE", directory)
                .run();
            assert_eq!(made.end, End::Code(0), "git {words:?}: {made:?}");
        }
    }

    /// Runs `git dupe init` from `directory`, which must succeed: for a scenario whose
    /// subject is not `init` itself.
    pub fn init(&self, directory: &Path) {
        let init = self.git(["dupe", "init"]).from(directory).run();
        assert_eq!(init.end, End::Code(0), "git dupe init: {init:?}");
    }

    /// Git against the private repository of the main worktree at `directory`,
    /// `.git/dupe`, run from there: for building fixtures (`add -f`, `commit`) and
    /// reading the private index in assertions. git-dupe itself is reached only as
    /// `git dupe …`. A linked worktree's is reached through `private_at`.
    pub fn private(&self, directory: &Path) -> Private<'_> {
        // Spelled as git-dupe spells it, Git's root with `dupe` joined, so that what Git says
        // of a path below it here reads as what it says under `git dupe` (S23).
        let common = [as_git_spells_bytes(directory).as_slice(), b"/.git"].concat();
        self.private_at(directory, &Path::new(&name(&common)).join("dupe"))
    }

    /// Git against the private repository whose Git directory is `private_directory`
    /// itself, with the working tree `root`, run from `root`: the repository of any
    /// worktree, a linked one's `<Git directory>/dupe` as `Worktree::private_directory`
    /// names it.
    pub fn private_at(&self, root: &Path, private_directory: &Path) -> Private<'_> {
        Private {
            scenario: self,
            root: root.to_path_buf(),
            git_directory: private_directory.to_path_buf(),
        }
    }
}

pub struct Private<'s> {
    scenario: &'s Scenario,
    root: PathBuf,
    git_directory: PathBuf,
}

impl<'s> Private<'s> {
    /// `git --git-dir=<private Git directory> --work-tree=<root> <words>`, from the root.
    pub fn git<W: AsRef<OsStr>>(&self, words: impl IntoIterator<Item = W>) -> Git<'s> {
        let mut git_dir = OsString::from("--git-dir=");
        git_dir.push(&self.git_directory);
        let mut work_tree = OsString::from("--work-tree=");
        work_tree.push(&self.root);
        let words = words.into_iter().map(|word| word.as_ref().to_owned());
        self.scenario
            .git([git_dir, work_tree].into_iter().chain(words))
            .from(&self.root)
    }
}

/// `git dupe init` in a workspace already attached: exit 0, nothing on standard output,
/// and one `hint:` saying so and whether it completed the settings or found nothing
/// missing.
pub fn completed_hint(output: &Output, completed: bool) {
    assert_eq!(output.end, End::Code(0), "{output:?}");
    assert!(output.stdout.is_empty(), "{output:?}");
    let line = output.only_line("hint");
    names(line, b"already attached");
    names(
        line,
        if completed {
            b"completed its settings"
        } else {
            b"nothing was missing"
        },
    );
}

/// Stages `path` in the private index of the workspace at `dir`, with `add -f`.
pub fn private_add(s: &Scenario, dir: &Path, path: &str) {
    let output = s.private(dir).git(["add", "-f", "--", path]).run();
    assert_eq!(output.end, End::Code(0), "{output:?}");
}

/// Commits what the private index of the workspace at `dir` holds, as private history for
/// a fixture.
pub fn private_commit(s: &Scenario, dir: &Path) {
    let words = [
        "-c",
        "maintenance.auto=false",
        "-c",
        "user.name=Scenario",
        "-c",
        "user.email=scenario@example.invalid",
        "commit",
        "-qm",
        "private files",
    ];
    let output = s.private(dir).git(words).run();
    assert_eq!(output.end, End::Code(0), "{output:?}");
}

/// `git dupe <words>` from `dir`, which must exit 0: for a step of a scenario about
/// something else. A story that also watches the public `.git` around each command uses
/// `watched_dupe_succeeds`.
pub fn dupe_succeeds(s: &Scenario, dir: &Path, words: &[&str]) -> Output {
    s.git(["dupe"].iter().chain(words)).from(dir).succeeds()
}

/// The commit the private `HEAD` of the workspace at `dir` names, as `rev-parse` prints it.
pub fn private_head(s: &Scenario, dir: &Path) -> Vec<u8> {
    s.private(dir).git(["rev-parse", "HEAD"]).succeeds().stdout
}

/// What the private index of the workspace at `dir` stages against `HEAD`, as
/// `diff --cached --name-status -z` prints it.
pub fn privately_staged(s: &Scenario, dir: &Path) -> Vec<u8> {
    s.private(dir)
        .git(["diff", "--cached", "--name-status", "-z"])
        .succeeds()
        .stdout
}

/// The local configuration of the private repository of the workspace at `dir` holds
/// exactly one value under `name`, `expected`, and Git reads it without a message.
pub fn private_config_value(s: &Scenario, dir: &Path, name: &str, expected: &str) {
    let output = s
        .private(dir)
        .git(["config", "--local", "--get-all", name])
        .run();
    assert_eq!(output.end, End::Code(0), "{name}: {output:?}");
    assert_eq!(output.stdout, format!("{expected}\n").as_bytes(), "{name}");
    assert!(output.stderr.is_empty(), "{output:?}");
}

/// Makes `dir` the project of `Scenario::attached_project` in daily use: `.gitdupe`
/// listing `notes` and `.vscode`, and `.gitdupe`, `notes/a.md`, `.env.local`,
/// `.vscode/settings.json`, and `docs/notes.md` privately tracked and committed, each of
/// the four files holding `private\n`.
pub fn daily_state(s: &Scenario, dir: &Path) {
    s.attached_project(dir);
    fs::write(dir.join(".gitdupe"), b"notes\n.vscode\n").unwrap();
    for path in [
        "notes/a.md",
        ".env.local",
        ".vscode/settings.json",
        "docs/notes.md",
    ] {
        let file = dir.join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(&file, b"private\n").unwrap();
        private_add(s, dir, path);
    }
    private_add(s, dir, ".gitdupe");
    private_commit(s, dir);
}

/// `daily_state` in `name` below the scenario's directory, with the day's two edits: a
/// new `notes/today.md` holding `today\n`, and `.env.local` changed to `changed\n`.
pub fn daily_edited(s: &Scenario, name: &str) -> PathBuf {
    let dir = s.dir().join(name);
    daily_state(s, &dir);
    fs::write(dir.join("notes/today.md"), b"today\n").unwrap();
    fs::write(dir.join(".env.local"), b"changed\n").unwrap();
    dir
}

/// The staged `.gitdupe` of the private index, or `None` when none is staged.
pub fn staged_gitdupe(s: &Scenario, dir: &Path) -> Option<Vec<u8>> {
    let blob = s.private(dir).git(["cat-file", "blob", ":.gitdupe"]).run();
    (blob.end == End::Code(0)).then_some(blob.stdout)
}

/// `.gitdupe` is in the private index, and both its staged blob and the file on disk are
/// `content`.
pub fn gitdupe_written_and_staged(s: &Scenario, dir: &Path, content: &[u8]) {
    let listed = s.private(dir).git(["ls-files", "-z"]).run();
    assert_eq!(listed.end, End::Code(0), "{listed:?}");
    assert!(
        listed
            .stdout
            .split(|&byte| byte == 0)
            .any(|path| path == b".gitdupe"),
        "{listed:?}"
    );
    assert_eq!(staged_gitdupe(s, dir).as_deref(), Some(content));
    assert_eq!(fs::read(dir.join(".gitdupe")).unwrap(), content);
}

/// One worktree's region of an exclude file, as bytes.
#[derive(Debug, PartialEq, Eq)]
pub struct Region {
    /// The bytes before the region's begin marker.
    pub before: Vec<u8>,
    /// The lines between the markers, without their newlines.
    pub rules: Vec<Vec<u8>>,
    /// The bytes after the end marker's line, empty when there is no end marker.
    pub after: Vec<u8>,
}

/// The region of the main worktree of the workspace at `directory`, as `region_in` reads
/// it from `<directory>/.git`.
pub fn region(directory: &Path) -> Option<Region> {
    region_in(&directory.join(".git"), None)
}

/// The region of the worktree `name`, the main worktree's for `None`, in
/// `info/exclude` of the common Git directory `common_directory` — `<root>/.git`, or a
/// bare repository's own directory — or `None` when the file holds no begin marker of
/// that worktree or does not exist. The region begins at the first line that is exactly
/// its begin marker, `# BEGIN git-dupe` or `# BEGIN git-dupe worktree <name>`, and ends
/// at the first line after it that is an end marker of any worktree, `# END git-dupe` or
/// `# END git-dupe worktree ` and a name, or at the end of the file.
pub fn region_in(common_directory: &Path, name: Option<&OsStr>) -> Option<Region> {
    let file = common_directory.join("info/exclude");
    let bytes = match fs::read(&file) {
        Ok(bytes) => bytes,
        Err(cause) if cause.kind() == io::ErrorKind::NotFound => return None,
        Err(cause) => panic!("{}: {cause}", file.display()),
    };
    let mut begin_marker = b"# BEGIN git-dupe".to_vec();
    if let Some(name) = name {
        begin_marker.extend_from_slice(b" worktree ");
        begin_marker.extend_from_slice(name.as_encoded_bytes());
    }
    let is_end = |line: &[u8]| {
        line == b"# END git-dupe"
            || line
                .strip_prefix(b"# END git-dupe worktree ")
                .is_some_and(|name| !name.is_empty())
    };
    let mut offset = 0;
    let mut lines = Vec::new();
    for line in bytes.split_inclusive(|&byte| byte == b'\n') {
        lines.push((offset, line.strip_suffix(b"\n").unwrap_or(line)));
        offset += line.len();
    }
    let begin = lines.iter().position(|(_, line)| *line == begin_marker)?;
    let mut rules = Vec::new();
    let mut after = Vec::new();
    for (index, (_, line)) in lines.iter().enumerate().skip(begin + 1) {
        if is_end(line) {
            let next = lines
                .get(index + 1)
                .map_or(bytes.len(), |(start, _)| *start);
            after = bytes[next..].to_vec();
            break;
        }
        rules.push(line.to_vec());
    }
    Some(Region {
        before: bytes[..lines[begin].0].to_vec(),
        rules,
        after,
    })
}

/// The rules of the region of the workspace at `directory`, which must have one.
pub fn region_rules(directory: &Path) -> Vec<Vec<u8>> {
    region(directory)
        .unwrap_or_else(|| panic!("no region in {}", directory.display()))
        .rules
}

/// Migrates the private repository of `root` to `reftable` ref storage when the active Git
/// release supports `git refs migrate` with reflogs (Git 2.48.0+). Reports `part` via
/// `Scenario::unavailable` on releases that lack `git refs` or reflog migration, and fails
/// the scenario if migration fails unexpectedly on a supported release.
pub fn migrate_private_to_reftable(s: &Scenario, root: &Path, part: &str) -> bool {
    let migrated = s
        .private(root)
        .git(["refs", "migrate", "--ref-format=reftable"])
        .run();
    if migrated.end == End::Code(0) {
        let format = s
            .private(root)
            .git(["rev-parse", "--show-ref-format"])
            .succeeds();
        assert_eq!(format.stdout, b"reftable\n", "{format:?}");
        return true;
    }
    if holds(&migrated.stderr, b"is not a git command")
        || holds(&migrated.stderr, b"migrating reflogs is not supported")
    {
        s.unavailable(
            part,
            &format!(
                "Git {} cannot migrate a repository with reflogs to reftable",
                s.release_word()
            ),
        );
        return false;
    }
    panic!(
        "reftable migration failed on Git {}: {migrated:?}",
        s.release_word()
    );
}
