//! Local high-score list persisted in `localStorage` under `"fortuna-highscores-v1"`
//! (top 8 entries per board, compact zero-dependency JSON).

use crate::boards::{all_boards, BOARD_COUNT};
use crate::platform;

pub const HIGHSCORES_KEY: &str = "fortuna-highscores-v1";
pub const MUTED_KEY: &str = "fortuna-muted-v1";
pub const MAX_PER_BOARD: usize = 8;
pub const TILT_KEY: &str = "fortuna-tilt-v1";

/// High scores are kept per board AND per tilt so Gentle, Normal and Steep runs never mix.
pub fn score_key(board_id: &str) -> String {
    format!("{}@{}", board_id, crate::physics::TILT_KEYS[crate::physics::current_tilt()])
}

pub fn load_tilt() -> usize {
    platform::store_get(TILT_KEY)
        .and_then(|v| v.trim().parse::<usize>().ok())
        .filter(|v| *v < 3)
        .unwrap_or(crate::physics::DEFAULT_TILT)
}

pub fn save_tilt(t: usize) {
    platform::store_set(TILT_KEY, &t.min(2).to_string());
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScoreEntry {
    pub board_id: String,
    pub score: i32,
    pub player_name: String,
    pub date_label: String,
}

#[derive(Clone, Debug, Default)]
pub struct HighScoreBook {
    pub entries: Vec<ScoreEntry>,
}

impl HighScoreBook {
    pub fn load() -> Self {
        if let Some(raw) = platform::store_get(HIGHSCORES_KEY) {
            Self::from_json(&raw)
        } else {
            Self::default()
        }
    }

    pub fn save(&self) {
        platform::store_set(HIGHSCORES_KEY, &self.to_json());
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        platform::store_remove(HIGHSCORES_KEY);
    }

    pub fn for_board<'a>(&'a self, board_id: &str) -> Vec<&'a ScoreEntry> {
        let mut list: Vec<&'a ScoreEntry> = self
            .entries
            .iter()
            .filter(|e| e.board_id == board_id)
            .collect();
        // Stable insertion sort descending by score (avoids std::slice::sort monomorphization bloat)
        for i in 1..list.len() {
            let mut j = i;
            while j > 0 && list[j - 1].score < list[j].score {
                list.swap(j - 1, j);
                j -= 1;
            }
        }
        if list.len() > MAX_PER_BOARD {
            list.truncate(MAX_PER_BOARD);
        }
        list
    }

    pub fn best_for_board(&self, board_id: &str) -> i32 {
        self.entries
            .iter()
            .filter(|e| e.board_id == board_id)
            .map(|e| e.score)
            .max()
            .unwrap_or(0)
    }

    /// Records a finished player turn score if `score > 0` and qualifies for the board's top 8.
    /// Returns `true` if this score set a new #1 personal best (or entered an empty board at #1).
    pub fn record(
        &mut self,
        board_id: &str,
        score: i32,
        player_name: &str,
        date_label: &str,
    ) -> bool {
        if score <= 0 {
            return false;
        }
        let prev_best = self.best_for_board(board_id);
        let is_new_best = score > prev_best;

        let mut board_entries: Vec<ScoreEntry> = self
            .entries
            .iter()
            .filter(|e| e.board_id == board_id)
            .cloned()
            .collect();
        let mut other_entries: Vec<ScoreEntry> = self
            .entries
            .iter()
            .filter(|e| e.board_id != board_id)
            .cloned()
            .collect();

        board_entries.push(ScoreEntry {
            board_id: board_id.to_string(),
            score,
            player_name: sanitize_label(player_name),
            date_label: sanitize_label(date_label),
        });

        // Stable insertion sort descending by score
        for i in 1..board_entries.len() {
            let mut j = i;
            while j > 0 && board_entries[j - 1].score < board_entries[j].score {
                board_entries.swap(j - 1, j);
                j -= 1;
            }
        }
        if board_entries.len() > MAX_PER_BOARD {
            board_entries.truncate(MAX_PER_BOARD);
        }

        other_entries.extend(board_entries);
        self.entries = other_entries;
        self.save();
        is_new_best
    }

    pub fn to_json(&self) -> String {
        let mut out = String::from("[");
        let boards = all_boards();
        let mut first = true;
        for board in boards.iter().take(BOARD_COUNT) {
            for e in self.for_board(board.id) {
                if !first {
                    out.push(',');
                }
                first = false;
                out.push_str("{\"board_id\":\"");
                push_json_escaped(&mut out, &e.board_id);
                out.push_str("\",\"score\":");
                out.push_str(&e.score.to_string());
                out.push_str(",\"player_name\":\"");
                push_json_escaped(&mut out, &e.player_name);
                out.push_str("\",\"date_label\":\"");
                push_json_escaped(&mut out, &e.date_label);
                out.push_str("\"}");
            }
        }
        out.push(']');
        out
    }

    pub fn from_json(src: &str) -> Self {
        let mut entries = Vec::new();
        let bytes = src.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] == b'{' {
                if let Some((entry, next_i)) = parse_entry_obj(src, i) {
                    if entry.score > 0 && !entry.board_id.is_empty() {
                        entries.push(entry);
                    }
                    i = next_i;
                    continue;
                }
            }
            i += 1;
        }
        let mut book = Self {
            entries: Vec::new(),
        };
        // Re-insert cleanly to enforce top-8 per board cap
        for e in entries {
            let mut list: Vec<ScoreEntry> = book
                .entries
                .iter()
                .filter(|x| x.board_id == e.board_id)
                .cloned()
                .collect();
            let mut rest: Vec<ScoreEntry> = book
                .entries
                .iter()
                .filter(|x| x.board_id != e.board_id)
                .cloned()
                .collect();
            list.push(e);
            for k in 1..list.len() {
                let mut j = k;
                while j > 0 && list[j - 1].score < list[j].score {
                    list.swap(j - 1, j);
                    j -= 1;
                }
            }
            if list.len() > MAX_PER_BOARD {
                list.truncate(MAX_PER_BOARD);
            }
            rest.extend(list);
            book.entries = rest;
        }
        book
    }
}

