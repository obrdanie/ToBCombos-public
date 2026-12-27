//! The background thread that follows the game window and captures it on request.

use std::io;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use image::RgbaImage;

use crate::session::{Kind, Session};
use crate::window::{GameWindow, use_real_pixels};

/// How often to check whether the game was closed, minimized or restored.
const CHECK_EVERY: Duration = Duration::from_millis(250);
/// How often to look for the game while it is not running. This looks at every open window.
const SEARCH_EVERY: Duration = Duration::from_secs(1);
/// How long a capture may take to give its first picture.
const FIRST_PICTURE_LIMIT: Duration = Duration::from_secs(2);
/// How long the pictures may have a different size from the window before starting again.
const WRONG_SIZE_LIMIT: Duration = Duration::from_secs(1);
/// How long to wait after a failure before trying again.
const RETRY_AFTER: Duration = Duration::from_secs(2);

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
    /// A new picture of the game, without its title bar and borders.
    Picture {
        image: RgbaImage,
        /// Whether this answers [`Capturer::capture_once`].
        requested: bool,
    },
    /// [`Capturer::capture_once`] gave no picture, because of this status.
    RequestFailed(Status),
}

enum Message {
    CaptureOnce,
    Continuous(Option<Duration>),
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
                    single: false,
                    continuous: None,
                    status: None,
                    failure: None,
                    picture_size: None,
                    wrong_size_since: None,
                }
                .run(&receiver);
            })?;
        Ok(Self {
            messages: sender,
            thread: Some(thread),
        })
    }

    /// Takes one picture. Answered by [`Event::Picture`] or [`Event::RequestFailed`].
    pub fn capture_once(&self) {
        self.send(Message::CaptureOnce);
    }

    /// Captures repeatedly, with at least `interval` between pictures, until `None` is given.
    /// Windows only sends a picture when the window has changed.
    pub fn set_continuous(&self, interval: Option<Duration>) {
        self.send(Message::Continuous(interval));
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
    session: Option<Session>,
    /// A single picture was asked for and has not been delivered.
    single: bool,
    continuous: Option<Duration>,
    /// The last status sent.
    status: Option<Status>,
    /// The last failure and when it happened, until something works again.
    failure: Option<(String, Instant)>,
    /// Size of the last picture in this session.
    picture_size: Option<(u32, u32)>,
    wrong_size_since: Option<Instant>,
}

impl Worker {
    fn run(mut self, messages: &Receiver<Message>) {
        loop {
            self.update();
            match messages.recv_timeout(CHECK_EVERY) {
                Ok(Message::CaptureOnce) => {
                    self.single = true;
                    self.failure = None;
                    // Do not make the user wait for the next search.
                    self.next_search = Instant::now();
                }
                Ok(Message::Continuous(interval)) => {
                    self.continuous = interval;
                    self.failure = None;
                    if interval.is_some() {
                        self.next_search = Instant::now();
                    }
                }
                Ok(Message::PictureReady) => self.deliver(),
                Err(RecvTimeoutError::Timeout) => {}
                Ok(Message::Quit) | Err(RecvTimeoutError::Disconnected) => break,
            }
        }
        self.stop_session();
    }

    /// Starts, stops or restarts capturing to match the window and what was asked for.
    fn update(&mut self) {
        let Some(window) = self.find_window() else {
            return self.unavailable(Status::NotRunning);
        };
        if window.is_minimized() {
            return self.unavailable(Status::Minimized);
        }

        self.check_session();
        // A failed single capture is reported, not retried. Continuous capture tries again.
        if self.single
            && let Some((reason, _)) = &self.failure
        {
            let status = Status::Failed(reason.clone());
            self.fail_request(status);
        }
        let wanted = if self.single {
            Some(Kind::Single)
        } else {
            self.continuous.map(Kind::Continuous)
        };
        let current = self.session.as_ref().map(|s| (s.window, s.kind));
        if current != wanted.map(|kind| (window, kind)) {
            self.stop_session();
            let may_start = match &self.failure {
                Some((_, when)) => when.elapsed() >= RETRY_AFTER,
                None => true,
            };
            if let Some(kind) = wanted
                && may_start
            {
                self.start_session(window, kind);
            }
        }

        self.set_status(match &self.failure {
            Some((reason, _)) => Status::Failed(reason.clone()),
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
        if self.single {
            self.fail_request(status.clone());
        }
        self.set_status(status);
    }

    fn start_session(&mut self, window: GameWindow, kind: Kind) {
        let messages = self.messages.clone();
        let started = Session::start(window, kind, move || {
            let _ = messages.send(Message::PictureReady);
        });
        self.picture_size = None;
        self.wrong_size_since = None;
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

    /// Ends a session that stopped, gives no picture or missed a change of window size.
    fn check_session(&mut self) {
        // A picture may have arrived just before the session ended.
        self.deliver();
        let Some(session) = &self.session else { return };
        if session.is_finished() {
            let result = self.session.take().map(Session::stop);
            match result {
                Some(Err(reason)) => self.fail(reason),
                _ => self.fail("Windows stopped the capture".to_owned()),
            }
        } else if self.picture_size.is_none() {
            if session.started.elapsed() > FIRST_PICTURE_LIMIT {
                self.stop_session();
                self.fail("Windows gave no picture of the game".to_owned());
            }
        } else if self.picture_size == session.window.picture_size() {
            self.wrong_size_since = None;
        } else if self
            .wrong_size_since
            .get_or_insert_with(Instant::now)
            .elapsed()
            > WRONG_SIZE_LIMIT
        {
            // The library skips the first frame after a resize. If the window then stays still,
            // no other frame comes, but a new session always starts with one.
            self.stop_session();
        }
    }

    fn deliver(&mut self) {
        let Some(session) = &self.session else { return };
        let Some(image) = session.take_picture() else {
            return;
        };
        let requested = session.kind == Kind::Single;
        self.picture_size = Some(image.dimensions());
        self.failure = None;
        if requested {
            self.single = false;
            self.stop_session();
        }
        (self.on_event)(Event::Picture { image, requested });
    }

    fn fail(&mut self, reason: String) {
        self.failure = Some((reason, Instant::now()));
    }

    fn fail_request(&mut self, status: Status) {
        self.single = false;
        (self.on_event)(Event::RequestFailed(status));
    }

    fn set_status(&mut self, status: Status) {
        if self.status.as_ref() != Some(&status) {
            self.status = Some(status.clone());
            (self.on_event)(Event::Status(status));
        }
    }
}
