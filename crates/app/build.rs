//! Gives the `.exe` its icon and version number.

fn main() {
    println!("cargo:rerun-if-changed=icon/icon.ico");
    if std::env::var_os("CARGO_CFG_WINDOWS").is_none() {
        return;
    }
    if let Err(error) = winresource::WindowsResource::new()
        .set_icon("icon/icon.ico")
        // US English. Without a language, Windows does not show the version.
        .set_language(0x0409)
        .compile()
    {
        panic!("the icon could not be added: {error}");
    }
}
