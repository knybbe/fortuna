//! Fixed-timestep (1/240 s) 2D tilted-plane marble physics simulation for Fortuna.

use crate::boards::{
    BoardDef, SpecialZoneKind, ARCH_CX, ARCH_CY, DIVIDER_HALF_W, DIVIDER_X, DIVIDER_Y0, DIVIDER_Y1,
    HOLE_R, INNER_HALF_W, LAUNCH_X, LAUNCH_Y, MARBLE_R, NAIL_R, R_ARCH_INNER, SPENT_Y_LINE,
};

pub const DT: f32 = 1.0 / 240.0;
pub const MAX_FRAME_DT: f32 = 0.05;

#[allow(dead_code)]
/// v0.1.0 reference slope (6.5 deg). Kim found it far too steep; kept only as the tuning reference.
#[allow(dead_code)]
pub const TILT_DEG: f32 = 6.5;
/// 981.0 * sin(6.5 deg) ~= 111.05 cm/s^2: the reference slope every launch/friction constant was tuned at.
pub const G_SLOPE: f32 = 981.0 * 0.11320321;
/// Reference viscous damping (1/s) and rolling resistance (cm/s^2) at the reference slope.
pub const DRAG: f32 = 0.18;
pub const ROLL_FRIC: f32 = 6.5;

pub const E_NAIL: f32 = 0.68;
pub const E_WALL: f32 = 0.58;
pub const E_MARBLE: f32 = 0.82;
/// Centre height of a marble resting recessed in a hole (matches the renderer).
pub const HOLE_MARBLE_Z: f32 = 0.44;
/// Reference launch speeds (cm/s) at the reference slope.
pub const V_MIN: f32 = 96.0;
pub const V_MAX: f32 = 168.0;

/// Selectable board tilts (v0.1.1): Gentle, Normal (default), Steep, in degrees.
/// A real Fortuna sits on a small peg, so a few degrees.
pub const TILT_NAMES: [&str; 3] = ["Gentle", "Normal", "Steep"];
pub const TILT_KEYS: [&str; 3] = ["gentle", "normal", "steep"];
pub const TILT_DEGS: [f32; 3] = [1.8, 2.8, 4.5];
pub const DEFAULT_TILT: usize = 1;

/// Current tilt setting chosen on the setup screen; new turns read it.
pub static CURRENT_TILT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(DEFAULT_TILT);

pub fn current_tilt() -> usize {
    CURRENT_TILT.load(std::sync::atomic::Ordering::Relaxed).min(2)
}
pub fn set_current_tilt(t: usize) {
    CURRENT_TILT.store(t.min(2), std::sync::atomic::Ordering::Relaxed);
}

/// Gravity along the slope for a tilt index (cm/s^2).
pub fn g_slope_for(tilt: usize) -> f32 {
    981.0 * TILT_DEGS[tilt.min(2)].to_radians().sin()
}

/// Physics scaling for a tilt: (gravity, speed scale, rolling friction, drag).
/// Launch speed scales with sqrt(g / g_ref) and friction with g / g_ref, so the same
/// swipe traces the same path at every tilt, just slower and more visible on a gentle board.
pub fn tilt_params(tilt: usize) -> (f32, f32, f32, f32) {
    let g = g_slope_for(tilt);
    let ratio = g / G_SLOPE;
    let k = ratio.sqrt();
    (g, k, ROLL_FRIC * ratio, DRAG * k)
}

pub const BALLS_PER_TURN: u32 = 10;
pub const MAX_EXTRA_BALLS_PER_TURN: u32 = 20;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MarbleState {
    ReadyOnRamp,
    Active {
        cleared_ramp: bool,
        touched_square: bool,
        touched_triangle: bool,
        prev_pen_idx: Option<usize>,
        prev_pen_score: i32,
        rest_timer: f32,
        flight_time: f32,
    },
    LockedInHole {
        hole_idx: usize,
        score: i32,
    },
    SettledInPen {
        pen_idx: usize,
        score: i32,
    },
    InTrough {
        slot: usize,
    },
}

#[derive(Clone, Debug)]
pub struct Marble {
    pub x: f32,
    pub y: f32,
    pub vx: f32,
    pub vy: f32,
    pub state: MarbleState,
    pub spin_phase: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub enum PhysicsEvent {
    StickLaunch {
        power: f32,
    },
    NailHit {
        pos: (f32, f32),
        speed: f32,
    },
    WallHit {
        pos: (f32, f32),
        speed: f32,
    },
    MarbleHit {
        pos: (f32, f32),
        speed: f32,
    },
    HoleCaptured {
        hole_idx: usize,
        pos: (f32, f32),
        score: i32,
    },
    PenSettled {
        pen_idx: usize,
        pos: (f32, f32),
        score: i32,
        net_delta: i32,
    },
    SquareTouched {
        pos: (f32, f32),
        bonus: i32,
    },
    SquareStayed {
        pos: (f32, f32),
        net_bonus: i32,
    },
    TriangleTouched {
        pos: (f32, f32),
    },
    TriangleStayed {
        pos: (f32, f32),
        returned_balls: u32,
    },
    BallSpent,
    WeakShotReturn,
}

#[derive(Clone, Debug)]
pub struct Rng64 {
    state: u64,
}

impl Rng64 {
    pub fn new(seed: u64) -> Self {
        let s = if seed == 0 {
            0x9E37_79B9_7F4A_7C15
        } else {
            seed
        };
        Self { state: s }
    }

    pub fn next_u64(&mut self) -> u64 {
        let mut x = self.state;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.state = x;
        x
    }

    /// Deterministic float in [-1.0, 1.0].
    pub fn next_signed(&mut self) -> f32 {
        let bits = (self.next_u64() >> 40) as u32; // 24 bits
        (bits as f32 / 8_388_608.0) - 1.0
    }

    /// Deterministic float in [0.0, 1.0).
    pub fn next_f32(&mut self) -> f32 {
        let bits = (self.next_u64() >> 40) as u32;
        bits as f32 / 16_777_216.0
    }
}

#[derive(Clone, Debug)]
pub struct TurnSim {
    pub board: BoardDef,
    pub marbles: Vec<Marble>,
    pub balls_in_queue: u32,
    pub extra_balls_awarded: u32,
    pub score: i32,
    pub accumulator: f32,
    pub rng: Rng64,
    pub stick_recoil: f32,
    /// Tilt index (0 Gentle, 1 Normal, 2 Steep), copied from the setup screen at turn start.
    pub tilt: usize,
}

impl TurnSim {
    pub fn new(board: BoardDef, seed: u64) -> Self {
        let mut sim = Self {
            board,
            marbles: Vec::with_capacity(16),
            balls_in_queue: BALLS_PER_TURN,
            extra_balls_awarded: 0,
            score: 0,
            accumulator: 0.0,
            rng: Rng64::new(seed),
            stick_recoil: 0.0,
            tilt: current_tilt(),
        };
        sim.spawn_ready_ball_if_needed();
        sim
    }

    /// Total balls remaining for this player including any ball currently resting on the ramp.
    pub fn balls_remaining(&self) -> u32 {
        let on_ramp = self
            .marbles
            .iter()
            .filter(|m| matches!(m.state, MarbleState::ReadyOnRamp))
            .count() as u32;
        self.balls_in_queue + on_ramp
    }

    pub fn is_rolling(&self) -> bool {
        self.marbles
            .iter()
            .any(|m| matches!(m.state, MarbleState::Active { .. }))
    }

    pub fn can_shoot(&self) -> bool {
        !self.is_rolling()
            && self
                .marbles
                .iter()
                .any(|m| matches!(m.state, MarbleState::ReadyOnRamp))
    }

    pub fn is_turn_finished(&self) -> bool {
        !self.is_rolling() && self.balls_remaining() == 0
    }

    pub fn trough_count(&self) -> usize {
        self.marbles
            .iter()
            .filter(|m| matches!(m.state, MarbleState::InTrough { .. }))
            .count()
    }

    pub fn spawn_ready_ball_if_needed(&mut self) {
        if self.is_rolling() {
            return;
        }
        let has_ready = self
            .marbles
            .iter()
            .any(|m| matches!(m.state, MarbleState::ReadyOnRamp));
        if !has_ready && self.balls_in_queue > 0 {
            self.balls_in_queue -= 1;
            self.marbles.push(Marble {
                x: LAUNCH_X,
                y: LAUNCH_Y,
                vx: 0.0,
                vy: 0.0,
                state: MarbleState::ReadyOnRamp,
                spin_phase: self.rng.next_f32() * std::f32::consts::TAU,
            });
        }
    }

