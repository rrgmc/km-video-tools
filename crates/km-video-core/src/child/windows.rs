//! Windows: a child started from here gets no console window of its own.

use std::os::windows::process::CommandExt as _;
use std::process::Command;

/// The flag itself, from `winbase.h`.
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Sets `CREATE_NO_WINDOW` on the command.
pub(super) fn hide_console(command: &mut Command) {
    command.creation_flags(CREATE_NO_WINDOW);
}
