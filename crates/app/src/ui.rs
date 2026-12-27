//! Drawing code. Decisions about what to show live in `state` and `query`.

use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align2, Color32, ComboBox, DragValue, FontId, Grid, Panel, RichText, Role, ScrollArea,
    Sense, TextBuffer, TextEdit, TextFormat, Ui, ViewportCommand, WidgetInfo, WindowLevel, pos2,
    text::LayoutJob, vec2,
};
use tob_core::{Kind, MAX_WORD_LEN, MIN_WORD_LEN, Word};

use crate::details::{details, kind_name};
use crate::files::{Files, open_folder};
use crate::game::{Game, ScanState};
use crate::hotkey::Hotkey;
use crate::loader::{LoadFailure, Loader};
use crate::log;
use crate::query::{Filters, RepeatRule, Row, Sort};
use crate::settings::{Settings, Store, Window};
use crate::state::{State, UNSURE, View};
use crate::words::{Places, in_or_below};

/// How long the settings must stay the same before they are saved, so that dragging a value does not
/// write the file many times a second.
const SAVE_DELAY: Duration = Duration::from_secs(1);
const ROW_HEIGHT: f32 = 22.0;
/// Width and height of the coloured shape that shows a word's kind.
const MARKER_SIZE: f32 = 9.0;
/// Above the highest score of any word (51 in the current data).
const SCRABBLE_RANGE: RangeInclusive<u32> = 0..=99;

pub struct App {
    state: State,
    /// Where to look for the word files.
    places: Places,
    /// Why the last chosen folder was refused.
    folder_problem: Option<&'static str>,
    /// Whether to ask for the game's folder at the end of this frame.
    choose_folder: bool,
    loader: Option<Loader>,
    game: Game,
    hotkey: Hotkey,
    /// The folder for saved screenshots.
    captures: PathBuf,
    /// Why the captures folder could not be shown.
    open_problem: Option<String>,
    always_on_top: bool,
    focus_letters: bool,
    scroll_to_top: bool,
    store: Store,
    /// Settings that are not saved yet, and since when they have been the same.
    unsaved: Option<(Settings, Instant)>,
    /// Where the window last was while neither minimized nor maximized.
    window: Option<Window>,
}

impl App {
    pub fn new(ctx: &egui::Context, files: Files, store: Store) -> Self {
        let repaint = ctx.clone();
        let game = Game::start(files.captures.clone(), move || repaint.request_repaint());
        let saved = store.saved();
        let hotkey = Hotkey::start(saved.scan_key.as_deref(), game.scan_trigger());
        if let Some(error) = hotkey.error() {
            log::write(error);
        }
        let mut state = State::new();
        state.query.sort = saved.sort;
        state.query.filters = saved.filters.clone();
        let mut app = Self {
            state,
            places: Places {
                only: files.words,
                chosen: saved.words_folder.clone(),
                home: files.home,
                steam: true,
            },
            folder_problem: None,
            choose_folder: false,
            loader: None,
            game,
            hotkey,
            captures: files.captures,
            open_problem: None,
            always_on_top: saved.always_on_top,
            focus_letters: true,
            scroll_to_top: false,
            window: saved.window,
            store,
            unsaved: None,
        };
        app.start_loading(ctx);
        app
    }

    fn start_loading(&mut self, ctx: &egui::Context) {
        self.state.start_loading();
        let ctx = ctx.clone();
        self.loader = Some(Loader::start(self.places.clone(), move || {
            ctx.request_repaint();
        }));
    }

    fn poll_loader(&mut self) {
        if let Some(result) = self.loader.as_ref().and_then(Loader::poll) {
            self.loader = None;
            self.state.finish_loading(result);
        }
    }

    /// Uses a folder the user chose, if the word files are in it.
    fn folder_chosen(&mut self, folder: &Path, ctx: &egui::Context) {
        if in_or_below(folder).is_none() {
            self.folder_problem = Some("The word files are not in that folder. Try another one.");
            return;
        }
        self.folder_problem = None;
        self.places.chosen = Some(folder.to_owned());
        // The user's choice now counts for more than the command line.
        self.places.only = None;
        self.start_loading(ctx);
    }

    fn settings(&self) -> Settings {
        Settings {
            scan_key: Some(self.hotkey.kept().to_owned()),
            always_on_top: self.always_on_top,
            sort: self.state.query.sort,
            filters: self.state.query.filters.clone(),
            words_folder: self.places.chosen.clone(),
            window: self.window,
        }
    }

    fn track_window(&mut self, ctx: &egui::Context) {
        ctx.input(|input| {
            let view = input.viewport();
            let special = [view.minimized, view.maximized, view.fullscreen];
            if let (Some(outer), Some(inner)) = (view.outer_rect, view.inner_rect)
                && !special.contains(&Some(true))
            {
                self.window = Some(Window {
                    x: outer.left(),
                    y: outer.top(),
                    width: inner.width(),
                    height: inner.height(),
                });
            }
        });
    }

