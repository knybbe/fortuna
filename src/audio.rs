#![cfg_attr(not(has_audio), allow(dead_code))]
//! Procedurally synthesised 1970s Finnish wooden bagatelle acoustics (PCM WAV in memory).
//! Lazy-initialised on the first user gesture so initial WASM boot is instant and zero-asset.

#[cfg(has_audio)]
use macroquad::audio::{load_sound_from_bytes, play_sound, PlaySoundParams, Sound};
#[cfg(has_audio)]
use std::sync::{Arc, Mutex};

use crate::physics::PhysicsEvent;

const RATE: u32 = 22050;

#[derive(Clone, Copy, Debug)]
pub enum Sfx {
    UiClick,
    StickClack(f32),
    NailPing(f32),
    WallThud(f32),
    MarbleClick(f32),
    ScoreChime(i32),
    SpecialFanfare,
    MatchComplete,
}

#[cfg(has_audio)]
struct SoundBank {
    ui_click: Sound,
    stick_clack: Sound,
    nail_low: Sound,
    nail_mid: Sound,
    nail_high: Sound,
    wall_thud: Sound,
    marble_click: Sound,
    chime_low: Sound,
    chime_mid: Sound,
    chime_high: Sound,
    chime_top: Sound,
    special_fanfare: Sound,
    match_fanfare: Sound,
}

pub struct AudioEngine {
    pub muted: bool,
    pub volume: f32,
    started: bool,
    last_nail_time: f64,
    last_wall_time: f64,
    last_marble_time: f64,
    #[cfg(has_audio)]
    bank: Arc<Mutex<Option<SoundBank>>>,
}

impl AudioEngine {
    pub fn new(muted: bool) -> Self {
        Self {
            muted,
            volume: 0.8,
            started: false,
            last_nail_time: -1.0,
            last_wall_time: -1.0,
            last_marble_time: -1.0,
            #[cfg(has_audio)]
            bank: Arc::new(Mutex::new(None)),
        }
    }

    pub fn ensure_started(&mut self) {
        if self.started {
            return;
        }
        self.started = true;
        #[cfg(has_audio)]
        {
            let slot = self.bank.clone();
            macroquad::experimental::coroutines::start_coroutine(async move {
                async fn decode(samples: Vec<i16>) -> Option<Sound> {
                    load_sound_from_bytes(&encode_wav(&samples)).await.ok()
                }
                let bank = SoundBank {
                    ui_click: decode(synth_ui_click()).await?,
                    stick_clack: decode(synth_stick_clack()).await?,
                    nail_low: decode(synth_nail_ping(0.89)).await?,
                    nail_mid: decode(synth_nail_ping(1.00)).await?,
                    nail_high: decode(synth_nail_ping(1.14)).await?,
                    wall_thud: decode(synth_wall_thud()).await?,
                    marble_click: decode(synth_marble_click()).await?,
                    chime_low: decode(synth_marimba_chime(523.25)).await?, // C5
                    chime_mid: decode(synth_marimba_chime(659.25)).await?, // E5
                    chime_high: decode(synth_marimba_chime(783.99)).await?, // G5
                    chime_top: decode(synth_marimba_chime(1046.50)).await?, // C6
                    special_fanfare: decode(synth_special_fanfare()).await?,
                    match_fanfare: decode(synth_match_fanfare()).await?,
                };
                if let Ok(mut guard) = slot.lock() {
                    *guard = Some(bank);
                }
                Some(())
            });
        }
    }

    pub fn set_muted(&mut self, muted: bool) {
        self.muted = muted;
    }

    pub fn set_volume(&mut self, vol: f32) {
        self.volume = vol.clamp(0.0, 1.0);
    }

    pub fn play_physics_event(&mut self, ev: &PhysicsEvent, now: f64) {
        match *ev {
            PhysicsEvent::StickLaunch { power } => self.play(Sfx::StickClack(power), now),
            PhysicsEvent::NailHit { speed, .. } => self.play(Sfx::NailPing(speed), now),
            PhysicsEvent::WallHit { speed, .. } => self.play(Sfx::WallThud(speed), now),
            PhysicsEvent::MarbleHit { speed, .. } => self.play(Sfx::MarbleClick(speed), now),
            PhysicsEvent::HoleCaptured { score, .. } => self.play(Sfx::ScoreChime(score), now),
            PhysicsEvent::PenSettled {
                score, net_delta, ..
            } => {
                if net_delta > 0 {
                    self.play(Sfx::ScoreChime(score), now);
                }
            }
            PhysicsEvent::SquareTouched { .. } => self.play(Sfx::ScoreChime(10), now),
            PhysicsEvent::SquareStayed { .. }
            | PhysicsEvent::TriangleTouched { .. }
            | PhysicsEvent::TriangleStayed { .. } => self.play(Sfx::SpecialFanfare, now),
            PhysicsEvent::BallSpent | PhysicsEvent::WeakShotReturn => {
                self.play(Sfx::WallThud(22.0), now);
            }
        }
    }

