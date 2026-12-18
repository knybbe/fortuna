//! Tilted 3D perspective renderer (`Camera3D`) for the wooden Fortuna board,
//! curved semicircular arch, recessed holes, 3D brass/iron nails, J350 painted zones,
//! animated 3D wooden shooting stick, glossy glass marbles, and crisp projected 2D numerals.

use macroquad::models::{draw_mesh, Mesh, Vertex};
use macroquad::prelude::*;

use crate::boards::{
    BoardDef, Rgb, SpecialZoneKind, ARCH_CX, ARCH_CY, BOARD_L, DIVIDER_HALF_W, DIVIDER_X,
    DIVIDER_Y0, DIVIDER_Y1, HALF_W, HOLE_R, INNER_HALF_W, LAUNCH_X, LAUNCH_Y, MARBLE_R, NAIL_H,
    NAIL_R, R_ARCH_INNER, TROUGH_Y_MAX,
};
use crate::physics::{MarbleState, TurnSim};
use crate::ui::draw_crisp_text_centered;

const Y_MID: f32 = BOARD_L * 0.5; // 29.5

#[inline]
pub fn board_to_world(bx: f32, by: f32, bz: f32) -> Vec3 {
    vec3(bx, by - Y_MID, bz)
}

#[derive(Clone, Copy, Debug)]
pub struct BoardCamera {
    pub position: Vec3,
    pub target: Vec3,
    pub up: Vec3,
    pub fovy: f32,
    pub aspect: f32,
    pub z_near: f32,
    pub z_far: f32,
    pub screen_w: f32,
    pub screen_h: f32,
    pub view_proj: Mat4,
}

impl BoardCamera {
    /// Fits the tilted 3D Fortuna board cleanly inside `avail_rect` (logical CSS pixels)
    /// across portrait phones, landscape phones, tablets, and desktop screens.
    pub fn fit_to_rect(avail_rect: Rect, screen_w: f32, screen_h: f32) -> Self {
        let sw = screen_w.max(1.0);
        let sh = screen_h.max(1.0);
        let aspect = sw / sh;

        // Player's tilted vantage point, scaled a little with the selected board tilt
        // so Gentle looks flatter and Steep looks steeper while staying phone-readable.
        let tilt = crate::physics::current_tilt();
        let pitch = match tilt { 0 => 0.34_f32, 2 => 0.44_f32, _ => 0.385_f32 };
        let offset_dir = vec3(0.0, -pitch, (1.0 - pitch * pitch).sqrt()).normalize();
        let up = vec3(0.0, (1.0 - pitch * pitch).sqrt(), pitch).normalize();
        let fovy = 35.0_f32.to_radians();
        let z_near = 4.0;
        let z_far = 260.0;

        let base_target = vec3(0.0, -1.0, 0.2);

        // Key 3D bounding box corners of the wooden box + protruding bottom shooting stick handle
        let bounds = [
            vec3(-16.0, -33.2, -1.5),
            vec3(16.0, -33.2, -1.5),
            vec3(-16.0, -30.5, 2.3),
            vec3(16.0, -30.5, 2.3),
            vec3(-16.0, 14.5, 2.3),
            vec3(16.0, 14.5, 2.3),
            vec3(-11.2, 25.5, 2.3),
            vec3(11.2, 25.5, 2.3),
            vec3(0.0, 30.5, 2.3),
            vec3(0.0, 30.5, -1.5),
        ];

        let target_w = (avail_rect.w * 0.94).max(40.0);
        let target_h = (avail_rect.h * 0.94).max(40.0);

        let proj = Mat4::perspective_rh_gl(fovy, aspect, z_near, z_far);

        let measure_box = |pos: Vec3, tgt: Vec3| -> (f32, f32, f32, f32) {
            let vp = proj * Mat4::look_at_rh(pos, tgt, up);
            let mut min_x = f32::MAX;
            let mut max_x = f32::MIN;
            let mut min_y = f32::MAX;
            let mut max_y = f32::MIN;
            for &p in &bounds {
                let c = vp * vec4(p.x, p.y, p.z, 1.0);
                if c.w > 0.001 {
                    let nx = c.x / c.w;
                    let ny = c.y / c.w;
                    let sx = (nx * 0.5 + 0.5) * sw;
                    let sy = (0.5 - ny * 0.5) * sh;
                    min_x = min_x.min(sx);
                    max_x = max_x.max(sx);
                    min_y = min_y.min(sy);
                    max_y = max_y.max(sy);
                }
            }
            (min_x, max_x, min_y, max_y)
        };

        // Binary search camera distance so projected board fills ~94% of avail_rect
        let mut lo = 38.0_f32;
        let mut hi = 230.0_f32;
        for _ in 0..14 {
            let mid = (lo + hi) * 0.5;
            let pos = base_target + offset_dir * mid;
            let (min_x, max_x, min_y, max_y) = measure_box(pos, base_target);
            if (max_x - min_x) <= target_w && (max_y - min_y) <= target_h {
                hi = mid;
            } else {
                lo = mid;
            }
        }
        let dist = hi;
        let mut target = base_target;
        let mut position = target + offset_dir * dist;

        // Translate camera + target in camera right/up plane so projected center aligns with avail_rect center
        let want_cx = avail_rect.x + avail_rect.w * 0.5;
        let want_cy = avail_rect.y + avail_rect.h * 0.5;
        let world_per_px_y = 2.0 * dist * (fovy * 0.5).tan() / sh;
        let world_per_px_x = world_per_px_y;

        for _ in 0..3 {
            let (min_x, max_x, min_y, max_y) = measure_box(position, target);
            let cur_cx = (min_x + max_x) * 0.5;
            let cur_cy = (min_y + max_y) * 0.5;
            let err_px_x = want_cx - cur_cx;
            let err_px_y = want_cy - cur_cy;
            let shift = Vec3::X * (-err_px_x * world_per_px_x) + up * (err_px_y * world_per_px_y);
            position += shift;
            target += shift;
        }

        let view_proj = proj * Mat4::look_at_rh(position, target, up);
        Self {
            position,
            target,
            up,
            fovy,
            aspect,
            z_near,
            z_far,
            screen_w: sw,
            screen_h: sh,
            view_proj,
        }
    }

