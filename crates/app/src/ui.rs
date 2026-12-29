//! Drawing code. Decisions about what to show live in `state` and `query`.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align, Align2, Color32, ComboBox, CursorIcon, DragValue, Frame, Layout, Margin, Painter,
    Panel, PopupCloseBehavior, Pos2, Rect, Response, RichText, Role, ScrollArea, Sense, Stroke,
    StrokeKind, TextEdit, TextFormat, Ui, Vec2, ViewportCommand, WidgetInfo, WindowLevel,
    collapsing_header::CollapsingState, containers::menu::MenuButton, pos2, text::LayoutJob, vec2,
};
use tob_core::{
    Combo, ComboOrder, Effect, Kind, LetterCounts, MAX_COMBO_LETTERS, MAX_WORD_LEN, MIN_WORD_LEN,
    Resource, Unit, Word,
};

use crate::board::ModPlace;
use crate::combos::{self, Progress};
use crate::details::{Trait, details, effect_name, effects, kind_name, summary};
use crate::files::{Files, open_folder};
use crate::game::{Game, ScanState};
use crate::hotkey::Hotkey;
use crate::loader::{LoadFailure, Loader};
use crate::log;
use crate::query::{Filters, Group, LetterRule, MAX_SCRABBLE, Pattern, RepeatRule, Row, Sort};
use crate::settings::{Settings, Store, Window};
use crate::state::{MatchingMods, State, Tab, View};
use crate::theme::{
    self, AMBER, BODY, CONTROL, CORAL, CREAM, EDGE, GOOD, HERO, INK, LINE, MUTED, RAISED, SMALL,
    SURFACE, TEXT, TITLE, WORD, bold, entrance, regular,
};
use crate::widgets::{
    Art, HandLook, MARKER_SIZE, chip, filters_button, hand_field, paint_marker, paint_tile,
    primary_button, quiet_button, scan_button, tab, tile_art, word_tiles,
};
use crate::words::{Places, in_or_below};

/// How long the settings must stay the same before they are saved, so that dragging a value does not
/// write the file many times a second.
const SAVE_DELAY: Duration = Duration::from_secs(1);
/// From this width, the filters and the word's stats are in a panel at the side.
const WIDE: f32 = 760.0;
/// Room for the longest choice of order. With less, it is shortened.
const SORT_WIDTH: f32 = 200.0;
/// Height of the line above the list, with the number of words and their order.
const SLIM: f32 = 24.0;
/// Room for the game's status, next to the Scan button.
const STATUS_WIDTH: f32 = 130.0;
const ROW_HEIGHT: f32 = 28.0;
/// Height of a row that also says which letters are missing, on a second line.
const TALL_ROW_HEIGHT: f32 = 40.0;
/// The width of the most buttons that a word's details can have next to each other.
const THREE_BUTTONS: f32 = 270.0;
/// From this width, there is room for the full names of all tabs.
const FULL_TAB_NAMES: f32 = 400.0;
const HEADING_HEIGHT: f32 = 36.0;
/// Room for "No mods noted" and "Remove" after a building's name.
const NOTE_AND_REMOVE: f32 = 170.0;
/// The label of the menu.
const MORE: &str = "•••";
const DAMAGE_NOTE: &str = "Damage per second leaves out crits and other abilities.";
/// How much higher the first word is, which is drawn larger.
const BEST_EXTRA: f32 = 18.0;
/// How many seconds the name of a saved screenshot is shown.
const NOTICE_TIME: f64 = 6.0;
/// For things that have not happened yet, so that nothing moves on their account.
const LONG_AGO: f64 = f64::NEG_INFINITY;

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
    focus_look_up: bool,
    scroll_to_top: bool,
    /// Whether to scroll to the selected word, which its details may have covered.
    show_selected: bool,
    /// The combo to scroll to, for the same reason, and for how many more frames. The details only
    /// have their full height in the second one.
    show_combo: Option<(usize, u8)>,
    filters_open: bool,
    /// The word the pointer or the keyboard focus is on.
    hovered: Option<usize>,
    /// The letters to pick out in the hand while the pointer is on a matching mod.
    mod_letters: Option<String>,
    /// When the last scan's letters arrived, in egui's time.
    hand_since: f64,
    /// When the list was last put in another order.
    list_since: f64,
    selected_since: f64,
    /// The last screenshot's message and when it was first shown.
    saved: Option<(String, f64)>,
    store: Store,
    /// Settings that are not saved yet, and since when they have been the same.
    unsaved: Option<(Settings, Instant)>,
    /// Where the window last was while neither minimized nor maximized.
    window: Option<Window>,
}