    /// Launches the resting marble up the right ramp with normalized power `p in [0.0, 1.0]`.
    pub fn shoot(&mut self, power: f32, events: &mut Vec<PhysicsEvent>) -> bool {
        if !self.can_shoot() {
            return false;
        }
        let p = power.clamp(0.0, 1.0);
        let vy = (V_MIN + p * (V_MAX - V_MIN)) * tilt_params(self.tilt).1;
        // Subtle rightward ramp hug (+2.2% of vy) so the marble kisses the outer rim tangent smoothly
        let vx = vy * 0.022 + self.rng.next_signed() * 0.35;

        for m in &mut self.marbles {
            if matches!(m.state, MarbleState::ReadyOnRamp) {
                m.vx = vx;
                m.vy = vy;
                m.state = MarbleState::Active {
                    cleared_ramp: false,
                    touched_square: false,
                    touched_triangle: false,
                    prev_pen_idx: None,
                    prev_pen_score: 0,
                    rest_timer: 0.0,
                    flight_time: 0.0,
                };
                self.stick_recoil = 1.0;
                events.push(PhysicsEvent::StickLaunch { power: p });
                return true;
            }
        }
        false
    }

    /// Advances simulation by wall-clock delta `frame_dt` (clamped to `MAX_FRAME_DT`) using fixed `DT` substeps.
    pub fn update(&mut self, frame_dt: f32, events: &mut Vec<PhysicsEvent>) {
        let clamped = frame_dt.clamp(0.0, MAX_FRAME_DT);
        self.accumulator += clamped;
        while self.accumulator >= DT {
            self.accumulator -= DT;
            self.step_substep(events);
        }
    }

    /// Runs `ticks` exact fixed-timestep (`DT = 1/240 s`) steps synchronously.
    #[cfg(test)]
    pub fn step_ticks(&mut self, ticks: u32, events: &mut Vec<PhysicsEvent>) {
        for _ in 0..ticks {
            self.step_substep(events);
        }
    }

    pub fn step_substep(&mut self, events: &mut Vec<PhysicsEvent>) {
        let (tp_g, _tp_k, tp_fric, tp_drag) = tilt_params(self.tilt);

        if self.stick_recoil > 0.0 {
            self.stick_recoil = (self.stick_recoil - DT * 7.5).max(0.0);
        }

        if !self.is_rolling() {
            self.spawn_ready_ball_if_needed();
            return;
        }

        let marble_count = self.marbles.len();

        // 1. Integrate gravity, viscous drag, rolling friction, and positions for Active marbles
        for m in self.marbles.iter_mut().take(marble_count) {
            if let MarbleState::Active {
                ref mut flight_time,
                ..
            } = m.state
            {
                *flight_time += DT;

                // Gravity along -Y slope
                m.vy -= tp_g * DT;

                // Viscous air/surface drag
                let damp = (1.0 - tp_drag * DT).max(0.0);
                m.vx *= damp;
                m.vy *= damp;

                // Rolling resistance deceleration opposing velocity
                let speed = m.vx.hypot(m.vy);
                if speed > 1e-4 {
                    let decel = (tp_fric * DT).min(speed);
                    let scale = (speed - decel) / speed;
                    m.vx *= scale;
                    m.vy *= scale;
                }

                m.x += m.vx * DT;
                m.y += m.vy * DT;
                m.spin_phase += speed * DT * 0.9;
            }
        }

        // 2. Collide Active marbles against outer walls, semicircular top arch, and divider rail
        for i in 0..marble_count {
            if !matches!(self.marbles[i].state, MarbleState::Active { .. }) {
                continue;
            }
            self.collide_walls_and_divider(i, events);
        }

        // 3. Collide Active marbles against iron/brass nails
        for i in 0..marble_count {
            if !matches!(self.marbles[i].state, MarbleState::Active { .. }) {
                continue;
            }
            self.collide_nails(i, events);
        }

        // 4. Marble-on-marble collisions (Active vs Active, Active vs SettledInPen, Active rim-deflect vs LockedInHole)
        self.collide_marbles(events);

        // 5. Re-enforce wall boundaries in case a nail or marble push nudged a ball slightly into a wall
        for i in 0..marble_count {
            if matches!(self.marbles[i].state, MarbleState::Active { .. }) {
                self.clamp_walls_quiet(i);
            }
        }

        // 6. Scoring holes, J350 special zones, nail pen settling, weak-shot return, trough spend & watchdog
        self.resolve_zones_and_states(events);

        // 7. If all active marbles just finished rolling, ready the next ball on the ramp
        if !self.is_rolling() {
            self.repack_trough();
            self.spawn_ready_ball_if_needed();
        }
    }

    fn collide_walls_and_divider(&mut self, idx: usize, events: &mut Vec<PhysicsEvent>) {
        let mut hit_pos: Option<(f32, f32, f32)> = None;

        {
            let m = &mut self.marbles[idx];

            // Mark cleared_ramp once marble center crosses completely into the playfield left of the divider
            if let MarbleState::Active {
                ref mut cleared_ramp,
                ..
            } = m.state
            {
                if m.x < DIVIDER_X - DIVIDER_HALF_W {
                    *cleared_ramp = true;
                }
            }

            // Outer walls vs Top Semicircular Arch
            if m.y >= ARCH_CY {
                let dx = m.x - ARCH_CX;
                let dy = m.y - ARCH_CY;
                let dist = dx.hypot(dy);
                let max_r = R_ARCH_INNER - MARBLE_R;
                if dist > max_r && dist > 1e-5 {
                    // Inward unit normal
                    let nx = -dx / dist;
                    let ny = -dy / dist;
                    m.x = ARCH_CX - nx * max_r;
                    m.y = ARCH_CY - ny * max_r;
                    let vn = m.vx * nx + m.vy * ny;
                    if vn < 0.0 {
                        let approach = -vn;
                        // Smooth centripetal glide around curved arch for grazing angles; full E_WALL bounce for direct impacts
                        let e_eff = if approach <= 10.0 {
                            0.0
                        } else if approach >= 24.0 {
                            E_WALL
                        } else {
                            E_WALL * ((approach - 10.0) / 14.0)
                        };
                        m.vx -= (1.0 + e_eff) * vn * nx;
                        m.vy -= (1.0 + e_eff) * vn * ny;

                        // Curved wooden arch rim friction proportional to centripetal normal force (v_t^2 / R) + contact scrub
                        let tx = -ny;
                        let ty = nx;
                        let vt = m.vx * tx + m.vy * ty;
                        let vt_abs = vt.abs();
                        if vt_abs > 1e-3 {
                            let normal_accel = (vt * vt) / max_r + approach * 24.0;
                            let rim_decel = (0.72 * normal_accel + 48.0) * DT;
                            let new_vt = (vt_abs - rim_decel).max(0.0) * vt.signum();
                            let dvt = new_vt - vt;
                            m.vx += dvt * tx;
                            m.vy += dvt * ty;
                        }

                        if approach > 16.0 {
                            hit_pos = Some((m.x, m.y, approach));
                        }
                    }
                }
            } else {
                let left_min = -INNER_HALF_W + MARBLE_R;
                let right_max = INNER_HALF_W - MARBLE_R;
                if m.x < left_min {
                    m.x = left_min;
                    if m.vx < 0.0 {
                        let approach = -m.vx;
                        m.vx = -m.vx * E_WALL;
                        if approach > 12.0 {
                            hit_pos = Some((m.x, m.y, approach));
                        }
                    }
                } else if m.x > right_max {
                    m.x = right_max;
                    if m.vx > 0.0 {
                        let approach = m.vx;
                        m.vx = -m.vx * E_WALL;
                        if approach > 12.0 {
                            hit_pos = Some((m.x, m.y, approach));
                        }
                    }
                }
            }

            // Shooter lane divider capsule: [(DIVIDER_X, DIVIDER_Y0) .. (DIVIDER_X, DIVIDER_Y1)]
            let cy = m.y.clamp(DIVIDER_Y0, DIVIDER_Y1);
            let dx = m.x - DIVIDER_X;
            let dy = m.y - cy;
            let dist = dx.hypot(dy);
            let min_d = MARBLE_R + DIVIDER_HALF_W;
            if dist < min_d {
                let (nx, ny) = if dist > 1e-5 {
                    (dx / dist, dy / dist)
                } else {
                    (-1.0, 0.0)
                };
                m.x = DIVIDER_X + nx * min_d;
                m.y = cy + ny * min_d;
                let vn = m.vx * nx + m.vy * ny;
                if vn < 0.0 {
                    let approach = -vn;
                    m.vx -= (1.0 + E_WALL) * vn * nx;
                    m.vy -= (1.0 + E_WALL) * vn * ny;
                    if approach > 12.0 {
                        hit_pos = Some((m.x, m.y, approach));
                    }
                }
            }
        }

        if let Some((x, y, speed)) = hit_pos {
            events.push(PhysicsEvent::WallHit { pos: (x, y), speed });
        }
    }

