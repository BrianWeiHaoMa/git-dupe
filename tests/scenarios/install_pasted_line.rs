//! The outer Unix pasted install command published in `README.md` (and pinned across
//! `docs/install.md` and `install.sh` by `install_lines`), executed verbatim in POSIX `sh`
//! with only the raw `install.sh` URL replaced by a local loopback server (L4, P3).
//!
//! Where `install` feeds `install.sh` bytes directly onto `sh`'s standard input, these
//! scenarios exercise the outer `curl` fetch, emptiness check, subshell isolation, and
//! `sh -c` invocation against failing, empty, interrupted, truncated, and complete HTTP
//! responses. On Windows this file reports itself unavailable, before any archive is made.

use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};

use crate::harness::{
    End, Output, ReleaseSite, Scenario, ScriptResponse, ScriptServer, asking_for_the_page,
    entry_names, every_text_shown, hex_digest, is_git_dupe, lines_of, mode_is, path_for_an_install,
    release_archive, report, shown_command_lines, text, under_each_release, word,
};

/// The repository, as `Cargo.toml` names it: `https://github.com/<owner>/<repository>`.
const REPOSITORY: &str = env!("CARGO_PKG_REPOSITORY");

/// The line the installed executable prints for `git dupe --version`.
const VERSION_LINE: &str = concat!("git-dupe version ", env!("CARGO_PKG_VERSION"), "\n");

/// Whether this platform has POSIX `sh` and `curl` for the Unix pasted install line (P3).
fn the_script_runs_here(check: &str) -> bool {
    let here = word() != "windows";
    if !here {
        report(&format!(
            "install_pasted_line: {check} unavailable: install.sh's run"
        ));
    }
    here
}

fn tag() -> String {
    format!("v{}", env!("CARGO_PKG_VERSION"))
}

fn archive_name() -> String {
    let made = release_archive();
    text(Path::new(made.path.file_name().unwrap())).to_owned()
}

fn site_of_the_release() -> ReleaseSite {
    let archive = fs::read(&release_archive().path).unwrap();
    let name = archive_name();
    let digest = format!("{}  {name}\n", hex_digest(&archive));
    let files = vec![
        (format!("{name}.sha256"), digest.into_bytes()),
        (name, archive),
    ];
    ReleaseSite::serving(&tag(), files)
}

fn everything_below(directory: &Path) -> Vec<String> {
    let mut found = Vec::new();
    for name in entry_names(directory) {
        let path = directory.join(&name);
        let name = text(Path::new(&name)).to_owned();
        found.push(name.clone());
        if fs::symlink_metadata(&path).unwrap().is_dir() {
            found.extend(
                everything_below(&path)
                    .into_iter()
                    .map(|below| format!("{name}/{below}")),
            );
        }
    }
    found
}

fn install_script_bytes() -> Vec<u8> {
    fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("install.sh")).unwrap()
}

/// The published Unix pasted line from `README.md`, with only the raw `install.sh` URL
/// replaced by `script_url`.
fn pasted_command_for(script_url: &str) -> String {
    let named = REPOSITORY
        .strip_prefix("https://github.com/")
        .unwrap_or_else(|| panic!("not a repository on GitHub: {REPOSITORY}"));
    let raw = format!("https://raw.githubusercontent.com/{named}/main/install.sh");
    let pasted = shown_command_lines("README.md")
        .into_iter()
        .find(|line| !is_git_dupe(line))
        .expect("README.md shows the Unix pasted install line");
    assert_eq!(
        pasted.matches(&raw).count(),
        1,
        "README.md's Unix pasted install line does not contain {raw} once: {pasted}"
    );
    pasted.replace(&raw, script_url)
}

/// One isolated home, `TMPDIR`, and working directory for running the outer pasted command.
struct OuterInstall<'s> {
    s: &'s Scenario,
    root: PathBuf,
    home: PathBuf,
    temporary: PathBuf,
    elsewhere: PathBuf,
}

