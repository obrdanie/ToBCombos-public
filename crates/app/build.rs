//! Gives the `.exe` its icon and version number, and makes the word list small enough to build in.

use std::path::Path;
use std::{env, fs, io};

use flate2::{Compression, write::ZlibEncoder};

/// The game's own file, in the repo's `words` folder.
const UNITS: &str = "../../words/units.json";

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed={UNITS}");
    if let Err(error) = pack_units() {
        panic!("units.json, from the game's folder, could not be packed: {error}");
    }

    println!("cargo:rerun-if-changed=icon/icon.ico");
    if env::var_os("CARGO_CFG_WINDOWS").is_none() {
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

fn pack_units() -> io::Result<()> {
    let folder = env::var_os("OUT_DIR").ok_or(io::ErrorKind::NotFound)?;
    let packed = fs::File::create(Path::new(&folder).join("units.json.zlib"))?;
    let mut encoder = ZlibEncoder::new(packed, Compression::best());
    io::copy(&mut fs::File::open(UNITS)?, &mut encoder)?;
    encoder.finish()?;
    Ok(())
}
