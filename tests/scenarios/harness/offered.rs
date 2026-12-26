//! A command a line offers, run as the line shows it, and the one the refusal of a list too
//! long for one Git command line offers (G25, G23).

use std::path::Path;

use super::output::{End, Output};
use super::scenario::Scenario;

/// Runs `command`, as a line offers it, through the scenario's shell from `root`.
pub fn run_as_offered(s: &Scenario, root: &Path, command: &[u8]) -> Output {
    run_as_offered_under(s, root, command, None)
}

/// `run_as_offered` with `setting` exported.
fn run_as_offered_under(
    s: &Scenario,
    root: &Path,
    command: &[u8],
    setting: Option<&str>,
) -> Output {
    match setting {
        Some(name) => run_as_offered_with(s, root, command, &[(name, "1")]),
        None => run_as_offered_with(s, root, command, &[]),
    }
}

/// `run_as_offered` with each `(key, value)` exported in the shell's environment.
fn run_as_offered_with(s: &Scenario, root: &Path, command: &[u8], vars: &[(&str, &str)]) -> Output {
    let command = std::str::from_utf8(command).expect("a UTF-8 command");
    let mut shell = s.program(s.shell(), ["-c", command]).from(root);
    for &(key, value) in vars {
        shell = shell.variable(key, value);
    }
    shell.run()
}

/// `run_as_offered`, which must exit 0.
pub fn runs_as_offered(s: &Scenario, root: &Path, command: &[u8]) -> Output {
    runs_as_offered_under(s, root, command, None)
}

/// `run_as_offered_under`, which must exit 0.
pub fn runs_as_offered_under(
    s: &Scenario,
    root: &Path,
    command: &[u8],
    setting: Option<&str>,
) -> Output {
    let output = run_as_offered_under(s, root, command, setting);
    assert_eq!(output.end, End::Code(0), "{setting:?} {output:?}");
    output
}

/// `run_as_offered_with`, which must exit 0.
pub fn runs_as_offered_with(
    s: &Scenario,
    root: &Path,
    command: &[u8],
    vars: &[(&str, &str)],
) -> Output {
    let output = run_as_offered_with(s, root, command, vars);
    assert_eq!(output.end, End::Code(0), "{vars:?} {output:?}");
    output
}

/// Standard error is the refusal of a list of `count` paths, and then one `hint:`, which
/// offers to hide `directory`.
pub fn names_a_way_out(output: &Output, count: usize, directory: &str) {
    let mut lines = output.stderr.split(|&byte| byte == b'\n');
    let mut starts = |with: String| {
        let line = lines.next().unwrap_or_default();
        assert!(line.starts_with(with.as_bytes()), "{with}: {output:?}");
    };
    starts(format!("fatal: a list of {count} paths does not fit "));
    starts(format!(
        "hint: {directory} holds hidden paths of that list; "
    ));
    assert_eq!(lines.collect::<Vec<_>>(), [b""], "{output:?}");
}
