//! The background thread that follows the game window and captures it on request.

use std::io;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use image::RgbaImage;

use crate::session::Session;
use crate::window::{GameWindow, use_real_pixels};

/// How often to check whether the game was closed, minimized or restored.
const CHECK_EVERY: Duration = Duration::from_millis(250);
/// How often to look for the game while it is not running. This looks at every open window.
const SEARCH_EVERY: Duration = Duration::from_secs(1);
/// How long a capture may take to give its picture.
const PICTURE_LIMIT: Duration = Duration::from_secs(2);

/// What the game window is doing, as far as capturing goes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    /// The game has no window.
    NotRunning,
    /// Windows has no picture of a minimized window.
    Minimized,
    /// The game can be captured, but nothing is being captured now.
    Ready,
    Capturing,
    /// Capturing did not work, with a reason to show the user.
    Failed(String),
}

#[derive(Debug)]
pub enum Event {
    /// Sent once at the start and then whenever the status changes.
    Status(Status),
    /// The picture asked for with [`Capturer::capture_once`], without title bar and borders.
    Picture(RgbaImage),
    /// [`Capturer::capture_once`] gave no picture, because of this status.
    RequestFailed(Status),
}

enum Message {
    CaptureOnce,
    PictureReady,
    Quit,
}

/// Captures one program's window on a background thread. Dropping it stops the thread.
pub struct Capturer {
    messages: Sender<Message>,
    thread: Option<JoinHandle<()>>,
}

impl Capturer {
    /// Starts watching for a program, such as [`GAME_PROCESS`](crate::GAME_PROCESS). Nothing is
    /// captured until asked. `on_event` runs on the background thread.
    pub fn start(program: &str, on_event: impl FnMut(Event) + Send + 'static) -> io::Result<Self> {
        let (sender, receiver) = channel();
        let (program, messages) = (program.to_owned(), sender.clone());
        let thread = thread::Builder::new()
            .name("game-capture".to_owned())
            .spawn(move || {
                use_real_pixels();
                Worker {
                    program,
                    messages,
                    on_event: Box::new(on_event),
                    window: None,
                    next_search: Instant::now(),
                    session: None,
                    wanted: false,
                    status: None,
                    failure: None,
                }
                .run(&receiver);
            })?;
        Ok(Self {
            messages: sender,
            thread: Some(thread),
        })
    }

    /// Takes one picture. Answered by [`Event::Picture`] or [`Event::RequestFailed`]. Asking
    /// again before the answer does not take a second one.
    pub fn capture_once(&self) {
        self.send(Message::CaptureOnce);
    }

    fn send(&self, message: Message) {
        // Only fails if the thread is gone, and then there is nothing left to ask.
        let _ = self.messages.send(message);
    }
}

impl Drop for Capturer {
    fn drop(&mut self) {
        self.send(Message::Quit);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

struct Worker {
    program: String,
    messages: Sender<Message>,
    on_event: Box<dyn FnMut(Event)>,
    window: Option<GameWindow>,
    next_search: Instant,
    /// Only while a picture is wanted.
    session: Option<Session>,
    /// A picture was asked for and has not been delivered.
    wanted: bool,
    /// The last status sent.
    status: Option<Status>,
    /// Why the last capture failed, until the next one or until the window goes away.
    failure: Option<String>,
}

impl Worker {
    fn run(mut self, messages: &Receiver<Message>) {
        loop {
            self.update();
            match messages.recv_timeout(CHECK_EVERY) {
                Ok(Message::CaptureOnce) => {
                    self.wanted = true;
                    self.failure = None;
                    // Do not make the user wait for the next search.
                    self.next_search = Instant::now();
                }
                Ok(Message::PictureReady) => self.deliver(),
                Err(RecvTimeoutError::Timeout) => {}
                Ok(Message::Quit) | Err(RecvTimeoutError::Disconnected) => break,
            }
        }
        self.stop_session();
    }

    /// Starts, checks or ends a capture to match the window and what was asked for.
    fn update(&mut self) {
        let Some(window) = self.find_window() else {
            return self.unavailable(Status::NotRunning);
        };
        if window.is_minimized() {
            return self.unavailable(Status::Minimized);
        }

        if self.session.as_ref().is_some_and(|s| s.window != window) {
            self.stop_session();
        }
        self.check_session();
        if self.wanted && self.session.is_none() {
            self.start_session(window);
        }

        self.set_status(match &self.failure {
            Some(reason) => Status::Failed(reason.clone()),
            None if self.session.is_some() => Status::Capturing,
            None => Status::Ready,
        });
    }

    fn find_window(&mut self) -> Option<GameWindow> {
        self.window = self.window.filter(GameWindow::exists);
        if self.window.is_none() && Instant::now() >= self.next_search {
            self.window = GameWindow::find(&self.program);
            self.next_search = Instant::now() + SEARCH_EVERY;
        }
        self.window
    }

    /// There is no picture to be had, which is not a failure.
    fn unavailable(&mut self, status: Status) {
        self.stop_session();
        self.failure = None;
        if self.wanted {
            self.fail_request(status.clone());
        }
        self.set_status(status);
    }

    fn start_session(&mut self, window: GameWindow) {
        let messages = self.messages.clone();
        let started = Session::start(window, move || {
            let _ = messages.send(Message::PictureReady);
        });
        match started {
            Ok(session) => self.session = Some(session),
            Err(reason) => self.fail(reason),
        }
    }

    fn stop_session(&mut self) {
        if let Some(session) = self.session.take() {
            // The session is being thrown away, so how it ended does not matter.
            let _ = session.stop();
        }
    }

    /// Ends a session that stopped or that gives no picture.
    fn check_session(&mut self) {
        let Some(session) = &self.session else { return };
        // Asked before looking for the picture, which may arrive just before the session ends.
        let is_finished = session.is_finished();
        let is_late = session.started.elapsed() > PICTURE_LIMIT;
        self.deliver();
        // Delivering ends the session, so one that is still here gave nothing.
        if is_finished && let Some(session) = self.session.take() {
            let reason = session.stop().err();
            self.fail(reason.unwrap_or_else(|| "Windows stopped the capture".to_owned()));
        } else if is_late && self.session.is_some() {
            self.stop_session();
            self.fail("Windows gave no picture of the game".to_owned());
        }
    }

    fn deliver(&mut self) {
        let picture = self.session.as_ref().and_then(Session::take_picture);
        let Some(picture) = picture else { return };
        self.wanted = false;
        self.stop_session();
        (self.on_event)(Event::Picture(picture));
    }

    /// Gives up on the picture. The user can ask again.
    fn fail(&mut self, reason: String) {
        self.failure = Some(reason.clone());
        self.fail_request(Status::Failed(reason));
    }

    fn fail_request(&mut self, status: Status) {
        self.wanted = false;
        (self.on_event)(Event::RequestFailed(status));
    }

    fn set_status(&mut self, status: Status) {
        if self.status.as_ref() != Some(&status) {
            self.status = Some(status.clone());
            (self.on_event)(Event::Status(status));
        }
    }
}
