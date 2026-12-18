//! Physical geometry, palettes, scoring holes, nail pens, and special zones
//! for all four Fortuna boards (logical coordinates in centimetres, 30 x 59 cm).

#[allow(dead_code)]
pub const BOARD_W: f32 = 30.0;
pub const BOARD_L: f32 = 59.0;
pub const HALF_W: f32 = 15.0;

pub const ARCH_CX: f32 = 0.0;
pub const ARCH_CY: f32 = 44.0;
pub const R_ARCH: f32 = 15.0;

/// Inner bevel thickness of the outer wooden rim so the ramp spans [11.7, 14.7] (width 3.0 cm).
pub const WALL_INSET: f32 = 0.30;
pub const INNER_HALF_W: f32 = HALF_W - WALL_INSET; // 14.70
pub const R_ARCH_INNER: f32 = R_ARCH - WALL_INSET; // 14.70

/// Shooter lane divider rail on the right side.
pub const DIVIDER_X: f32 = 11.4;
pub const DIVIDER_HALF_W: f32 = 0.30; // faces at 11.10 and 11.70
pub const DIVIDER_Y0: f32 = 4.0;
pub const DIVIDER_Y1: f32 = 42.5;

/// Shooter lane start position for resting marble.
#[allow(dead_code)]
pub const RAMP_X_MIN: f32 = DIVIDER_X + DIVIDER_HALF_W; // 11.7
#[allow(dead_code)]
pub const RAMP_X_MAX: f32 = INNER_HALF_W; // 14.7
pub const LAUNCH_X: f32 = 13.2;
pub const LAUNCH_Y: f32 = 7.5;

/// Bottom ball trough ("kuulavarasto").
pub const TROUGH_Y_MAX: f32 = 4.0;
pub const SPENT_Y_LINE: f32 = 4.2;

pub const MARBLE_R: f32 = 0.75;
pub const NAIL_R: f32 = 0.16;
pub const NAIL_H: f32 = 1.60;
pub const HOLE_R: f32 = 1.05;

pub const BOARD_COUNT: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rgb(pub u8, pub u8, pub u8);

#[derive(Clone, Copy, Debug)]
pub struct BoardPalette {
    pub deck: Rgb,
    pub deck_grain: Rgb,
    pub rim_outer: Rgb,
    pub rim_top: Rgb,
    pub divider: Rgb,
    pub trough_floor: Rgb,
    pub hole_well: Rgb,
    pub hole_rim_primary: Rgb,
    pub hole_rim_high: Rgb,
    pub nail_shaft: Rgb,
    pub nail_head: Rgb,
    pub ink: Rgb,
    pub ink_halo: Rgb,
    pub accent: Rgb,
}

