//! A Windows host: the icon and version information go into the executable.

/// Attaches the icon and version information, when the target is Windows too.
pub fn attach_resources() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let icon = "../../icon/km-video-downloader.ico";
    println!("cargo:rerun-if-changed={icon}");

    // Generated rather than committed-and-forgotten: `cargo run -p km-video-downloader --example
    // icon` writes it. A checkout that has not run it yet still builds, with Windows' default icon.
    if !std::path::Path::new(icon).exists() {
        println!(
            "cargo:warning=no application icon yet; run `cargo run -p km-video-downloader \
             --example icon` to draw one"
        );
        return;
    }

    let mut resource = winresource::WindowsResource::new();
    resource.set_icon(icon);
    resource.set("ProductName", "KM Video Tools");
    if let Ok(description) = std::env::var("CARGO_PKG_DESCRIPTION") {
        resource.set("FileDescription", &description);
    }
    if let Err(error) = resource.compile() {
        println!("cargo:warning=could not attach the application icon: {error}");
        println!(
            "cargo:warning=km-video-downloader will build and run with Windows' default icon and \
             no version information. This needs rc.exe from the Windows SDK."
        );
    }
}
