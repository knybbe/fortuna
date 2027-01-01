mod audio;
mod boards;
mod physics;
mod platform;
mod render;
mod scores;
mod ui;

use std::sync::Mutex;

use macroquad::prelude::*;

use crate::audio::{AudioEngine, Sfx};
use crate::boards::{board_by_index, Rgb, BOARD_COUNT, LAUNCH_X, LAUNCH_Y};
use crate::physics::{PhysicsEvent, Rng64, TurnSim, DT};
use crate::render::{BoardCamera, BoardRenderer};
use crate::scores::{load_muted, push_json_escaped, save_muted, HighScoreBook};
use crate::ui::{
    compute_board_viewport, draw_help_modal, draw_in_game_hud, draw_match_summary_modal,
    draw_scores_modal, draw_title_screen, prewarm_font_atlas, sync_a11y_if_changed, AiDifficulty,
    FloatingPopup, HitButton, Modal, PlayerSeat, Screen, SeatKind, Theme, UiDrawContext,
    ACT_BACK_TO_SETUP, ACT_CLOSE_MODAL, ACT_CYCLE_SEAT_DIFF, ACT_OPEN_HELP, ACT_OPEN_SCORES,
    ACT_OPEN_SETTINGS, ACT_PLAY, ACT_RESTART_MATCH, ACT_SCORES_TAB, ACT_SELECT_BOARD,
    ACT_SET_PLAYER_COUNT, ACT_SHOOT_MEDIUM, ACT_SKIP_AI, ACT_TOGGLE_MUTE, ACT_TOGGLE_SEAT_AI,
    GIT_SHA, VERSION,
};

const UI_FONT_BYTES: &[u8] = include_bytes!("fonts/ui-regular.ttf");

// Debug command codes sent from `window.__fortuna_debug`
const DBG_SHOOT: i32 = 1;
const DBG_SET_BOARD: i32 = 2;
const DBG_START_GAME: i32 = 3;
const DBG_MODAL_HELP: i32 = 4;
const DBG_MODAL_SCORES: i32 = 5;
const DBG_SET_MODE: i32 = 6;
const DBG_SET_SEED: i32 = 7;
const DBG_FAST_FORWARD: i32 = 8;
const DBG_CLEAR_SCORES: i32 = 9;
const DBG_HOLD_POWER: i32 = 10;

static CORE: Mutex<Option<GameCore>> = Mutex::new(None);

pub fn handle_debug_cmd_sync(cmd: i32, arg: i32) {
    if let Ok(mut guard) = CORE.lock() {
        if let Some(core) = guard.as_mut() {
            core.exec_debug_cmd(cmd, arg);
            let json = core.to_state_json();
            platform::update_state_json_cache(json);
        }
    }
}

pub fn refresh_state_json_sync() {
    if let Ok(guard) = CORE.lock() {
        if let Some(core) = guard.as_ref() {
            let json = core.to_state_json();
            platform::update_state_json_cache(json);
        }
    }
}

pub fn set_muted_sync(muted: bool) {
    if let Ok(mut guard) = CORE.lock() {
        if let Some(core) = guard.as_mut() {
            core.muted = muted;
            save_muted(muted);
        }
    }
}