impl App {
    pub fn new(ctx: &egui::Context, files: Files, store: Store) -> Self {
        theme::apply(ctx, theme::motion_wanted());
        let repaint = ctx.clone();
        let game = Game::start(files.captures.clone(), move || repaint.request_repaint());
        let saved = store.saved();
        let hotkey = Hotkey::start(saved.scan_key.as_deref(), game.scan_trigger());
        if let Some(error) = hotkey.error() {
            log::write(error);
        }
        let mut state = State::new();
        state.query.sort = saved.sort;
        state.combo_order = saved.combo_order;
        state.query.filters = saved.filters.clone();
        state.restore_board(saved.board.clone());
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
            focus_look_up: false,
            scroll_to_top: false,
            show_selected: false,
            show_combo: None,
            filters_open: false,
            hovered: None,
            mod_letters: None,
            hand_since: LONG_AGO,
            list_since: LONG_AGO,
            selected_since: LONG_AGO,
            saved: None,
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
            combo_order: self.state.combo_order,
            filters: self.state.query.filters.clone(),
            words_folder: self.places.chosen.clone(),
            window: self.window,
            board: self.state.board().clone(),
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
    fn poll_game(&mut self, ctx: &egui::Context) {
        if let Some(hand) = self.game.take_hand() {
            self.state.set_hand(&hand);
            self.hand_since = ctx.input(|input| input.time);
            self.hand_listed_anew(self.hand_since);
            self.refresh();
        }
    }

    /// Searches again if the hand or the filters changed. Returns whether they did.
    fn refresh(&mut self) -> bool {
        let changed = self.state.refresh();
        // The words looked up are the same for any hand.
        self.scroll_to_top |= changed && self.state.tab != Tab::LookUp;
        changed
    }

    /// Lets the list come in again for another hand, if it depends on the hand.
    fn hand_listed_anew(&mut self, now: f64) {
        if self.state.tab != Tab::LookUp {
            self.list_since = now;
        }
    }

    fn show(&mut self, ui: &mut Ui) {
        self.choose_hotkey(ui);
        let scan = self.game.scan_state();
        let wide = ui.available_width() >= WIDE;

        Panel::top("hand")
            .frame(panel_frame(SURFACE, 12))
            .show(ui, |ui| self.hand_panel(ui, &scan, wide));
        let picked_out = self.mod_letters.take();
        // Search before drawing the rest, so the list never lags behind the letters.
        self.refresh();
        self.prepare(ui);

        let notices = self.notices(ui);
        if !notices.is_empty() {
            Panel::bottom("notices")
                .frame(panel_frame(SURFACE, 8))
                .show(ui, |ui| {
                    for (text, color) in notices {
                        ui.colored_label(color, text);
                    }
                });
        }
        if wide {
            let width = (ui.available_width() * 0.32).clamp(300.0, 400.0);
            Panel::right("side")
                .exact_size(width)
                .resizable(false)
                .frame(panel_frame(SURFACE, 14))
                .show(ui, |ui| self.side_panel(ui));
        }
        let ready = !self.state.words().is_empty();
        if ready {
            // The filters scroll, so that some of the list stays in view to show what they do.
            let filters_height = (ui.available_height() * 0.5).max(80.0);
            Panel::top("controls")
                .show_separator_line(false)
                .frame(panel_frame(INK, 6))
                .show(ui, |ui| {
                    self.controls(ui, &scan, (!wide).then_some(filters_height))
                });
            if self.refresh() {
                // The number of words was drawn before the filters were.
                ui.ctx().request_repaint();
            }
            self.prepare(ui);
        }
        if !wide && self.state.selected_word().is_some() {
            // Leaves some of the list in view.
            let max_height = (ui.available_height() * 0.66 - 24.0).max(60.0);
            Panel::bottom("details")
                .frame(panel_frame(SURFACE, 12))
                .show(ui, |ui| {
                    ScrollArea::vertical()
                        .max_height(max_height)
                        .min_scrolled_height(max_height)
                        .show(ui, |ui| self.word_details(ui));
                });
        }
        let frame = Frame::new().fill(INK);
        egui::CentralPanel::default()
            .frame(frame)
            .show(ui, |ui| self.main_area(ui));
        if self.mod_letters != picked_out {
            // The hand comes before the mods, so it changes in the next frame.
            ui.ctx().request_repaint();
        }
    }

    /// Finds what the current tab shows, apart from the words.
    fn prepare(&mut self, ui: &Ui) {
        let ctx = ui.ctx().clone();
        if self.state.prepare(move || ctx.request_repaint()) {
            self.scroll_to_top = true;
            // What is above the list may have been drawn before this.
            ui.ctx().request_repaint();
        }
    }

    /// The letters and how to get them. This is what the rest of the window depends on.
    fn hand_panel(&mut self, ui: &mut Ui, scan: &ScanState, wide: bool) {
        if wide {
            // The buttons go first, from the right, and the letters get the space that is left.
            let height = 56.0;
            ui.allocate_ui_with_layout(
                vec2(ui.available_width(), height),
                Layout::right_to_left(Align::Center),
                |ui| {
                    ui.set_min_height(height);
                    self.more_menu(ui);
                    self.clear_button(ui);
                    self.hand_status(ui, STATUS_WIDTH);
                    self.scan_button(ui, scan);
                    ui.add_space(4.0);
                    ui.allocate_ui_with_layout(
                        vec2(ui.available_width(), height),
                        Layout::top_down(Align::Min),
                        |ui| self.letters(ui, scan),
                    );
                },
            );
        } else {
            self.letters(ui, scan);
            ui.horizontal(|ui| {
                self.scan_button(ui, scan);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    self.more_menu(ui);
                    self.clear_button(ui);
                    self.hand_status(ui, ui.available_width());
                });
            });
        }
        self.unsure_row(ui);
        self.undo_row(ui);
        self.mod_question(ui);
        self.key_row(ui);
        if let Some(problem) = scan_problem(scan) {
            ui.colored_label(CORAL, problem);
        }
    }

    fn letters(&mut self, ui: &mut Ui, scan: &ScanState) {
        // The word under the pointer, or else the selected one, is picked out in the hand.
        let words = self.state.words();
        let word = self.hovered.or(self.state.selected());
        let word = word.and_then(|index| words.get(index));
        let word = word.map(|word| word.unit.word.clone());
        let word = self.mod_letters.clone().or(word);
        let look = HandLook {
            word: word.as_deref(),
            scanning: scan.scanning,
            since: self.hand_since,
        };
        let letters = hand_field(ui, &mut self.state.query.hand, &look);
        // For screen readers. The letters speak for themselves.
        ui.ctx()
            .accesskit_node_builder(letters.id, |node| node.set_label("Your hand"));
        if std::mem::take(&mut self.focus_letters) {
            letters.request_focus();
        }
        if letters.changed() {
            self.letters_edited();
        }
    }

    fn letters_edited(&mut self) {
        self.state.hand_edited();
        self.game.letters_edited();
    }

    fn clear_button(&mut self, ui: &mut Ui) {
        if !self.state.query.hand.is_empty() && quiet_button(ui, "Clear").clicked() {
            self.state.query.hand.clear();
            self.focus_letters = true;
            self.letters_edited();
            ui.ctx().request_repaint();
        }
    }

    fn scan_button(&mut self, ui: &mut Ui, scan: &ScanState) {
        let button = scan_button(ui, !scan.scanning, self.hotkey.name());
        let hint = format!(
            "{} works while the game is in front, too.",
            self.hotkey.name()
        );
        if button.on_hover_text(hint).clicked() {
            self.game.scan();
        }
    }

    /// Shown while a scan key is being chosen, or if it cannot be used.
    fn key_row(&mut self, ui: &mut Ui) {
        if self.hotkey.is_choosing() {
            ui.horizontal(|ui| {
                ui.colored_label(AMBER, "Press the new scan key…");
                if quiet_button(ui, "Cancel").clicked() {
                    self.hotkey.cancel();
                }
            });
        } else if let Some(problem) = self.hotkey.error().map(str::to_owned) {
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(CORAL, problem);
                if quiet_button(ui, "Change key").clicked() {
                    self.choose_key(ui);
                }
            });
        }
    }

    fn choose_key(&mut self, ui: &Ui) {
        self.hotkey.choose();
        ui.memory_mut(|memory| memory.stop_text_input());
        ui.ctx().request_repaint();
    }

    /// Things that are rarely needed.
    fn more_menu(&mut self, ui: &mut Ui) {
        let button = egui::Button::new(RichText::new(MORE).color(MUTED))
            .fill(Color32::TRANSPARENT)
            .min_size(vec2(CONTROL, CONTROL));
        ui.spacing_mut().button_padding.x = 6.0;
        let (menu, _) = MenuButton::from_button(button).ui(ui, |ui| {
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
            if ui.button("Change scan key").clicked() {
                self.choose_key(ui);
            }
            ui.separator();
            let save = egui::Button::new("Save screenshot");
            if ui.add_enabled(!self.game.is_saving(), save).clicked() {
                self.game.save_screenshot();
            }
            if ui.button("Open screenshots folder").clicked() {
                self.open_problem = open_folder(&self.captures).err();
            }
        });
        menu.widget_info(|| WidgetInfo::labeled(Role::Button, true, "More"));
        menu.on_hover_text("Always on top, scan key and screenshots");
    }

    /// Whether the game can be scanned, and below it how many letters there are.
    fn hand_status(&self, ui: &mut Ui, width: f32) {
        const LINE_HEIGHT: f32 = 16.0;
        let count = self.state.letter_count();
        let lines = if count > 0 { 2.0 } else { 1.0 };
        let size = vec2(width, lines * LINE_HEIGHT);
        ui.allocate_ui_with_layout(size, Layout::top_down(Align::Min), |ui| {
            ui.set_width(width);
            ui.spacing_mut().interact_size.y = LINE_HEIGHT;
            ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
            ui.horizontal(|ui| self.game_status(ui));
            if count > 0 {
                let plural = if count == 1 { "" } else { "s" };
                let text = format!("{count} letter{plural}");
                ui.label(RichText::new(text).size(SMALL).color(MUTED));
            }
        });
    }

    fn game_status(&self, ui: &mut Ui) {
        let (found, text) = (self.game.is_found(), self.game.status_text());
        let color = if found { GOOD } else { MUTED };
        let (dot, _) = ui.allocate_exact_size(vec2(8.0, 8.0), Sense::hover());
        if found {
            ui.painter().circle_filled(dot.center(), 4.0, color);
        } else {
            let edge = Stroke::new(1.5, color);
            ui.painter().circle_stroke(dot.center(), 3.0, edge);
        }
        let text = RichText::new(text).size(SMALL).color(MUTED);
        ui.add(egui::Label::new(text).truncate());
    }

    /// Offers the likely letters for tiles that were not read for certain.
    fn unsure_row(&mut self, ui: &mut Ui) {
        if self.state.unsure().is_empty() {
            return;
        }
        let mut picked = None;
        ui.horizontal_wrapped(|ui| {
            for (index, guesses) in self.state.unsure().iter().enumerate() {
                if guesses.is_empty() {
                    ui.colored_label(CORAL, "Unreadable: type over the ?");
                    continue;
                }
                ui.colored_label(CORAL, "Which is it?");
                for &guess in guesses {
                    let letter = RichText::new(guess.to_string()).font(bold(WORD));
                    if ui.button(letter).clicked() {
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

    /// Offers to take back the last change. One of only the board is offered where the board is
    /// changed.
    fn undo_row(&mut self, ui: &mut Ui) {
        let on_board = matches!(self.state.tab, Tab::LookUp | Tab::Board);
        if !on_board && self.state.last_played().is_none() {
            return;
        }
        let Some(text) = self.state.last_step().map(str::to_owned) else {
            return;
        };
        let mut undo = false;
        ui.horizontal(|ui| {
            ui.weak(text);
            undo = quiet_button(ui, "Undo").clicked();
        });
        if undo {
            if self.state.undo() {
                self.hand_replaced(ui);
            }
            ui.ctx().request_repaint();
        }
    }

    /// Asks which building the mod just added is on.
    fn mod_question(&mut self, ui: &mut Ui) {
        let Some(word) = self.state.asked_mod() else {
            return;
        };
        let mut answer = None;
        ui.horizontal(|ui| {
            let text = format!("Which building is {} on?", word.to_uppercase());
            ui.colored_label(AMBER, text);
            let skip = quiet_button(ui, "Skip");
            let hint = "Keeps it under \"Not placed\" on My board.";
            if skip.on_hover_text(hint).clicked() {
                answer = Some(None);
            }
        });
        let board = self.state.board();
        // Two lines. The rest scrolls, so that the list keeps its place.
        let height = 2.0 * CONTROL + ui.spacing().item_spacing.y;
        ScrollArea::vertical()
            .id_salt("which building")
            .max_height(height)
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    // The newest is the likeliest.
                    for index in (0..board.buildings.len()).rev() {
                        let button = ui.button(board.name(index));
                        let mods = &board.buildings[index].mods;
                        let button = match mods.is_empty() {
                            true => button,
                            false => button.on_hover_text(mods.join(", ")),
                        };
                        if button.clicked() {
                            answer = Some(Some(index));
                        }
                    }
                });
            });
        if let Some(building) = answer {
            self.state.answer(building);
            ui.ctx().request_repaint();
        }
    }

    /// Call after a word's letters were taken out of the hand or put back.
    fn hand_replaced(&mut self, ui: &Ui) {
        // A scan under way would overwrite it.
        self.game.letters_edited();
        self.hand_listed_anew(ui.input(|input| input.time));
        ui.ctx().request_repaint();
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

    /// How the list is narrowed and sorted, and the number of words right above it. Without
    /// `filters_height`, the filters are somewhere else.
    fn controls(&mut self, ui: &mut Ui, scan: &ScanState, filters_height: Option<f32>) {
        self.tabs(ui);
        if self.state.tab == Tab::Board {
            // The rest is about lists of words.
            return self.board_controls(ui);
        }
        if self.state.tab == Tab::LookUp {
            self.look_up_field(ui);
            // Shows the number of words for what was just typed.
            self.prepare(ui);
            self.look_up_note(ui);
        }
        self.filter_row(ui, filters_height);
        let old = is_old(scan);
        match self.state.tab {
            Tab::Words => self.word_controls(ui, old),
            Tab::LookUp => self.word_controls(ui, false),
            Tab::Combos => self.combo_controls(ui, old),
            // The titles of the list say what it is.
            Tab::Letters => old_mark(ui, old),
            Tab::Board => {}
        }
    }

    fn filter_row(&mut self, ui: &mut Ui, filters_height: Option<f32>) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let kinds = &mut self.state.query.filters.kinds;
            for (shown, kind) in [
                (&mut kinds.tower, Kind::Tower),
                (&mut kinds.harvester, Kind::Harvester),
                (&mut kinds.mods, Kind::Mod),
            ] {
                chip(ui, shown, kind_name(kind), Some(kind));
            }
            if filters_height.is_some() {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let active = self.state.query.filters.in_use();
                    filters_button(ui, &mut self.filters_open, active);
                });
            }
        });
        if let Some(max_height) = filters_height {
            let id = ui.make_persistent_id("filters");
            let mut drawer = CollapsingState::load_with_default_open(ui.ctx(), id, false);
            drawer.set_open(self.filters_open);
            drawer.show_body_unindented(ui, |ui| {
                // Above what scrolls, so that it is always in view.
                let line = vec2(ui.available_width(), CONTROL);
                let layout = Layout::right_to_left(Align::Center);
                ui.allocate_ui_with_layout(line, layout, |ui| self.clear_filters_button(ui));
                let max_height = (max_height - CONTROL).max(80.0);
                ScrollArea::vertical()
                    .max_height(max_height)
                    .min_scrolled_height(max_height)
                    .show(ui, |ui| self.filters(ui));
            });
        }
    }

    fn tabs(&mut self, ui: &mut Ui) {
        let before = self.state.tab;
        ui.horizontal(|ui| {
            // All of them must fit in the smallest window.
            let full = ui.available_width() >= FULL_TAB_NAMES;
            ui.spacing_mut().item_spacing.x = if full { 16.0 } else { 12.0 };
            for (choice, name) in TABS {
                let name = match choice {
                    Tab::Letters if !full => "+1 letter",
                    _ => name,
                };
                if tab(ui, name, before == choice).clicked() {
                    self.state.tab = choice;
                }
            }
        });
        if self.state.tab != before {
            self.focus_look_up = self.state.tab == Tab::LookUp;
            self.tab_changed(ui);
        }
    }

    /// The text to look up. The hand is not involved.
    fn look_up_field(&mut self, ui: &mut Ui) {
        ui.allocate_ui_with_layout(
            vec2(ui.available_width(), CONTROL),
            Layout::right_to_left(Align::Center),
            |ui| {
                if !self.state.look_up.is_empty() && quiet_button(ui, "Clear").clicked() {
                    self.state.look_up.clear();
                    self.focus_look_up = true;
                }
                let size = vec2(ui.available_width(), CONTROL);
                let field = TextEdit::singleline(&mut self.state.look_up)
                    .id_salt("look up")
                    .hint_text("Look up any word")
                    .align(Align2::LEFT_CENTER)
                    .min_size(size);
                let field = ui.add_sized(size, field);
                // For screen readers. There is no room for a name above it.
                ui.ctx()
                    .accesskit_node_builder(field.id, |node| node.set_label("Look up any word"));
                if std::mem::take(&mut self.focus_look_up) {
                    field.request_focus();
                }
            },
        );
    }

    /// Whether the text that was looked up can be played.
    fn look_up_note(&self, ui: &mut Ui) {
        let found = self.state.found();
        let text = found.text.to_uppercase();
        if text.is_empty() {
            return;
        }
        let (note, color) = match (found.playable, found.listed) {
            (true, true) => (format!("{text} is a playable word."), GOOD),
            (true, false) => {
                let note = format!("{text} is a playable word, but the filters hide it.");
                (note, AMBER)
            }
            (false, _) => (format!("{text} is not a playable word."), CORAL),
        };
        let note = RichText::new(note).size(SMALL).color(color);
        ui.add(egui::Label::new(note).truncate());
    }

    fn tab_changed(&mut self, ui: &Ui) {
        self.scroll_to_top = true;
        self.hovered = None;
        self.list_since = ui.input(|input| input.time);
        ui.ctx().request_repaint();
    }

    fn word_controls(&mut self, ui: &mut Ui, old: bool) {
        let sort = self.state.query.sort;
        slim_line(ui, |ui| {
            self.count(ui, old);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                align_with_edge(ui);
                sort_choice(ui, &mut self.state.query.sort);
            });
        });
        if self.state.query.sort != sort {
            self.list_since = ui.input(|input| input.time);
        }
    }

    /// How good the best combo is, whether there may be better ones, and what is asked for.
    fn combo_controls(&mut self, ui: &mut Ui, old: bool) {
        let (combos, progress) = self.state.combos();
        let letters = self.state.letter_count();
        let best = combos.first().map(|combo| match combo.left.total() {
            0 => format!("All {letters} letters used"),
            left => format!("{left} of {letters} letters left"),
        });
        let searching = progress == Progress::Searching;
        // Nothing is searched for while there are no words to use.
        let active = self.state.view() == View::Results && !self.state.too_long_for_combos();
        let best = best.unwrap_or_else(|| "Combos".to_owned());
        slim_line(ui, |ui| {
            ui.label(RichText::new(best).font(bold(BODY)));
            old_mark(ui, old);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                align_with_edge(ui);
                combo_order_choice(ui, &mut self.state.combo_order);
            });
        });
        if active {
            let note = match progress {
                Progress::Searching if self.state.combos_just_began() => String::new(),
                Progress::Searching => "Looking for better ones…".to_owned(),
                Progress::Certain if combos.len() == combos::LIMIT => {
                    format!("These are the best {}.", combos.len())
                }
                Progress::Certain => "These are all of them.".to_owned(),
                Progress::Stopped => format!(
                    "Stopped after {} seconds. There may be better ones.",
                    combos::TIME_LIMIT.as_secs()
                ),
            };
            // Keeps its place while it is empty, so that the list does not jump.
            ui.label(RichText::new(note).size(SMALL).color(MUTED));
            if searching {
                // The note changes even if nothing new is found.
                ui.ctx().request_repaint_after(Duration::from_millis(160));
            }
        }
        let with = self.state.combos_with();
        if let Some(word) = with.and_then(|index| self.state.words().get(index)) {
            let text = format!("Only with {}", word.unit.word.to_uppercase());
            let mut all = false;
            ui.horizontal(|ui| {
                ui.colored_label(AMBER, text);
                all = quiet_button(ui, "Show all").clicked();
            });
            if all {
                self.state.set_combos_with(None);
                ui.ctx().request_repaint();
            }
        }
    }

    fn count(&self, ui: &mut Ui, old: bool) {
        let results = self.state.results();
        let mut job = LayoutJob::default();
        let big = TextFormat::simple(bold(BODY), TEXT);
        let small = TextFormat::simple(regular(BODY), MUTED);
        job.append(&grouped(results.shown), 0.0, big);
        let rest = if results.shown == results.total {
            " words".to_owned()
        } else {
            format!(" of {} words", grouped(results.total))
        };
        job.append(&rest, 0.0, small);
        ui.label(job);
        old_mark(ui, old);
    }

    /// Sets all filters back to their defaults, including the kinds. It keeps its place while there
    /// is nothing to clear, so that the filters do not jump.
    fn clear_filters_button(&mut self, ui: &mut Ui) {
        let filters = &mut self.state.query.filters;
        let usual = Filters::default();
        ui.add_enabled_ui(*filters != usual, |ui| {
            if quiet_button(ui, "Clear filters").clicked() {
                *filters = usual;
                // The number of words and the kinds were drawn before this.
                ui.ctx().request_repaint();
            }
        });
    }

    /// The filters that are not always in view.
    fn filters(&mut self, ui: &mut Ui) {
        let filters = &mut self.state.query.filters;
        // Two columns of equal width, each field with its name above it.
        let width = (ui.available_width() - 12.0) / 2.0;
        let pair = |ui: &mut Ui, fields: [&mut dyn FnMut(&mut Ui); 2]| {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                for field in fields {
                    ui.allocate_ui_with_layout(
                        vec2(width, 0.0),
                        Layout::top_down(Align::Min),
                        |ui| {
                            ui.set_width(width);
                            ui.spacing_mut().item_spacing.y = 4.0;
                            field(ui);
                        },
                    );
                }
            });
        };
        let size = vec2(width, CONTROL);
        // What words do comes first, because it is asked for most. The effects need all of the filters,
        // to know which ones to offer.
        let mut pattern = filters.pattern;
        pair(
            ui,
            [
                &mut |ui| {
                    field_name(ui, "Effect");
                    effect_choice(ui, width, filters);
                },
                &mut |ui| {
                    field_name(ui, "Quest pattern");
                    choice(ui, "pattern", width, &mut pattern, &PATTERNS);
                },
            ],
        );
        filters.pattern = pattern;
        if filters.kinds.harvester {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                field_name(ui, "Harvests");
                ui.horizontal(|ui| {
                    for resource in Resource::ALL {
                        let mut on = filters.resources.contains(&resource);
                        let name = capitalized(resource.name());
                        if chip(ui, &mut on, &name, None)
                            .on_hover_text(
                                "With several chosen, a harvester must give all of them.",
                            )
                            .changed()
                        {
                            toggle(&mut filters.resources, resource);
                        }
                    }
                });
            });
        }
        pair(
            ui,
            [
                &mut |ui| {
                    let label = field_name(ui, "Starts with");
                    let field = TextEdit::singleline(&mut filters.starts_with)
                        .hint_text("Such as re")
                        .align(Align2::LEFT_CENTER)
                        .min_size(size);
                    ui.add_sized(size, field).labelled_by(label);
                },
                &mut |ui| {
                    let label = field_name(ui, "Ends with");
                    let field = TextEdit::singleline(&mut filters.ends_with)
                        .hint_text("Such as ing")
                        .align(Align2::LEFT_CENTER)
                        .min_size(size);
                    ui.add_sized(size, field).labelled_by(label);
                },
            ],
        );
        pair(
            ui,
            [
                &mut |ui| {
                    let label = field_name(ui, "Must include");
                    let field = TextEdit::singleline(&mut filters.must_include)
                        .hint_text("Any letters")
                        .align(Align2::LEFT_CENTER)
                        .min_size(size);
                    ui.add_sized(size, field).labelled_by(label);
                },
                &mut |ui| {
                    field_name(ui, "Repeated letters");
                    choice(ui, "repeats", width, &mut filters.repeats, &REPEATS);
                },
            ],
        );
        pair(
            ui,
            [
                &mut |ui| {
                    field_name(ui, "First letter");
                    choice(ui, "first", width, &mut filters.first_letter, &LETTER_RULES);
                },
                &mut |ui| {
                    field_name(ui, "Last letter");
                    choice(ui, "last", width, &mut filters.last_letter, &LETTER_RULES);
                },
            ],
        );
        // Each range ends at the other field's value, because a minimum above the maximum would hide
        // every word.
        let (least, most) = (filters.min_len, filters.max_len);
        pair(
            ui,
            [
                &mut |ui| {
                    let label = field_name(ui, "Min length");
                    let value = DragValue::new(&mut filters.min_len).range(MIN_WORD_LEN..=most);
                    ui.add_sized(size, value).labelled_by(label);
                },
                &mut |ui| {
                    let label = field_name(ui, "Max length");
                    let value = DragValue::new(&mut filters.max_len).range(least..=MAX_WORD_LEN);
                    ui.add_sized(size, value).labelled_by(label);
                },
            ],
        );
        let (least, most) = (filters.min_scrabble, filters.max_scrabble);
        pair(
            ui,
            [
                &mut |ui| {
                    let label = field_name(ui, "Min score");
                    let value = DragValue::new(&mut filters.min_scrabble).range(0..=most);
                    ui.add_sized(size, value).labelled_by(label);
                },
                &mut |ui| {
                    let label = field_name(ui, "Max score");
                    let value =
                        DragValue::new(&mut filters.max_scrabble).range(least..=MAX_SCRABBLE);
                    ui.add_sized(size, value).labelled_by(label);
                },
            ],
        );
        ui.horizontal_wrapped(|ui| {
            // Together these would hide every word, so each one turns the other off.
            if chip(ui, &mut filters.hide_cursed, "Hide cursed", None).changed()
                && filters.hide_cursed
            {
                filters.only_cursed = false;
            }
            if chip(ui, &mut filters.only_cursed, "Only cursed", None).changed()
                && filters.only_cursed
            {
                filters.hide_cursed = false;
            }
        });
    }

    /// In a wide window, the filters and the word's stats have their own place.
    fn side_panel(&mut self, ui: &mut Ui) {
        ScrollArea::vertical().show(ui, |ui| {
            // The filters are taller, and would push the stats out of view.
            if self.state.selected_word().is_some() {
                self.word_details(ui);
            } else if self.state.tab == Tab::Board {
                ui.label(RichText::new("Word stats").font(bold(WORD)));
                ui.weak("Find a word in Look up to see its stats.");
            } else {
                ui.label(RichText::new("Word stats").font(bold(WORD)));
                ui.weak("Click a word to see its damage, range, health and more.");
            }
            ui.add_space(8.0);
            ui.separator();
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Filters").font(bold(WORD)));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    self.clear_filters_button(ui);
                });
            });
            self.filters(ui);
        });
    }

    fn word_details(&mut self, ui: &mut Ui) {
        let Some(word) = self.state.selected_word() else {
            return;
        };
        ui.set_opacity(entrance(ui.ctx(), self.selected_since, 0.0));
        let (mut close, mut play, mut combine) = (false, false, false);
        let mut add = false;
        let mut other = None;
        let mut clicked = None;
        let mut mod_letters = None;
        let looking_up = self.state.tab == Tab::LookUp;
        let hand = self.state.hand_letters();
        let missing = word.letters.missing_from(&hand);
        // Next to the other buttons if there is room, or else below them.
        let mut add_button = looking_up.then_some(|ui: &mut Ui| {
            let hint =
                "For a building or mod that is already in the game. Your hand stays as it is.";
            let button = ui.button("Add to board").on_hover_text(hint);
            button.clicked()
        });
        ui.horizontal(|ui| {
            let tiles = ui.available_width() - 68.0;
            word_tiles(ui, &word.unit.word, tiles);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                close = quiet_button(ui, "Close").clicked();
            });
        });
        ui.horizontal(|ui| {
            let (dot, _) = ui.allocate_exact_size(vec2(MARKER_SIZE, MARKER_SIZE), Sense::hover());
            paint_marker(ui.painter(), dot.center(), word.unit.kind);
            ui.label(kind_name(word.unit.kind));
            if word.cursed {
                ui.colored_label(CORAL, "cursed");
            }
            // The rest is only for words that the hand can spell.
            if missing.total() > 0 {
                if let Some(add_button) = add_button.take() {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        add = add_button(ui);
                    });
                }
                return;
            }
            let has_room = ui.available_width() >= THREE_BUTTONS;
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let hint = "Takes these letters out of the hand here and adds the word to My board. \
                            Nothing happens in the game.";
                let button = ui.button("Played it").on_hover_text(hint);
                play = button.clicked();
                let is_shown = self.state.tab == Tab::Combos
                    && self.state.combos_with() == self.state.selected();
                if !is_shown {
                    let button = ui
                        .button("Combos")
                        .on_hover_text("Find combos with this word.");
                    combine = button.clicked();
                }
                if has_room && let Some(add_button) = add_button.take() {
                    add = add_button(ui);
                }
            });
        });
        if let Some(add_button) = add_button {
            add = add_button(ui);
        }
        if missing.total() > 0 && hand.total() > 0 {
            ui.weak(format!("Your hand {}.", needs(&missing)));
        }
        let filters = &self.state.query.filters;
        let does = effects(&word.unit);
        // An empty row would still take up space.
        if !does.is_empty() {
            ui.horizontal_wrapped(|ui| {
                for does in does {
                    let Some(filter) = does.filter else {
                        ui.label(does.full);
                        continue;
                    };
                    let was_on = match filter {
                        Trait::Resource(resource) => filters.resources.contains(&resource),
                        Trait::Effect(effect) => filters.effects.contains(&effect),
                    };
                    let mut on = was_on;
                    let hint = if was_on {
                        "Stop filtering by this."
                    } else if looking_up {
                        "Show the words here that have this."
                    } else {
                        "Show the words in this hand that have this."
                    };
                    let chip = chip(ui, &mut on, &does.full, None).on_hover_text(hint);
                    if chip.changed() {
                        clicked = Some((filter, on));
                    }
                }
            });
        }
        if self.state.tab == Tab::Combos && !self.state.same_letters().is_empty() {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                ui.weak("Same letters:");
                for &index in self.state.same_letters() {
                    let word = &self.state.words()[index].unit.word;
                    if quiet_button(ui, word).clicked() {
                        other = Some(index);
                    }
                }
            });
        }
        // The stats come before the mods, which can be many.
        stats(ui, &details(&word.unit));
        if let Some(found) = self.state.matching_mods() {
            mod_letters = matching_mods(ui, word, &found, self.state.words(), &hand);
        } else if !self.state.board().buildings.is_empty() {
            matching_buildings(ui, &self.state, &word.unit.word);
        }
        self.mod_letters = mod_letters;
        if let Some((filter, on)) = clicked {
            let filters = &mut self.state.query.filters;
            // Only this one, so that an earlier choice does not hide words that have it.
            filters.effects.clear();
            filters.resources.clear();
            match filter {
                Trait::Resource(resource) if on => filters.resources.push(resource),
                Trait::Effect(effect) if on => filters.effects.push(effect),
                _ => {}
            }
            ui.ctx().request_repaint();
        }
        if combine {
            self.state.combine_selected();
            self.tab_changed(ui);
        }
        if let Some(index) = other {
            self.state.toggle_selected(index);
            ui.ctx().request_repaint();
        }
        if play {
            self.state.play_selected();
            self.hand_replaced(ui);
        }
        if add {
            self.state.add_selected_to_board();
            // What was added is said above.
            ui.ctx().request_repaint();
        }
        if close && let Some(index) = self.state.selected() {
            self.state.toggle_selected(index);
            ui.ctx().request_repaint();
        }
    }

    /// What came of things in the menu.
    fn notices(&mut self, ui: &Ui) -> Vec<(String, Color32)> {
        let problems = [self.open_problem.as_deref(), self.store.error()];
        let problems = problems.into_iter().flatten();
        let mut notices: Vec<_> = problems.map(|text| (text.to_owned(), CORAL)).collect();
        match self.game.save_result() {
            Some(Err(message)) => notices.push((message, CORAL)),
            // Good news goes away by itself.
            Some(Ok(message)) => {
                let now = ui.input(|input| input.time);
                if self.saved.as_ref().is_none_or(|(old, _)| *old != message) {
                    self.saved = Some((message.clone(), now));
                }
                let since = self.saved.as_ref().map_or(now, |(_, since)| *since);
                let left = NOTICE_TIME - (now - since);
                if left > 0.0 {
                    notices.push((message, TEXT));
                    ui.ctx()
                        .request_repaint_after(Duration::from_secs_f64(left));
                }
            }
            None => {}
        }
        notices
    }

    fn main_area(&mut self, ui: &mut Ui) {
        let mut retry = false;
        let mut reset_filters = false;
        if self.state.view() != View::Results || self.state.tab == Tab::Letters {
            self.hovered = None;
        }
        // One more letter can help where there are no words yet.
        if self.state.tab == Tab::Letters && !self.state.gains().is_empty() {
            return self.gains_list(ui);
        }
        match self.state.view() {
            View::Results => match self.state.tab {
                Tab::Words | Tab::LookUp => return self.results_list(ui),
                Tab::Combos if self.state.too_long_for_combos() => {
                    let title = "Too many letters for combos";
                    message(ui, Art::Nothing, title, |ui| {
                        ui.weak(format!("They work with up to {MAX_COMBO_LETTERS}."));
                    });
                }
                Tab::Combos => return self.combos_list(ui),
                Tab::Board => return self.board_list(ui),
                Tab::Letters => {
                    let title = "No single letter adds a word";
                    message(ui, Art::Nothing, title, |_| {});
                }
            },
            View::Loading => message(ui, Art::Working, "Loading words…", |_| {}),
            View::Failed(failure) => {
                let LoadFailure::Unusable(text) = failure;
                let title = "The word list could not be loaded.";
                let problem = self.folder_problem;
                message(ui, Art::Problem, title, |ui| {
                    ui.weak(text);
                    if let Some(problem) = problem {
                        ui.colored_label(CORAL, problem);
                    }
                    ui.add_space(8.0);
                    self.choose_folder |= primary_button(ui, "Choose the game's folder…").clicked();
                    retry = quiet_button(ui, "Try again").clicked();
                });
            }
            View::NoLetters if self.game.scan_state().scanning => {
                message(ui, Art::Working, "Reading your hand…", |_| {});
            }
            View::NoLetters => message(ui, Art::Waiting, "What can you spell?", |ui| {
                let key = self.hotkey.name();
                ui.weak(format!("Press Scan or {key} to read your hand."));
                ui.weak("You can also type your letters above.");
            }),
            View::NoWords if self.state.tab == Tab::LookUp => {
                message(ui, Art::Nothing, "No word contains this", |ui| {
                    ui.weak("Check the spelling, or type only a part of the word.");
                });
            }
            View::NoWords => message(ui, Art::Nothing, "No words from these letters", |ui| {
                ui.weak("Check them against the game, or scan again.");
            }),
            View::AllFiltered => message(ui, Art::Nothing, "The filters hide every word", |ui| {
                let count = grouped(self.state.results().total);
                ui.weak(format!("Without them, there would be {count}."));
                ui.add_space(8.0);
                reset_filters = primary_button(ui, "Reset filters").clicked();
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

    fn combos_list(&mut self, ui: &mut Ui) {
        let (combos, progress) = self.state.combos();
        if combos.is_empty() {
            if progress == Progress::Searching && !self.state.combos_just_began() {
                message(ui, Art::Working, "Looking for combos…", |_| {});
            } else if progress == Progress::Stopped {
                message(ui, Art::Nothing, "No combos found in time", |ui| {
                    ui.weak("Filters that leave fewer words can help.");
                });
            }
            return;
        }
        ui.spacing_mut().item_spacing.y = 0.0;
        let mut area = ScrollArea::vertical().id_salt("combos").auto_shrink(false);
        if std::mem::take(&mut self.scroll_to_top) {
            area = area.vertical_scroll_offset(0.0);
        }
        self.show_selected = false;
        let show_combo = self.show_combo.map(|(index, _)| index);
        self.show_combo = self
            .show_combo
            .and_then(|(index, frames)| Some((index, frames.checked_sub(1)?)));
        if self.show_combo.is_some() {
            ui.ctx().request_repaint();
        }
        let (mut clicked, mut hovered) = (None, None);
        area.show(ui, |ui| {
            let mut index = 0;
            for group in combos.chunk_by(|a, b| a.left.total() == b.left.total()) {
                let text = match group[0].left.total() {
                    0 => "No letters left".to_owned(),
                    1 => "1 letter left".to_owned(),
                    left => format!("{left} letters left"),
                };
                let size = vec2(ui.available_width(), HEADING_HEIGHT);
                let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
                let plural = if group.len() == 1 { "" } else { "s" };
                let amount = format!("{} combo{plural}", group.len());
                heading_row(ui, ui.painter(), rect, &text, &amount);
                for combo in group {
                    let row = ComboRow {
                        combo,
                        index,
                        words: self.state.words(),
                        selected: self.state.selected(),
                        scroll_here: show_combo == Some(index),
                    };
                    row.show(ui, &mut clicked, &mut hovered);
                    index += 1;
                }
            }
            ui.add_space(8.0);
        });
        if self.hovered != hovered {
            self.hovered = hovered;
            // The hand comes before the list, so it changes in the next frame.
            ui.ctx().request_repaint();
        }
        if let Some((combo, word)) = clicked {
            self.state.toggle_selected(word);
            self.selected_since = ui.input(|input| input.time);
            self.show_combo = Some((combo, 1));
            // The details come before the list.
            ui.ctx().request_repaint();
        }
    }

    fn board_controls(&mut self, ui: &mut Ui) {
        let board = self.state.board();
        let count = board.buildings.len();
        let empty = board.is_empty();
        let mut clear = false;
        slim_line(ui, |ui| {
            let plural = if count == 1 { "" } else { "s" };
            let text = format!("{count} building{plural}");
            ui.label(RichText::new(text).font(bold(BODY)))
                .on_hover_text("Only what you noted here, not read from the game.");
            if !empty {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let hint = "For a new level. It can be undone.";
                    let button = quiet_button(ui, "Clear board");
                    clear = button.on_hover_text(hint).clicked();
                });
            }
        });
        if clear {
            self.state.clear_board();
            ui.ctx().request_repaint();
        }
    }

    /// What the user has built, with the mods on each building.
    fn board_list(&mut self, ui: &mut Ui) {
        let board = self.state.board();
        if board.is_empty() {
            message(ui, Art::Waiting, "Nothing on your board yet", |ui| {
                ui.weak("Words you mark with \"Played it\" are listed here.");
                ui.weak("You can also add any word in Look up.");
                ui.weak("The app cannot see the board in the game.");
            });
            return;
        }
        let mut change = None;
        let mut mod_letters = None;
        let mut any_match = false;
        ScrollArea::vertical()
            .id_salt("board")
            .auto_shrink(false)
            .show(ui, |ui| {
                if !board.not_placed.is_empty() {
                    let count = board.not_placed.len();
                    let plural = if count == 1 { "" } else { "s" };
                    board_heading(ui, "Not placed", &format!("{count} mod{plural}"));
                    board_row().show(ui, |ui| board_mods(ui, &self.state, None, &mut change));
                }
                for (harvester, title) in [(false, "Towers"), (true, "Harvesters")] {
                    let of_kind = || {
                        let all = board.buildings.iter().enumerate();
                        all.filter(move |(_, building)| building.harvester == harvester)
                    };
                    let count = of_kind().count();
                    if count == 0 {
                        continue;
                    }
                    board_heading(ui, title, &count.to_string());
                    for (index, _) in of_kind() {
                        board_row().show(ui, |ui| {
                            building_row(ui, &self.state, index, &mut change);
                            let mods = self.state.mods_for_building(index);
                            if !mods.is_empty() {
                                any_match = true;
                                let pointed = mods_in_hand(ui, &mods, self.state.words());
                                mod_letters = mod_letters.take().or(pointed);
                            }
                            ui.add_space(4.0);
                        });
                    }
                }
                if !board.buildings.is_empty() {
                    let note = if self.state.letter_count() == 0 {
                        "Scan or type your hand to see which mods match these buildings."
                    } else if any_match {
                        "Other mods may also give a bonus."
                    } else {
                        "The game lists no other mods in your hand for these buildings. Some may \
                         still give a bonus."
                    };
                    board_row().show(ui, |ui| {
                        ui.label(RichText::new(note).size(SMALL).color(MUTED));
                    });
                }
                ui.add_space(8.0);
            });
        self.mod_letters = mod_letters;
        if let Some(change) = change {
            match change {
                BoardChange::RemoveBuilding(building) => self.state.remove_building(building),
                BoardChange::RemoveMod(place) => self.state.remove_mod(place),
                BoardChange::MoveMod(place, building) => self.state.move_mod(place, building),
            }
            // What can be undone is above the list.
            ui.ctx().request_repaint();
        }
    }

    /// Which letters would add words, and the longest one that each would add.
    fn gains_list(&mut self, ui: &mut Ui) {
        const HEIGHT: f32 = 40.0;
        const COUNT: f32 = 44.0;
        const WORD_AT: f32 = 136.0;
        ui.spacing_mut().item_spacing.y = 0.0;
        let size = vec2(ui.available_width(), 22.0);
        let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
        let left = rect.left() + EDGE;
        for (x, text) in [(COUNT, "New words"), (WORD_AT, "Longest new word")] {
            let place = pos2(left + x, rect.center().y);
            let font = regular(SMALL);
            ui.painter()
                .text(place, Align2::LEFT_CENTER, text, font, MUTED);
        }
        let line = Stroke::new(1.0, LINE);
        ui.painter().hline(rect.x_range(), rect.bottom(), line);

        let mut area = ScrollArea::vertical().id_salt("gains").auto_shrink(false);
        if std::mem::take(&mut self.scroll_to_top) {
            area = area.vertical_scroll_offset(0.0);
        }
        area.show(ui, |ui| {
            ui.add_space(4.0);
            for gain in self.state.gains() {
                let size = vec2(ui.available_width(), HEIGHT);
                let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
                let unit = &self.state.words()[gain.longest].unit;
                let count = format!("+{}", gain.words);
                response.widget_info(|| {
                    let text = format!("{}: {count} words, {}", gain.letter, unit.word);
                    WidgetInfo::labeled(Role::Label, true, text)
                });
                let painter = ui.painter();
                let at = |x: f32| pos2(rect.left() + EDGE + x, rect.center().y);
                paint_tile(painter, at(15.0), 30.0, gain.letter, CREAM);
                let align = Align2::LEFT_CENTER;
                painter.text(at(COUNT), align, count, bold(WORD), TEXT);
                let word = painter.text(at(WORD_AT), align, &unit.word, regular(WORD), TEXT);
                let marker = pos2(word.right() + 8.0 + MARKER_SIZE / 2.0, rect.center().y);
                paint_marker(painter, marker, unit.kind);
            }
        });
    }

    fn results_list(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing.y = 0.0;
        let sort = self.state.query.sort;
        let rows = &self.state.results().rows;
        let has_lengths = matches!(
            rows.first(),
            Some(Row::Header {
                group: Group::Length(_),
                ..
            })
        );
        column_titles(ui, sort, has_lengths);

        let looking_up = self.state.tab == Tab::LookUp;
        let text = self.state.found().text.to_uppercase();
        // Without a hand, every word would need all of its letters.
        let hand = Some(self.state.hand_letters()).filter(|hand| looking_up && hand.total() > 0);
        let row_height = if hand.is_some() {
            TALL_ROW_HEIGHT
        } else {
            ROW_HEIGHT
        };
        let mut area = ScrollArea::vertical()
            .id_salt(("words", looking_up))
            .auto_shrink(false);
        if std::mem::take(&mut self.scroll_to_top) {
            area = area.vertical_scroll_offset(0.0);
        }
        let show_selected = std::mem::take(&mut self.show_selected);
        let places = RowPlaces::new(rows, row_height);
        let (mut clicked, mut hovered) = (None, None);
        area.show_viewport(ui, |ui, view| {
            ui.set_height(places.top(rows.len()));
            let area = ui.max_rect();
            let rect = |index: usize| {
                let y = places.top(index)..=places.top(index + 1);
                let y = area.top() + y.start()..=area.top() + y.end();
                Rect::from_x_y_ranges(area.x_range(), y)
            };
            let first = places.at(view.top());
            let pinned = places.heading_before(first);
            if let Some(selected) = self.state.selected().filter(|_| show_selected)
                && let Some(index) = rows.iter().position(|row| *row == Row::Word(selected))
            {
                ui.scroll_to_rect(rect(index).expand2(vec2(0.0, HEADING_HEIGHT)), None);
            }
            for (index, row) in rows.iter().enumerate().skip(first) {
                if places.top(index) > view.bottom() {
                    break;
                }
                let delay = (index - first) as f32 * 0.012;
                let shown = entrance(ui.ctx(), self.list_since, delay);
                let slide = vec2(0.0, 8.0 * (1.0 - shown));
                let mut painter = ui.painter().clone();
                painter.multiply_opacity(shown);
                match *row {
                    Row::Header { group, count } => {
                        let place = rect(index).translate(slide);
                        group_row(ui, &painter, place, group, &text, count);
                    }
                    Row::Word(word_index) => {
                        let place = rect(index);
                        let id = ui.scope_id().with(("word", word_index));
                        let response = ui.interact(place, id, Sense::click());
                        let row = WordRow {
                            word: &self.state.words()[word_index],
                            selected: self.state.selected() == Some(word_index),
                            best: index == places.best,
                            sort,
                            has_lengths,
                            hand: hand.as_ref(),
                            filters: &self.state.query.filters,
                        };
                        row.paint(ui, &painter, place.translate(slide), &response);
                        if response.hovered() || response.has_focus() {
                            hovered = Some(word_index);
                        }
                        if response.gained_focus() {
                            response.scroll_to_me(None);
                        }
                        if response.clicked() {
                            clicked = Some(word_index);
                        }
                    }
                }
            }
            // The heading of the group being read stays at the top.
            if let Some(index) = pinned
                && let Row::Header { group, count } = rows[index]
                && places.top(index) < view.top()
            {
                let top = area.top() + view.top();
                // The next heading pushes it away.
                let next = area.top() + places.top(index + count + 1);
                let top = if index + count + 1 < rows.len() {
                    top.min(next - HEADING_HEIGHT)
                } else {
                    top
                };
                let place =
                    Rect::from_min_size(pos2(area.left(), top), vec2(area.width(), HEADING_HEIGHT));
                // Keeps clicks away from the words behind it.
                ui.interact(place, ui.scope_id().with("pinned"), Sense::click());
                ui.painter().rect_filled(place, 0.0, INK);
                group_row(ui, ui.painter(), place, group, &text, count);
            }
        });
        if self.hovered != hovered {
            self.hovered = hovered;
            // The hand comes before the list, so it changes in the next frame.
            ui.ctx().request_repaint();
        }
        if let Some(index) = clicked {
            self.state.toggle_selected(index);
            self.selected_since = ui.input(|input| input.time);
            self.show_selected = true;
            // The details also come before the list.
            ui.ctx().request_repaint();
        }
    }
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_loader();
        self.poll_game(ctx);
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

/// Whether the letters are from before a scan that failed.
fn is_old(scan: &ScanState) -> bool {
    scan.has_read && scan.problem.is_some()
}

/// Why the last scan gave no letters, for the user.
fn scan_problem(scan: &ScanState) -> Option<String> {
    let kept = if is_old(scan) {
        ". Showing the last letters."
    } else {
        "."
    };
    scan.problem.as_ref().map(|problem| problem.text() + kept)
}

const TABS: [(Tab, &str); 5] = [
    (Tab::Words, "Words"),
    (Tab::Combos, "Combos"),
    (Tab::Letters, "One more letter"),
    (Tab::LookUp, "Look up"),
    (Tab::Board, "My board"),
];

const COMBO_ORDERS: [(ComboOrder, &str); 2] = [
    (ComboOrder::FewestWords, "Fewest words"),
    (ComboOrder::LongestWords, "Longest words"),
];

const REPEATS: [(RepeatRule, &str); 3] = [
    (RepeatRule::Any, "Any"),
    (RepeatRule::NoRepeats, "None"),
    (RepeatRule::MustRepeat, "At least one"),
];

const LETTER_RULES: [(LetterRule, &str); 3] = [
    (LetterRule::Any, "Any"),
    (LetterRule::Vowel, "Vowel"),
    (LetterRule::Consonant, "Consonant"),
];

const PATTERNS: [(Pattern, &str); 4] = [
    (Pattern::Any, "Any"),
    (Pattern::Palindrome, "Palindrome"),
    (Pattern::SameEnds, "Same first and last"),
    (Pattern::DoubleLetter, "Double letter"),
];

/// A list of which one holds.
fn choice<T: Copy + PartialEq>(
    ui: &mut Ui,
    id: &str,
    width: f32,
    value: &mut T,
    choices: &[(T, &str)],
) {
    let chosen = choices.iter().find(|(choice, _)| choice == value);
    ComboBox::from_id_salt(id)
        .width(width)
        .truncate()
        .selected_text(chosen.map_or("", |(_, name)| name))
        .show_ui(ui, |ui| {
            for (choice, name) in choices {
                ui.selectable_value(value, *choice, *name);
            }
        });
}

/// The effects that the kinds shown can have. Any number can be chosen.
fn effect_choice(ui: &mut Ui, width: f32, filters: &mut Filters) {
    let mut in_use = filters.effects_in_use();
    let chosen = match (in_use.next(), in_use.count()) {
        (None, _) => "Any".to_owned(),
        (Some(effect), 0) => capitalized(effect_name(effect)),
        (Some(_), others) => format!("Any of {}", others + 1),
    };
    ComboBox::from_id_salt("effects")
        .width(width)
        .truncate()
        .height(320.0)
        .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
        .selected_text(chosen)
        .show_ui(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.spacing_mut().interact_size.y = 26.0;
            for effect in Effect::ALL {
                if !filters.offers(effect) {
                    continue;
                }
                let mut on = filters.effects.contains(&effect);
                let name = capitalized(effect_name(effect));
                if ui.checkbox(&mut on, name).changed() {
                    toggle(&mut filters.effects, effect);
                }
            }
        });
}

/// Adds an item, or removes it if it is there.
fn toggle<T: PartialEq>(list: &mut Vec<T>, item: T) {
    match list.iter().position(|other| *other == item) {
        Some(at) => {
            list.remove(at);
        }
        None => list.push(item),
    }
}

/// The mods that match `building`, with those that the hand can spell first. Returns the letters to
/// pick out in the hand, if the pointer is on one of those.
fn matching_mods(
    ui: &mut Ui,
    building: &Word,
    found: &MatchingMods,
    words: &[Word],
    hand: &LetterCounts,
) -> Option<String> {
    let name = &building.unit.word;
    let mut letters = None;
    let capitals = name.to_uppercase();
    let groups = [
        (
            &found.with_building,
            format!("Matching mods, spelled along with {capitals}:"),
            name.as_str(),
        ),
        (
            &found.once_built,
            format!("Matching mods, only if {capitals} is already built:"),
            "",
        ),
    ];
    for (mods, title, first) in groups {
        if mods.is_empty() {
            continue;
        }
        ui.horizontal_wrapped(|ui| {
            pack_mods(ui);
            field_name(ui, &title);
            for &index in mods {
                let unit = &words[index].unit;
                let response = mod_label(ui, unit, TEXT);
                if response.hovered() {
                    letters = Some(format!("{first}{}", unit.word));
                }
            }
        });
    }
    let can_spell = found.with_building.len() + found.once_built.len();
    let others = |ui: &mut Ui, title: &str| {
        ui.horizontal_wrapped(|ui| {
            pack_mods(ui);
            if !title.is_empty() {
                field_name(ui, title);
            }
            for &index in &found.others {
                mod_label(ui, &words[index].unit, MUTED);
            }
        });
    };
    let note = if can_spell + found.others.len() == 0 {
        "The game lists no matching mods for this word. Some may still give a bonus."
    } else {
        if hand.total() == 0 {
            others(ui, "Matching mods:");
        } else if !found.others.is_empty() {
            let count = found.others.len();
            let title = match can_spell {
                0 => format!("{count} matching mods that your hand cannot spell"),
                _ => format!("{count} more matching mods that your hand cannot spell"),
            };
            egui::CollapsingHeader::new(RichText::new(title).size(SMALL).color(MUTED))
                .id_salt(("other mods", name))
                .show(ui, |ui| others(ui, ""));
        }
        "Other mods may also give a bonus."
    };
    ui.label(RichText::new(note).size(SMALL).color(MUTED));
    ui.add_space(4.0);
    letters
}

/// The mods in the hand that match a building on the board. Returns the one the pointer is on.
fn mods_in_hand(ui: &mut Ui, mods: &[usize], words: &[Word]) -> Option<String> {
    let mut pointed = None;
    ui.horizontal_wrapped(|ui| {
        pack_mods(ui);
        field_name(ui, "Matches in your hand:");
        for &index in mods {
            let unit = &words[index].unit;
            if mod_label(ui, unit, TEXT).hovered() {
                pointed = Some(unit.word.clone());
            }
        }
    });
    pointed
}

/// The buildings on the board that a mod matches.
fn matching_buildings(ui: &mut Ui, state: &State, word: &str) {
    let board = state.board();
    let has_it = |index: usize| board.buildings[index].mods.iter().any(|name| name == word);
    let mut buildings = state.buildings_matching(word);
    // Those that can still get it go first.
    buildings.sort_by_key(|&index| has_it(index));
    if buildings.is_empty() {
        let note = "The game does not list this mod for any building on your board. It may still \
                    give a bonus.";
        ui.label(RichText::new(note).size(SMALL).color(MUTED));
    } else {
        ui.horizontal_wrapped(|ui| {
            pack_mods(ui);
            field_name(ui, "Matches on your board:");
            for index in buildings {
                let (text, color) = match has_it(index) {
                    true => (format!("{}, already on it", board.name(index)), MUTED),
                    false => (board.name(index), TEXT),
                };
                let label = egui::Label::new(RichText::new(text).color(color));
                ui.add(label.wrap_mode(egui::TextWrapMode::Extend));
            }
        });
    }
    ui.add_space(4.0);
}

/// What was clicked in the board's list.
enum BoardChange {
    RemoveBuilding(usize),
    RemoveMod(ModPlace),
    MoveMod(ModPlace, usize),
}

fn board_heading(ui: &mut Ui, text: &str, amount: &str) {
    let size = vec2(ui.available_width(), HEADING_HEIGHT);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    heading_row(ui, ui.painter(), rect, text, amount);
}

fn board_row() -> Frame {
    Frame::new().inner_margin(Margin::symmetric(EDGE as i8, 0))
}

/// A building's name and its mods below it.
fn building_row(ui: &mut Ui, state: &State, index: usize, change: &mut Option<BoardChange>) {
    let board = state.board();
    let building = &board.buildings[index];
    let kind = if building.harvester {
        Kind::Harvester
    } else {
        Kind::Tower
    };
    let name = board.name(index);
    let mut below = None;
    ui.horizontal(|ui| {
        let (dot, _) = ui.allocate_exact_size(vec2(MARKER_SIZE, MARKER_SIZE), Sense::hover());
        paint_marker(ui.painter(), dot.center(), kind);
        ui.label(RichText::new(&name).font(bold(WORD)));
        // There may be some in the game.
        let note = RichText::new("No mods noted").size(SMALL).color(MUTED);
        // Next to the name if there is room, or else below it.
        if building.mods.is_empty() && ui.available_width() >= NOTE_AND_REMOVE {
            ui.label(note);
        } else if building.mods.is_empty() {
            below = Some(note);
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let remove = quiet_button(ui, "Remove");
            let label = format!("Remove {name}");
            remove.widget_info(|| WidgetInfo::labeled(Role::Button, true, &label));
            let hint = "Takes it off this list, with its mods. Nothing happens in the game.";
            if remove.on_hover_text(hint).clicked() {
                *change = Some(BoardChange::RemoveBuilding(index));
            }
        });
    });
    if let Some(note) = below {
        ui.label(note);
    }
    if !building.mods.is_empty() {
        board_mods(ui, state, Some(index), change);
    }
}