    pub fn to_camera3d(self) -> Camera3D {
        Camera3D {
            position: self.position,
            target: self.target,
            up: self.up,
            fovy: self.fovy,
            aspect: Some(self.aspect),
            projection: Projection::Perspective,
            render_target: None,
            viewport: None,
            z_near: self.z_near,
            z_far: self.z_far,
        }
    }

    #[inline]
    pub fn project(&self, world: Vec3) -> Option<Vec2> {
        let clip = self.view_proj * vec4(world.x, world.y, world.z, 1.0);
        if clip.w <= 0.001 {
            return None;
        }
        let nx = clip.x / clip.w;
        let ny = clip.y / clip.w;
        Some(vec2(
            (nx * 0.5 + 0.5) * self.screen_w,
            (0.5 - ny * 0.5) * self.screen_h,
        ))
    }

    #[inline]
    pub fn project_board(&self, bx: f32, by: f32, bz: f32) -> Option<Vec2> {
        self.project(board_to_world(bx, by, bz))
    }
}

struct MeshBuilder {
    chunks: Vec<Mesh>,
    vertices: Vec<Vertex>,
    indices: Vec<u16>,
}

impl MeshBuilder {
    fn with_capacity(v_cap: usize, i_cap: usize) -> Self {
        Self {
            chunks: Vec::new(),
            vertices: Vec::with_capacity(v_cap.min(2400)),
            indices: Vec::with_capacity(i_cap.min(4200)),
        }
    }

    #[inline]
    fn clear(&mut self) {
        self.chunks.clear();
        self.vertices.clear();
        self.indices.clear();
    }

    /// Ensures the active chunk has room for `add_v` vertices and `add_i` indices
    /// within macroquad 0.4.16's 5000-index per-draw-call batch limit.
    #[inline]
    fn ensure_room(&mut self, add_v: usize, add_i: usize) {
        if (!self.vertices.is_empty() && self.vertices.len() + add_v > 2400)
            || (!self.indices.is_empty() && self.indices.len() + add_i > 4200)
        {
            self.flush_chunk();
        }
    }

    fn flush_chunk(&mut self) {
        if !self.indices.is_empty() {
            let v = std::mem::replace(&mut self.vertices, Vec::with_capacity(2400));
            let i = std::mem::replace(&mut self.indices, Vec::with_capacity(4200));
            self.chunks.push(Mesh {
                vertices: v,
                indices: i,
                texture: None,
            });
        }
    }

    #[inline]
    fn push_v(&mut self, p: Vec3, c: Color) -> u16 {
        let idx = self.vertices.len() as u16;
        self.vertices.push(Vertex::new2(p, Vec2::ZERO, c));
        idx
    }

    #[inline]
    fn push_tri(&mut self, a: Vec3, b: Vec3, c: Vec3, col: Color) {
        self.ensure_room(3, 3);
        let i0 = self.push_v(a, col);
        let i1 = self.push_v(b, col);
        let i2 = self.push_v(c, col);
        self.indices.extend_from_slice(&[i0, i1, i2]);
    }

    #[inline]
    fn push_quad(&mut self, a: Vec3, b: Vec3, c: Vec3, d: Vec3, col: Color) {
        self.ensure_room(4, 6);
        let i0 = self.push_v(a, col);
        let i1 = self.push_v(b, col);
        let i2 = self.push_v(c, col);
        let i3 = self.push_v(d, col);
        self.indices.extend_from_slice(&[i0, i1, i2, i0, i2, i3]);
    }