pub fn set_volume_sync(vol: f32) {
    if let Ok(mut guard) = CORE.lock() {
        if let Some(core) = guard.as_mut() {
            core.volume = vol.clamp(0.0, 1.0);
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct DragGesture {
    start_pos: Vec2,
    cur_pos: Vec2,
    start_time: f64,
    live_power: f32,
}

struct GameCore {
    screen: Screen,
    modal: Modal,
    selected_board: usize,
    num_players: usize,
    seats: [PlayerSeat; 4],
    current_player: usize,
    base_seed: u64,
    sim: TurnSim,
    scores: HighScoreBook,
    muted: bool,
    volume: f32,

    // Interactive shot charging & AI state
    drag: Option<DragGesture>,
    key_charging: bool,
    key_charge_phase: f32,
    key_charge_power: f32,
    prev_plunger_held: bool,
    debug_hold_power: f32,
    has_shot_once: bool,

    ai_pull_timer: f32,
    ai_target_power: Option<f32>,
    ai_fast_forward: bool,
    turn_end_pause: f32,

    // Feedback & UI sync
    status_line: String,
    popups: Vec<FloatingPopup>,
    announce_queue: Option<String>,
    pending_sfx: Vec<Sfx>,
    pending_phys_events: Vec<PhysicsEvent>,
}

impl GameCore {
    fn new() -> Self {
        let muted = load_muted();
        crate::physics::set_current_tilt(crate::scores::load_tilt());
        let scores = HighScoreBook::load();
        let base_seed = 0x2026_1218_F027_00A1;
        let board = board_by_index(0);
        let sim = TurnSim::new(board, base_seed);
        Self {
            screen: Screen::Title,
            modal: Modal::None,
            selected_board: 0,
            num_players: 1,
            seats: [
                PlayerSeat {
                    kind: SeatKind::Human,
                    score: 0,
                    new_best: false,
                },
                PlayerSeat {
                    kind: SeatKind::Ai(AiDifficulty::Normal),
                    score: 0,
                    new_best: false,
                },
                PlayerSeat {
                    kind: SeatKind::Human,
                    score: 0,
                    new_best: false,
                },
                PlayerSeat {
                    kind: SeatKind::Human,
                    score: 0,
                    new_best: false,
                },
            ],
            current_player: 0,
            base_seed,
            sim,
            scores,
            muted,
            volume: 0.8,
            drag: None,
            key_charging: false,
            key_charge_phase: 0.0,
            key_charge_power: 0.0,
            prev_plunger_held: false,
            debug_hold_power: 0.0,
            has_shot_once: false,
            ai_pull_timer: 0.0,
            ai_target_power: None,
            ai_fast_forward: false,
            turn_end_pause: 0.0,
            status_line: String::from("Swipe up ramp or hold Space"),
            popups: Vec::new(),
            announce_queue: Some(String::from(
                "Fortuna ready. Select a board and press Play.",
            )),
            pending_sfx: Vec::new(),
            pending_phys_events: Vec::new(),
        }
    }

    fn select_board(&mut self, idx: usize) {
        let b_idx = idx % BOARD_COUNT;
        self.selected_board = b_idx;
        self.sim = TurnSim::new(board_by_index(b_idx), self.base_seed);
        self.announce_queue = Some(format!("Selected board {}", self.sim.board.name));
    }

    fn start_match(&mut self) {
        for s in &mut self.seats {
            s.score = 0;
            s.new_best = false;
        }
        self.current_player = 0;
        self.screen = Screen::Playing;
        self.modal = Modal::None;
        self.drag = None;
        self.key_charging = false;
        self.key_charge_power = 0.0;
        self.ai_pull_timer = 0.0;
        self.ai_target_power = None;
        self.ai_fast_forward = false;
        self.turn_end_pause = 0.0;
        self.popups.clear();

        let board = board_by_index(self.selected_board);
        let board_name = board.name;
        self.sim = TurnSim::new(board, self.base_seed);
        self.update_ready_status();
        let p_name = self.seats[0].display_name(0, self.num_players);
        self.announce_queue = Some(format!(
            "Started match on {board_name}. {p_name}, 10 marbles ready."
        ));
    }

    fn update_ready_status(&mut self) {
        if self.seats[self.current_player].kind.is_ai() {
            let name =
                self.seats[self.current_player].display_name(self.current_player, self.num_players);
            self.status_line = format!("{name} shooting…");
        } else {
            self.status_line = String::from("Swipe up ramp or hold Space");
        }
    }

    fn live_pull_power(&self) -> f32 {
        if self.debug_hold_power > 0.0 {
            return self.debug_hold_power;
        }
        if let Some(d) = self.drag {
            if d.live_power > 0.01 {
                return d.live_power;
            }
        }
        if self.key_charging {
            return self.key_charge_power;
        }
        if let Some(ai_p) = self.ai_target_power {
            let t = (self.ai_pull_timer / 0.55).clamp(0.0, 1.0);
            let eased = 1.0 - (1.0 - t) * (1.0 - t);
            return ai_p * eased;
        }
        0.0
    }

    fn fire_shot(&mut self, power: f32, mark_human_shot: bool) -> bool {
        let mut evs = Vec::new();
        let ok = self.sim.shoot(power, &mut evs);
        if ok {
            if mark_human_shot {
                self.has_shot_once = true;
            }
            self.status_line = String::from("Marble away!");
            self.ingest_physics_events(&evs);
        }
        ok
    }

    fn ingest_physics_events(&mut self, evs: &[PhysicsEvent]) {
        for ev in evs {
            self.pending_phys_events.push(ev.clone());
            match *ev {
                PhysicsEvent::HoleCaptured { pos, score, .. } => {
                    self.push_popup(pos, format!("+{score}!"), Rgb(250, 204, 56));
                    self.status_line = format!("Hole +{score} pts!");
                    self.announce_queue = Some(format!(
                        "Scored {score} points in hole. Total {}.",
                        self.sim.score
                    ));
                }
                PhysicsEvent::PenSettled {
                    pos,
                    score,
                    net_delta,
                    ..
                } => {
                    if net_delta > 0 {
                        self.push_popup(pos, format!("+{score}!"), Rgb(86, 214, 138));
                        self.status_line = format!("Pen +{score} pts!");
                        self.announce_queue =
                            Some(format!("Settled in {score} pen. Total {}.", self.sim.score));
                    }
                }
                PhysicsEvent::SquareTouched { pos, bonus } => {
                    self.push_popup(pos, format!("+{bonus} Square"), Rgb(236, 98, 68));
                    self.status_line = String::from("Right Square touch: +5!");
                }
                PhysicsEvent::SquareStayed { pos, .. } => {
                    self.push_popup(pos, String::from("+50 Square!"), Rgb(250, 198, 56));
                    self.status_line = String::from("Square stay: +50 into 50-pen!");
                    self.announce_queue =
                        Some(String::from("Square bonus! 50 points into the 50 pen."));
                }
                PhysicsEvent::TriangleTouched { pos } => {
                    self.push_popup(pos, String::from("Triangle +1 ball!"), Rgb(88, 196, 255));
                    self.status_line = String::from("Triangle touch: +1 ball!");
                    self.announce_queue =
                        Some(String::from("Triangle touched: extra replay ball!"));
                }
                PhysicsEvent::TriangleStayed {
                    pos,
                    returned_balls,
                } => {
                    self.push_popup(
                        pos,
                        format!("Triangle +{returned_balls} balls!"),
                        Rgb(250, 204, 56),
                    );
                    self.status_line = String::from("Triangle jackpot! All balls returned!");
                    self.announce_queue = Some(format!(
                        "Triangle jackpot! {returned_balls} marbles returned!"
                    ));
                }
                PhysicsEvent::WeakShotReturn => {
                    self.push_popup(
                        (LAUNCH_X, LAUNCH_Y + 6.0),
                        String::from("Shoot again!"),
                        Rgb(180, 196, 220),
                    );
                    self.status_line = String::from("Gentle shot returned — shoot again!");
                }
                _ => {}
            }
        }
    }

    fn push_popup(&mut self, pos: (f32, f32), text: String, accent: Rgb) {
        if self.popups.len() >= 8 {
            self.popups.remove(0);
        }
        self.popups.push(FloatingPopup {
            board_pos: pos,
            text,
            accent,
            age: 0.0,
            ttl: 1.45,
        });
    }

    fn choose_ai_power(&mut self, diff: AiDifficulty) -> f32 {
        match diff {
            AiDifficulty::Easy => (0.25 + self.sim.rng.next_f32() * 0.70).clamp(0.22, 0.96),
            AiDifficulty::Normal => (0.42 + self.sim.rng.next_f32() * 0.40).clamp(0.38, 0.85),
            AiDifficulty::Hard => {
                let spots = self.sim.board.ai_sweet_powers;
                let idx = (self.sim.rng.next_u64() as usize) % spots.len().max(1);
                let base = spots.get(idx).copied().unwrap_or(0.64);
                (base + self.sim.rng.next_signed() * 0.032).clamp(0.35, 0.94)
            }
        }
    }

    fn advance_gameplay(&mut self, dt: f32) {
        // Age floating popups
        let mut i = 0;
        while i < self.popups.len() {
            self.popups[i].age += dt;
            if self.popups[i].age >= self.popups[i].ttl {
                self.popups.remove(i);
            } else {
                i += 1;
            }
        }

        if self.screen != Screen::Playing || self.modal != Modal::None {
            return;
        }

        let is_ai = self.seats[self.current_player].kind;
        let sim_dt = if is_ai.is_ai() && self.ai_fast_forward {
            dt * 2.5
        } else {
            dt
        };

        // Step physics simulation
        let mut evs = Vec::new();
        self.sim.update(sim_dt, &mut evs);
        if !evs.is_empty() {
            self.ingest_physics_events(&evs);
        }

        // Check turn completion once all 10+ marbles have settled
        if self.sim.is_turn_finished() {
            self.seats[self.current_player].score = self.sim.score;
            self.turn_end_pause += sim_dt;
            if self.turn_end_pause >= 0.55 {
                self.finish_current_player_turn();
            }
            return;
        }
        self.turn_end_pause = 0.0;

        // AI player stick pull-back & shot execution
        if let SeatKind::Ai(diff) = is_ai {
            if self.sim.can_shoot() {
                if self.ai_target_power.is_none() {
                    self.ai_target_power = Some(self.choose_ai_power(diff));
                    self.ai_pull_timer = 0.0;
                }
                self.ai_pull_timer += sim_dt;
                if self.ai_pull_timer >= 0.55 {
                    let p = self.ai_target_power.take().unwrap_or(0.62);
                    self.ai_pull_timer = 0.0;
                    self.fire_shot(p, false);
                }
            }
        } else if self.sim.can_shoot() && self.status_line.starts_with("Shot ") {
            self.update_ready_status();
        }
    }

    fn finish_current_player_turn(&mut self) {
        self.turn_end_pause = 0.0;
        let final_score = self.sim.score;
        let cur = self.current_player;
        self.seats[cur].score = final_score;

        let any_human_in_match = (0..self.num_players).any(|i| !self.seats[i].kind.is_ai());
        if !self.seats[cur].kind.is_ai() || !any_human_in_match {
            let p_name = self.seats[cur].display_name(cur, self.num_players);
            let date = platform::today_label();
            let is_best = self
                .scores
                .record(&crate::scores::score_key(self.sim.board.id), final_score, &p_name, &date);
            self.seats[cur].new_best = is_best;
        }

        if cur + 1 < self.num_players {
            self.current_player = cur + 1;
            self.ai_target_power = None;
            self.ai_pull_timer = 0.0;
            self.ai_fast_forward = false;
            self.drag = None;
            self.key_charging = false;

            let next_seed = self
                .base_seed
                .wrapping_add((self.current_player as u64 + 1).wrapping_mul(0x9E37_79B9));
            self.sim = TurnSim::new(board_by_index(self.selected_board), next_seed);
            self.update_ready_status();
            let next_name =
                self.seats[self.current_player].display_name(self.current_player, self.num_players);
            self.announce_queue = Some(format!("{next_name}'s turn. 10 marbles ready."));
        } else {
            self.modal = Modal::MatchSummary;
            self.pending_sfx.push(Sfx::MatchComplete);
            let mut best_i = 0;
            for i in 1..self.num_players {
                if self.seats[i].score > self.seats[best_i].score {
                    best_i = i;
                }
            }
            let win_name = self.seats[best_i].display_name(best_i, self.num_players);
            let win_score = self.seats[best_i].score;
            self.announce_queue = Some(format!(
                "Match complete! {win_name} finished with {win_score} points."
            ));
        }
    }

    fn apply_ui_action(&mut self, code: i32, arg: i32) {
        self.pending_sfx.push(Sfx::UiClick);
        match code {
            ACT_PLAY => self.start_match(),
            ACT_SELECT_BOARD => self.select_board(arg.max(0) as usize),
            ACT_SET_PLAYER_COUNT => {
                self.num_players = (arg as usize).clamp(1, 4);
                if self.num_players == 1 {
                    self.seats[0].kind = SeatKind::Human;
                }
                self.announce_queue = Some(format!("{} player mode", self.num_players));
            }
            ACT_TOGGLE_SEAT_AI => {
                let idx = (arg as usize).min(3);
                self.seats[idx].kind = match self.seats[idx].kind {
                    SeatKind::Human => SeatKind::Ai(AiDifficulty::Normal),
                    SeatKind::Ai(_) => SeatKind::Human,
                };
            }
            ACT_CYCLE_SEAT_DIFF => {
                let idx = (arg as usize).min(3);
                if let SeatKind::Ai(d) = self.seats[idx].kind {
                    self.seats[idx].kind = SeatKind::Ai(d.next());
                }
            }
            ACT_OPEN_HELP => {
                self.modal = Modal::Help;
                self.announce_queue = Some(String::from("Rules and controls opened."));
            }
            ACT_OPEN_SETTINGS => {
                self.drag = None;
                self.key_charging = false;
                self.key_charge_power = 0.0;
                platform::open_settings();
            }
            ACT_OPEN_SCORES => {
                self.modal = Modal::HighScores(self.selected_board);
                self.announce_queue = Some(String::from("High scores opened."));
            }
            ACT_SCORES_TAB => {
                self.modal = Modal::HighScores((arg.max(0) as usize) % BOARD_COUNT);
            }
            ACT_CLOSE_MODAL => {
                if self.modal == Modal::MatchSummary {
                    self.modal = Modal::None;
                    self.screen = Screen::Title;
                } else {
                    self.modal = Modal::None;
                }
            }
            crate::ui::ACT_SET_TILT => {
                let t = if arg < 0 { (crate::physics::current_tilt() + 1) % 3 } else { (arg as usize).min(2) };
                crate::physics::set_current_tilt(t);
                crate::scores::save_tilt(t);
                if self.screen == Screen::Title || self.sim.can_shoot() {
                    self.sim.tilt = t;
                }
                self.announce_queue = Some(format!("Tilt: {}", crate::physics::TILT_NAMES[t]));
            }
            ACT_TOGGLE_MUTE => {
                self.muted = !self.muted;
                save_muted(self.muted);
                self.announce_queue = Some(if self.muted {
                    String::from("Audio muted")
                } else {
                    String::from("Audio unmuted")
                });
            }
            ACT_BACK_TO_SETUP => {
                self.modal = Modal::None;
                self.screen = Screen::Title;
                self.drag = None;
                self.key_charging = false;
                self.announce_queue = Some(String::from("Returned to Setup screen."));
            }
            ACT_RESTART_MATCH => {
                self.start_match();
            }
            ACT_SKIP_AI => {
                self.ai_fast_forward = !self.ai_fast_forward;
            }
            ACT_SHOOT_MEDIUM
                if self.screen == Screen::Playing
                    && self.modal == Modal::None
                    && !self.seats[self.current_player].kind.is_ai() =>
            {
                let p = (arg as f32 / 1000.0).clamp(0.1, 1.0);
                self.fire_shot(p, true);
            }
            _ => {}
        }
    }

    fn exec_debug_cmd(&mut self, cmd: i32, arg: i32) {
        match cmd {
            DBG_SHOOT => {
                if self.screen != Screen::Playing {
                    self.start_match();
                }
                self.modal = Modal::None;
                let p = (arg as f32 / 1000.0).clamp(0.0, 1.0);
                self.fire_shot(p, true);
            }
            DBG_SET_BOARD => {
                self.select_board(arg.max(0) as usize);
                if self.screen == Screen::Playing {
                    self.start_match();
                }
            }
            DBG_START_GAME => {
                self.start_match();
            }
            DBG_MODAL_HELP => {
                self.modal = if arg != 0 { Modal::Help } else { Modal::None };
            }
            DBG_MODAL_SCORES => {
                self.modal = if arg != 0 {
                    Modal::HighScores(self.selected_board)
                } else {
                    Modal::None
                };
            }
            DBG_SET_MODE => {
                let players = ((arg & 0xF) as usize).clamp(1, 4);
                let ai_mask = ((arg >> 4) & 0xF) as usize;
                let diff = AiDifficulty::from_code((arg >> 8) & 0x3);
                self.num_players = players;
                for (i, seat) in self.seats.iter_mut().enumerate() {
                    seat.kind = if (ai_mask & (1 << i)) != 0 {
                        SeatKind::Ai(diff)
                    } else {
                        SeatKind::Human
                    };
                }
            }
            DBG_SET_SEED => {
                let s = (arg as u32) as u64;
                self.base_seed = if s == 0 { 1 } else { s };
                self.sim.rng = Rng64::new(self.base_seed);
            }
            DBG_FAST_FORWARD => {
                let ticks = arg.clamp(0, 60_000) as u32;
                for _ in 0..ticks {
                    // Advance exact fixed DT ticks synchronously across physics, AI, & turn end
                    if self.screen != Screen::Playing || self.modal != Modal::None {
                        break;
                    }
                    let mut evs = Vec::new();
                    self.sim.step_substep(&mut evs);
                    if !evs.is_empty() {
                        self.ingest_physics_events(&evs);
                    }
                    if self.sim.is_turn_finished() {
                        self.seats[self.current_player].score = self.sim.score;
                        self.turn_end_pause += DT;
                        if self.turn_end_pause >= 0.55 {
                            self.finish_current_player_turn();
                        }
                        continue;
                    }
                    if let SeatKind::Ai(diff) = self.seats[self.current_player].kind {
                        if self.sim.can_shoot() {
                            if self.ai_target_power.is_none() {
                                self.ai_target_power = Some(self.choose_ai_power(diff));
                                self.ai_pull_timer = 0.0;
                            }
                            self.ai_pull_timer += DT;
                            if self.ai_pull_timer >= 0.55 {
                                let p = self.ai_target_power.take().unwrap_or(0.62);
                                self.ai_pull_timer = 0.0;
                                self.fire_shot(p, false);
                            }
                        }
                    }
                }
            }
            DBG_CLEAR_SCORES => {
                self.scores.clear();
            }
            DBG_HOLD_POWER => {
                // Test hook: show the power bar as if mid-pull (arg in 0..1000, 0 releases)
                self.debug_hold_power = (arg as f32 / 1000.0).clamp(0.0, 1.0);
            }
            _ => {}
        }
    }

    fn to_state_json(&self) -> String {
        let screen_str = match self.screen {
            Screen::Title => "title",
            Screen::Playing => "playing",
        };
        let modal_str = match self.modal {
            Modal::None => "none",
            Modal::Help => "help",
            Modal::HighScores(_) => "scores",
            Modal::MatchSummary => "summary",
        };
        let live_score = if self.screen == Screen::Playing {
            self.sim.score
        } else {
            self.seats[0].score
        };

        let mut out = String::with_capacity(512);
        out.push_str("{\"version\":\"");
        push_json_escaped(&mut out, VERSION);
        out.push_str("\",\"sha\":\"");
        push_json_escaped(&mut out, GIT_SHA);
        out.push_str("\",\"screen\":\"");
        out.push_str(screen_str);
        out.push_str("\",\"modal\":\"");
        out.push_str(modal_str);
        out.push_str("\",\"board_idx\":");
        out.push_str(&self.selected_board.to_string());
        out.push_str(",\"board_id\":\"");
        push_json_escaped(&mut out, self.sim.board.id);
        out.push_str("\",\"board_name\":\"");
        push_json_escaped(&mut out, self.sim.board.name);
        out.push_str("\",\"num_players\":");
        out.push_str(&self.num_players.to_string());
        out.push_str(",\"current_player\":");
        out.push_str(&self.current_player.to_string());
        out.push_str(",\"score\":");
        out.push_str(&live_score.to_string());
        out.push_str(",\"power_fill\":");
        out.push_str(&format!("{:.3}", self.live_pull_power()));
        out.push_str(",\"balls_remaining\":");
        out.push_str(&self.sim.balls_remaining().to_string());
        out.push_str(",\"can_shoot\":");
        out.push_str(if self.sim.can_shoot() {
            "true"
        } else {
            "false"
        });
        out.push_str(",\"is_rolling\":");
        out.push_str(if self.sim.is_rolling() {
            "true"
        } else {
            "false"
        });
        out.push_str(",\"muted\":");
        out.push_str(if self.muted { "true" } else { "false" });
        out.push_str(",\"players\":[");
        for i in 0..self.num_players {
            if i > 0 {
                out.push(',');
            }
            let sc = if self.screen == Screen::Playing && i == self.current_player {
                self.sim.score
            } else {
                self.seats[i].score
            };
            out.push_str("{\"name\":\"");
            push_json_escaped(&mut out, &self.seats[i].display_name(i, self.num_players));
            out.push_str("\",\"is_ai\":");
            out.push_str(if self.seats[i].kind.is_ai() {
                "true"
            } else {
                "false"
            });
            out.push_str(",\"score\":");
            out.push_str(&sc.to_string());
            out.push('}');
        }
        out.push_str("],\"high_scores\":");
        out.push_str(&self.scores.to_json());
        out.push('}');
        out
    }
}

fn window_conf() -> Conf {
    Conf {
        window_title: String::from("Fortuna"),
        window_width: 412,
        window_height: 915,
        high_dpi: true,
        sample_count: 4,
        ..Default::default()
    }
}

#[macroquad::main(window_conf)]
async fn main() {
    let ui_font =
        Some(load_ttf_font_from_bytes(UI_FONT_BYTES).expect("embedded ui-regular.ttf must be valid"));
    if let Some(ref f) = ui_font {
        prewarm_font_atlas(f);
    }

    let initial_core = GameCore::new();
    let initial_muted = initial_core.muted;
    {
        if let Ok(mut guard) = CORE.lock() {
            *guard = Some(initial_core);
        }
    }
    refresh_state_json_sync();

    let mut audio = AudioEngine::new(initial_muted);
    let mut renderer = BoardRenderer::new();
    let mut hit_buttons: Vec<HitButton> = Vec::with_capacity(24);
    let mut last_a11y_sig = String::new();
    let mut announced_ready = false;

    loop {
        let sw = screen_width().max(240.0);
        let sh = screen_height().max(240.0);
        let dt = get_frame_time();
        let now = get_time();
        let is_dark = platform::dark_mode();
        let reduced_motion = platform::reduced_motion();
        let theme = Theme::for_mode(is_dark);

        // Start lazy WebAudio synthesis on first user gesture
        if is_mouse_button_pressed(MouseButton::Left) || get_last_key_pressed().is_some() {
            audio.ensure_started();
        }

        // Drain DOM accessibility button actions
        let dom_actions = platform::take_actions();

        if let Ok(mut guard) = CORE.lock() {
            if let Some(core) = guard.as_mut() {
                for (code, arg) in dom_actions {
                    audio.ensure_started();
                    core.apply_ui_action(code, arg);
                }

                // Process keyboard shortcuts & charging
                handle_keyboard_input(core, dt);

                // Process pointer (touch & mouse) clicks on UI buttons or swipe/pull on the ramp
                let board_vp = compute_board_viewport(core.screen, sw, sh);
                let cam = BoardCamera::fit_to_rect(board_vp, sw, sh);
                handle_pointer_input(core, &hit_buttons, &cam, board_vp, sw, now);

                // Step physics, AI, and turn state
                core.advance_gameplay(dt);

                // Sync mute state & volume, play pending synthesised audio effects
                audio.set_muted(core.muted);
                audio.set_volume(core.volume);
                for sfx in core.pending_sfx.drain(..) {
                    audio.play(sfx, now);
                }
                for ev in core.pending_phys_events.drain(..) {
                    audio.play_physics_event(&ev, now);
                }

                // Render 1: Sunlit birch / evening walnut tabletop backdrop
                renderer.draw_tabletop_backdrop(is_dark, sw, sh);

                // Render 2: Tilted 3D Fortuna board, nails, holes, shooting stick & glossy marbles
                let board_vp_now = compute_board_viewport(core.screen, sw, sh);
                let cam_now = BoardCamera::fit_to_rect(board_vp_now, sw, sh);
                let pull_p = core.live_pull_power();
                renderer.draw_3d_scene(&cam_now, &core.sim, is_dark, core.current_player, pull_p);

                // Render 3: Crisp projected 2D numerals on the 3D board
                renderer.draw_projected_board_labels(&cam_now, &core.sim.board, ui_font.as_ref());

                // Render 4: 2D UI screens, responsive HUD, and modals
                hit_buttons.clear();
                let ui_ctx = UiDrawContext {
                    font: ui_font.as_ref(),
                    theme,
                    sw,
                    sh,
                    focused: platform::focused(),
                    reduced_motion,
                    time: now,
                };

                match core.screen {
                    Screen::Title => {
                        draw_title_screen(
                            &ui_ctx,
                            core.selected_board,
                            core.num_players,
                            &core.seats,
                            &core.scores,
                            core.muted,
                            &mut hit_buttons,
                        );
                    }
                    Screen::Playing => {
                        draw_in_game_hud(
                            &ui_ctx,
                            &cam_now,
                            &core.sim.board,
                            core.num_players,
                            &core.seats,
                            core.current_player,
                            core.sim.score,
                            core.sim.balls_remaining(),
                            core.sim.can_shoot(),
                            pull_p,
                            core.has_shot_once,
                            core.ai_fast_forward || platform::plunger_held(),
                            &core.status_line,
                            &core.popups,
                            core.muted,
                            &mut hit_buttons,
                        );
                    }
                }

                // Modal overlays (replace interactive hit_buttons when open so background is inert)
                match core.modal {
                    Modal::None => {}
                    Modal::Help => {
                        hit_buttons.clear();
                        draw_help_modal(&ui_ctx, &mut hit_buttons);
                    }
                    Modal::HighScores(tab) => {
                        hit_buttons.clear();
                        draw_scores_modal(&ui_ctx, tab, &core.scores, &mut hit_buttons);
                    }
                    Modal::MatchSummary => {
                        hit_buttons.clear();
                        draw_match_summary_modal(
                            &ui_ctx,
                            &core.sim.board,
                            core.num_players,
                            &core.seats,
                            &mut hit_buttons,
                        );
                    }
                }

                // Sync accessible DOM buttons & polite live announcements
                let screen_id = match (core.screen, core.modal) {
                    (_, Modal::Help) => "help",
                    (_, Modal::HighScores(_)) => "scores",
                    (_, Modal::MatchSummary) => "summary",
                    (Screen::Title, _) => "title",
                    (Screen::Playing, _) => "playing",
                };
                let help_summary =
                    "Swipe up the right ramp or hold Space to shoot marbles. Escape for Settings, 0 to mute, H for rules, L for high scores.";
                sync_a11y_if_changed(
                    &mut last_a11y_sig,
                    screen_id,
                    help_summary,
                    &mut core.announce_queue,
                    core.selected_board,
                    crate::physics::current_tilt(),
                    core.muted,
                    &hit_buttons,
                );
            }
        }

        if !announced_ready {
            announced_ready = true;
            platform::ready();
        }

        next_frame().await;
    }
}

fn handle_keyboard_input(core: &mut GameCore, dt: f32) {
    if platform::input_blocked() {
        core.key_charging = false;
        core.key_charge_power = 0.0;
        core.prev_plunger_held = false;
        return;
    }

    let native_plunger = !cfg!(target_arch = "wasm32")
        && (is_key_down(KeyCode::Space) || is_key_down(KeyCode::Enter) || is_key_down(KeyCode::Up));
    let plunger_held = platform::plunger_held() || native_plunger;
    let plunger_pressed = plunger_held && !core.prev_plunger_held;
    core.prev_plunger_held = plunger_held;

    // Global hotkeys
    if is_key_pressed(KeyCode::M) {
        core.apply_ui_action(ACT_TOGGLE_MUTE, 0);
        return;
    }
    if is_key_pressed(KeyCode::T) && core.screen == Screen::Title {
        core.apply_ui_action(crate::ui::ACT_SET_TILT, -1);
        return;
    }
    if is_key_pressed(KeyCode::H) {
        if core.modal == Modal::Help {
            core.apply_ui_action(ACT_CLOSE_MODAL, 0);
        } else {
            core.apply_ui_action(ACT_OPEN_HELP, 0);
        }
        return;
    }
    if is_key_pressed(KeyCode::L) {
        if matches!(core.modal, Modal::HighScores(_)) {
            core.apply_ui_action(ACT_CLOSE_MODAL, 0);
        } else {
            core.apply_ui_action(ACT_OPEN_SCORES, 0);
        }
        return;
    }
    if !cfg!(target_arch = "wasm32") && is_key_pressed(KeyCode::Escape) {
        if core.modal != Modal::None {
            core.apply_ui_action(ACT_CLOSE_MODAL, 0);
        } else if core.screen == Screen::Playing {
            core.apply_ui_action(ACT_BACK_TO_SETUP, 0);
        }
        return;
    }
    if is_key_pressed(KeyCode::R) && core.screen == Screen::Playing {
        core.apply_ui_action(ACT_RESTART_MATCH, 0);
        return;
    }

    // Modal shortcuts
    if core.modal != Modal::None {
        if plunger_pressed {
            if core.modal == Modal::MatchSummary {
                core.apply_ui_action(ACT_RESTART_MATCH, 0);
            } else {
                core.apply_ui_action(ACT_CLOSE_MODAL, 0);
            }
        }
        return;
    }

    // Title screen shortcuts
    if core.screen == Screen::Title {
        if platform::focused().is_none() && plunger_pressed {
            core.apply_ui_action(ACT_PLAY, 0);
        }
        if is_key_pressed(KeyCode::Key1) {
            core.apply_ui_action(ACT_SELECT_BOARD, 0);
        } else if is_key_pressed(KeyCode::Key2) {
            core.apply_ui_action(ACT_SELECT_BOARD, 1);
        } else if is_key_pressed(KeyCode::Key3) {
            core.apply_ui_action(ACT_SELECT_BOARD, 2);
        } else if is_key_pressed(KeyCode::Key4) {
            core.apply_ui_action(ACT_SELECT_BOARD, 3);
        }
        return;
    }

    // In-game controls
    let is_ai = core.seats[core.current_player].kind.is_ai();
    if is_ai {
        // Holding plunger speeds up AI turn (2.5x)
        if plunger_pressed {
            core.ai_fast_forward = true;
        }
        return;
    }

    // Human turn: hold bound plunger key to charge shot power, release to shoot!
    let charge_held = platform::focused().is_none() && plunger_held;

    if charge_held && core.sim.can_shoot() {
        if !core.key_charging {
            core.key_charging = true;
            core.key_charge_phase = 0.0;
        }
        core.key_charge_phase += dt * 1.15;
        // Smooth triangle wave oscillating 0.12 <-> 1.00
        let cycle = core.key_charge_phase % 2.0;
        let tri = if cycle <= 1.0 { cycle } else { 2.0 - cycle };
        core.key_charge_power = (0.12 + tri * 0.88).clamp(0.12, 1.0);
    } else if core.key_charging {
        let p = core.key_charge_power.max(0.20);
        core.key_charging = false;
        core.key_charge_power = 0.0;
        core.fire_shot(p, true);
    }
}

fn handle_pointer_input(
    core: &mut GameCore,
    hit_buttons: &[HitButton],
    cam: &BoardCamera,
    board_vp: Rect,
    sw: f32,
    now: f64,
) {
    if platform::input_blocked() {
        core.drag = None;
        return;
    }
    let pos: Vec2 = mouse_position().into();

    if is_mouse_button_pressed(MouseButton::Left) {
        // 1. Check UI buttons first
        for b in hit_buttons.iter().rev() {
            if !b.disabled && b.rect.w > 2.0 && b.rect.contains(pos) {
                let code = b.code;
                let arg = b.arg;
                core.drag = None;
                core.apply_ui_action(code, arg);
                return;
            }
        }

        // Light-dismiss Help or HighScores modal if clicking scrim outside modal card
        if matches!(core.modal, Modal::Help | Modal::HighScores(_)) {
            let compact = cam.screen_h < 460.0;
            let mw = (sw - 24.0).min(if matches!(core.modal, Modal::Help) && compact {
                660.0
            } else {
                520.0
            });
            let mh = (cam.screen_h - 20.0).min(if compact { 370.0 } else { 500.0 });
            let card = Rect::new((sw - mw) * 0.5, (cam.screen_h - mh) * 0.5, mw, mh);
            if !card.contains(pos) {
                core.apply_ui_action(ACT_CLOSE_MODAL, 0);
                return;
            }
        }

        // 2. Start ramp swipe/pull drag gesture when in-game on a Human turn
        if core.screen == Screen::Playing
            && core.modal == Modal::None
            && !core.seats[core.current_player].kind.is_ai()
            && core.sim.can_shoot()
        {
            let ramp_screen_x = cam
                .project_board(LAUNCH_X, 20.0, 0.5)
                .map(|p| p.x)
                .unwrap_or(board_vp.x + board_vp.w * 0.8);
            let near_ramp = (pos.x - ramp_screen_x).abs() <= 130.0
                || pos.x >= sw * 0.52
                || board_vp.contains(pos);
            if near_ramp {
                core.drag = Some(DragGesture {
                    start_pos: pos,
                    cur_pos: pos,
                    start_time: now,
                    live_power: 0.0,
                });
            }
        }
    }

    if let Some(mut drag) = core.drag {
        if is_mouse_button_down(MouseButton::Left) {
            drag.cur_pos = pos;
            drag.live_power =
                compute_gesture_power(drag.start_pos, pos, drag.start_time, now, board_vp.h);
            core.drag = Some(drag);
        } else if is_mouse_button_released(MouseButton::Left)
            || !is_mouse_button_down(MouseButton::Left)
        {
            let final_p =
                compute_gesture_power(drag.start_pos, pos, drag.start_time, now, board_vp.h);
            let dy = pos.y - drag.start_pos.y;
            core.drag = None;
            if (dy < -18.0 || dy > 14.0) && final_p >= 0.08 {
                core.fire_shot(final_p, true);
            }
        }
    }
}

/// Computes normalized shot power `[0.0..1.0]` for BOTH upward flick/swipe (`dy < -18 px`)
/// and downward plunger pull-back (`dy > 14 px`).
fn compute_gesture_power(start: Vec2, cur: Vec2, t0: f64, now: f64, board_h: f32) -> f32 {
    let dy = cur.y - start.y;
    let elapsed = ((now - t0) as f32).max(0.016);

    if dy < -18.0 {
        // Upward swipe / flick up the ramp
        let up_px = -dy;
        let span = (board_h * 0.34).clamp(105.0, 260.0);
        let dist_p = ((up_px - 14.0) / span).clamp(0.0, 1.0);
        let speed_px_s = up_px / elapsed;
        // Quick flicks (< 0.35s) add velocity boost; steady drag-up relies smoothly on distance
        let flick_weight = (1.0 - (elapsed - 0.12) / 0.38).clamp(0.0, 1.0);
        let vel_p = ((speed_px_s - 180.0) / 1450.0).clamp(0.0, 1.0) * flick_weight;
        (dist_p * 0.76 + vel_p * 0.54).clamp(0.10, 1.0)
    } else if dy > 14.0 {
        // Downward pull-back of the wooden shooting stick
        let pull_span = (board_h * 0.26).clamp(85.0, 200.0);
        ((dy - 12.0) / pull_span).clamp(0.10, 1.0)
    } else {
        0.0
    }
}
