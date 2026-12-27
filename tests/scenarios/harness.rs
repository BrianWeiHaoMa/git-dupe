//! Support for scenarios: the releases and their builds, the scenario environment, and
//! the fixtures and assertions scenarios share. A scenario file starts from what is here
//! and copies none of it; what several scenarios need is added here.

mod advice;
mod aliases;
mod attached;
mod clean;
mod clean_past;
mod concurrent;
mod detach;
mod documents;
mod exclude_lock;
mod executable;
mod files;
mod fresh;
mod front;
mod kill;
mod long_named;
mod man;
mod offered;
mod output;
mod platform;
mod provision;
mod public;
mod release_archive;
mod release_build;
mod release_site;
mod releases;
mod remotes;
mod repository;
mod running;
mod scenario;
mod sha256;
mod signalled_git;
mod stash;
mod static_linking;
mod sweep;
mod trace;
mod tree;
mod watched_runs;
mod worktrees;

pub use advice::{
    IGNORED_HINT, MERGE_HEAD, MERGE_IN_PROGRESS_HINT, STOPPED_REBASE_HINT, asked_after,
    asked_around, gits_then_one_hint, hinted, sequence_editor, succeeded_without_a_hint,
    transfer_asked_after, unhinted, without_maintenance,
};
pub use aliases::{global_alias, private_alias};
pub use attached::{
    Region, completed_hint, daily_edited, daily_state, dupe_succeeds, gitdupe_written_and_staged,
    migrate_private_to_reftable, private_add, private_commit, private_config_value, private_head,
    privately_staged, region, region_in, region_rules, staged_gitdupe,
};
pub use clean::{EVERY_KIND_SPARED, Twin, hidden_path_of_every_kind};
pub use clean_past::{Bulk, FewAndPast};
pub use concurrent::{started_together, warnings_beside_another};
pub use detach::{
    after_git, daily_warnings, detached, now_visible, stale_file_timestamp, stale_timestamp,
    warnings,
};
pub use documents::{is_git_dupe, shown_command_lines, shown_powershell_lines};
pub use exclude_lock::{lock_is_free, lock_path};
pub use executable::write_executable;
pub use files::{
    copy, entry_names, equates_spellings, junction, mode, mode_is, name, name_accepted, set_mode,
    text, word_of, write,
};
pub use fresh::FreshDirectory;
pub use front::{general_text, usage_line};
pub use kill::{ForwardEffect, Point};
pub use long_named::{long_named, past_one_command_line};
pub use man::{
    TERMINAL, asking_for_the_page, command_lines, every_text_shown,
    holds_a_line_of_the_general_text, lines_of, manpage, page_texts_present, shown_by_man,
    shown_under, text_present, texts_present,
};
pub use offered::{
    names_a_way_out, run_as_offered, runs_as_offered, runs_as_offered_under, runs_as_offered_with,
};
pub use output::{
    End, Output, holds, lines_in_order, names, names_number, names_path,
    names_the_route_to_private, offered, records, refusal, warnings_in_any_order,
};
pub use platform::{
    MACHINES_WITHOUT_AN_ARCHIVE, architecture, as_git_spells, as_git_spells_bytes,
    backslash_separates, canonical, command_line_limit, commondir_read_through_a_link,
    held_from_deletion, identity, permissions, release_target, remove_link, second_filesystems,
    sleeping, symlink, word,
};
pub use public::{
    EVERY_OBJECT, held_publicly, leaving_public_git, privately_tracked, public_git, public_status,
    publicly_tracked, watched_dupe, watched_dupe_succeeds,
};
pub use release_archive::{
    archive_extension, install_note, note_commands, path_for_an_install, release_archive,
    windows_install_note, windows_powershell, zip_members,
};
pub use release_build::tested_executable;
pub use release_site::{ReleaseSite, ScriptResponse, ScriptServer};
pub use releases::{LISTED, oldest_supported};
pub use remotes::{
    Everything, MANY_URLS, PROJECT_URL, SecondMachine, Transfer, commit_here, committing, diverged,
    dupe_clone, remote_moves_on, the_fetch_hint_after,
};
pub use repository::locate_words;
pub use scenario::{Git, Scenario, report, under_each_release};
pub use sha256::hex_digest;
pub use signalled_git::{SIGTERM, signalled_git};
pub use stash::{refused_stash_untracked, stash_refusal_first, stash_untracked_line};
pub use static_linking::{RunTimeNeeds, run_time_needs};
pub use sweep::{GITDUPE, Killed, Sweep, Version, copied, files, lived_in, outside};
pub use trace::{PUBLIC_LISTING, Runs, run_traced, run_words};
pub use tree::{Tree, changed_since, unchanged};
pub use worktrees::{
    Worktree, common_private_url, linked_on_branch, worktree_clone, worktree_dupe,
    worktree_private_head, worktree_public_clean,
};