    /// Saves changed settings once they have stayed the same for a moment.
    fn save_settings(&mut self, ctx: &egui::Context) {
        let settings = self.settings();
        if settings == *self.store.saved() {
            self.unsaved = None;
            return;
        }
        match &self.unsaved {
            Some((waiting, since)) if *waiting == settings => {
                if since.elapsed() >= SAVE_DELAY {
                    self.store.save(settings);
                    self.unsaved = None;
                    return;
                }
            }
            _ => self.unsaved = Some((settings, Instant::now())),
        }
        ctx.request_repaint_after(SAVE_DELAY);
    }

    /// Shows newly read letters. Works while the window is hidden.
    fn poll_game(&mut self) {
        if let Some(hand) = self.game.take_hand() {
            self.state.set_hand(&hand);
            self.scroll_to_top |= self.state.refresh();
        }
    }

    fn show(&mut self, ui: &mut Ui) {
        self.choose_hotkey(ui);
        let scan = self.game.scan_state();
        Panel::top("controls").show(ui, |ui| {
            ui.add_space(6.0);
            self.letters_row(ui);
            self.unsure_row(ui);
            self.scan_rows(ui, &scan);
            ui.separator();
            self.filter_rows(ui);
            ui.add_space(4.0);
        });
        Panel::top("game").show(ui, |ui| {
            ui.add_space(4.0);
            self.game_rows(ui);
            ui.add_space(4.0);
        });
        // Search before drawing the rest, so the list never lags behind the controls.
        self.scroll_to_top |= self.state.refresh();

        Panel::bottom("status").show(ui, |ui| self.status_row(ui, &scan));
        if let Some(word) = self.state.selected_word() {
            Panel::bottom("details").show(ui, |ui| details_panel(ui, word));
        }
        egui::CentralPanel::default().show(ui, |ui| self.main_area(ui));
    }