/// The mods on a building, or those that are not placed. Each opens a menu.
fn board_mods(
    ui: &mut Ui,
    state: &State,
    building: Option<usize>,
    change: &mut Option<BoardChange>,
) {
    let board = state.board();
    let mods = match building {
        Some(building) => &board.buildings[building].mods,
        None => &board.not_placed,
    };
    ui.horizontal_wrapped(|ui| {
        for (index, word) in mods.iter().enumerate() {
            let place = ModPlace { building, index };
            let hint = "Click to put it on a building or to remove it.";
            let (button, _) = MenuButton::new(word).ui(ui, |ui| {
                if ui.button("Remove mod").clicked() {
                    *change = Some(BoardChange::RemoveMod(place));
                }
                let others = (0..board.buildings.len()).filter(|&at| Some(at) != building);
                let mut others = others.rev().peekable();
                if others.peek().is_none() {
                    return;
                }
                ui.separator();
                let matching = state.buildings_matching(word);
                if !matching.is_empty() {
                    let names: Vec<_> = matching.into_iter().map(|at| board.name(at)).collect();
                    ui.set_max_width(260.0);
                    ui.weak(format!("Matches {}", names.join(", ")));
                }
                ui.weak("Put it on");
                ScrollArea::vertical().max_height(200.0).show(ui, |ui| {
                    for other in others {
                        if ui.button(board.name(other)).clicked() {
                            *change = Some(BoardChange::MoveMod(place, other));
                        }
                    }
                });
            });
            button.on_hover_text(hint);
        }
    });
}