    pub fn play(&mut self, sfx: Sfx, now: f64) {
        if self.muted || self.volume <= 0.001 {
            return;
        }
        // Rate-limit rapid cascade impacts so polyphony stays clean and crisp
        match sfx {
            Sfx::NailPing(_) => {
                if now - self.last_nail_time < 0.042 {
                    return;
                }
                self.last_nail_time = now;
            }
            Sfx::WallThud(_) => {
                if now - self.last_wall_time < 0.065 {
                    return;
                }
                self.last_wall_time = now;
            }
            Sfx::MarbleClick(_) => {
                if now - self.last_marble_time < 0.048 {
                    return;
                }
                self.last_marble_time = now;
            }
            _ => {}
        }

        #[cfg(has_audio)]
        {
            let Ok(guard) = self.bank.lock() else { return };
            let Some(b) = guard.as_ref() else { return };
            let (snd, vol) = match sfx {
                Sfx::UiClick => (&b.ui_click, 0.34),
                Sfx::StickClack(p) => (&b.stick_clack, (0.45 + p * 0.35).clamp(0.35, 0.82)),
                Sfx::NailPing(spd) => {
                    let v = (spd / 110.0).clamp(0.18, 0.65);
                    if spd < 32.0 {
                        (&b.nail_low, v)
                    } else if spd < 68.0 {
                        (&b.nail_mid, v)
                    } else {
                        (&b.nail_high, v)
                    }
                }
                Sfx::WallThud(spd) => (&b.wall_thud, (spd / 120.0).clamp(0.18, 0.52)),
                Sfx::MarbleClick(spd) => (&b.marble_click, (spd / 100.0).clamp(0.24, 0.68)),
                Sfx::ScoreChime(score) => {
                    if score <= 25 {
                        (&b.chime_low, 0.52)
                    } else if score <= 75 {
                        (&b.chime_mid, 0.56)
                    } else if score <= 125 {
                        (&b.chime_high, 0.62)
                    } else {
                        (&b.chime_top, 0.68)
                    }
                }
                Sfx::SpecialFanfare => (&b.special_fanfare, 0.64),
                Sfx::MatchComplete => (&b.match_fanfare, 0.66),
            };
            play_sound(
                snd,
                PlaySoundParams {
                    looped: false,
                    volume: (vol * self.volume).clamp(0.0, 1.0),
                },
            );
        }
    }
}

pub fn encode_wav(samples: &[i16]) -> Vec<u8> {
    let data_len = (samples.len() * 2) as u32;
    let mut out = Vec::with_capacity(44 + data_len as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_len).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&1u16.to_le_bytes()); // mono
    out.extend_from_slice(&RATE.to_le_bytes());
    out.extend_from_slice(&(RATE * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    for &s in samples {
        out.extend_from_slice(&s.to_le_bytes());
    }
    out
}

fn render_wave(dur: f32, mut f: impl FnMut(f32) -> f32) -> Vec<i16> {
    let count = (dur * RATE as f32) as usize;
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let t = i as f32 / RATE as f32;
        let v = f(t).clamp(-1.0, 1.0);
        out.push((v * 26500.0) as i16);
    }
    out
}

fn synth_ui_click() -> Vec<i16> {
    render_wave(0.036, |t| {
        let env = (-t * 115.0).exp();
        (t * 680.0 * std::f32::consts::TAU).sin() * env * 0.55
    })
}

/// Warm resonant woody tap: filtered noise burst + 380 Hz / 820 Hz damped wood body.
pub fn synth_stick_clack() -> Vec<i16> {
    let mut seed = 0x517C_C1B7u32;
    let mut lp = 0.0_f32;
    render_wave(0.085, move |t| {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        let raw_noise = ((seed >> 16) as f32 / 32768.0) - 1.0;
        lp = lp * 0.62 + raw_noise * 0.38;
        let burst = lp * (-t * 140.0).exp() * 0.65;
        let body1 = (t * 380.0 * std::f32::consts::TAU).sin() * (-t * 58.0).exp() * 0.58;
        let body2 = (t * 820.0 * std::f32::consts::TAU).sin() * (-t * 92.0).exp() * 0.36;
        burst + body1 + body2
    })
}