impl<'s> OuterInstall<'s> {
    fn under(s: &'s Scenario, name: &str) -> OuterInstall<'s> {
        let root = s.dir().join(name);
        let install = OuterInstall {
            s,
            home: root.join("home"),
            temporary: root.join("temporary"),
            elsewhere: root.join("elsewhere"),
            root,
        };
        fs::create_dir_all(&install.temporary).unwrap();
        fs::create_dir_all(&install.elsewhere).unwrap();
        install
    }

    fn bin(&self) -> PathBuf {
        self.home.join(".local/bin")
    }

    fn manual_path(&self) -> PathBuf {
        self.home.join(".local/share/man")
    }

    /// Runs the published Unix pasted line targeting `script_url` inside a fresh POSIX `sh`,
    /// recording whether `script` is set in the caller shell afterward and preserving the
    /// command's exit status.
    fn run(
        &self,
        site: &ReleaseSite,
        path: &OsStr,
        script_url: &str,
        initial_script: Option<&str>,
    ) -> (Output, String) {
        let command = pasted_command_for(script_url);
        let state_file = self.root.join("caller-script-state");
        let _ = fs::remove_file(&state_file);
        let wrapper = format!(
            "if [ \"${{INITIAL_SCRIPT+set}}\" = set ]; then script=$INITIAL_SCRIPT; else unset script; fi\n\
             {command}\n\
             rc=$?\n\
             if [ \"${{script+set}}\" = set ]; then\n\
               printf 'SET:%s\\n' \"$script\" > \"$CALLER_SCRIPT_STATE\"\n\
             else\n\
               printf 'UNSET\\n' > \"$CALLER_SCRIPT_STATE\"\n\
             fi\n\
             exit \"$rc\"\n"
        );
        let mut run = self
            .s
            .program("sh", ["-c", &wrapper])
            .from(&self.elsewhere)
            .variable("HOME", &self.home)
            .variable("PATH", path)
            .variable("TMPDIR", &self.temporary)
            .variable("GIT_DUPE_RELEASES_URL", site.base())
            .variable("CALLER_SCRIPT_STATE", &state_file);
        if let Some(value) = initial_script {
            run = run.variable("INITIAL_SCRIPT", value);
        }
        let output = run.run();
        let state = fs::read_to_string(&state_file).unwrap_or_else(|cause| {
            panic!("caller shell did not record script state ({cause}): {output:?}")
        });
        (output, state)
    }

    fn nothing_installed(&self, output: &Output) {
        assert!(
            fs::symlink_metadata(self.home.join(".local")).is_err(),
            "{output:?}"
        );
        assert!(entry_names(&self.temporary).is_empty(), "{output:?}");
    }

    fn installed(&self, output: &Output) {
        assert_eq!(output.end, End::Code(0), "{output:?}");
        assert_eq!(
            everything_below(&self.home.join(".local")),
            [
                "bin",
                "bin/git-dupe",
                "share",
                "share/man",
                "share/man/man1",
                "share/man/man1/git-dupe.1",
            ],
            "{output:?}"
        );
        let made = release_archive();
        let (executable, page) = (
            self.bin().join("git-dupe"),
            self.manual_path().join("man1/git-dupe.1"),
        );
        assert!(
            fs::read(&executable).unwrap() == fs::read(&made.executable).unwrap(),
            "{} is not the release executable",
            executable.display()
        );
        assert_eq!(fs::read(&page).unwrap(), fs::read(&made.page).unwrap());
        mode_is(self.s, &executable, 0o755, "install_pasted_line");
        mode_is(self.s, &page, 0o644, "install_pasted_line");
        assert!(entry_names(&self.temporary).is_empty(), "{output:?}");
    }
}

#[test]
fn a_failing_script_download_exits_nonzero_and_installs_nothing() {
    if !the_script_runs_here("failing download") {
        return;
    }
    under_each_release(|s| {
        let site = site_of_the_release();
        let path = path_for_an_install(s, &[]);
        for (label, response) in [
            ("not-found", ScriptResponse::NotFound),
            ("server-error", ScriptResponse::ServerError),
        ] {
            let server = ScriptServer::serving(response);
            let install = OuterInstall::under(s, label);
            let (output, state) = install.run(&site, &path, &server.url(), None);
            assert_eq!(output.end, End::Code(22), "{label}: {output:?}");
            assert!(!output.stderr.is_empty(), "{label}: {output:?}");
            assert_eq!(state, "UNSET\n", "{label}: {output:?}");
            assert_eq!(server.asked(), ["GET /install.sh HTTP/1.1"], "{label}");
            assert!(site.asked().is_empty(), "{label}: {:?}", site.asked());
            install.nothing_installed(&output);
        }
    });
}

#[test]
fn an_empty_script_response_exits_one_and_installs_nothing() {
    if !the_script_runs_here("empty response") {
        return;
    }
    under_each_release(|s| {
        let site = site_of_the_release();
        let path = path_for_an_install(s, &[]);
        for (label, body) in [
            ("zero-bytes", Vec::new()),
            ("newlines-only", b"\n\n".to_vec()),
        ] {
            let server = ScriptServer::serving(ScriptResponse::Ok(body));
            let install = OuterInstall::under(s, label);
            let (output, state) = install.run(&site, &path, &server.url(), None);
            assert_eq!(output.end, End::Code(1), "{label}: {output:?}");
            assert_eq!(state, "UNSET\n", "{label}: {output:?}");
            assert_eq!(server.asked(), ["GET /install.sh HTTP/1.1"], "{label}");
            assert!(site.asked().is_empty(), "{label}: {:?}", site.asked());
            install.nothing_installed(&output);
        }
    });
}

#[test]
fn an_interrupted_transfer_or_truncated_script_installs_nothing() {
    if !the_script_runs_here("interrupted transfer or truncated script") {
        return;
    }
    let full = install_script_bytes();
    let full_text = std::str::from_utf8(&full).expect("install.sh is UTF-8");
    let before_main = full_text
        .rfind("\nmain")
        .expect("install.sh calls main on its last line");
    let inside_main = full_text
        .find("\nmain() {\n")
        .map(|at| at + "\nmain() {\n".len())
        .expect("install.sh defines main()");

    under_each_release(|s| {
        let path = path_for_an_install(s, &[]);

        // Interrupted HTTP transfer: the delivered prefix is the entire syntactically complete
        // `install.sh`, which `curl ... | sh` would execute, but `Content-Length` advertises
        // 64 more bytes than arrive before EOF. `curl` exits 18 (partial file) and `sh -c`
        // never runs.
        let site = site_of_the_release();
        let interrupted = ScriptServer::serving(ScriptResponse::Interrupted {
            bytes: full.clone(),
            missing: 64,
        });
        let install = OuterInstall::under(s, "interrupted");
        let (output, state) = install.run(&site, &path, &interrupted.url(), None);
        assert_eq!(output.end, End::Code(18), "{output:?}");
        assert!(!output.stderr.is_empty(), "{output:?}");
        assert_eq!(state, "UNSET\n", "{output:?}");
        assert_eq!(interrupted.asked(), ["GET /install.sh HTTP/1.1"]);
        assert_eq!(interrupted.bytes_sent(), [full.len()]);
        assert!(site.asked().is_empty(), "{:?}", site.asked());
        install.nothing_installed(&output);

        // Complete 200 response whose body is truncated right before `main`: defines functions
        // and installs nothing under `~/.local`.
        let before_main_server =
            ScriptServer::serving(ScriptResponse::Ok(full[..before_main + 1].to_vec()));
        let install = OuterInstall::under(s, "cut-before-main");
        let (output, state) = install.run(&site, &path, &before_main_server.url(), None);
        assert_eq!(state, "UNSET\n", "{output:?}");
        assert!(site.asked().is_empty(), "{:?}", site.asked());
        install.nothing_installed(&output);

        // Complete 200 response cut mid-function: shell parse error, non-zero exit, nothing run.
        let mid_server = ScriptServer::serving(ScriptResponse::Ok(full[..inside_main].to_vec()));
        let install = OuterInstall::under(s, "cut-mid-function");
        let (output, state) = install.run(&site, &path, &mid_server.url(), None);
        assert_ne!(output.end, End::Code(0), "{output:?}");
        assert_eq!(state, "UNSET\n", "{output:?}");
        assert!(site.asked().is_empty(), "{:?}", site.asked());
        install.nothing_installed(&output);
    });
}

#[test]
fn the_complete_pasted_line_installs_and_leaves_caller_shell_clean() {
    if !the_script_runs_here("complete pasted line") {
        return;
    }
    let full = install_script_bytes();
    under_each_release(|s| {
        let server = ScriptServer::serving(ScriptResponse::Ok(full.clone()));
        let site = site_of_the_release();
        let install = OuterInstall::under(s, "fresh");
        let (output, state) = install.run(&site, &path_for_an_install(s, &[]), &server.url(), None);
        install.installed(&output);
        assert_eq!(state, "UNSET\n", "{output:?}");
        assert_eq!(server.asked(), ["GET /install.sh HTTP/1.1"]);

        let name = archive_name();
        let base = format!("/releases/download/{}", tag());
        assert_eq!(
            site.paths_asked(),
            [
                "/releases/latest".to_owned(),
                format!("/releases/tag/{}", tag()),
                format!("{base}/{name}"),
                format!("{base}/{name}.sha256"),
            ]
        );
        assert!(output.stderr.is_empty(), "{output:?}");

        let path = path_for_an_install(s, &[&install.bin()]);
        let version = s.git(["dupe", "--version"]).variable("PATH", &path).run();
        assert_eq!(version.end, End::Code(0), "{version:?}");
        assert_eq!(version.stdout, VERSION_LINE.as_bytes(), "{version:?}");
        let [man, help] = asking_for_the_page(s, &install.manual_path())
            .map(|asked| asked.variable("PATH", &path).run());
        assert_eq!(man.end, End::Code(0), "{man:?}");
        every_text_shown(
            &lines_of(&man.stdout),
            "`man git-dupe` after outer pasted line",
        );
        assert_eq!(help.end, End::Code(0), "{help:?}");
        assert_eq!(help.stdout, man.stdout, "`git dupe --help`: {help:?}");

        // A caller shell that already has its own writable `script` variable keeps it unchanged.
        let preserved = OuterInstall::under(s, "preserved");
        let (output, state) = preserved.run(
            &site,
            &path_for_an_install(s, &[]),
            &server.url(),
            Some("caller-value"),
        );
        preserved.installed(&output);
        assert_eq!(state, "SET:caller-value\n", "{output:?}");
    });
}