    fn letters_row(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            let label = ui.label("Letters");
            let clear_width = 60.0;
            let font = FontId::monospace(20.0);
            let mut layouter = |ui: &Ui, text: &dyn TextBuffer, _wrap_width: f32| {
                let job = letters_layout(ui, text.as_str(), &font);
                ui.fonts_mut(|fonts| fonts.layout_job(job))
            };
            let letters = ui
                .add(
                    TextEdit::singleline(&mut self.state.query.hand)
                        .hint_text("Scan or type your hand")
                        .font(font.clone())
                        .layouter(&mut layouter)
                        .desired_width(ui.available_width() - clear_width),
                )
                .labelled_by(label.id);
            if std::mem::take(&mut self.focus_letters) {
                letters.request_focus();
            }
            let mut edited = letters.changed();
            if ui.button("Clear").clicked() {
                self.state.query.hand.clear();
                letters.request_focus();
                edited = true;
            }
            if edited {
                self.state.hand_edited();
                self.game.letters_edited();
            }
        });
    }

    /// Offers the likely letters for tiles that were not read for certain.
    fn unsure_row(&mut self, ui: &mut Ui) {
        if self.state.unsure().is_empty() {
            return;
        }
        let mut picked = None;
        ui.horizontal_wrapped(|ui| {
            let color = ui.visuals().warn_fg_color;
            for (index, guesses) in self.state.unsure().iter().enumerate() {
                if guesses.is_empty() {
                    ui.colored_label(color, "Unreadable: type over the ?");
                    continue;
                }
                ui.colored_label(color, "Which is it?");
                for &guess in guesses {
                    if ui.button(guess.to_string()).clicked() {
                        picked = Some((index, guess));
                    }
                }
            }
        });
        if let Some((index, letter)) = picked {
            self.state.settle(index, letter);
            self.game.letters_edited();
        }
    }

    fn scan_rows(&mut self, ui: &mut Ui, scan: &ScanState) {
        ui.horizontal_wrapped(|ui| {
            let button = egui::Button::new("Scan");
            if ui.add_enabled(!scan.scanning, button).clicked() {
                self.game.scan();
            }
            if self.hotkey.is_choosing() {
                ui.label("Press the new scan key…");
                if ui.button("Cancel").clicked() {
                    self.hotkey.cancel();
                }
            } else {
                ui.label(format!("Scan key: {}", self.hotkey.name()))
                    .on_hover_text("Works while the game is in front.");
                if ui.button("Change key").clicked() {
                    self.hotkey.choose();
                    ui.memory_mut(|memory| memory.stop_text_input());
                }
            }
        });
        if let Some(error) = self.hotkey.error() {
            ui.colored_label(ui.visuals().error_fg_color, error);
        }
        let (text, is_problem) = scan_text(scan, self.hotkey.name());
        if is_problem {
            ui.colored_label(ui.visuals().warn_fg_color, text);
        } else {
            ui.weak(text);
        }
    }

    /// Takes the next key press while the user is choosing a scan key.
    fn choose_hotkey(&mut self, ui: &Ui) {
        if !self.hotkey.is_choosing() {
            return;
        }
        let mut pressed = None;
        ui.input_mut(|input| {
            input.events.retain(|event| match event {
                egui::Event::Key {
                    key,
                    pressed: down,
                    modifiers,
                    ..
                } => {
                    if *down {
                        pressed = Some((*key, *modifiers));
                    }
                    false
                }
                egui::Event::Text(_) => false,
                _ => true,
            });
        });
        if let Some((key, modifiers)) = pressed {
            self.hotkey.pressed(key, modifiers);
        }
    }

    fn filter_rows(&mut self, ui: &mut Ui) {
        let query = &mut self.state.query;
        ui.horizontal_wrapped(|ui| {
            ui.label("Sort");
            ui.selectable_value(&mut query.sort, Sort::Length, "Length");
            ui.selectable_value(&mut query.sort, Sort::Scrabble, "Score");
            ui.selectable_value(&mut query.sort, Sort::Damage, "Damage");
        });
        let filters = &mut query.filters;
        ui.horizontal_wrapped(|ui| {
            for (shown, kind) in [
                (&mut filters.kinds.tower, Kind::Tower),
                (&mut filters.kinds.harvester, Kind::Harvester),
                (&mut filters.kinds.mods, Kind::Mod),
            ] {
                ui.checkbox(shown, kind_name(kind));
                marker(ui, kind);
            }
        });
        ui.horizontal_wrapped(|ui| {
            let label = ui.label("Min length");
            ui.add(DragValue::new(&mut filters.min_len).range(MIN_WORD_LEN..=MAX_WORD_LEN))
                .labelled_by(label.id);
            let label = ui.label("Must include");
            ui.add(TextEdit::singleline(&mut filters.must_include).desired_width(70.0))
                .labelled_by(label.id);
            ui.checkbox(&mut filters.hide_cursed, "Hide cursed");
        });
        ui.horizontal_wrapped(|ui| {
            ui.label("Level rules");
            ComboBox::from_id_salt("repeats")
                .selected_text(repeat_name(filters.repeats))
                .show_ui(ui, |ui| {
                    for rule in [
                        RepeatRule::Any,
                        RepeatRule::NoRepeats,
                        RepeatRule::MustRepeat,
                    ] {
                        ui.selectable_value(&mut filters.repeats, rule, repeat_name(rule));
                    }
                });
            let label = ui.label("Min score");
            ui.add(DragValue::new(&mut filters.min_scrabble).range(SCRABBLE_RANGE))
                .labelled_by(label.id);
        });
    }

    fn game_rows(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.label(self.game.status_text());
        });
        ui.horizontal_wrapped(|ui| {
            let save = egui::Button::new("Save screenshot");
            if ui.add_enabled(!self.game.is_saving(), save).clicked() {
                self.game.save_screenshot();
            }
            let open = ui.button("Open folder");
            if open
                .on_hover_text("Shows your saved screenshots.")
                .clicked()
            {
                self.open_problem = open_folder(&self.captures).err();
            }
        });
        for problem in [self.open_problem.as_deref(), self.store.error()]
            .into_iter()
            .flatten()
        {
            ui.colored_label(ui.visuals().error_fg_color, problem);
        }
        if let Some(result) = self.game.save_result() {
            match result {
                Ok(message) => ui.label(message),
                Err(message) => ui.colored_label(ui.visuals().error_fg_color, message),
            };
        }
    }

    fn status_row(&mut self, ui: &mut Ui, scan: &ScanState) {
        ui.horizontal(|ui| {
            if self.state.view() != View::Loading && !self.state.words().is_empty() {
                let results = self.state.results();
                let count = if results.shown == results.spellable {
                    format!("{} words", results.shown)
                } else {
                    format!("{} of {} words", results.shown, results.spellable)
                };
                ui.label(format!("{count}, {} letters", self.state.letter_count()));
                if is_old(scan) {
                    ui.colored_label(ui.visuals().warn_fg_color, "(old)");
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .checkbox(&mut self.always_on_top, "Always on top")
                    .changed()
                {
                    let level = if self.always_on_top {
                        WindowLevel::AlwaysOnTop
                    } else {
                        WindowLevel::Normal
                    };
                    ui.ctx()
                        .send_viewport_cmd(ViewportCommand::WindowLevel(level));
                }
            });
        });
    }

    fn main_area(&mut self, ui: &mut Ui) {
        let mut retry = false;
        let mut reset_filters = false;
        match self.state.view() {
            View::Results => return self.results_list(ui),
            View::Loading => message(ui, "Loading words…", |ui| {
                ui.spinner();
            }),
            View::Failed(failure) => {
                let (title, text) = failure_text(failure);
                let problem = self.folder_problem;
                message(ui, title, |ui| {
                    ui.label(text);
                    ui.add_space(8.0);
                    if let Some(problem) = problem {
                        ui.colored_label(ui.visuals().warn_fg_color, problem);
                    }
                    self.choose_folder |= ui.button("Choose the game's folder…").clicked();
                    retry = ui.button("Try again").clicked();
                });
            }
            View::NoLetters => message(ui, "Scan the game, or type your letters.", |_| {}),
            View::NoWords => message(ui, "No words can be spelled with these letters.", |_| {}),
            View::AllFiltered => message(ui, "The filters hide every word.", |ui| {
                reset_filters = ui.button("Reset filters").clicked();
            }),
        }
        if retry {
            self.start_loading(ui.ctx());
        }
        if reset_filters {
            self.state.query.filters = Filters::default();
            // The search runs at the start of the next frame.
            ui.ctx().request_repaint();
        }
    }

    fn results_list(&mut self, ui: &mut Ui) {
        let show_damage = self.state.query.sort == Sort::Damage;
        column_titles(ui, show_damage);

        let mut area = ScrollArea::vertical().auto_shrink(false);
        if std::mem::take(&mut self.scroll_to_top) {
            area = area.vertical_scroll_offset(0.0);
        }
        let mut clicked = None;
        ui.spacing_mut().item_spacing.y = 0.0;
        let rows = &self.state.results().rows;
        area.show_rows(ui, ROW_HEIGHT, rows.len(), |ui, visible| {
            for row in &rows[visible] {
                match *row {
                    Row::Header { len, count } => header_row(ui, len, count),
                    Row::Word(index) => {
                        let word = &self.state.words()[index];
                        let selected = self.state.selected() == Some(index);
                        if word_row(ui, word, selected, show_damage) {
                            clicked = Some(index);
                        }
                    }
                }
            }
        });
        if let Some(index) = clicked {
            self.state.toggle_selected(index);
            // The details panel comes before the list, so it appears in the next frame.
            ui.ctx().request_repaint();
        }
    }
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_loader();
        self.poll_game();
        self.track_window(ctx);
        self.save_settings(ctx);
    }

    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        self.show(ui);
        if std::mem::take(&mut self.choose_folder) {
            // The parent keeps the dialog in front, even with "Always on top".
            let dialog = rfd::FileDialog::new()
                .set_title("Choose the Towers of Babble folder")
                .set_parent(frame);
            if let Some(folder) = dialog.pick_folder() {
                self.folder_chosen(&folder, ui.ctx());
            }
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.store.save(self.settings());
        log::write("Closed.");
    }
}

