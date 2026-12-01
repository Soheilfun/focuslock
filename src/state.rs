use std::time::{Duration, Instant};

use crate::cli::CliArgs;
use crate::settings::{load_settings, save_settings, Settings};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewMode {
    Setup,
    Work,
    Rest,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Work,
    Rest,
    LongRest,
}

impl Phase {
    pub fn label(self) -> &'static str {
        match self {
            Phase::Work => "زمان کار",
            Phase::Rest => "استراحت کوتاه",
            Phase::LongRest => "استراحت بلند",
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Preset {
    pub label: &'static str,
    pub work: u32,
    pub break_min: u32,
    pub long_break: u32,
    pub cycles: u32,
}

pub const PRESETS: [Preset; 4] = [
    Preset {
        label: "۲۵ / ۵",
        work: 25,
        break_min: 5,
        long_break: 15,
        cycles: 4,
    },
    Preset {
        label: "۳۰ / ۵",
        work: 30,
        break_min: 5,
        long_break: 20,
        cycles: 4,
    },
    Preset {
        label: "۴۵ / ۱۰",
        work: 45,
        break_min: 10,
        long_break: 25,
        cycles: 3,
    },
    Preset {
        label: "۵۰ / ۱۰",
        work: 50,
        break_min: 10,
        long_break: 30,
        cycles: 2,
    },
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HitTarget {
    CloseBtn,
    Preset(usize),
    Field(usize),
    StartBtn,
    PauseBtn,
    GearBtn,
}

#[derive(Debug, Clone)]
pub struct TextField {
    pub text: String,
    pub cursor: usize,
    pub select_all: bool,
}

impl TextField {
    pub fn new(value: u32) -> Self {
        let text = value.to_string();
        let cursor = text.len();
        Self {
            text,
            cursor,
            select_all: false,
        }
    }

    pub fn set_value(&mut self, value: u32, select_all: bool) {
        self.text = value.to_string();
        self.cursor = self.text.len();
        self.select_all = select_all;
    }

    pub fn insert_char(&mut self, ch: char) {
        let ascii = match ch {
            '0'..='9' => Some(ch),
            '۰'..='۹' => char::from_u32('0' as u32 + (ch as u32 - '۰' as u32)),
            '٠'..='٩' => char::from_u32('0' as u32 + (ch as u32 - '٠' as u32)),
            _ => None,
        };
        let Some(digit) = ascii else {
            return;
        };

        if self.select_all {
            self.text.clear();
            self.cursor = 0;
            self.select_all = false;
        }
        if self.text.len() >= 3 {
            return;
        }
        let idx = self.cursor.min(self.text.len());
        self.text.insert(idx, digit);
        self.cursor = idx + 1;
    }

    pub fn backspace(&mut self) {
        if self.select_all {
            self.text.clear();
            self.cursor = 0;
            self.select_all = false;
            return;
        }
        if self.cursor > 0 && self.cursor <= self.text.len() {
            self.cursor -= 1;
            self.text.remove(self.cursor);
        }
    }

    pub fn delete(&mut self) {
        if self.select_all {
            self.text.clear();
            self.cursor = 0;
            self.select_all = false;
            return;
        }
        if self.cursor < self.text.len() {
            self.text.remove(self.cursor);
        }
    }

    pub fn move_left(&mut self) {
        self.select_all = false;
        if self.cursor > 0 {
            self.cursor -= 1;
        }
    }

    pub fn move_right(&mut self) {
        self.select_all = false;
        if self.cursor < self.text.len() {
            self.cursor += 1;
        }
    }

    pub fn move_home(&mut self) {
        self.select_all = false;
        self.cursor = 0;
    }

    pub fn move_end(&mut self) {
        self.select_all = false;
        self.cursor = self.text.len();
    }
}

pub fn to_persian(n: u32) -> String {
    const MAP: [char; 10] = ['۰', '۱', '۲', '۳', '۴', '۵', '۶', '۷', '۸', '۹'];
    n.to_string()
        .chars()
        .map(|c| {
            c.to_digit(10)
                .map(|d| MAP[d as usize])
                .unwrap_or(c)
        })
        .collect()
}

pub fn normalize_digits(raw: &str) -> String {
    raw.chars()
        .filter_map(|c| match c {
            '0'..='9' => Some(c),
            '۰'..='۹' => char::from_u32('0' as u32 + (c as u32 - '۰' as u32)),
            '٠'..='٩' => char::from_u32('0' as u32 + (c as u32 - '٠' as u32)),
            _ => None,
        })
        .collect()
}

fn read_field(field: &TextField, min: u32, max: u32, label: &str) -> Result<u32, String> {
    let digits = normalize_digits(&field.text);
    let value: u32 = digits
        .parse()
        .map_err(|_| format!("مقدار «{label}» را به عدد بنویس."))?;
    if value < min || value > max {
        return Err(format!("مقدار «{label}» باید بین {min} تا {max} باشد."));
    }
    Ok(value)
}

pub struct AppState {
    pub view: ViewMode,
    pub phase: Phase,
    pub cycle: u32,
    pub locked: bool,
    pub total_secs: u64,
    pub end_at: Instant,
    pub paused: bool,
    pub paused_left: Duration,
    pub allow_close: bool,
    pub typed: String,

    pub work_min: u32,
    pub break_min: u32,
    pub long_min: u32,
    pub cycles: u32,

    pub unlock_word: String,
    pub skip_word: String,

    pub fields: [TextField; 4], // 0: work, 1: break, 2: long, 3: cycles
    pub focused_field: Option<usize>,
    pub setup_error: Option<String>,
    pub hovered: Option<HitTarget>,
    pub caret_visible: bool,
}

impl AppState {
    pub fn new(cli: CliArgs) -> Self {
        let saved = load_settings();
        let work_min = if cli.work > 0 { cli.work } else { saved.work };
        let break_min = if cli.break_min > 0 { cli.break_min } else { saved.break_min };
        let long_min = if cli.long_break > 0 { cli.long_break } else { saved.long_break };
        let cycles = if cli.cycles > 0 { cli.cycles } else { saved.cycles };

        Self {
            view: ViewMode::Setup,
            phase: Phase::Work,
            cycle: 1,
            locked: false,
            total_secs: 0,
            end_at: Instant::now(),
            paused: false,
            paused_left: Duration::ZERO,
            allow_close: false,
            typed: String::new(),
            work_min,
            break_min,
            long_min,
            cycles,
            unlock_word: cli.unlock.to_lowercase(),
            skip_word: cli.skip_word.to_lowercase(),
            fields: [
                TextField::new(work_min),
                TextField::new(break_min),
                TextField::new(long_min),
                TextField::new(cycles),
            ],
            focused_field: Some(0),
            setup_error: None,
            hovered: None,
            caret_visible: true,
        }
    }

    pub fn phase_minutes(&self, phase: Phase) -> u32 {
        match phase {
            Phase::Work => self.work_min,
            Phase::Rest => self.break_min,
            Phase::LongRest => self.long_min,
        }
    }

    pub fn remaining(&self) -> Duration {
        if self.paused {
            return self.paused_left;
        }
        self.end_at.saturating_duration_since(Instant::now())
    }

    pub fn apply_preset(&mut self, index: usize) {
        if let Some(p) = PRESETS.get(index) {
            self.fields[0].set_value(p.work, false);
            self.fields[1].set_value(p.break_min, false);
            self.fields[2].set_value(p.long_break, false);
            self.fields[3].set_value(p.cycles, false);
            self.setup_error = None;
        }
    }

    pub fn enter_setup(&mut self) {
        self.view = ViewMode::Setup;
        self.locked = false;
        self.paused = false;
        self.setup_error = None;
        self.fields[0].set_value(self.work_min, true);
        self.fields[1].set_value(self.break_min, false);
        self.fields[2].set_value(self.long_min, false);
        self.fields[3].set_value(self.cycles, false);
        self.focused_field = Some(0);
        self.hovered = None;
        self.caret_visible = true;
    }

    pub fn start_session(&mut self) -> Result<(), String> {
        self.start_session_internal(!cfg!(test))
    }

    fn start_session_internal(&mut self, persist: bool) -> Result<(), String> {
        let w = read_field(&self.fields[0], 1, 240, "زمان کار")?;
        let b = read_field(&self.fields[1], 1, 120, "استراحت کوتاه")?;
        let l = read_field(&self.fields[2], 1, 180, "استراحت بلند")?;
        let c = read_field(&self.fields[3], 1, 24, "تعداد دوره‌ها")?;

        self.work_min = w;
        self.break_min = b;
        self.long_min = l;
        self.cycles = c;
        if persist {
            save_settings(&Settings {
                work: w,
                break_min: b,
                long_break: l,
                cycles: c,
            });
        }

        self.setup_error = None;
        self.cycle = 1;
        self.phase = Phase::Work;
        self.total_secs = u64::from(self.work_min) * 60;
        self.end_at = Instant::now() + Duration::from_secs(self.total_secs);
        self.paused = false;
        self.locked = false;
        self.view = ViewMode::Work;
        self.hovered = None;
        self.typed.clear();
        Ok(())
    }

    pub fn toggle_pause(&mut self) {
        if self.view != ViewMode::Work {
            return;
        }
        if self.paused {
            self.end_at = Instant::now() + self.paused_left;
            self.paused = false;
        } else {
            self.paused_left = self.end_at.saturating_duration_since(Instant::now());
            self.paused = true;
        }
    }

    /// Advances to the next phase. Returns `true` if all cycles finished and the app should quit.
    pub fn next_phase(&mut self) -> bool {
        if self.phase == Phase::Work {
            if self.cycle >= self.cycles {
                return true;
            }
            self.phase = if self.cycle % 4 == 0 {
                Phase::LongRest
            } else {
                Phase::Rest
            };
            self.total_secs = u64::from(self.phase_minutes(self.phase)) * 60;
            self.end_at = Instant::now() + Duration::from_secs(self.total_secs);
            self.view = ViewMode::Rest;
            self.locked = true;
            self.paused = false;
            self.hovered = None;
        } else {
            self.cycle += 1;
            self.phase = Phase::Work;
            self.total_secs = u64::from(self.work_min) * 60;
            self.end_at = Instant::now() + Duration::from_secs(self.total_secs);
            self.view = ViewMode::Work;
            self.locked = false;
            self.paused = false;
            self.hovered = None;
        }
        false
    }

    /// Appends a typed character (for `unlock` / `skip` detection).
    pub fn push_typed_char(&mut self, ch: char) -> TypedCommand {
        for lower in ch.to_lowercase() {
            self.typed.push(lower);
        }
        // Keep last 40 characters
        let char_count = self.typed.chars().count();
        if char_count > 40 {
            let skip = char_count - 40;
            if let Some((byte_idx, _)) = self.typed.char_indices().nth(skip) {
                self.typed.drain(..byte_idx);
            }
        }

        if !self.unlock_word.is_empty() && self.typed.ends_with(&self.unlock_word) {
            self.typed.clear();
            return TypedCommand::Unlock;
        }
        if self.locked && !self.skip_word.is_empty() && self.typed.ends_with(&self.skip_word) {
            self.typed.clear();
            return TypedCommand::Skip;
        }
        TypedCommand::None
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TypedCommand {
    None,
    Unlock,
    Skip,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_state() -> AppState {
        AppState::new(CliArgs {
            work: 25,
            break_min: 5,
            long_break: 15,
            cycles: 5,
            start: false,
            unlock: "unlock".to_string(),
            skip_word: "skip".to_string(),
        })
    }

    #[test]
    fn persian_digits_and_normalization() {
        assert_eq!(to_persian(1405), "۱۴۰۵");
        assert_eq!(normalize_digits("۴۵ دقیقه"), "45");
    }

    #[test]
    fn phase_transitions_and_long_break_every_4_cycles() {
        let mut s = test_state();
        s.apply_preset(0); // 25, 5, 15, 4
        s.fields[3].set_value(5, false); // 5 cycles to test cycle 4 long break
        assert!(s.start_session().is_ok());
        assert_eq!(s.view, ViewMode::Work);
        assert_eq!(s.cycle, 1);

        for expected_cycle in 1..=4 {
            assert!(!s.next_phase());
            assert_eq!(s.view, ViewMode::Rest);
            assert!(s.locked);
            let expected_phase = if expected_cycle % 4 == 0 {
                Phase::LongRest
            } else {
                Phase::Rest
            };
            assert_eq!(s.phase, expected_phase);

            assert!(!s.next_phase());
            assert_eq!(s.view, ViewMode::Work);
            assert!(!s.locked);
            assert_eq!(s.cycle, expected_cycle + 1);
        }

        // Cycle 5 work finishes -> app quits
        assert!(s.next_phase());
    }

    #[test]
    fn typed_commands_respect_lock_state() {
        let mut s = test_state();
        assert!(s.start_session().is_ok());

        // In Work mode, skip should not trigger
        for ch in "skip".chars() {
            assert_eq!(s.push_typed_char(ch), TypedCommand::None);
        }

        // Enter Rest mode -> skip triggers
        assert!(!s.next_phase());
        assert!(s.locked);
        let mut cmds = Vec::new();
        for ch in "abskip".chars() {
            cmds.push(s.push_typed_char(ch));
        }
        assert_eq!(cmds.last().copied(), Some(TypedCommand::Skip));

        // Unlock triggers in any non-setup mode
        let mut ucmds = Vec::new();
        for ch in "UNLOCK".chars() {
            ucmds.push(s.push_typed_char(ch));
        }
        assert_eq!(ucmds.last().copied(), Some(TypedCommand::Unlock));
    }

    #[test]
    fn validation_rejects_out_of_range() {
        let mut s = test_state();
        s.fields[0].set_value(0, false);
        assert!(s.start_session().is_err());

        s.fields[0].set_value(241, false);
        assert!(s.start_session().is_err());
    }
}
