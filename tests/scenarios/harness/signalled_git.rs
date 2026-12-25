//! A Git run of git-dupe's own ended by a signal it did not send: a `git` that git-dupe
//! finds first, which kills its own run where its words hold those asked for. Only where a
//! child can end by a signal (`Scenario::child_signals`).

use std::fs;
use std::path::PathBuf;

use super::{Scenario, as_git_spells, name, write_executable};

/// The signal the run ends by.
pub const SIGTERM: i32 = 15;

/// A control directory for `GIT_EXEC_PATH` whose `git`, which git-dupe finds first there,
/// kills its own run with `SIGTERM` when its words hold `words` in a row, and otherwise
/// runs the release's `git` from the release's own exec path.
pub fn signalled_git(s: &Scenario, words: &str) -> PathBuf {
    let exec_path = s.git(["--exec-path"]).succeeds();
    let release = PathBuf::from(name(exec_path.stdout.trim_ascii_end())).join("git");
    let control = s.dir().join("signalled-git");
    fs::create_dir(&control).unwrap();
    fs::write(
        control.join("release"),
        [as_git_spells(&release).as_bytes(), b"\n"].concat(),
    )
    .unwrap();
    let script = format!(
        "#!/bin/sh\n\
         unset GIT_EXEC_PATH\n\
         case \" $* \" in *' {words} '*) kill -TERM $$ ;; esac\n\
         read -r release < \"${{0%/*}}/release\"\n\
         exec \"$release\" \"$@\"\n"
    );
    write_executable(s, &control.join("git"), script.as_bytes());
    control
}