/// Puts lines of mods close together. They cannot be clicked, so they need no room for that.
fn pack_mods(ui: &mut Ui) {
    ui.spacing_mut().interact_size.y = 20.0;
    ui.spacing_mut().item_spacing = vec2(12.0, 2.0);
}

/// A mod's name and what it does, all of it while the pointer is on it.
fn mod_label(ui: &mut Ui, unit: &Unit, color: Color32) -> Response {
    let mut text = LayoutJob::default();
    text.append(&unit.word, 0.0, TextFormat::simple(regular(BODY), color));
    let does = effects(unit);
    if let Some(first) = does.first() {
        let format = TextFormat::simple(regular(SMALL), MUTED);
        text.append(&first.short, 5.0, format);
    }
    let full: Vec<_> = does.into_iter().map(|does| does.full).collect();
    // Keeps the name and what it does together.
    let label = egui::Label::new(text).wrap_mode(egui::TextWrapMode::Extend);
    let response = ui.add(label);
    if full.is_empty() {
        return response;
    }
    response.on_hover_text(full.join("\n"))
}

/// Which letters are missing, such as `needs B, Y`.
fn needs(missing: &LetterCounts) -> String {
    let letters: Vec<_> = missing.text().chars().map(String::from).collect();
    format!("needs {}", letters.join(", "))
}

/// A number with a comma after the thousands.
fn grouped(number: usize) -> String {
    match number / 1000 {
        0 => number.to_string(),
        thousands => format!("{},{:03}", grouped(thousands), number % 1000),
    }
}

fn capitalized(text: &str) -> String {
    let mut text = text.to_owned();
    if let Some(first) = text.get_mut(..1) {
        first.make_ascii_uppercase();
    }
    text
}

/// The line right above a list. What is on it looks lighter than the buttons above it.
fn slim_line(ui: &mut Ui, show: impl FnOnce(&mut Ui)) {
    ui.scope(|ui| {
        ui.spacing_mut().interact_size.y = SLIM;
        ui.spacing_mut().button_padding = vec2(8.0, 2.0);
        ui.visuals_mut().widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
        ui.horizontal(show);
    });
}

fn panel_frame(fill: Color32, vertical: i8) -> Frame {
    Frame::new()
        .fill(fill)
        .inner_margin(Margin::symmetric(EDGE as i8, vertical))
}

/// Says that the letters are not the current ones.
fn old_mark(ui: &mut Ui, old: bool) {
    if old {
        ui.colored_label(CORAL, "(old)")
            .on_hover_text("The last scan failed, so these are for the letters before it.");
    }
}