/// A title and an explanation for the user.
fn failure_text(failure: &LoadFailure) -> (&'static str, &str) {
    match failure {
        LoadFailure::NotFound => (
            "Towers of Babble was not found.",
            "ToBCombos uses the word list that comes with the game. To find the game's folder, \
             right-click the game in Steam and choose Manage > Browse local files. Then choose \
             that folder here.",
        ),
        LoadFailure::Unusable(text) => ("The word list could not be loaded.", text),
    }
}

/// The letters box, with uncertain letters highlighted.
fn letters_layout(ui: &Ui, text: &str, font: &FontId) -> LayoutJob {
    let mut job = LayoutJob {
        break_on_newline: false,
        ..Default::default()
    };
    job.wrap.max_width = f32::INFINITY;
    let normal = TextFormat::simple(font.clone(), ui.visuals().text_color());
    let marked = TextFormat {
        color: ui.visuals().extreme_bg_color,
        background: ui.visuals().warn_fg_color,
        ..normal.clone()
    };
    for part in text.split_inclusive(UNSURE) {
        let plain = part.trim_end_matches(UNSURE);
        job.append(plain, 0.0, normal.clone());
        if plain.len() < part.len() {
            job.append(&part[plain.len()..], 0.0, marked.clone());
        }
    }
    job
}

/// Whether the letters are from before a scan that failed.
fn is_old(scan: &ScanState) -> bool {
    scan.has_read && scan.problem.is_some()
}

/// What scanning is doing, and whether that needs the user's attention.
fn scan_text(scan: &ScanState, key: &str) -> (String, bool) {
    if scan.scanning {
        return ("Scanning…".to_owned(), false);
    }
    if let Some(problem) = &scan.problem {
        let kept = if is_old(scan) {
            ". Showing the last letters."
        } else {
            "."
        };
        return (problem.text() + kept, true);
    }
    (format!("Press Scan or {key} to read your hand."), false)
}

fn repeat_name(rule: RepeatRule) -> &'static str {
    match rule {
        RepeatRule::Any => "Any letters",
        RepeatRule::NoRepeats => "No repeated letter",
        RepeatRule::MustRepeat => "Must repeat a letter",
    }
}