/// Crisp metallic-wood nail tick: 2400 Hz + 3900 Hz high-Q transient + subtle wood board coupling.
pub fn synth_nail_ping(pitch_mul: f32) -> Vec<i16> {
    render_wave(0.065, move |t| {
        let f1 = 2400.0 * pitch_mul;
        let f2 = 3900.0 * pitch_mul;
        let m1 = (t * f1 * std::f32::consts::TAU).sin() * (-t * 95.0).exp() * 0.55;
        let m2 = (t * f2 * std::f32::consts::TAU).sin() * (-t * 145.0).exp() * 0.35;
        let wood = (t * 510.0 * std::f32::consts::TAU).sin() * (-t * 120.0).exp() * 0.22;
        m1 + m2 + wood
    })
}

/// Muted low-mid wood knock: 220 Hz damped sine + short noise thump.
pub fn synth_wall_thud() -> Vec<i16> {
    let mut seed = 0xA341_316Cu32;
    let mut lp = 0.0_f32;
    render_wave(0.075, move |t| {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        let raw = ((seed >> 16) as f32 / 32768.0) - 1.0;
        lp = lp * 0.78 + raw * 0.22;
        let knock = (t * 220.0 * std::f32::consts::TAU).sin() * (-t * 64.0).exp() * 0.65;
        let tap = lp * (-t * 130.0).exp() * 0.42;
        knock + tap
    })
}

/// Sharp glassy marble-on-marble click: 4200 Hz + 6100 Hz ultra-fast transient.
pub fn synth_marble_click() -> Vec<i16> {
    render_wave(0.038, |t| {
        let c1 = (t * 4200.0 * std::f32::consts::TAU).sin() * (-t * 190.0).exp() * 0.62;
        let c2 = (t * 6100.0 * std::f32::consts::TAU).sin() * (-t * 240.0).exp() * 0.42;
        c1 + c2
    })
}

/// Wooden cup drop + warm 1970s marimba chime.
pub fn synth_marimba_chime(freq: f32) -> Vec<i16> {
    render_wave(0.28, move |t| {
        let cup = (t * 290.0 * std::f32::consts::TAU).sin() * (-t * 95.0).exp() * 0.25;
        let nt = (t - 0.018).max(0.0);
        let gate = if t >= 0.018 { 1.0 } else { 0.0 };
        let fund = (nt * freq * std::f32::consts::TAU).sin() * (-nt * 13.5).exp() * 0.62;
        let overtone = (nt * freq * 3.98 * std::f32::consts::TAU).sin() * (-nt * 42.0).exp() * 0.24;
        cup + gate * (fund + overtone)
    })
}

fn synth_special_fanfare() -> Vec<i16> {
    let notes = [587.33_f32, 739.99, 880.00, 1174.66]; // D5 - F#5 - A5 - D6
    render_wave(0.46, move |t| {
        let step = ((t / 0.095) as usize).min(notes.len() - 1);
        let lt = t - (step as f32) * 0.095;
        let f = notes[step];
        let s1 = (lt * f * std::f32::consts::TAU).sin() * (-lt * 14.0).exp();
        let s2 = (lt * f * 2.0 * std::f32::consts::TAU).sin() * (-lt * 26.0).exp() * 0.25;
        (s1 + s2) * 0.58
    })
}

fn synth_match_fanfare() -> Vec<i16> {
    let notes = [523.25_f32, 659.25, 783.99, 1046.50]; // C5 - E5 - G5 - C6
    render_wave(0.62, move |t| {
        let step = ((t / 0.12) as usize).min(notes.len() - 1);
        let lt = t - (step as f32) * 0.12;
        let f = notes[step];
        let env = if step == 3 {
            (-lt * 6.5).exp()
        } else {
            (-lt * 14.0).exp()
        };
        let s1 = (lt * f * std::f32::consts::TAU).sin() * env;
        let s2 = (lt * f * 3.0 * std::f32::consts::TAU).sin() * (-lt * 24.0).exp() * 0.18;
        (s1 + s2) * 0.58
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn synthesised_wav_buffers_are_valid_riff_pcm() {
        for samples in [
            synth_stick_clack(),
            synth_nail_ping(1.0),
            synth_wall_thud(),
            synth_marble_click(),
            synth_marimba_chime(659.25),
        ] {
            let bytes = encode_wav(&samples);
            assert_eq!(&bytes[0..4], b"RIFF");
            assert_eq!(&bytes[8..12], b"WAVE");
            assert_eq!(bytes.len(), 44 + samples.len() * 2);
        }
    }
}
