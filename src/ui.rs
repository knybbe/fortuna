//! Retro 1970s Finnish board-game-box UI, responsive HUD (phone portrait top bar &
//! landscape/desktop side rail), modals (Rules, High Scores, Match Summary), crisp HiDPI
//! typography, power gauge, swipe hint, and floating score popups.

use macroquad::prelude::*;

use crate::boards::{all_boards, BoardDef, Rgb, BOARD_COUNT, LAUNCH_X, LAUNCH_Y};
use crate::platform;
use crate::render::{draw_replay_loop_icon, player_marble_colors, rgb_color, BoardCamera};
use crate::scores::HighScoreBook;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const GIT_SHA: &str = env!("FORTUNA_GIT_SHA");

// Action codes shared between canvas hitboxes and `#a11y-controls` DOM buttons.
pub const ACT_PLAY: i32 = 1;
pub const ACT_SELECT_BOARD: i32 = 2;
pub const ACT_SET_PLAYER_COUNT: i32 = 3;
pub const ACT_TOGGLE_SEAT_AI: i32 = 4;
pub const ACT_CYCLE_SEAT_DIFF: i32 = 5;
pub const ACT_OPEN_HELP: i32 = 6;
pub const ACT_OPEN_SCORES: i32 = 7;
pub const ACT_CLOSE_MODAL: i32 = 8;
pub const ACT_TOGGLE_MUTE: i32 = 9;
pub const ACT_BACK_TO_SETUP: i32 = 10;
pub const ACT_RESTART_MATCH: i32 = 11;
pub const ACT_SKIP_AI: i32 = 12;
pub const ACT_SCORES_TAB: i32 = 13;
pub const ACT_SHOOT_MEDIUM: i32 = 14;
pub const ACT_SET_TILT: i32 = 15;
pub const ACT_OPEN_SETTINGS: i32 = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    Title,
    Playing,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Modal {
    None,
    Help,
    HighScores(usize),
    MatchSummary,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AiDifficulty {
    Easy,
    Normal,
    Hard,
}

impl AiDifficulty {
    pub fn label(self) -> &'static str {
        match self {
            Self::Easy => "Easy",
            Self::Normal => "Normal",
            Self::Hard => "Hard",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Easy => Self::Normal,
            Self::Normal => Self::Hard,
            Self::Hard => Self::Easy,
        }
    }

    pub fn from_code(c: i32) -> Self {
        match c {
            0 => Self::Easy,
            2 => Self::Hard,
            _ => Self::Normal,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SeatKind {
    Human,
    Ai(AiDifficulty),
}

impl SeatKind {
    pub fn is_ai(self) -> bool {
        matches!(self, Self::Ai(_))
    }
}

#[derive(Clone, Debug)]
pub struct PlayerSeat {
    pub kind: SeatKind,
    pub score: i32,
    pub new_best: bool,
}

impl PlayerSeat {
    pub fn display_name(&self, idx: usize, total_players: usize) -> String {
        match self.kind {
            SeatKind::Human => {
                if total_players == 1 {
                    String::from("Player 1")
                } else {
                    format!("Player {}", idx + 1)
                }
            }
            SeatKind::Ai(diff) => format!("AI {} ({})", idx + 1, diff.label()),
        }
    }

    pub fn short_label(&self, idx: usize, total_players: usize) -> String {
        match self.kind {
            SeatKind::Human => {
                if total_players == 1 {
                    String::from("Solo")
                } else {
                    format!("P{}", idx + 1)
                }
            }
            SeatKind::Ai(d) => {
                let tag = match d {
                    AiDifficulty::Easy => "E",
                    AiDifficulty::Normal => "N",
                    AiDifficulty::Hard => "H",
                };
                format!("AI{}-{}", idx + 1, tag)
            }
        }
    }
}

#[derive(Clone, Debug)]
pub struct FloatingPopup {
    pub board_pos: (f32, f32),
    pub text: String,
    pub accent: Rgb,
    pub age: f32,
    pub ttl: f32,
}

#[derive(Clone, Debug)]
pub struct HitButton {
    pub rect: Rect,
    pub code: i32,
    pub arg: i32,
    pub id: &'static str,
    pub a11y_label: String,
    pub pressed: Option<bool>,
    pub disabled: bool,
}

#[derive(Clone, Copy)]
pub struct Theme {
    pub is_dark: bool,
    pub card_bg: Color,
    pub card_alt: Color,
    pub card_border: Color,
    pub fg: Color,
    pub muted_fg: Color,
    pub primary: Color,
    pub primary_fg: Color,
    pub accent_red: Color,
    pub accent_gold: Color,
    pub pill_bg: Color,
    pub scrim: Color,
    pub focus_ring: Color,
}

impl Theme {
    pub fn for_mode(is_dark: bool) -> Self {
        if is_dark {
            // Yearly Labs dark tokens + warm 1970s Finnish board accents
            Self {
                is_dark: true,
                card_bg: Color::from_rgba(16, 25, 42, 244),
                card_alt: Color::from_rgba(27, 39, 61, 245),
                card_border: Color::from_rgba(48, 74, 112, 255),
                fg: Color::from_rgba(240, 247, 255, 255),
                muted_fg: Color::from_rgba(190, 208, 230, 255),
                primary: Color::from_rgba(56, 189, 248, 255),
                primary_fg: Color::from_rgba(9, 16, 28, 255),
                accent_red: Color::from_rgba(224, 72, 56, 255),
                accent_gold: Color::from_rgba(242, 188, 74, 255),
                pill_bg: Color::from_rgba(32, 48, 74, 255),
                scrim: Color::from_rgba(5, 9, 18, 188),
                focus_ring: Color::from_rgba(250, 204, 21, 255),
            }
        } else {
            // Yearly Labs light tokens + warm birch/vermilion retro accents
            Self {
                is_dark: false,
                card_bg: Color::from_rgba(255, 253, 249, 246),
                card_alt: Color::from_rgba(241, 236, 226, 250),
                card_border: Color::from_rgba(196, 209, 228, 255),
                fg: Color::from_rgba(13, 27, 46, 255),
                muted_fg: Color::from_rgba(44, 60, 82, 255),
                primary: Color::from_rgba(3, 105, 161, 255),
                primary_fg: Color::from_rgba(255, 255, 255, 255),
                accent_red: Color::from_rgba(196, 48, 36, 255),
                accent_gold: Color::from_rgba(196, 134, 22, 255),
                pill_bg: Color::from_rgba(228, 237, 249, 255),
                scrim: Color::from_rgba(11, 22, 38, 148),
                focus_ring: Color::from_rgba(196, 48, 36, 255),
            }
        }
    }
}

pub const FONT_BUCKETS: &[u16] = &[11, 12, 14, 16, 20, 22, 26, 30];

#[inline]
fn snap_font_bucket(size_px: f32) -> (u16, f32) {
    let mut best = FONT_BUCKETS[0];
    let mut best_diff = (size_px - best as f32).abs();
    for &b in &FONT_BUCKETS[1..] {
        let d = (size_px - b as f32).abs();
        if d < best_diff {
            best = b;
            best_diff = d;
        }
    }
    (best, size_px / (best as f32))
}

pub fn prewarm_font_atlas(font: &Font) {
    let chars: Vec<char> = " !\"#$%&'()*+,-./0123456789:;<=>?@ABCDEFGHIJKLMNOPQRSTUVWXYZ[\\]^_`abcdefghijklmnopqrstuvwxyz{|}~·ÄÅÖ×äåö–—…‹›−"
        .chars()
        .collect();
    let dpi = miniquad::window::dpi_scale().clamp(1.0, 3.0);
    for &b in FONT_BUCKETS {
        let raster_px = (b as f32 * dpi).ceil() as u16;
        font.populate_font_cache(&chars, raster_px);
    }
}

pub fn measure_crisp_text(font: Option<&Font>, text: &str, size_px: f32) -> TextDimensions {
    let (fs, scale) = snap_font_bucket(size_px);
    measure_text(text, font, fs, scale)
}

pub fn draw_crisp_text(
    font: Option<&Font>,
    text: &str,
    x: f32,
    y: f32,
    size_px: f32,
    color: Color,
) -> TextDimensions {
    let (fs, scale) = snap_font_bucket(size_px);
    let params = TextParams {
        font,
        font_size: fs,
        font_scale: scale,
        color,
        ..Default::default()
    };
    // The UI font has a single thin weight; extra passes one device pixel apart embolden it,
    // more for small text.
    let nudge = 1.0 / miniquad::window::dpi_scale().clamp(1.0, 3.0);
    let passes = if size_px < 14.0 { 2 } else { 1 };
    for i in (1..=passes).rev() {
        draw_text_ex(
            text,
            x.round() + nudge * i as f32,
            y.round(),
            params.clone(),
        );
    }
    draw_text_ex(text, x.round(), y.round(), params)
}

pub fn draw_crisp_text_centered(
    font: Option<&Font>,
    text: &str,
    cx: f32,
    cy: f32,
    size_px: f32,
    color: Color,
) {
    let dim = measure_crisp_text(font, text, size_px);
    let tx = cx - dim.width * 0.5;
    let ty = cy + dim.offset_y * 0.36;
    draw_crisp_text(font, text, tx, ty, size_px, color);
}

pub fn draw_rounded_box(r: Rect, rad: f32, fill: Color, border: Option<(f32, Color)>) {
    let radius = rad.min(r.w * 0.5).min(r.h * 0.5).max(0.0);
    if radius <= 1.0 {
        draw_rectangle(r.x, r.y, r.w, r.h, fill);
        if let Some((bw, bc)) = border {
            draw_rectangle_lines(r.x, r.y, r.w, r.h, bw, bc);
        }
        return;
    }

    // Center + side rectangles + 4 rounded corners
    draw_rectangle(r.x + radius, r.y, r.w - 2.0 * radius, r.h, fill);
    draw_rectangle(r.x, r.y + radius, radius, r.h - 2.0 * radius, fill);
    draw_rectangle(
        r.x + r.w - radius,
        r.y + radius,
        radius,
        r.h - 2.0 * radius,
        fill,
    );

    let corners = [
        (
            r.x + radius,
            r.y + radius,
            std::f32::consts::PI,
            1.5 * std::f32::consts::PI,
        ),
        (
            r.x + r.w - radius,
            r.y + radius,
            1.5 * std::f32::consts::PI,
            std::f32::consts::TAU,
        ),
        (
            r.x + r.w - radius,
            r.y + r.h - radius,
            0.0,
            0.5 * std::f32::consts::PI,
        ),
        (
            r.x + radius,
            r.y + r.h - radius,
            0.5 * std::f32::consts::PI,
            std::f32::consts::PI,
        ),
    ];
    let segs = 6usize;
    for &(cx, cy, a0, a1) in &corners {
        for s in 0..segs {
            let t0 = a0 + (a1 - a0) * (s as f32 / segs as f32);
            let t1 = a0 + (a1 - a0) * ((s + 1) as f32 / segs as f32);
            draw_triangle(
                vec2(cx, cy),
                vec2(cx + radius * t0.cos(), cy + radius * t0.sin()),
                vec2(cx + radius * t1.cos(), cy + radius * t1.sin()),
                fill,
            );
        }
    }

    if let Some((bw, bc)) = border {
        draw_line(r.x + radius, r.y, r.x + r.w - radius, r.y, bw, bc);
        draw_line(
            r.x + radius,
            r.y + r.h,
            r.x + r.w - radius,
            r.y + r.h,
            bw,
            bc,
        );
        draw_line(r.x, r.y + radius, r.x, r.y + r.h - radius, bw, bc);
        draw_line(
            r.x + r.w,
            r.y + radius,
            r.x + r.w,
            r.y + r.h - radius,
            bw,
            bc,
        );
        for &(cx, cy, a0, a1) in &corners {
            for s in 0..segs {
                let t0 = a0 + (a1 - a0) * (s as f32 / segs as f32);
                let t1 = a0 + (a1 - a0) * ((s + 1) as f32 / segs as f32);
                draw_line(
                    cx + radius * t0.cos(),
                    cy + radius * t0.sin(),
                    cx + radius * t1.cos(),
                    cy + radius * t1.sin(),
                    bw,
                    bc,
                );
            }
        }
    }
}

/// Computes whether the viewport should dock the HUD to a left side rail (landscape phone, tablet, desktop)
/// or use the compact <= 52 px top HUD bar (phone portrait).
pub fn use_side_rail(sw: f32, sh: f32) -> bool {
    (sw >= 660.0 && sw > sh) || sw >= 740.0
}

pub fn side_rail_width(sw: f32, sh: f32) -> f32 {
    if sw >= 1100.0 {
        262.0
    } else if sh < 460.0 {
        214.0
    } else {
        232.0
    }
}

pub fn compute_board_viewport(screen: Screen, sw: f32, sh: f32) -> Rect {
    match screen {
        Screen::Title => {
            // Render the live tilted 3D board gently offset on wide viewports or centered behind the setup card
            if sw >= 960.0 && sh >= 500.0 {
                Rect::new(sw * 0.46, 12.0, sw * 0.52, sh - 24.0)
            } else {
                Rect::new(8.0, 8.0, sw - 16.0, sh - 16.0)
            }
        }
        Screen::Playing => {
            if use_side_rail(sw, sh) {
                let rw = side_rail_width(sw, sh);
                Rect::new(
                    rw + 6.0,
                    6.0,
                    (sw - rw - 12.0).max(120.0),
                    (sh - 12.0).max(120.0),
                )
            } else {
                // Phone portrait: compact 48 px top HUD bar + 24 px bottom status strip -> ~90% viewport height!
                let top_h = 50.0;
                let bot_h = 24.0;
                Rect::new(
                    2.0,
                    top_h,
                    (sw - 4.0).max(100.0),
                    (sh - top_h - bot_h).max(120.0),
                )
            }
        }
    }
}

pub struct UiDrawContext<'a> {
    pub font: Option<&'a Font>,
    pub theme: Theme,
    pub sw: f32,
    pub sh: f32,
    pub focused: Option<(i32, i32)>,
    pub reduced_motion: bool,
    pub time: f64,
}

impl<'a> UiDrawContext<'a> {
    fn check_focus_ring(&self, r: Rect, code: i32, arg: i32) {
        if self.focused == Some((code, arg)) {
            let fr = Rect::new(r.x - 2.0, r.y - 2.0, r.w + 4.0, r.h + 4.0);
            draw_rounded_box(
                fr,
                10.0,
                Color::from_rgba(0, 0, 0, 0),
                Some((2.5, self.theme.focus_ring)),
            );
        }
    }
}

pub fn draw_marble_badge(cx: f32, cy: f32, r: f32, seat: usize) {
    let (body, deep, glow) = player_marble_colors(seat);
    draw_circle(cx, cy, r, rgb_color(deep, 255));
    draw_circle(cx - r * 0.08, cy - r * 0.08, r * 0.84, rgb_color(body, 255));
    draw_circle(cx - r * 0.24, cy - r * 0.24, r * 0.42, rgb_color(glow, 220));
    draw_circle(cx - r * 0.34, cy - r * 0.34, r * 0.18, WHITE);
}

pub fn draw_speaker_icon(cx: f32, cy: f32, muted: bool, col: Color) {
    draw_rectangle(cx - 7.0, cy - 3.0, 4.0, 6.0, col);
    draw_triangle(
        vec2(cx - 3.5, cy - 3.0),
        vec2(cx + 1.5, cy - 7.0),
        vec2(cx + 1.5, cy + 7.0),
        col,
    );
    draw_triangle(
        vec2(cx - 3.5, cy - 3.0),
        vec2(cx + 1.5, cy + 7.0),
        vec2(cx - 3.5, cy + 3.0),
        col,
    );
    if muted {
        draw_line(cx + 3.5, cy - 4.0, cx + 9.0, cy + 4.0, 2.0, col);
        draw_line(cx + 9.0, cy - 4.0, cx + 3.5, cy + 4.0, 2.0, col);
    } else {
        draw_line(cx + 4.5, cy - 3.2, cx + 5.8, cy, 1.8, col);
        draw_line(cx + 5.8, cy, cx + 4.5, cy + 3.2, 1.8, col);
        draw_line(cx + 7.2, cy - 5.5, cx + 9.0, cy, 1.8, col);
        draw_line(cx + 9.0, cy, cx + 7.2, cy + 5.5, 1.8, col);
    }
}

pub fn draw_trophy_icon(cx: f32, cy: f32, col: Color) {
    // Clean podium bars icon
    draw_rectangle(cx - 7.5, cy - 1.0, 4.0, 7.5, col);
    draw_rectangle(cx - 2.0, cy - 6.5, 4.2, 13.0, col);
    draw_rectangle(cx + 3.8, cy + 1.5, 4.0, 5.0, col);
    draw_line(cx - 8.5, cy + 6.8, cx + 8.5, cy + 6.8, 1.6, col);
}

pub fn draw_gear_icon(cx: f32, cy: f32, col: Color) {
    for i in 0..6 {
        let a = i as f32 * (std::f32::consts::TAU / 6.0);
        let dx = a.cos() * 7.2;
        let dy = a.sin() * 7.2;
        draw_line(cx + dx * 0.5, cy + dy * 0.5, cx + dx, cy + dy, 3.0, col);
    }
    draw_circle_lines(cx, cy, 5.8, 2.2, col);
    draw_circle(cx, cy, 2.1, col);
}

#[allow(clippy::too_many_arguments)]
pub fn draw_title_screen(
    ctx: &UiDrawContext,
    selected_board: usize,
    num_players: usize,
    seats: &[PlayerSeat; 4],
    scores: &HighScoreBook,
    muted: bool,
    buttons: &mut Vec<HitButton>,
) {
    let t = ctx.theme;
    let sw = ctx.sw;
    let sh = ctx.sh;
    let boards = all_boards();
    let pointer: Vec2 = mouse_position().into();

    // Soft backdrop veil on narrow screens so the 3D board glimmers subtly behind the setup box
    if sw < 960.0 || sh < 500.0 {
        let veil = if t.is_dark {
            Color::from_rgba(8, 13, 23, 142)
        } else {
            Color::from_rgba(244, 238, 226, 138)
        };
        draw_rectangle(0.0, 0.0, sw, sh, veil);
    }

    let is_short_landscape = sh < 540.0 && sw > 600.0;

    if is_short_landscape {
        // Dedicated 2-column horizontal game-box card for phone landscape (e.g. 844x390)
        let card_w = (sw - 24.0).min(796.0);
        let card_h = (sh - 16.0).min(368.0);
        let cx0 = ((sw - card_w) * 0.5).round();
        let cy0 = ((sh - card_h) * 0.5).round();
        let card = Rect::new(cx0, cy0, card_w, card_h);

        draw_rounded_box(card, 18.0, t.card_bg, Some((1.5, t.card_border)));
        // Retro 1970s vermilion + gold box top stripe
        draw_rounded_box(
            Rect::new(card.x + 12.0, card.y + 8.0, card.w - 24.0, 5.0),
            2.5,
            t.accent_red,
            None,
        );

        let pad = 14.0;
        let col_gap = 16.0;
        let col_w = (card.w - pad * 2.0 - col_gap) * 0.5;
        let left_x = card.x + pad;
        let right_x = left_x + col_w + col_gap;
        let mut ly = card.y + 20.0;

        // Left column: Title + Preview badge + Version + 2x2 Board Grid + Secondary buttons
        draw_crisp_text(ctx.font, "FORTUNA", left_x, ly + 22.0, 26.0, t.fg);
        let title_w = measure_crisp_text(ctx.font, "FORTUNA", 26.0).width;
        let pill_r = Rect::new(left_x + title_w + 10.0, ly + 4.0, 68.0, 22.0);
        draw_rounded_box(pill_r, 11.0, t.accent_red, None);
        draw_crisp_text_centered(
            ctx.font,
            "PREVIEW",
            pill_r.x + pill_r.w * 0.5,
            pill_r.y + pill_r.h * 0.5,
            11.0,
            WHITE,
        );

        // Settings & Mute buttons top-right of left column
        let mute_r = Rect::new(left_x + col_w - 44.0, ly, 44.0, 44.0);
        let settings_r = Rect::new(mute_r.x - 48.0, ly, 44.0, 44.0);
        draw_icon_btn(
            ctx,
            settings_r,
            pointer,
            ACT_OPEN_SETTINGS,
            0,
            "btn-settings",
            "Open Settings",
            None,
            buttons,
            |c| draw_gear_icon(settings_r.x + 22.0, settings_r.y + 22.0, c),
        );
        draw_icon_btn(
            ctx,
            mute_r,
            pointer,
            ACT_TOGGLE_MUTE,
            0,
            "btn-mute",
            if muted { "Unmute audio" } else { "Mute audio" },
            Some(muted),
            buttons,
            |c| draw_speaker_icon(mute_r.x + 22.0, mute_r.y + 22.0, muted, c),
        );

        let ver = format!("v{VERSION} · Preview · {GIT_SHA}");
        draw_crisp_text(ctx.font, &ver, left_x, ly + 41.0, 12.0, t.muted_fg);
        ly += 52.0;

        // 2x2 Board Selector Grid
        draw_board_grid(
            ctx,
            Rect::new(left_x, ly, col_w, 150.0),
            &boards,
            selected_board,
            scores,
            pointer,
            buttons,
        );
        ly += 156.0;
        draw_tilt_pills(ctx, Rect::new(left_x, ly, col_w, 44.0), pointer, buttons);
        ly += 50.0;

        // Bottom left utility row: High Scores & Rules
        let util_y = (card.y + card.h - 54.0).max(ly);
        let half_btn_w = (col_w - 8.0) * 0.5;
        draw_action_btn(
            ctx,
            Rect::new(left_x, util_y, half_btn_w, 44.0),
            "High Scores",
            false,
            pointer,
            ACT_OPEN_SCORES,
            0,
            "btn-scores",
            "Open High Scores",
            buttons,
        );
        draw_action_btn(
            ctx,
            Rect::new(left_x + half_btn_w + 8.0, util_y, half_btn_w, 44.0),
            "Rules (H)",
            false,
            pointer,
            ACT_OPEN_HELP,
            0,
            "btn-help",
            "Open Rules and Controls",
            buttons,
        );

        // Right column: Mode selector (Solo / 2P / 3P / 4P), compact 2x2 seats, and big Play CTA
        let mut ry = card.y + 20.0;
        draw_crisp_text(
            ctx.font,
            "PLAYERS & AI",
            right_x,
            ry + 13.0,
            12.5,
            t.muted_fg,
        );
        ry += 20.0;
        draw_mode_pills(
            ctx,
            Rect::new(right_x, ry, col_w, 44.0),
            num_players,
            pointer,
            buttons,
        );
        ry += 54.0;

        // 2x2 compact seat cards so 1-4 seats fit in 96 px height
        let seat_w = (col_w - 8.0) * 0.5;
        for (s_idx, seat) in seats.iter().enumerate().take(num_players) {
            let col_i = s_idx % 2;
            let row_i = s_idx / 2;
            let sr = Rect::new(
                right_x + col_i as f32 * (seat_w + 8.0),
                ry + row_i as f32 * 50.0,
                seat_w,
                44.0,
            );
            draw_compact_seat_chip(ctx, sr, s_idx, num_players, seat, pointer, buttons);
        }

        let play_y = card.y + card.h - 58.0;
        draw_action_btn(
            ctx,
            Rect::new(right_x, play_y, col_w, 46.0),
            "Play Fortuna",
            true,
            pointer,
            ACT_PLAY,
            0,
            "btn-play",
            "Start Fortuna match",
            buttons,
        );
        return;
    }

    // Portrait / Tablet / Desktop Setup Card (docked left on wide desktop so the 3D board shines on the right!)
    let card_w = (sw - 20.0).min(436.0);
    let seats_h = (num_players as f32) * 48.0;
    let card_h = (436.0 + seats_h).min(sh - 16.0);
    let cx0 = if sw >= 960.0 {
        (sw * 0.05).max(28.0).round()
    } else {
        ((sw - card_w) * 0.5).round()
    };
    let cy0 = ((sh - card_h) * 0.5).max(8.0).round();
    let card = Rect::new(cx0, cy0, card_w, card_h);

    draw_rounded_box(card, 20.0, t.card_bg, Some((1.5, t.card_border)));
    // Retro 1970s Finnish board-game-box double header stripe
    draw_rounded_box(
        Rect::new(card.x + 16.0, card.y + 10.0, card.w - 32.0, 5.0),
        2.5,
        t.accent_red,
        None,
    );
    draw_rounded_box(
        Rect::new(card.x + 16.0, card.y + 17.0, card.w - 32.0, 2.0),
        1.0,
        t.accent_gold,
        None,
    );

    let pad = 16.0;
    let inner_w = card.w - pad * 2.0;
    let ix = card.x + pad;
    let mut y = card.y + 26.0;

    // Header: Title + Preview badge + Version + Settings + Mute icons
    let title_fs = if inner_w < 340.0 { 25.0 } else { 30.0 };
    draw_crisp_text(ctx.font, "FORTUNA", ix, y + 25.0, title_fs, t.fg);
    let tw = measure_crisp_text(ctx.font, "FORTUNA", title_fs).width;
    let pill_w = if inner_w < 340.0 { 62.0 } else { 70.0 };
    let pill = Rect::new(ix + tw + 8.0, y + 7.0, pill_w, 22.0);
    draw_rounded_box(pill, 11.0, t.accent_red, None);
    draw_crisp_text_centered(
        ctx.font,
        "PREVIEW",
        pill.x + pill.w * 0.5,
        pill.y + pill.h * 0.5,
        if inner_w < 340.0 { 10.0 } else { 11.0 },
        WHITE,
    );

    let mute_r = Rect::new(ix + inner_w - 44.0, y, 44.0, 44.0);
    let settings_r = Rect::new(mute_r.x - 48.0, y, 44.0, 44.0);
    draw_icon_btn(
        ctx,
        settings_r,
        pointer,
        ACT_OPEN_SETTINGS,
        0,
        "btn-settings",
        "Open Settings",
        None,
        buttons,
        |c| draw_gear_icon(settings_r.x + 22.0, settings_r.y + 22.0, c),
    );
    draw_icon_btn(
        ctx,
        mute_r,
        pointer,
        ACT_TOGGLE_MUTE,
        0,
        "btn-mute",
        if muted { "Unmute audio" } else { "Mute audio" },
        Some(muted),
        buttons,
        |c| draw_speaker_icon(mute_r.x + 22.0, mute_r.y + 22.0, muted, c),
    );

    let subtitle = format!("Finnish Marble Bagatelle · v{VERSION} · {GIT_SHA}");
    draw_crisp_text(ctx.font, &subtitle, ix, y + 45.0, 12.5, t.muted_fg);
    y += 56.0;

    // Board Selector (2x2 grid)
    draw_crisp_text(ctx.font, "SELECT BOARD", ix, y + 11.0, 11.5, t.muted_fg);
    y += 16.0;
    let grid_h = if sh < 720.0 { 116.0 } else { 128.0 };
    draw_board_grid(
        ctx,
        Rect::new(ix, y, inner_w, grid_h),
        &boards,
        selected_board,
        scores,
        pointer,
        buttons,
    );
    y += grid_h + 12.0;

    // Mode Selector (Solo / 2P / 3P / 4P)
    draw_crisp_text(ctx.font, "MODE & PLAYERS", ix, y + 11.0, 11.5, t.muted_fg);
    y += 16.0;
    draw_mode_pills(
        ctx,
        Rect::new(ix, y, inner_w, 44.0),
        num_players,
        pointer,
        buttons,
    );
    y += 50.0;

    // Board tilt (Gentle / Normal / Steep), saved in localStorage
    draw_crisp_text(ctx.font, "BOARD TILT", ix, y + 11.0, 11.5, t.muted_fg);
    y += 16.0;
    draw_tilt_pills(ctx, Rect::new(ix, y, inner_w, 44.0), pointer, buttons);
    y += 52.0;

    // Per-seat Human/AI & Difficulty controls (each row >= 44 px tall)
    let row_step = ((card.y + card.h - 66.0 - y) / (num_players as f32)).clamp(44.0, 49.0);
    for (s_idx, seat) in seats.iter().enumerate().take(num_players) {
        let rr = Rect::new(ix, y + s_idx as f32 * row_step, inner_w, 44.0);
        draw_seat_setup_row(ctx, rr, s_idx, num_players, seat, pointer, buttons);
    }

    // Bottom CTA Row: Play + Scores + Rules (all >= 46 px tall)
    let cta_y = card.y + card.h - 58.0;
    let sec_w = 88.0_f32.min(inner_w * 0.25);
    let play_w = inner_w - sec_w * 2.0 - 16.0;
    draw_action_btn(
        ctx,
        Rect::new(ix, cta_y, play_w, 46.0),
        "Play",
        true,
        pointer,
        ACT_PLAY,
        0,
        "btn-play",
        "Start Fortuna match",
        buttons,
    );
    draw_action_btn(
        ctx,
        Rect::new(ix + play_w + 8.0, cta_y, sec_w, 46.0),
        "Scores",
        false,
        pointer,
        ACT_OPEN_SCORES,
        0,
        "btn-scores",
        "Open High Scores",
        buttons,
    );
    draw_action_btn(
        ctx,
        Rect::new(ix + play_w + sec_w + 16.0, cta_y, sec_w, 46.0),
        "Rules",
        false,
        pointer,
        ACT_OPEN_HELP,
        0,
        "btn-help",
        "Open Rules and Controls",
        buttons,
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_board_grid(
    ctx: &UiDrawContext,
    area: Rect,
    boards: &[BoardDef; BOARD_COUNT],
    selected: usize,
    scores: &HighScoreBook,
    pointer: Vec2,
    buttons: &mut Vec<HitButton>,
) {
    let t = ctx.theme;
    let gap = 8.0;
    let cw = (area.w - gap) * 0.5;
    let ch = ((area.h - gap) * 0.5).max(48.0);

    let ids: [&'static str; 4] = ["board-0", "board-1", "board-2", "board-3"];
    let tags: [&'static str; 4] = [
        "Square + Triangle",
        "Lusto Museum 150",
        "Salon · 200 Pen",
        "Sprint Cascade",
    ];

    for (i, b) in boards.iter().enumerate() {
        let col = i % 2;
        let row = i / 2;
        let r = Rect::new(
            area.x + col as f32 * (cw + gap),
            area.y + row as f32 * (ch + gap),
            cw,
            ch,
        );
        let is_sel = i == selected;
        let hovered = r.contains(pointer);

        let bg = if is_sel {
            if t.is_dark {
                Color::from_rgba(32, 56, 88, 255)
            } else {
                Color::from_rgba(232, 243, 255, 255)
            }
        } else if hovered {
            t.pill_bg
        } else {
            t.card_alt
        };
        let border_col = if is_sel { t.primary } else { t.card_border };
        let bw = if is_sel { 2.2 } else { 1.0 };
        draw_rounded_box(r, 12.0, bg, Some((bw, border_col)));

        // Board wood + rim mini swatch
        let sw_x = r.x + 14.0;
        let sw_y = r.y + 17.0;
        draw_circle(sw_x, sw_y, 7.5, rgb_color(b.palette.rim_outer, 255));
        draw_circle(sw_x, sw_y, 5.0, rgb_color(b.palette.deck, 255));

        draw_crisp_text(ctx.font, b.short_name, r.x + 26.0, r.y + 21.0, 14.0, t.fg);

        let best = scores.best_for_board(&crate::scores::score_key(b.id));
        let sub = if best > 0 {
            format!("{} · Best {best}", tags[i])
        } else {
            tags[i].to_string()
        };
        draw_crisp_text(
            ctx.font,
            &sub,
            r.x + 10.0,
            r.y + ch - 10.0,
            11.0,
            t.muted_fg,
        );

        ctx.check_focus_ring(r, ACT_SELECT_BOARD, i as i32);
        buttons.push(HitButton {
            rect: r,
            code: ACT_SELECT_BOARD,
            arg: i as i32,
            id: ids[i],
            a11y_label: format!("Board: {}", b.name),
            pressed: Some(is_sel),
            disabled: false,
        });
    }
}

fn draw_tilt_pills(ctx: &UiDrawContext, area: Rect, pointer: Vec2, buttons: &mut Vec<HitButton>) {
    let t = ctx.theme;
    let gap = 6.0;
    let pw = (area.w - gap * 2.0) / 3.0;
    let cur = crate::physics::current_tilt();
    let ids: [&'static str; 3] = ["tilt-0", "tilt-1", "tilt-2"];
    for i in 0..3 {
        let r = Rect::new(area.x + i as f32 * (pw + gap), area.y, pw, 44.0);
        let is_sel = cur == i;
        let bg = if is_sel { t.primary } else if r.contains(pointer) { t.pill_bg } else { t.card_alt };
        let fg = if is_sel { t.primary_fg } else { t.fg };
        draw_rounded_box(r, 11.0, bg, if is_sel { None } else { Some((1.0, t.card_border)) });
        let label = format!("{} {:.1}", crate::physics::TILT_NAMES[i], crate::physics::TILT_DEGS[i]);
        draw_crisp_text_centered(ctx.font, &label, r.x + r.w * 0.5, r.y + r.h * 0.5, 13.5, fg);
        ctx.check_focus_ring(r, ACT_SET_TILT, i as i32);
        buttons.push(HitButton {
            rect: r,
            code: ACT_SET_TILT,
            arg: i as i32,
            id: ids[i],
            a11y_label: format!("Board tilt {}", crate::physics::TILT_NAMES[i]),
            pressed: Some(is_sel),
            disabled: false,
        });
    }
}

fn draw_mode_pills(
    ctx: &UiDrawContext,
    area: Rect,
    num_players: usize,
    pointer: Vec2,
    buttons: &mut Vec<HitButton>,
) {
    let t = ctx.theme;
    let gap = 6.0;
    let pw = (area.w - gap * 3.0) / 4.0;
    let labels = ["Solo", "2P", "3P", "4P"];
    let ids: [&'static str; 4] = ["mode-1", "mode-2", "mode-3", "mode-4"];

    for i in 0..4 {
        let count = i + 1;
        let r = Rect::new(area.x + i as f32 * (pw + gap), area.y, pw, 44.0);
        let is_sel = num_players == count;
        let hovered = r.contains(pointer);
        let bg = if is_sel {
            t.primary
        } else if hovered {
            t.pill_bg
        } else {
            t.card_alt
        };
        let fg = if is_sel { t.primary_fg } else { t.fg };
        let border = if is_sel {
            None
        } else {
            Some((1.0, t.card_border))
        };
        draw_rounded_box(r, 11.0, bg, border);
        draw_crisp_text_centered(
            ctx.font,
            labels[i],
            r.x + r.w * 0.5,
            r.y + r.h * 0.5,
            14.0,
            fg,
        );

        ctx.check_focus_ring(r, ACT_SET_PLAYER_COUNT, count as i32);
        buttons.push(HitButton {
            rect: r,
            code: ACT_SET_PLAYER_COUNT,
            arg: count as i32,
            id: ids[i],
            a11y_label: format!("{} mode", labels[i]),
            pressed: Some(is_sel),
            disabled: false,
        });
    }
}

fn draw_seat_setup_row(
    ctx: &UiDrawContext,
    r: Rect,
    seat_idx: usize,
    total_players: usize,
    seat: &PlayerSeat,
    pointer: Vec2,
    buttons: &mut Vec<HitButton>,
) {
    let t = ctx.theme;
    draw_rounded_box(r, 11.0, t.card_alt, Some((1.0, t.card_border)));
    draw_marble_badge(r.x + 18.0, r.y + r.h * 0.5, 8.0, seat_idx);

    let title = if total_players == 1 && !seat.kind.is_ai() {
        String::from("Player 1 (Solo)")
    } else {
        format!("Seat {}", seat_idx + 1)
    };
    draw_crisp_text(ctx.font, &title, r.x + 33.0, r.y + 27.0, 13.5, t.fg);

    let toggle_ids: [&'static str; 4] = ["seat-ai-0", "seat-ai-1", "seat-ai-2", "seat-ai-3"];
    let diff_ids: [&'static str; 4] = ["seat-diff-0", "seat-diff-1", "seat-diff-2", "seat-diff-3"];

    match seat.kind {
        SeatKind::Human => {
            let btn_w = 88.0;
            let br = Rect::new(r.x + r.w - btn_w - 4.0, r.y, btn_w, 44.0);
            let hov = br.contains(pointer);
            draw_rounded_box(
                Rect::new(br.x + 4.0, br.y + 5.0, br.w - 8.0, 34.0),
                9.0,
                if hov { t.primary } else { t.pill_bg },
                Some((1.0, t.card_border)),
            );
            draw_crisp_text_centered(
                ctx.font,
                "Human",
                br.x + br.w * 0.5,
                br.y + br.h * 0.5,
                13.0,
                if hov { t.primary_fg } else { t.fg },
            );
            ctx.check_focus_ring(br, ACT_TOGGLE_SEAT_AI, seat_idx as i32);
            buttons.push(HitButton {
                rect: br,
                code: ACT_TOGGLE_SEAT_AI,
                arg: seat_idx as i32,
                id: toggle_ids[seat_idx],
                a11y_label: format!("Seat {} Human, switch to AI", seat_idx + 1),
                pressed: Some(false),
                disabled: false,
            });
        }
        SeatKind::Ai(diff) => {
            let diff_w = 78.0;
            let ai_w = 56.0;
            let dr = Rect::new(r.x + r.w - diff_w - 4.0, r.y, diff_w, 44.0);
            let ar = Rect::new(dr.x - ai_w - 4.0, r.y, ai_w, 44.0);

            // AI badge toggle button
            draw_rounded_box(
                Rect::new(ar.x + 2.0, ar.y + 5.0, ar.w - 4.0, 34.0),
                9.0,
                t.primary,
                None,
            );
            draw_crisp_text_centered(
                ctx.font,
                "AI",
                ar.x + ar.w * 0.5,
                ar.y + ar.h * 0.5,
                13.0,
                t.primary_fg,
            );
            ctx.check_focus_ring(ar, ACT_TOGGLE_SEAT_AI, seat_idx as i32);
            buttons.push(HitButton {
                rect: ar,
                code: ACT_TOGGLE_SEAT_AI,
                arg: seat_idx as i32,
                id: toggle_ids[seat_idx],
                a11y_label: format!("Seat {} AI, switch to Human", seat_idx + 1),
                pressed: Some(true),
                disabled: false,
            });

            // Difficulty button (Easy / Normal / Hard)
            let hov_d = dr.contains(pointer);
            draw_rounded_box(
                Rect::new(dr.x + 2.0, dr.y + 5.0, dr.w - 4.0, 34.0),
                9.0,
                if hov_d { t.primary } else { t.pill_bg },
                Some((1.0, t.card_border)),
            );
            draw_crisp_text_centered(
                ctx.font,
                diff.label(),
                dr.x + dr.w * 0.5,
                dr.y + dr.h * 0.5,
                12.5,
                if hov_d { t.primary_fg } else { t.fg },
            );
            ctx.check_focus_ring(dr, ACT_CYCLE_SEAT_DIFF, seat_idx as i32);
            buttons.push(HitButton {
                rect: dr,
                code: ACT_CYCLE_SEAT_DIFF,
                arg: seat_idx as i32,
                id: diff_ids[seat_idx],
                a11y_label: format!("Seat {} AI difficulty {}", seat_idx + 1, diff.label()),
                pressed: None,
                disabled: false,
            });
        }
    }
}

fn draw_compact_seat_chip(
    ctx: &UiDrawContext,
    r: Rect,
    seat_idx: usize,
    _total: usize,
    seat: &PlayerSeat,
    pointer: Vec2,
    buttons: &mut Vec<HitButton>,
) {
    let t = ctx.theme;
    draw_rounded_box(r, 10.0, t.card_alt, Some((1.0, t.card_border)));
    draw_marble_badge(r.x + 14.0, r.y + r.h * 0.5, 6.5, seat_idx);
    let p_tag = format!("P{}", seat_idx + 1);
    draw_crisp_text(ctx.font, &p_tag, r.x + 25.0, r.y + 27.0, 13.0, t.fg);

    let toggle_ids: [&'static str; 4] = ["seat-ai-0", "seat-ai-1", "seat-ai-2", "seat-ai-3"];
    let diff_ids: [&'static str; 4] = ["seat-diff-0", "seat-diff-1", "seat-diff-2", "seat-diff-3"];

    match seat.kind {
        SeatKind::Human => {
            let br = Rect::new(r.x + 52.0, r.y, r.w - 54.0, 44.0);
            let hov = br.contains(pointer);
            draw_rounded_box(
                Rect::new(br.x + 4.0, br.y + 6.0, br.w - 8.0, 32.0),
                8.0,
                if hov { t.primary } else { t.pill_bg },
                None,
            );
            draw_crisp_text_centered(
                ctx.font,
                "Human",
                br.x + br.w * 0.5,
                br.y + br.h * 0.5,
                12.0,
                if hov { t.primary_fg } else { t.fg },
            );
            ctx.check_focus_ring(br, ACT_TOGGLE_SEAT_AI, seat_idx as i32);
            buttons.push(HitButton {
                rect: br,
                code: ACT_TOGGLE_SEAT_AI,
                arg: seat_idx as i32,
                id: toggle_ids[seat_idx],
                a11y_label: format!("Seat {} Human", seat_idx + 1),
                pressed: Some(false),
                disabled: false,
            });
        }
        SeatKind::Ai(diff) => {
            let rem = r.w - 52.0;
            let aw = 44.0_f32.min(rem * 0.44);
            let dw = (rem - aw).max(44.0);
            let ar = Rect::new(r.x + 48.0, r.y, aw, 44.0);
            let dr = Rect::new(ar.x + aw, r.y, dw, 44.0);
            draw_rounded_box(
                Rect::new(ar.x + 2.0, ar.y + 6.0, ar.w - 4.0, 32.0),
                8.0,
                t.primary,
                None,
            );
            draw_crisp_text_centered(
                ctx.font,
                "AI",
                ar.x + ar.w * 0.5,
                ar.y + ar.h * 0.5,
                11.5,
                t.primary_fg,
            );
            ctx.check_focus_ring(ar, ACT_TOGGLE_SEAT_AI, seat_idx as i32);
            buttons.push(HitButton {
                rect: ar,
                code: ACT_TOGGLE_SEAT_AI,
                arg: seat_idx as i32,
                id: toggle_ids[seat_idx],
                a11y_label: format!("Seat {} AI", seat_idx + 1),
                pressed: Some(true),
                disabled: false,
            });

            draw_rounded_box(
                Rect::new(dr.x + 2.0, dr.y + 6.0, dr.w - 6.0, 32.0),
                8.0,
                t.pill_bg,
                None,
            );
            draw_crisp_text_centered(
                ctx.font,
                diff.label(),
                dr.x + dr.w * 0.5 - 2.0,
                dr.y + dr.h * 0.5,
                11.0,
                t.fg,
            );
            ctx.check_focus_ring(dr, ACT_CYCLE_SEAT_DIFF, seat_idx as i32);
            buttons.push(HitButton {
                rect: dr,
                code: ACT_CYCLE_SEAT_DIFF,
                arg: seat_idx as i32,
                id: diff_ids[seat_idx],
                a11y_label: format!("Seat {} difficulty {}", seat_idx + 1, diff.label()),
                pressed: None,
                disabled: false,
            });
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn draw_in_game_hud(
    ctx: &UiDrawContext,
    cam: &BoardCamera,
    board: &BoardDef,
    num_players: usize,
    seats: &[PlayerSeat; 4],
    current_player: usize,
    live_score: i32,
    balls_remaining: u32,
    can_shoot: bool,
    live_power: f32,
    has_shot_once: bool,
    ai_fast: bool,
    status_line: &str,
    popups: &[FloatingPopup],
    muted: bool,
    buttons: &mut Vec<HitButton>,
) {
    let sw = ctx.sw;
    let sh = ctx.sh;
    let t = ctx.theme;
    let pointer: Vec2 = mouse_position().into();
    let is_ai_turn = seats[current_player].kind.is_ai();

    if use_side_rail(sw, sh) {
        // Landscape phone (844x390), Tablet (820x1180), & Desktop (1440x900) Left Side Rail
        let rw = side_rail_width(sw, sh);
        let rail = Rect::new(6.0, 6.0, rw - 6.0, sh - 12.0);
        draw_rounded_box(rail, 16.0, t.card_bg, Some((1.2, t.card_border)));

        let pad = 10.0;
        let iw = rail.w - pad * 2.0;
        let ix = rail.x + pad;
        let mut y = rail.y + 10.0;
        let compact = sh < 460.0;

        // Board & Brand Header + Top-right Mute icon (44x44)
        draw_crisp_text(
            ctx.font,
            "FORTUNA",
            ix,
            y + 18.0,
            if compact { 17.0 } else { 20.0 },
            t.fg,
        );
        draw_crisp_text(
            ctx.font,
            board.short_name,
            ix,
            y + if compact { 33.0 } else { 37.0 },
            12.0,
            t.muted_fg,
        );
        let mute_r = Rect::new(ix + iw - 44.0, y - 2.0, 44.0, 44.0);
        let settings_r = Rect::new(mute_r.x - 48.0, y - 2.0, 44.0, 44.0);
        draw_icon_btn(
            ctx,
            settings_r,
            pointer,
            ACT_OPEN_SETTINGS,
            0,
            "hud-settings",
            "Open Settings",
            None,
            buttons,
            |c| draw_gear_icon(settings_r.x + 22.0, settings_r.y + 22.0, c),
        );
        draw_icon_btn(
            ctx,
            mute_r,
            pointer,
            ACT_TOGGLE_MUTE,
            0,
            "hud-mute",
            if muted { "Unmute audio" } else { "Mute audio" },
            Some(muted),
            buttons,
            |c| draw_speaker_icon(mute_r.x + 22.0, mute_r.y + 22.0, muted, c),
        );
        y += if compact { 44.0 } else { 52.0 };

        // Player Scoreboard Cards
        let card_h = if compact && num_players >= 3 {
            34.0
        } else if compact {
            42.0
        } else {
            50.0
        };
        for (p_idx, seat) in seats.iter().enumerate().take(num_players) {
            let is_cur = p_idx == current_player;
            let p_score = if is_cur { live_score } else { seat.score };
            let pr = Rect::new(ix, y, iw, card_h);
            let bg = if is_cur {
                if t.is_dark {
                    Color::from_rgba(30, 54, 86, 255)
                } else {
                    Color::from_rgba(229, 241, 255, 255)
                }
            } else {
                t.card_alt
            };
            let bc = if is_cur { t.primary } else { t.card_border };
            draw_rounded_box(pr, 10.0, bg, Some((if is_cur { 2.0 } else { 1.0 }, bc)));

            draw_marble_badge(pr.x + 14.0, pr.y + pr.h * 0.5, 6.5, p_idx);
            let name = seat.short_label(p_idx, num_players);
            draw_crisp_text(
                ctx.font,
                &name,
                pr.x + 26.0,
                pr.y + pr.h * 0.5 + 5.0,
                13.0,
                t.fg,
            );

            let right_txt = if is_cur {
                format!("{p_score} · {balls_remaining}/10")
            } else {
                format!("{p_score}")
            };
            let dim = measure_crisp_text(ctx.font, &right_txt, 13.5);
            draw_crisp_text(
                ctx.font,
                &right_txt,
                pr.x + pr.w - dim.width - 10.0,
                pr.y + pr.h * 0.5 + 5.0,
                13.5,
                if is_cur { t.fg } else { t.muted_fg },
            );
            y += card_h + 5.0;
        }

        // Power Meter Bar / Status on non- cramped heights
        if !compact || num_players <= 2 {
            y += 4.0;
            let bar_r = Rect::new(ix, y, iw, 16.0);
            draw_rounded_box(bar_r, 8.0, t.card_alt, Some((1.5, t.fg)));
            if live_power > 0.01 {
                let fw = ((bar_r.w - 4.0) * live_power.clamp(0.0, 1.0)).max(6.0);
                draw_rounded_box(
                    Rect::new(bar_r.x + 2.0, bar_r.y + 2.0, fw, bar_r.h - 4.0),
                    6.0,
                    power_color(live_power),
                    None,
                );
            }
            let p_label = if live_power > 0.01 {
                String::from("Power")
            } else {
                status_line.to_string()
            };
            draw_crisp_text(ctx.font, &p_label, ix, y + 34.0, 14.0, t.fg);
            y += 42.0;
        }

        // Skip AI button when AI is playing
        if is_ai_turn {
            let skip_y = (rail.y + rail.h - 150.0).max(y + 2.0);
            draw_action_btn(
                ctx,
                Rect::new(ix, skip_y, iw, 44.0),
                if ai_fast {
                    "Fast AI (2.5x)"
                } else {
                    "Skip AI ››"
                },
                !ai_fast,
                pointer,
                ACT_SKIP_AI,
                0,
                "hud-skip-ai",
                "Speed up AI turn",
                buttons,
            );
        }

        // Bottom 2x2 action grid (Setup, Restart, Scores, Rules — all 44 px tall!)
        let grid_y = rail.y + rail.h - 98.0;
        let bw = (iw - 6.0) * 0.5;
        draw_action_btn(
            ctx,
            Rect::new(ix, grid_y, bw, 44.0),
            "‹ Setup",
            false,
            pointer,
            ACT_BACK_TO_SETUP,
            0,
            "hud-setup",
            "Return to Setup screen",
            buttons,
        );
        draw_action_btn(
            ctx,
            Rect::new(ix + bw + 6.0, grid_y, bw, 44.0),
            "Restart",
            false,
            pointer,
            ACT_RESTART_MATCH,
            0,
            "hud-restart",
            "Restart match",
            buttons,
        );
        draw_action_btn(
            ctx,
            Rect::new(ix, grid_y + 48.0, bw, 44.0),
            "Scores",
            false,
            pointer,
            ACT_OPEN_SCORES,
            0,
            "hud-scores",
            "Open High Scores",
            buttons,
        );
        draw_action_btn(
            ctx,
            Rect::new(ix + bw + 6.0, grid_y + 48.0, bw, 44.0),
            "Rules",
            false,
            pointer,
            ACT_OPEN_HELP,
            0,
            "hud-help",
            "Open Rules",
            buttons,
        );
    } else {
        // Phone Portrait Compact Single-Row Top HUD Bar (height = 48 px <= 52 px, all buttons >= 44x44 px!)
        let bar = Rect::new(4.0, 2.0, sw - 8.0, 46.0);
        draw_rounded_box(bar, 13.0, t.card_bg, Some((1.0, t.card_border)));

        // Left: Setup button (46x44 px)
        let back_r = Rect::new(bar.x + 1.0, bar.y + 1.0, 46.0, 44.0);
        draw_icon_btn(
            ctx,
            back_r,
            pointer,
            ACT_BACK_TO_SETUP,
            0,
            "hud-setup",
            "Back to Setup",
            None,
            buttons,
            |c| {
                draw_crisp_text_centered(ctx.font, "‹", back_r.x + 23.0, back_r.y + 21.0, 22.0, c);
            },
        );

        // Right: Scores (44x44), Settings (44x44), Mute (44x44)
        let mute_r = Rect::new(bar.x + bar.w - 45.0, bar.y + 1.0, 44.0, 44.0);
        let settings_r = Rect::new(mute_r.x - 46.0, bar.y + 1.0, 44.0, 44.0);
        let score_btn_r = Rect::new(settings_r.x - 46.0, bar.y + 1.0, 44.0, 44.0);

        draw_icon_btn(
            ctx,
            score_btn_r,
            pointer,
            ACT_OPEN_SCORES,
            0,
            "hud-scores",
            "Open High Scores",
            None,
            buttons,
            |c| draw_trophy_icon(score_btn_r.x + 22.0, score_btn_r.y + 22.0, c),
        );
        draw_icon_btn(
            ctx,
            settings_r,
            pointer,
            ACT_OPEN_SETTINGS,
            0,
            "hud-settings",
            "Open Settings",
            None,
            buttons,
            |c| draw_gear_icon(settings_r.x + 22.0, settings_r.y + 22.0, c),
        );
        draw_icon_btn(
            ctx,
            mute_r,
            pointer,
            ACT_TOGGLE_MUTE,
            0,
            "hud-mute",
            if muted { "Unmute audio" } else { "Mute audio" },
            Some(muted),
            buttons,
            |c| draw_speaker_icon(mute_r.x + 22.0, mute_r.y + 22.0, muted, c),
        );

        // Center: Active Player Marble Jewel + Score & Balls Left (e.g. "125 · 7/10")
        let mid_x0 = back_r.x + back_r.w + 4.0;
        let mid_x1 = score_btn_r.x - 4.0;
        let mid_cx = (mid_x0 + mid_x1) * 0.5;
        let mid_cy = bar.y + bar.h * 0.5;

        let seat_prefix = if num_players > 1 {
            format!(
                "{} · ",
                seats[current_player].short_label(current_player, num_players)
            )
        } else {
            String::new()
        };
        let center_text = format!("{seat_prefix}{live_score} · {balls_remaining}/10");
        let td = measure_crisp_text(ctx.font, &center_text, 15.0);
        let total_w = td.width + 18.0;
        let dot_x = (mid_cx - total_w * 0.5 + 6.0).max(mid_x0 + 8.0);
        draw_marble_badge(dot_x, mid_cy, 6.5, current_player);
        draw_crisp_text(
            ctx.font,
            &center_text,
            dot_x + 12.0,
            mid_cy + 5.5,
            15.0,
            t.fg,
        );

        // Bottom status bar: fills the band under the board with a high-contrast card
        let board_bot = cam
            .project_board(0.0, 0.0, 0.0)
            .map(|p| p.y)
            .unwrap_or(sh - 60.0)
            .clamp(60.0, sh - 40.0);
        let band = sh - board_bot;
        let bar_h = (band - 16.0).clamp(36.0, 64.0);
        let bar_y = board_bot + ((band - bar_h) * 0.5).max(4.0);
        let bar = Rect::new(12.0, bar_y.min(sh - bar_h - 6.0), sw - 24.0, bar_h);
        draw_rounded_box(bar, 14.0, t.card_bg, Some((1.5, t.card_border)));
        let strip_txt = format!("{} · {}", board.short_name, status_line);
        let fs = if bar_h >= 50.0 { 17.0 } else { 14.5 };
        draw_crisp_text_centered(
            ctx.font,
            &strip_txt,
            bar.x + bar.w * 0.5,
            bar.y + bar.h * 0.5,
            fs,
            t.fg,
        );

        // Floating Skip AI button on phone portrait during AI turn (>= 44 px tall)
        if is_ai_turn {
            draw_action_btn(
                ctx,
                Rect::new(10.0, sh - 74.0, 118.0, 44.0),
                if ai_fast { "2.5x AI" } else { "Skip AI ››" },
                true,
                pointer,
                ACT_SKIP_AI,
                0,
                "hud-skip-ai",
                "Speed up AI turn",
                buttons,
            );
        }
    }

    // Accessible keyboard/screen-reader shoot trigger when ready on human turn
    if !is_ai_turn && can_shoot {
        buttons.push(HitButton {
            rect: Rect::new(-100.0, -100.0, 1.0, 1.0),
            code: ACT_SHOOT_MEDIUM,
            arg: 650,
            id: "a11y-shoot",
            a11y_label: String::from("Shoot marble (medium power)"),
            pressed: None,
            disabled: false,
        });
    }

    // Live Glowing Power Gauge next to the 3D Shooter Ramp when charging/dragging or AI pulling
    if live_power > 0.01 {
        if let (Some(p_lo), Some(p_hi)) = (
            cam.project_board(15.2, 8.0, 0.8),
            cam.project_board(15.2, 32.0, 0.8),
        ) {
            let gx = (p_lo.x + 12.0).min(sw - 24.0);
            let gy_bot = p_lo.y;
            let gy_top = p_hi.y;
            let gh = (gy_bot - gy_top).abs().clamp(84.0, 210.0);
            let gy0 = gy_bot - gh;
            let gauge_r = Rect::new(gx - 8.0, gy0, 16.0, gh);
            draw_rounded_box(gauge_r, 8.0, t.card_bg, Some((2.0, t.fg)));

            let fill_h = ((gh - 6.0) * live_power.clamp(0.0, 1.0)).max(6.0);
            let p_col = power_color(live_power);
            draw_rounded_box(
                Rect::new(
                    gauge_r.x + 3.0,
                    gauge_r.y + gh - 3.0 - fill_h,
                    gauge_r.w - 6.0,
                    fill_h,
                ),
                5.0,
                p_col,
                None,
            );

            // No percentage label: the bar itself shows the strength (Kim, v0.1.3)
        }
    }

    // Animated "Swipe up to shoot" arrow hint on the ramp before the player's first shot
    if !has_shot_once && !is_ai_turn && can_shoot && live_power <= 0.01 {
        if let (Some(p0), Some(p1)) = (
            cam.project_board(LAUNCH_X, LAUNCH_Y + 4.5, 0.9),
            cam.project_board(LAUNCH_X, LAUNCH_Y + 18.5, 0.9),
        ) {
            let bob = if ctx.reduced_motion {
                0.0
            } else {
                ((ctx.time * 3.4).sin() as f32) * 5.0
            };
            let a_col = Color::from_rgba(255, 214, 102, 235);
            let s0 = vec2(p0.x, p0.y + bob);
            let s1 = vec2(p1.x, p1.y + bob);
            draw_line(s0.x, s0.y, s1.x, s1.y, 3.0, a_col);
            let dir = (s1 - s0).normalize_or_zero();
            let perp = vec2(-dir.y, dir.x);
            draw_triangle(
                s1 + dir * 5.0,
                s1 - dir * 8.0 + perp * 6.5,
                s1 - dir * 8.0 - perp * 6.5,
                a_col,
            );

            let hint = "Swipe up to shoot";
            let hw = measure_crisp_text(ctx.font, hint, 12.0).width + 18.0;
            let hx = (s1.x - hw + 14.0).clamp(8.0, sw - hw - 8.0);
            let hy = (s1.y - 30.0).max(56.0);
            let hr = Rect::new(hx, hy, hw, 24.0);
            draw_rounded_box(hr, 12.0, t.card_bg, Some((1.2, a_col)));
            draw_crisp_text_centered(
                ctx.font,
                hint,
                hr.x + hr.w * 0.5,
                hr.y + hr.h * 0.5,
                12.0,
                t.fg,
            );
        }
    }

    // Floating 3D->2D Score & Bonus Popups, stacked so concurrent popups never overlap
    let mut placed: Vec<Rect> = Vec::new();
    for pop in popups {
        if let Some(sp) = cam.project_board(pop.board_pos.0, pop.board_pos.1, 1.3) {
            let frac = (pop.age / pop.ttl).clamp(0.0, 1.0);
            let alpha = ((1.0 - frac * frac) * 250.0).clamp(0.0, 255.0) as u8;
            let rise = if ctx.reduced_motion { 0.0 } else { frac * 22.0 };
            let pw = measure_crisp_text(ctx.font, &pop.text, 14.5).width + 20.0;
            let px = (sp.x - pw * 0.5).clamp(6.0, sw - pw - 6.0);
            // Sit clearly above the hole so its numeral (printed below the hole) stays readable
            let mut py = (sp.y - 34.0 - rise).max(52.0);
            let mut pr = Rect::new(px, py, pw, 26.0);
            for _ in 0..12 {
                let hit = placed.iter().find(|q| {
                    pr.x < q.x + q.w + 4.0 && q.x < pr.x + pr.w + 4.0 && pr.y < q.y + q.h + 3.0 && q.y < pr.y + pr.h + 3.0
                });
                match hit {
                    Some(q) => {
                        py = q.y - pr.h - 4.0;
                        if py < 52.0 { py = q.y + q.h + 4.0; }
                        pr = Rect::new(px, py, pw, 26.0);
                    }
                    None => break,
                }
            }
            placed.push(pr);
            let bg = Color::from_rgba(14, 22, 36, alpha.min(230));
            let border_c = rgb_color(pop.accent, alpha);
            draw_rounded_box(pr, 13.0, bg, Some((1.6, border_c)));
            draw_crisp_text_centered(
                ctx.font,
                &pop.text,
                pr.x + pr.w * 0.5,
                pr.y + pr.h * 0.5,
                14.5,
                Color::from_rgba(255, 248, 225, alpha),
            );
        }
    }
}

pub fn draw_help_modal(ctx: &UiDrawContext, buttons: &mut Vec<HitButton>) {
    let t = ctx.theme;
    let sw = ctx.sw;
    let sh = ctx.sh;
    let pointer: Vec2 = mouse_position().into();

    draw_rectangle(0.0, 0.0, sw, sh, t.scrim);
    let compact = sh < 460.0;
    let mw = (sw - 20.0).min(if compact { 660.0 } else { 500.0 });
    let mh = (sh - 16.0).min(if compact { 370.0 } else { 510.0 });
    let card = Rect::new(((sw - mw) * 0.5).round(), ((sh - mh) * 0.5).round(), mw, mh);
    draw_rounded_box(card, 18.0, t.card_bg, Some((1.5, t.card_border)));

    let pad = 16.0;
    let ix = card.x + pad;
    let iw = card.w - pad * 2.0;
    let mut y = card.y + 12.0;

    draw_crisp_text(ctx.font, "Rules & Controls", ix, y + 22.0, 20.0, t.fg);
    let close_r = Rect::new(card.x + card.w - 50.0, card.y + 8.0, 44.0, 44.0);
    draw_icon_btn(
        ctx,
        close_r,
        pointer,
        ACT_CLOSE_MODAL,
        0,
        "modal-close",
        "Close Rules",
        None,
        buttons,
        |c| {
            draw_crisp_text_centered(ctx.font, "×", close_r.x + 22.0, close_r.y + 21.0, 22.0, c);
        },
    );
    y += 38.0;

    let fs = if compact { 12.0 } else { 13.0 };
    let lh = if compact { 16.5 } else { 18.5 };
    let tilt_body = format!(
        "Current tilt: {} ({:.1}). Choose Gentle, Normal or Steep on the setup screen (or press T there). A gentler board rolls slower; high scores are kept separately per tilt.",
        crate::physics::TILT_NAMES[crate::physics::current_tilt()],
        crate::physics::TILT_DEGS[crate::physics::current_tilt()]
    );
    let sections: &[(&str, &str, bool)] = &[
        (
            "1. Shoot 10 Glass Marbles",
            "Launch marbles up the right wooden ramp so they sweep around the top arch and settle in recessed scoring holes or U-shaped nail pens. Hole marbles lock in; nail-pen marbles can still be knocked around!",
            false,
        ),
        (
            "2. Classic Board Special Markings",
            "Right Square (5/50): Touch = +5 pts, Stay = +50 pts into 50-pen. Left Triangle: Touch = +1 replay ball, Stay = return all rolled-down balls!",
            true,
        ),
        (
            "3. Controls & Shortcuts",
            "Swipe up the ramp (flick) or pull the stick down & release. On keyboard, hold Space / Down Arrow / Enter and release (rebindable in Settings). Hotkeys: Esc Settings · 0 Mute · H Rules · L Scores · R Restart.",
            false,
        ),
        ("4. Board Tilt", tilt_body.as_str(), false),
    ];

    for &(heading, body, show_loop) in sections {
        y += if compact { 2.0 } else { 5.0 };
        draw_crisp_text(ctx.font, heading, ix, y + fs, fs + 1.0, t.primary);
        if show_loop {
            let tw = measure_crisp_text(ctx.font, heading, fs + 1.0).width;
            draw_replay_loop_icon(ix + tw + 13.0, y + fs * 0.62, 5.2, t.accent_red);
        }
        y += lh + 2.0;
        draw_wrapped_paragraph(ctx.font, body, ix, &mut y, iw, fs, lh, t.fg);
    }

    let foot_y = card.y + card.h - 52.0;
    let stamp = if iw < 360.0 {
        format!("v{VERSION} · {GIT_SHA} · (c) 2026 Kim Nyberg")
    } else {
        format!("v{VERSION} · Preview · {GIT_SHA} · (c) 2026 Kim Nyberg")
    };
    draw_crisp_text(ctx.font, &stamp, ix, foot_y + 27.0, 11.0, t.muted_fg);

    let ok_w = 96.0;
    draw_action_btn(
        ctx,
        Rect::new(ix + iw - ok_w, foot_y, ok_w, 44.0),
        "Got It",
        true,
        pointer,
        ACT_CLOSE_MODAL,
        0,
        "help-ok",
        "Close Rules dialog",
        buttons,
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_wrapped_paragraph(
    font: Option<&Font>,
    text: &str,
    x: f32,
    y: &mut f32,
    max_w: f32,
    size_px: f32,
    line_h: f32,
    col: Color,
) {
    let mut line = String::new();
    for word in text.split_whitespace() {
        let candidate = if line.is_empty() {
            word.to_string()
        } else {
            format!("{line} {word}")
        };
        if !line.is_empty() && measure_crisp_text(font, &candidate, size_px).width > max_w {
            draw_crisp_text(font, &line, x, *y + size_px, size_px, col);
            *y += line_h;
            line.clear();
            line.push_str(word);
        } else {
            line = candidate;
        }
    }
    if !line.is_empty() {
        draw_crisp_text(font, &line, x, *y + size_px, size_px, col);
        *y += line_h;
    }
}

pub fn draw_scores_modal(
    ctx: &UiDrawContext,
    tab_idx: usize,
    scores: &HighScoreBook,
    buttons: &mut Vec<HitButton>,
) {
    let t = ctx.theme;
    let sw = ctx.sw;
    let sh = ctx.sh;
    let pointer: Vec2 = mouse_position().into();
    let boards = all_boards();
    let active_tab = tab_idx % BOARD_COUNT;

    draw_rectangle(0.0, 0.0, sw, sh, t.scrim);
    let compact = sh < 460.0;
    let mw = (sw - 24.0).min(520.0);
    let mh = (sh - 20.0).min(if compact { 370.0 } else { 490.0 });
    let card = Rect::new(((sw - mw) * 0.5).round(), ((sh - mh) * 0.5).round(), mw, mh);
    draw_rounded_box(card, 18.0, t.card_bg, Some((1.5, t.card_border)));

    let pad = 14.0;
    let ix = card.x + pad;
    let iw = card.w - pad * 2.0;
    let mut y = card.y + 12.0;

    draw_crisp_text(ctx.font, "High Scores", ix, y + 18.0, 20.0, t.fg);
    draw_crisp_text(
        ctx.font,
        boards[active_tab].subtitle,
        ix,
        y + 35.0,
        11.5,
        t.muted_fg,
    );
    let close_r = Rect::new(card.x + card.w - 50.0, card.y + 8.0, 44.0, 44.0);
    draw_icon_btn(
        ctx,
        close_r,
        pointer,
        ACT_CLOSE_MODAL,
        0,
        "scores-close",
        "Close High Scores",
        None,
        buttons,
        |c| {
            draw_crisp_text_centered(ctx.font, "×", close_r.x + 22.0, close_r.y + 21.0, 22.0, c);
        },
    );
    y += 46.0;

    // 4 Board Filter Tabs (each 44 px tall!)
    let gap = 5.0;
    let tw = (iw - gap * 3.0) / 4.0;
    let tab_ids: [&'static str; 4] = ["tab-0", "tab-1", "tab-2", "tab-3"];
    let tab_names: [&'static str; 4] = ["Classic", "Lusto", "Salon", "Sprint"];
    for i in 0..4 {
        let tr = Rect::new(ix + i as f32 * (tw + gap), y, tw, 44.0);
        let sel = i == active_tab;
        let hov = tr.contains(pointer);
        let bg = if sel {
            t.primary
        } else if hov {
            t.pill_bg
        } else {
            t.card_alt
        };
        draw_rounded_box(
            tr,
            10.0,
            bg,
            if sel {
                None
            } else {
                Some((1.0, t.card_border))
            },
        );
        draw_crisp_text_centered(
            ctx.font,
            tab_names[i],
            tr.x + tr.w * 0.5,
            tr.y + tr.h * 0.5,
            12.5,
            if sel { t.primary_fg } else { t.fg },
        );
        ctx.check_focus_ring(tr, ACT_SCORES_TAB, i as i32);
        buttons.push(HitButton {
            rect: tr,
            code: ACT_SCORES_TAB,
            arg: i as i32,
            id: tab_ids[i],
            a11y_label: format!("{} high scores tab", boards[i].name),
            pressed: Some(sel),
            disabled: false,
        });
    }
    y += 52.0;

    let list_key = crate::scores::score_key(boards[active_tab].id);
    let list = scores.for_board(&list_key);
    draw_crisp_text(
        ctx.font,
        &format!("Tilt: {} (scores are kept per tilt)", crate::physics::TILT_NAMES[crate::physics::current_tilt()]),
        ix,
        y - 4.0,
        12.5,
        t.fg,
    );
    y += 10.0;
    let avail_h = card.y + card.h - 58.0 - y;
    if list.is_empty() {
        draw_rounded_box(
            Rect::new(ix, y, iw, avail_h.max(70.0)),
            12.0,
            t.card_alt,
            Some((1.0, t.card_border)),
        );
        draw_crisp_text_centered(
            ctx.font,
            "No scores on this board at this tilt yet.",
            ix + iw * 0.5,
            y + avail_h * 0.45,
            14.0,
            t.muted_fg,
        );
        draw_crisp_text_centered(
            ctx.font,
            "Finish a 10-marble round to claim #1!",
            ix + iw * 0.5,
            y + avail_h * 0.45 + 22.0,
            12.5,
            t.muted_fg,
        );
    } else {
        let row_h = (avail_h / 8.0).clamp(24.0, 36.0);
        for (rank, entry) in list.iter().enumerate() {
            let ry = y + rank as f32 * row_h;
            if ry + row_h > card.y + card.h - 52.0 {
                break;
            }
            if rank % 2 == 0 {
                draw_rounded_box(Rect::new(ix, ry, iw, row_h - 2.0), 7.0, t.card_alt, None);
            }
            let r_txt = format!("#{}", rank + 1);
            draw_crisp_text(
                ctx.font,
                &r_txt,
                ix + 10.0,
                ry + row_h * 0.5 + 4.5,
                13.0,
                if rank == 0 { t.accent_gold } else { t.muted_fg },
            );
            draw_crisp_text(
                ctx.font,
                &entry.player_name,
                ix + 44.0,
                ry + row_h * 0.5 + 4.5,
                13.5,
                t.fg,
            );
            draw_crisp_text(
                ctx.font,
                &entry.date_label,
                ix + iw - 150.0,
                ry + row_h * 0.5 + 4.5,
                12.0,
                t.muted_fg,
            );
            let s_txt = entry.score.to_string();
            let sw_txt = measure_crisp_text(ctx.font, &s_txt, 14.0).width;
            draw_crisp_text(
                ctx.font,
                &s_txt,
                ix + iw - sw_txt - 12.0,
                ry + row_h * 0.5 + 4.5,
                14.0,
                t.fg,
            );
        }
    }

    let foot_y = card.y + card.h - 52.0;
    draw_action_btn(
        ctx,
        Rect::new(ix + iw - 108.0, foot_y, 108.0, 44.0),
        "Close",
        true,
        pointer,
        ACT_CLOSE_MODAL,
        0,
        "scores-done",
        "Close High Scores",
        buttons,
    );
}

pub fn draw_match_summary_modal(
    ctx: &UiDrawContext,
    board: &BoardDef,
    num_players: usize,
    seats: &[PlayerSeat; 4],
    buttons: &mut Vec<HitButton>,
) {
    let t = ctx.theme;
    let sw = ctx.sw;
    let sh = ctx.sh;
    let pointer: Vec2 = mouse_position().into();

    draw_rectangle(0.0, 0.0, sw, sh, t.scrim);
    let compact = sh < 440.0;
    let mw = (sw - 24.0).min(440.0);
    let mh = (220.0 + (num_players as f32) * 48.0).min(sh - 20.0);
    let card = Rect::new(((sw - mw) * 0.5).round(), ((sh - mh) * 0.5).round(), mw, mh);
    draw_rounded_box(card, 20.0, t.card_bg, Some((1.8, t.card_border)));
    draw_rounded_box(
        Rect::new(card.x + 16.0, card.y + 10.0, card.w - 32.0, 5.0),
        2.5,
        t.accent_gold,
        None,
    );

    // Stable rank order descending by score
    let mut order = [0usize, 1, 2, 3];
    for i in 1..num_players {
        let mut j = i;
        while j > 0 && seats[order[j - 1]].score < seats[order[j]].score {
            order.swap(j - 1, j);
            j -= 1;
        }
    }

    let top_seat = order[0];
    let top_score = seats[top_seat].score;
    let is_tie = num_players > 1 && seats[order[1]].score == top_score;
    let any_new_best = (0..num_players).any(|i| seats[i].new_best);

    let headline = if num_players == 1 {
        format!("Round Complete — {top_score} pts!")
    } else if is_tie {
        format!("Tie Game — {top_score} pts!")
    } else {
        format!(
            "{} Wins!",
            seats[top_seat].display_name(top_seat, num_players)
        )
    };

    let pad = 16.0;
    let ix = card.x + pad;
    let iw = card.w - pad * 2.0;
    let mut y = card.y + 24.0;

    draw_crisp_text(
        ctx.font,
        &headline,
        ix,
        y + 22.0,
        if compact { 19.0 } else { 22.0 },
        t.fg,
    );
    y += 30.0;

    draw_crisp_text(ctx.font, board.name, ix, y + 14.0, 13.0, t.muted_fg);
    if any_new_best {
        let bw = 124.0;
        let br = Rect::new(ix + iw - bw, y - 2.0, bw, 22.0);
        draw_rounded_box(br, 11.0, t.accent_gold, None);
        draw_crisp_text_centered(
            ctx.font,
            "NEW HIGH SCORE!",
            br.x + br.w * 0.5,
            br.y + br.h * 0.5,
            10.5,
            Color::from_rgba(24, 16, 6, 255),
        );
    }
    y += 26.0;

    let row_h = ((card.y + card.h - 68.0 - y) / (num_players as f32)).clamp(36.0, 46.0);
    for (rank, &s_idx) in order.iter().take(num_players).enumerate() {
        let seat = &seats[s_idx];
        let rr = Rect::new(ix, y + rank as f32 * row_h, iw, row_h - 4.0);
        let is_win = seat.score == top_score;
        draw_rounded_box(
            rr,
            10.0,
            if is_win { t.pill_bg } else { t.card_alt },
            Some((
                if is_win { 1.6 } else { 1.0 },
                if is_win { t.accent_gold } else { t.card_border },
            )),
        );
        draw_marble_badge(rr.x + 16.0, rr.y + rr.h * 0.5, 7.0, s_idx);
        let label = format!("#{}  {}", rank + 1, seat.display_name(s_idx, num_players));
        draw_crisp_text(
            ctx.font,
            &label,
            rr.x + 30.0,
            rr.y + rr.h * 0.5 + 5.0,
            13.5,
            t.fg,
        );

        let sc_str = if seat.new_best {
            format!("BEST · {}", seat.score)
        } else {
            format!("{} pts", seat.score)
        };
        let sw_t = measure_crisp_text(ctx.font, &sc_str, 14.0).width;
        draw_crisp_text(
            ctx.font,
            &sc_str,
            rr.x + rr.w - sw_t - 12.0,
            rr.y + rr.h * 0.5 + 5.0,
            14.0,
            if seat.new_best { t.accent_gold } else { t.fg },
        );
    }

    let cta_y = card.y + card.h - 56.0;
    let half_w = (iw - 10.0) * 0.5;
    draw_action_btn(
        ctx,
        Rect::new(ix, cta_y, half_w, 46.0),
        "Play Again",
        true,
        pointer,
        ACT_RESTART_MATCH,
        0,
        "sum-again",
        "Play Again on this board",
        buttons,
    );
    draw_action_btn(
        ctx,
        Rect::new(ix + half_w + 10.0, cta_y, half_w, 46.0),
        "Setup",
        false,
        pointer,
        ACT_BACK_TO_SETUP,
        0,
        "sum-setup",
        "Change Board or Players",
        buttons,
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_action_btn(
    ctx: &UiDrawContext,
    r: Rect,
    label: &str,
    primary: bool,
    pointer: Vec2,
    code: i32,
    arg: i32,
    id: &'static str,
    a11y_label: &str,
    buttons: &mut Vec<HitButton>,
) {
    let t = ctx.theme;
    let hov = r.contains(pointer);
    let bg = if primary {
        if hov {
            t.accent_red
        } else {
            t.primary
        }
    } else if hov {
        t.pill_bg
    } else {
        t.card_alt
    };
    let fg = if primary { WHITE.with_alpha(1.0) } else { t.fg };
    let actual_fg = if primary && !hov { t.primary_fg } else { fg };
    let border = if primary {
        None
    } else {
        Some((1.0, t.card_border))
    };
    draw_rounded_box(r, 12.0, bg, border);
    draw_crisp_text_centered(
        ctx.font,
        label,
        r.x + r.w * 0.5,
        r.y + r.h * 0.5,
        14.0,
        actual_fg,
    );
    ctx.check_focus_ring(r, code, arg);
    buttons.push(HitButton {
        rect: r,
        code,
        arg,
        id,
        a11y_label: a11y_label.to_string(),
        pressed: None,
        disabled: false,
    });
}

#[allow(clippy::too_many_arguments)]
fn draw_icon_btn(
    ctx: &UiDrawContext,
    r: Rect,
    pointer: Vec2,
    code: i32,
    arg: i32,
    id: &'static str,
    a11y_label: &str,
    pressed: Option<bool>,
    buttons: &mut Vec<HitButton>,
    icon_fn: impl FnOnce(Color),
) {
    let t = ctx.theme;
    let hov = r.contains(pointer);
    let bg = if hov { t.pill_bg } else { t.card_alt };
    draw_rounded_box(
        Rect::new(r.x + 2.0, r.y + 2.0, r.w - 4.0, r.h - 4.0),
        10.0,
        bg,
        Some((1.0, t.card_border)),
    );
    icon_fn(t.fg);
    ctx.check_focus_ring(r, code, arg);
    buttons.push(HitButton {
        rect: r,
        code,
        arg,
        id,
        a11y_label: a11y_label.to_string(),
        pressed,
        disabled: false,
    });
}

trait ColorAlphaExt {
    fn with_alpha(self, a: f32) -> Color;
}

impl ColorAlphaExt for Color {
    fn with_alpha(mut self, a: f32) -> Color {
        self.a = a;
        self
    }
}

fn power_color(p: f32) -> Color {
    if p < 0.45 {
        Color::from_rgba(34, 197, 94, 255)
    } else if p < 0.78 {
        Color::from_rgba(245, 158, 11, 255)
    } else {
        Color::from_rgba(225, 62, 46, 255)
    }
}

pub fn build_a11y_sync_json(
    screen_name: &str,
    help_text: &str,
    announce: Option<&str>,
    board_idx: usize,
    tilt_idx: usize,
    muted: bool,
    buttons: &[HitButton],
) -> String {
    use crate::scores::push_json_escaped;
    let mut out = String::with_capacity(1024);
    out.push_str("{\"screen\":\"");
    push_json_escaped(&mut out, screen_name);
    out.push_str("\",\"help_text\":\"");
    push_json_escaped(&mut out, help_text);
    out.push_str("\",\"board_idx\":");
    out.push_str(&board_idx.to_string());
    out.push_str(",\"tilt_idx\":");
    out.push_str(&tilt_idx.to_string());
    out.push_str(",\"muted\":");
    out.push_str(if muted { "true" } else { "false" });
    if let Some(msg) = announce {
        if !msg.is_empty() {
            out.push_str(",\"announce\":\"");
            push_json_escaped(&mut out, msg);
            out.push('"');
        }
    }
    out.push_str(",\"buttons\":[");
    for (i, b) in buttons.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push_str("{\"id\":\"");
        push_json_escaped(&mut out, b.id);
        out.push_str("\",\"label\":\"");
        push_json_escaped(&mut out, &b.a11y_label);
        out.push_str("\",\"code\":");
        out.push_str(&b.code.to_string());
        out.push_str(",\"arg\":");
        out.push_str(&b.arg.to_string());
        if let Some(p) = b.pressed {
            out.push_str(",\"pressed\":");
            out.push_str(if p { "true" } else { "false" });
        }
        if b.disabled {
            out.push_str(",\"disabled\":true");
        }
        out.push('}');
    }
    out.push_str("]}");
    out
}

#[allow(clippy::too_many_arguments)]
pub fn sync_a11y_if_changed(
    last_sig: &mut String,
    screen_name: &str,
    help_text: &str,
    announce: &mut Option<String>,
    board_idx: usize,
    tilt_idx: usize,
    muted: bool,
    buttons: &[HitButton],
) {
    let mut sig = format!("{screen_name}|{help_text}|{board_idx}|{tilt_idx}|{muted}|");
    for b in buttons {
        sig.push_str(b.id);
        sig.push(':');
        sig.push_str(&b.a11y_label);
        sig.push(':');
        if let Some(p) = b.pressed {
            sig.push(if p { '1' } else { '0' });
        }
        sig.push(';');
    }
    if sig != *last_sig || announce.is_some() {
        *last_sig = sig;
        let msg = announce.take();
        let json = build_a11y_sync_json(
            screen_name,
            help_text,
            msg.as_deref(),
            board_idx,
            tilt_idx,
            muted,
            buttons,
        );
        platform::sync(&json);
    }
}