/// The game's own colour for each kind, taken from screenshots.
fn kind_color(kind: Kind) -> Color32 {
    match kind {
        Kind::Tower => Color32::from_rgb(0xFF, 0x8E, 0x16),
        Kind::Harvester => Color32::from_rgb(0xB3, 0xD2, 0x1C),
        Kind::Mod => Color32::from_rgb(0xCD, 0x18, 0x63),
    }
}

/// Draws a kind's shape as the game does: a dot for mods and a square for the rest.
fn paint_marker(painter: &egui::Painter, center: egui::Pos2, kind: Kind) {
    let color = kind_color(kind);
    if kind == Kind::Mod {
        painter.circle_filled(center, MARKER_SIZE / 2.0, color);
    } else {
        let square = egui::Rect::from_center_size(center, egui::Vec2::splat(MARKER_SIZE));
        painter.rect_filled(square, 0.0, color);
    }
}

/// A kind's shape as its own item in a row.
fn marker(ui: &mut Ui, kind: Kind) {
    let (rect, _) = ui.allocate_exact_size(egui::Vec2::splat(MARKER_SIZE), Sense::hover());
    paint_marker(ui.painter(), rect.center(), kind);
}

fn message(ui: &mut Ui, text: &str, extra: impl FnOnce(&mut Ui)) {
    ui.vertical_centered(|ui| {
        ui.add_space(40.0);
        ui.label(RichText::new(text).size(16.0));
        ui.add_space(8.0);
        extra(ui);
    });
}

/// Column positions, measured from the edges of the list.
struct Columns {
    word: f32,
    len: f32,
    score: f32,
    damage: f32,
    kind: f32,
}

impl Columns {
    fn new(rect: egui::Rect) -> Self {
        // Leaves room for the scroll bar.
        let right = rect.right() - 12.0;
        Self {
            word: rect.left() + 6.0,
            len: right - 170.0,
            score: right - 120.0,
            damage: right - 70.0,
            kind: right,
        }
    }
}

fn column_titles(ui: &mut Ui, show_damage: bool) {
    let size = vec2(ui.available_width(), ROW_HEIGHT);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let columns = Columns::new(rect);
    let color = ui.visuals().weak_text_color();
    let title = |x: f32, align: Align2, text: &str| {
        let font = FontId::proportional(12.0);
        ui.painter()
            .text(pos2(x, rect.center().y), align, text, font, color);
    };
    title(columns.word, Align2::LEFT_CENTER, "Word");
    title(columns.len, Align2::RIGHT_CENTER, "Length");
    title(columns.score, Align2::RIGHT_CENTER, "Score");
    if show_damage {
        title(columns.damage, Align2::RIGHT_CENTER, "Damage");
    }
    title(columns.kind, Align2::RIGHT_CENTER, "Kind");
}

fn header_row(ui: &mut Ui, len: usize, count: usize) {
    let size = vec2(ui.available_width(), ROW_HEIGHT);
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    let text = format!("{len} letters ({count})");
    response.widget_info(|| WidgetInfo::labeled(Role::Label, true, &text));
    ui.painter()
        .rect_filled(rect, 2.0, ui.visuals().faint_bg_color);
    ui.painter().text(
        pos2(Columns::new(rect).word, rect.center().y),
        Align2::LEFT_CENTER,
        &text,
        FontId::proportional(13.0),
        ui.visuals().strong_text_color(),
    );
}

/// Draws one word. Returns whether it was clicked.
fn word_row(ui: &mut Ui, word: &Word, selected: bool, show_damage: bool) -> bool {
    let unit = &word.unit;
    let size = vec2(ui.available_width(), ROW_HEIGHT);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| {
        let cursed = if word.cursed { ", cursed" } else { "" };
        let label = format!("{}, {}{cursed}", unit.word, kind_name(unit.kind));
        WidgetInfo::selected(Role::Button, true, selected, label)
    });

    let visuals = ui.visuals();
    let painter = ui.painter();
    if selected {
        painter.rect_filled(rect, 2.0, visuals.selection.bg_fill);
    } else if response.hovered() || response.has_focus() {
        painter.rect_filled(rect, 2.0, visuals.widgets.hovered.weak_bg_fill);
    }
    let color = if selected {
        visuals.selection.stroke.color
    } else {
        visuals.text_color()
    };
    let columns = Columns::new(rect);
    let text = |x: f32, align: Align2, text: String, size: f32, color: Color32| {
        painter.text(
            pos2(x, rect.center().y),
            align,
            text,
            FontId::proportional(size),
            color,
        )
    };

    let drawn = text(
        columns.word,
        Align2::LEFT_CENTER,
        unit.word.clone(),
        15.0,
        color,
    );
    let marker_x = drawn.right() + 6.0 + MARKER_SIZE / 2.0;
    paint_marker(painter, pos2(marker_x, rect.center().y), unit.kind);
    if word.cursed {
        let tag = if selected {
            color
        } else {
            visuals.error_fg_color
        };
        text(
            marker_x + MARKER_SIZE / 2.0 + 6.0,
            Align2::LEFT_CENTER,
            "cursed".to_owned(),
            11.0,
            tag,
        );
    }
    let right = |x: f32, value: String| text(x, Align2::RIGHT_CENTER, value, 13.0, color);
    right(columns.len, unit.word.len().to_string());
    right(columns.score, unit.scrabble.to_string());
    if show_damage {
        let damage = unit.damage.map_or("-".to_owned(), |d| d.to_string());
        right(columns.damage, damage);
    }
    right(columns.kind, kind_name(unit.kind).to_owned());
    response.clicked()
}