    fn push_disc(
        &mut self,
        center: Vec3,
        rx: f32,
        ry: f32,
        segs: usize,
        col_center: Color,
        col_edge: Color,
    ) {
        self.ensure_room(segs + 2, segs * 3);
        let c_idx = self.push_v(center, col_center);
        let start = self.vertices.len() as u16;
        for s in 0..=segs {
            let a = (s as f32 / segs as f32) * std::f32::consts::TAU;
            let p = vec3(center.x + rx * a.cos(), center.y + ry * a.sin(), center.z);
            self.push_v(p, col_edge);
        }
        for s in 0..(segs as u16) {
            self.indices
                .extend_from_slice(&[c_idx, start + s, start + s + 1]);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn push_ring(
        &mut self,
        cx: f32,
        cy: f32,
        r_in: f32,
        z_in: f32,
        r_out: f32,
        z_out: f32,
        segs: usize,
        mut shade_fn: impl FnMut(f32) -> (Color, Color),
    ) {
        self.ensure_room((segs + 1) * 2, segs * 6);
        let base = self.vertices.len() as u16;
        for s in 0..=segs {
            let a = (s as f32 / segs as f32) * std::f32::consts::TAU;
            let (ca, sa) = (a.cos(), a.sin());
            let (c_in, c_out) = shade_fn(a);
            self.push_v(vec3(cx + r_in * ca, cy + r_in * sa, z_in), c_in);
            self.push_v(vec3(cx + r_out * ca, cy + r_out * sa, z_out), c_out);
        }
        for s in 0..(segs as u16) {
            let i = base + s * 2;
            self.indices
                .extend_from_slice(&[i, i + 1, i + 3, i, i + 3, i + 2]);
        }
    }

    fn into_meshes(mut self) -> Vec<Mesh> {
        self.flush_chunk();
        self.chunks
    }

    fn draw_all(&mut self) {
        for m in &self.chunks {
            draw_mesh(m);
        }
        if !self.indices.is_empty() {
            let tail = Mesh {
                vertices: std::mem::take(&mut self.vertices),
                indices: std::mem::take(&mut self.indices),
                texture: None,
            };
            draw_mesh(&tail);
            self.vertices = tail.vertices;
            self.indices = tail.indices;
        }
    }
}

pub struct BoardRenderer {
    cached_board_idx: Option<usize>,
    cached_dark: bool,
    static_meshes: Vec<Mesh>,
    dynamic_builder: MeshBuilder,
    sphere_template: Vec<(Vec3, Vec3)>, // (unit_pos, unit_normal)
    sphere_indices: Vec<u16>,
}

impl BoardRenderer {
    pub fn new() -> Self {
        let (sphere_template, sphere_indices) = build_unit_sphere(10, 14);
        Self {
            cached_board_idx: None,
            cached_dark: false,
            static_meshes: Vec::new(),
            dynamic_builder: MeshBuilder::with_capacity(2400, 4200),
            sphere_template,
            sphere_indices,
        }
    }

    pub fn draw_tabletop_backdrop(&self, is_dark: bool, sw: f32, sh: f32) {
        let bg = if is_dark {
            Color::from_rgba(16, 22, 33, 255)
        } else {
            Color::from_rgba(239, 231, 216, 255)
        };
        clear_background(bg);

        // Subtle retro wooden tabletop planks & warm overhead lamp glow
        let plank_count = 9;
        let plank_w = sw / plank_count as f32;
        for i in 0..plank_count {
            let x = i as f32 * plank_w;
            let tint = if i % 2 == 0 {
                if is_dark {
                    Color::from_rgba(22, 29, 43, 120)
                } else {
                    Color::from_rgba(231, 220, 200, 130)
                }
            } else if is_dark {
                Color::from_rgba(14, 19, 30, 90)
            } else {
                Color::from_rgba(245, 237, 224, 120)
            };
            draw_rectangle(x, 0.0, plank_w - 1.0, sh, tint);
            let seam = if is_dark {
                Color::from_rgba(8, 12, 20, 120)
            } else {
                Color::from_rgba(210, 196, 174, 130)
            };
            draw_line(x, 0.0, x, sh, 1.0, seam);
        }

        // Soft radial warm vignette glow
        let glow = if is_dark {
            Color::from_rgba(52, 68, 98, 42)
        } else {
            Color::from_rgba(255, 250, 238, 95)
        };
        draw_circle(sw * 0.52, sh * 0.44, sw.max(sh) * 0.46, glow);
    }

    pub fn ensure_board_mesh(&mut self, board: &BoardDef, is_dark: bool) {
        if self.cached_board_idx == Some(board.index) && self.cached_dark == is_dark {
            return;
        }
        self.static_meshes = build_static_board_mesh(board, is_dark);
        self.cached_board_idx = Some(board.index);
        self.cached_dark = is_dark;
    }

    pub fn draw_3d_scene(
        &mut self,
        cam: &BoardCamera,
        sim: &TurnSim,
        is_dark: bool,
        active_seat: usize,
        pull_power: f32,
    ) {
        self.ensure_board_mesh(&sim.board, is_dark);

        let cam3d = cam.to_camera3d();
        set_camera(&cam3d);

        // 1. Static 3D wooden board, curved arch, divider rail, recessed holes, J350 paint & 3D nails
        for mesh in &self.static_meshes {
            draw_mesh(mesh);
        }

        // 2. Dynamic 3D wooden shooting stick & glossy coloured glass marbles
        self.dynamic_builder.clear();
        build_shooting_stick_mesh(&mut self.dynamic_builder, pull_power, sim.stick_recoil);
        for m in &sim.marbles {
            let z = match m.state {
                MarbleState::LockedInHole { .. } => crate::physics::HOLE_MARBLE_Z,
                MarbleState::InTrough { .. } => 0.58,
                _ => MARBLE_R,
            };
            build_marble_mesh(
                &mut self.dynamic_builder,
                &self.sphere_template,
                &self.sphere_indices,
                board_to_world(m.x, m.y, z),
                MARBLE_R,
                active_seat,
                m.spin_phase,
                !matches!(m.state, MarbleState::LockedInHole { .. }),
            );
        }
        self.dynamic_builder.draw_all();

        set_default_camera();
    }

    /// Projects crisp 2D numerals onto the tilted 3D board using the embedded OFL UI font
    /// so every hole, nail pen, and J350 special zone is sharp and readable on phone and desktop.
    pub fn draw_projected_board_labels(
        &self,
        cam: &BoardCamera,
        board: &BoardDef,
        font: Option<&Font>,
    ) {
        let pal = board.palette;
        let ink = rgb_color(pal.ink, 255);
        let halo = rgb_color(pal.ink_halo, 215);

        // Scale label font size cleanly with projected board scale on screen
        let p_bot = cam
            .project_board(0.0, 10.0, 0.04)
            .unwrap_or(vec2(0.0, 400.0));
        let p_top = cam
            .project_board(0.0, 50.0, 0.04)
            .unwrap_or(vec2(0.0, 100.0));
        let px_per_cm = ((p_bot.y - p_top.y).abs() / 40.0).clamp(4.5, 22.0);
        let base_px = (px_per_cm * 1.32).clamp(12.5, 21.0);

        // 1. Hole score numerals printed cleanly right below each hole rim
        for h in &board.holes {
            if let Some(sp) = cam.project_board(h.x, h.y - HOLE_R - 0.84, 0.04) {
                let label = h.score.to_string();
                let fs = if h.high_tier { base_px * 1.06 } else { base_px };
                draw_board_numeral(font, &label, sp.x, sp.y, fs, ink, halo);
            }
        }

        // 2. Nail pen score numerals printed inside/above each open cup
        for pen in &board.pens {
            if let Some(sp) = cam.project_board(pen.x, pen.label_y + 0.24, 0.04) {
                let label = pen.score.to_string();
                draw_board_numeral(font, &label, sp.x, sp.y, base_px * 0.96, ink, halo);
            }
        }

        // 3. Classic J350 Special Zone markings (Right Square "5/50", Left Triangle replay loop arrow)
        for sz in &board.specials {
            match sz.kind {
                SpecialZoneKind::J350Square => {
                    if let Some(sp) = cam.project_board(sz.x, sz.y + 0.16, 0.04) {
                        draw_board_numeral(
                            font,
                            "5/50",
                            sp.x,
                            sp.y,
                            (base_px * 0.86).max(9.5),
                            rgb_color(pal.accent, 255),
                            halo,
                        );
                    }
                }
                SpecialZoneKind::J350Triangle => {
                    if let Some(sp) = cam.project_board(sz.x, sz.y - 0.08, 0.04) {
                        let r = (px_per_cm * 0.42).clamp(4.0, 9.0);
                        let col = rgb_color(pal.accent, 255);
                        draw_replay_loop_icon(sp.x, sp.y, r, col);
                    }
                }
            }
        }
    }
}

fn draw_board_numeral(
    font: Option<&Font>,
    text: &str,
    x: f32,
    y: f32,
    size_px: f32,
    ink: Color,
    halo: Color,
) {
    // 4-direction crisp contrast halo so numerals stay ultra-legible over wood grain & nails
    for &(ox, oy) in &[(-1.2_f32, 0.0_f32), (1.2, 0.0), (0.0, -1.2), (0.0, 1.2), (-0.9, -0.9), (0.9, 0.9), (-0.9, 0.9), (0.9, -0.9)] {
        draw_crisp_text_centered(font, text, x + ox, y + oy, size_px, halo);
    }
    // Faux-bold: two passes offset by half a pixel for thicker strokes
    draw_crisp_text_centered(font, text, x - 0.35, y, size_px, ink);
    draw_crisp_text_centered(font, text, x + 0.35, y, size_px, ink);
}

pub fn draw_replay_loop_icon(cx: f32, cy: f32, r: f32, col: Color) {
    let segs = 12;
    let a0 = 0.35_f32;
    let a1 = std::f32::consts::TAU - 0.55;
    for s in 0..segs {
        let t0 = a0 + (a1 - a0) * (s as f32 / segs as f32);
        let t1 = a0 + (a1 - a0) * ((s + 1) as f32 / segs as f32);
        draw_line(
            cx + r * t0.cos(),
            cy + r * t0.sin(),
            cx + r * t1.cos(),
            cy + r * t1.sin(),
            1.8,
            col,
        );
    }
    // Arrowhead at end of circular arc
    let tip = vec2(cx + r * a1.cos(), cy + r * a1.sin());
    let dir = vec2(-a1.sin(), a1.cos());
    let perp = vec2(-dir.y, dir.x);
    let head = (r * 0.62).max(3.0);
    draw_triangle(
        tip + dir * (head * 0.45),
        tip - dir * (head * 0.65) + perp * (head * 0.55),
        tip - dir * (head * 0.65) - perp * (head * 0.55),
        col,
    );
}

#[inline]
pub fn rgb_color(c: Rgb, a: u8) -> Color {
    Color::from_rgba(c.0, c.1, c.2, a)
}

fn shade_rgb(c: Rgb, factor: f32, spec: f32) -> Color {
    let r = ((c.0 as f32) * factor + spec * 255.0).clamp(0.0, 255.0) as u8;
    let g = ((c.1 as f32) * factor + spec * 248.0).clamp(0.0, 255.0) as u8;
    let b = ((c.2 as f32) * factor + spec * 230.0).clamp(0.0, 255.0) as u8;
    Color::from_rgba(r, g, b, 255)
}

pub fn player_marble_colors(seat: usize) -> (Rgb, Rgb, Rgb) {
    match seat % 4 {
        // Cobalt Sapphire Blue
        0 => (Rgb(28, 112, 232), Rgb(10, 38, 108), Rgb(134, 206, 255)),
        // Warm Amber Gold
        1 => (Rgb(226, 138, 18), Rgb(112, 54, 6), Rgb(255, 224, 122)),
        // Forest Emerald Green
        2 => (Rgb(24, 162, 96), Rgb(8, 68, 38), Rgb(132, 244, 182)),
        // Ruby Crimson Red
        _ => (Rgb(218, 42, 58), Rgb(98, 12, 22), Rgb(255, 146, 162)),
    }
}

fn build_static_board_mesh(board: &BoardDef, is_dark: bool) -> Vec<Mesh> {
    let mut mb = MeshBuilder::with_capacity(6200, 18000);
    let pal = board.palette;
    let light_dir = vec3(-0.42, 0.48, 0.77).normalize();

    let ambient = if is_dark { 0.88 } else { 1.0 };
    let lit = |rgb: Rgb, normal: Vec3, spec_strength: f32| -> Color {
        let ndotl = normal.normalize_or_zero().dot(light_dir).max(0.0);
        let diff = (0.52 + 0.54 * ndotl) * ambient;
        let half_v = (light_dir + vec3(0.0, -0.35, 0.93)).normalize();
        let spec = normal.normalize_or_zero().dot(half_v).max(0.0).powi(18) * spec_strength;
        shade_rgb(rgb, diff, spec)
    };

    // 0. Soft layered drop shadow underneath the 4 cm wooden box onto the tabletop (Z = -1.55)
    let shadow_alpha = if is_dark { 95 } else { 52 };
    for &(expand, alpha) in &[(0.8_f32, shadow_alpha), (1.7, shadow_alpha / 2)] {
        let sc = Color::from_rgba(8, 10, 16, alpha);
        let hw = HALF_W + 0.65 + expand;
        let y0 = -0.85 - expand * 0.85;
        let z = -1.56 - expand * 0.02;
        mb.push_quad(
            board_to_world(-hw + 0.4, y0, z),
            board_to_world(hw + 0.5, y0, z),
            board_to_world(hw + 0.5, ARCH_CY, z),
            board_to_world(-hw + 0.4, ARCH_CY, z),
            sc,
        );
        let arch_c = board_to_world(0.45, ARCH_CY, z);
        let segs = 24;
        for s in 0..segs {
            let a0 = (s as f32 / segs as f32) * std::f32::consts::PI;
            let a1 = ((s + 1) as f32 / segs as f32) * std::f32::consts::PI;
            mb.push_tri(
                arch_c,
                vec3(arch_c.x + hw * a0.cos(), arch_c.y + hw * a0.sin(), z),
                vec3(arch_c.x + hw * a1.cos(), arch_c.y + hw * a1.sin(), z),
                sc,
            );
        }
    }

    // 1. Wooden Playfield Deck (Z = 0.0) with subtle vertical veneer grain strips clipped cleanly to the top arch
    let strips = 18usize;
    let x_min = -INNER_HALF_W;
    let x_max = INNER_HALF_W;
    let strip_w = (x_max - x_min) / strips as f32;
    for s in 0..strips {
        let sx0 = x_min + s as f32 * strip_w;
        let sx1 = sx0 + strip_w;
        let base_rgb = if s % 2 == 0 { pal.deck } else { pal.deck_grain };
        let col = lit(base_rgb, Vec3::Z, 0.04);

        // Rectangular playfield section (y from TROUGH_Y_MAX to ARCH_CY)
        mb.push_quad(
            board_to_world(sx0, TROUGH_Y_MAX, 0.0),
            board_to_world(sx1, TROUGH_Y_MAX, 0.0),
            board_to_world(sx1, ARCH_CY, 0.0),
            board_to_world(sx0, ARCH_CY, 0.0),
            col,
        );

        // Semicircular upper arch section (y >= ARCH_CY)
        let sub = 3usize;
        for k in 0..sub {
            let ux0 = sx0 + (k as f32 / sub as f32) * strip_w;
            let ux1 = sx0 + ((k + 1) as f32 / sub as f32) * strip_w;
            let h0 = (R_ARCH_INNER * R_ARCH_INNER - ux0 * ux0).max(0.0).sqrt();
            let h1 = (R_ARCH_INNER * R_ARCH_INNER - ux1 * ux1).max(0.0).sqrt();
            mb.push_quad(
                board_to_world(ux0, ARCH_CY, 0.0),
                board_to_world(ux1, ARCH_CY, 0.0),
                board_to_world(ux1, ARCH_CY + h1, 0.0),
                board_to_world(ux0, ARCH_CY + h0, 0.0),
                col,
            );
        }
    }

    // Recessed bottom ball trough ("kuulavarasto") for x in [-14.7..11.4], y in [0.25..4.0]
    let trough_col = lit(pal.trough_floor, Vec3::Z, 0.02);
    mb.push_quad(
        board_to_world(-INNER_HALF_W, 0.25, -0.22),
        board_to_world(DIVIDER_X, 0.25, -0.22),
        board_to_world(DIVIDER_X, TROUGH_Y_MAX, -0.22),
        board_to_world(-INNER_HALF_W, TROUGH_Y_MAX, -0.22),
        trough_col,
    );
    // Shooter lane floor below y = 4.0 at Z = 0.0
    let ramp_floor_col = lit(pal.deck_grain, Vec3::Z, 0.03);
    mb.push_quad(
        board_to_world(DIVIDER_X, 0.25, 0.0),
        board_to_world(INNER_HALF_W, 0.25, 0.0),
        board_to_world(INNER_HALF_W, TROUGH_Y_MAX, 0.0),
        board_to_world(DIVIDER_X, TROUGH_Y_MAX, 0.0),
        ramp_floor_col,
    );
    // Subtle wooden lip step at y = 4.0 dropping into the trough
    let step_col = lit(pal.divider, vec3(0.0, -0.8, 0.6), 0.05);
    mb.push_quad(
        board_to_world(-INNER_HALF_W, TROUGH_Y_MAX - 0.14, -0.22),
        board_to_world(DIVIDER_X, TROUGH_Y_MAX - 0.14, -0.22),
        board_to_world(DIVIDER_X, TROUGH_Y_MAX, 0.06),
        board_to_world(-INNER_HALF_W, TROUGH_Y_MAX, 0.06),
        step_col,
    );
    // Subtle ramp groove guide line along x = LAUNCH_X
    let groove_col = shade_rgb(pal.deck_grain, 0.80 * ambient, 0.0);
    mb.push_quad(
        board_to_world(LAUNCH_X - 0.28, 1.0, 0.012),
        board_to_world(LAUNCH_X + 0.28, 1.0, 0.012),
        board_to_world(LAUNCH_X + 0.28, 42.5, 0.012),
        board_to_world(LAUNCH_X - 0.28, 42.5, 0.012),
        groove_col,
    );

    // 2. Outer 3D Wooden Frame & Semicircular Curved Top Arch (Z = -1.5..+2.15)
    let z_base = -1.50;
    let z_rim = 2.15;
    let r_in = R_ARCH_INNER; // 14.70
    let r_out = HALF_W + 0.68; // 15.68
    let rim_top_col = lit(pal.rim_top, Vec3::Z, 0.10);

    // Left straight rail (y in [0.25..44.0])
    push_box_rail(
        &mut mb,
        -r_out,
        -r_in,
        -0.75,
        ARCH_CY,
        z_base,
        z_rim,
        pal.rim_outer,
        pal.rim_top,
        &lit,
    );
    // Right straight rail (y in [-0.75..44.0])
    push_box_rail(
        &mut mb,
        r_in,
        r_out,
        -0.75,
        ARCH_CY,
        z_base,
        z_rim,
        pal.rim_outer,
        pal.rim_top,
        &lit,
    );
    // Bottom trough rail (x in [-r_in..r_in], y in [-0.75..0.28])
    push_box_rail(
        &mut mb,
        -r_in,
        r_in,
        -0.75,
        0.28,
        z_base,
        z_rim * 0.82,
        pal.rim_outer,
        pal.rim_top,
        &lit,
    );

    // Curved semicircular top arch (40 smooth segments from angle 0 to PI)
    let arch_segs = 40usize;
    for s in 0..arch_segs {
        let a0 = (s as f32 / arch_segs as f32) * std::f32::consts::PI;
        let a1 = ((s + 1) as f32 / arch_segs as f32) * std::f32::consts::PI;
        let am = (a0 + a1) * 0.5;
        let (c0, s0) = (a0.cos(), a0.sin());
        let (c1, s1) = (a1.cos(), a1.sin());

        let in0_lo = board_to_world(ARCH_CX + r_in * c0, ARCH_CY + r_in * s0, 0.0);
        let in1_lo = board_to_world(ARCH_CX + r_in * c1, ARCH_CY + r_in * s1, 0.0);
        let in0_hi = board_to_world(ARCH_CX + r_in * c0, ARCH_CY + r_in * s0, z_rim);
        let in1_hi = board_to_world(ARCH_CX + r_in * c1, ARCH_CY + r_in * s1, z_rim);

        let out0_lo = board_to_world(ARCH_CX + r_out * c0, ARCH_CY + r_out * s0, z_base);
        let out1_lo = board_to_world(ARCH_CX + r_out * c1, ARCH_CY + r_out * s1, z_base);
        let out0_hi = board_to_world(ARCH_CX + r_out * c0, ARCH_CY + r_out * s0, z_rim);
        let out1_hi = board_to_world(ARCH_CX + r_out * c1, ARCH_CY + r_out * s1, z_rim);

        // Inner concave arch wall (normal points inward toward center)
        let n_in = vec3(-am.cos(), -am.sin(), 0.15);
        mb.push_quad(
            in0_lo,
            in1_lo,
            in1_hi,
            in0_hi,
            lit(pal.rim_outer, n_in, 0.08),
        );

        // Outer convex arch wall
        let n_out = vec3(am.cos(), am.sin(), 0.1);
        mb.push_quad(
            out1_lo,
            out0_lo,
            out0_hi,
            out1_hi,
            lit(pal.rim_outer, n_out, 0.06),
        );

        // Top arch bevel face
        mb.push_quad(in0_hi, in1_hi, out1_hi, out0_hi, rim_top_col);
    }

    // Inner rim ambient-occlusion shadow ribbon along left wall & inner arch
    let ao_col = Color::from_rgba(12, 8, 6, if is_dark { 75 } else { 45 });
    mb.push_quad(
        board_to_world(-r_in, TROUGH_Y_MAX, 0.015),
        board_to_world(-r_in + 0.45, TROUGH_Y_MAX, 0.015),
        board_to_world(-r_in + 0.45, ARCH_CY, 0.015),
        board_to_world(-r_in, ARCH_CY, 0.015),
        ao_col,
    );

    // 3. Inner Shooter Lane Divider Rail (x = 11.4, y in [4.0..42.5], half-width 0.30, height 1.75)
    push_box_rail(
        &mut mb,
        DIVIDER_X - DIVIDER_HALF_W,
        DIVIDER_X + DIVIDER_HALF_W,
        DIVIDER_Y0,
        DIVIDER_Y1,
        0.0,
        1.78,
        pal.divider,
        pal.rim_top,
        &lit,
    );
    // Divider shadow cast slightly to the bottom-right
    mb.push_quad(
        board_to_world(DIVIDER_X + DIVIDER_HALF_W, DIVIDER_Y0, 0.016),
        board_to_world(DIVIDER_X + DIVIDER_HALF_W + 0.38, DIVIDER_Y0 - 0.2, 0.016),
        board_to_world(DIVIDER_X + DIVIDER_HALF_W + 0.38, DIVIDER_Y1 - 0.2, 0.016),
        board_to_world(DIVIDER_X + DIVIDER_HALF_W, DIVIDER_Y1, 0.016),
        ao_col,
    );

    // 4. Recessed Circular Scoring Holes (HOLE_R = 1.05 cm, layered above Z = 0.0 deck with directional cavity shading)
    for h in &board.holes {
        let wc = board_to_world(h.x, h.y, 0.0);
        let rim_rgb = if h.high_tier {
            pal.hole_rim_high
        } else {
            pal.hole_rim_primary
        };
        let rim_c = lit(rim_rgb, Vec3::Z, 0.06);

        // Painted outer ring on board face
        mb.push_ring(
            wc.x,
            wc.y,
            HOLE_R * 0.94,
            0.022,
            HOLE_R * 1.24,
            0.022,
            24,
            |_| (rim_c, rim_c),
        );

        // Recessed pocket bottom well (above deck Z=0.0 so depth test never hides it!)
        let well_center = shade_rgb(pal.hole_well, 0.68 * ambient, 0.0);
        let well_edge = shade_rgb(pal.hole_well, 0.92 * ambient, 0.0);
        mb.push_disc(
            vec3(wc.x, wc.y, 0.025),
            HOLE_R * 0.95,
            HOLE_R * 0.95,
            24,
            well_center,
            well_edge,
        );

        // Directional inner bevel ring: upper-left cavity shadow + lit lower-right wooden wall for true 3D depth
        mb.push_ring(
            wc.x,
            wc.y,
            HOLE_R * 0.74,
            0.029,
            HOLE_R * 0.95,
            0.029,
            24,
            |angle| {
                let n = vec3(-angle.cos(), -angle.sin(), 0.25);
                let ndotl = n.normalize().dot(light_dir);
                if ndotl < 0.0 {
                    let dark = shade_rgb(pal.hole_well, 0.38 * ambient, 0.0);
                    (
                        Color::from_rgba(dark.r as u8, dark.g as u8, dark.b as u8, 0),
                        dark,
                    )
                } else {
                    let lit_wall = shade_rgb(pal.deck_grain, (0.65 + 0.35 * ndotl) * ambient, 0.0);
                    (well_center, lit_wall)
                }
            },
        );
    }

    // 5. Classic J350 Painted Special Markings (Right Square & Left Triangle)
    for sz in &board.specials {
        let wc = board_to_world(sz.x, sz.y, 0.024);
        let red_paint = lit(pal.accent, Vec3::Z, 0.03);
        let ink_paint = lit(pal.ink, Vec3::Z, 0.02);
        let fill_paint = lit(pal.ink_halo, Vec3::Z, 0.02);
        let e = sz.half_ext;
        match sz.kind {
            SpecialZoneKind::J350Square => {
                // Outer vermilion square border, inner dark frame, warm birch center
                push_flat_rect(&mut mb, wc.x, wc.y, e + 0.14, e + 0.14, 0.020, red_paint);
                push_flat_rect(&mut mb, wc.x, wc.y, e - 0.04, e - 0.04, 0.024, ink_paint);
                push_flat_rect(&mut mb, wc.x, wc.y, e - 0.16, e - 0.16, 0.028, fill_paint);
            }
            SpecialZoneKind::J350Triangle => {
                push_flat_triangle(&mut mb, wc.x, wc.y, e + 0.22, 0.020, red_paint);
                push_flat_triangle(&mut mb, wc.x, wc.y - 0.04, e - 0.02, 0.024, ink_paint);
                push_flat_triangle(&mut mb, wc.x, wc.y - 0.07, e - 0.20, 0.028, fill_paint);
            }
        }
    }

    // 6. 3D Brass / Iron Nails with Cast Shadows & Domed Metallic Heads
    let nail_shadow = Color::from_rgba(14, 10, 8, if is_dark { 105 } else { 72 });
    for &(nx, ny) in &board.nails {
        let base = board_to_world(nx, ny, 0.0);

        // Soft cast shadow offset slightly toward bottom-right
        mb.push_disc(
            vec3(base.x + 0.22, base.y - 0.26, 0.019),
            NAIL_R * 1.65,
            NAIL_R * 1.85,
            8,
            nail_shadow,
            Color::from_rgba(14, 10, 8, 12),
        );

        // 8-sided metallic nail shaft (Z = 0.0..NAIL_H - 0.12)
        let segs = 8usize;
        let z_head = NAIL_H - 0.12;
        mb.ensure_room((segs + 1) * 3 + 2, segs * 9);
        let v_start = mb.vertices.len() as u16;
        for s in 0..=segs {
            let a = (s as f32 / segs as f32) * std::f32::consts::TAU;
            let (ca, sa) = (a.cos(), a.sin());
            let n = vec3(ca, sa, 0.18);
            let c_shaft = lit(pal.nail_shaft, n, 0.24);
            mb.push_v(
                vec3(base.x + NAIL_R * ca, base.y + NAIL_R * sa, 0.0),
                c_shaft,
            );
            mb.push_v(
                vec3(base.x + NAIL_R * ca, base.y + NAIL_R * sa, z_head),
                c_shaft,
            );
        }
        for s in 0..(segs as u16) {
            let i = v_start + s * 2;
            mb.indices
                .extend_from_slice(&[i, i + 2, i + 3, i, i + 3, i + 1]);
        }

        // Domed metallic nail head (r = 0.235, peak at Z = NAIL_H + 0.05)
        let r_head = NAIL_R * 1.48;
        let head_glint = lit(pal.nail_head, vec3(-0.3, 0.35, 0.88), 0.38);
        let head_rim = lit(pal.nail_shaft, vec3(0.2, -0.2, 0.8), 0.14);
        let c_idx = mb.push_v(
            vec3(base.x - 0.03, base.y + 0.03, NAIL_H + 0.05),
            head_glint,
        );
        let rim_start = mb.vertices.len() as u16;
        for s in 0..=segs {
            let a = (s as f32 / segs as f32) * std::f32::consts::TAU;
            mb.push_v(
                vec3(base.x + r_head * a.cos(), base.y + r_head * a.sin(), z_head),
                head_rim,
            );
        }
        for s in 0..(segs as u16) {
            mb.indices
                .extend_from_slice(&[c_idx, rim_start + s, rim_start + s + 1]);
        }
    }

    mb.into_meshes()
}

#[allow(clippy::too_many_arguments)]
fn push_box_rail(
    mb: &mut MeshBuilder,
    x0: f32,
    x1: f32,
    y0: f32,
    y1: f32,
    z0: f32,
    z1: f32,
    side_rgb: Rgb,
    top_rgb: Rgb,
    lit: &impl Fn(Rgb, Vec3, f32) -> Color,
) {
    let p000 = board_to_world(x0, y0, z0);
    let p100 = board_to_world(x1, y0, z0);
    let p110 = board_to_world(x1, y1, z0);
    let p010 = board_to_world(x0, y1, z0);

    let p001 = board_to_world(x0, y0, z1);
    let p101 = board_to_world(x1, y0, z1);
    let p111 = board_to_world(x1, y1, z1);
    let p011 = board_to_world(x0, y1, z1);

    // Top face
    mb.push_quad(p001, p101, p111, p011, lit(top_rgb, Vec3::Z, 0.10));
    // Left face (-X)
    mb.push_quad(p010, p000, p001, p011, lit(side_rgb, -Vec3::X, 0.05));
    // Right face (+X)
    mb.push_quad(p100, p110, p111, p101, lit(side_rgb, Vec3::X, 0.05));
    // Bottom/Front face (-Y facing player camera!)
    mb.push_quad(p000, p100, p101, p001, lit(side_rgb, -Vec3::Y, 0.06));
    // Back face (+Y)
    mb.push_quad(p110, p010, p011, p111, lit(side_rgb, Vec3::Y, 0.05));
}

fn push_flat_rect(mb: &mut MeshBuilder, cx: f32, cy: f32, hx: f32, hy: f32, z: f32, col: Color) {
    mb.push_quad(
        vec3(cx - hx, cy - hy, z),
        vec3(cx + hx, cy - hy, z),
        vec3(cx + hx, cy + hy, z),
        vec3(cx - hx, cy + hy, z),
        col,
    );
}

fn push_flat_triangle(mb: &mut MeshBuilder, cx: f32, cy: f32, r: f32, z: f32, col: Color) {
    let top = vec3(cx, cy + r * 1.04, z);
    let bl = vec3(cx - r * 0.96, cy - r * 0.78, z);
    let br = vec3(cx + r * 0.96, cy - r * 0.78, z);
    mb.push_tri(top, bl, br, col);
}

/// Builds the 3D turned wooden shooting stick in the right-hand launch ramp.
fn build_shooting_stick_mesh(mb: &mut MeshBuilder, pull_power: f32, recoil: f32) {
    let pull_cm = pull_power.clamp(0.0, 1.0) * 4.35;
    let snap_cm = (recoil * std::f32::consts::PI).sin() * 1.25;
    let tip_y = (LAUNCH_Y - MARBLE_R - 0.06) - pull_cm + snap_cm;
    let handle_y = tip_y - 9.4;

    let z_c = 0.68_f32;
    let light_dir = vec3(-0.42, 0.48, 0.77).normalize();

    let mut add_cyl_y = |y0: f32, r0: f32, y1: f32, r1: f32, rgb: Rgb, spec_k: f32| {
        let segs = 10usize;
        mb.ensure_room((segs + 1) * 2, segs * 6);
        let base = mb.vertices.len() as u16;
        let w0 = board_to_world(LAUNCH_X, y0, z_c);
        let w1 = board_to_world(LAUNCH_X, y1, z_c);
        for s in 0..=segs {
            let a = (s as f32 / segs as f32) * std::f32::consts::TAU;
            let (ca, sa) = (a.cos(), a.sin());
            let n = vec3(ca, 0.08, sa).normalize();
            let ndotl = n.dot(light_dir).max(0.0);
            let spec = n.dot(light_dir).max(0.0).powi(14) * spec_k;
            let col = shade_rgb(rgb, 0.52 + 0.55 * ndotl, spec);
            mb.push_v(vec3(w0.x + r0 * ca, w0.y, w0.z + r0 * sa), col);
            mb.push_v(vec3(w1.x + r1 * ca, w1.y, w1.z + r1 * sa), col);
        }
        for s in 0..(segs as u16) {
            let i = base + s * 2;
            mb.indices
                .extend_from_slice(&[i, i + 1, i + 3, i, i + 3, i + 2]);
        }
    };

    // Dark leather/felt striker tip pad + brass ferrule collar + turned birch shaft + rounded wooden knob handle
    add_cyl_y(tip_y - 0.38, 0.44, tip_y, 0.42, Rgb(62, 42, 32), 0.08);
    add_cyl_y(
        tip_y - 0.85,
        0.45,
        tip_y - 0.38,
        0.45,
        Rgb(214, 174, 86),
        0.35,
    );
    add_cyl_y(
        handle_y + 2.1,
        0.39,
        tip_y - 0.85,
        0.43,
        Rgb(228, 192, 138),
        0.14,
    );
    add_cyl_y(
        handle_y + 1.1,
        0.78,
        handle_y + 2.1,
        0.40,
        Rgb(198, 62, 44),
        0.18,
    );
    add_cyl_y(
        handle_y + 0.3,
        0.82,
        handle_y + 1.1,
        0.78,
        Rgb(206, 66, 46),
        0.20,
    );
    add_cyl_y(handle_y, 0.42, handle_y + 0.3, 0.82, Rgb(180, 52, 36), 0.15);

    // Cap the tip face
    mb.ensure_room(13, 30);
    let wt = board_to_world(LAUNCH_X, tip_y, z_c);
    let cap_col = Color::from_rgba(74, 52, 40, 255);
    let c_idx = mb.push_v(wt, cap_col);
    let rim_base = mb.vertices.len() as u16;
    for s in 0..=10 {
        let a = (s as f32 / 10.0) * std::f32::consts::TAU;
        mb.push_v(
            vec3(wt.x + 0.42 * a.cos(), wt.y, wt.z + 0.42 * a.sin()),
            cap_col,
        );
    }
    for s in 0..10u16 {
        mb.indices
            .extend_from_slice(&[c_idx, rim_base + s, rim_base + s + 1]);
    }
}

fn build_unit_sphere(rings: usize, slices: usize) -> (Vec<(Vec3, Vec3)>, Vec<u16>) {
    let mut verts = Vec::with_capacity((rings + 1) * (slices + 1));
    let mut indices = Vec::with_capacity(rings * slices * 6);

    for r in 0..=rings {
        let phi = (r as f32 / rings as f32) * std::f32::consts::PI;
        let (sp, cp) = (phi.sin(), phi.cos());
        for s in 0..=slices {
            let theta = (s as f32 / slices as f32) * std::f32::consts::TAU;
            let n = vec3(sp * theta.cos(), sp * theta.sin(), cp);
            verts.push((n, n));
        }
    }

    let stride = (slices + 1) as u16;
    for r in 0..(rings as u16) {
        for s in 0..(slices as u16) {
            let i0 = r * stride + s;
            let i1 = i0 + 1;
            let i2 = i0 + stride;
            let i3 = i2 + 1;
            indices.extend_from_slice(&[i0, i2, i1, i1, i2, i3]);
        }
    }
    (verts, indices)
}

#[allow(clippy::too_many_arguments)]
fn build_marble_mesh(
    mb: &mut MeshBuilder,
    template: &[(Vec3, Vec3)],
    tpl_indices: &[u16],
    center: Vec3,
    radius: f32,
    seat: usize,
    spin_phase: f32,
    cast_shadow: bool,
) {
    if cast_shadow {
        mb.push_disc(
            vec3(center.x + 0.24, center.y - 0.28, 0.032),
            radius * 1.02,
            radius * 1.08,
            12,
            Color::from_rgba(10, 8, 12, 110),
            Color::from_rgba(10, 8, 12, 10),
        );
    }

    let (body_rgb, deep_rgb, glow_rgb) = player_marble_colors(seat);
    let light_dir = vec3(-0.42, 0.45, 0.79).normalize();
    let view_dir = vec3(0.0, -0.38, 0.92).normalize();
    let half_v = (light_dir + view_dir).normalize();
    let (cs, ss) = (spin_phase.cos(), spin_phase.sin());

    mb.ensure_room(template.len(), tpl_indices.len());
    let base_v = mb.vertices.len() as u16;
    for &(pos, n) in template {
        let ndotl = n.dot(light_dir).max(0.0);
        let ndotv = n.dot(view_dir).max(0.0);
        let spec = n.dot(half_v).max(0.0).powi(26);

        // Internal cat's-eye glass ribbon swirl rotating with marble roll!
        let swirl_coord = n.x * cs + n.y * ss;
        let swirl = (1.0 - (swirl_coord * 3.1).abs()).clamp(0.0, 1.0) * ndotv;

        // Translucent glass shading: deep rim Fresnel + luminous core + internal swirl + crisp white glint
        let core_t = (ndotv * 0.65 + ndotl * 0.55).clamp(0.0, 1.0);
        let r_base = lerp_u8(deep_rgb.0, body_rgb.0, core_t);
        let g_base = lerp_u8(deep_rgb.1, body_rgb.1, core_t);
        let b_base = lerp_u8(deep_rgb.2, body_rgb.2, core_t);

        let glow_t = ((1.0 - ndotl) * ndotv * 0.45 + swirl * 0.52).clamp(0.0, 0.85);
        let r_g = lerp_u8(r_base, glow_rgb.0, glow_t);
        let g_g = lerp_u8(g_base, glow_rgb.1, glow_t);
        let b_g = lerp_u8(b_base, glow_rgb.2, glow_t);

        let sp_add = (spec * 255.0) as f32;
        let col = Color::from_rgba(
            (r_g as f32 + sp_add).min(255.0) as u8,
            (g_g as f32 + sp_add).min(255.0) as u8,
            (b_g as f32 + sp_add).min(255.0) as u8,
            255,
        );
        mb.push_v(center + pos * radius, col);
    }

    for &idx in tpl_indices {
        mb.indices.push(base_v + idx);
    }
}

#[inline]
fn lerp_u8(a: u8, b: u8, t: f32) -> u8 {
    ((a as f32) + ((b as f32) - (a as f32)) * t).clamp(0.0, 255.0) as u8
}
