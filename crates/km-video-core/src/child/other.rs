//! Every platform but Windows: a child shares its parent's terminal, or has none, and no window
//! appears either way.

use std::process::Command;

/// Leaves the command as it is.
pub(super) fn hide_console(_command: &mut Command) {}
