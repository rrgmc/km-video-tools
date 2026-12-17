//! Every other platform: no icon to attach and no application menu.

use anyhow::Result;
use tao::window::WindowBuilder;

/// The platform already has the picture.
///
/// Linux never builds this feature, and any other platform that does gets its default icon.
pub(super) fn with_icons(builder: WindowBuilder) -> WindowBuilder {
    builder
}

/// There is no application menu to put anything in.
pub(super) fn install_app_menu() -> Result<()> {
    Ok(())
}
