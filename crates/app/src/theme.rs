//! Colours, type sizes, spacing and motion. The look comes from the app's icon: cream and amber
//! letter tiles on dark ink.

use std::path::Path;
use std::sync::Arc;

use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin, Stroke,
    TextStyle, Theme, Visuals, style::ScrollAnimation, style::WidgetVisuals, vec2,
};
use tob_core::Kind;
use windows::Win32::UI::WindowsAndMessaging::{
    SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
};

/// Behind the list.
pub const INK: Color32 = Color32::from_rgb(0x16, 0x19, 0x21);
/// Behind the hand and the side panel, one step closer than the list.
pub const SURFACE: Color32 = Color32::from_rgb(0x20, 0x24, 0x2F);
pub const RAISED: Color32 = Color32::from_rgb(0x2D, 0x32, 0x40);
pub const RAISED_HOVER: Color32 = Color32::from_rgb(0x3A, 0x41, 0x53);
pub const LINE: Color32 = Color32::from_rgb(0x33, 0x39, 0x48);
pub const TEXT: Color32 = Color32::from_rgb(0xF1, 0xEC, 0xDF);
pub const MUTED: Color32 = Color32::from_rgb(0xA3, 0xA9, 0xB8);
/// The one accent: the main action, and whatever is chosen.
pub const AMBER: Color32 = Color32::from_rgb(0xF8, 0xB0, 0x42);
pub const AMBER_HOVER: Color32 = Color32::from_rgb(0xFF, 0xC4, 0x6B);
/// A letter tile.
pub const CREAM: Color32 = Color32::from_rgb(0xF0, 0xE6, 0xC8);
/// A tile that the word in question does not use.
pub const CREAM_DIM: Color32 = Color32::from_rgb(0x85, 0x81, 0x76);
/// Text on amber and cream.
pub const ON_TILE: Color32 = Color32::from_rgb(0x20, 0x1C, 0x14);
/// Only for things that need the user's attention.
pub const CORAL: Color32 = Color32::from_rgb(0xFF, 0x8A, 0x78);

/// The game is ready to be scanned.
pub const GOOD: Color32 = Color32::from_rgb(0x8F, 0xCB, 0x9B);

/// Type sizes. Anything drawn uses one of these, except letters on tiles, which fit their tile.
pub const SMALL: f32 = 12.0;
pub const BODY: f32 = 14.0;
pub const WORD: f32 = 16.0;
pub const TITLE: f32 = 20.0;
pub const HERO: f32 = 26.0;

/// Space between the window's edge and what is in it.
pub const EDGE: f32 = 16.0;
pub const RADIUS: u8 = 8;
/// Height of buttons, chips and fields.
pub const CONTROL: f32 = 30.0;

const BOLD: &str = "bold";
/// Seconds a small change, such as a hover, takes.
const QUICK: f32 = 0.14;

pub fn regular(size: f32) -> FontId {
    FontId::proportional(size)
}

pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(BOLD.into()))
}

/// The game's own colour for each kind, taken from screenshots.
pub fn kind_color(kind: Kind) -> Color32 {
    match kind {
        Kind::Tower => Color32::from_rgb(0xFF, 0x8E, 0x16),
        Kind::Harvester => Color32::from_rgb(0xB3, 0xD2, 0x1C),
        Kind::Mod => Color32::from_rgb(0xCD, 0x18, 0x63),
    }
}

/// Sets the look of the whole window. Without `motion`, every change is immediate.
pub fn apply(ctx: &egui::Context, motion: bool) {
    ctx.set_fonts(fonts());
    // One look only: tiles need the dark background to stand out, and so does the game.
    ctx.set_theme(Theme::Dark);
    ctx.style_mut_of(Theme::Dark, |style| {
        style.animation_time = if motion { QUICK } else { 0.0 };
        if !motion {
            style.scroll_animation = ScrollAnimation::none();
        }
        style.text_styles = [
            (TextStyle::Small, regular(SMALL)),
            (TextStyle::Body, regular(BODY)),
            (TextStyle::Button, regular(BODY)),
            (TextStyle::Heading, bold(TITLE)),
            (TextStyle::Monospace, FontId::monospace(BODY)),
        ]
        .into();
        let spacing = &mut style.spacing;
        spacing.item_spacing = vec2(8.0, 8.0);
        spacing.button_padding = vec2(12.0, 5.0);
        spacing.interact_size = vec2(40.0, CONTROL);
        spacing.menu_margin = Margin::same(6);
        style.interaction.selectable_labels = false;
        style.visuals = visuals();
    });
}