/// Lines up the text of a button without a background with what is above and below it.
fn align_with_edge(ui: &mut Ui) {
    ui.add_space(-ui.spacing().button_padding.x);
}

fn combo_order_choice(ui: &mut Ui, order: &mut ComboOrder) {
    choice(ui, "combo order", 0.0, order, &COMBO_ORDERS);
}

fn sort_choice(ui: &mut Ui, sort: &mut Sort) {
    let text = match *sort {
        sort if ui.available_width() >= SORT_WIDTH => format!("Sort: {}", sort_name(sort)),
        Sort::DamagePerSecond => "Damage/s".to_owned(),
        sort => sort_name(sort).to_owned(),
    };
    let list = ComboBox::from_id_salt("sort")
        .width(0.0)
        .height(320.0)
        .selected_text(text)
        .show_ui(ui, |ui| {
            for choice in Sort::ALL {
                ui.selectable_value(sort, choice, sort_name(choice));
            }
        });
    if *sort == Sort::DamagePerSecond {
        list.response.on_hover_text(DAMAGE_NOTE);
    }
}

fn sort_name(sort: Sort) -> &'static str {
    match sort {
        Sort::Length => "Length",
        Sort::Alphabetical => "A–Z",
        Sort::Scrabble => "Score",
        Sort::Damage => "Damage",
        Sort::DamagePerSecond => "Damage per second",
        Sort::Range => "Range",
        Sort::Health => "Health",
        Sort::HarvestRate => "Harvest rate",
    }
}

fn field_name(ui: &mut Ui, name: &str) -> egui::Id {
    ui.label(RichText::new(name).size(SMALL).color(MUTED)).id
}

/// Fills the list's place when there is no list.
fn message(ui: &mut Ui, art: Art, title: &str, extra: impl FnOnce(&mut Ui)) {
    let height = ui.available_height();
    ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
        ui.vertical_centered(|ui| {
            ui.set_max_width((ui.available_width() - 2.0 * EDGE).min(380.0));
            // A little above the middle looks centred.
            ui.add_space(((height - 230.0) * 0.4).max(12.0));
            tile_art(ui, art);
            ui.add_space(8.0);
            ui.label(RichText::new(title).font(bold(TITLE)));
            extra(ui);
        });
    });
}

/// Each stat with its name above it, in as many columns as fit.
fn stats(ui: &mut Ui, stats: &[(&str, String)]) {
    const NARROWEST: f32 = 92.0;
    const GAP: f32 = 8.0;
    const HEIGHT: f32 = 38.0;
    let available = ui.available_width();
    let columns = ((available + GAP) / (NARROWEST + GAP)).floor().max(1.0);
    let step = (available + GAP) / columns;
    let mut cells = Vec::new();
    let (mut column, mut row) = (0.0, 0.0);
    for (name, value) in stats {
        let painter = ui.painter();
        let name = painter.layout_no_wrap((*name).to_owned(), regular(SMALL), MUTED);
        let value = painter.layout_no_wrap(value.clone(), bold(WORD), TEXT);
        // Long ones take the space of several.
        let wanted = name.size().x.max(value.size().x) + GAP;
        let span = (wanted / step).ceil().clamp(1.0, columns);
        if column + span > columns {
            column = 0.0;
            row += 1.0;
        }
        cells.push((vec2(column * step, row * HEIGHT), name, value));
        column += span;
    }
    let size = vec2(available, (row + 1.0) * HEIGHT);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    for (index, (offset, name, value)) in cells.into_iter().enumerate() {
        let place = Rect::from_min_size(rect.min + offset, vec2(step - GAP, HEIGHT));
        let text = format!("{}: {}", name.text(), value.text());
        let response = ui.interact(place, ui.scope_id().with(("stat", index)), Sense::hover());
        response.widget_info(|| WidgetInfo::labeled(Role::Label, true, &text));
        if name.text() == "Damage/s" {
            response.on_hover_text(DAMAGE_NOTE);
        }
        let below = place.min + vec2(0.0, name.size().y + 1.0);
        ui.painter().galley(place.min, name, MUTED);
        ui.painter().galley(below, value, TEXT);
    }
}

/// Where each row of the list is. Headings and the best word are taller than the rest.
struct RowPlaces {
    count: usize,
    /// The height of a word's row, apart from the best one's.
    height: f32,
    /// The positions of the headings among the rows.
    headings: Vec<usize>,
    /// The position of the first word, which the current order puts above all others.
    best: usize,
}

impl RowPlaces {
    fn new(rows: &[Row], height: f32) -> Self {
        let mut headings = Vec::new();
        let mut next = 0;
        while let Some(Row::Header { count, .. }) = rows.get(next) {
            headings.push(next);
            next += count + 1;
        }
        Self {
            count: rows.len(),
            height,
            best: usize::from(!headings.is_empty()),
            headings,
        }
    }

    /// The top of a row, or the bottom of the row before it.
    fn top(&self, index: usize) -> f32 {
        let headings = self.headings.partition_point(|&heading| heading < index);
        let best = if index > self.best { BEST_EXTRA } else { 0.0 };
        index as f32 * self.height + headings as f32 * (HEADING_HEIGHT - self.height) + best
    }

    /// The row at a height.
    fn at(&self, y: f32) -> usize {
        let (mut low, mut high) = (0, self.count);
        while low < high {
            let middle = usize::midpoint(low, high);
            if self.top(middle + 1) <= y {
                low = middle + 1;
            } else {
                high = middle;
            }
        }
        low
    }

    /// The heading of the group a row is in.
    fn heading_before(&self, index: usize) -> Option<usize> {
        let after = self.headings.partition_point(|&heading| heading <= index);
        self.headings[..after].last().copied()
    }
}

/// Column positions. All but `word` are the right edges of their columns. Those that are `None` do
/// not fit in this window or say the same as another one.
struct Columns {
    word: f32,
    len: Option<f32>,
    score: Option<f32>,
    /// The number the list is sorted by.
    value: f32,
    effect: f32,
    /// The marker next to the word says it too.
    kind: Option<f32>,
}

impl Columns {
    /// `has_lengths` says that there are headings with the lengths.
    fn new(rect: Rect, sort: Sort, has_lengths: bool) -> Self {
        // In a wide window the numbers stay close enough to the word to be read as one row.
        let right = (rect.right() - EDGE).min(rect.left() + 600.0);
        let has_kind = rect.width() >= 560.0;
        let effect = if has_kind { right - 80.0 } else { right };
        let value = effect - 106.0;
        let (near, far) = (value - 70.0, value - 114.0);
        let has_near = rect.width() >= 430.0;
        let has_far = rect.width() >= 500.0;
        let (len, score) = match sort {
            _ if has_lengths => (None, None),
            Sort::Length | Sort::Alphabetical | Sort::Scrabble => (has_near.then_some(near), None),
            _ => (has_far.then_some(far), has_near.then_some(near)),
        };
        Self {
            word: rect.left() + EDGE,
            len,
            score,
            value,
            effect,
            kind: has_kind.then_some(right),
        }
    }

    /// Where the numbers begin, given the width of the main one.
    fn numbers(&self, value_width: f32) -> f32 {
        let others = self.len.or(self.score);
        others.map_or(self.value - value_width, |right| right - 20.0)
    }
}

fn column_titles(ui: &mut Ui, sort: Sort, has_lengths: bool) {
    let size = vec2(ui.available_width(), 22.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let columns = Columns::new(rect, sort, has_lengths);
    let title = |x: f32, align: Align2, text: &str, sorted: bool| {
        let color = if sorted { AMBER } else { MUTED };
        let place = pos2(x, rect.center().y);
        ui.painter().text(place, align, text, regular(SMALL), color);
    };
    title(columns.word, Align2::LEFT_CENTER, "Word", false);
    let right = Align2::RIGHT_CENTER;
    if let Some(x) = columns.len {
        title(x, right, "Length", false);
    }
    if let Some(x) = columns.score {
        title(x, right, "Score", false);
    }
    let value = match sort {
        Sort::Length | Sort::Alphabetical | Sort::Scrabble => "Score",
        Sort::Damage => "Damage",
        Sort::DamagePerSecond => "Damage/s",
        Sort::Range => "Range",
        Sort::Health => "Health",
        Sort::HarvestRate => "Harvest/s",
    };
    title(columns.value, right, value, !sort.is_by_length());
    title(columns.effect, right, "Effect", false);
    if let Some(x) = columns.kind {
        title(x, right, "Kind", false);
    }
    let line = Stroke::new(1.0, LINE);
    ui.painter().hline(rect.x_range(), rect.bottom(), line);
}

/// The heading of a group. `text` is what was looked up.
fn group_row(ui: &Ui, painter: &Painter, rect: Rect, group: Group, text: &str, count: usize) {
    let plural = if count == 1 { "" } else { "s" };
    let amount = format!("{} word{plural}", grouped(count));
    let name = match group {
        Group::Length(len) => format!("{len} letters"),
        Group::StartsWith => format!("Starts with {text}"),
        Group::Contains => format!("Contains {text}"),
    };
    heading_row(ui, painter, rect, &name, &amount);
}

fn heading_row(ui: &Ui, painter: &Painter, rect: Rect, text: &str, amount: &str) {
    ui.interact(rect, ui.scope_id().with(("heading", text)), Sense::hover())
        .widget_info(|| WidgetInfo::labeled(Role::Label, true, format!("{text}, {amount}")));
    let y = rect.center().y + 3.0;
    let left = pos2(rect.left() + EDGE, y);
    let drawn = painter.text(left, Align2::LEFT_CENTER, text, bold(BODY), CREAM);
    let next = pos2(drawn.right() + 8.0, y);
    let drawn = painter.text(next, Align2::LEFT_CENTER, amount, regular(SMALL), MUTED);
    let line = drawn.right() + 10.0..=rect.right() - EDGE;
    painter.hline(line, y, Stroke::new(1.0, LINE));
}

/// The words of a combo, in as many lines as they need, and the letters left over.
struct ComboRow<'a> {
    combo: &'a Combo,
    /// Its place among all combos.
    index: usize,
    words: &'a [Word],
    selected: Option<usize>,
    scroll_here: bool,
}

impl ComboRow<'_> {
    /// `clicked` gets the place of the combo and the word.
    fn show(&self, ui: &mut Ui, clicked: &mut Option<(usize, usize)>, hovered: &mut Option<usize>) {
        const PADDING: f32 = 8.0;
        const ABOVE: f32 = 5.0;
        let width = ui.available_width();
        let mut at = vec2(EDGE - PADDING, ABOVE);
        // Moves on by one item, to the next line if it does not fit in this one.
        let mut place = |item: f32| {
            if at.x + item > width - EDGE + PADDING && at.x > EDGE {
                at = vec2(EDGE - PADDING, at.y + ROW_HEIGHT);
            }
            let start = at;
            at.x += item;
            start
        };
        let painter = ui.painter().clone();
        let small = |text: String| painter.layout_no_wrap(text, regular(SMALL), MUTED);
        let mut items = Vec::with_capacity(self.combo.words.len());
        for item in &self.combo.words {
            let text = self.words[item.word].unit.word.clone();
            let text = painter.layout_no_wrap(text, regular(WORD), TEXT);
            let others = (item.others > 0).then(|| small(format!("+{}", item.others)));
            let more = others.as_ref().map_or(0.0, |others| 5.0 + others.size().x);
            let size = PADDING + text.size().x + 6.0 + MARKER_SIZE + more + PADDING;
            items.push((place(size), size, item, text, others));
        }
        let left = self.combo.left.text();
        let left = (!left.is_empty()).then(|| {
            let text = small(format!("leaves {left}"));
            (place(PADDING + text.size().x + PADDING), text)
        });

        let height = at.y + ROW_HEIGHT + ABOVE;
        let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
        if self.scroll_here {
            ui.scroll_to_rect(rect, None);
        }
        if !ui.is_rect_visible(rect) {
            return;
        }
        let line = Stroke::new(1.0, SURFACE);
        painter.hline(rect.shrink2(vec2(EDGE, 0.0)).x_range(), rect.bottom(), line);
        let middle = |offset: Vec2, x: f32| rect.min + offset + vec2(x, ROW_HEIGHT / 2.0);
        let draw = |x: Pos2, text: Arc<egui::Galley>| {
            let place = Align2::LEFT_CENTER.anchor_size(x, text.size());
            painter.galley(place.min, text, TEXT);
            place.right()
        };
        for (at, (offset, size, item, text, others)) in items.into_iter().enumerate() {
            let word = &self.words[item.word];
            let place = Rect::from_min_size(rect.min + offset, vec2(size, ROW_HEIGHT)).shrink(1.0);
            let id = ui.scope_id().with(("combo", self.index, at));
            let mut response = ui.interact(place, id, Sense::click());
            let selected = self.selected == Some(item.word);
            response.widget_info(|| {
                let label = format!("{}, {}", word.unit.word, kind_name(word.unit.kind));
                WidgetInfo::selected(Role::Button, true, selected, label)
            });
            let pointed = response.hovered() || response.has_focus();
            if pointed || selected {
                let fill = if selected { RAISED } else { SURFACE };
                painter.rect_filled(place, 6, fill);
            }
            if selected || response.has_focus() {
                let ring = Stroke::new(1.0, AMBER);
                painter.rect_stroke(place, 6, ring, StrokeKind::Inside);
            }
            let right = draw(middle(offset, PADDING), text);
            let marker = pos2(right + 6.0 + MARKER_SIZE / 2.0, place.center().y);
            paint_marker(&painter, marker, word.unit.kind);
            if let Some(others) = others {
                draw(marker + vec2(MARKER_SIZE / 2.0 + 5.0, 0.0), others);
                let hint = match item.others {
                    1 => "Another word has the same letters. Click to see it.".to_owned(),
                    count => {
                        format!("{count} more words have the same letters. Click to see them.")
                    }
                };
                response = response.on_hover_text(hint);
            }
            if pointed {
                *hovered = Some(item.word);
            }
            if response.gained_focus() {
                response.scroll_to_me(None);
            }
            if response.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                *clicked = Some((self.index, item.word));
            }
        }
        if let Some((offset, text)) = left {
            draw(middle(offset, PADDING), text);
        }
    }
}

struct WordRow<'a> {
    word: &'a Word,
    selected: bool,
    /// Whether this is the top word of the current order.
    best: bool,
    sort: Sort,
    has_lengths: bool,
    /// Given if the row is to say which letters are missing from it.
    hand: Option<&'a LetterCounts>,
    filters: &'a Filters,
}