pub fn load_muted() -> bool {
    platform::store_get(MUTED_KEY)
        .map(|s| s.trim() == "1" || s.trim() == "true")
        .unwrap_or(false)
}

pub fn save_muted(muted: bool) {
    platform::store_set(MUTED_KEY, if muted { "1" } else { "0" });
}

fn sanitize_label(s: &str) -> String {
    let trimmed = s.trim();
    if trimmed.is_empty() {
        return String::from("Player 1");
    }
    trimmed.chars().take(24).collect()
}

pub fn push_json_escaped(out: &mut String, s: &str) {
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {}
            c => out.push(c),
        }
    }
}

fn skip_ws(b: &[u8], mut i: usize) -> usize {
    while i < b.len() && matches!(b[i], b' ' | b'\t' | b'\n' | b'\r') {
        i += 1;
    }
    i
}

fn parse_json_str(src: &str, start_quote: usize) -> Option<(String, usize)> {
    let b = src.as_bytes();
    if start_quote >= b.len() || b[start_quote] != b'"' {
        return None;
    }
    let mut out = String::new();
    let mut i = start_quote + 1;
    while i < b.len() {
        match b[i] {
            b'"' => return Some((out, i + 1)),
            b'\\' => {
                i += 1;
                if i >= b.len() {
                    return None;
                }
                match b[i] {
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    b'/' => out.push('/'),
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    other => out.push(other as char),
                }
                i += 1;
            }
            _ => {
                let ch = src[i..].chars().next()?;
                out.push(ch);
                i += ch.len_utf8();
            }
        }
    }
    None
}

fn parse_json_int(b: &[u8], mut i: usize) -> Option<(i32, usize)> {
    i = skip_ws(b, i);
    let mut sign = 1i32;
    if i < b.len() && b[i] == b'-' {
        sign = -1;
        i += 1;
    }
    let start = i;
    let mut val: i32 = 0;
    while i < b.len() && b[i].is_ascii_digit() {
        val = val.saturating_mul(10).saturating_add((b[i] - b'0') as i32);
        i += 1;
    }
    if i == start {
        None
    } else {
        Some((val * sign, i))
    }
}

fn parse_entry_obj(src: &str, open_brace: usize) -> Option<(ScoreEntry, usize)> {
    let b = src.as_bytes();
    let mut i = open_brace + 1;
    let mut board_id = String::new();
    let mut score = 0i32;
    let mut player_name = String::from("Player 1");
    let mut date_label = String::from("2026-12-18");

    while i < b.len() {
        i = skip_ws(b, i);
        if i >= b.len() {
            break;
        }
        if b[i] == b'}' {
            return Some((
                ScoreEntry {
                    board_id,
                    score,
                    player_name,
                    date_label,
                },
                i + 1,
            ));
        }
        if b[i] == b',' {
            i += 1;
            continue;
        }
        if b[i] != b'"' {
            i += 1;
            continue;
        }
        let (key, after_key) = parse_json_str(src, i)?;
        i = skip_ws(b, after_key);
        if i >= b.len() || b[i] != b':' {
            return None;
        }
        i = skip_ws(b, i + 1);
        match key.as_str() {
            "board_id" => {
                let (v, next) = parse_json_str(src, i)?;
                board_id = v;
                i = next;
            }
            "player_name" => {
                let (v, next) = parse_json_str(src, i)?;
                player_name = v;
                i = next;
            }
            "date_label" => {
                let (v, next) = parse_json_str(src, i)?;
                date_label = v;
                i = next;
            }
            "score" => {
                let (v, next) = parse_json_int(b, i)?;
                score = v;
                i = next;
            }
            _ => {
                if i < b.len() && b[i] == b'"' {
                    let (_, next) = parse_json_str(src, i)?;
                    i = next;
                } else {
                    while i < b.len() && !matches!(b[i], b',' | b'}') {
                        i += 1;
                    }
                }
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_roundtrip_and_top_eight_cap() {
        let mut book = HighScoreBook::default();
        for idx in 1..=10 {
            let entry = ScoreEntry {
                board_id: "classic_j350".to_string(),
                score: idx * 25,
                player_name: format!("P{idx}"),
                date_label: "2026-12-18".to_string(),
            };
            book.entries.push(entry);
        }
        let json = book.to_json();
        let parsed = HighScoreBook::from_json(&json);
        let top = parsed.for_board("classic_j350");
        assert_eq!(top.len(), MAX_PER_BOARD);
        assert_eq!(top[0].score, 250);
        assert_eq!(top[7].score, 75);
    }
}