fn details_panel(ui: &mut Ui, word: &Word) {
    ui.horizontal(|ui| {
        ui.heading(&word.unit.word);
        marker(ui, word.unit.kind);
        ui.weak(kind_name(word.unit.kind));
        if word.cursed {
            ui.colored_label(ui.visuals().error_fg_color, "cursed");
        }
    });
    // Two name-and-value pairs per line keep the panel short.
    Grid::new("details")
        .num_columns(4)
        .spacing([12.0, 2.0])
        .show(ui, |ui| {
            for pair in details(&word.unit).chunks(2) {
                for (name, value) in pair {
                    ui.weak(name);
                    ui.label(value);
                }
                ui.end_row();
            }
        });
    ui.add_space(4.0);
}

#[cfg(test)]
mod tests {
    use tob_capture::{Event, Status};

    use super::*;
    use crate::scan::Problem;
    use crate::scan::tests::hand;
    use crate::state::tests::ready;

    fn app(hand: &str) -> App {
        App {
            state: ready(hand),
            places: Places::default(),
            folder_problem: None,
            choose_folder: false,
            loader: None,
            game: Game::default(),
            hotkey: Hotkey::default(),
            captures: PathBuf::new(),
            open_problem: None,
            always_on_top: false,
            focus_letters: true,
            scroll_to_top: false,
            store: Store::default(),
            unsaved: None,
            window: None,
        }
    }