impl WordRow<'_> {
    fn paint(&self, ui: &Ui, painter: &Painter, rect: Rect, response: &Response) {
        let unit = &self.word.unit;
        let does = summary(unit, self.filters).map(|(first, others)| match others {
            0 => first,
            _ => format!("{first} +{others}"),
        });
        let missing = self.hand.map(|hand| self.word.letters.missing_from(hand));
        let spelled = missing.map(|missing| match missing.total() {
            0 => ("in your hand".to_owned(), GOOD),
            _ => (needs(&missing), MUTED),
        });
        response.widget_info(|| {
            let cursed = if self.word.cursed { ", cursed" } else { "" };
            let does = does.as_ref().map(|does| format!(", {does}"));
            let does = does.unwrap_or_default();
            let spelled = spelled.as_ref().map(|(text, _)| format!(", {text}"));
            let spelled = spelled.unwrap_or_default();
            let kind = kind_name(unit.kind);
            let label = format!("{}, {kind}{cursed}{does}{spelled}", unit.word);
            WidgetInfo::selected(Role::Button, true, self.selected, label)
        });

        let pointed = response.hovered() || response.has_focus();
        let hover = ui.ctx().animate_bool_responsive(response.id, pointed);
        let chosen_id = response.id.with("chosen");
        let chosen = ui.ctx().animate_bool_responsive(chosen_id, self.selected);
        let back = rect.shrink2(vec2(6.0, 0.0));
        if hover > 0.0 || chosen > 0.0 {
            let fill = SURFACE.lerp_to_gamma(RAISED, chosen);
            painter.rect_filled(back, 6, fill.gamma_multiply(hover.max(chosen)));
        }
        if chosen > 0.0 {
            let half = back.height() / 2.0 * chosen - 4.0;
            let bar = Rect::from_x_y_ranges(
                back.left()..=back.left() + 3.0,
                back.center().y - half..=back.center().y + half,
            );
            painter.rect_filled(bar, 2, AMBER);
        }
        if response.has_focus() {
            let ring = Stroke::new(1.5, AMBER);
            painter.rect_stroke(back, 6, ring, StrokeKind::Inside);
        }

        let columns = Columns::new(rect, self.sort, self.has_lengths);
        // The word moves up to make room for the line below it.
        let y = rect.center().y - if spelled.is_some() { 7.0 } else { 0.0 };
        let layout = |text: String, font, color| painter.layout_no_wrap(text, font, color);
        let right = |x: f32, text: Arc<egui::Galley>| {
            let place = Align2::RIGHT_CENTER.anchor_size(pos2(x, y), text.size());
            painter.galley(place.min, text, TEXT);
        };
        let value = self.sort.value(unit).map_or("-".to_owned(), |value| {
            ((value * 10.0).round() / 10.0).to_string()
        });
        let value = if self.sort.is_by_length() {
            layout(value, regular(BODY), MUTED)
        } else {
            layout(value, bold(WORD), TEXT)
        };
        let cursed = self
            .word
            .cursed
            .then(|| layout("cursed".to_owned(), regular(SMALL), CORAL));

        // Moves aside a little, to show that the row can be clicked.
        let left = columns.word + 4.0 * hover.max(chosen);
        let after = 8.0 + MARKER_SIZE + cursed.as_ref().map_or(0.0, |text| 7.0 + text.size().x);
        let room = columns.numbers(value.size().x) - 8.0 - after - columns.word - 4.0;
        let (font, size): (fn(f32) -> egui::FontId, f32) = if self.best {
            (bold, HERO)
        } else {
            (regular, WORD)
        };
        let mut word = layout(unit.word.clone(), font(size), TEXT);
        if word.size().x > room {
            // Rounded down, because sizes in between are drawn less sharply.
            let size = (size * room / word.size().x).floor();
            word = layout(unit.word.clone(), font(size), TEXT);
        }
        let place = Align2::LEFT_CENTER.anchor_size(pos2(left, y), word.size());
        painter.galley(place.min, word, TEXT);
        let marker = pos2(place.right() + 8.0 + MARKER_SIZE / 2.0, y);
        paint_marker(painter, marker, unit.kind);
        if let Some(text) = cursed {
            let left = marker + vec2(MARKER_SIZE / 2.0 + 7.0, 0.0);
            let place = Align2::LEFT_CENTER.anchor_size(left, text.size());
            painter.galley(place.min, text, CORAL);
        }

        if let Some((text, color)) = spelled {
            // The numbers are on the line above, but the marker of the row is the limit here too.
            let room = columns.numbers(value.size().x) - 8.0 - columns.word;
            let mut line = layout(text, regular(SMALL), color);
            if line.size().x > room {
                let missing = missing.map_or(0, |missing| missing.total());
                line = layout(format!("needs {missing} letters"), regular(SMALL), color);
            }
            let below = pos2(left, place.bottom() + line.size().y / 2.0 - 1.0);
            let place = Align2::LEFT_CENTER.anchor_size(below, line.size());
            painter.galley(place.min, line, color);
        }

        right(columns.value, value);
        let small = |text: String| layout(text, regular(BODY), MUTED);
        if let Some(x) = columns.len {
            right(x, small(unit.word.len().to_string()));
        }
        if let Some(x) = columns.score {
            right(x, small(unit.scrabble.to_string()));
        }
        if let Some(does) = does {
            right(columns.effect, layout(does, regular(SMALL), TEXT));
        }
        if let Some(x) = columns.kind {
            right(x, small(kind_name(unit.kind).to_owned()));
        }
    }
}

#[cfg(test)]
mod tests {
    use tob_capture::{Event, Status};