    fn clamp_walls_quiet(&mut self, idx: usize) {
        let m = &mut self.marbles[idx];
        if m.y >= ARCH_CY {
            let dx = m.x - ARCH_CX;
            let dy = m.y - ARCH_CY;
            let dist = dx.hypot(dy);
            let max_r = R_ARCH_INNER - MARBLE_R;
            if dist > max_r && dist > 1e-5 {
                m.x = ARCH_CX + dx * (max_r / dist);
                m.y = ARCH_CY + dy * (max_r / dist);
            }
        } else {
            m.x = m.x.clamp(-INNER_HALF_W + MARBLE_R, INNER_HALF_W - MARBLE_R);
        }
    }

    fn collide_nails(&mut self, idx: usize, events: &mut Vec<PhysicsEvent>) {
        let min_d = MARBLE_R + NAIL_R;
        let min_d2 = min_d * min_d;
        let mut strongest_hit: Option<(f32, f32, f32)> = None;

        for n_i in 0..self.board.nails.len() {
            let (nx_pos, ny_pos) = self.board.nails[n_i];
            let dx = self.marbles[idx].x - nx_pos;
            let dy = self.marbles[idx].y - ny_pos;
            let d2 = dx * dx + dy * dy;
            if d2 < min_d2 {
                let dist = d2.sqrt();
                let (nx, ny) = if dist > 1e-5 {
                    (dx / dist, dy / dist)
                } else {
                    (0.0, 1.0)
                };

                // Positional separation
                self.marbles[idx].x = nx_pos + nx * min_d;
                self.marbles[idx].y = ny_pos + ny * min_d;

                let vn = self.marbles[idx].vx * nx + self.marbles[idx].vy * ny;
                if vn < 0.0 {
                    let approach = -vn;
                    let j_n = -(1.0 + E_NAIL) * vn;
                    self.marbles[idx].vx += j_n * nx;
                    self.marbles[idx].vy += j_n * ny;

                    // Seeded micro-jitter (+/-0.8% tangent perturbation) keeping total kinetic energy strictly < pre-impact energy
                    if approach > 4.0 {
                        let jitter = self.rng.next_signed() * 0.008 * j_n;
                        let tx = -ny;
                        let ty = nx;
                        self.marbles[idx].vx += jitter * tx;
                        self.marbles[idx].vy += jitter * ty;
                    }

                    if approach > 7.0
                        && strongest_hit.is_none_or(|(_, _, prev_s)| approach > prev_s)
                    {
                        strongest_hit = Some((nx_pos, ny_pos, approach));
                    }
                }
            }
        }

        if let Some((x, y, speed)) = strongest_hit {
            events.push(PhysicsEvent::NailHit { pos: (x, y), speed });
        }
    }

    /// Horizontal contact distance between a rolling marble (centre at z = MARBLE_R) and a marble
    /// recessed in a hole (centre at z = HOLE_MARBLE_Z): the spheres touch before their 2D centres are 2R apart.
    pub fn hole_contact_dist() -> f32 {
        let dz = MARBLE_R - HOLE_MARBLE_Z;
        ((MARBLE_R * 2.0) * (MARBLE_R * 2.0) - dz * dz).sqrt()
    }

    fn collide_marbles(&mut self, events: &mut Vec<PhysicsEvent>) {
        let len = self.marbles.len();
        let min_d = MARBLE_R * 2.0;
        let hole_d = Self::hole_contact_dist();

        // Several relaxation passes so chains of contacts (ball against a pen ball against another)
        // are fully separated within the substep. Impulses are only applied on the first pass.
        for pass in 0..4 {
            let mut any_overlap = false;
            for i in 0..len {
                for j in (i + 1)..len {
                    let state_i = self.marbles[i].state;
                    let state_j = self.marbles[j].state;
                    let act_i = matches!(state_i, MarbleState::Active { .. });
                    let act_j = matches!(state_j, MarbleState::Active { .. });
                    if !act_i && !act_j {
                        continue;
                    }
                    let solid = |st: MarbleState| {
                        matches!(
                            st,
                            MarbleState::Active { .. }
                                | MarbleState::SettledInPen { .. }
                                | MarbleState::LockedInHole { .. }
                        )
                    };
                    if !solid(state_i) || !solid(state_j) {
                        continue;
                    }
                    let in_hole_i = matches!(state_i, MarbleState::LockedInHole { .. });
                    let in_hole_j = matches!(state_j, MarbleState::LockedInHole { .. });
                    let contact = if in_hole_i || in_hole_j { hole_d } else { min_d };

                    let dx = self.marbles[j].x - self.marbles[i].x;
                    let dy = self.marbles[j].y - self.marbles[i].y;
                    let d2 = dx * dx + dy * dy;
                    if d2 >= contact * contact {
                        continue;
                    }
                    any_overlap = true;
                    let dist = d2.sqrt();
                    let (nx, ny) = if dist > 1e-5 { (dx / dist, dy / dist) } else { (0.0, 1.0) };
                    let overlap = contact - dist;

                    // Relative normal velocity (j relative to i along n); negative = approaching
                    let rvx = self.marbles[j].vx - self.marbles[i].vx;
                    let rvy = self.marbles[j].vy - self.marbles[i].vy;
                    let rvn = rvx * nx + rvy * ny;
                    let approach = (-rvn).max(0.0);

                    let settled_i = matches!(state_i, MarbleState::SettledInPen { .. });
                    let settled_j = matches!(state_j, MarbleState::SettledInPen { .. });
                    // A hard hit (> 14 cm/s) knocks a pen marble loose; a hole marble never moves.
                    let knock = pass == 0 && approach > 14.0 && (settled_i || settled_j);
                    let static_i = in_hole_i || (settled_i && !knock);
                    let static_j = in_hole_j || (settled_j && !knock);

                    // Positional correction: static marbles are immovable, moving pairs split the overlap.
                    let (wi, wj) = match (static_i, static_j) {
                        (true, false) => (0.0, 1.0),
                        (false, true) => (1.0, 0.0),
                        _ => (0.5, 0.5),
                    };
                    let push = overlap + 1e-4;
                    self.marbles[i].x -= nx * push * wi;
                    self.marbles[i].y -= ny * push * wi;
                    self.marbles[j].x += nx * push * wj;
                    self.marbles[j].y += ny * push * wj;

                    if pass != 0 || rvn >= 0.0 {
                        continue;
                    }
                    let e_eff = if approach < 8.0 { 0.0 } else { E_MARBLE };
                    if static_i || static_j {
                        // Bounce the moving marble off an immovable one
                        let (k, sign) = if static_i { (j, 1.0) } else { (i, -1.0) };
                        let vn = (self.marbles[k].vx * nx + self.marbles[k].vy * ny) * sign;
                        if vn < 0.0 {
                            let e = if in_hole_i || in_hole_j { e_eff * 0.85 } else { e_eff };
                            self.marbles[k].vx -= (1.0 + e) * vn * nx * sign;
                            self.marbles[k].vy -= (1.0 + e) * vn * ny * sign;
                            if approach <= 14.0 {
                                self.marbles[k].vx *= 0.90;
                                self.marbles[k].vy *= 0.90;
                            }
                        }
                    } else {
                        // Equal-mass collision with E_MARBLE = 0.82
                        let imp = -(1.0 + e_eff) * rvn * 0.5;
                        self.marbles[i].vx -= imp * nx;
                        self.marbles[i].vy -= imp * ny;
                        self.marbles[j].vx += imp * nx;
                        self.marbles[j].vy += imp * ny;
                        if knock {
                            for &k in &[i, j] {
                                if let MarbleState::SettledInPen { pen_idx, score } = self.marbles[k].state {
                                    self.marbles[k].state = MarbleState::Active {
                                        cleared_ramp: true,
                                        touched_square: false,
                                        touched_triangle: false,
                                        prev_pen_idx: Some(pen_idx),
                                        prev_pen_score: score,
                                        rest_timer: 0.0,
                                        flight_time: 0.0,
                                    };
                                }
                            }
                        }
                    }

                    if approach > 10.0 {
                        let mx = (self.marbles[i].x + self.marbles[j].x) * 0.5;
                        let my = (self.marbles[i].y + self.marbles[j].y) * 0.5;
                        events.push(PhysicsEvent::MarbleHit { pos: (mx, my), speed: approach });
                    }
                }
            }
            if !any_overlap {
                break;
            }
        }
    }

