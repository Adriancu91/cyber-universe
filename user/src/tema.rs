//! P6-TUF-48 (coada #46 of the TUF lab): the colour theme and the text size chosen in Setari > Aspect.
//! Settings keys: `tema` = "intunecat" (default) or "luminos"; `text` = "normal" (default) or "mare".
//! Two palettes, both without pink: the dark one is the desktop's original look; the light one keeps the same blue
//! for buttons and picks, on pale grey-blue surfaces. The window frames follow through `crate::set_ui_theme`.
//! Inspiration (ideas only): the light / dark appearance switch of desktop systems.

/// The colours a program draws with.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Palette {
    /// The desktop and window backgrounds.
    pub background: u32,
    /// The task bar (and the launcher's own background).
    pub bar: u32,
    /// Boxes and menus on the background (search box, start menu).
    pub surface: u32,
    /// Normal text.
    pub text: u32,
    /// Secondary text.
    pub dim: u32,
    /// Buttons and the picked row (text on them is `on_accent`).
    pub accent: u32,
    pub on_accent: u32,
    /// The logo and the small program names.
    pub highlight: u32,
    /// Text on the yellow / red notices.
    pub on_notice: u32,
}

/// P6-660 (C-215 (B), Adrian 28 Dec 15:41 "Da e OK designul"): the dark theme is the proposal's palette
/// (`centru/design/PROPUNERE-2026-12-28.md`, the TUF panel's): navy, cyan for buttons, gold for the marks; no pink.
pub const DARK: Palette = Palette {
    background: 0x00_06_0B_1A,
    bar: 0x00_0A_13_29,
    surface: 0x00_0D_1A_36,
    text: 0x00_E6_F1_FF,
    dim: 0x00_A9_B8_D4,
    accent: 0x00_22_D3_EE,
    on_accent: 0x00_06_0B_1A,
    highlight: 0x00_F5_B9_42,
    on_notice: 0x00_0D_15_20,
};

pub const LIGHT: Palette = Palette {
    background: 0x00_D4_DC_E4,
    bar: 0x00_F0_F3_F6,
    surface: 0x00_FF_FF_FF,
    text: 0x00_20_30_40,
    dim: 0x00_5A_68_78,
    accent: 0x00_20_70_C0,
    on_accent: 0x00_FF_FF_FF,
    highlight: 0x00_10_60_A0,
    on_notice: 0x00_0D_15_20,
};

/// The look in settings text: (light theme, big text).
pub fn choice(text: &str) -> (bool, bool) {
    (crate::settings::value(text, "tema") == Some("luminos"), crate::settings::value(text, "text") == Some("mare"))
}

/// The look from the settings file.
pub fn current() -> (bool, bool) {
    let mut buf = [0u8; 2048];
    choice(crate::settings::read(&mut buf))
}

pub fn palette(light: bool) -> Palette {
    if light { LIGHT } else { DARK }
}

/// The letter scale for normal (2) or big (3) text.
pub fn scale(big: bool) -> usize {
    if big { 3 } else { 2 }
}