    use super::*;
    use crate::board::Board;
    use crate::scan::Problem;
    use crate::scan::tests::hand;
    use crate::state::tests::{LIST, ready};
    use crate::theme::kind_color;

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
            focus_look_up: false,
            scroll_to_top: false,
            show_selected: false,
            show_combo: None,
            filters_open: false,
            hovered: None,
            mod_letters: None,
            hand_since: LONG_AGO,
            list_since: LONG_AGO,
            selected_since: LONG_AGO,
            saved: None,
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
                app.window
                    .map_or(vec2(440.0, 680.0), |w| vec2(w.width, w.height)),
            )),
            events,
            ..Default::default()
        };
        if ctx.cumulative_pass_nr() == 0 {
            theme::apply(ctx, false);
        }
        app.poll_game(ctx);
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
        assert!(has_text(&output, "283 words"));
        assert!(has_text(&output, "7 letters"));
    }

    #[test]
    fn always_on_top_can_be_turned_on_and_off() {
        let ctx = egui::Context::default();
        let mut app = app("");
        // The panel only has its full height in the second frame.
        run(&ctx, &mut app, vec![]);
        for level in [WindowLevel::AlwaysOnTop, WindowLevel::Normal] {
            click(&ctx, &mut app, MORE);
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
    fn a_wide_window_shows_the_filters_and_stats_at_the_side() {
        let ctx = egui::Context::default();
        let mut app = app("retains");
        app.window = Some(Window {
            x: 0.0,
            y: 0.0,
            width: 1000.0,
            height: 700.0,
        });
        let output = run(&ctx, &mut app, vec![]);
        for name in ["Min length", "Max length", "Min score", "Max score"] {
            assert!(has_text(&output, name));
        }
        let output = click(&ctx, &mut app, "nastier");
        assert!(!has_text(&output, "Budget"));
        let output = run(&ctx, &mut app, vec![]);
        let (_, place) = texts(&output)
            .into_iter()
            .find(|(text, _)| text == "Budget")
            .unwrap();
        assert!(place.left() > 600.0);
        click(&ctx, &mut app, "Close");
        assert_eq!(app.state.selected(), None);
    }

    #[test]
    fn rows_are_found_by_their_height() {
        let state = ready("retains");
        for rows in [&state.results().rows[..], &state.results().rows[1..5], &[]] {
            let places = RowPlaces::new(rows, ROW_HEIGHT);
            for index in 0..rows.len() {
                assert!(places.top(index) < places.top(index + 1));
                assert_eq!(places.at(places.top(index)), index);
                assert_eq!(places.at(places.top(index + 1) - 0.5), index);
            }
        }
        // 7 letters: 9 words. 6 letters: 33 words.
        let places = RowPlaces::new(&state.results().rows, ROW_HEIGHT);
        assert_eq!(places.headings[..3], [0, 10, 44]);
        assert_eq!(places.heading_before(9), Some(0));
        assert_eq!(places.heading_before(10), Some(10));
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
    fn hide_cursed_and_only_cursed_turn_each_other_off() {
        let ctx = egui::Context::default();
        let mut app = app("goon");
        // Tall enough to show all filters without scrolling.
        app.window = window(440.0, 1100.0);
        run(&ctx, &mut app, vec![]);
        click(&ctx, &mut app, "Filters");
        for (label, expected) in [
            ("Only cursed", (false, true)),
            ("Hide cursed", (true, false)),
            ("Only cursed", (false, true)),
            ("Only cursed", (false, false)),
        ] {
            click(&ctx, &mut app, label);
            let filters = &app.state.query.filters;
            assert_eq!((filters.hide_cursed, filters.only_cursed), expected);
            // The button counts the filters in use.
            let used = has_text(&run(&ctx, &mut app, vec![]), "1");
            assert_eq!(used, expected != (false, false));
        }
    }

    #[test]
    fn a_typed_maximum_does_not_go_below_the_minimum() {
        let ctx = egui::Context::default();
        let mut app = app("retains");
        app.window = Some(Window {
            x: 0.0,
            y: 0.0,
            width: 1000.0,
            height: 1100.0,
        });
        app.state.query.filters.min_len = 4;
        app.state.query.filters.max_len = 13;
        for (shown, typed, expected) in [("13", "6", 6), ("6", "2", 4)] {
            click(&ctx, &mut app, shown);
            run(&ctx, &mut app, vec![]);
            run(&ctx, &mut app, vec![egui::Event::Text(typed.into())]);
            // Clicking elsewhere ends the typing.
            click(&ctx, &mut app, "Max length");
            run(&ctx, &mut app, vec![]);
            assert_eq!(app.state.query.filters.max_len, expected);
            assert_eq!(app.state.query.filters.min_len, 4);
        }
    }

    #[test]
    fn hidden_results_offer_a_filter_reset() {
        let ctx = egui::Context::default();
        let mut app = app("retains");
        app.state.query.filters.min_len = 8;
        click(&ctx, &mut app, "Reset filters");
        assert!(has_text(&run(&ctx, &mut app, vec![]), "283 words"));
    }

    #[test]
    fn all_filters_can_be_cleared_with_a_button() {
        // The filters are behind a button in the first two, and at the side in the last.
        for (width, height) in [(360.0, 480.0), (440.0, 680.0), (1000.0, 900.0)] {
            let ctx = egui::Context::default();
            let mut app = app("retains");
            app.window = window(width, height);
            app.state.query.sort = Sort::Alphabetical;
            run(&ctx, &mut app, vec![]);
            if width < WIDE {
                click(&ctx, &mut app, "Filters");
                // The drawer opens over a few frames.
                for _ in 0..30 {
                    run(&ctx, &mut app, vec![]);
                }
            }
            let filters = &mut app.state.query.filters;
            filters.min_len = 5;
            filters.starts_with = "r".to_owned();
            filters.hide_cursed = true;
            filters.effects = vec![Effect::Crit];
            filters.kinds.mods = false;
            click(&ctx, &mut app, "Clear filters");
            assert_eq!(app.state.query.filters, Filters::default(), "at {width}");
            // Only the filters are cleared.
            assert_eq!(app.state.query.hand, "retains");
            assert_eq!(app.state.query.sort, Sort::Alphabetical);
            assert!(has_text(&run(&ctx, &mut app, vec![]), "283 words"));
        }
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
    fn a_failed_load_offers_a_folder_to_choose() {
        let ctx = egui::Context::default();
        let mut app = app("");
        app.state
            .finish_loading(Err(LoadFailure::Unusable("bad file".to_owned())));
        click(&ctx, &mut app, "Choose the game's folder…");
        assert!(std::mem::take(&mut app.choose_folder));

        app.folder_chosen(Path::new("no-such-folder"), &ctx);
        let refused = "The word files are not in that folder. Try another one.";
        assert!(has_text(&run(&ctx, &mut app, vec![]), refused));
        assert_eq!(app.settings().words_folder, None);

        // The repo has copies of the files, in its `game-data` folder.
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
        run(&ctx, &mut app, vec![]);
        app.game.receive(Event::Status(Status::NotRunning));
        assert!(has_text(&run(&ctx, &mut app, vec![]), "Game not running"));

        click(&ctx, &mut app, MORE);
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
        assert!(app.game.scan_state().scanning);
        app.game.finish_scan(Ok(hand("RETAINS")));
        let output = run(&ctx, &mut app, vec![]);
        assert_eq!(app.state.query.hand, "RETAINS");
        assert!(has_text(&output, "283 words"));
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
        click(&ctx, &mut app, MORE);
        click(&ctx, &mut app, "Change scan key");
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
        // On the Scan button.
        assert!(has_text(&run(&ctx, &mut app, vec![]), "Ctrl+F9"));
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
        for sort in Sort::ALL {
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

    fn window(width: f32, height: f32) -> Option<Window> {
        Some(Window {
            x: 0.0,
            y: 0.0,
            width,
            height,
        })
    }

    #[test]
    fn nothing_in_a_row_overlaps_in_the_smallest_window() {
        // Wide letters, the highest damage per second, several effects, and a cursed word.
        let long = [
            "commandeering",
            "psychophysicist",
            "unselfconscious",
            "phytoplanktonic",
            "winterizing",
            "motherfucking",
        ];
        for width in [360.0, 430.0, 440.0, 500.0, 560.0, 700.0] {
            let ctx = egui::Context::default();
            let mut app = app("");
            app.window = window(width, 680.0);
            for sort in Sort::ALL {
                for word in long {
                    app.state.query.hand = word.to_owned();
                    app.state.query.sort = sort;
                    app.state.query.filters.min_len = word.len();
                    let output = run(&ctx, &mut app, vec![]);
                    let drawn = texts(&output);
                    let title = drawn.iter().find(|(text, _)| text == "Effect");
                    let top = title.expect("the list should have titles").1.top();
                    let mut row_texts: Vec<_> = drawn
                        .iter()
                        .filter(|(text, place)| {
                            !text.is_empty() && place.top() >= top - 1.0 && place.bottom() < 630.0
                        })
                        .collect();
                    assert!(row_texts.iter().any(|(text, _)| text == word));
                    row_texts.sort_by(|a, b| a.1.left().total_cmp(&b.1.left()));
                    for (index, (a, a_place)) in row_texts.iter().enumerate() {
                        assert!(a_place.left() >= 0.0 && a_place.right() <= width, "{a}");
                        for (b, b_place) in &row_texts[index + 1..] {
                            let same_row = (a_place.center().y - b_place.center().y).abs() < 6.0;
                            assert!(
                                !same_row || a_place.right() <= b_place.left(),
                                "{a:?} and {b:?} overlap at {width}, {sort:?}"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn rows_say_what_a_word_does() {
        let ctx = egui::Context::default();
        // A harvester of ore with a harvest aura.
        let output = run(&ctx, &mut app("you"), vec![]);
        assert!(has_text(&output, "ore +1"));
    }

    #[test]
    fn clicking_an_effect_shows_the_words_that_have_it() {
        let ctx = egui::Context::default();
        let mut app = app("retains");
        app.state.query.filters.resources = vec![Resource::Ore];
        app.state.query.filters.kinds.harvester = false;
        app.state.query.filters.min_len = 5;
        app.state.query.filters.starts_with = "train".to_owned();
        app.state.refresh();
        click(&ctx, &mut app, "train");
        app.state.query.filters.starts_with.clear();
        run(&ctx, &mut app, vec![]);
        let full = effects(&app.state.selected_word().unwrap().unit)
            .into_iter()
            .find(|does| does.short == "splash")
            .unwrap()
            .full;
        click(&ctx, &mut app, &full);
        assert_eq!(app.state.query.filters.effects, [Effect::Splash]);
        assert!(app.state.query.filters.resources.is_empty());
        assert_eq!(app.state.query.filters.min_len, 5);
        run(&ctx, &mut app, vec![]);
        let words = app.state.words();
        let mut shown = app.state.results().rows.iter().filter_map(|row| match row {
            Row::Word(index) => Some(&words[*index]),
            Row::Header { .. } => None,
        });
        let has_splash = |word: &Word| effects(&word.unit).iter().any(|d| d.short == "splash");
        assert!(shown.all(has_splash));
        // A second click goes back.
        click(&ctx, &mut app, &full);
        assert!(app.state.query.filters.effects.is_empty());
    }

    #[test]
    fn a_word_is_played_and_undone_with_buttons() {
        let ctx = egui::Context::default();
        let mut app = app("retainscat");
        app.state.query.filters.starts_with = "retains".to_owned();
        click(&ctx, &mut app, "Scan");
        click(&ctx, &mut app, "retains");
        app.state.query.filters.starts_with.clear();
        run(&ctx, &mut app, vec![]);
        click(&ctx, &mut app, "Played it");
        // It is an edit, so a scan under way must not undo it.
        assert!(!app.game.scan_state().scanning);
        let output = run(&ctx, &mut app, vec![]);
        assert_eq!(app.state.query.hand, "cat");
        // The panel only has room for the new row in the next frame, which must come by itself.
        let delay = output.viewport_output[&egui::ViewportId::ROOT].repaint_delay;
        assert_eq!(delay, Duration::ZERO);
        let output = run(&ctx, &mut app, vec![]);
        assert!(has_text(&output, "Played RETAINS"));
        click(&ctx, &mut app, "Undo");
        assert_eq!(app.state.query.hand, "retainscat");
        assert!(!has_text(&run(&ctx, &mut app, vec![]), "Undo"));
    }

    /// Runs frames until the search for combos is over.
    fn finish_combos(ctx: &egui::Context, app: &mut App) -> egui::FullOutput {
        run(ctx, app, vec![]);
        while app.state.combos().1 == Progress::Searching {
            std::thread::sleep(Duration::from_millis(1));
        }
        run(ctx, app, vec![])
    }

    #[test]
    fn combos_are_listed_in_their_own_tab() {
        let ctx = egui::Context::default();
        let mut app = app("pirebsaknate");
        click(&ctx, &mut app, "Combos");
        let output = finish_combos(&ctx, &mut app);
        assert!(has_text(&output, "All 12 letters used"));
        assert!(has_text(&output, "These are the best 200."));
        assert!(has_text(&output, "No letters left"));

        // A word shows its stats, and those with the same letters.
        app.state.query.hand = "retains".to_owned();
        finish_combos(&ctx, &mut app);
        click(&ctx, &mut app, "anestri");
        assert!(has_text(&run(&ctx, &mut app, vec![]), "Budget"));
        click(&ctx, &mut app, "nastier");
        assert_eq!(app.state.selected_word().unwrap().unit.word, "nastier");

        app.state.query.hand = "retains".repeat(6);
        run(&ctx, &mut app, vec![]);
        let output = run(&ctx, &mut app, vec![]);
        assert!(has_text(&output, "Too many letters for combos"));
    }

    #[test]
    fn a_clicked_word_of_a_combo_stays_in_view() {
        let ctx = egui::Context::default();
        let mut app = app("retainscatx");
        app.state.tab = Tab::Combos;
        let drawn = texts(&finish_combos(&ctx, &mut app));
        let low = drawn.iter().filter(|(_, place)| place.bottom() < 630.0);
        let words = low.filter(|(text, _)| app.state.words().iter().any(|w| w.unit.word == *text));
        let lowest = words.max_by(|a, b| a.1.top().total_cmp(&b.1.top()));
        let (word, place) = lowest.unwrap().clone();
        click(&ctx, &mut app, &word);
        for _ in 0..4 {
            run(&ctx, &mut app, vec![]);
        }
        let drawn = texts(&run(&ctx, &mut app, vec![]));
        let top_of = |wanted: &str| {
            let found = drawn.iter().find(|(text, _)| text == wanted);
            found.map(|(_, place)| place.top())
        };
        let details = top_of("Played it").unwrap();
        assert!(place.top() > details, "it would not have been covered");
        assert!(top_of(&word).unwrap() < details - 40.0);
    }

    #[test]
    fn combos_can_be_limited_to_those_with_a_word() {
        let ctx = egui::Context::default();
        let mut app = app("retainscatx");
        app.state.query.filters.starts_with = "retains".to_owned();
        click(&ctx, &mut app, "retains");
        app.state.query.filters.starts_with.clear();
        run(&ctx, &mut app, vec![]);
        // The tab has the same name, but comes first.
        let drawn = texts(&run(&ctx, &mut app, vec![]));
        assert_eq!(drawn.iter().filter(|(text, _)| text == "Combos").count(), 2);
        app.state.set_combos_with(app.state.selected());
        click(&ctx, &mut app, "Combos");
        assert!(has_text(
            &finish_combos(&ctx, &mut app),
            "Only with RETAINS"
        ));
        click(&ctx, &mut app, "Show all");
        assert_eq!(app.state.combos_with(), None);

        // The word's stats move up a little once that row is gone.
        run(&ctx, &mut app, vec![]);
        run(&ctx, &mut app, vec![]);
        let output = run(&ctx, &mut app, vec![]);
        let drawn = texts(&output);
        let (_, button) = drawn.iter().rfind(|(text, _)| text == "Combos").unwrap();
        for pressed in [true, false] {
            let press = egui::Event::PointerButton {
                pos: button.center(),
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            };
            run(
                &ctx,
                &mut app,
                vec![egui::Event::PointerMoved(button.center())],
            );
            run(&ctx, &mut app, vec![press]);
        }
        assert_eq!(app.state.combos_with(), app.state.selected());
    }

    #[test]
    fn letters_that_would_help_are_listed() {
        let ctx = egui::Context::default();
        let mut app = app("bdgorstu");
        click(&ctx, &mut app, "One more letter");
        let output = run(&ctx, &mut app, vec![]);
        assert!(has_text(&output, "+305"));
        // It also helps while nothing can be spelled.
        app.state.query.hand = "zo".to_owned();
        run(&ctx, &mut app, vec![]);
        assert_eq!(app.state.view(), View::NoWords);
        assert!(has_text(&run(&ctx, &mut app, vec![]), "zoo"));
        app.state.query.hand.clear();
        run(&ctx, &mut app, vec![]);
        let output = run(&ctx, &mut app, vec![]);
        assert!(has_text(&output, "What can you spell?"));
    }

    #[test]
    fn combos_fit_in_any_window() {
        for width in [360.0, 440.0, 760.0, 1000.0] {
            let ctx = egui::Context::default();
            let mut app = app("pirebsaknateqvvyw");
            app.window = window(width, 900.0);
            app.state.tab = Tab::Combos;
            let output = finish_combos(&ctx, &mut app);
            let drawn = texts(&output);
            let (_, heading) = drawn
                .iter()
                .find(|(text, _)| text.ends_with("left") && !text.contains(" of "))
                .expect("the list should have a heading");
            let limit = if width >= WIDE {
                width - (width * 0.32).clamp(300.0, 400.0)
            } else {
                width
            };
            let list: Vec<_> = drawn
                .iter()
                .filter(|(text, place)| {
                    !text.is_empty()
                        && place.top() > heading.bottom()
                        && place.bottom() < 850.0
                        && place.left() < limit
                })
                .collect();
            assert!(list.len() > 20);
            for (at, (a, a_place)) in list.iter().enumerate() {
                assert!(a_place.left() >= 0.0 && a_place.right() <= limit, "{a}");
                for (b, b_place) in &list[at + 1..] {
                    let apart = !a_place.shrink(1.0).intersects(b_place.shrink(1.0));
                    assert!(apart, "{a:?} and {b:?} overlap at {width}");
                }
            }
        }
    }

    /// Run with `cargo test --release -p tob-app -- --ignored --nocapture _times`.
    #[test]
    #[ignore = "a measurement, not a check"]
    fn combo_frame_times() {
        for hand in [
            "vgneoxtrhagumtiltsojrvysotabmdqanb",
            "aaaeeeeiiiooouuuaaeeiioouurstlnbcd",
        ] {
            let ctx = egui::Context::default();
            let mut app = app(hand);
            app.state.tab = Tab::Combos;
            let start = Instant::now();
            let mut times = Vec::new();
            let mut first = None;
            while app.state.combos().1 == Progress::Searching {
                times.push(frame(&ctx, &mut app, vec![]));
                if first.is_none() && !app.state.combos().0.is_empty() {
                    first = Some(start.elapsed());
                }
                std::thread::sleep(Duration::from_millis(4));
            }
            let (total, end) = (start.elapsed(), app.state.combos());
            times.sort();
            println!(
                "{hand}: first after {first:.1?}, {:?} with {} after {total:.1?}",
                end.1,
                end.0.len(),
            );
            println!(
                "  {} frames: median {:.2?}, 99% under {:.2?}, worst {:.2?}",
                times.len(),
                times[times.len() / 2],
                times[times.len() * 99 / 100],
                times[times.len() - 1],
            );
        }
    }

    #[test]
    fn filters_are_offered_only_for_the_kinds_shown() {
        let ctx = egui::Context::default();
        let mut app = app("retains");
        app.window = window(1000.0, 900.0);
        assert!(has_text(&run(&ctx, &mut app, vec![]), "Crystal"));
        app.state.query.filters.effects = vec![Effect::Crit, Effect::HarvestAura];
        click(&ctx, &mut app, "Any of 2");
        run(&ctx, &mut app, vec![]);
        // Choosing one leaves the list open for the next.
        click(&ctx, &mut app, "Crit");
        click(&ctx, &mut app, "Chain");
        let chosen = [Effect::HarvestAura, Effect::Chain];
        assert_eq!(app.state.query.filters.effects, chosen);

        app.state.query.filters.kinds.harvester = false;
        app.state.query.filters.kinds.mods = false;
        run(&ctx, &mut app, vec![]);
        let output = run(&ctx, &mut app, vec![]);
        assert!(!has_text(&output, "Crystal"));
        assert!(!has_text(&output, "Harvest aura"));
        assert_eq!(app.state.query.filters.in_use(), 1);
    }

    fn looking_up(hand: &str, text: &str) -> App {
        let mut app = app(hand);
        app.focus_letters = false;
        app.state.tab = Tab::LookUp;
        app.state.look_up = text.to_owned();
        app
    }

    #[test]
    fn typing_in_the_look_up_tab_leaves_the_hand_alone() {
        let ctx = egui::Context::default();
        let mut app = app("bdgorstu");
        click(&ctx, &mut app, "Look up");
        run(&ctx, &mut app, vec![]);
        let output = run(&ctx, &mut app, vec![egui::Event::Text("Baby".into())]);
        assert_eq!(app.state.look_up, "Baby");
        assert_eq!(app.state.query.hand, "bdgorstu");
        assert!(has_text(&output, "BABY is a playable word."));
        assert!(has_text(&output, "Starts with BABY"));
        // It has one B already.
        assert!(has_text(&output, "needs A, B, Y"));

        let output = run(&ctx, &mut app, vec![egui::Event::Text("qq".into())]);
        assert!(has_text(&output, "BABYQQ is not a playable word."));
        assert!(has_text(&output, "No word contains this"));
        click(&ctx, &mut app, "Clear");
        let output = run(&ctx, &mut app, vec![]);
        // The first one is that of the hand.
        assert_eq!(app.state.query.hand, "");
        assert!(has_text(&output, "No word contains this"));
        app.state.look_up.clear();
        let output = run(&ctx, &mut app, vec![]);
        assert!(has_text(&output, "195,232 words"));
        // Without a hand, nothing is said about it.
        assert!(
            !texts(&output)
                .iter()
                .any(|(text, _)| text.starts_with("needs"))
        );
    }

    #[test]
    fn only_words_in_the_hand_can_be_played_after_looking_them_up() {
        let ctx = egui::Context::default();
        for (hand, can_play) in [("catx", true), ("ca", false), ("", false)] {
            // In capitals, so that the click is on the word and not on the text field.
            let mut app = looking_up(hand, "CAT");
            click(&ctx, &mut app, "cat");
            let output = run(&ctx, &mut app, vec![]);
            assert!(has_text(&output, "Budget"));
            assert_eq!(has_text(&output, "Played it"), can_play);
            assert_eq!(has_text(&output, "in your hand"), can_play);
            assert_eq!(has_text(&output, "Your hand needs T."), hand == "ca");
        }
    }

    #[test]
    fn clicking_an_effect_filters_the_words_looked_up() {
        let ctx = egui::Context::default();
        let mut app = looking_up("dog", "TRAIN");
        click(&ctx, &mut app, "train");
        run(&ctx, &mut app, vec![]);
        let before = app.state.results().shown;
        let does = effects(&app.state.selected_word().unwrap().unit);
        let splash = does.into_iter().find(|does| does.short == "splash");
        click(&ctx, &mut app, &splash.unwrap().full);
        run(&ctx, &mut app, vec![]);
        assert_eq!(app.state.tab, Tab::LookUp);
        assert_eq!(app.state.query.filters.effects, [Effect::Splash]);
        assert!((1..before).contains(&app.state.results().shown));
        assert_eq!(app.state.look_up, "TRAIN");
        assert_eq!(app.state.query.hand, "dog");
    }

    #[test]
    fn a_scan_does_not_scroll_the_words_looked_up() {
        let ctx = egui::Context::default();
        let mut app = looking_up("dog", "");
        run(&ctx, &mut app, vec![]);
        app.scroll_to_top = false;
        app.state.query.hand = "cat".to_owned();
        assert!(app.refresh());
        assert!(!app.scroll_to_top);
        app.state.tab = Tab::Words;
        app.state.query.hand = "dog".to_owned();
        assert!(app.refresh());
        assert!(app.scroll_to_top);
    }

    #[test]
    fn matching_mods_are_listed_by_the_letters_they_would_use() {
        // Each window is drawn once before the click, because the list only has its place once the
        // panels above it have their full height. The mods come after the stats, so it is a little
        // taller than usual.
        let after = "Matching mods, spelled along with CASTLE:";
        let built = "Matching mods, only if CASTLE is already built:";
        for (hand, shown) in [
            ("castlebouncy", [true, false]),
            ("castlebouny", [false, true]),
            ("bouncy", [false, true]),
            ("castle", [false, false]),
        ] {
            let ctx = egui::Context::default();
            // In capitals, so that the hand is not clicked instead of the word.
            let mut app = looking_up(&hand.to_uppercase(), "CASTLE");
            app.window = window(440.0, 800.0);
            run(&ctx, &mut app, vec![]);
            click(&ctx, &mut app, "castle");
            // The details only have their full height in the second frame.
            run(&ctx, &mut app, vec![]);
            let output = run(&ctx, &mut app, vec![]);
            assert_eq!([after, built].map(|t| has_text(&output, t)), shown);
            let others = if shown == [false; 2] {
                "4 matching mods that your hand cannot spell"
            } else {
                "3 more matching mods that your hand cannot spell"
            };
            assert!(has_text(&output, others), "{hand}");
        }
        // Without a hand, all of them are shown at once.
        let ctx = egui::Context::default();
        let mut app = looking_up("", "CASTLE");
        app.window = window(440.0, 800.0);
        run(&ctx, &mut app, vec![]);
        click(&ctx, &mut app, "castle");
        // The details only have their full height in the second frame.
        run(&ctx, &mut app, vec![]);
        let drawn = texts(&run(&ctx, &mut app, vec![]));
        for name in ["white", "jumping", "inflatable", "bouncy"] {
            assert!(drawn.iter().any(|(text, _)| text.starts_with(name)));
        }
    }

    #[test]
    fn pointing_at_a_matching_mod_picks_out_its_letters() {
        let ctx = egui::Context::default();
        for (hand, letters) in [("castlebouncy", "castlebouncy"), ("xbouncy", "bouncy")] {
            let mut app = looking_up(hand, "CASTLE");
            app.window = window(440.0, 800.0);
            run(&ctx, &mut app, vec![]);
            click(&ctx, &mut app, "castle");
            // The details only have their full height in the second frame.
            run(&ctx, &mut app, vec![]);
            let drawn = texts(&run(&ctx, &mut app, vec![]));
            let label = drawn.iter().find(|(text, _)| text.starts_with("bouncy"));
            let place = label.expect("the mod should be listed").1.center();
            run(&ctx, &mut app, vec![egui::Event::PointerMoved(place)]);
            run(&ctx, &mut app, vec![]);
            assert_eq!(app.mod_letters.as_deref(), Some(letters));
            let away = egui::Event::PointerMoved(pos2(1.0, 1.0));
            run(&ctx, &mut app, vec![away]);
            run(&ctx, &mut app, vec![]);
            assert_eq!(app.mod_letters, None);
        }
    }

    #[test]
    fn many_matching_mods_fit_in_any_window() {
        for width in [360.0, 440.0, 700.0, 1000.0] {
            let ctx = egui::Context::default();
            // It has the most of all words. The hand can spell many of them, or there is none.
            for hand in ["", "waterdeepsaltyholyfreshcoldundergroundminings"] {
                let mut app = looking_up(hand, "WATER");
                app.window = window(width, 1600.0);
                run(&ctx, &mut app, vec![]);
                click(&ctx, &mut app, "water");
                run(&ctx, &mut app, vec![]);
                let drawn = texts(&run(&ctx, &mut app, vec![]));
                let top = drawn
                    .iter()
                    .find(|(text, _)| text.starts_with("Matching mods"));
                let top = top.unwrap().1.top();
                let wide = width >= WIDE;
                let stats = drawn.iter().find(|(text, _)| text == "Scrabble score");
                assert!(stats.unwrap().1.top() < top);
                // In a wide window, the filters are below them.
                let end = drawn.iter().rfind(|(text, _)| wide && text == "Filters");
                let end = end.map_or(1600.0, |(_, place)| place.top());
                let left = if wide { 600.0 } else { 0.0 };
                let shown = drawn.into_iter().filter(|(text, place)| {
                    !text.is_empty()
                        && place.top() >= top
                        && place.top() < end
                        && place.left() >= left
                });
                let shown: Vec<_> = shown.collect();
                assert!(shown.len() > 5, "{shown:?}");
                assert_apart(&shown, width);
            }
        }
    }

    /// Fails if two of the texts overlap or one is not in the window.
    fn assert_apart(drawn: &[(String, Rect)], width: f32) {
        for (at, (a, a_place)) in drawn.iter().enumerate() {
            let inside = a_place.left() >= 0.0 && a_place.right() <= width;
            assert!(inside, "{a:?} is not inside {width}: {a_place:?}");
            for (b, b_place) in &drawn[at + 1..] {
                let apart = !a_place.shrink(1.0).intersects(b_place.shrink(1.0));
                assert!(apart, "{a:?} and {b:?} overlap at {width}");
            }
        }
    }

    #[test]
    fn the_look_up_tab_fits_in_the_smallest_window() {
        for width in [360.0, 430.0, 440.0, 500.0, 560.0, 700.0] {
            let ctx = egui::Context::default();
            // The hand has none of the letters, or all of them.
            for hand in ["j", "unselfconscious"] {
                let mut app = looking_up(hand, "");
                app.window = window(width, 680.0);
                for text in [
                    "commandeering",
                    "psychophysicist",
                    "unselfconscious",
                    "motherfuck",
                ] {
                    for sort in Sort::ALL {
                        app.state.look_up = text.to_owned();
                        app.state.query.sort = sort;
                        run(&ctx, &mut app, vec![]);
                        let drawn = texts(&run(&ctx, &mut app, vec![]));
                        for (tab, name) in TABS {
                            let short = tab == Tab::Letters && width - 2.0 * EDGE < FULL_TAB_NAMES;
                            let name = if short { "+1 letter" } else { name };
                            assert!(drawn.iter().any(|(text, _)| text == name));
                        }
                        let top = drawn.iter().find(|(text, _)| text == "Words").unwrap();
                        let top = top.1.top() - 1.0;
                        let shown = drawn.into_iter().filter(|(text, place)| {
                            !text.is_empty() && place.top() >= top && place.bottom() < 630.0
                        });
                        assert_apart(&shown.collect::<Vec<_>>(), width);
                    }
                }
            }
        }
    }

    #[test]
    fn the_last_of_all_words_can_be_reached() {
        let ctx = egui::Context::default();
        let mut app = looking_up("cat", "");
        app.window = window(440.0, 680.0);
        run(&ctx, &mut app, vec![]);
        let pointer = egui::Event::PointerMoved(pos2(200.0, 450.0));
        let wheel = egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: vec2(0.0, -20_000_000.0),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Wheel,
            modifiers: egui::Modifiers::NONE,
        };
        run(&ctx, &mut app, vec![pointer, wheel]);
        for _ in 0..60 {
            run(&ctx, &mut app, vec![]);
        }
        let drawn = texts(&run(&ctx, &mut app, vec![]));
        let last = &app.state.words()[app.state.words().len() - 1].unit.word;
        assert!(drawn.iter().any(|(text, _)| text == last), "{drawn:?}");
        // So far down, places are less exact, but the rows must not run into each other.
        let title = drawn.iter().find(|(text, _)| text == "Effect").unwrap();
        // The heading that stays at the top covers what is behind it.
        let top = title.1.bottom() + HEADING_HEIGHT;
        let shown = drawn.iter().filter(|(text, place)| {
            !text.is_empty() && place.top() >= top && place.bottom() < 630.0
        });
        assert_apart(&shown.cloned().collect::<Vec<_>>(), 440.0);
    }

    /// Run with `cargo test --release -p tob-app -- --ignored --nocapture _times`.
    #[test]
    #[ignore = "a measurement, not a check"]
    fn matching_mods_frame_times() {
        let mut list = LIST.clone();
        let start = Instant::now();
        crate::loader::set_matching_mods(&mut list);
        println!("adding the matching mods: {:.2?}", start.elapsed());
        // The mod does not show any, the harvester has the most of all words.
        for name in ["watery", "water"] {
            let ctx = egui::Context::default();
            let mut app = looking_up("", name);
            for _ in 0..5 {
                frame(&ctx, &mut app, vec![]);
            }
            let index = app.state.words().iter().position(|w| w.unit.word == name);
            app.state.toggle_selected(index.unwrap());
            let first = frame(&ctx, &mut app, vec![]);
            let mut times: Vec<_> = (0..200).map(|_| frame(&ctx, &mut app, vec![])).collect();
            times.sort();
            println!("{name}: first {first:.2?}, median {:.2?}", times[100]);
        }
    }

    /// Run with `cargo test --release -p tob-app -- --ignored --nocapture _times`.
    #[test]
    #[ignore = "a measurement, not a check"]
    fn look_up_frame_times() {
        let report = |name: &str, mut times: Vec<Duration>| {
            times.sort();
            let (median, worst) = (times[times.len() / 2], times[times.len() - 1]);
            println!("{name}: median {median:.2?}, worst {worst:.2?}");
        };
        for sort in Sort::ALL {
            let ctx = egui::Context::default();
            let mut app = looking_up("abcdefghijklmnopqrstuvwxyzaeiourst", "");
            app.focus_look_up = true;
            for _ in 0..5 {
                frame(&ctx, &mut app, vec![]);
            }
            app.state.query.sort = sort;
            let first = frame(&ctx, &mut app, vec![]);
            println!("{sort:?}, choosing the order with an empty box: {first:.2?}");
            let scrolling = (0..300)
                .map(|_| {
                    let wheel = egui::Event::MouseWheel {
                        unit: egui::MouseWheelUnit::Point,
                        delta: vec2(0.0, -4000.0),
                        phase: egui::TouchPhase::Move,
                        source: egui::MouseWheelSource::Wheel,
                        modifiers: egui::Modifiers::NONE,
                    };
                    let pointer = egui::Event::PointerMoved(pos2(200.0, 450.0));
                    frame(&ctx, &mut app, vec![pointer, wheel])
                })
                .collect();
            report(&format!("{sort:?}, scrolling"), scrolling);
            let mut typing = Vec::new();
            for word in ["retains", "station", "e", "ing"] {
                app.state.look_up.clear();
                frame(&ctx, &mut app, vec![]);
                for letter in word.chars() {
                    let typed = egui::Event::Text(letter.into());
                    typing.push(frame(&ctx, &mut app, vec![typed]));
                }
                assert_eq!(app.state.look_up, word);
            }
            report(&format!("{sort:?}, typing"), typing);
        }
    }

    #[test]
    fn a_mod_is_played_onto_a_building_with_buttons() {
        let ctx = egui::Context::default();
        // In capitals, so that the hand is not clicked instead of a word.
        let mut app = app("CASTLEBOUNCY");
        app.state.query.filters.starts_with = "castle".to_owned();
        click(&ctx, &mut app, "castle");
        // The details only have their full height in the second frame.
        run(&ctx, &mut app, vec![]);
        click(&ctx, &mut app, "Played it");
        app.state.query.filters.starts_with = "bouncy".to_owned();
        click(&ctx, &mut app, "bouncy");
        run(&ctx, &mut app, vec![]);
        click(&ctx, &mut app, "Played it");
        // The panel only has its full height in the second frame, which must come by itself.
        let output = run(&ctx, &mut app, vec![]);
        let root = &output.viewport_output[&egui::ViewportId::ROOT];
        assert_eq!(root.repaint_delay, Duration::ZERO);
        let output = run(&ctx, &mut app, vec![]);
        assert!(has_text(&output, "Which building is BOUNCY on?"));
        click(&ctx, &mut app, "CASTLE");
        assert_eq!(app.state.board().buildings[0].mods, ["bouncy"]);
        assert_eq!(app.settings().board, *app.state.board());

        click(&ctx, &mut app, "My board");
        let output = run(&ctx, &mut app, vec![]);
        assert!(has_text(&output, "1 building") && has_text(&output, "bouncy"));
        click(&ctx, &mut app, "bouncy");
        click(&ctx, &mut app, "Remove mod");
        click(&ctx, &mut app, "Clear board");
        let empty = "Nothing on your board yet";
        assert!(has_text(&run(&ctx, &mut app, vec![]), empty));
        for _ in 0..4 {
            click(&ctx, &mut app, "Undo");
        }
        assert!(app.state.board().is_empty());
        assert_eq!(app.state.query.hand, "CASTLEBOUNCY");
    }

    #[test]
    fn a_word_can_be_added_to_the_board_without_a_hand() {
        let ctx = egui::Context::default();
        let mut app = app("");
        for _ in 0..2 {
            app.state.tab = Tab::LookUp;
            // In capitals, so that the text field is not clicked instead of the word.
            app.state.look_up = "CASTLE".to_owned();
            run(&ctx, &mut app, vec![]);
            if app.state.selected().is_none() {
                click(&ctx, &mut app, "castle");
            }
            run(&ctx, &mut app, vec![]);
            click(&ctx, &mut app, "Add to board");
        }
        assert!(has_text(
            &run(&ctx, &mut app, vec![]),
            "Added CASTLE to My board"
        ));
        click(&ctx, &mut app, "My board");
        let output = run(&ctx, &mut app, vec![]);
        for text in ["2 buildings", "CASTLE (1)", "CASTLE (2)", "No mods noted"] {
            assert!(has_text(&output, text), "{text}");
        }
    }

    /// The board's tab, with these buildings on it.
    fn with_board(hand: &str, buildings: &[&str]) -> App {
        let mut app = app(hand);
        let mut board = Board::default();
        for word in buildings {
            board.add((*word).to_owned(), Kind::Tower);
        }
        app.state.restore_board(board);
        app.state.tab = Tab::Board;
        app
    }

    #[test]
    fn the_board_shows_matching_mods_and_picks_out_their_letters() {
        let title = "Matches in your hand:";
        let ctx = egui::Context::default();
        let mut app = with_board("XBOUNCY", &["castle", "ere"]);
        run(&ctx, &mut app, vec![]);
        let output = run(&ctx, &mut app, vec![]);
        assert!(has_text(&output, title));
        assert!(has_text(&output, "Other mods may also give a bonus."));
        let drawn = texts(&output);
        let label = drawn.iter().find(|(text, _)| text.starts_with("bouncy"));
        let place = label.expect("the mod should be listed").1.center();
        run(&ctx, &mut app, vec![egui::Event::PointerMoved(place)]);
        run(&ctx, &mut app, vec![]);
        assert_eq!(app.mod_letters.as_deref(), Some("bouncy"));
        let away = egui::Event::PointerMoved(pos2(1.0, 1.0));
        run(&ctx, &mut app, vec![away]);
        run(&ctx, &mut app, vec![]);
        assert_eq!(app.mod_letters, None);

        // The very next frame has the new suggestions.
        app.state.query.hand = "XYZ".to_owned();
        assert!(!has_text(&run(&ctx, &mut app, vec![]), title));
        app.state.query.hand.clear();
        let note = "Scan or type your hand to see which mods match these buildings.";
        assert!(has_text(&run(&ctx, &mut app, vec![]), note));
    }

    #[test]
    fn clicking_a_mod_shows_the_buildings_it_matches() {
        let ctx = egui::Context::default();
        let mut app = with_board("BOUNCY", &["castle", "ere", "castle"]);
        app.state.tab = Tab::Words;
        let title = "Matches on your board:";
        for on_it in [false, true] {
            if on_it {
                let mut board = app.state.board().clone();
                board.buildings[0].mods.push("bouncy".to_owned());
                app.state.restore_board(board);
            } else {
                click(&ctx, &mut app, "bouncy");
            }
            // The details only have their full height in the second frame.
            run(&ctx, &mut app, vec![]);
            let output = run(&ctx, &mut app, vec![]);
            assert!(has_text(&output, title) && has_text(&output, "CASTLE (2)"));
            assert_eq!(has_text(&output, "CASTLE (1), already on it"), on_it);
            assert!(!has_text(&output, "ERE"));
        }
        // On the board, the mod's own menu says it.
        app.state.tab = Tab::Board;
        run(&ctx, &mut app, vec![]);
        click(&ctx, &mut app, "bouncy");
        let output = run(&ctx, &mut app, vec![]);
        assert!(has_text(&output, "Matches CASTLE (1), CASTLE (2)"));

        // Without buildings there is nothing to say.
        let mut app = with_board("BOUNCY", &[]);
        app.state.tab = Tab::Words;
        click(&ctx, &mut app, "bouncy");
        run(&ctx, &mut app, vec![]);
        let drawn = texts(&run(&ctx, &mut app, vec![]));
        assert!(!drawn.iter().any(|(text, _)| text.contains("your board")));
    }

    #[test]
    fn many_suggestions_fit_in_any_window() {
        for width in [360.0, 440.0, 700.0] {
            let ctx = egui::Context::default();
            let hand = "waterdeepsaltyholyfreshcoldundergroundminings";
            let mut app = with_board(hand, &["water", "castle", "water"]);
            app.window = window(width, 1600.0);
            run(&ctx, &mut app, vec![]);
            let drawn = texts(&run(&ctx, &mut app, vec![]));
            let top = drawn.iter().find(|(text, _)| text == "3 buildings");
            let top = top.unwrap().1.top();
            let shown = drawn.into_iter();
            let shown: Vec<_> = shown
                .filter(|(text, place)| !text.is_empty() && place.top() >= top)
                .collect();
            assert!(shown.len() > 15, "{shown:?}");
            assert_apart(&shown, width);
        }
    }

    #[test]
    #[ignore = "a measurement, not a check"]
    fn board_frame_times() {
        let ctx = egui::Context::default();
        let hand = "waterdeepsaltyholyfreshcoldundergroundminings";
        let mut app = with_board(hand, &["water"; 40]);
        println!("first frame: {:.2?}", frame(&ctx, &mut app, vec![]));
        let mut times: Vec<_> = (0..200).map(|_| frame(&ctx, &mut app, vec![])).collect();
        times.sort_unstable();
        println!("median {:.2?}, worst {:.2?}", times[100], times[199]);
    }

    #[test]
    fn all_tabs_fit_at_any_width() {
        for width in [360.0, 400.0, 431.0, 432.0, 440.0, 760.0] {
            let ctx = egui::Context::default();
            let mut app = app("");
            app.window = window(width, 480.0);
            run(&ctx, &mut app, vec![]);
            let drawn = texts(&run(&ctx, &mut app, vec![]));
            let (_, last) = drawn.iter().find(|(text, _)| text == "My board").unwrap();
            // In a wide window, the panel at the side takes some of the width.
            let limit = if width >= WIDE { width - 300.0 } else { width };
            assert!(last.right() <= limit - EDGE + 1.0, "{width}: {last:?}");
        }
    }

    #[test]
    fn the_board_fits_in_the_smallest_window() {
        for width in [360.0, 440.0, 700.0] {
            let ctx = egui::Context::default();
            let mut app = app("");
            app.window = window(width, 900.0);
            let mut board = Board::default();
            for _ in 0..2 {
                board.add("unselfconscious".to_owned(), Kind::Tower);
                board.add("ere".to_owned(), Kind::Harvester);
                board.add("psychophysicist".to_owned(), Kind::Mod);
            }
            for _ in 0..6 {
                board.buildings[0].mods.push("bouncy".to_owned());
            }
            app.state.restore_board(board);
            app.state.tab = Tab::Board;
            run(&ctx, &mut app, vec![]);
            let output = run(&ctx, &mut app, vec![]);
            assert!(has_text(&output, "UNSELFCONSCIOUS (2)"));
            let drawn = texts(&output).into_iter();
            assert_apart(
                &drawn
                    .filter(|(text, _)| !text.is_empty())
                    .collect::<Vec<_>>(),
                width,
            );
        }
    }

    #[test]
    fn the_buttons_of_a_looked_up_word_fit() {
        for width in [360.0, 400.0, 420.0, 440.0, 460.0, 500.0, 700.0] {
            for kind in [Kind::Tower, Kind::Harvester, Kind::Mod] {
                // A cursed one has the longest line, if there is one of this kind.
                let words = LIST.words().iter().filter(|word| word.unit.kind == kind);
                let word = words.max_by_key(|word| word.cursed).unwrap();
                let word = word.unit.word.as_str();
                let ctx = egui::Context::default();
                // In capitals, so that the hand is not clicked instead of the word.
                let mut app = looking_up(&word.to_uppercase(), &word.to_uppercase());
                app.window = window(width, 900.0);
                run(&ctx, &mut app, vec![]);
                click(&ctx, &mut app, word);
                run(&ctx, &mut app, vec![]);
                let drawn = texts(&run(&ctx, &mut app, vec![]));
                let place = |name| drawn.iter().find(|(text, _)| text == name).unwrap().1;
                let close = place("Close").top();
                let last = place("Add to board").bottom();
                let shown = drawn.iter().filter(|(text, place)| {
                    !text.is_empty() && place.top() >= close && place.bottom() <= last + 4.0
                });
                assert_apart(&shown.cloned().collect::<Vec<_>>(), width);
            }
        }
    }
}