    fn is_hole_occupied(&self, hole_idx: usize) -> bool {
        self.marbles.iter().any(|m| {
            matches!(
                m.state,
                MarbleState::LockedInHole {
                    hole_idx: h,
                    ..
                } if h == hole_idx
            )
        })
    }

    fn resolve_zones_and_states(&mut self, events: &mut Vec<PhysicsEvent>) {
        let mut triangle_stay_triggered: Option<(usize, (f32, f32))> = None;
        let mut replay_remove_indices: Vec<usize> = Vec::new();

        let len = self.marbles.len();
        for i in 0..len {
            let MarbleState::Active {
                cleared_ramp,
                mut touched_square,
                mut touched_triangle,
                prev_pen_idx,
                prev_pen_score,
                mut rest_timer,
                flight_time,
            } = self.marbles[i].state
            else {
                continue;
            };

            let mx = self.marbles[i].x;
            let my = self.marbles[i].y;
            let speed = self.marbles[i].vx.hypot(self.marbles[i].vy);

            // A. Weak shot that never left the ramp: roll back to the stick and let the player shoot again
            if mx > DIVIDER_X
                && my <= LAUNCH_Y
                && self.marbles[i].vy <= 0.0
                && !cleared_ramp
            {
                self.marbles[i].x = LAUNCH_X;
                self.marbles[i].y = LAUNCH_Y;
                self.marbles[i].vx = 0.0;
                self.marbles[i].vy = 0.0;
                self.marbles[i].state = MarbleState::ReadyOnRamp;
                events.push(PhysicsEvent::WeakShotReturn);
                continue;
            }

            // B. Bottom trough spend check (marble crossed below y = 4.2 in playfield x < 11.4)
            // A ball that cleared the ramp and later dropped back down the lane is also spent
            if (mx < DIVIDER_X && my < SPENT_Y_LINE) || (cleared_ramp && mx > DIVIDER_X && my <= LAUNCH_Y) {
                // Adjust score if this marble was previously settled in a nail pen and got knocked into the trough!
                if prev_pen_score != 0 {
                    self.score -= prev_pen_score;
                }

                if touched_triangle && self.extra_balls_awarded < MAX_EXTRA_BALLS_PER_TURN {
                    // Replayed via J350 Left Triangle touch: return directly to player's queue
                    self.extra_balls_awarded += 1;
                    self.balls_in_queue += 1;
                    replay_remove_indices.push(i);
                } else {
                    let slot = self.trough_count();
                    let (sx, sy) = trough_slot_pos(slot);
                    self.marbles[i].x = sx;
                    self.marbles[i].y = sy;
                    self.marbles[i].vx = 0.0;
                    self.marbles[i].vy = 0.0;
                    self.marbles[i].state = MarbleState::InTrough { slot };
                    events.push(PhysicsEvent::BallSpent);
                }
                continue;
            }

            // C. J350 Special Zones — touch detection while rolling
            for sz in &self.board.specials {
                match sz.kind {
                    SpecialZoneKind::J350Square => {
                        if !touched_square
                            && (mx - sz.x).abs() <= sz.half_ext + 0.22
                            && (my - sz.y).abs() <= sz.half_ext + 0.22
                        {
                            touched_square = true;
                            self.score += 5;
                            events.push(PhysicsEvent::SquareTouched {
                                pos: (sz.x, sz.y),
                                bonus: 5,
                            });
                        }
                    }
                    SpecialZoneKind::J350Triangle => {
                        if !touched_triangle
                            && point_touches_triangle(mx, my, sz.x, sz.y, sz.half_ext)
                        {
                            touched_triangle = true;
                            events.push(PhysicsEvent::TriangleTouched { pos: (sz.x, sz.y) });
                        }
                    }
                }
            }

            // D. Recessed Scoring Hole pull & capture
            let mut captured_hole: Option<usize> = None;
            for h_idx in 0..self.board.holes.len() {
                if self.is_hole_occupied(h_idx) {
                    continue;
                }
                let h = self.board.holes[h_idx];
                let dx = h.x - mx;
                let dy = h.y - my;
                let dist = dx.hypot(dy);
                if dist < HOLE_R * 0.55 && speed < 42.0 {
                    captured_hole = Some(h_idx);
                    break;
                } else if dist < HOLE_R * 0.92 && speed < 58.0 {
                    // Gentle rim gravity into pocket
                    if dist > 1e-4 {
                        let pull = 430.0 * (1.0 - dist / (HOLE_R * 0.95)).max(0.25);
                        self.marbles[i].vx += (dx / dist) * pull * DT;
                        self.marbles[i].vy += (dy / dist) * pull * DT;
                    }
                    let pocket_damp = (1.0 - 6.0 * DT).max(0.0);
                    self.marbles[i].vx *= pocket_damp;
                    self.marbles[i].vy *= pocket_damp;
                    let new_speed = self.marbles[i].vx.hypot(self.marbles[i].vy);
                    if dist < HOLE_R * 0.85 && new_speed < 18.0 {
                        captured_hole = Some(h_idx);
                        break;
                    }
                }
            }

            if let Some(h_idx) = captured_hole {
                let h = self.board.holes[h_idx];
                self.marbles[i].x = h.x;
                self.marbles[i].y = h.y;
                self.marbles[i].vx = 0.0;
                self.marbles[i].vy = 0.0;
                self.marbles[i].state = MarbleState::LockedInHole {
                    hole_idx: h_idx,
                    score: h.score,
                };
                self.score += h.score - prev_pen_score;
                if touched_triangle && self.extra_balls_awarded < MAX_EXTRA_BALLS_PER_TURN {
                    self.extra_balls_awarded += 1;
                    self.balls_in_queue += 1;
                }
                events.push(PhysicsEvent::HoleCaptured {
                    hole_idx: h_idx,
                    pos: (h.x, h.y),
                    score: h.score,
                });
                continue;
            }

            // E. Rest timer for Nail Pens, Special Zone Stay, and Anti-Stuck Watchdog
            let cur_speed = self.marbles[i].vx.hypot(self.marbles[i].vy);
            if cur_speed < 1.2 {
                rest_timer += DT;
            } else if cur_speed > 2.2 {
                rest_timer = (rest_timer - DT * 2.0).max(0.0);
            }

            if rest_timer >= 0.45 {
                // 1. Check J350 Special Zone Stay
                let mut handled_special = false;
                for sz in &self.board.specials {
                    match sz.kind {
                        SpecialZoneKind::J350Square => {
                            if (mx - sz.x).abs() <= sz.half_ext + 0.22
                                && (my - sz.y).abs() <= sz.half_ext + 0.25
                            {
                                // Stay in Square -> total +50 points and move marble to the 50-pen!
                                let net_bonus = if touched_square { 45 } else { 50 };
                                self.score += net_bonus - prev_pen_score;

                                let pen50_idx = self
                                    .board
                                    .pens
                                    .iter()
                                    .position(|p| p.is_j350_50_pen)
                                    .unwrap_or(0);
                                let pen50 = self.board.pens[pen50_idx];
                                // Offset slightly if another marble is already sitting in the 50-pen
                                let occupied_in_50 = self
                                    .marbles
                                    .iter()
                                    .enumerate()
                                    .filter(|&(idx, m)| {
                                        idx != i
                                            && matches!(
                                                m.state,
                                                MarbleState::SettledInPen { pen_idx, .. } if pen_idx == pen50_idx
                                            )
                                    })
                                    .count();
                                self.marbles[i].x = pen50.x;
                                self.marbles[i].y =
                                    pen50.y - 0.16 + (occupied_in_50 as f32) * (MARBLE_R * 2.02);
                                self.marbles[i].vx = 0.0;
                                self.marbles[i].vy = 0.0;
                                self.marbles[i].state = MarbleState::SettledInPen {
                                    pen_idx: pen50_idx,
                                    score: 50,
                                };
                                if touched_triangle
                                    && self.extra_balls_awarded < MAX_EXTRA_BALLS_PER_TURN
                                {
                                    self.extra_balls_awarded += 1;
                                    self.balls_in_queue += 1;
                                }
                                events.push(PhysicsEvent::SquareStayed {
                                    pos: (sz.x, sz.y),
                                    net_bonus,
                                });
                                handled_special = true;
                                break;
                            }
                        }
                        SpecialZoneKind::J350Triangle => {
                            if (mx - sz.x).hypot(my - sz.y) <= sz.half_ext + 0.25 {
                                if prev_pen_score != 0 {
                                    self.score -= prev_pen_score;
                                }
                                triangle_stay_triggered = Some((i, (sz.x, sz.y)));
                                handled_special = true;
                                break;
                            }
                        }
                    }
                }
                if handled_special {
                    continue;
                }

                // 2. Check Nail Pen zone settling
                let mut best_pen: Option<(usize, f32)> = None;
                for (p_idx, pen) in self.board.pens.iter().enumerate() {
                    let d = (mx - pen.x).hypot(my - pen.y);
                    // Allow stacked 2nd marble in the upper mouth of the cup as well
                    let in_cup = d <= pen.radius
                        || ((mx - pen.x).abs() <= pen.radius * 0.92
                            && my >= pen.y - 0.4
                            && my <= pen.y + pen.radius + MARBLE_R * 1.35);
                    if in_cup && best_pen.is_none_or(|(_, bd)| d < bd) {
                        best_pen = Some((p_idx, d));
                    }
                }

                if let Some((p_idx, _)) = best_pen {
                    let pen = self.board.pens[p_idx];
                    self.marbles[i].vx = 0.0;
                    self.marbles[i].vy = 0.0;
                    self.marbles[i].state = MarbleState::SettledInPen {
                        pen_idx: p_idx,
                        score: pen.score,
                    };
                    let net_delta = pen.score - prev_pen_score;
                    self.score += net_delta;
                    if touched_triangle && self.extra_balls_awarded < MAX_EXTRA_BALLS_PER_TURN {
                        self.extra_balls_awarded += 1;
                        self.balls_in_queue += 1;
                    }
                    if prev_pen_idx != Some(p_idx) {
                        events.push(PhysicsEvent::PenSettled {
                            pen_idx: p_idx,
                            pos: (mx, my),
                            score: pen.score,
                            net_delta,
                        });
                    }
                    continue;
                }
            }

            // F. Anti-Stuck Watchdog (0.55 s low speed outside any pen/zone, or 14.0 s hard flight cap)
            if rest_timer >= 0.55 {
                if mx > DIVIDER_X && !cleared_ramp {
                    self.marbles[i].x = LAUNCH_X;
                    self.marbles[i].y = LAUNCH_Y;
                    self.marbles[i].vx = 0.0;
                    self.marbles[i].vy = 0.0;
                    self.marbles[i].state = MarbleState::ReadyOnRamp;
                    events.push(PhysicsEvent::WeakShotReturn);
                    continue;
                } else {
                    // Balanced precariously on a nail outside any pen -> gentle downward nudge (3.5 cm/s)
                    let side = if self.rng.next_signed() >= 0.0 {
                        0.85
                    } else {
                        -0.85
                    };
                    self.marbles[i].vx += side;
                    self.marbles[i].vy = -3.5;
                    rest_timer = 0.0;
                }
            }

            if flight_time >= 14.0 / tilt_params(self.tilt).1 {
                if mx > DIVIDER_X && !cleared_ramp {
                    self.marbles[i].x = LAUNCH_X;
                    self.marbles[i].y = LAUNCH_Y;
                    self.marbles[i].vx = 0.0;
                    self.marbles[i].vy = 0.0;
                    self.marbles[i].state = MarbleState::ReadyOnRamp;
                    events.push(PhysicsEvent::WeakShotReturn);
                } else {
                    if prev_pen_score != 0 {
                        self.score -= prev_pen_score;
                    }
                    let slot = self.trough_count();
                    let (sx, sy) = trough_slot_pos(slot);
                    self.marbles[i].x = sx;
                    self.marbles[i].y = sy;
                    self.marbles[i].vx = 0.0;
                    self.marbles[i].vy = 0.0;
                    self.marbles[i].state = MarbleState::InTrough { slot };
                    events.push(PhysicsEvent::BallSpent);
                }
                continue;
            }

            // Write back updated Active state flags
            self.marbles[i].state = MarbleState::Active {
                cleared_ramp,
                touched_square,
                touched_triangle,
                prev_pen_idx,
                prev_pen_score,
                rest_timer,
                flight_time,
            };
        }

        // Process J350 Left Triangle jackpot (stay): return this ball PLUS all spent trough balls so far!
        if let Some((stay_idx, pos)) = triangle_stay_triggered {
            let budget = MAX_EXTRA_BALLS_PER_TURN.saturating_sub(self.extra_balls_awarded);
            if budget == 0 {
                // Cap reached: spend ball into trough so a turn cannot become infinite
                let slot = self.trough_count();
                let (sx, sy) = trough_slot_pos(slot);
                self.marbles[stay_idx].x = sx;
                self.marbles[stay_idx].y = sy;
                self.marbles[stay_idx].vx = 0.0;
                self.marbles[stay_idx].vy = 0.0;
                self.marbles[stay_idx].state = MarbleState::InTrough { slot };
                events.push(PhysicsEvent::BallSpent);
            } else {
                // Remove the triangle-stayed ball (+1) and up to (budget - 1) trough balls
                let max_trough_return = (budget - 1) as usize;
                let mut returned_trough = 0usize;
                let mut new_marbles = Vec::with_capacity(self.marbles.len());
                for (idx, m) in self.marbles.drain(..).enumerate() {
                    if idx == stay_idx {
                        continue;
                    }
                    if replay_remove_indices.contains(&idx) {
                        continue;
                    }
                    if matches!(m.state, MarbleState::InTrough { .. })
                        && returned_trough < max_trough_return
                    {
                        returned_trough += 1;
                        continue;
                    }
                    new_marbles.push(m);
                }
                self.marbles = new_marbles;
                let total_returned = 1 + returned_trough as u32;
                self.extra_balls_awarded += total_returned;
                self.balls_in_queue += total_returned;
                events.push(PhysicsEvent::TriangleStayed {
                    pos,
                    returned_balls: total_returned,
                });
                return;
            }
        }

        if !replay_remove_indices.is_empty() {
            // Remove in reverse index order
            for &idx in replay_remove_indices.iter().rev() {
                if idx < self.marbles.len() {
                    self.marbles.remove(idx);
                }
            }
        }
    }