    /// Runs one frame without a window.
    fn run(ctx: &egui::Context, app: &mut App, events: Vec<egui::Event>) -> egui::FullOutput {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                vec2(440.0, 680.0),
            )),
            events,
            ..Default::default()
        };
        app.poll_game();
        let mut output = ctx.run_ui(input, |ui| app.show(ui));
        // There is no graphics card to send these to.
        output.textures_delta.clear();
        output
    }

    /// Times one frame, including turning shapes into triangles.
    fn frame(ctx: &egui::Context, app: &mut App, events: Vec<egui::Event>) -> Duration {
        let start = Instant::now();
        let output = run(ctx, app, events);
        let shapes = ctx.tessellate(output.shapes, output.pixels_per_point);
        std::hint::black_box(shapes);
        start.elapsed()
    }

    /// Every piece of text drawn, with where it is.
    fn texts(output: &egui::FullOutput) -> Vec<(String, egui::Rect)> {
        output
            .shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                egui::Shape::Text(text) => {
                    Some((text.galley.text().to_owned(), text.visual_bounding_rect()))
                }
                _ => None,
            })
            .collect()
    }

    /// Clicks the first text equal to `label` and returns the output of the release frame.
    fn click(ctx: &egui::Context, app: &mut App, label: &str) -> egui::FullOutput {
        let drawn = texts(&run(ctx, app, vec![]));
        let (_, rect) = drawn
            .iter()
            .find(|(text, _)| text == label)
            .unwrap_or_else(|| panic!("{label:?} is not in {drawn:?}"));
        let pos = rect.center();
        let button = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        run(ctx, app, vec![egui::Event::PointerMoved(pos)]);
        run(ctx, app, vec![button(true)]);
        run(ctx, app, vec![button(false)])
    }

    fn has_text(output: &egui::FullOutput, wanted: &str) -> bool {
        texts(output).iter().any(|(text, _)| text == wanted)
    }

    #[test]
    fn typing_in_the_window_updates_the_results() {
        let ctx = egui::Context::default();
        let mut app = app("");
        run(&ctx, &mut app, vec![]);
        let output = run(&ctx, &mut app, vec![egui::Event::Text("retains".into())]);
        assert_eq!(app.state.query.hand, "retains");
        assert!(has_text(&output, "283 words, 7 letters"));
    }

    #[test]
    fn always_on_top_can_be_turned_on_and_off() {
        let ctx = egui::Context::default();
        let mut app = app("");
        for level in [WindowLevel::AlwaysOnTop, WindowLevel::Normal] {
            let output = click(&ctx, &mut app, "Always on top");
            let commands = &output.viewport_output[&egui::ViewportId::ROOT].commands;
            assert!(commands.contains(&ViewportCommand::WindowLevel(level)));
        }
    }

    #[test]
    fn clicking_a_word_shows_its_details() {
        let ctx = egui::Context::default();
        let mut app = app("retains");
        click(&ctx, &mut app, "nastier");
        assert!(has_text(&run(&ctx, &mut app, vec![]), "Budget"));
    }

    #[test]
    fn each_kind_has_its_own_marker() {
        let ctx = egui::Context::default();
        let mut app = app("");
        let count = |output: &egui::FullOutput, kind| {
            let color = kind_color(kind);
            let shapes = output.shapes.iter();
            shapes
                .filter(|clipped| match &clipped.shape {
                    egui::Shape::Circle(dot) => kind == Kind::Mod && dot.fill == color,
                    egui::Shape::Rect(square) => kind != Kind::Mod && square.fill == color,
                    _ => false,
                })
                .count()
        };
        run(&ctx, &mut app, vec![]);
        let empty = run(&ctx, &mut app, vec![]);
        for kind in [Kind::Tower, Kind::Harvester, Kind::Mod] {
            assert_eq!(count(&empty, kind), 1, "{kind:?} filter");
        }
        for kind in [Kind::Tower, Kind::Harvester, Kind::Mod] {
            app.state.query.hand = "retains".to_owned();
            let kinds = &mut app.state.query.filters.kinds;
            kinds.tower = kind == Kind::Tower;
            kinds.harvester = kind == Kind::Harvester;
            kinds.mods = kind == Kind::Mod;
            let output = run(&ctx, &mut app, vec![]);
            for other in [Kind::Tower, Kind::Harvester, Kind::Mod] {
                let marked = count(&output, other) > 1;
                assert_eq!(marked, other == kind, "{other:?} while showing {kind:?}");
            }
        }
    }

    #[test]
    fn cursed_words_are_marked() {
        let ctx = egui::Context::default();
        let mut app = app("goon");
        assert!(has_text(&run(&ctx, &mut app, vec![]), "cursed"));
    }

    #[test]
    fn hidden_results_offer_a_filter_reset() {
        let ctx = egui::Context::default();
        let mut app = app("retains");
        app.state.query.filters.min_len = 8;
        click(&ctx, &mut app, "Reset filters");
        assert!(has_text(
            &run(&ctx, &mut app, vec![]),
            "283 words, 7 letters"
        ));
    }

    #[test]
    fn a_failed_load_shows_the_reason_and_can_be_retried() {
        let ctx = egui::Context::default();
        let mut app = app("");
        app.start_loading(&ctx);
        assert!(has_text(&run(&ctx, &mut app, vec![]), "Loading words…"));

        app.loader = None;
        app.state
            .finish_loading(Err(LoadFailure::Unusable("bad file".to_owned())));
        assert!(has_text(&run(&ctx, &mut app, vec![]), "bad file"));
        click(&ctx, &mut app, "Try again");
        assert!(app.loader.is_some());
        assert_eq!(app.state.view(), View::Loading);
    }

    #[test]
    fn a_missing_game_offers_a_folder_to_choose() {
        let ctx = egui::Context::default();
        let mut app = app("");
        app.state.finish_loading(Err(LoadFailure::NotFound));
        click(&ctx, &mut app, "Choose the game's folder…");
        assert!(std::mem::take(&mut app.choose_folder));

        app.folder_chosen(Path::new("no-such-folder"), &ctx);
        let refused = "The word files are not in that folder. Try another one.";
        assert!(has_text(&run(&ctx, &mut app, vec![]), refused));
        assert_eq!(app.settings().words_folder, None);

        // The repo's root folder has copies of the files.
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        app.folder_chosen(&root, &ctx);
        assert_eq!(app.state.view(), View::Loading);
        assert_eq!(app.settings().words_folder, Some(root));
    }

    #[test]
    fn settings_are_saved_only_after_a_pause() {
        let ctx = egui::Context::default();
        let mut app = app("");
        app.store.save(app.settings());
        app.state.query.filters.min_len = 7;
        app.save_settings(&ctx);
        app.save_settings(&ctx);
        assert_eq!(app.store.saved().filters.min_len, 3);

        let (_, since) = app.unsaved.as_mut().unwrap();
        *since = Instant::now().checked_sub(SAVE_DELAY).unwrap();
        app.save_settings(&ctx);
        assert_eq!(app.store.saved().filters.min_len, 7);
        assert!(app.unsaved.is_none());
    }

    #[test]
    fn the_game_status_and_a_failed_save_are_shown() {
        let ctx = egui::Context::default();
        let mut app = app("");
        app.game.receive(Event::Status(Status::NotRunning));
        assert!(has_text(&run(&ctx, &mut app, vec![]), "Game not running"));

        click(&ctx, &mut app, "Save screenshot");
        assert!(app.game.is_saving());
        app.game.receive(Event::RequestFailed(Status::NotRunning));
        let output = run(&ctx, &mut app, vec![]);
        assert!(has_text(
            &output,
            "No screenshot saved: The game is not running"
        ));
        assert!(!app.game.is_saving());
    }

    #[test]
    fn a_scan_fills_in_the_letters() {
        let ctx = egui::Context::default();
        let mut app = app("dog");
        run(&ctx, &mut app, vec![]);
        click(&ctx, &mut app, "Scan");
        assert!(has_text(&run(&ctx, &mut app, vec![]), "Scanning…"));
        app.game.finish_scan(Ok(hand("RETAINS")));
        let output = run(&ctx, &mut app, vec![]);
        assert_eq!(app.state.query.hand, "RETAINS");
        assert!(has_text(&output, "283 words, 7 letters"));
    }

    #[test]
    fn a_failed_scan_keeps_the_letters_and_marks_them_old() {
        let ctx = egui::Context::default();
        let mut app = app("");
        for result in [Ok(hand("RETAINS")), Err(Problem::NoRack)] {
            run(&ctx, &mut app, vec![]);
            click(&ctx, &mut app, "Scan");
            app.game.finish_scan(result);
        }
        let output = run(&ctx, &mut app, vec![]);
        assert_eq!(app.state.query.hand, "RETAINS");
        assert!(has_text(
            &output,
            "No rack on screen. Showing the last letters."
        ));
        assert!(has_text(&output, "(old)"));
    }

    #[test]
    fn an_uncertain_letter_is_settled_with_one_click() {
        let ctx = egui::Context::default();
        let mut app = app("");
        run(&ctx, &mut app, vec![]);
        click(&ctx, &mut app, "Scan");
        app.game.finish_scan(Ok(hand("C?T")));
        assert!(has_text(&run(&ctx, &mut app, vec![]), "Which is it?"));
        // Settling a letter is an edit, so it cancels a scan that is under way.
        click(&ctx, &mut app, "Scan");
        click(&ctx, &mut app, "O");
        app.game.finish_scan(Ok(hand("DOG")));
        run(&ctx, &mut app, vec![]);
        assert_eq!(app.state.query.hand, "COT");
    }

    #[test]
    fn a_new_scan_key_can_be_pressed() {
        let ctx = egui::Context::default();
        let mut app = app("");
        run(&ctx, &mut app, vec![]);
        click(&ctx, &mut app, "Change key");
        let key = egui::Event::Key {
            key: egui::Key::F9,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::CTRL,
        };
        run(&ctx, &mut app, vec![key]);
        let text = "Press Scan or Ctrl+F9 to read your hand.";
        assert!(has_text(&run(&ctx, &mut app, vec![]), text));
        assert!(has_text(&run(&ctx, &mut app, vec![]), "Scan key: Ctrl+F9"));
        assert_eq!(app.state.query.hand, "");
    }

    /// Run with `cargo test --release -p tob-app -- --ignored --nocapture`.
    #[test]
    #[ignore = "a measurement, not a check"]
    fn frame_times() {
        const EVERY_LETTER: &str = "abcdefghijklmnopqrstuvwxyzaeiourstl";
        let report = |name: &str, mut times: Vec<Duration>| {
            times.sort();
            let (median, worst) = (times[times.len() / 2], times[times.len() - 1]);
            println!("{name}: median {median:.2?}, worst {worst:.2?}");
        };
        for sort in [Sort::Length, Sort::Scrabble, Sort::Damage] {
            let ctx = egui::Context::default();
            let mut app = app("");
            app.state.query.sort = sort;
            for _ in 0..5 {
                frame(&ctx, &mut app, vec![]);
            }
            let typing = EVERY_LETTER
                .chars()
                .map(|c| frame(&ctx, &mut app, vec![egui::Event::Text(c.into())]))
                .collect();
            report(&format!("{sort:?}, typing"), typing);
            println!("  {} words listed", app.state.results().shown);

            let scrolling = (0..300)
                .map(|_| {
                    let wheel = egui::Event::MouseWheel {
                        unit: egui::MouseWheelUnit::Point,
                        delta: vec2(0.0, -400.0),
                        phase: egui::TouchPhase::Move,
                        source: egui::MouseWheelSource::Wheel,
                        modifiers: egui::Modifiers::NONE,
                    };
                    let pointer = egui::Event::PointerMoved(pos2(200.0, 400.0));
                    frame(&ctx, &mut app, vec![pointer, wheel])
                })
                .collect();
            report(&format!("{sort:?}, scrolling"), scrolling);
        }
    }
}
