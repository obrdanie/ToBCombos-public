//! Saves one lossless picture of the running game: `cargo run -p tob-capture --example snap -- out.png`

use std::sync::mpsc;
use std::time::Duration;

use tob_capture::{Capturer, Event, GAME_PROCESS};

fn main() -> Result<(), String> {
    let path = std::env::args().nth(1).ok_or("usage: snap <out.png>")?;
    let (sender, events) = mpsc::channel();
    let capturer = Capturer::start(GAME_PROCESS, move |event| {
        let _ = sender.send(event);
    })
    .map_err(|error| error.to_string())?;
    capturer.capture_once();
    loop {
        match events.recv_timeout(Duration::from_secs(10)) {
            Ok(Event::Picture { image, .. }) => {
                println!("{path}: {}x{}", image.width(), image.height());
                return image.save(&path).map_err(|error| error.to_string());
            }
            Ok(Event::RequestFailed(status)) => return Err(format!("no picture: {status:?}")),
            Ok(_) => {}
            Err(error) => return Err(format!("no picture: {error}")),
        }
    }
}
