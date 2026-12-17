//! Puts the application icon and version information inside the Windows executable.
//!
//! **This is the only way Explorer and the taskbar get an icon before the process starts.** A window
//! can set its own icon once it exists, and that is too late for the file in a folder, the entry in
//! the Start menu, and the taskbar button in the moment between a double-click and the first frame.
//! Those all read the executable's own resource, which is what `winresource` attaches here.
//!
//! **A missing resource compiler is a warning rather than a failure.** `rc.exe` comes with the
//! Windows SDK, and somebody building this from a plain rustup install may not have one — which is
//! a reason for a plainer icon and not a reason to be unable to build the program at all.
//!
//! `ProductName` is the same string for both binaries on purpose: they are one product, which is
//! the distinction Windows keeps `ProductName` and `FileDescription` apart for. `FileDescription`
//! is what separates them and comes from this crate's own `description` — neither is picked up
//! automatically, as `winresource` defaults both to the crate name.

// Host and target are two questions. The `#[cfg]` keeps this compiling where `winresource` is not in
// the build, and picks a whole file so that CI can tell which platform a change touches; the check
// inside keeps a resource compiler away from a non-Windows target.
#[cfg(windows)]
#[path = "build/windows.rs"]
mod platform;
#[cfg(not(windows))]
#[path = "build/other.rs"]
mod platform;

fn main() {
    platform::attach_resources();
}
