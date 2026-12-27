//! Makes `templates.png` from the fixtures marked "train" in `labels.json`:
//! `cargo run --release -p tob-vision --example build_templates`
//!
//! Optional arguments: another folder of labelled pictures and another file to write.

use std::error::Error;
use std::path::{Path, PathBuf};

use tob_vision::Templates;

fn main() -> Result<(), Box<dyn Error>> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut arguments = std::env::args().skip(1).map(PathBuf::from);
    let folder = arguments.next().unwrap_or(root.join("tests/fixtures"));
    let output = arguments.next().unwrap_or(root.join("templates.png"));
    let labels: serde_json::Value =
        serde_json::from_slice(&std::fs::read(folder.join("labels.json"))?)?;
    let mut pictures = Vec::new();
    for (name, label) in labels.as_object().ok_or("labels.json is not an object")? {
        if label["use"] != "train" {
            continue;
        }
        let letters: String = ["rack", "typed"]
            .into_iter()
            .filter_map(|part| label[part].as_str())
            .flat_map(str::chars)
            .filter(char::is_ascii_uppercase)
            .collect();
        println!("{name}: {letters}");
        pictures.push((image::open(folder.join(name))?.into_rgba8(), letters));
    }
    let png = Templates::build(&pictures)?.to_png()?;
    std::fs::write(output, png)?;
    Ok(())
}