#[derive(Clone, Copy, Debug)]
pub struct Hole {
    pub x: f32,
    pub y: f32,
    pub score: i32,
    pub high_tier: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct NailPen {
    pub x: f32,
    pub y: f32,
    pub label_y: f32,
    pub radius: f32,
    pub score: i32,
    pub is_j350_50_pen: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpecialZoneKind {
    J350Square,
    J350Triangle,
}

#[derive(Clone, Copy, Debug)]
pub struct SpecialZone {
    pub kind: SpecialZoneKind,
    pub x: f32,
    pub y: f32,
    pub half_ext: f32,
}

#[derive(Clone, Debug)]
pub struct BoardDef {
    pub index: usize,
    pub id: &'static str,
    pub name: &'static str,
    pub short_name: &'static str,
    pub subtitle: &'static str,
    pub palette: BoardPalette,
    pub holes: Vec<Hole>,
    pub pens: Vec<NailPen>,
    pub nails: Vec<(f32, f32)>,
    pub specials: Vec<SpecialZone>,
    pub ai_sweet_powers: &'static [f32],
}

impl BoardDef {
    #[cfg(test)]
    pub fn has_specials(&self) -> bool {
        !self.specials.is_empty()
    }
}

pub fn all_boards() -> [BoardDef; BOARD_COUNT] {
    [
        build_classic_j350(),
        build_vintage_150_lusto(),
        build_kultakarsina(),
        build_pikkufortuna(),
    ]
}

pub fn board_by_index(idx: usize) -> BoardDef {
    match idx % BOARD_COUNT {
        0 => build_classic_j350(),
        1 => build_vintage_150_lusto(),
        2 => build_kultakarsina(),
        _ => build_pikkufortuna(),
    }
}

fn push_nail_dedup(nails: &mut Vec<(f32, f32)>, x: f32, y: f32) {
    for &(nx, ny) in nails.iter() {
        let dx = nx - x;
        let dy = ny - y;
        if dx * dx + dy * dy < 0.16 * 0.16 {
            return;
        }
    }
    nails.push((x, y));
}

/// Builds an N-cup U-shaped nail pen centered at `(cx, cy)` with per-cup width `cup_w`.
/// Opening at top is `cup_w - 0.32` (~2.23 cm for 1.50 cm marbles); bottom arc nail spacing is ~0.85 cm
/// so marbles settle cleanly inside each cup without slipping through.
fn add_multi_cup_pen(
    nails: &mut Vec<(f32, f32)>,
    pens: &mut Vec<NailPen>,
    cx: f32,
    cy: f32,
    cup_w: f32,
    scores: &[i32],
    j350_50_cup: Option<usize>,
) {
    let n = scores.len();
    let total_w = cup_w * n as f32;
    let left_x = cx - total_w * 0.5;

    // Vertical divider pillars (n + 1 pillars)
    for p in 0..=n {
        let px = left_x + p as f32 * cup_w;
        let top_y = if p == 0 || p == n {
            cy + 0.52
        } else {
            cy + 0.62
        };
        push_nail_dedup(nails, px, top_y);
        push_nail_dedup(nails, px, cy - 0.26);
    }

    // Curved U-bottom for each cup
    for (k, &score) in scores.iter().enumerate() {
        let ux = left_x + (k as f32 + 0.5) * cup_w;
        let off = cup_w * 0.33;
        push_nail_dedup(nails, ux - off, cy - 0.94);
        push_nail_dedup(nails, ux, cy - 1.20);
        push_nail_dedup(nails, ux + off, cy - 0.94);

        pens.push(NailPen {
            x: ux,
            y: cy - 0.14,
            label_y: cy + 0.02,
            radius: 1.15,
            score,
            is_j350_50_pen: j350_50_cup == Some(k),
        });
    }
}

/// Adds wall-hugger bumper pins tightly mounted near the left outer wall and right divider rail
/// so marbles running straight down the rails kick lively back into the playfield without wedging.
fn add_flank_wall_nails(nails: &mut Vec<(f32, f32)>, ys: &[f32]) {
    for &y in ys {
        push_nail_dedup(nails, -14.28, y);
        if y < 41.0 {
            push_nail_dedup(nails, 10.68, y);
        }
    }
}

/// Board 1: Classic J350 (varnished birch + vermilion-red rim, Right Square 5/50, Left Triangle replay).
fn build_classic_j350() -> BoardDef {
    let mut holes = Vec::new();
    let mut pens = Vec::new();
    let mut nails = Vec::new();

    let mut add_hole = |x: f32, y: f32, score: i32| {
        holes.push(Hole {
            x,
            y,
            score,
            high_tier: score >= 100,
        });
    };

    // Top arch hole 10
    add_hole(-0.8, 51.6, 10);
    // Arch entry deflector pins
    push_nail_dedup(&mut nails, -4.6, 52.4);
    push_nail_dedup(&mut nails, 3.0, 52.4);
    push_nail_dedup(&mut nails, -7.8, 49.0);
    push_nail_dedup(&mut nails, 4.8, 49.0);

    // Upper 3-cup nail pen: 20 / 25 / 20
    add_multi_cup_pen(&mut nails, &mut pens, -1.6, 45.2, 2.55, &[20, 25, 20], None);

    // Upper flank holes 25 & 25, center hole 20
    add_hole(-8.8, 40.4, 25);
    add_hole(-1.8, 39.4, 20);
    add_hole(5.2, 40.4, 25);

    // Deflector nails above upper holes & middle pen
    for &(nx, ny) in &[
        (-11.2, 43.2),
        (-6.4, 42.6),
        (2.8, 42.6),
        (7.6, 43.2),
        (-5.6, 37.2),
        (2.0, 37.2),
    ] {
        push_nail_dedup(&mut nails, nx, ny);
    }

    // Middle 3-cup nail pen: 75 / 50 / 75 (center 50 is the J350 Square stay target pen)
    add_multi_cup_pen(
        &mut nails,
        &mut pens,
        -1.8,
        33.8,
        2.55,
        &[75, 50, 75],
        Some(1),
    );

    // Mid flank holes 50 & 50, center hole 125
    add_hole(-6.6, 28.4, 50);
    add_hole(-1.8, 27.6, 125);
    add_hole(3.0, 28.4, 50);

    // Special J350 zones on left and right mid-field:
    // Left Triangle at (-11.0, 26.5) & Right Square at (8.2, 26.5), each with a shallow 3-nail bottom cradle
    // so rolling marbles can either graze across (touch) or catch and settle inside (stay).
    let specials = vec![
        SpecialZone {
            kind: SpecialZoneKind::J350Triangle,
            x: -11.0,
            y: 26.5,
            half_ext: 1.28,
        },
        SpecialZone {
            kind: SpecialZoneKind::J350Square,
            x: 8.2,
            y: 26.5,
            half_ext: 1.22,
        },
    ];
    for &sx in &[-11.0_f32, 8.2_f32] {
        push_nail_dedup(&mut nails, sx - 0.80, 26.5 - 1.12);
        push_nail_dedup(&mut nails, sx, 26.5 - 1.25);
        push_nail_dedup(&mut nails, sx + 0.80, 26.5 - 1.12);
    }

    // Lower-mid 2-cup nail pen: 75 / 75
    add_multi_cup_pen(&mut nails, &mut pens, -1.8, 21.8, 2.55, &[75, 75], None);

    // Deflector nails guarding lower field
    for &(nx, ny) in &[
        (-8.6, 22.4),
        (5.0, 22.4),
        (-5.2, 18.8),
        (1.6, 18.8),
        (-1.8, 18.3),
        (-5.4, 12.6),
        (1.8, 12.6),
    ] {
        push_nail_dedup(&mut nails, nx, ny);
    }

    // Lower center hole 150, lower-left hole 90, bottom-left pen 125, lower-right holes 100 & 100
    add_hole(-7.8, 16.2, 90);
    add_hole(-1.8, 15.6, 150);
    add_hole(4.6, 16.2, 100);

    add_multi_cup_pen(&mut nails, &mut pens, -9.6, 9.6, 2.55, &[125], None);
    add_hole(-3.6, 9.2, 50);
    add_hole(2.8, 9.2, 100);

    add_flank_wall_nails(&mut nails, &[37.5, 31.2, 20.0, 13.0]);

    BoardDef {
        index: 0,
        id: "classic_j350",
        name: "Classic J350",
        short_name: "J350",
        subtitle: "Birch & Vermilion · Square + Triangle",
        palette: BoardPalette {
            deck: Rgb(232, 198, 146),
            deck_grain: Rgb(216, 178, 122),
            rim_outer: Rgb(186, 44, 34),
            rim_top: Rgb(212, 58, 44),
            divider: Rgb(196, 48, 36),
            trough_floor: Rgb(198, 162, 112),
            hole_well: Rgb(86, 52, 30),
            hole_rim_primary: Rgb(198, 48, 36),
            hole_rim_high: Rgb(34, 36, 40),
            nail_shaft: Rgb(184, 146, 74),
            nail_head: Rgb(236, 204, 126),
            ink: Rgb(32, 26, 22),
            ink_halo: Rgb(244, 220, 178),
            accent: Rgb(204, 50, 38),
        },
        holes,
        pens,
        nails,
        specials,
        ai_sweet_powers: &[0.48, 0.58, 0.67, 0.78, 0.88],
    }
}

/// Board 2: Vintage 150 (Lusto) — faithful copy of Suomen Metsämuseo Lusto board (`lusto.knp-7699`).
fn build_vintage_150_lusto() -> BoardDef {
    let mut holes = Vec::new();
    let mut pens = Vec::new();
    let mut nails = Vec::new();

    let mut add_hole = |x: f32, y: f32, score: i32| {
        holes.push(Hole {
            x,
            y,
            score,
            high_tier: score >= 100,
        });
    };

    // 1. Top center hole: 10
    add_hole(-1.2, 52.2, 10);
    push_nail_dedup(&mut nails, -5.0, 52.4);
    push_nail_dedup(&mut nails, 2.6, 52.4);
    push_nail_dedup(&mut nails, -8.2, 49.4);
    push_nail_dedup(&mut nails, 5.2, 49.4);

    // 2. Top 3-cup nail pen: 100 | 25 | 10
    add_multi_cup_pen(
        &mut nails,
        &mut pens,
        -1.6,
        46.8,
        2.55,
        &[100, 25, 10],
        None,
    );

    // 3. Upper row holes: 20 (left), 25 (center), 20 (right)
    add_hole(-8.6, 41.8, 20);
    add_hole(-1.8, 41.3, 25);
    add_hole(5.0, 41.8, 20);

    // 4. Upper-mid 3-cup nail pen: 75 | 50 | 25
    add_multi_cup_pen(&mut nails, &mut pens, -1.8, 36.2, 2.55, &[75, 50, 25], None);

    // 5. Mid row holes: 50 (left), 150 (center), 50 (right)
    add_hole(-8.8, 31.0, 50);
    add_hole(-1.8, 30.5, 150);
    add_hole(5.2, 31.0, 50);

    // 6. Lower-mid 3-cup nail pen: 5 | 125 | 25
    add_multi_cup_pen(&mut nails, &mut pens, -1.8, 25.2, 2.55, &[5, 125, 25], None);

    // 7. Lower row holes: 75 (left), 150 (center), 100 (right)
    add_hole(-8.8, 19.8, 75);
    add_hole(-1.8, 19.3, 150);
    add_hole(5.2, 19.8, 100);

    // 8. Bottom 3-cup nail pen: 125 | 75 | 125
    add_multi_cup_pen(
        &mut nails,
        &mut pens,
        -1.8,
        13.8,
        2.55,
        &[125, 75, 125],
        None,
    );

    // 9. Bottom corner holes: 90 (bottom-left), 100 (bottom-right)
    add_hole(-9.4, 8.2, 90);
    add_hole(5.8, 8.2, 100);

    // Museum deflector pins between rows & along flanks
    for &(nx, ny) in &[
        (-11.4, 44.6),
        (7.8, 44.6),
        (-5.4, 39.0),
        (1.8, 39.0),
        (-11.4, 34.0),
        (7.8, 34.0),
        (-5.4, 28.2),
        (1.8, 28.2),
        (-11.4, 22.8),
        (7.8, 22.8),
        (-5.4, 16.8),
        (1.8, 16.8),
        (-11.4, 11.4),
        (7.8, 11.4),
        (-1.8, 8.4),
    ] {
        push_nail_dedup(&mut nails, nx, ny);
    }

    add_flank_wall_nails(&mut nails, &[38.5, 27.8, 17.0]);

    BoardDef {
        index: 1,
        id: "vintage_150",
        name: "Vintage 150 (Lusto)",
        short_name: "Lusto 150",
        subtitle: "Museum Forest-Green & Espresso",
        palette: BoardPalette {
            deck: Rgb(36, 78, 56),
            deck_grain: Rgb(29, 66, 47),
            rim_outer: Rgb(56, 36, 26),
            rim_top: Rgb(76, 50, 36),
            divider: Rgb(68, 44, 32),
            trough_floor: Rgb(28, 58, 42),
            hole_well: Rgb(18, 32, 24),
            hole_rim_primary: Rgb(214, 198, 164),
            hole_rim_high: Rgb(216, 158, 66),
            nail_shaft: Rgb(134, 140, 146),
            nail_head: Rgb(192, 198, 204),
            ink: Rgb(242, 236, 218),
            ink_halo: Rgb(24, 54, 38),
            accent: Rgb(216, 164, 72),
        },
        holes,
        pens,
        nails,
        specials: Vec::new(),
        ai_sweet_powers: &[0.52, 0.61, 0.70, 0.79],
    }
}

/// Board 3: Kultakarsina (Salon) — warm honey-walnut veneer, brass trim, stacked diamond funnels, pens up to 200.
fn build_kultakarsina() -> BoardDef {
    let mut holes = Vec::new();
    let mut pens = Vec::new();
    let mut nails = Vec::new();

    let mut add_hole = |x: f32, y: f32, score: i32| {
        holes.push(Hole {
            x,
            y,
            score,
            high_tier: score >= 120,
        });
    };

    fn add_diamond_funnel(nails: &mut Vec<(f32, f32)>, cx: f32, top_y: f32) {
        for &(dx, dy) in &[
            (0.0, 0.0),
            (-2.2, -1.8),
            (2.2, -1.8),
            (-3.8, -3.5),
            (3.8, -3.5),
        ] {
            push_nail_dedup(nails, cx + dx, top_y + dy);
        }
    }

    // Top diamond apex & upper guarded corner holes (30, 30)
    add_diamond_funnel(&mut nails, -1.6, 52.8);
    add_hole(-9.0, 44.6, 30);
    add_hole(5.6, 44.6, 30);

    // Upper high-value salon pen: 50
    add_multi_cup_pen(&mut nails, &mut pens, -1.8, 45.2, 2.50, &[50], None);

    // Upper-center hole 120 & twin flank salon pens 100 & 100
    add_hole(-1.8, 39.2, 120);
    add_multi_cup_pen(&mut nails, &mut pens, -7.8, 36.2, 2.50, &[100], None);
    add_multi_cup_pen(&mut nails, &mut pens, 4.2, 36.2, 2.50, &[100], None);

    // Second stacked diamond funnel leading into central 150 pen
    add_diamond_funnel(&mut nails, -1.8, 35.4);
    add_multi_cup_pen(&mut nails, &mut pens, -1.8, 28.2, 2.50, &[150], None);

    // Mid-flank guarded corner holes (60, 60)
    add_hole(-10.4, 28.2, 60);
    add_hole(6.8, 28.2, 60);
    push_nail_dedup(&mut nails, -10.4, 30.8);
    push_nail_dedup(&mut nails, 6.8, 30.8);

    // Lower-center hole 120 & twin lower pens (150, 150)
    add_hole(-1.8, 22.4, 120);
    add_multi_cup_pen(&mut nails, &mut pens, -7.4, 19.2, 2.50, &[150], None);
    add_multi_cup_pen(&mut nails, &mut pens, 3.8, 19.2, 2.50, &[150], None);

    // Grand lower funnel into the 200 Kultakarsina pen!
    push_nail_dedup(&mut nails, -4.4, 16.4);
    push_nail_dedup(&mut nails, 0.8, 16.4);
    add_multi_cup_pen(&mut nails, &mut pens, -1.8, 13.0, 2.55, &[200], None);

    // Bottom guarded corner holes (175, 175)
    add_hole(-9.6, 8.6, 175);
    add_hole(6.0, 8.6, 175);
    push_nail_dedup(&mut nails, -8.2, 11.2);
    push_nail_dedup(&mut nails, -11.0, 11.2);
    push_nail_dedup(&mut nails, 4.6, 11.2);
    push_nail_dedup(&mut nails, 7.4, 11.2);

    add_flank_wall_nails(&mut nails, &[40.5, 32.5, 23.0, 14.5]);

    BoardDef {
        index: 2,
        id: "kultakarsina",
        name: "Kultakarsina (Salon)",
        short_name: "Kultakarsina",
        subtitle: "Honey-Walnut & Brass · 200 Pen",
        palette: BoardPalette {
            deck: Rgb(118, 72, 42),
            deck_grain: Rgb(98, 58, 32),
            rim_outer: Rgb(72, 42, 24),
            rim_top: Rgb(186, 148, 72),
            divider: Rgb(172, 134, 62),
            trough_floor: Rgb(84, 50, 28),
            hole_well: Rgb(42, 24, 14),
            hole_rim_primary: Rgb(204, 164, 82),
            hole_rim_high: Rgb(242, 206, 114),
            nail_shaft: Rgb(198, 158, 78),
            nail_head: Rgb(248, 218, 132),
            ink: Rgb(248, 234, 198),
            ink_halo: Rgb(64, 36, 20),
            accent: Rgb(224, 178, 84),
        },
        holes,
        pens,
        nails,
        specials: Vec::new(),
        ai_sweet_powers: &[0.55, 0.63, 0.71, 0.82],
    }
}

/// Board 4: Pikkufortuna (Sprint) — retro birch & mustard-gold, Galton pin cascade & side rebound gates.
fn build_pikkufortuna() -> BoardDef {
    let mut holes = Vec::new();
    let mut pens = Vec::new();
    let mut nails = Vec::new();

    let mut add_hole = |x: f32, y: f32, score: i32| {
        holes.push(Hole {
            x,
            y,
            score,
            high_tier: score >= 100,
        });
    };

    // Dense staggered Galton-style pin cascade in the upper field (3.2 cm horizontal spacing -> fast lively chatter, zero jams)
    let row_y = [51.6_f32, 48.4, 45.2, 42.0, 38.8];
    for (r, &y) in row_y.iter().enumerate() {
        let shift = if r % 2 == 0 { 0.0 } else { 1.6 };
        let count = if r == 0 { 3 } else { 6 };
        let start_x = -1.8 - (count as f32 - 1.0) * 1.6 + (shift - 0.8);
        for c in 0..count {
            let x = start_x + c as f32 * 3.2;
            if x > -12.6 && x < 9.0 {
                // Leave clean space around upper sprint holes
                push_nail_dedup(&mut nails, x, y);
            }
        }
    }

    // Upper sprint holes (15, 30, 15) tucked below the cascade
    add_hole(-8.6, 35.4, 15);
    add_hole(-1.8, 35.2, 30);
    add_hole(5.0, 35.4, 15);

    // Two angled side rebound nail gates kicking edge marbles toward the central funnel
    for &(gx, gy) in &[
        (-14.25, 31.6),
        (-13.35, 30.9),
        (-12.45, 30.2),
        (10.65, 31.6),
        (9.75, 30.9),
        (8.85, 30.2),
    ] {
        push_nail_dedup(&mut nails, gx, gy);
    }

    // Mid rapid scoring holes: 60, 80, 60
    add_hole(-6.8, 29.4, 60);
    add_hole(-1.8, 29.4, 80);
    add_hole(3.2, 29.4, 60);

    // Wide central funnel guiding into 3-cup sprint pen (60 | 150 | 60)
    for &(fx, fy) in &[(-6.2, 26.2), (-4.8, 25.4), (2.6, 26.2), (1.2, 25.4)] {
        push_nail_dedup(&mut nails, fx, fy);
    }
    add_multi_cup_pen(
        &mut nails,
        &mut pens,
        -1.8,
        22.8,
        2.55,
        &[60, 150, 60],
        None,
    );

    // Lower rapid holes: 100, 150, 100
    add_hole(-8.2, 16.4, 100);
    add_hole(-1.8, 16.0, 150);
    add_hole(4.6, 16.4, 100);

    for &(nx, ny) in &[(-5.0, 18.8), (1.4, 18.8), (-5.2, 12.6), (1.6, 12.6)] {
        push_nail_dedup(&mut nails, nx, ny);
    }

    // Bottom sprint row: 80 hole, 100 pen, 80 hole
    add_hole(-8.8, 9.2, 80);
    add_multi_cup_pen(&mut nails, &mut pens, -1.8, 9.8, 2.55, &[100], None);
    add_hole(5.2, 9.2, 80);

    add_flank_wall_nails(&mut nails, &[39.0, 22.5, 13.5]);

    BoardDef {
        index: 3,
        id: "pikkufortuna",
        name: "Pikkufortuna (Sprint)",
        short_name: "Pikkufortuna",
        subtitle: "Retro Birch & Mustard · Pin Cascade",
        palette: BoardPalette {
            deck: Rgb(238, 212, 162),
            deck_grain: Rgb(224, 194, 140),
            rim_outer: Rgb(184, 132, 28),
            rim_top: Rgb(216, 162, 42),
            divider: Rgb(196, 142, 32),
            trough_floor: Rgb(206, 176, 124),
            hole_well: Rgb(88, 62, 24),
            hole_rim_primary: Rgb(204, 146, 32),
            hole_rim_high: Rgb(184, 56, 36),
            nail_shaft: Rgb(156, 132, 76),
            nail_head: Rgb(226, 196, 118),
            ink: Rgb(38, 30, 20),
            ink_halo: Rgb(248, 232, 192),
            accent: Rgb(210, 150, 34),
        },
        holes,
        pens,
        nails,
        specials: Vec::new(),
        ai_sweet_powers: &[0.46, 0.58, 0.68, 0.80],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_four_boards_have_valid_non_overlapping_geometry() {
        let boards = all_boards();
        assert_eq!(boards.len(), 4);
        assert!((BOARD_W - HALF_W * 2.0).abs() < 1e-5);
        assert!((RAMP_X_MAX - RAMP_X_MIN - 3.0).abs() < 1e-4);
        assert!(boards[0].has_specials());
        assert!(!boards[1].has_specials());

        for b in &boards {
            assert!(!b.subtitle.is_empty());
            assert!(!b.holes.is_empty(), "board {} missing holes", b.id);
            assert!(!b.pens.is_empty(), "board {} missing pens", b.id);
            assert!(!b.nails.is_empty(), "board {} missing nails", b.id);

            // Check hole bounds and hole-to-hole clearance
            for (i, h) in b.holes.iter().enumerate() {
                assert!(h.score > 0);
                assert!(
                    h.y >= 6.0 && h.y <= 55.0,
                    "hole out of y bounds on {}: ({}, {})",
                    b.id,
                    h.x,
                    h.y
                );
                if h.y < ARCH_CY {
                    assert!(
                        h.x - HOLE_R >= -INNER_HALF_W + 0.5
                            && h.x + HOLE_R <= DIVIDER_X - DIVIDER_HALF_W - 0.5,
                        "hole out of playfield x bounds on {}: ({}, {})",
                        b.id,
                        h.x,
                        h.y
                    );
                } else {
                    let d = (h.x - ARCH_CX).hypot(h.y - ARCH_CY);
                    assert!(d + HOLE_R < R_ARCH_INNER - 0.5);
                }

                for h2 in b.holes.iter().skip(i + 1) {
                    let d = (h.x - h2.x).hypot(h.y - h2.y);
                    assert!(
                        d >= HOLE_R * 2.4,
                        "holes overlap on {}: ({}, {}) vs ({}, {}) dist={}",
                        b.id,
                        h.x,
                        h.y,
                        h2.x,
                        h2.y,
                        d
                    );
                }
            }

            // Check nail bounds, nail-to-nail clearance, and nail-to-hole clearance
            for (i, &(nx, ny)) in b.nails.iter().enumerate() {
                assert!(
                    (5.0..=57.5).contains(&ny),
                    "nail y out of bounds on {}",
                    b.id
                );
                if ny < ARCH_CY {
                    let x_range = -INNER_HALF_W + NAIL_R..=DIVIDER_X - DIVIDER_HALF_W - NAIL_R;
                    assert!(
                        x_range.contains(&nx),
                        "nail x out of playfield on {}: ({}, {})",
                        b.id,
                        nx,
                        ny
                    );
                } else {
                    let d = (nx - ARCH_CX).hypot(ny - ARCH_CY);
                    assert!(d < R_ARCH_INNER - NAIL_R);
                }

                for &(nx2, ny2) in b.nails.iter().skip(i + 1) {
                    let d = (nx - nx2).hypot(ny - ny2);
                    assert!(
                        d >= NAIL_R * 2.0 + 0.2,
                        "nails too close on {}: ({}, {}) vs ({}, {}) dist={}",
                        b.id,
                        nx,
                        ny,
                        nx2,
                        ny2,
                        d
                    );
                }

                for h in &b.holes {
                    let d = (nx - h.x).hypot(ny - h.y);
                    assert!(
                        d >= HOLE_R + NAIL_R + 0.25,
                        "nail overlaps hole on {}: nail=({}, {}) hole=({}, {}) dist={}",
                        b.id,
                        nx,
                        ny,
                        h.x,
                        h.y,
                        d
                    );
                }
            }

            // Check pen zones don't overlap holes
            for p in &b.pens {
                assert!(p.score > 0);
                for h in &b.holes {
                    let d = (p.x - h.x).hypot(p.y - h.y);
                    assert!(
                        d >= p.radius + HOLE_R + 0.2,
                        "pen overlaps hole on {}: pen=({}, {}) hole=({}, {})",
                        b.id,
                        p.x,
                        p.y,
                        h.x,
                        h.y
                    );
                }
            }
        }

        // Verify J350 specials and Lusto exact scores
        assert_eq!(boards[0].specials.len(), 2);
        assert!(boards[0]
            .pens
            .iter()
            .any(|p| p.is_j350_50_pen && p.score == 50));

        let lusto_hole_scores: Vec<i32> = boards[1].holes.iter().map(|h| h.score).collect();
        for expected in [10, 20, 25, 50, 75, 90, 100, 150] {
            assert!(
                lusto_hole_scores.contains(&expected),
                "Lusto missing hole score {}",
                expected
            );
        }
        assert_eq!(boards[1].pens.len(), 12); // 4 three-cup nail pens
        assert!(boards[2].pens.iter().any(|p| p.score == 200));
    }
}
