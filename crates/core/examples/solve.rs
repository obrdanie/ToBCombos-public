//! Lists the words that can be spelled from the given letters, longest first.
//!
//! `cargo run -p tob-core --example solve -- retains`

use std::io::{self, BufWriter, Write};
use std::path::Path;
use std::process::ExitCode;
use std::time::Instant;

use tob_core::WordList;

fn main() -> ExitCode {
    let hand: String = std::env::args().skip(1).collect();
    if hand.is_empty() {
        eprintln!("usage: solve <letters>");
        return ExitCode::FAILURE;
    }

    let start = Instant::now();
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../game-data");
    let list = match WordList::load(&folder) {
        Ok(list) => list,
        Err(error) => {
            eprintln!("error: {error}");
            return ExitCode::FAILURE;
        }
    };
    let load_time = start.elapsed();

    let start = Instant::now();
    let matches = list.solve(&hand);
    let search_time = start.elapsed();

    let mut out = BufWriter::new(io::stdout().lock());
    for word in &matches {
        let unit = &word.unit;
        let cursed = if word.cursed { "  cursed" } else { "" };
        let line = format!(
            "{:<15} {:>2} letters  {:>2} points  {:?}{cursed}",
            unit.word,
            unit.word.len(),
            unit.scrabble,
            unit.kind,
        );
        // Writing fails if the reader closed the pipe, for example `| head`.
        if writeln!(out, "{line}").is_err() {
            return ExitCode::SUCCESS;
        }
    }
    if out.flush().is_err() {
        return ExitCode::SUCCESS;
    }

    eprintln!(
        "{} of {} words match (load {load_time:.1?}, search {search_time:.1?})",
        matches.len(),
        list.words().len(),
    );
    ExitCode::SUCCESS
}
