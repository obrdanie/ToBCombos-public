//! Gives the `.exe` its icon and version number, and makes the game's lists small enough to build in.

use std::path::Path;
use std::{env, fs, io};

use flate2::{Compression, write::ZlibEncoder};

/// The game's own lists, in the repo's `game-data` folder.
const PACKED: [&str; 2] = ["units.json", "mod_matches.txt"];

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    for name in PACKED {
        let file = Path::new("../../game-data").join(name);
        println!("cargo:rerun-if-changed={}", file.display());
        if let Err(error) = pack(&file, name) {
            panic!("{name}, from the game-data folder, could not be packed: {error}");
        }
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

fn pack(file: &Path, name: &str) -> io::Result<()> {
    let folder = env::var_os("OUT_DIR").ok_or(io::ErrorKind::NotFound)?;
    let packed = fs::File::create(Path::new(&folder).join(format!("{name}.zlib")))?;
    let mut encoder = ZlibEncoder::new(packed, Compression::best());
    io::copy(&mut fs::File::open(file)?, &mut encoder)?;
    encoder.finish()?;
    Ok(())
}
