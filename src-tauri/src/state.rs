use std::time::{Duration, Instant};

use serde::Serialize;

use crate::cli::CliArgs;
use crate::native::{primary_screen, virtual_screen};
use crate::settings::{load_settings, save_settings, Settings};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ViewMode {
    Setup,
    Work,
    Rest,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TypedCommand {
    None,
    Unlock,
    Skip,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UiSnapshot {
    pub view: ViewMode,
    pub phase: Phase,
    pub phase_label: String,
    pub cycle: u32,
    pub cycles: u32,
    pub work_min: u32,
    pub break_min: u32,
    pub long_min: u32,
    pub locked: bool,
    pub paused: bool,
    pub clock_text: String,
    pub progress: f64,
    pub unlock_word: String,
    pub skip_word: String,
    pub primary_center_pct_x: f64,
    pub primary_center_pct_y: f64,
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

fn validate_field(raw: &str, min: u32, max: u32, label: &str) -> Result<u32, String> {
    let digits = normalize_digits(raw);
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

    pub fn enter_setup(&mut self) {
        self.view = ViewMode::Setup;
        self.locked = false;
        self.paused = false;
        self.typed.clear();
    }

    pub fn start_session(
        &mut self,
        work_raw: &str,
        break_raw: &str,
        long_raw: &str,
        cycles_raw: &str,
    ) -> Result<(), String> {
        self.start_session_internal(work_raw, break_raw, long_raw, cycles_raw, !cfg!(test))
    }

    fn start_session_internal(
        &mut self,
        work_raw: &str,
        break_raw: &str,
        long_raw: &str,
        cycles_raw: &str,
        persist: bool,
    ) -> Result<(), String> {
        let w = validate_field(work_raw, 1, 240, "زمان کار")?;
        let b = validate_field(break_raw, 1, 120, "استراحت کوتاه")?;
        let l = validate_field(long_raw, 1, 180, "استراحت بلند")?;
        let c = validate_field(cycles_raw, 1, 24, "تعداد دوره‌ها")?;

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

        self.cycle = 1;
        self.phase = Phase::Work;
        self.total_secs = u64::from(self.work_min) * 60;
        self.end_at = Instant::now() + Duration::from_secs(self.total_secs);
        self.paused = false;
        self.locked = false;
        self.view = ViewMode::Work;
        self.typed.clear();
        Ok(())
    }

    pub fn start_from_current(&mut self) {
        self.cycle = 1;
        self.phase = Phase::Work;
        self.total_secs = u64::from(self.work_min) * 60;
        self.end_at = Instant::now() + Duration::from_secs(self.total_secs);
        self.paused = false;
        self.locked = false;
        self.view = ViewMode::Work;
        self.typed.clear();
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

    /// Advances to the next phase. Returns `true` when all cycles have finished.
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
        } else {
            self.cycle += 1;
            self.phase = Phase::Work;
            self.total_secs = u64::from(self.work_min) * 60;
            self.end_at = Instant::now() + Duration::from_secs(self.total_secs);
            self.view = ViewMode::Work;
            self.locked = false;
            self.paused = false;
        }
        false
    }

    pub fn push_typed_str(&mut self, text: &str) -> TypedCommand {
        for ch in text.chars() {
            for lower in ch.to_lowercase() {
                self.typed.push(lower);
            }
        }
        let count = self.typed.chars().count();
        if count > 40 {
            let drop_n = count - 40;
            if let Some((idx, _)) = self.typed.char_indices().nth(drop_n) {
                self.typed.drain(..idx);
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

    pub fn snapshot(&self) -> UiSnapshot {
        let rem = self.remaining();
        let secs = rem.as_secs();
        let clock_text = format!("{:02}:{:02}", secs / 60, secs % 60);
        let progress = if self.total_secs > 0 {
            let elapsed = self.total_secs as f64 - rem.as_secs_f64();
            (elapsed / self.total_secs as f64).clamp(0.0, 1.0)
        } else {
            0.0
        };

        let vs = virtual_screen();
        let (pw, ph) = primary_screen();
        let cx = ((-vs.x) as f64 + pw as f64 * 0.5) / vs.w as f64 * 100.0;
        let cy = ((-vs.y) as f64 + ph as f64 * 0.5) / vs.h as f64 * 100.0;

        UiSnapshot {
            view: self.view,
            phase: self.phase,
            phase_label: self.phase.label().to_string(),
            cycle: self.cycle,
            cycles: self.cycles,
            work_min: self.work_min,
            break_min: self.break_min,
            long_min: self.long_min,
            locked: self.locked,
            paused: self.paused,
            clock_text,
            progress,
            unlock_word: self.unlock_word.clone(),
            skip_word: self.skip_word.clone(),
            primary_center_pct_x: cx.clamp(10.0, 90.0),
            primary_center_pct_y: cy.clamp(10.0, 90.0),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_state() -> AppState {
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
    fn cycles_and_long_break_every_four() {
        let mut s = make_state();
        assert!(s.start_session("25", "5", "15", "5").is_ok());
        for c in 1..=4 {
            assert!(!s.next_phase());
            assert_eq!(
                s.phase,
                if c % 4 == 0 {
                    Phase::LongRest
                } else {
                    Phase::Rest
                }
            );
            assert!(s.locked);
            assert!(!s.next_phase());
            assert_eq!(s.phase, Phase::Work);
            assert_eq!(s.cycle, c + 1);
        }
        assert!(s.next_phase());
    }

    #[test]
    fn validation_and_persian_digits() {
        let mut s = make_state();
        assert!(s.start_session("۳۰", "۵", "۲۰", "۴").is_ok());
        assert_eq!(s.work_min, 30);
        assert!(s.start_session("0", "5", "20", "4").is_err());
        assert!(s.start_session("241", "5", "20", "4").is_err());
    }

    #[test]
    fn typed_words_handle_lock_and_unlock() {
        let mut s = make_state();
        s.start_from_current();
        assert_eq!(s.push_typed_str("skip"), TypedCommand::None);
        assert!(!s.next_phase());
        assert_eq!(s.push_typed_str("abskip"), TypedCommand::Skip);
        assert_eq!(s.push_typed_str("UNLOCK"), TypedCommand::Unlock);
    }
}