fn visuals() -> Visuals {
    let mut visuals = Visuals::dark();
    let widget = |fill, text, stroke| WidgetVisuals {
        bg_fill: fill,
        weak_bg_fill: fill,
        bg_stroke: stroke,
        corner_radius: CornerRadius::same(RADIUS),
        fg_stroke: Stroke::new(1.0, text),
        expansion: 0.0,
    };
    let ring = Stroke::new(1.5, AMBER);
    visuals.widgets.noninteractive = widget(SURFACE, TEXT, Stroke::new(1.0, LINE));
    visuals.widgets.inactive = widget(RAISED, TEXT, Stroke::NONE);
    visuals.widgets.hovered = widget(RAISED_HOVER, TEXT, Stroke::NONE);
    // Also the look of whatever has the keyboard focus.
    visuals.widgets.active = widget(RAISED_HOVER, TEXT, ring);
    visuals.widgets.open = widget(RAISED_HOVER, TEXT, Stroke::NONE);
    visuals.weak_text_color = Some(MUTED);
    visuals.panel_fill = INK;
    visuals.window_fill = SURFACE;
    visuals.window_stroke = Stroke::new(1.0, LINE);
    visuals.window_corner_radius = CornerRadius::same(10);
    visuals.menu_corner_radius = CornerRadius::same(10);
    visuals.extreme_bg_color = INK;
    visuals.text_edit_bg_color = Some(RAISED);
    visuals.faint_bg_color = SURFACE;
    visuals.warn_fg_color = CORAL;
    visuals.error_fg_color = CORAL;
    visuals.selection.bg_fill = AMBER;
    visuals.selection.stroke = Stroke::new(1.5, ON_TILE);
    visuals.text_cursor.stroke = Stroke::new(2.0, AMBER);
    visuals
}

/// Bahnschrift, which comes with Windows, in two weights. Without it, egui's own font is used.
fn fonts() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    let fallback = fonts.families[&FontFamily::Proportional].clone();
    let mut families = [
        ("regular", 370.0, FontFamily::Proportional),
        ("strong", 650.0, FontFamily::Name(BOLD.into())),
    ];
    let windows = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
    let file = std::fs::read(Path::new(&windows).join(r"Fonts\bahnschrift.ttf")).ok();
    let face = file.map(FontData::from_owned);
    for (name, weight, family) in &mut families {
        let mut names = fallback.clone();
        if let Some(face) = &face {
            // Both weights share the bytes of the one file.
            let mut face = face.clone();
            // Its letters sit a little high in their line.
            face.tweak.y_offset_factor = 0.07;
            face.tweak.coords = egui::epaint::text::VariationCoords::new([(b"wght", *weight)]);
            fonts.font_data.insert((*name).to_owned(), Arc::new(face));
            names.insert(0, (*name).to_owned());
        }
        fonts.families.insert(family.clone(), names);
    }
    fonts
}

/// Whether Windows is set to show animations (Settings > Accessibility > Visual effects).
pub fn motion_wanted() -> bool {
    let mut wanted = windows::core::BOOL(1);
    // On an error the value stays as it is.
    let _ = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some((&raw mut wanted).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    wanted.as_bool()
}

pub fn has_motion(ctx: &egui::Context) -> bool {
    ctx.global_style().animation_time > 0.0
}

/// How far an entrance that began at `since` has come, from 0 to 1, slowing down at the end. Later
/// items pass a longer `delay`, in seconds.
pub fn entrance(ctx: &egui::Context, since: f64, delay: f32) -> f32 {
    const LENGTH: f32 = 0.22;
    if !has_motion(ctx) {
        return 1.0;
    }
    let age = (ctx.input(|input| input.time) - since) as f32 - delay;
    if age >= LENGTH {
        return 1.0;
    }
    ctx.request_repaint();
    egui::emath::easing::cubic_out((age / LENGTH).clamp(0.0, 1.0))
}

/// A wave from 0 to 1 that passes along a row of items, for work in progress.
pub fn wave(ctx: &egui::Context, index: usize) -> f32 {
    if !has_motion(ctx) {
        return 0.5;
    }
    ctx.request_repaint();
    let time = ctx.input(|input| input.time);
    ((time * 7.0 - index as f64 * 0.7).sin() * 0.5 + 0.5) as f32
}
