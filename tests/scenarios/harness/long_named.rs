//! Files so named that a few hundred of them, each a hidden path of its own, pass one
//! command line: what an `unhide` of the directory that holds them leaves. The names are
//! as long as the platform takes below the checks' temporary directory, so that the files
//! are few and a scenario stays quick.

use super::platform::{command_line_limit, word};

/// How long each path is. Linux takes 4,096 bytes of an absolute path, macOS 1,024, and
/// Windows 260 characters (S23).
fn length() -> usize {
    match word() {
        "windows" => 130,
        "macos" => 640,
        _ => 3_500,
    }
}

/// How many paths of `long_named` pass one command line by their own bytes alone, whatever
/// is written around each.
pub fn past_one_command_line() -> usize {
    command_line_limit() / length() + 1
}

/// The first `count` paths below the root, in byte order, in one directory below
/// `directory`.
pub fn long_named(directory: &str, count: usize) -> Vec<String> {
    let mut below = format!("{directory}/");
    while length() - below.len() > 250 {
        below.push_str(&"d".repeat(199));
        below.push('/');
    }
    let rest = length() - below.len() - "00000-".len();
    let named = |index| format!("{below}{index:05}-{}", "f".repeat(rest));
    (0..count).map(named).collect()
}
