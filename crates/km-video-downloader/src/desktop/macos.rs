//! macOS: the bundle carries the icon, and the application menu is what makes ⌘Q and the edit keys
//! work.

use anyhow::Result;
use tao::window::WindowBuilder;

use crate::server::APP_NAME;

/// The platform already has the picture.
///
/// macOS reads the bundle's `CFBundleIconFile`, which `tools/dist/cmd.sh` writes.
pub(super) fn with_icons(builder: WindowBuilder) -> WindowBuilder {
    builder
}

/// The application menu, on the one platform that has one.
///
/// **Predefined items throughout**, each of which takes an optional title override that is not
/// given: the platform's own wording — translated, and with the application's name already in it
/// where AppKit puts one — is better than anything spelled here.
pub(super) fn install_app_menu() -> Result<muda::Menu> {
    use muda::{PredefinedMenuItem, Submenu};

    let bar = muda::Menu::new();

    // AppKit takes the bold name from the bundle and ignores this title, but a submenu has to be
    // given one and the program's own name is the least surprising thing to meet in a debugger.
    let app = Submenu::new(APP_NAME, true);
    bar.append(&app)?;
    app.append_items(&[
        &PredefinedMenuItem::about(None, None),
        &PredefinedMenuItem::separator(),
        &PredefinedMenuItem::hide(None),
        &PredefinedMenuItem::hide_others(None),
        &PredefinedMenuItem::show_all(None),
        &PredefinedMenuItem::separator(),
        &PredefinedMenuItem::quit(None),
    ])?;

    let edit = Submenu::new("Edit", true);
    bar.append(&edit)?;
    edit.append_items(&[
        &PredefinedMenuItem::undo(None),
        &PredefinedMenuItem::redo(None),
        &PredefinedMenuItem::separator(),
        &PredefinedMenuItem::cut(None),
        &PredefinedMenuItem::copy(None),
        &PredefinedMenuItem::paste(None),
        &PredefinedMenuItem::select_all(None),
    ])?;

    bar.init_for_nsapp();
    Ok(bar)
}