    fn repack_trough(&mut self) {
        let mut slot = 0usize;
        for m in &mut self.marbles {
            if let MarbleState::InTrough { slot: ref mut s } = m.state {
                *s = slot;
                let (sx, sy) = trough_slot_pos(slot);
                m.x = sx;
                m.y = sy;
                slot += 1;
            }
        }
    }
}

pub fn trough_slot_pos(slot: usize) -> (f32, f32) {
    let col = slot % 14;
    let row = slot / 14;
    let x = -13.4 + (col as f32) * 1.62;
    let y = 1.45 + (row as f32) * 1.45;
    (x.min(9.8), y.min(3.3))
}

fn point_touches_triangle(px: f32, py: f32, cx: f32, cy: f32, h: f32) -> bool {
    let r = h + 0.25;
    if (px - cx).abs() > r || (py - cy).abs() > r {
        return false;
    }
    // Upright triangle bounding check around (cx, cy)
    let rel_y = py - (cy - r * 0.88);
    let max_half_x = ((r * 1.95 - rel_y) * 0.68).clamp(0.25, r);
    rel_y >= -0.2 && rel_y <= r * 1.95 && (px - cx).abs() <= max_half_x + 0.28
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::boards::{all_boards, board_by_index, BOARD_L, HALF_W};

    #[test]
    fn tilt_gravity_accelerates_free_marble_downslope() {
        assert!((981.0 * TILT_DEG.to_radians().sin() - G_SLOPE).abs() < 0.05);
        // v0.1.1 tilts are a few degrees and far gentler than the 6.5 deg reference
        assert!(g_slope_for(0) < g_slope_for(1) && g_slope_for(1) < g_slope_for(2));
        assert!(g_slope_for(DEFAULT_TILT) < 0.5 * G_SLOPE);
        let mut board = board_by_index(0);
        board.nails.clear();
        board.holes.clear();
        board.pens.clear();
        board.specials.clear();

        let mut sim = TurnSim::new(board, 42);
        sim.marbles[0] = Marble {
            x: -2.0,
            y: 35.0,
            vx: 0.0,
            vy: 0.0,
            state: MarbleState::Active {
                cleared_ramp: true,
                touched_square: false,
                touched_triangle: false,
                prev_pen_idx: None,
                prev_pen_score: 0,
                rest_timer: 0.0,
                flight_time: 0.0,
            },
            spin_phase: 0.0,
        };

        let mut events = Vec::new();
        sim.step_ticks(120, &mut events); // 0.5 s
        // Normal tilt (2.8 deg, ~47.9 cm/s^2): ~-20 cm/s after 0.5 s, vs ~-52 at the old 6.5 deg
        assert!(sim.marbles[0].vy < -15.0 && sim.marbles[0].vy > -30.0, "vy={}", sim.marbles[0].vy);
        assert!(sim.marbles[0].y < 35.0);
    }

    #[test]
    fn arch_containment_and_shot_power_arcs() {
        let mut board = board_by_index(1);
        board.nails.clear();
        board.holes.clear();
        board.pens.clear();

        // Check weak shot returns to ramp without wasting ball
        {
            let mut sim = TurnSim::new(board.clone(), 100);
            let mut events = Vec::new();
            assert!(sim.shoot(0.02, &mut events));
            sim.step_ticks(240 * 3, &mut events);
            assert!(
                events.contains(&PhysicsEvent::WeakShotReturn),
                "weak shot should return to launch spot, events={:?}",
                events
            );
            assert_eq!(sim.balls_remaining(), BALLS_PER_TURN);
            assert!(sim.can_shoot());
        }

        // Check gentle, medium, and strong shots stay inside board & arch and drop into right -> center -> left upper field
        let mut entry_x_by_power = Vec::new();
        for &p in &[0.34_f32, 0.62, 0.94] {
            let mut sim = TurnSim::new(board.clone(), 777);
            let mut events = Vec::new();
            assert!(sim.shoot(p, &mut events));
            let mut drop_x: Option<f32> = None;
            let mut max_y = 0.0_f32;
            for _ in 0..(240 * 4) {
                sim.step_substep(&mut events);
                let m = &sim.marbles[0];
                assert!(m.x.abs() <= HALF_W, "x escaped board: {}", m.x);
                assert!(m.y >= 0.0 && m.y <= BOARD_L, "y escaped board: {}", m.y);
                if m.y >= ARCH_CY {
                    let r = (m.x - ARCH_CX).hypot(m.y - ARCH_CY);
                    assert!(r <= R_ARCH_INNER - MARBLE_R + 0.05, "arch breach r={}", r);
                }
                max_y = max_y.max(m.y);
                if drop_x.is_none() && m.x < DIVIDER_X - DIVIDER_HALF_W && m.vy < 0.0 && m.y <= 48.0
                {
                    drop_x = Some(m.x);
                }
                if !sim.is_rolling() {
                    break;
                }
            }
            assert!(
                max_y > 47.0,
                "power {} failed to climb arch: max_y={}",
                p,
                max_y
            );
            entry_x_by_power.push(drop_x.expect("ball should drop into upper playfield"));
        }
        // Gentle drops on right, medium sweeps across top center, strong whips around to left
        assert!(
            entry_x_by_power[0] > entry_x_by_power[1] && entry_x_by_power[1] > entry_x_by_power[2],
            "expected progressive leftward sweep across arch, got entry_x={:?}",
            entry_x_by_power
        );
        assert!(
            entry_x_by_power[0] > 2.0,
            "gentle shot should drop on right side, got {:?}",
            entry_x_by_power
        );
        assert!(
            entry_x_by_power[2] < -7.5,
            "strong shot should whip around to left side, got {:?}",
            entry_x_by_power
        );
    }

    #[test]
    fn nail_collision_conserves_dissipative_energy_below_one() {
        let mut board = board_by_index(0);
        board.holes.clear();
        board.pens.clear();
        board.specials.clear();
        board.nails = vec![(0.0, 30.0)];

        let mut sim = TurnSim::new(board, 12345);
        let v0 = 80.0_f32;
        sim.marbles[0] = Marble {
            x: 0.04,
            y: 30.0 + MARBLE_R + NAIL_R + 0.05,
            vx: 0.0,
            vy: -v0,
            state: MarbleState::Active {
                cleared_ramp: true,
                touched_square: false,
                touched_triangle: false,
                prev_pen_idx: None,
                prev_pen_score: 0,
                rest_timer: 0.0,
                flight_time: 0.0,
            },
            spin_phase: 0.0,
        };

        let mut events = Vec::new();
        sim.step_ticks(6, &mut events);
        assert!(events
            .iter()
            .any(|e| matches!(e, PhysicsEvent::NailHit { .. })));
        let m = &sim.marbles[0];
        let v1 = m.vx.hypot(m.vy);
        // Post-impact speed must be bounced upward (vy > 0) and strictly dissipative (< v0)
        assert!(m.vy > 20.0, "expected bounce upward, vy={}", m.vy);
        assert!(
            v1 < v0 * 0.85,
            "energy not dissipated: v1={} vs v0={}",
            v1,
            v0
        );
    }

    #[test]
    fn hole_capture_locks_marble_and_awards_score() {
        let board = board_by_index(1); // Vintage 150 (Lusto)
        let target_hole = board
            .holes
            .iter()
            .find(|h| h.score == 150)
            .copied()
            .unwrap();

        let mut sim = TurnSim::new(board, 99);
        sim.marbles[0] = Marble {
            x: target_hole.x,
            y: target_hole.y + 0.45,
            vx: 0.0,
            vy: -12.0,
            state: MarbleState::Active {
                cleared_ramp: true,
                touched_square: false,
                touched_triangle: false,
                prev_pen_idx: None,
                prev_pen_score: 0,
                rest_timer: 0.0,
                flight_time: 0.0,
            },
            spin_phase: 0.0,
        };

        let mut events = Vec::new();
        sim.step_ticks(60, &mut events);
        assert_eq!(sim.score, 150);
        assert!(matches!(
            sim.marbles[0].state,
            MarbleState::LockedInHole { score: 150, .. }
        ));
    }

    #[test]
    fn nail_pen_settling_scores_and_can_be_dislodged() {
        let board = board_by_index(2); // Kultakarsina (200 pen)
        let pen_idx = board.pens.iter().position(|p| p.score == 200).unwrap();
        let pen = board.pens[pen_idx];

        let mut sim = TurnSim::new(board, 55);
        sim.marbles[0] = Marble {
            x: pen.x,
            y: pen.y + 0.35,
            vx: 0.0,
            vy: -4.0,
            state: MarbleState::Active {
                cleared_ramp: true,
                touched_square: false,
                touched_triangle: false,
                prev_pen_idx: None,
                prev_pen_score: 0,
                rest_timer: 0.0,
                flight_time: 0.0,
            },
            spin_phase: 0.0,
        };

        let mut events = Vec::new();
        sim.step_ticks(240, &mut events);
        assert_eq!(sim.score, 200);
        assert!(matches!(
            sim.marbles[0].state,
            MarbleState::SettledInPen {
                pen_idx: idx,
                score: 200
            } if idx == pen_idx
        ));
    }

    #[test]
    fn j350_right_square_touch_5_and_stay_50() {
        let board = board_by_index(0);
        let sq = board
            .specials
            .iter()
            .find(|s| s.kind == SpecialZoneKind::J350Square)
            .copied()
            .unwrap();

        // 1. Fast roll across Right Square -> +5 touch bonus
        {
            let mut sim = TurnSim::new(board.clone(), 11);
            sim.marbles[0] = Marble {
                x: sq.x - 0.9,
                y: sq.y + 1.4,
                vx: 8.0,
                vy: -45.0,
                state: MarbleState::Active {
                    cleared_ramp: true,
                    touched_square: false,
                    touched_triangle: false,
                    prev_pen_idx: None,
                    prev_pen_score: 0,
                    rest_timer: 0.0,
                    flight_time: 0.0,
                },
                spin_phase: 0.0,
            };
            let mut events = Vec::new();
            sim.step_ticks(60, &mut events);
            assert!(events
                .iter()
                .any(|e| matches!(e, PhysicsEvent::SquareTouched { bonus: 5, .. })));
            assert!(sim.score >= 5);
        }

        // 2. Slow drop into Right Square cradle -> stays, total +50 and moved to 50-pen
        {
            let mut sim = TurnSim::new(board, 22);
            sim.marbles[0] = Marble {
                x: sq.x,
                y: sq.y - 0.15,
                vx: 0.0,
                vy: -2.0,
                state: MarbleState::Active {
                    cleared_ramp: true,
                    touched_square: false,
                    touched_triangle: false,
                    prev_pen_idx: None,
                    prev_pen_score: 0,
                    rest_timer: 0.0,
                    flight_time: 0.0,
                },
                spin_phase: 0.0,
            };
            let mut events = Vec::new();
            sim.step_ticks(240, &mut events);
            assert!(
                events
                    .iter()
                    .any(|e| matches!(e, PhysicsEvent::SquareStayed { .. })),
                "events={:?}",
                events
            );
            assert_eq!(sim.score, 50);
            assert!(matches!(
                sim.marbles[0].state,
                MarbleState::SettledInPen { score: 50, .. }
            ));
        }
    }

    #[test]
    fn j350_left_triangle_touch_replays_one_and_stay_returns_all_trough_balls() {
        let board = board_by_index(0);
        let tri = board
            .specials
            .iter()
            .find(|s| s.kind == SpecialZoneKind::J350Triangle)
            .copied()
            .unwrap();

        // 1. Touch Left Triangle and roll down to trough -> ball is replayed (+1 ball preserved)
        {
            let mut sim = TurnSim::new(board.clone(), 33);
            // Active ball has already been popped from queue (balls_in_queue == 9)
            sim.marbles[0] = Marble {
                x: tri.x + 1.05,
                y: tri.y + 1.2,
                vx: 15.0,
                vy: -55.0,
                state: MarbleState::Active {
                    cleared_ramp: true,
                    touched_square: false,
                    touched_triangle: false,
                    prev_pen_idx: None,
                    prev_pen_score: 0,
                    rest_timer: 0.0,
                    flight_time: 0.0,
                },
                spin_phase: 0.0,
            };
            let mut events = Vec::new();
            sim.step_ticks(240 * 4, &mut events);
            assert!(events
                .iter()
                .any(|e| matches!(e, PhysicsEvent::TriangleTouched { .. })));
            assert_eq!(sim.balls_remaining(), 10);
        }

        // 2. Stay in Left Triangle when 3 balls are already in the bottom trough -> returns 1 + 3 = 4 balls!
        {
            let mut sim = TurnSim::new(board, 44);
            sim.balls_in_queue = 6; // 3 spent + 1 currently active
            sim.marbles.clear();
            for s in 0..3 {
                let (tx, ty) = trough_slot_pos(s);
                sim.marbles.push(Marble {
                    x: tx,
                    y: ty,
                    vx: 0.0,
                    vy: 0.0,
                    state: MarbleState::InTrough { slot: s },
                    spin_phase: 0.0,
                });
            }
            sim.marbles.push(Marble {
                x: tri.x,
                y: tri.y - 0.15,
                vx: 0.0,
                vy: -1.5,
                state: MarbleState::Active {
                    cleared_ramp: true,
                    touched_square: false,
                    touched_triangle: false,
                    prev_pen_idx: None,
                    prev_pen_score: 0,
                    rest_timer: 0.0,
                    flight_time: 0.0,
                },
                spin_phase: 0.0,
            });

            let mut events = Vec::new();
            sim.step_ticks(240, &mut events);
            assert!(
                events.iter().any(|e| matches!(
                    e,
                    PhysicsEvent::TriangleStayed {
                        returned_balls: 4,
                        ..
                    }
                )),
                "expected TriangleStayed(4), got {:?}",
                events
            );
            assert_eq!(sim.trough_count(), 0);
            assert_eq!(sim.balls_remaining(), 10);
        }
    }

    #[test]
    fn full_turn_settles_cleanly_across_all_four_boards() {
        for board in all_boards() {
            let mut sim = TurnSim::new(board.clone(), 2026);
            let mut events = Vec::new();
            for shot_i in 0..5 {
                let p = 0.42 + (shot_i as f32) * 0.12;
                assert!(sim.shoot(p, &mut events));
                sim.step_ticks(240 * 15, &mut events);
                assert!(
                    !sim.is_rolling(),
                    "shot {} failed to settle on {}",
                    shot_i,
                    board.id
                );
            }
        }
    }

    #[test]
    fn marble_on_marble_collision_wakes_and_dislodges_settled_pen_marble() {
        let mut board = board_by_index(1);
        board.holes.clear();
        board.nails.clear();
        let pen = board.pens[0];

        let mut sim = TurnSim::new(board, 888);
        sim.score = pen.score;
        sim.marbles.clear();
        // Settled marble sitting in pen 0
        sim.marbles.push(Marble {
            x: pen.x,
            y: pen.y,
            vx: 0.0,
            vy: 0.0,
            state: MarbleState::SettledInPen {
                pen_idx: 0,
                score: pen.score,
            },
            spin_phase: 0.0,
        });
        // Incoming fast marble striking it from above
        sim.marbles.push(Marble {
            x: pen.x,
            y: pen.y + MARBLE_R * 2.0 + 0.1,
            vx: 0.0,
            vy: -75.0,
            state: MarbleState::Active {
                cleared_ramp: true,
                touched_square: false,
                touched_triangle: false,
                prev_pen_idx: None,
                prev_pen_score: 0,
                rest_timer: 0.0,
                flight_time: 0.0,
            },
            spin_phase: 0.0,
        });

        let mut events = Vec::new();
        sim.step_ticks(12, &mut events);
        assert!(events
            .iter()
            .any(|e| matches!(e, PhysicsEvent::MarbleHit { .. })));
        // The settled pen marble woke up and gained downward velocity
        assert!(sim.marbles[0].vy < -30.0);
    }

    #[test]
    fn occupied_hole_stays_locked_and_deflects_second_marble() {
        let board = board_by_index(1);
        let h_idx = 0;
        let h = board.holes[h_idx];

        let mut sim = TurnSim::new(board, 321);
        sim.score = h.score;
        sim.marbles.clear();
        sim.marbles.push(Marble {
            x: h.x,
            y: h.y,
            vx: 0.0,
            vy: 0.0,
            state: MarbleState::LockedInHole {
                hole_idx: h_idx,
                score: h.score,
            },
            spin_phase: 0.0,
        });
        sim.marbles.push(Marble {
            x: h.x + 0.1,
            y: h.y + 0.6,
            vx: 0.0,
            vy: -15.0,
            state: MarbleState::Active {
                cleared_ramp: true,
                touched_square: false,
                touched_triangle: false,
                prev_pen_idx: None,
                prev_pen_score: 0,
                rest_timer: 0.0,
                flight_time: 0.0,
            },
            spin_phase: 0.0,
        });

        let mut events = Vec::new();
        sim.step_ticks(180, &mut events);
        // First marble remains locked in hole 0; second marble was NOT captured into hole 0
        assert!(matches!(
            sim.marbles[0].state,
            MarbleState::LockedInHole { hole_idx: 0, .. }
        ));
        assert!(!matches!(
            sim.marbles[1].state,
            MarbleState::LockedInHole { hole_idx: 0, .. }
        ));
    }

    #[test]
    fn seeded_simulation_is_strictly_deterministic() {
        let b = board_by_index(0);
        let mut s1 = TurnSim::new(b.clone(), 424242);
        let mut s2 = TurnSim::new(b, 424242);
        let mut e1 = Vec::new();
        let mut e2 = Vec::new();
        s1.shoot(0.68, &mut e1);
        s2.shoot(0.68, &mut e2);
        s1.step_ticks(900, &mut e1);
        s2.step_ticks(900, &mut e2);
        assert_eq!(s1.score, s2.score);
        assert_eq!(s1.marbles[0].x, s2.marbles[0].x);
        assert_eq!(s1.marbles[0].y, s2.marbles[0].y);
    }

    #[test]
    fn two_marbles_in_same_nail_pen_settle_cleanly_without_endless_jitter() {
        let board = board_by_index(0);
        let pen_idx = 1; // 25 pen
        let pen = board.pens[pen_idx];
        let mut sim = TurnSim::new(board, 909);
        sim.marbles.clear();
        sim.score = pen.score;
        sim.marbles.push(Marble {
            x: pen.x,
            y: pen.y - 0.18,
            vx: 0.0,
            vy: 0.0,
            state: MarbleState::SettledInPen {
                pen_idx,
                score: pen.score,
            },
            spin_phase: 0.0,
        });
        sim.marbles.push(Marble {
            x: pen.x + 0.05,
            y: pen.y + 1.45,
            vx: 0.0,
            vy: -5.0,
            state: MarbleState::Active {
                cleared_ramp: true,
                touched_square: false,
                touched_triangle: false,
                prev_pen_idx: None,
                prev_pen_score: 0,
                rest_timer: 0.0,
                flight_time: 0.0,
            },
            spin_phase: 0.0,
        });

        let mut events = Vec::new();
        sim.step_ticks(240 * 3, &mut events);
        assert!(
            !sim.is_rolling(),
            "stacked pen marbles should settle cleanly"
        );
    }

    #[test]
    fn medium_shot_reaches_arch_and_full_power_stays_contained_at_every_tilt() {
        for tilt in 0..3 {
            for &(p, need_arch) in &[(0.55_f32, true), (1.0_f32, true)] {
                let board = crate::boards::all_boards()[0].clone();
                let mut sim = TurnSim::new(board, 4242);
                sim.tilt = tilt;
                let mut ev = Vec::new();
                assert!(sim.shoot(p, &mut ev));
                let mut max_y = 0.0_f32;
                let mut max_speed = 0.0_f32;
                for _ in 0..(240 * 6) {
                    sim.step_substep(&mut ev);
                    for m in &sim.marbles {
                        max_y = max_y.max(m.y);
                        max_speed = max_speed.max(m.vx.hypot(m.vy));
                        assert!(m.y <= 59.5 && m.x.abs() <= 15.5, "marble escaped board at tilt {tilt}");
                    }
                }
                if need_arch {
                    assert!(max_y > 44.0, "power {p} at tilt {tilt} only reached y={max_y}");
                }
                // full power never exceeds the old reference launch speed
                assert!(max_speed <= V_MAX * 1.02, "too fast at tilt {tilt}: {max_speed}");
            }
        }
    }

    fn active_at(x: f32, y: f32, vx: f32, vy: f32) -> Marble {
        Marble {
            x, y, vx, vy,
            state: MarbleState::Active {
                cleared_ramp: true, touched_square: false, touched_triangle: false,
                prev_pen_idx: None, prev_pen_score: 0, rest_timer: 0.0, flight_time: 0.0,
            },
            spin_phase: 0.0,
        }
    }

    fn contact_for(a: &Marble, b: &Marble) -> Option<f32> {
        let solid = |m: &Marble| matches!(m.state, MarbleState::Active { .. } | MarbleState::SettledInPen { .. } | MarbleState::LockedInHole { .. });
        if !solid(a) || !solid(b) { return None; }
        if !matches!(a.state, MarbleState::Active { .. }) && !matches!(b.state, MarbleState::Active { .. }) { return None; }
        let hole = matches!(a.state, MarbleState::LockedInHole { .. }) || matches!(b.state, MarbleState::LockedInHole { .. });
        Some(if hole { TurnSim::hole_contact_dist() } else { MARBLE_R * 2.0 })
    }

    fn max_penetration(sim: &TurnSim) -> f32 {
        let mut worst = 0.0_f32;
        for i in 0..sim.marbles.len() {
            for j in (i + 1)..sim.marbles.len() {
                if let Some(c) = contact_for(&sim.marbles[i], &sim.marbles[j]) {
                    let d = (sim.marbles[i].x - sim.marbles[j].x).hypot(sim.marbles[i].y - sim.marbles[j].y);
                    worst = worst.max(c - d);
                }
            }
        }
        worst
    }

    /// Repro for "a moving ball passes through settled balls": a ball rolling straight into a marble
    /// locked in a hole or settled in a pen, at every tilt, slow and fast.
    #[test]
    fn rolling_ball_never_passes_through_hole_or_pen_marble() {
        for tilt in 0..3 {
            for &speed in &[10.0_f32, 60.0, 160.0] {
                for target in ["hole", "pen"] {
                    let mut board = board_by_index(1);
                    board.nails.clear();
                    let (tx, ty, st) = if target == "hole" {
                        let h = board.holes[3];
                        board.pens.clear();
                        board.holes.retain(|q| q.x == h.x && q.y == h.y);
                        (h.x, h.y, MarbleState::LockedInHole { hole_idx: 0, score: h.score })
                    } else {
                        let p = board.pens[1];
                        board.holes.clear();
                        board.pens.retain(|q| q.x == p.x && q.y == p.y);
                        (p.x, p.y, MarbleState::SettledInPen { pen_idx: 0, score: p.score })
                    };
                    let mut sim = TurnSim::new(board, 7 + tilt as u64);
                    sim.tilt = tilt;
                    sim.marbles.clear();
                    sim.marbles.push(Marble { x: tx, y: ty, vx: 0.0, vy: 0.0, state: st, spin_phase: 0.0 });
                    // Incoming from above-right, aimed at the target centre
                    // Slow case starts just above contact so gravity can't build it into a hard hit
                    let (ddx, ddy) = if speed < 14.0 { (0.55_f32, 1.62_f32) } else { (2.2_f32, 6.0_f32) };
                    let len = ddx.hypot(ddy);
                    sim.marbles.push(active_at(tx + ddx, ty + ddy, -ddx / len * speed, -ddy / len * speed));
                    let mut ev = Vec::new();
                    let mut worst = 0.0_f32;
                    for _ in 0..(240 * 2) {
                        sim.step_substep(&mut ev);
                        worst = worst.max(max_penetration(&sim));
                    }
                    assert!(worst < 0.02, "{target} tilt {tilt} speed {speed}: penetration {worst} cm");
                    if target == "hole" {
                        let m = &sim.marbles[0];
                        assert!(matches!(m.state, MarbleState::LockedInHole { .. }) && (m.x - tx).abs() < 1e-4 && (m.y - ty).abs() < 1e-4, "hole marble moved");
                    } else if speed < 14.0 {
                        let m = &sim.marbles[0];
                        assert!((m.x - tx).hypot(m.y - ty) < 0.05, "gentle touch shoved the pen marble");
                    }
                }
            }
        }
    }

    /// Many seeded full turns on every board and tilt: no two solid marbles ever overlap beyond 0.02 cm
    /// at the end of any substep.
    #[test]
    fn seeded_turns_never_overlap_marbles() {
        let mut worst = 0.0_f32;
        for b in 0..crate::boards::BOARD_COUNT {
            for tilt in 0..3 {
                for seed in 0..6u64 {
                    let mut sim = TurnSim::new(board_by_index(b), 1000 + seed * 17 + b as u64);
                    sim.tilt = tilt;
                    let mut ev = Vec::new();
                    for shot in 0..10 {
                        let p = 0.35 + ((seed as f32 * 0.13 + shot as f32 * 0.071) % 0.62);
                        let mut guard = 0;
                        while !sim.can_shoot() && guard < 240 * 40 { sim.step_substep(&mut ev); guard += 1; }
                        if !sim.shoot(p, &mut ev) { break; }
                        for _ in 0..(240 * 12) {
                            sim.step_substep(&mut ev);
                            worst = worst.max(max_penetration(&sim));
                        }
                    }
                }
            }
        }
        assert!(worst < 0.02, "max marble penetration {worst} cm");
    }
}
