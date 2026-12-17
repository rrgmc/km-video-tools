//! Saying a fatal startup failure out loud where there is no console to say it into.
//!
//! # The gap this fills
//!
//! `main` returns a `Result`, and an `Err` out of it is written to standard error. That is the right
//! arrangement everywhere except the one place this program is actually started from: a
//! double-click. A GUI-subsystem executable on Windows has a null standard error, and an application
//! bundle launched by LaunchServices has one nobody will ever read — so the program vanishes on
//! startup and leaves nothing behind, which is the same failure `say` exists for and the same one
//! `handoff` removed for a taken port.
//!
//! [`handoff`](crate::handoff) covers the common cause. What is left is everything else: a port held
//! by a program that is *not* this one, a `--data-dir` that cannot be made, an async runtime that
//! will not start. Rare, and each one currently indistinguishable from the program not existing.
//!
//! # Why a terminal check rather than a flag
//!
//! **The question is not which build this is, it is whether anybody can read what was already
//! printed.** `Shell::Console`, the `desktop` feature and `windows_subsystem` are all proxies for
//! that and each is wrong somewhere — the windowed build run from a terminal has a console, and a
//! console build launched from a file manager has none. `stderr().is_terminal()` asks the real
//! question, so a dialog appears exactly where the message would otherwise have gone nowhere.
//!
//! # Why only macOS
//!
//! `osascript` is in the base system and this program already shells out to `open` for the browser
//! — one more child process, no dependency, in the shape [`crate::opener`] is already in.
//!
//! Windows would want `MessageBoxW` and therefore `windows-sys`, which would be the first such crate
//! in a tree whose whole build story is a handful of crates and no C compiler. It also already has
//! the answer this would duplicate: `km-video-downloader-console.exe` is a second binary that exists
//! precisely to be the build that can talk, and it is what somebody is told to run when the windowed
//! one will not start.

/// The platform's own way to say it, chosen whole by file so that CI can tell which platform a
/// change touches.
#[cfg(target_os = "macos")]
#[path = "alert/macos.rs"]
mod platform;
#[cfg(not(target_os = "macos"))]
#[path = "alert/other.rs"]
mod platform;

/// Shows a fatal error where standard error cannot be read, and does nothing where it can.
///
/// Called on the way out of `main` in the windowed binary. Every failure inside is dropped: this is
/// the reporter of last resort, and there is nowhere to report a failure to report.
pub fn show_fatal(error: &anyhow::Error) {
    platform::show_fatal(error);
}
